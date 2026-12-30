#include "src/sys/windows/NativeVpn.cpp"
#include <cstdio>
#define CHECK(x) do { if (!(x)) { std::printf("FAIL line %d\n", __LINE__); return 1; } } while (0)
int main(int argc, char **argv) {
    using namespace NativeVpn;
    IP_ADAPTER_ADDRESSES sample{};
    sample.IfType = 53;
    sample.OperStatus = IfOperStatusUp;
    wchar_t tun[] = L"sing-tun Tunnel", vm[] = L"Hyper-V Virtual Ethernet Adapter", alias[] = L"THRONE-TUN";
    sample.Description = tun;
    CHECK(conflictingAdapter(sample));
    sample.OperStatus = IfOperStatusDown;
    CHECK(!conflictingAdapter(sample));
    sample.OperStatus = IfOperStatusUp;
    sample.Description = vm;
    CHECK(!conflictingAdapter(sample));
    sample.FriendlyName = alias;
    CHECK(conflictingAdapter(sample));
    if (argc == 2 && !strcmp(argv[1], "--expect-active-tun")) {
        ULONG size = 0;
        CHECK(GetAdaptersAddresses(AF_UNSPEC, 0, nullptr, nullptr, &size) == ERROR_BUFFER_OVERFLOW);
        std::vector<unsigned char> bytes(size);
        auto first = reinterpret_cast<IP_ADAPTER_ADDRESSES *>(bytes.data());
        CHECK(!GetAdaptersAddresses(AF_UNSPEC, 0, nullptr, first, &size));
        bool detected = false;
        for (auto a = first; a; a = a->Next)
            if (a->FriendlyName && !_wcsicmp(a->FriendlyName, alias)) detected = conflictingAdapter(*a);
        Lines lines;
        CHECK(detected && !snapshot(lines));
        puts("PASS: active throne-tun detected and RAS preflight blocked without dialing");
        return 0;
    }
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
