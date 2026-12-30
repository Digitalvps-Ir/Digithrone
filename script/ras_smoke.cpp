#include "src/sys/windows/NativeVpn.cpp"
#include <cstdio>
#define CHECK(x) do { if (!(x)) { std::printf("FAIL line %d\n", __LINE__); return 1; } } while (0)
int main() {
    using namespace NativeVpn;
    std::vector<Entry> list;
    CHECK(entries(list));
    auto pptp = std::count_if(list.begin(), list.end(), [](const auto &e){ return e.pptp; });
    std::printf("Windows RAS enumeration: %d PPTP, %d L2TP\n", int(pptp), int(list.size()-pptp));
    CHECK(phase() == Phase::Idle);
    CHECK(claimCore());
    CHECK(claimCore());
    CHECK(lease(true) == INVALID_HANDLE_VALUE);
    for (const auto &entry : list) CHECK(dial(entry) == Result::Busy);
    releaseCore();
    auto other = lease(true);
    CHECK(other != INVALID_HANDLE_VALUE);
    CHECK(reserved());
    CHECK(!claimCore());
    release(other);
    CHECK(!reserved());
    CHECK(dial({L"", false, L"invalid"}) == Result::Policy || result() == Result::Busy);
    CHECK(!reserved() && phase() == Phase::Idle);
    disconnect();
    shutdown();
    std::puts("PASS: shared and exclusive leases, busy and stale entry rejection, idle shutdown");
}
