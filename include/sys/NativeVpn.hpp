#pragma once
#include <string>
#include <vector>

class QMenu;
class QWidget;
namespace Engine { class ConnectionManager; }
namespace NativeVpn {
    void installMenu(QMenu *, QMenu *, QWidget *, Engine::ConnectionManager *);
    unsigned long createProfile(const std::wstring &name, const std::wstring &host, bool pptp,
                            const std::wstring &user, const std::wstring &password,
                            const std::wstring &key, bool full);
    struct Entry {
        std::wstring name;
        bool pptp;
        std::wstring id;
        bool operator==(const Entry &) const = default;
    };
    enum class Phase { Idle, Dialing, Connected, Stopping, Review };
    enum class Result { Ok, Busy, Policy, MissingCredentials, Error, Timeout, Changed };
    bool entries(std::vector<Entry> &out);
    bool claimCore();
    void releaseCore();
    bool reserved();
    Result dial(const Entry &entry);
    void disconnect();
    void poll();
    Phase phase();
    Result result();
    unsigned long errorCode();
    void shutdown();
}
