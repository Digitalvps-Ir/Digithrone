# Windows client verification, 30 December 2026

The [release criteria](WINDOWS-VALIDATION.md) still apply. The results below are
specific to the named builds. Neither a server runner nor a SYSTEM process in
Sandbox establishes interactive standard-user coverage.

## Preview 157

[Build 157](https://github.com/Digitalvps-Ir/Digithrone/actions/runs/52792567017)
tested commit 9659fdabe68cd86507bd6d010b355c63be851e0a.

- Windows 10 Pro x64 build 19045, QEMU, Windows setup audit environment.
  A new standard account with Persian characters, UAC enabled and a path
  containing spaces installed the per-user package. The installed executable
  matched the portable executable by SHA-256. The portable window responded.
  Windows PowerShell 5.1 decoded the UTF-8 key path without a fallback.
  An isolated SOCKS fixture returned the expected HTTP body through ports
  2080 and 10808 in turn. The old listener closed, disconnect released the
  new listener, and shutdown and uninstall completed.
- Windows 11 Sandbox x64, network disabled, SYSTEM, UAC disabled. Install,
  executable comparison, idle API authentication, shutdown and removal of
  both installed executables passed. This run used an ASCII data path.
- Windows 11 desktop, isolated profile. Authenticated discovery succeeded
  with a mixed-script path. A shutdown requested via the local API was
  logged as a crash of the child process. The regression test reproduced
  the error on this build.

## Preview 158

[Build 158](https://github.com/Digitalvps-Ir/Digithrone/actions/runs/52805150190)
tested commit 9b29e04b5f99aabc3425eee014b13a656403d4bf.

- The regression check passed on the hosted Windows runner and separately
  with the downloaded portable package on Windows 11 under Windows
  PowerShell 5.1. It checks a mixed Persian/CJK path with spaces, the
  loopback listener PID, authenticated idle status and shutdown diagnostics.
- The same Windows 10 build 19045 standard-user test was repeated from the
  snapshot with 158. Install, executable comparison, portable UI, UTF-8
  discovery without a fallback, fixture HTTP on 2080 then 10808, old port
  closure, disconnect, shutdown and uninstall all passed.
- A fresh offline Windows 11 Sandbox instance under SYSTEM installed the
  per-user package, matched the portable executable hash, discovered a
  mixed-script data path, authenticated idle status and completed shutdown
  and uninstall. UAC was disabled by the Sandbox environment.
- The runner passed its upgrade fixture, API listener checks, protocol
  fixtures, split routing and connection mode tests.

| Build | SHA-256 installer | SHA-256 portable ZIP |
| --- | --- | --- |
| 157 | 615f226fefb283429606dd7f4cde80bb459ebdf677a2a75f36a6b9512ccf99a0 | 621f07f7c25ee5d8aa59d61b4490340c84e0e6162b492e447edafc392779c54a |
| 158 | d9b8848903389024f21f6eec2d1ad4c933214c0376361162e012b46e9d5b913f | f28ae727d619ca9f6c234fc5369d35790659e4908b0faa63b5216d7d32e52af2 |

## Remaining coverage

Repeat on fully provisioned Windows 10 and 11 desktops with UAC and a
standard account. Recheck real profile upgrades, DNS families, LAN and IR
routing, provider-backed tunnels, independent uplinks and transitions,
forced termination and sleep/resume. An earlier audit-mode guest returned
to Windows Setup after suspend. No post-wake data was obtained.
Source-bound IPv4 HTTPS probes on Ethernet and Wi-Fi each returned HTTP 204
on one LAN. These probes do not establish independent ISP routing.

## Additional Windows 11 checks

Preview 158 opened a disposable copy of a populated preview 154 database
with automatic resume disabled. Integrity checks passed. Profile IDs,
types, names, group assignments, outbound and endpoint data, group URLs,
routing profiles and all 238 existing settings matched after normal exit.
The sample included WireGuard, Shadowsocks, VMess and Xray VLESS. No
standalone route rules were present. This checks local data preservation,
not a live subscription refresh or an upgrade from 2.2.0.
