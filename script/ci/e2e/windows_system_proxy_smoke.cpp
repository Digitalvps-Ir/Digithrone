#include "include/sys/SystemProxy.hpp"

#include <QCoreApplication>
#include <QProcess>
#include <QString>
#include <windows.h>
#include <wininet.h>

#include <cstdio>
#include <optional>
#include <string>

namespace {
struct ProxyState {
    DWORD flags;
    std::wstring server;
};

std::optional<ProxyState> readLan() {
    DWORD flags = 0;
    bool gotFlags = false;
    for (DWORD which : {DWORD(INTERNET_PER_CONN_FLAGS_UI), DWORD(INTERNET_PER_CONN_FLAGS)}) {
        INTERNET_PER_CONN_OPTIONW option{};
        option.dwOption = which;
        INTERNET_PER_CONN_OPTION_LISTW list{};
        list.dwSize = sizeof(list);
        list.dwOptionCount = 1;
        list.pOptions = &option;
        DWORD size = sizeof(list);
        if (InternetQueryOptionW(nullptr, INTERNET_OPTION_PER_CONNECTION_OPTION, &list, &size)) {
            flags = option.Value.dwValue;
            gotFlags = true;
            break;
        }
    }
    if (!gotFlags) return std::nullopt;
    INTERNET_PER_CONN_OPTIONW option{};
    option.dwOption = INTERNET_PER_CONN_PROXY_SERVER;
    INTERNET_PER_CONN_OPTION_LISTW list{};
    list.dwSize = sizeof(list);
    list.dwOptionCount = 1;
    list.pOptions = &option;
    DWORD size = sizeof(list);
    if (!InternetQueryOptionW(nullptr, INTERNET_OPTION_PER_CONNECTION_OPTION, &list, &size)) return std::nullopt;
    std::wstring server = option.Value.pszValue ? option.Value.pszValue : L"";
    if (option.Value.pszValue) GlobalFree(option.Value.pszValue);
    return ProxyState{flags, server};
}

bool writeLan(const ProxyState &state) {
    INTERNET_PER_CONN_OPTIONW options[2]{};
    options[0].dwOption = INTERNET_PER_CONN_FLAGS;
    options[0].Value.dwValue = state.flags;
    options[1].dwOption = INTERNET_PER_CONN_PROXY_SERVER;
    options[1].Value.pszValue = const_cast<wchar_t *>(state.server.c_str());
    INTERNET_PER_CONN_OPTION_LISTW list{};
    list.dwSize = sizeof(list);
    list.dwOptionCount = 2;
    list.pOptions = options;
    const bool ok = InternetSetOptionW(nullptr, INTERNET_OPTION_PER_CONNECTION_OPTION, &list, sizeof(list));
    InternetSetOptionW(nullptr, INTERNET_OPTION_SETTINGS_CHANGED, nullptr, 0);
    InternetSetOptionW(nullptr, INTERNET_OPTION_REFRESH, nullptr, 0);
    return ok;
}

bool check(const char *label, DWORD flags, const std::wstring &server) {
    const auto now = readLan();
    if (!now || now->flags != flags || now->server != server) {
        std::fprintf(stderr, "%s failed\n", label);
        return false;
    }
    return true;
}

struct Restore {
    ProxyState initial;
    ~Restore() { writeLan(initial); }
};
}

int main(int argc, char **argv) {
    QCoreApplication app(argc, argv);
    if (app.arguments().contains(QStringLiteral("--crash-child"))) {
        if (!SystemProxy_Apply(QStringLiteral("127.0.0.1"), 10808, QStringLiteral("{ip}:{port}")).isEmpty()) return 20;
        std::puts("ready");
        std::fflush(stdout);
        Sleep(INFINITE);
        return 21;
    }
    const auto initial = readLan();
    if (!initial) return 1;
    Restore restore{*initial};
    constexpr DWORD manual = PROXY_TYPE_DIRECT | PROXY_TYPE_PROXY;
    const std::wstring previous = L"127.0.0.1:29901";
    if (!writeLan({manual, previous})) return 2;
    if (!SystemProxy_Apply(QStringLiteral("127.0.0.1"), 10808, QStringLiteral("{ip}:{port}")).isEmpty()) return 3;
    if (!check("apply over manual proxy", manual, L"127.0.0.1:10808")) return 4;
    if (!SystemProxy_Clear().isEmpty()) return 5;
    if (!check("restore manual proxy", manual, previous)) return 6;

    if (!writeLan({PROXY_TYPE_DIRECT, L""})) return 7;
    if (!SystemProxy_Apply(QStringLiteral("127.0.0.1"), 10808, QStringLiteral("{ip}:{port}")).isEmpty()) return 8;
    if (!SystemProxy_Clear().isEmpty()) return 9;
    if (!check("restore empty proxy", PROXY_TYPE_DIRECT, L"")) return 10;

    if (!SystemProxy_Apply(QStringLiteral("127.0.0.1"), 10808, QStringLiteral("{ip}:{port}")).isEmpty()) return 11;
    if (!writeLan({manual, L"127.0.0.1:29902"})) return 12;
    if (SystemProxy_Apply(QStringLiteral("127.0.0.1"), 10809, QStringLiteral("{ip}:{port}")).isEmpty()) return 13;
    if (!check("preserve external takeover on reapply", manual, L"127.0.0.1:29902")) return 14;
    if (!SystemProxy_Clear().isEmpty()) return 15;
    if (!check("preserve external takeover on clear", manual, L"127.0.0.1:29902")) return 16;
    auto crashChild = []() {
        QProcess child;
        child.start(QCoreApplication::applicationFilePath(), {QStringLiteral("--crash-child")});
        if (!child.waitForReadyRead(10000) || !child.readAllStandardOutput().contains("ready")) return false;
        if (!check("child applied proxy", manual, L"127.0.0.1:10808")) return false;
        // A live owner must be left alone, even if a second instance starts.
        if (!SystemProxy_Recover().isEmpty() || !check("live owner retained", manual, L"127.0.0.1:10808")) return false;
        child.kill();
        return child.waitForFinished(10000);
    };

    if (!writeLan({manual, previous}) || !crashChild()) return 17;
    if (!SystemProxy_Recover().isEmpty()) return 18;
    if (!check("crash recovery restored previous proxy", manual, previous)) return 19;

    if (!writeLan({manual, previous}) || !crashChild()) return 22;
    if (!writeLan({manual, L"127.0.0.1:29903"})) return 23;
    if (!SystemProxy_Recover().isEmpty()) return 24;
    if (!check("crash recovery preserved external takeover", manual, L"127.0.0.1:29903")) return 25;
    return writeLan(*initial) ? 0 : 26;
}
