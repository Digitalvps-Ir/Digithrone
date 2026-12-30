#pragma once
#include <string>
#include <vector>

class QMenu;
class QWidget;
namespace Engine { class ConnectionManager; }
namespace NativeVpn {
    void installMenu(QMenu *, QWidget *, Engine::ConnectionManager *);
    // No Windows handles, credentials or phonebook paths in the UI.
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
