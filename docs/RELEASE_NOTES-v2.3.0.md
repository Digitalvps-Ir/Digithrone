# DigiThrone 2.3.0 for Windows x64

## Changes since 2.2.0

- Select a proxy uplink and per-application direct interfaces in **Split Tunneling → Network paths**. The default is Automatic. Explicit network paths remain active independently of the Split switch. Reassigning an app updates its existing row. See [supported paths and limitations](https://github.com/Digitalvps-Ir/Digithrone/blob/v2.3.0/docs/DUAL_UPLINK.md).
- Improve System Proxy recovery and domain matching in modifiable Raw routing and TUN. Verbatim Raw configurations remain user-controlled.
- Preserve non-ASCII API key paths in Windows command-line discovery. Report intentional core shutdown separately from unexpected crashes.
- Check API listener ownership and provide loopback fallback when Windows denies the implicit default port. Explicitly configured ports are never silently moved.

## Installation

Use the installer for an existing installation, or extract the portable archive to a separate directory. Back up the config directory before upgrading. Close DigiThrone through Exit to release its files. An existing elevated core grant can require renewal after an update. If prompted, verify the installed path before approving. Verify each downloaded file against SHA256SUMS. The packages are unsigned.

## Test scope

The Windows runner checks a synthetic upgrade from 2.2.0, both TUN backends, split routing, proxy recovery, port reloads, and disposable protocol servers. See the [client test report](https://github.com/Digitalvps-Ir/Digithrone/blob/v2.3.0/docs/WINDOWS-CLIENT-2026-12-30.md) for the exact preview builds tested. The Windows 10 guest used a standard account with UAC. The Windows 11 Sandbox test ran under SYSTEM. A separate Windows 11 desktop check used a non-elevated process.

Independent ISPs, dual-stack DNS and IPv6 egress, physical sleep/resume, live network transitions, a clean standard-account Windows 11 VM with UAC and third-party provider variants remain unverified. Real-provider upgrades, populated multi-profile compound tests and per-app traffic counters also need more coverage. Network paths are experimental and do not provide automatic failover. Full keyboard, screen-reader and high-DPI coverage is pending. Windows-native PPTP and L2TP/IPsec are not implemented in DigiThrone. See [issue 30](https://github.com/Digitalvps-Ir/Digithrone/issues/30) for remaining client validation.
