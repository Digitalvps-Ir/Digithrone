# DigiThrone quality audit — 2026-12-26

## Scope and evidence

This audit covers the Windows desktop build, Go core, Core Only, sing-box TUN,
the optional Zeltun TUN engine, IP route rules, per-app split tunneling,
WinINet System Proxy ownership, installer data retention, and the installed
workstation's read-only network and database state. All network-changing mode
tests ran on disposable GitHub Windows Server 2022 runners. The workstation is
Windows 11 Pro; its live Wi-Fi, TUN and system proxy were not switched for this
audit.

The source build and Windows installer check run in
[`windows-preview.yml`](../.github/workflows/windows-preview.yml). The mode
matrix is [`windows_tun_smoke.ps1`](../script/ci/e2e/windows_tun_smoke.ps1),
using only a loopback HTTP/SOCKS fixture. The WinINet restoration check is
[`windows_system_proxy_smoke.cpp`](../script/ci/e2e/windows_system_proxy_smoke.cpp).
The final disposable Windows run, including installer, proxy and mode tests,
passed: [Actions run 51921639716](https://github.com/Digitalvps-Ir/Digithrone/actions/runs/51921639716).
The Go core test suite and `go vet` also passed in Ubuntu-Dev.

| Area | Observed result |
| --- | --- |
| Core Only | Mixed inbound reached the selected SOCKS fixture |
| Route rules | Proxy, direct and block actions selected the expected path; proxy recovered after route changes |
| sing-box TUN | Direct Windows request crossed `throne-tun`; repeated route and TUN transitions completed |
| Per-app split | Exclude bypassed `curl.exe`; Include bypassed an unlisted app and proxied `curl.exe` |
| Zeltun TUN | Direct request crossed `throne-zeltun`; Exclude and Include selected the expected paths |
| Installer | Built, installed, launched and silently uninstalled while preserving a profile-data marker |
| Windows System Proxy | Prior manual/empty state restored; later external takeover was not overwritten |

## Findings corrected

1. The old Windows System Proxy clear path did not restore the previous manual
   proxy server. It now snapshots and restores flags and server per connection,
   and leaves a later change by another program intact, including on reapply.
   Abrupt process termination is a separate open recovery case.
2. Silent uninstall used to default to deleting profiles and settings. It now
   defaults to preserving them; interactive uninstall still offers deletion.

## Coverage limits

- The installed app remained version 2.1.5 throughout this audit. Its database
  passed SQLite `quick_check`, and its saved Iran/private-network route references
  two existing local rule-set files. This is configuration evidence, not a live
  destination-by-destination test.
- The live window was minimized, so a full visual and interactive UI acceptance
  pass was not possible. CI checks the Qt build and a clean GUI startup.
- No real WireGuard peer handshake, subscription server, physical LAN gateway,
  IPv6 path, kill switch, updater rollback, or power-loss recovery was exercised.
  A successful fixture test cannot prove those external paths.
- WinINet restoration is tested as a component. An end-to-end GUI System Proxy
  mode run remains outside this matrix.
- In TUN Include mode, per-app rules precede the selected routing profile's
  rules in `generate_route.cpp`. A listed app therefore takes the split choice
  before a public Iran Direct rule. The installed workstation currently has
  split mode off, so this priority is not active there.

Do not describe the application as free of all defects on the basis of this
matrix. Keep live TUN acceptance separate from CI because changing the
workstation's current network can interrupt remote access.
