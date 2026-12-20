# DigiThrone 2.0.0 — public release

The first public stable release of DigiThrone: a modern Windows x64 desktop proxy client based on Throne 1.4.6, sing-box and Xray-core, with a redesigned interface, per-app split tunneling and branded Windows packaging.

## Highlights

### Design and experience
- Shadcn-inspired zinc + rose theme in dark and light variants, with card-style section groups, gradient primary buttons, real checkbox/radio marks, refined menus, tabs, inputs, tables and an updated About dialog.
- Lightweight **Live Motion**: animated header status indicator (amber connecting ring, green breathing halo), staggered first reveal of the header, connection strip and footer cards, short tab fades and a soft theme-change wash. Effects are opacity-only and removed when finished; the status pulse pauses while the window is hidden or minimised.
- Live **Persian / English** switch from the header: the interface retranslates and mirrors (RTL/LTR) in place, without restarting the app or interrupting the core connection.
- Application icons synced with **DigitalVPS Motion Studio** (DV Precision family, including the `more`, `sun` and `moon` roles) with consistent 24px masks and themed control glyphs.

### Split Tunneling (TUN mode)
- **Include mode**: only chosen apps go through the VPN; everything else goes direct.
- **Exclude mode**: chosen apps bypass the VPN; everything else follows the active routing profile.
- Add apps with **Add running app**, the new **All apps** installed-program picker (Start Menu shortcuts + App Paths, Squirrel/Electron launcher resolution such as Discord, live search, multi-select, real icons), **Browse .exe…**, or Discord / Telegram / Chrome / Steam presets.
- Rules are stored as portable settings and injected into generated TUN configs as `process_name` / `process_path` rules.

### Networking and reliability
- Direct HTTP requests (subscriptions, asset downloads) no longer inherit a stale Windows system proxy that could make them time out; proxy-routed requests still use the local mixed inbound when configured.
- Subscription import, profile connectivity through the local mixed inbound, and both split-tunneling rule sets in generated TUN configs were verified during release testing.

### Packaging and delivery
- Branded `DigiThrone-Setup-x64.exe` installer, portable `DigiThrone-Windows-x64.zip` and `SHA256SUMS`.
- CI builds the Go core from source, compiles the Qt/MSVC app, silently installs, launches and uninstalls the app, and publishes releases.
- Tagged `v*` builds publish stable GitHub Releases; manual workflow runs refresh the rolling `preview-windows-x64` pre-release.
- In-app updater checks repository releases and verifies the downloaded installer against `SHA256SUMS`.

## Download

| File | Use |
| --- | --- |
| `DigiThrone-Setup-x64.exe` | Installer for Windows 10 / 11 x64 |
| `DigiThrone-Windows-x64.zip` | Portable archive (extract and run `DigiThrone.exe`) |
| `SHA256SUMS` | SHA-256 checksums for the downloads |

Verify before running (PowerShell):

```powershell
Get-FileHash .\DigiThrone-Setup-x64.exe -Algorithm SHA256
Get-Content .\SHA256SUMS
```

## Requirements and notes

- Windows 10 / 11 x64.
- **TUN mode and the kill switch** require the core to run as administrator: click **TUN Mode** once and approve the UAC prompt with **Grant privileges**. DigiThrone itself stays a standard-user app. Split Tunneling applies to TUN traffic.
- Upgrading from a 1.5.x build keeps existing profiles, subscriptions, groups and settings.
- Live language switching updates the main window immediately and any dialog opened afterwards; an auxiliary dialog that is already open keeps its previous language until it is closed and reopened.
- The Zeltun engine and per-process DNS routing remain on the roadmap for a later release.
- Never publish subscription URLs, account credentials or private server details in issues or pull requests.

## License

DigiThrone is a modified distribution of Throne and is licensed under GPL-3.0. Source for this release is available at tag `v2.0.0`; see `LICENSE`, `docs/UPSTREAM.md` and `res/branding/README.md` for credits and notices.
