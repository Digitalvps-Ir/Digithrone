# DigiThrone v2.1.14

Windows x64 maintenance release.

- The encrypted local API reports `run_revision` as an exact decimal string.
- Connection start, stop, and mode requests can include `if_run_revision`,
  `if_tun`, and `if_system_proxy`. Stale requests fail with HTTP-style API
  status 409 before changing the current run or modes.
- A delayed lowest-latency selection checks the conditions again after its
  asynchronous tests, so an intervening manual change keeps priority.
- Disposable Windows CI checks guarded start, stale stop, stale mode, Core
  Only, sing-box TUN, and Zeltun TUN.

The separate network manager remains paused and in observe mode. Automatic
network switching still needs a reviewed controller, a selected profile, and
isolated transition tests before activation on the owner's remote workstation.
Upstream 1.4.7 protocol gaps and digital signing are tracked separately.
