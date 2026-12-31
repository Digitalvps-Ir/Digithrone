#pragma once

#include <stdint.h>

namespace Engine {
    // GUI thread only. A Windows privilege request outlives the initial coreStarted
    // callback. Only the matching grant may carry a profile across that restart.
    class GuiTunResume {
    public:
        using Ticket = uint64_t;

        static constexpr bool mayDispatch(bool requested, bool enabled, bool sameIntent) {
            return sameIntent && (!requested || enabled);
        }

        void begin(int profile, Ticket revision) {
            cancel();
            target = profile;
            intent = revision;
        }

        Ticket requestGrant() {
            if (target < 0 || pending) return 0;
            pending = true;
            return generation;
        }

        void endAttempt() {
            if (!pending) cancel();
        }

        void finishGrant(Ticket ticket, bool success) {
            if (!ticket || ticket != generation || !pending || ready) return;
            if (success) ready = true;
            else cancel();
        }

        int take(int incoming, Ticket revision) {
            const int result = ready && incoming < 0 && revision == intent ? target : -1;
            cancel();
            return result;
        }

        void cancel() {
            ++generation;
            target = -1;
            pending = ready = false;
        }

    private:
        Ticket generation = 0;
        Ticket intent = 0;
        int target = -1;
        bool pending = false;
        bool ready = false;
    };
} // namespace Engine
