# Throne 1.4.7 compatibility in DigiThrone for Windows

DigiThrone integrates the Windows-relevant changes from [Throne 1.4.7](https://github.com/throneproj/Throne/releases/tag/1.4.7) on top of the existing DigiThrone routing, theme, Zeltun backend, installer and data store. The merge commit is in the history; conflicting UI and release files were adapted for the fork.

| Feature | Integration | Verification |
| --- | --- | --- |
| IKEv2 profiles | Profile model, JSON import, editor, sing-box generation and core dependency integrated | Synthetic import and profile cleanup in disposable Windows CI; a real IKEv2 endpoint is still needed for a live handshake |
| Generic MASQUE | Separate HTTP-credential MASQUE client alongside existing WARP MASQUE | Synthetic import and profile cleanup in disposable Windows CI; a real generic MASQUE endpoint is still needed for a live handshake |
| Compound test | URL, service and speed stages with summaries and cancellation | Build and UI startup in disposable Windows CI; live multi-profile behavior needs a reachable fixture |
| Group navigation and table motion | Group list, running-profile navigation, table styles and reduced-motion preference merged with DigiThrone chrome | Windows build and startup; keyboard and screen-reader acceptance remains manual |
| Split traffic statistics | Per-app Proxy and Direct counters | Existing disposable split/TUN network tests and build; traffic totals need a real-session comparison |
| Protocol, link and Clash imports; AdBlock | Upstream parser and core changes integrated | Build and existing import/routing smoke tests |
| Bundled route rule-sets | Preset `.srs` files included in portable and installer packages | CI checks downloaded files and installed `geoip-ir.srs` |
| Core and toolchain | Upstream sing-box, Xray, Mieru and Go dependency versions; Windows Qt 6.12.1 | Disposable Windows core and GUI build, installer, Core Only, split, sing-box TUN and Zeltun TUN smoke tests |

A successful fixture import proves parsing and storage; it does not prove a live remote server can authenticate. No test on the owner's active network changes Wi-Fi, Ethernet, system proxy or TUN.