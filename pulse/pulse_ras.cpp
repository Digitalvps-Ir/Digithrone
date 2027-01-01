#include <winsock2.h>
#include <windows.h>
#include <ras.h>
#include <algorithm>
#include "include/sys/NativeVpn.hpp"

namespace v = NativeVpn;
static std::vector<v::Entry> items;
#define API extern "C" __declspec(dllexport)
API int vpn_count() {
    try { return v::entries(items) ? static_cast<int>(items.size()) : -1; }
    catch (...) { items.clear(); return -1; }
}
API const wchar_t* vpn_name(unsigned n) { return n < items.size() ? items[n].name.c_str() : nullptr; }
API int vpn_pptp(unsigned n) { return n < items.size() && items[n].pptp; }
API int vpn_connect(unsigned n) {
    if (n >= items.size()) return -1;
    return static_cast<int>(v::dial(items[n]));
}
API unsigned long vpn_create(const wchar_t* name, const wchar_t* server, int pptp,
    const wchar_t* username, const wchar_t* password, const wchar_t* key, int full) {
    return v::createProfile(name,server,pptp!=0,username,password,key,full!=0);
}
API int vpn_active() {
    RASCONNW conn{};
    conn.dwSize=sizeof(conn);
    DWORD size=sizeof(conn), count=0;
    return RasEnumConnectionsW(&conn,&size,&count)!=ERROR_SUCCESS || count!=0;
}
API int vpn_phase() { return static_cast<int>(v::phase()); }
API int vpn_result() { return static_cast<int>(v::result()); }
API unsigned long vpn_error() { return v::errorCode(); }
API void vpn_poll() { v::poll(); }
API void vpn_disconnect() { v::disconnect(); }
API void vpn_shutdown() { v::shutdown(); }
API int vpn_accept() { return v::acceptNetwork(); }
API int vpn_review() { return v::canAcceptNetwork(); }
