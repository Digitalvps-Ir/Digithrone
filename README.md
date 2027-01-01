# DigiThrone

<img src="res/branding/digithrone-mark.png" width="96" height="96" alt="DigiThrone logo">

**A modern Windows x64 desktop proxy client, built on [Throne](https://github.com/throneproj/Throne) 1.4.7 and powered by sing-box and Xray-core.**

[![Platform](https://img.shields.io/badge/platform-Windows%2010%20%2F%2011%20x64-0f172a)](#download)
[![License](https://img.shields.io/badge/license-GPL--3.0-f43f5e)](LICENSE)
[![Latest release](https://img.shields.io/github/v/release/Digitalvps-Ir/Digithrone?label=release&color=f43f5e)](https://github.com/Digitalvps-Ir/Digithrone/releases/latest)

[فارسی](docs/README.fa.md) · [Download](https://github.com/Digitalvps-Ir/Digithrone/releases/latest) · [Build guide](docs/BUILD.md) · [Windows validation](docs/WINDOWS-VALIDATION.md) · [Upstream and license](docs/UPSTREAM.md)


## DigiThrone 3.0.6 for Windows x64

The WireGuard editor supports a [local gateway and optional shared Include DNS](docs/UNIFIED-WINDOWS.md#local-wireguard-gateway-306). The original peer address stays in the profile when you leave the network. The desktop now waits for pending TUN privilege checks.

[Download DigiThrone](https://github.com/Digitalvps-Ir/Digithrone/releases/latest) · [Setup and limitations](pulse/README.md) · [Verify the release](docs/VERIFY.md)

DigiThrone 3 uses the original Windows engine for Local, System Proxy, TUN and WireGuard diagnostics. Pulse is the desktop theme. DigiThrone manages routing, profiles and connection state. The application migrates profiles, feeds, local edits and preferences to a single DPAPI-protected store. The original files are retained for rollback. If the classic database and Pulse snapshot have diverged, migration stops instead of choosing one silently. Read the [migration and rollback guide](docs/UNIFIED-WINDOWS.md) before upgrading.

Use [per-app network paths](docs/DUAL_UPLINK.md). Open the cable icon, select apps, assign an adapter to each and connect with sing-box TUN. A direct rule bypasses the proxy. The default backup decision is made at connect time. Optional automatic switching selects the backup inside the running tunnel. Existing connections on a lost adapter can break. Optional per-app DNS applies to queries attributed to that process.

Use the shield to manage Windows PPTP and L2TP/IPsec profiles (experimental). Select DNS per profile in Settings → WireGuard. Exit the classic client before using system proxy or TUN. WireGuard runs inside DigiThrone. Disconnect an external WireGuard tunnel before starting one here. For a legacy profile missing AllowedIPs, open Edit and choose the original file. See [WireGuard validation and limitations](docs/UNIFIED-WINDOWS.md#wireguard-in-305).

![DigiThrone desktop with synthetic profiles and traffic](docs/screenshots/DigiThrone-304.png)

Select a different profile and confirm **Change server**. The desktop checks the running profile, mode, listener and HTTPS traffic, then attempts to restore the old profile if the target fails. Switching can interrupt connections. A separate diagnostic proxy must be stopped before switching. A protected session refuses changes requiring a separate engine instance.

Drag the globe or use the arrow keys to rotate it. Vertical swipes scroll the page. Motion follows the display refresh rate and pauses when covered. The smooth graph option animates measured samples. Both the animation preference and the system reduced-motion setting are respected. Home centers the selected profile. DigiThrone uses a recorded country first, then a country flag or a recognizable region label in the profile name. If none is available, the country remains unknown. The location is approximate and cannot verify the current exit IP. All 250 country and territory flags are bundled for offline use.

Selecting another profile previews its location without changing the connection. Rates continue to describe the active connection. The globe hides the traffic lines during this preview so the selected location cannot be mistaken for the live traffic source. The map never sends addresses to a location lookup service.

### Settings

Search by a Persian label or English key. Choose **Apps and network** for per-process paths or **Backup and recovery** for reset and restore. The screenshots use sample profiles and networks.

| DigiThrone settings | App routes |
| --- | --- |
| ![Searchable settings in the light theme](docs/screenshots/DigiThroneSettings-303.png) | ![Adapter choices in the dark theme](docs/screenshots/DigiThroneRoutes-303.png) |

## Classic client

<p align="center">
  <img src="docs/screenshots/dark.png" alt="DigiThrone dark theme" width="49%">
  <img src="docs/screenshots/light.png" alt="DigiThrone light theme" width="49%">
</p>

## Highlights

- **Compact desktop design** — zinc surfaces with a rose accent in dark and light themes, restrained controls, real check/radio marks, and consistent menus, tabs, inputs and tables. The profiles table uses 28px rows, subtle theme-aware numbering, a running-profile marker and a pin badge, so more configurations stay visible without scrolling.
- **WireGuard profile badge** — imported WireGuard and AmneziaWG profiles receive a compact, original `WG` icon in the Type column, based on the stored protocol type rather than the profile name.
- **Live motion, kept light** — an animated header status indicator (amber connecting ring, green running halo), a one-time staggered reveal of the chrome, soft tab fades and a theme-change wash. Every transition is opacity-only and removes its graphics effect immediately; the status pulse stops while the window is hidden or minimised.
- **Live Persian / English switch** — the header toggle retranslates and mirrors the window (RTL/LTR) in place, without restarting the app or reconnecting the core. Already-open dialogs and their nested editor widgets retranslate immediately as well.
- **Per-app Split Tunneling (TUN mode)** — send only chosen apps through the VPN, or let chosen apps bypass it while everything else uses the tunnel. Add apps from:
  - **Add running app** (running-process picker with recent activity),
  - **All apps** (installed-program picker built from Start Menu shortcuts and Windows App Paths, resolving Squirrel/Electron launchers such as Discord, with live search, multi-select and real app icons),
  - **Browse .exe…** inside the All apps window,
  - quick presets for Discord, Telegram, Chrome and Steam.
  Rules are stored as portable settings and injected into generated TUN configs as `process_name` / `process_path` rules (`include` adds a catch-all direct rule; `exclude` keeps the active routing profile underneath). **Per-app DNS routing** (on by default) sends DNS queries of selected apps through the matching side too — remote DNS for included apps, direct DNS for excluded apps and everything outside the include list — using sing-box `process_name` / `process_path` / `invert` DNS rules.
- **Two physical Internet paths (Windows)** — in the built-in sing-box TUN mode, bind a supported sing-box or generated Xray VLESS proxy uplink to Ethernet or Wi-Fi and send selected apps directly over another active interface. This does not change Windows routes; [scope, prerequisites and limits](docs/DUAL_UPLINK.md) are documented separately.
- **Optional Zeltun TUN engine (Windows)** — TUN settings now offer a **TUN engine** choice between the standard **sing-box** inbound and **Zeltun**, a lightweight Rust Wintun engine. Zeltun runs inside the elevated core, uses the core's local mixed inbound as its SOCKS5 upstream, applies per-app include/exclude rules at the Wintun layer, handles clean DNS + NRPT, and installs bypass routes for proxy servers. DLLs are shipped beside the core (`zeltun.dll`, `wintun.dll`) with their MIT notices; no Rust toolchain is needed to build DigiThrone.
- **Complete proxy workspace** — profiles, subscriptions and groups; System Proxy, TUN and Core-only modes; routing profiles (structured and raw JSON); DNS settings and leak protection options; kill switch; WARP; rule-set updates; URL / speed / service / route tests; live connections, traffic graph, logs and runtime stats.
- **Branded Windows packaging** — `DigiThrone-Setup-x64.exe` installer, portable `DigiThrone-Windows-x64.zip`, `SHA256SUMS`, CI that compiles the Go core from source, builds with Qt 6.12 / MSVC, silently installs, launches and uninstalls the app, and a built-in updater that verifies SHA-256 before installing.
- **Artwork from DigitalVPS Motion Studio** — application icons are synced from the studio's DV Precision family with consistent 24px/1.7-stroke masks; see [artwork sources](res/branding/README.md).

## Download

[Verify release provenance and checksums](docs/VERIFY.md)

Get the classic 2.6.1 build from the [Releases page](https://github.com/Digitalvps-Ir/Digithrone/releases/tag/v2.6.1):

| File | Use |
| --- | --- |
| `DigiThrone-Setup-x64.exe` | Recommended installer for Windows 10 / 11 x64 |
| `DigiThrone-Windows-x64.zip` | Portable archive — extract and run `DigiThrone.exe` |
| `SHA256SUMS` | Verify the downloads before running |

```powershell
Get-FileHash .\DigiThrone-Setup-x64.exe -Algorithm SHA256
# Compare with the DigiThrone-Setup-x64.exe line in SHA256SUMS
```

**Notes**

- **TUN mode, the Zeltun engine and the kill switch** need the core to run with administrator rights. Click **TUN Mode** once and approve the Windows UAC prompt with **Grant privileges**; DigiThrone itself keeps running as a standard user. Split Tunneling and per-app DNS apply to TUN traffic; the Zeltun engine handles split rules and clean DNS at the Wintun layer.
- **System Proxy recovery** restores the previous Windows proxy settings on the next DigiThrone launch after an unexpected stop, provided the settings still match the value DigiThrone applied. Recovery never overwrites a proxy changed by you or another app in the meantime. The recovery journal is encrypted for the Windows user.
- **Raw routing profiles** with modifications allowed receive early protocol sniffing and DNS handling. A Raw profile marked **Prevent modifications** remains verbatim and must define its own routing prerequisites. A missing built-in local rule-set in a modifiable Raw profile is resolved from the installed bundle; an existing custom file is preserved.
- **OpenVPN** profiles can be added from `.ovpn` files or the profile editor. The Windows core includes the OpenVPN endpoint. An opt-in [Windows VPN lab](docs/WINDOWS-RAS-LAB.md) creates and manages personal PPTP and L2TP/IPsec entries through Windows RAS. These sessions use Windows routing and exclude DigiThrone core profiles and TUN. Use **Program → Add PPTP / L2TP profile… (Lab)**. Native dialing remains experimental.
- **Headless API port** defaults to TCP 9095. If Windows denies that implicit loopback listener, DigiThrone tries an available loopback port; `--print-connection` reports the actual address. A port chosen explicitly with `--api-listen`, the environment or saved settings is never moved silently. `--headless --check` reports a possible fallback without changing Windows network settings.
- Subscription URLs, account keys and private servers are stored only on your machine. Never attach them to issues or pull requests.
- For updates, the in-app checker reads the repository Releases API and verifies the downloaded installer against `SHA256SUMS`.

## Build from source

Prerequisites and exact CI steps are in [docs/BUILD.md](docs/BUILD.md). In short:

- Qt 6.12.1 (Widgets, Network, LinguistTools), MSVC 2022, CMake + Ninja, OpenSSL 3
- Go 1.27+ and `protoc` (36.2) with `protoc-gen-go` / `protoc-gen-go-grpc` to build `core/` as `DigiThroneCore.exe`
- Windows x64 CI workflow: [`.github/workflows/windows-preview.yml`](.github/workflows/windows-preview.yml)

Pushing a tag such as `v2.0.0` builds the tagged version and publishes a stable GitHub Release. A manual `workflow_dispatch` run updates the rolling `preview-windows-x64` pre-release only on `main`; runs on other branches retain review artifacts without publishing a release.

## Source layout

| Path | Contents |
| --- | --- |
| `src/`, `include/`, `res/` | Qt/C++ application, themes, translations, artwork, UI logic |
| `core/` | Go networking core, RPC definitions and the Windows Zeltun bridge |
| `res/zeltun/` | Prebuilt Zeltun and Wintun DLLs with their licence notice |
| `script/`, `cmake/`, `dist/` | Build, validation, installer and packaging files |
| `docs/` | Guides, screenshots, release notes, upstream provenance |
| `.github/` | CI workflows and issue / PR templates |

## Credits and license

Original DigitalVPS code contributions are also available under [Apache-2.0](Apache-2.0.txt). See [scope and exclusions](LICENSING.md).

DigiThrone is a modified distribution of [Throne](https://github.com/throneproj/Throne) and is licensed under **GPL-3.0** — see [LICENSE](LICENSE) and [docs/UPSTREAM.md](docs/UPSTREAM.md). It builds on sing-box, Xray-core, Qt, Go and their vendored dependencies; see the upstream credits and the notices shipped with those projects. Application icons come from [DigitalVPS Motion Studio](https://github.com/Digitalvps-Ir/Digitalvps-Motion-Studio) (DV Precision family and desktop supplements); fonts include Vazirmatn, Vazir, Inter and emoji fallbacks under their own licenses. The optional Windows TUN engine uses [Zeltun](https://github.com/devlsam/Zeltun) 2.5.0 and Wintun under their MIT licences (see `res/zeltun/LICENSE`). Reach a private security report through [SECURITY.md](SECURITY.md); general contribution notes are in [CONTRIBUTING.md](CONTRIBUTING.md).
