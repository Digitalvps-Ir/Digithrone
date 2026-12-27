#include "include/sys/SystemProxy.hpp"

#include <QMutex>
#include <QDir>
#include <QFile>
#include <QJsonArray>
#include <QJsonDocument>
#include <QJsonObject>
#include <QSaveFile>
#include <QStandardPaths>
#include <QStringList>

#include <map>
#include <optional>
#include <string>
#include <vector>

#include <windows.h>
#include <dpapi.h>
#include <wininet.h>
#include <ras.h>
#include <raserror.h>

namespace {
    QMutex proxyMutex;

    struct ProxySnapshot {
        DWORD originalFlags;
        std::wstring originalServer;
        std::wstring appliedServer;
        std::wstring pendingServer;
    };

    // Only connections changed by this process; "" is the LAN settings.
    std::map<std::wstring, ProxySnapshot> proxiedConnections;

    std::optional<quint64> processBirth(DWORD pid) {
        HANDLE process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, FALSE, pid);
        if (!process) return std::nullopt;
        FILETIME created{}, exited{}, kernel{}, user{};
        const bool ok = GetProcessTimes(process, &created, &exited, &kernel, &user);
        CloseHandle(process);
        if (!ok) return std::nullopt;
        ULARGE_INTEGER value{};
        value.LowPart = created.dwLowDateTime;
        value.HighPart = created.dwHighDateTime;
        return value.QuadPart;
    }

    QString journalDirectory() {
        return QStandardPaths::writableLocation(QStandardPaths::AppLocalDataLocation) + "/proxy-recovery";
    }

    QString ownJournalPath() {
        const auto birth = processBirth(GetCurrentProcessId());
        if (!birth) return {};
        return journalDirectory() + QString("/%1-%2.bin").arg(GetCurrentProcessId()).arg(*birth);
    }

    // The original proxy value may contain credentials. Never write it without per-user DPAPI encryption.
    bool saveJournal(const QString &path, DWORD pid, quint64 birth,
                     const std::map<std::wstring, ProxySnapshot> &snapshots, QString *error) {
        if (path.isEmpty()) { *error = QStringLiteral("Cannot identify the proxy recovery journal"); return false; }
        if (snapshots.empty()) {
            if (QFile::exists(path) && !QFile::remove(path)) {
                *error = QStringLiteral("Cannot remove the proxy recovery journal");
                return false;
            }
            return true;
        }
        if (!QDir().mkpath(journalDirectory())) {
            *error = QStringLiteral("Cannot create the proxy recovery directory");
            return false;
        }
        QJsonArray connections;
        for (const auto &[name, value] : snapshots) {
            connections.append(QJsonObject{
                {"name", QString::fromStdWString(name)},
                {"flags", static_cast<int>(value.originalFlags)},
                {"original", QString::fromStdWString(value.originalServer)},
                {"applied", QString::fromStdWString(value.appliedServer)},
                {"pending", QString::fromStdWString(value.pendingServer)},
            });
        }
        QByteArray plain = QJsonDocument(QJsonObject{
            {"version", 1}, {"pid", static_cast<int>(pid)},
            {"birth", QString::number(birth)}, {"connections", connections},
        }).toJson(QJsonDocument::Compact);
        DATA_BLOB input{static_cast<DWORD>(plain.size()), reinterpret_cast<BYTE *>(plain.data())};
        DATA_BLOB encrypted{};
        const bool protectedOk = CryptProtectData(&input, L"DigiThrone proxy recovery", nullptr, nullptr,
                                                  nullptr, CRYPTPROTECT_UI_FORBIDDEN, &encrypted);
        plain.fill(0);
        if (!protectedOk) { *error = QStringLiteral("Cannot encrypt the proxy recovery journal"); return false; }
        QSaveFile file(path);
        const bool opened = file.open(QIODevice::WriteOnly);
        const bool written = opened && file.write(reinterpret_cast<const char *>(encrypted.pbData), encrypted.cbData)
                                      == static_cast<qint64>(encrypted.cbData);
        LocalFree(encrypted.pbData);
        if (!written || !file.commit()) {
            *error = QStringLiteral("Cannot save the proxy recovery journal");
            return false;
        }
        return true;
    }

    std::optional<std::map<std::wstring, ProxySnapshot>> loadJournal(const QString &path, DWORD *pid,
                                                                      quint64 *birth, QString *error) {
        QFile file(path);
        if (!file.open(QIODevice::ReadOnly)) { *error = QStringLiteral("Cannot read proxy recovery journal"); return std::nullopt; }
        QByteArray encrypted = file.readAll();
        DATA_BLOB input{static_cast<DWORD>(encrypted.size()), reinterpret_cast<BYTE *>(encrypted.data())};
        DATA_BLOB plain{};
        if (!CryptUnprotectData(&input, nullptr, nullptr, nullptr, nullptr, CRYPTPROTECT_UI_FORBIDDEN, &plain)) {
            *error = QStringLiteral("Cannot decrypt proxy recovery journal");
            return std::nullopt;
        }
        QJsonParseError parseError{};
        const auto doc = QJsonDocument::fromJson(QByteArray(reinterpret_cast<const char *>(plain.pbData),
                                                            static_cast<qsizetype>(plain.cbData)), &parseError);
        SecureZeroMemory(plain.pbData, plain.cbData);
        LocalFree(plain.pbData);
        const auto obj = doc.object();
        bool validBirth = false;
        const auto parsedBirth = obj.value("birth").toString().toULongLong(&validBirth);
        if (parseError.error != QJsonParseError::NoError || obj.value("version").toInt() != 1 ||
            !validBirth || !obj.value("connections").isArray() || obj.value("pid").toInt() <= 0) {
            *error = QStringLiteral("Invalid proxy recovery journal");
            return std::nullopt;
        }
        *pid = static_cast<DWORD>(obj.value("pid").toInt());
        *birth = parsedBirth;
        std::map<std::wstring, ProxySnapshot> snapshots;
        for (const auto &entry : obj.value("connections").toArray()) {
            const auto row = entry.toObject();
            if (!row.contains("name") || !row.contains("flags") || !row.contains("original") ||
                !row.contains("applied") || row.value("applied").toString().isEmpty()) {
                *error = QStringLiteral("Invalid proxy recovery entry");
                return std::nullopt;
            }
            snapshots[row.value("name").toString().toStdWString()] = {
                static_cast<DWORD>(row.value("flags").toInt()), row.value("original").toString().toStdWString(),
                row.value("applied").toString().toStdWString(), row.value("pending").toString().toStdWString(),
            };
        }
        return snapshots;
    }

    bool ownerStillRunning(DWORD pid, quint64 birth) {
        HANDLE process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION | SYNCHRONIZE, FALSE, pid);
        if (!process) return GetLastError() != ERROR_INVALID_PARAMETER;
        FILETIME created{}, exited{}, kernel{}, user{};
        const bool known = GetProcessTimes(process, &created, &exited, &kernel, &user);
        const auto wait = WaitForSingleObject(process, 0);
        CloseHandle(process);
        if (!known || wait == WAIT_FAILED) return true; // An inaccessible live process must not lose its proxy.
        ULARGE_INTEGER value{};
        value.LowPart = created.dwLowDateTime;
        value.HighPart = created.dwHighDateTime;
        return value.QuadPart == birth && wait == WAIT_TIMEOUT;
    }

    // WinINet keeps separate settings for the LAN and for every dial-up/PPPoE/VPN connectoid, and uses the active one's.
    std::vector<std::wstring> proxyConnectionNames(QStringList &errors) {
        std::vector<std::wstring> names{std::wstring()};
        DWORD bytes = 0;
        DWORD count = 0;
        std::vector<RASENTRYNAMEW> entries;
        DWORD ret = RasEnumEntriesW(nullptr, nullptr, nullptr, &bytes, &count);
        if (ret == ERROR_BUFFER_TOO_SMALL) {
            entries.resize(bytes / sizeof(RASENTRYNAMEW) + 1);
            entries[0].dwSize = sizeof(RASENTRYNAMEW);
            bytes = static_cast<DWORD>(entries.size() * sizeof(RASENTRYNAMEW));
            ret = RasEnumEntriesW(nullptr, nullptr, entries.data(), &bytes, &count);
        }
        if (ret != ERROR_SUCCESS) {
            errors << QString("RasEnumEntries failed (%1), only the LAN settings were changed").arg(ret);
            return names;
        }
        for (DWORD i = 0; i < count; ++i) names.emplace_back(entries[i].szEntryName);
        return names;
    }

    INTERNET_PER_CONN_OPTION_LISTW connectionOptionList(std::wstring &connection, INTERNET_PER_CONN_OPTIONW *options, DWORD count) {
        INTERNET_PER_CONN_OPTION_LISTW list{};
        list.dwSize = sizeof(list);
        list.pszConnection = connection.empty() ? nullptr : connection.data();
        list.dwOptionCount = count;
        list.pOptions = options;
        return list;
    }

    bool setConnectionOptions(std::wstring connection, INTERNET_PER_CONN_OPTIONW *options, DWORD count) {
        auto list = connectionOptionList(connection, options, count);
        return InternetSetOptionW(nullptr, INTERNET_OPTION_PER_CONNECTION_OPTION, &list, sizeof(list));
    }

    // Microsoft: query FLAGS_UI first, fall back to FLAGS, and restore with FLAGS.
    std::optional<DWORD> connectionFlags(std::wstring connection) {
        for (const DWORD which : {DWORD(INTERNET_PER_CONN_FLAGS_UI), DWORD(INTERNET_PER_CONN_FLAGS)}) {
            INTERNET_PER_CONN_OPTIONW option{};
            option.dwOption = which;
            auto list = connectionOptionList(connection, &option, 1);
            DWORD size = sizeof(list);
            if (InternetQueryOptionW(nullptr, INTERNET_OPTION_PER_CONNECTION_OPTION, &list, &size)) {
                return option.Value.dwValue;
            }
        }
        return std::nullopt;
    }

    std::optional<std::wstring> connectionProxyServer(std::wstring connection) {
        INTERNET_PER_CONN_OPTIONW option{};
        option.dwOption = INTERNET_PER_CONN_PROXY_SERVER;
        auto list = connectionOptionList(connection, &option, 1);
        DWORD size = sizeof(list);
        if (!InternetQueryOptionW(nullptr, INTERNET_OPTION_PER_CONNECTION_OPTION, &list, &size)) {
            return std::nullopt;
        }
        std::wstring server = option.Value.pszValue ? option.Value.pszValue : L"";
        if (option.Value.pszValue) GlobalFree(option.Value.pszValue);
        return server;
    }

    void announceProxyChange() {
        InternetSetOptionW(nullptr, INTERNET_OPTION_SETTINGS_CHANGED, nullptr, 0);
        InternetSetOptionW(nullptr, INTERNET_OPTION_PROXY_SETTINGS_CHANGED, nullptr, 0);
        InternetSetOptionW(nullptr, INTERNET_OPTION_REFRESH, nullptr, 0);
    }

    QString connectionLabel(const std::wstring &connection) {
        return connection.empty() ? QStringLiteral("LAN") : QString::fromStdWString(connection);
    }

    std::wstring proxyServerString(const QString &host, int port, QString format) {
        // "http" and "socks" are what the setting held before it became a template.
        if (format == "http") format = "http://{ip}:{port}";
        else if (format == "socks") format = "socks={ip}:{port}";
        else if (!format.contains("{port}")) format = "{ip}:{port}";
        const QString ip = host.contains(':') ? QString("[%1]").arg(host) : host;
        return format.replace("{ip}", ip).replace("{port}", QString::number(port)).toStdWString();
    }
}

QString SystemProxy_Apply(const QString &host, int port, const QString &windowsFormat) {
    QMutexLocker lock(&proxyMutex);
    QStringList errors;
    auto server = proxyServerString(host, port, windowsFormat);
    const auto path = ownJournalPath();
    const auto birth = processBirth(GetCurrentProcessId());
    if (path.isEmpty() || !birth) return QStringLiteral("Cannot identify this process for System Proxy recovery");
    for (const auto &connection : proxyConnectionNames(errors)) {
        const auto flags = connectionFlags(connection);
        const auto previousServer = connectionProxyServer(connection);
        if (!flags || !previousServer) {
            errors << QString("%1: unable to read the existing proxy settings; left unchanged").arg(connectionLabel(connection));
            continue;
        }
        const auto owned = proxiedConnections.find(connection);
        if (owned != proxiedConnections.end() &&
            (*flags != (PROXY_TYPE_DIRECT | PROXY_TYPE_PROXY) || *previousServer != owned->second.appliedServer)) {
            errors << QString("%1: the proxy changed outside DigiThrone; left unchanged").arg(connectionLabel(connection));
            continue;
        }
        const auto before = proxiedConnections;
        if (owned == proxiedConnections.end()) {
            proxiedConnections[connection] = ProxySnapshot{*flags, *previousServer, server, {}};
        } else {
            proxiedConnections[connection].pendingServer = server;
        }
        QString journalError;
        if (!saveJournal(path, GetCurrentProcessId(), *birth, proxiedConnections, &journalError)) {
            proxiedConnections = before;
            errors << QString("%1: %2; left unchanged").arg(connectionLabel(connection), journalError);
            continue;
        }
        INTERNET_PER_CONN_OPTIONW options[2]{};
        options[0].dwOption = INTERNET_PER_CONN_FLAGS;
        options[0].Value.dwValue = PROXY_TYPE_DIRECT | PROXY_TYPE_PROXY;
        options[1].dwOption = INTERNET_PER_CONN_PROXY_SERVER;
        options[1].Value.pszValue = server.data();
        if (setConnectionOptions(connection, options, 2)) {
            // A port change keeps the original snapshot. The pre-write covers a crash on either side of WinINet.
            proxiedConnections[connection].appliedServer = server;
            proxiedConnections[connection].pendingServer.clear();
            if (!saveJournal(path, GetCurrentProcessId(), *birth, proxiedConnections, &journalError))
                errors << QString("%1: %2; recovery will use the pending entry").arg(connectionLabel(connection), journalError);
        } else {
            const auto code = GetLastError();
            proxiedConnections = before;
            if (!saveJournal(path, GetCurrentProcessId(), *birth, proxiedConnections, &journalError))
                errors << QString("%1: %2").arg(connectionLabel(connection), journalError);
            errors << QString("%1: InternetSetOption failed (%2)").arg(connectionLabel(connection)).arg(code);
        }
    }
    announceProxyChange();
    return errors.join("; ");
}

QString SystemProxy_Clear() {
    QMutexLocker lock(&proxyMutex);
    if (proxiedConnections.empty()) return {};
    QStringList errors;
    for (auto it = proxiedConnections.begin(); it != proxiedConnections.end();) {
        const auto flags = connectionFlags(it->first);
        const auto server = connectionProxyServer(it->first);
        if (!flags || !server) {
            errors << QString("%1: unable to read the current proxy settings; left unchanged").arg(connectionLabel(it->first));
            ++it;
            continue;
        }
        // Another application or the user may have taken over. Never undo their changes.
        if (*flags != (PROXY_TYPE_DIRECT | PROXY_TYPE_PROXY) || *server != it->second.appliedServer) {
            it = proxiedConnections.erase(it);
            continue;
        }
        INTERNET_PER_CONN_OPTIONW options[2]{};
        options[0].dwOption = INTERNET_PER_CONN_FLAGS;
        options[0].Value.dwValue = it->second.originalFlags;
        options[1].dwOption = INTERNET_PER_CONN_PROXY_SERVER;
        options[1].Value.pszValue = it->second.originalServer.data();
        if (setConnectionOptions(it->first, options, 2)) {
            it = proxiedConnections.erase(it);
        } else {
            const auto code = GetLastError();
            errors << QString("%1: InternetSetOption failed (%2)").arg(connectionLabel(it->first)).arg(code);
            ++it;
        }
    }
    if (const auto birth = processBirth(GetCurrentProcessId())) {
        QString journalError;
        if (!saveJournal(ownJournalPath(), GetCurrentProcessId(), *birth, proxiedConnections, &journalError))
            errors << journalError;
    }
    announceProxyChange();
    return errors.join("; ");
}

QString SystemProxy_Recover() {
    QMutexLocker lock(&proxyMutex);
    QStringList errors;
    QDir directory(journalDirectory());
    if (!directory.exists()) return {};
    for (const auto &file : directory.entryInfoList({QStringLiteral("*.bin")}, QDir::Files | QDir::NoSymLinks)) {
        DWORD pid = 0;
        quint64 birth = 0;
        QString error;
        auto entries = loadJournal(file.absoluteFilePath(), &pid, &birth, &error);
        if (!entries) { errors << QString("%1: %2").arg(file.fileName(), error); continue; }
        const QString expected = QString("%1-%2.bin").arg(pid).arg(birth);
        if (expected != file.fileName()) { errors << QString("%1: journal owner mismatch").arg(file.fileName()); continue; }
        if (ownerStillRunning(pid, birth)) continue;
        for (auto it = entries->begin(); it != entries->end();) {
            const auto flags = connectionFlags(it->first);
            const auto current = connectionProxyServer(it->first);
            if (!flags || !current) {
                errors << QString("%1: unable to inspect a stale proxy setting").arg(connectionLabel(it->first));
                ++it;
                continue;
            }
            const auto &snapshot = it->second;
            if (*flags != (PROXY_TYPE_DIRECT | PROXY_TYPE_PROXY) ||
                (*current != snapshot.appliedServer && *current != snapshot.pendingServer)) {
                // A user or another app has taken ownership. Never overwrite it.
                it = entries->erase(it);
                continue;
            }
            INTERNET_PER_CONN_OPTIONW options[2]{};
            options[0].dwOption = INTERNET_PER_CONN_FLAGS;
            options[0].Value.dwValue = snapshot.originalFlags;
            options[1].dwOption = INTERNET_PER_CONN_PROXY_SERVER;
            options[1].Value.pszValue = const_cast<wchar_t *>(snapshot.originalServer.c_str());
            if (!setConnectionOptions(it->first, options, 2)) {
                errors << QString("%1: failed to restore a stale proxy setting (%2)")
                              .arg(connectionLabel(it->first)).arg(GetLastError());
                ++it;
            } else {
                it = entries->erase(it);
            }
        }
        if (!saveJournal(file.absoluteFilePath(), pid, birth, *entries, &error)) errors << error;
    }
    announceProxyChange();
    return errors.join("; ");
}
