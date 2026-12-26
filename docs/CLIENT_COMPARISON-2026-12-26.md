# DigiThrone client comparison — 2026-12-26

Scope: Windows x64 on the owner's workstation. This is a feature and maintenance audit, not a claim that every route or protocol works on every network. The current DigiThrone source describes itself as based on Throne 1.4.6; release 2.1.8 was installed and opened on Windows. Do not copy private subscriptions or profiles into this document.

## Comparison

| Client | Verified relative advantage | Verified DigiThrone gap or cost | Decision |
| --- | --- | --- | --- |
| [v2rayN](https://github.com/2dust/v2rayN) | Multi-core Xray/sing-box/Mihomo ecosystem and a separate [WebAPI/WebUI](https://github.com/2dust/v2rayN/discussions/10438); current releases describe a subscription-update workflow. | DigiThrone has Xray/sing-box and its own API, but not Mihomo's complete provider/YAML ecosystem or the same subscription workflow UI. | Retain DigiThrone's focused routing; assess format compatibility only for user-owned subscriptions. |
| [NekoRay](https://github.com/MatsuriDayo/nekoray) | Historical Qt/sing-box familiarity. | The original repository is archived and says it is no longer maintained. | No feature-copy priority from an unmaintained baseline. |
| [Hiddify](https://github.com/hiddify/hiddify-app) | [Desktop CLI and a privileged TUN service](https://github.com/hiddify/hiddify.com/blob/main/docs/app/Hiddify-app-on-desktop.md); [hot settings reload](https://github.com/hiddify/hiddify-app/blob/main/docs/settings.md); [signed Windows builds](https://github.com/hiddify/hiddify-app/discussions/2487). | DigiThrone reloads the active connection for an inbound-port change, but does not have the same proven hot-reload path; its 2.1.8 installer on this workstation had Authenticode `NotSigned`. | Investigate safe core hot reload separately; sign releases once a certificate is available. |
| [Clash Verge Rev](https://github.com/clash-verge-rev/clash-verge-rev) | Active Mihomo/Tauri project with Windows, macOS and Linux releases. | DigiThrone does not claim complete Mihomo provider and YAML configuration parity. | Implement only formats demanded by real profiles; avoid silent lossy conversion. |
| [Throne 1.4.7](https://github.com/throneproj/Throne/releases/tag/1.4.7) | Current upstream release adds IKEv2, generic MASQUE, compound testing, accessibility and maintenance updates. | DigiThrone says it is based on 1.4.6; each upstream change must be reviewed against fork-specific routing, UI and Zeltun code. | Import and test selected upstream changes in small batches. |

`v2rayNG` is the [Android client](https://github.com/2dust/v2rayNG); `v2rayN` is the relevant Windows comparison.

## Existing DigiThrone strengths, verified in source

- Compact bilingual Windows interface, imported WireGuard/AmneziaWG profiles, local profiles and routes: `README.md`, `src/configs/sub/vpnFileImport.cpp`, `src/ui/mainWindow/mainwindow_view.cpp`.
- sing-box and Zeltun TUN choices, per-app split rules and per-app DNS behavior: `src/configs/generate_route.cpp`, `src/engine/connection/StartCoordinator.cpp`, `script/ci/e2e/windows_tun_smoke.ps1`.
- Subscription duplicate/insecure/invalid filters, optional tests and sorting already exist: `include/database/entities/Group.h`, `src/configs/sub/GroupUpdater.cpp`. Do not list these as missing.
- Wi-Fi SSID/BSSID **routing matches** already exist: `src/database/entities/RouteRule.cpp`. They do not by themselves provide trusted-network connection automation.
- Checksum-verified installer updates and a local authenticated API already exist: `src/ui/mainWindow/mainwindow_system.cpp`, `src/api/remote/Router.cpp`.

## Prioritized gaps and cost

1. **Connection safety:** 2.1.8 auto-reloads when the mixed inbound port changes, but did not check a port occupied by another process before stopping the old connection. This branch adds a TCP bind preflight and an isolated Windows regression check. It cannot remove the small race between probing and binding; a future failed-start recovery path should restore the last working config.
2. **Owner-specific trusted-network automation:** define a dry-run decision engine using the Windows active route/interface and Wi-Fi identity; require verified network evidence before any automatic TUN/system-proxy change. The existing separate network manager is not proof of DigiThrone integration. Hiddify's documented trusted-Wi-Fi setting governs LAN sharing, not proven Windows VPN auto-connect. No live network switch is authorized by this audit.
3. **Upstream maintenance:** review Throne 1.4.7's IKEv2, generic MASQUE and compound-test changes against real user needs and port only compatible changes. Copying all upstream commits into this customized fork has a large regression surface.
4. **Release trust:** a Windows signing certificate is needed to eliminate the unsigned-installer gap. `SHA256SUMS` proves a download matches the published file; it does not identify a Windows publisher.
5. **Compatibility breadth:** Mihomo providers/YAML and additional desktop platforms are real breadth gaps, but neither is needed for the current Shadowsocks/WireGuard Windows profiles without a demonstrated import failure.

## Acceptance boundary

The disposable Windows CI tests prove synthetic Core Only, sing-box TUN and Zeltun TUN behavior. They do not prove the owner's remote session will survive a live TUN switch, nor that private servers are reachable. Test live changes only with a rollback plan and the owner's explicit approval.
