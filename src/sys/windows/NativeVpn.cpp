#include "include/sys/NativeVpn.hpp"
#include <winsock2.h>
#include <ws2tcpip.h>
#include <windows.h>
#include <iphlpapi.h>
#include <shlobj.h>
#include <ras.h>
#include <raserror.h>
#include <algorithm>
#include <atomic>
#include <cstring>
#include <memory>

namespace NativeVpn {
namespace {
    using Lines = std::vector<std::string>;
    HANDLE core = INVALID_HANDLE_VALUE, vpn = INVALID_HANDLE_VALUE;
    HRASCONN owned = nullptr;
    Phase state = Phase::Idle;
    Result last = Result::Ok;
    DWORD code = 0;
    ULONGLONG since = 0;
    Lines baseline;
    Entry retryEntry{};
    bool retryArmed = false, pending = false;
    ULONGLONG stableSince = 0;
    Lines reviewNetwork;
    ULONGLONG reviewSince = 0;
    std::wstring folder(int which) {
        wchar_t path[MAX_PATH]{};
        return SUCCEEDED(SHGetFolderPathW(nullptr, which, nullptr, SHGFP_TYPE_CURRENT, path))
            ? std::wstring(path) : std::wstring();
    }
    std::wstring book() {
#ifdef DT_TEST_PHONEBOOK
        return testPhonebook;
#endif
        auto dir = folder(CSIDL_APPDATA);
        return dir.empty() ? dir : dir + L"\\Microsoft\\Network\\Connections\\Pbk\\rasphone.pbk";
    }
    // Shared for normal engines, exclusive for native RAS. Released by the OS on process exit.
    HANDLE lease(bool exclusive) {
        auto dir = folder(CSIDL_LOCAL_APPDATA);
        if (dir.empty()) return INVALID_HANDLE_VALUE;
        auto path = dir + L"\\DigiThrone-network-v1.lock";
        return CreateFileW(path.c_str(), GENERIC_READ, exclusive ? 0 : FILE_SHARE_READ,
                           nullptr, OPEN_ALWAYS, FILE_ATTRIBUTE_NORMAL, nullptr);
    }
    void release(HANDLE &h) {
        if (h != INVALID_HANDLE_VALUE) CloseHandle(h);
        h = INVALID_HANDLE_VALUE;
    }
    bool noRas() {
        RASCONNW conn{};
        DWORD bytes = sizeof(conn), count = 0;
        conn.dwSize = bytes;
        return RasEnumConnectionsW(&conn, &bytes, &count) == ERROR_SUCCESS && count == 0;
    }
    bool recoveryNeeded() {
        auto dir = folder(CSIDL_LOCAL_APPDATA);
        if (dir.empty()) return true;
        const auto path = dir + L"\\DigiThrone-ras-pending";
        if (GetFileAttributesW(path.c_str()) == INVALID_FILE_ATTRIBUTES)
            return GetLastError() != ERROR_FILE_NOT_FOUND;
        return !noRas();
    }
    bool marker(bool start) {
        auto dir = folder(CSIDL_LOCAL_APPDATA);
        if (dir.empty()) return false;
        const auto path = dir + L"\\DigiThrone-ras-pending";
        if (!start) return DeleteFileW(path.c_str()) || GetLastError() == ERROR_FILE_NOT_FOUND;
        HANDLE file = CreateFileW(path.c_str(), GENERIC_READ, FILE_SHARE_READ, nullptr, OPEN_ALWAYS,
                                  FILE_ATTRIBUTE_NORMAL, nullptr);
        if (file == INVALID_HANDLE_VALUE) return false;
        CloseHandle(file);
        return true;
    }
    bool zeroOrAbsent(HKEY root, const wchar_t *key, const wchar_t *name) {
        DWORD value = 0, size = sizeof(value);
        auto status = RegGetValueW(root, key, name, RRF_RT_REG_DWORD, nullptr, &value, &size);
        return status == ERROR_FILE_NOT_FOUND || (status == ERROR_SUCCESS && value == 0);
    }
    bool safeProxy() {
        constexpr auto key = L"Software\\Microsoft\\Windows\\CurrentVersion\\Internet Settings";
        wchar_t pac[2]{};
        DWORD size = sizeof(pac);
        auto status = RegGetValueW(HKEY_CURRENT_USER, key, L"AutoConfigURL", RRF_RT_REG_SZ, nullptr, pac, &size);
        return zeroOrAbsent(HKEY_CURRENT_USER, key, L"ProxyEnable") &&
               (status == ERROR_FILE_NOT_FOUND || (status == ERROR_SUCCESS && !pac[0]));
    }
    void addAddress(std::string &line, const SOCKADDR *addr) {
        if (!addr) return;
        if (addr->sa_family == AF_INET)
            line.append(reinterpret_cast<const char *>(&reinterpret_cast<const sockaddr_in *>(addr)->sin_addr), 4);
        if (addr->sa_family == AF_INET6)
            line.append(reinterpret_cast<const char *>(&reinterpret_cast<const sockaddr_in6 *>(addr)->sin6_addr), 16);
    }
    // Compare the effective state in memory. Never replay a stale route table over DHCP or another VPN.
    bool conflictingAdapter(const IP_ADAPTER_ADDRESSES &adapter) {
        if (adapter.OperStatus != IfOperStatusUp) return false;
        if (adapter.IfType == IF_TYPE_PPP || adapter.IfType == IF_TYPE_TUNNEL) return true;
        // Wintun can report IF_TYPE_PROP_VIRTUAL (53), including on older builds
        // which have no shared network lease. Don't block unrelated virtual NICs.
        for (auto field : {adapter.Description, adapter.FriendlyName}) {
            if (!field) continue;
            for (auto token : {L"sing-tun", L"throne-tun", L"Wintun", L"WireGuard", L"TAP-Windows", L"ZelTun"}) {
                const auto length = wcslen(token);
                for (auto p = field; *p; ++p)
                    if (_wcsnicmp(p, token, length) == 0) return true;
            }
        }
        return false;
    }
    bool snapshot(Lines &lines) {
        lines.clear();
        if (!noRas() || !safeProxy()) return false;
        ULONG len = 16384;
        std::vector<unsigned char> storage(len);
        auto adapters = reinterpret_cast<IP_ADAPTER_ADDRESSES *>(storage.data());
        auto status = GetAdaptersAddresses(AF_UNSPEC, 0, nullptr, adapters, &len);
        if (status == ERROR_BUFFER_OVERFLOW) {
            storage.resize(len);
            adapters = reinterpret_cast<IP_ADAPTER_ADDRESSES *>(storage.data());
            status = GetAdaptersAddresses(AF_UNSPEC, 0, nullptr, adapters, &len);
        }
        if (status != NO_ERROR) return false;
        for (auto a = adapters; a; a = a->Next) {
            if (a->OperStatus != IfOperStatusUp) continue;
            if (conflictingAdapter(*a)) return false;
            auto line = std::string(a->AdapterName) + ":" + std::to_string(a->Ipv4Metric) + ":" + std::to_string(a->Ipv6Metric);
            for (auto d = a->FirstDnsServerAddress; d; d = d->Next) addAddress(line, d->Address.lpSockaddr);
            lines.push_back(line);
        }
        PMIB_IPFORWARD_TABLE2 table = nullptr;
        if (GetIpForwardTable2(AF_UNSPEC, &table) != NO_ERROR) return false;
        std::unique_ptr<MIB_IPFORWARD_TABLE2, decltype(&FreeMibTable)> guard(table, FreeMibTable);
        for (ULONG i = 0; i < table->NumEntries; ++i) {
            const auto &r = table->Table[i];
            auto line = std::to_string(r.InterfaceIndex) + ":" + std::to_string(r.Metric) + ":" +
                        std::to_string(r.DestinationPrefix.PrefixLength) + ":";
            addAddress(line, reinterpret_cast<const SOCKADDR *>(&r.DestinationPrefix.Prefix));
            addAddress(line, reinterpret_cast<const SOCKADDR *>(&r.NextHop));
            lines.push_back(line);
        }
        std::sort(lines.begin(), lines.end());
        return true;
    }
    // RAS may release a failed connection before the next UI poll. Retain the
    // first error, scoped to this dial so late callbacks cannot affect a retry.
    DWORD generation = 0;
    std::atomic<ULONGLONG> notification{0};
    DWORD WINAPI notify(ULONG_PTR id, DWORD, HRASCONN, UINT, RASCONNSTATE, DWORD error, DWORD) {
        if (error) {
            ULONGLONG expected = static_cast<ULONGLONG>(id) << 32;
            notification.compare_exchange_strong(expected, expected | error);
        }
        return TRUE;
    }
    Result fail(Result why, DWORD error = 0) {
        last = why;
        code = error;
        release(vpn);
        return why;
    }
}

bool entries(std::vector<Entry> &out) {
    out.clear();
    const auto path = book();
    if (path.empty()) return false;
    if (GetFileAttributesW(path.c_str()) == INVALID_FILE_ATTRIBUTES)
        return GetLastError() == ERROR_FILE_NOT_FOUND || GetLastError() == ERROR_PATH_NOT_FOUND;
    std::vector<RASENTRYNAMEW> names(1);
    DWORD bytes = sizeof(RASENTRYNAMEW), count = 0;
    names[0].dwSize = bytes;
    auto rc = RasEnumEntriesW(nullptr, path.c_str(), names.data(), &bytes, &count);
    if (rc == ERROR_BUFFER_TOO_SMALL) {
        names.resize(bytes / sizeof(RASENTRYNAMEW) + 1);
        names[0].dwSize = sizeof(RASENTRYNAMEW);
        rc = RasEnumEntriesW(nullptr, path.c_str(), names.data(), &bytes, &count);
    }
    if (rc != ERROR_SUCCESS || count > names.size()) return false;
    for (DWORD i = 0; i < count; ++i) {
        const auto name = names[i].szEntryName;
        DWORD size = 0;
        if (RasGetEntryPropertiesW(path.c_str(), name, nullptr, &size, nullptr, nullptr) != ERROR_BUFFER_TOO_SMALL ||
            size < sizeof(RASENTRYW)) continue;
        std::vector<unsigned char> data(size);
        auto entry = reinterpret_cast<RASENTRYW *>(data.data());
        entry->dwSize = sizeof(RASENTRYW);
        if (RasGetEntryPropertiesW(path.c_str(), name, entry, &size, nullptr, nullptr) != ERROR_SUCCESS ||
            entry->dwType != RASET_Vpn || (entry->dwfOptions & (RASEO_RequirePAP | RASEO_RequireSPAP | RASEO_UseLogonCredentials)) ||
            (entry->dwVpnStrategy != VS_PptpOnly && entry->dwVpnStrategy != VS_L2tpOnly)) continue;
        wchar_t guid[40]{};
        if (!StringFromGUID2(entry->guidId, guid, 40)) continue;
        out.push_back({name, entry->dwVpnStrategy == VS_PptpOnly, guid, entry->szLocalPhoneNumber,
                       entry->dwfOptions, entry->dwfOptions2, entry->dwEncryptionType});
    }
    return true;
}

// Stage under an unpredictable name so an existing entry can never be replaced.
unsigned long createProfile(const std::wstring &name, const std::wstring &host, bool pptp,
                            const std::wstring &user, const std::wstring &password,
                            const std::wstring &key, bool full) {
    if (state != Phase::Idle) return ERROR_BUSY;
    auto clean = [](const std::wstring &s, size_t max) {
        return !s.empty() && s.size() <= max &&
               std::none_of(s.begin(), s.end(), [](wchar_t c) { return c < 32; });
    };
    if (!clean(name, RAS_MaxEntryName) || name.find_first_of(L"[]\\/:*?\"<>|") != name.npos ||
        !clean(host, RAS_MaxPhoneNumber) || host.find_first_not_of(L"abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789-.:") != host.npos ||
        !clean(user, UNLEN) || !clean(password, PWLEN) || (!key.empty() && (pptp || !clean(key, PWLEN))))
        return ERROR_INVALID_PARAMETER;
    const auto path = book();
    if (path.empty()) return ERROR_PATH_NOT_FOUND;
    auto dir = path.substr(0, path.rfind(L'\\'));
    auto status = SHCreateDirectoryExW(nullptr, dir.c_str(), nullptr);
    if (status && status != ERROR_ALREADY_EXISTS && status != ERROR_FILE_EXISTS) return status;
    if (GetFileAttributesW(path.c_str()) != INVALID_FILE_ATTRIBUTES) {
        auto rc = RasValidateEntryNameW(path.c_str(), name.c_str());
        if (rc) return rc;
    }
    GUID id{};
    wchar_t tmp[40]{};
    if (FAILED(CoCreateGuid(&id)) || !StringFromGUID2(id, tmp, 40)) return ERROR_GEN_FAILURE;
    RASENTRYW e{};
    e.dwSize = sizeof(e);
    e.dwType = RASET_Vpn;
    e.dwVpnStrategy = pptp ? VS_PptpOnly : VS_L2tpOnly;
    e.dwfNetProtocols = RASNP_Ip;
    e.dwFramingProtocol = RASFP_Ppp;
    e.dwfOptions = RASEO_RequireMsCHAP2 | (full ? RASEO_RemoteDefaultGateway : 0);
    e.dwEncryptionType = ET_Require;
    if (!key.empty()) e.dwfOptions2 |= RASEO2_UsePreSharedKey;
    wcscpy_s(e.szDeviceType, L"vpn");
    wcscpy_s(e.szDeviceName, pptp ? L"WAN Miniport (PPTP)" : L"WAN Miniport (L2TP)");
    wcscpy_s(e.szLocalPhoneNumber, host.c_str());
    auto rc = RasSetEntryPropertiesW(path.c_str(), tmp, &e, sizeof(e), nullptr, 0);
    if (rc) return rc;
    RASCREDENTIALSW c{};
    c.dwSize = sizeof(c);
    c.dwMask = RASCM_UserName | RASCM_Password;
    wcscpy_s(c.szUserName, user.c_str());
    wcscpy_s(c.szPassword, password.c_str());
    rc = RasSetCredentialsW(path.c_str(), tmp, &c, FALSE);
    SecureZeroMemory(&c, sizeof(c));
    if (!rc && !key.empty()) {
        c.dwSize = sizeof(c);
        c.dwMask = RASCM_PreSharedKey;
        wcscpy_s(c.szPassword, key.c_str());
        rc = RasSetCredentialsW(path.c_str(), tmp, &c, FALSE);
        SecureZeroMemory(&c, sizeof(c));
    }
    if (!rc) rc = RasRenameEntryW(path.c_str(), tmp, name.c_str());
    if (rc && RasDeleteEntryW(path.c_str(), tmp)) return ERROR_CANNOT_WRITE_PHONEBOOK;
    return rc;
}

bool claimCore() {
    if (core != INVALID_HANDLE_VALUE) return true;
    core = lease(false);
    if (core != INVALID_HANDLE_VALUE && recoveryNeeded()) release(core);
    return core != INVALID_HANDLE_VALUE;
}
void releaseCore() { release(core); }
bool reserved() {
    if (vpn != INVALID_HANDLE_VALUE) return true;
    if (core != INVALID_HANDLE_VALUE) return false;
    auto probe = lease(false);
    if (probe == INVALID_HANDLE_VALUE) return true;
    const bool blocked = recoveryNeeded();
    release(probe);
    return blocked;
}
Phase phase() { return state; }
Result result() { return last; }
DWORD errorCode() { return code; }

// Called only under the exclusive lease, also for a single opted-in retry.
static Result startDialLocked(const Entry &entry) {
    std::vector<Entry> current;
    if (!entries(current) || std::find(current.begin(), current.end(), entry) == current.end() ||
        (!entry.pptp && !zeroOrAbsent(HKEY_LOCAL_MACHINE, L"SYSTEM\\CurrentControlSet\\Services\\RasMan\\Parameters", L"ProhibitIpSec")))
        return fail(Result::Policy);
    const auto path = book();
    RASDIALPARAMSW params{};
    params.dwSize = sizeof(params);
    entry.name.copy(params.szEntryName, RAS_MaxEntryName);
    BOOL saved = FALSE;
    auto rc = RasGetEntryDialParamsW(path.c_str(), &params, &saved);
    if (rc || !saved || !params.szUserName[0]) {
        SecureZeroMemory(&params, sizeof(params));
        return fail(Result::MissingCredentials, rc);
    }
    if (!noRas() || !safeProxy() || !marker(true)) {
        SecureZeroMemory(&params, sizeof(params));
        return fail(Result::Busy);
    }
    params.szPhoneNumber[0] = 0;
    params.szCallbackNumber[0] = 0;
    state = Phase::Dialing;
    since = GetTickCount64();
    last = Result::Ok;
    code = 0;
    RASDIALEXTENSIONS options{};
    options.dwSize = sizeof(options);
    options.dwfOptions = RDEOPT_DisableReconnect | RDEOPT_DisableReconnectUI | RDEOPT_DisableConnectedUI;
    if (++generation == 0) ++generation;
    params.dwCallbackId = generation;
    notification.store(static_cast<ULONGLONG>(generation) << 32);
    rc = RasDialW(&options, path.c_str(), &params, 2, reinterpret_cast<void *>(&notify), &owned);
    SecureZeroMemory(&params, sizeof(params));
    if (rc || !owned) {
        code = rc;
        last = Result::Error;
        disconnect();
    }
    return last;
}

Result dial(const Entry &entry, bool retryOnce) {
    if (state != Phase::Idle || core != INVALID_HANDLE_VALUE) return Result::Busy;
    vpn = lease(true);
    if (vpn == INVALID_HANDLE_VALUE) return fail(Result::Busy);
    if (!snapshot(baseline)) return fail(Result::Busy);
    retryArmed = pending = false;
    const auto outcome = startDialLocked(entry);
    if (retryOnce && outcome == Result::Ok) {
        retryEntry = entry;
        retryArmed = true;
    }
    return outcome;
}

bool retryPending() { return pending; }
bool canAcceptNetwork() {
    return state == Phase::Review && !owned && !pending && reviewSince &&
           GetTickCount64() - reviewSince >= 5000;
}
bool acceptNetwork() {
    Lines current;
    if (!canAcceptNetwork() || !snapshot(current) || current != reviewNetwork || !marker(false))
        return false;
    reviewSince = 0;
    reviewNetwork.clear();
    last = Result::Ok;
    code = 0;
    state = Phase::Idle;
    release(vpn);
    return true;
}
void cancelRetry() {
    retryArmed = pending = false;
    if (state == Phase::RetryWait) {
        state = Phase::Stopping;
        last = Result::Ok;
        code = 0;
    }
}
void disconnect() {
    cancelRetry();
    if (state != Phase::Connected && state != Phase::Dialing) return;
    reviewSince = 0;
    reviewNetwork.clear();
    state = Phase::Stopping;
    since = GetTickCount64();
    if (owned) {
        auto rc = RasHangUpW(owned);
        if (rc && rc != ERROR_INVALID_HANDLE && rc != ERROR_NO_CONNECTION && rc != ERROR_ALREADY_DISCONNECTING) {
            code = rc;
            last = Result::Error;
            state = Phase::Review;
        }
    }
}

void poll() {
    if (state == Phase::Idle) return;
    RASCONNSTATUSW info{};
    info.dwSize = sizeof(info);
    const DWORD rc = owned ? RasGetConnectStatusW(owned, &info) : ERROR_INVALID_HANDLE;
    const auto elapsed = GetTickCount64() - since;
    if (state == Phase::Stopping || state == Phase::Review || state == Phase::RetryWait) {
        if (elapsed > 30000) cancelRetry();
        if (rc == ERROR_INVALID_HANDLE || rc == ERROR_NO_CONNECTION) {
            owned = nullptr;
            Lines after;
            const bool safe = snapshot(after);
            const bool restored = safe && after == baseline;
            if (!safe || restored) {
                reviewSince = 0;
            } else if (state == Phase::Review && (!reviewSince || reviewNetwork != after)) {
                reviewSince = GetTickCount64();
                reviewNetwork = after;
            }
            if (!restored && state == Phase::RetryWait) cancelRetry();
            if (restored && pending) {
                if (state != Phase::RetryWait) {
                    stableSince = GetTickCount64();
                    state = Phase::RetryWait;
                } else if (GetTickCount64() - stableSince >= 6000 && marker(false)) {
                    pending = false;
                    state = Phase::Idle;
                    startDialLocked(retryEntry);
                }
                return;
            }
            if (restored && marker(false)) {
                state = Phase::Idle;
                release(vpn);
                return;
            }
        }
        if (elapsed > 15000) {
            cancelRetry();
            state = Phase::Review;
            last = Result::Changed;
        }
        return;
    }
    if (rc || info.dwError || info.rasconnstate == RASCS_Disconnected) {
        last = Result::Error;
        const auto firstError = static_cast<DWORD>(notification.load());
        code = firstError ? firstError : (rc ? rc : info.dwError);
        const bool retry = retryArmed && state == Phase::Connected &&
            (code == ERROR_INVALID_HANDLE || code == ERROR_NO_CONNECTION || code == 0 ||
             code == ERROR_PORT_DISCONNECTED || code == ERROR_REMOTE_DISCONNECTION);
        disconnect();
        pending = retry && state == Phase::Stopping;
    } else if (info.rasconnstate == RASCS_Connected) {
        state = Phase::Connected;
    } else if (elapsed > 60000) {
        last = Result::Timeout;
        disconnect();
    }
}
void shutdown() {
    disconnect();
    for (int i = 0; i < 60 && state == Phase::Stopping; ++i) {
        poll();
        if (state == Phase::Stopping) Sleep(50);
    }
}
} // namespace NativeVpn
