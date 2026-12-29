# Windows release readiness (29 December 2026)

This document records what a test actually covers. It does not promote a
disposable runner result into a claim about every Windows computer or VPN
provider. The stable release gate remains in [WINDOWS-VALIDATION.md](WINDOWS-VALIDATION.md).

| Area | Automated evidence | Still needed for a public stable release |
| --- | --- | --- |
| Windows CLI identity | `--headless --version` says DigiThrone and `--help` no longer exposes standalone upstream branding in the Windows runner | Check remaining diagnostics on an installed copy |
| Headless API default port | The implicit TCP 9095 listener attempts a loopback-only fallback when Windows denies it; `--check` reports the condition and the runner checks discovery with `--print-connection` and thronectl | Confirm actual denied-port fallback on a Windows client, plus restarts and separate instances; explicit settings must remain authoritative |
| Installer upgrade | Upgrade the pinned v2.2.0 installer in place on the runner; launch both versions and verify SQLite integrity, a retained setting, and the final executable hash | Clean Windows 10 and 11 VM upgrades with real profiles, routes, and subscriptions |
| System Proxy | Kill/restart and ownership recovery in the disposable Windows runner | Standard-user/UAC and Wi-Fi/Ethernet transitions on both supported Windows versions |
| Structured and Raw routing | Domain and rule-set, direct/proxy/block, Core Only, sing-box/Zeltun TUN and per-app split tests on the runner | Provider and DNS matrix, IPv4/IPv6, LAN and non-ASCII user/install paths |
| MASQUE, IKEv2 and OpenVPN | Ephemeral local server, authenticated handshake and HTTP forwarding through DigiThrone Core Only on the disposable Windows runner; actual `.ovpn` file import with inline CA and credentials; assert that System Proxy and TUN remain untouched | Independent providers, authentication variants, TUN route and DNS behaviour, sleep/resume and network changes |
| Code signing | No usable signing certificate is available | Sign and verify both installer and executable with an owner-controlled trusted code-signing certificate |

The protocol server and application in the automated test use temporary
profiles, credentials, data directory and ports. No user VPN configuration is
read. The test only runs when `GITHUB_ACTIONS=true` and `RUNNER_TEMP` is set.
The [Windows CI run 52455295187](https://github.com/Digitalvps-Ir/Digithrone/actions/runs/52455295187)
passed the installer upgrade, all three protocol forwarding checks, and the
connection/TUN/split-routing suite for commit `8c8340fa`.
The [Windows CI run 52464723275](https://github.com/Digitalvps-Ir/Digithrone/actions/runs/52464723275)
also imported a real `.ovpn` file with inline CA and credentials before the
OpenVPN forwarding check. This is a local fixture, not a provider matrix.

## Protocol boundaries

DigiThrone includes an OpenVPN client endpoint and `.ovpn` import. The Go core
for Windows is built with `with_openvpn`. MASQUE and IKEv2 are also built into
the core. The local protocol fixture verifies actual forwarding in Core Only;
it does not certify every vendor's `.ovpn` file or route policy.

PPTP and L2TP are **not implemented** by the bundled sing-box core. Windows
supports them through native Remote Access Service (RAS), which owns a system
VPN interface and can change routes, DNS, and the selected default network.
Importing a native VPN profile into DigiThrone's endpoint list without a
connection manager would falsely imply that Core Only, routing profiles and
TUN can use it. A native RAS integration therefore needs its own lifecycle,
credential handling, ownership checks, route/DNS snapshot and rollback, and
explicit mutual exclusion with DigiThrone TUN. It also needs Windows 10/11 VM
tests against PPTP and L2TP servers before being offered to users. No PPTP or
L2TP control is shown until those conditions are met.

PPTP is legacy and should not be selected for new deployments. L2TP should
only be used with IPsec and a suitable authentication policy. The existing
OpenVPN, IKEv2 and WireGuard support are preferable for new connections.

## Open work

- [#30](https://github.com/Digitalvps-Ir/Digithrone/issues/30): Windows 10/11 client VM, real-provider, network-transition, upgrade, accessibility and visual acceptance matrix for a broad stable release.
- [#27](https://github.com/Digitalvps-Ir/Digithrone/issues/27): guarded Windows-native PPTP/L2TP lifecycle and conflict handling. The Windows client components exist, but DigiThrone does not manage these connections yet.
- [#29](https://github.com/Digitalvps-Ir/Digithrone/issues/29): accept the new loopback fallback on a Windows client with a genuinely denied 9095, including restart and separate-instance checks. Manual `--api-listen` remains an escape hatch.
- [#15](https://github.com/Digitalvps-Ir/Digithrone/issues/15): sign Windows artifacts after a trusted owner-controlled certificate becomes available.
- [#14](https://github.com/Digitalvps-Ir/Digithrone/issues/14): finish the Throne 1.4.7 compound-test, accessibility, traffic-counter and provider-variant checks.
