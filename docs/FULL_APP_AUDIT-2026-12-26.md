# DigiThrone full-app audit expansion — 2026-12-26

## Evidence levels

`CI pass` means a disposable runner executed the named path. `Source review` means the path was inspected but its behavior was not exercised end to end. `Pending` means neither this audit nor the cited Windows runner establishes the real-world result. The workstation's live TUN, Wi-Fi, Ethernet and proxy state were not changed.

| Area | Source and current evidence | Status / next acceptance gate |
| --- | --- | --- |
| Build, startup, packaging | `windows-preview.yml` builds core and Qt app, launches with disposable settings, installs and silently uninstalls | CI pass on [run 51921639716](https://github.com/Digitalvps-Ir/Digithrone/actions/runs/51921639716); hardware startup of the replacement version pending |
| Main UI, theme, Persian text, accessibility, tray | `src/ui/mainWindow`, `src/ui/widget`, `res/theme`, `res/translations`; CI only proves startup. One remaining user-facing “Throne” group error was corrected and the new updater notices were translated to Persian | Pending visual and keyboard review on Windows 11; the installed window was minimized during this audit |
| Core Only and mixed inbound | `src/engine/connection`, `src/configs/generate*` | CI pass with loopback SOCKS/HTTP fixture; real external server pending |
| System Proxy | `src/sys/windows/SystemProxy.cpp`; ownership/restore smoke in `windows_system_proxy_smoke.cpp` | Component CI pass; GUI integration, other users/RAS connections, and crash recovery pending |
| sing-box TUN | `src/configs/generate.cpp`, `src/engine/connection`, Go core | CI pass for proxy, direct, block, transitions and adapter teardown; physical LAN, IPv6 and Windows 11 pending |
| Zeltun TUN | `core/internal/zeltun`, `src/configs/generate.cpp` | CI pass for default, per-app include and exclude; physical adapter/DNS behavior on this workstation pending |
| Routing, Iran and private networks | `src/configs/generate_route.cpp`, `src/configs/generate_dns.cpp`; installed DB references existing Iran domain/IP lists | Fixture route actions pass; destination-by-destination IR/LAN/DNS tests pending. Split Include rules precede route-profile Direct rules |
| Per-app split and DNS | `src/ui/setting/dialog_split_tunnel.cpp`, `src/configs/generate_route.cpp`, `src/configs/generate_dns.cpp` | Include/Exclude traffic passes in CI; per-app DNS leakage and application identity/path changes pending |
| Protocol and profile editor | `src/configs/outbounds`, `src/ui/profile` | Source inventory only; protocol-specific handshakes, validation and GUI form round trips pending |
| Import, subscriptions and groups | `src/configs/sub`, `src/engine/services/ImportService.cpp`, `GroupService.cpp` | One synthetic SOCKS import passes in CI; file formats, remote refresh, duplicates and failed updates pending |
| WireGuard and AmneziaWG | `src/configs/outbounds/wireguard.cpp`, `src/configs/sub/vpnFileImport.cpp`, editor | Source inventory only; real peer handshake, AllowedIPs, DNS and reconnect pending |
| WARP, scanner and IP lists | `src/scanner`, `src/ui/scanner` | Source inventory only; network scan and result retention pending |
| Kill switch and privilege transitions | `src/sys/KillSwitch.cpp`, connection manager | Source review only on Windows; fail closed, app crash and reboot recovery pending |
| Remote API and headless | `src/api/remote`, `src/engine/headless`; listener requires a 32-byte key and defaults to loopback | Source review of listener/auth; Windows service, LAN exposure and negative auth cases pending in this version |
| Backup, restore, WebDAV | `BackupArchive.cpp`, `WebDavBackup.cpp`; restore checks SQLite and limits icon names | Source review; round-trip, truncated archive, WebDAV interruption and rollback pending |
| Updater and release integrity | `mainwindow_system.cpp`, `UpdateChecksum.cpp` | Found fail-open checksum handling. Fixed to require `SHA256SUMS`, an exact single asset entry and matching SHA-256; positive/negative fixture test passed on the [disposable Windows runner](https://github.com/Digitalvps-Ir/Digithrone/actions/runs/51924299945) |
| Diagnostics, stats, logs and traffic chart | `src/engine/tests`, `src/stats`, `src/ui/stats` | Source inventory only; long-running UI and resource-use tests pending |
| Settings persistence and ports | `SettingsService.cpp`, `SettingsRegistry.cpp`, `SettingsSchema.cpp` | Source review shows conflict checks before save; restart, malformed settings and multi-instance tests pending |

## Confirmed finding and remaining risk

The built-in updater previously allowed installation without a checksum file or without a matching checksum entry, yet displayed “downloaded and verified.” The patch on this audit branch makes both cases fail closed and uses streamed hashing for the installer. The isolated Windows preview build, checksum smoke, installer smoke and network-mode matrix passed on [run 51924299945](https://github.com/Digitalvps-Ir/Digithrone/actions/runs/51924299945).

The 2.1.6 stable tag was created before this wider audit and therefore does not contain the updater fix. Do not equate its successful build with completion of this full matrix. A follow-up release should include the checksum fix after CI validation. No current evidence justifies calling DigiThrone defect-free.
