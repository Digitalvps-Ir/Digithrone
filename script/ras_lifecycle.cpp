// Disposable phonebook only. Default mode stubs the RAS transport. --loopback uses Windows RAS.
#include <winsock2.h>
#include <windows.h>
#include <ras.h>
#include <raserror.h>
#include <string>
#include <cstdio>
#include <cstdlib>
#define CHECK(x) do { if (!(x)) { std::printf("FAIL line %d\n", __LINE__); std::exit(1); } } while (0)
static bool gone, realTransport, missing, reject, delayed, ended;
static DWORD hangups, reported;
static RASCONNSTATE progress;
static std::wstring testPhonebook;
static HRASCONN fake = reinterpret_cast<HRASCONN>(static_cast<ULONG_PTR>(47));
static DWORD savedParams(LPCWSTR path, LPRASDIALPARAMSW p, LPBOOL saved) {
    CHECK(testPhonebook == path);
    *saved = !missing;
    wcscpy_s(p->szUserName, L"disposable");
    return 0;
}
static DWORD startDial(LPRASDIALEXTENSIONS opts, LPCWSTR path, LPRASDIALPARAMSW p, DWORD type, LPVOID callback, LPHRASCONN h) {
    CHECK(testPhonebook == path && *h == nullptr && (opts->dwfOptions & RDEOPT_DisableReconnect));
    CHECK(type == 2 && callback && p->dwCallbackId);
    if (realTransport) return RasDialW(opts, path, p, type, callback, h);
    ended = false;
    *h = fake;
    return reject ? ERROR_ACCESS_DENIED : 0;
}
static DWORD hang(HRASCONN h) {
    ++hangups;
    if (realTransport) return RasHangUpW(h);
    CHECK(h == fake && !ended);
    ended = true;
    if (gone) return ERROR_NO_CONNECTION;
    return 0;
}
static DWORD statusOf(HRASCONN h, LPRASCONNSTATUSW info) {
    if (realTransport) return RasGetConnectStatusW(h, info);
    CHECK(h == fake);
    if (ended && !delayed) return gone ? ERROR_NO_CONNECTION : ERROR_INVALID_HANDLE;
    info->rasconnstate = progress;
    info->dwError = reported;
    return 0;
}
#define DT_TEST_PHONEBOOK
#define RasGetEntryDialParamsW savedParams
#define RasDialW startDial
#define RasHangUpW hang
#define RasGetConnectStatusW statusOf
#include "src/sys/windows/NativeVpn.cpp"

int main(int argc, char **argv) {
    using namespace NativeVpn;
    realTransport = argc == 2 && std::string(argv[1]) == "--loopback";
    wchar_t temp[MAX_PATH]{}, dir[MAX_PATH]{};
    CHECK(GetTempPathW(MAX_PATH, temp) && GetTempFileNameW(temp, L"dtv", 0, dir));
    CHECK(DeleteFileW(dir) && CreateDirectoryW(dir, nullptr));
    testPhonebook = std::wstring(dir) + L"\\isolated.pbk";
    for (bool pptp : {true,false}) {
        RASENTRYW e{};
        e.dwSize = sizeof(e);
        e.dwType = RASET_Vpn;
        e.dwVpnStrategy = pptp ? VS_PptpOnly : VS_L2tpOnly;
        e.dwfNetProtocols = RASNP_Ip;
        e.dwFramingProtocol = RASFP_Ppp;
        e.dwfOptions = RASEO_RequireMsCHAP2;
        e.dwEncryptionType = ET_Require;
        wcscpy_s(e.szDeviceType, L"vpn");
        wcscpy_s(e.szDeviceName, pptp ? L"WAN Miniport (PPTP)" : L"WAN Miniport (L2TP)");
        wcscpy_s(e.szLocalPhoneNumber, L"127.0.0.1");
        auto rc = RasSetEntryPropertiesW(testPhonebook.c_str(), pptp ? L"Lab PPTP" : L"Lab L2TP", &e, sizeof(e), nullptr, 0);
        if (rc) std::printf("phonebook setup failed: %lu\n",rc);
        CHECK(rc == 0);
    }
    std::vector<Entry> list;
    CHECK(entries(list) && list.size()==2 && list[0].pptp != list[1].pptp);
    for (const auto &item : list) {
        std::printf("%s: ",item.pptp ? "PPTP" : "L2TP/IPsec");
        missing = true;
        CHECK(dial(item) == Result::MissingCredentials && !reserved());
        missing = false;
        if (realTransport) {
            auto rc = dial(item);
            CHECK(rc == Result::Ok || rc == Result::Error);
            for (int i=0;i<100 && phase()==Phase::Dialing;++i) { Sleep(50);poll(); }
            CHECK(phase()!=Phase::Connected);
            std::printf("loopback outcome %d RAS %lu; ",int(phase()),errorCode());
            disconnect();
            for (int i=0;i<300 && phase()==Phase::Stopping;++i) { Sleep(50);poll(); }
            CHECK(phase()==Phase::Idle && !reserved());
            std::puts("cleanup PASS");
            continue;
        }
        for (int i=0;i<8;++i) {
            DWORD before = hangups;
            progress = RASCS_OpenPort;
            gone = i==7;
            reject = i==0;
            reported = i==1 ? 691 : 0;
            delayed = i==2;
            CHECK(dial(item)==(reject ? Result::Error : Result::Ok));
            notify(generation - 1, 0, fake, 0, RASCS_Disconnected, 619, 0);
            CHECK(static_cast<DWORD>(notification.load()) == 0);
            if (i == 1) {
                notify(generation, 0, fake, 0, RASCS_Disconnected, 691, 0);
                notify(generation, 0, fake, 0, RASCS_Disconnected, 618, 0);
                reported = 618;
            }
            CHECK(reserved() && !claimCore() && dial(item)==Result::Busy);
            if (i==3) since -= 61000;
            if (i>=4) progress = RASCS_Connected;
            poll();
            if (i>=4) CHECK(phase()==Phase::Connected && !claimCore());
            if (i == 1) CHECK(errorCode() == 691);
            if (i==5) baseline.push_back("simulated external change");
            if (i==6) shutdown();
            disconnect();
            disconnect();
            CHECK(hangups==before+1);
            poll();
            if (delayed) {
                CHECK(phase()==Phase::Stopping && !claimCore());
                delayed=false;
                poll();
            }
            if (i==5) {
                since -= 16000;
                poll();
                CHECK(phase()==Phase::Review && !claimCore());
                baseline.pop_back();
                poll();
            }
            CHECK(phase()==Phase::Idle && claimCore());
            releaseCore();
        }
        std::puts("8 simulated lifecycle cases + missing credentials PASS");
        for (int scenario = 0; scenario < 8; ++scenario) {
            reject = delayed = gone = false;
            reported = 0;
            progress = RASCS_Connected;
            CHECK(dial(item, true) == Result::Ok);
            const auto first = generation;
            if (scenario != 1) {
                poll();
                CHECK(phase() == Phase::Connected);
            }
            if (scenario == 0) disconnect();
            else {
                reported = scenario == 2 ? 691 : ERROR_PORT_DISCONNECTED;
                poll();
                reported = 0;
            }
            poll();
            if (scenario < 3) {
                CHECK(!retryPending() && phase() == Phase::Idle && first == generation);
                continue;
            }
            CHECK(phase() == Phase::RetryWait && retryPending() && !claimCore());
            poll();
            CHECK(generation == first);
            if (scenario == 3) disconnect();
            if (scenario == 4) since -= 31000;
            if (scenario == 5) retryEntry.server += L".changed";
            if (scenario == 6) baseline.push_back("changed during retry wait");
            stableSince -= 6100;
            poll();
            if (scenario == 6) {
                CHECK(!retryPending() && !claimCore());
                baseline.pop_back();
                poll();
            }
            if (scenario == 7) {
                CHECK(phase() == Phase::Dialing && generation == first + 1);
                poll();
                CHECK(phase() == Phase::Connected);
                reported = ERROR_PORT_DISCONNECTED;
                poll();
                poll();
                CHECK(generation == first + 1);
            } else CHECK(first == generation);
            CHECK(phase() == Phase::Idle && !reserved() && !retryPending());
        }
        std::puts("PASS: one retry only, no retry after manual stop, authentication, cancellation, timeout, profile or network change");
        CHECK(!acceptNetwork());
        reported = 0;
        CHECK(dial(item, true) == Result::Ok);
        progress = RASCS_Connected;
        poll();
        CHECK(!acceptNetwork());
        disconnect();
        baseline.push_back("permanent DHCP change");
        since -= 16000;
        poll();
        poll();
        CHECK(phase() == Phase::Review && !acceptNetwork() && !claimCore());
        reviewSince -= 5100;
        reviewNetwork.push_back("changed during confirmation");
        CHECK(!acceptNetwork());
        poll();
        CHECK(!canAcceptNetwork());
        reviewSince -= 5100;
        CHECK(acceptNetwork() && phase() == Phase::Idle && !reserved());
        std::puts("PASS: explicit network acknowledgement requires stable routes and no live VPN");
    }
    CHECK(DeleteFileW(testPhonebook.c_str()));
    RemoveDirectoryW(dir);
}
