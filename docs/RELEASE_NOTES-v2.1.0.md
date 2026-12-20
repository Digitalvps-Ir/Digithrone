# DigiThrone 2.1.0 — remaining items completed

This release finishes the follow-up items from the 2.0.0 roadmap: live retranslation of open dialogs, per-app DNS routing for Split Tunneling, and an optional Zeltun TUN engine on Windows.

## Highlights

### Live language switch in already-open dialogs
- Qt delivers `QEvent::LanguageChange` to the application when a translator is installed or removed. A tiny application event filter (`include/ui/utils/Language.hpp`) now records callbacks owned by live widgets and invokes them in place.
- Every uic-generated dialog and nested editor widget calls its own `retranslateUi()` on language change, so dialogs that are already open keep their layout, input and selection while their labels and buttons switch between Persian, English, Chinese and Russian.
- Code-built dialogs were updated explicitly: **About**, **Update**, **Split Tunneling**, **Auto Selector Stats**, **Find WARP endpoint**, **Route Lookup**, and the **Command Palette** (which also re-reads the retranslated menus after the main window updates).

### Per-app DNS routing
- New portable setting `split_tunnel_dns` (default **on**) with a **Per-app DNS routing** checkbox in the Split Tunneling dialog.
- In **include** mode, DNS queries from selected apps go to the active remote DNS while DNS from every other process goes to direct DNS (`invert` rule).
- In **exclude** mode, DNS from selected apps goes to direct DNS while the remaining routing/DNS profile rules handle everything else.
- Rules use sing-box DNS `process_name` / `process_path` matching (and a logical OR + invert rule when both names and paths are present) and work with the standard sing-box TUN engine. The Zeltun engine uses its own clean DNS + NRPT resolver.

### Optional Zeltun TUN engine (Windows)
- New host setting `tun_engine` (`sing-box` default, or `zeltun`) exposed as **TUN engine** in TUN settings on Windows.
- The Go core now includes `core/internal/zeltun` (Windows FFI) and `core/internal/rpc/zeltun.go`:
  - loads `zeltun.dll` beside `DigiThroneCore.exe` and calls `zeltun_configure_adapter`, `zeltun_set_dns`, `zeltun_set_options`, `zeltun_set_tun_behavior`, `zeltun_set_rules`, `zeltun_add_bypass_ip`, `zeltun_start`, `zeltun_stop`;
  - starts Zeltun after the sing-box box is up, using the core's local mixed inbound as the SOCKS5 upstream;
  - pre-resolves proxy server addresses from the generated outbounds/endpoints and installs bypass IPs before the tunnel takes over routing;
  - stops Zeltun before closing the box, drains Zeltun logs into the core log, and rolls back the box if Zeltun fails to start.
- The generated sing-box config for Zeltun omits the built-in TUN inbound, keeps a local loopback mixed inbound without SOCKS auth, skips sing-box split route rules and `auto_detect_interface`, and still keeps sniffing and routing/DNS logic.
- RPC `LoadConfigReq` gains `tun_engine`, `zeltun_socks_port`, `zeltun_mtu`, `zeltun_split_mode`, `zeltun_split_apps` and `zeltun_ipv6`.
- `zeltun.dll`, `wintun.dll` and `ZELTUN-LICENSE.txt` are bundled in the installer and portable archive; CI verifies both DLLs are installed. The Zeltun helper unit test runs in CI before the core build.

## Build and delivery
- Tagged `v2.1.0` builds produce the stable GitHub Release with `DigiThrone-Setup-x64.exe`, `DigiThrone-Windows-x64.zip` and `SHA256SUMS`.
- Translation check passes with no missing or stale strings in `fa_IR`, `zh_CN` and `ru_RU`.

## Validation in this cycle
- `python script/check_translations.py`: 0 missing, 0 stale for `fa_IR`, `zh_CN` and `ru_RU`.
- Go helper test `go test ./internal/zeltun`: passed in the Windows CI job.
- Config dump (`-dump-configs`) on a copy of a real data directory verified:
  - sing-box include mode emits DNS logical OR rules routing selected processes to `dns-remote`, the inverted rule to `dns-direct`, and the expected `process_name` / `process_path` route rules;
  - Zeltun mode removes the `tun` inbound, keeps only a loopback `mixed-in` inbound without auth, omits sing-box split route rules and `auto_detect_interface`, and keeps `tun_ipv4_cidr`.
- UI smoke test on the preview build: live language switch while the **Split Tunneling** dialog and **Tun Settings** dialog were already open retranslated both dialogs in place (including the RTL layout, dynamic notice and the new TUN engine selector).
- CI verified the preview launches, the installer silently installs/launches/uninstalls and both `zeltun.dll` and `wintun.dll` are bundled.

## Notes
- **TUN mode, the Zeltun engine and the kill switch** require the elevated core: approve the Windows UAC prompt once with **Grant privileges**.
- Real TUN traffic and Zeltun data-path tests require that UAC approval on the target machine; CI verifies clean build, startup with disposable settings, installer install/launch/uninstall and bundled files.
- Zeltun is Windows-only; the TUN engine selector is hidden on other platforms.
- Zeltun and Wintun are distributed under their MIT licences; see `res/zeltun/LICENSE` and `docs/UPSTREAM.md`.

## License

DigiThrone is a modified distribution of Throne and is licensed under GPL-3.0. Source for this release is available at tag `v2.1.0`.
