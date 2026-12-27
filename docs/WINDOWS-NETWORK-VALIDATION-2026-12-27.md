# Windows network hardening validation, 2026-12-27

This record covers the changes in pull request #23. It is not a claim that
every Windows installation or network has been tested. The supported public
package remains Windows 10/11 x64.

## Automated disposable runner

- Source commit: `257d7834f47c747d359db0e9881d13ee5b7131ec`
- [Windows x64 workflow run](https://github.com/Digitalvps-Ir/Digithrone/actions/runs/52092484146): success
- The same code merged into `main` as `d96581e8` and passed the
  [main Windows preview workflow](https://github.com/Digitalvps-Ir/Digithrone/actions/runs/52094633221).
  The tested installer, portable ZIP and `SHA256SUMS` were uploaded to the
  [rolling prerelease](https://github.com/Digitalvps-Ir/Digithrone/releases/tag/preview-windows-x64)
  on 2026-12-27. No new stable tag was created.
- Compiled the desktop and core, ran the Windows System Proxy smoke executable,
  launched a fresh portable profile, installed and launched the installer,
  checked bundled rule-sets and checksums, and uninstalled while preserving
  profile data.
- The System Proxy smoke killed a child process while it owned the proxy,
  restored the prior setting on recovery, and preserved a later setting made
  by another owner.
- The TUN smoke passed Core Only, sing-box TUN and Zeltun TUN, direct/proxy/block,
  per-app include/exclude, port moves, failed-reload retention, and teardown.
  A modifiable Raw route matched an HTTP domain through TUN after sniffing.
  Its built-in `geoip-ir` rule-set was resolved from the package despite a
  deliberately missing old absolute path.

## Separate desktop startup check

- Host: Windows 11 Pro x64, build `26300` (the legacy `WindowsProductName`
  registry value says Windows 10 and was not used for identification).
- Verified the workflow's portable ZIP and installer against `SHA256SUMS`.
- Extracted the portable app under a path containing a space and launched it
  with a new data directory containing Persian characters and a space.
- The GUI stayed running and initialized a fresh `config/throne.db`. The test
  GUI and its child core were then stopped by their verified test PIDs.
- Before and after this startup check, the existing TUN stayed up, the live
  mixed inbound stayed on its original process, and Windows System Proxy stayed
  disabled. No live connection mode or network adapter was toggled.

## Isolated portable data upgrade

- Verified the v2.1.15 portable ZIP against that release's `SHA256SUMS` and
  started it with a new data directory containing Persian characters.
- After stopping that test instance, set the benign `inbound_socks_port`
  setting in its SQLite database to `19096`, then started the new workflow
  artifact against the same directory without connecting a profile.
- The new GUI remained running, `PRAGMA integrity_check` returned `ok`, and
  the setting remained `19096`. The live proxy, TUN and port 10808 did not
  change.
- In a separate fresh v2.1.15 headless data directory, imported one synthetic
  SOCKS profile without connecting it, shut the old process down, and started
  the new build on the same directory. The profile remained present with its
  ID and `socks` type; the connection stayed idle and the live workstation
  network settings stayed unchanged. This tests one simple profile migration,
  not every protocol or an installer upgrade.

## Still required before declaring broad Windows compatibility

- A clean Windows 10 x64 client VM with a standard-user account and UAC.
- Windows 11 x64 client VM checks for installer upgrade from a previous
  version, complex profile migration, normal shutdown, forced termination, and
  network changes across Wi-Fi and Ethernet.
- Controlled dual-stack, DNS, LAN, sleep/resume and real provider tests with
  matched outbound evidence. The isolated fixture tests prove the tested
  code paths, not compatibility with every ISP, VPN server or application.
- A deliberately pinned local Raw rule-set that exists but differs from the
  bundled copy remains user-owned. The app does not silently replace it.

No stable release should claim any untested combination has passed.
