# Throne 1.4.7 compatibility in DigiThrone for Windows

DigiThrone integrates the Windows-relevant changes from [Throne 1.4.7](https://github.com/throneproj/Throne/releases/tag/1.4.7) on top of the existing DigiThrone routing, theme, Zeltun backend, installer and data store. The merge commit is in the history; conflicting UI and release files were adapted for the fork.

| Feature | Integration | Verification |
| --- | --- | --- |
| IKEv2 profiles | Profile model, JSON import, editor, sing-box generation and core dependency integrated | Import, authenticated handshake and HTTP forwarding through DigiThrone Core Only passed with a disposable Windows server in [CI run 52456815827](https://github.com/Digitalvps-Ir/Digithrone/actions/runs/52456815827); independent providers and TUN/DNS variants remain untested |
| Generic MASQUE | Separate HTTP-credential MASQUE client alongside existing WARP MASQUE | Import, authenticated handshake and HTTP forwarding through DigiThrone Core Only passed with a disposable Windows server in the same CI run; independent providers and TUN/DNS variants remain untested |
| Compound test | URL, service and speed stages with summaries and cancellation | Build and UI startup in disposable Windows CI; live multi-profile behavior needs a reachable fixture |
| Group navigation and table motion | Group list, running-profile navigation, table styles and reduced-motion preference merged with DigiThrone chrome | Windows build and startup; the compound service picker exposes its full selection and purpose to accessibility APIs, while keyboard and screen-reader acceptance remains manual |
| Split traffic statistics | Per-app Proxy and Direct counters | Existing disposable split/TUN network tests and build; traffic totals need a real-session comparison |
| Protocol, link and Clash imports; AdBlock | Upstream parser and core changes integrated | Build and existing import/routing smoke tests |
| Bundled route rule-sets | Preset `.srs` files included in portable and installer packages | CI checks downloaded files and installed `geoip-ir.srs` |
| Core and toolchain | Upstream sing-box, Xray, Mieru and Go dependency versions; Windows Qt 6.12.1 | Disposable Windows core and GUI build, installer, Core Only, split, sing-box TUN and Zeltun TUN smoke tests |

The protocol fixture proves authentication and forwarding against the tested local server; it does not prove compatibility with every remote provider. No test on the owner's active network changes Wi-Fi, Ethernet, system proxy or TUN.
