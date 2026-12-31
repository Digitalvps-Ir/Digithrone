#include "include/engine/connection/GuiTunResume.h"
#include <stdio.h>

#define CHECK(condition) do { if (!(condition)) { printf("Failed at line %d\n", __LINE__); return 1; } } while (false)

int main() {
    using Policy = Engine::GuiTunResume;
    static_assert(Policy::toggleTarget(true, 7, -1) == 7);
    static_assert(Policy::toggleTarget(true, 0, 7) == 0);
    static_assert(Policy::toggleTarget(true, -1, 7) == 7);
    static_assert(Policy::toggleTarget(false, 8, 7) == 7);
    static_assert(Policy::toggleTarget(false, 8, -1) == -1);
    static_assert(Policy::toggleTarget(true, -1, -1) == -1);
    Engine::GuiTunResume resume;
    CHECK(resume.requestGrant() == 0);
    auto request = [&] {
        resume.begin(7, 12);
        const auto ticket = resume.requestGrant();
        resume.endAttempt();
        return ticket;
    };

    // No permission request, denied UAC, and a core restart before the grant.
    resume.begin(7, 12);
    resume.endAttempt();
    CHECK(resume.take(-1, 12) == -1);
    resume.finishGrant(request(), false);
    CHECK(resume.take(-1, 12) == -1);
    const auto stale = request();
    CHECK(resume.take(-1, 12) == -1);
    const auto fresh = request();
    CHECK(fresh && stale != fresh);
    resume.finishGrant(stale, true);
    CHECK(resume.requestGrant() == 0);
    resume.finishGrant(fresh, false);
    CHECK(resume.take(-1, 12) == -1);

    resume.begin(8, 12, 4);
    resume.finishGrant(resume.requestGrant(), true);
    CHECK(resume.take(4, 12) == 8);
    resume.begin(8, 12, 4);
    resume.finishGrant(resume.requestGrant(), true);
    CHECK(resume.take(4, 13) == -1);

    // Exactly once, and only after a successful grant.
    resume.finishGrant(request(), true);
    CHECK(resume.take(-1, 12) == 7);
    CHECK(resume.take(-1, 12) == -1);
    resume.finishGrant(request(), true);
    CHECK(resume.take(2, 12) == -1);
    resume.finishGrant(request(), true);
    CHECK(resume.take(-1, 13) == -1);
    const auto cancelled = request();
    resume.cancel();
    resume.finishGrant(cancelled, true);
    CHECK(resume.take(-1, 12) == -1);
    resume.begin(0, 0);
    resume.finishGrant(resume.requestGrant(), true);
    resume.endAttempt();
    CHECK(resume.take(-1, 0) == 0);

    for (int mask = 0; mask < 8; ++mask) {
        const bool requested = (mask & 1) != 0, enabled = (mask & 2) != 0, unchanged = (mask & 4) != 0;
        CHECK(Engine::GuiTunResume::mayDispatch(requested, enabled, unchanged) ==
              (unchanged && (!requested || enabled)));
    }
    puts("GUI TUN restore policy passed");
}
