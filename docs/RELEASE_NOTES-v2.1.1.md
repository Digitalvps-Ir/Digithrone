# DigiThrone 2.1.1 — profiles table redesign and Zeltun runtime fixes

This release upgrades the profiles table UI and fixes the issues found while testing the optional Zeltun TUN engine with administrator access.

## Profiles table redesign
- **Quiet row rail** — the row-number gutter no longer falls back to an unexplained black strip in the light theme. It now uses a soft theme-aware surface with a subtle inner divider, muted row numbers and hover/selection tints.
- **Running profile pill** — the active profile gets a rounded rose gradient pill with a crisp white check mark instead of a hard filled cell.
- **Pinned rows** — pinned profiles show a small green rounded badge with the pin glyph; the pinned-block divider is thinner and tinted.
- **Roomy rows** — default row height is 40px (minimum 36px) with 9px/10px cell padding; the table grid and corner button are hidden.
- **Header and selection polish** — the profiles header uses 10px/12px padding, and selected rows use a soft rose tint (`#fff1f2` light, `#2a1119` dark) with matching text.

## Zeltun runtime fixes
- **DLLs in the protected core folder** — the Windows elevation helper now copies `zeltun.dll` and `wintun.dll` beside the protected `DigiThroneCore.exe` and records their size/mtime in `grant.json`, so the elevated core can load them. Grant status becomes stale and asks for elevation again when these files change.
- **Dedicated adapter name** — Zeltun now creates `throne-zeltun` instead of reusing `throne-tun`, avoiding Windows error 52 when a phantom `sing-tun` Wintun adapter with the old name remains registered. Kill switch, local-network detection and HostTun conflict checks know about the new adapter name.
- **Server warmup** — proxy server hostnames from generated outbounds/endpoints are resolved in parallel with a short deadline before the tunnel starts and installed as Zeltun bypass IPs.

## Validation with administrator access
- `sing-box` TUN: `throne-tun` adapter up, direct traffic through VPN, Split **include** (`chrome.exe` → VPN, everything else direct) and **exclude** (`chrome.exe` → direct, everything else → VPN) verified with real IP checks.
- Zeltun TUN: after elevation granted, the protected core folder contains `zeltun.dll` and `wintun.dll`, adapter `throne-zeltun` comes up, and logs report `Zeltun active on 'throne-zeltun' (MTU=1500, Ring=4MB)`. Both include and exclude modes produced the expected exit IPs. Stopping TUN removes the adapter cleanly.
- The redesigned profiles table was verified in light theme: quiet numbered rail, rose running pill with check mark, roomier rows and an empty state with no black gutter; test settings were restored afterwards (TUN off, sing-box engine, Split off).

## Notes
- TUN mode, the Zeltun engine and the kill switch still require the elevated core: approve the Windows UAC prompt once with **Grant privileges**.
- Zeltun and Wintun are distributed under their MIT licences; see `res/zeltun/LICENSE` and `docs/UPSTREAM.md`.

## License

DigiThrone is a modified distribution of Throne and is licensed under GPL-3.0. Source for this release is available at tag `v2.1.1`.
