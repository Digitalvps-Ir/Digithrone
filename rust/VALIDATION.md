# DigiThrone Rust preview verification

This is a local Windows x64 development build on the Rust feature branch. Stable is the read-only compatibility reference. Public release and automatic replacement are disabled.

The final Windows GNU x64 binary is a development build. All 34 native Windows tests and all 29 Linux tests passed. These suites overlap. Formatting and strict all-target Clippy passed for both targets.

## What was exercised

| Path | Result | Scope |
| --- | --- | --- |
| Store | PASS | Compared the protected v3 snapshot in memory against the existing reader. Includes group and profile fingerprints, settings, preference and workspace overlays, raw routes and rule counts. Verified rollback on invalid replacement. |
| Real proxies | PASS | Seven local profiles on Wi-Fi and Ethernet, each tested with HTTPS through HTTP CONNECT and SOCKS5 with remote resolution. 28 of 28 HTTPS responses were 204. All 14 temporary listeners released their ports. |
| VLESS | PASS for two saved profiles | Both transports completed real requests. This includes REALITY with XHTTP and encrypted VLESS over WebSocket with TLS. Results cover these specific parameters only. |
| WireGuard | PASS for two saved profiles | Both profiles had authenticated inbound traffic and established inner TCP connections on both interfaces. A validated LAN alternative was required for one Wi-Fi path. No cross-adapter fallback. |
| Split Apps, local | PASS | A real client made verified HTTPS requests with its explicit adapter opposite the server uplink. Both responses returned 200. Windows socket ownership and the local address matched each requested NIC. |
| Split Apps, policy | PASS | Checked precedence for reject, missing owner, direct destination, explicit NIC, exclusion and the selected app. This includes the six cases in tests/paths.rs. |
| Wintun | PASS in a network-disabled Windows Sandbox | Three starts with a real Wintun interface and two temporary IPv4 /1 routes. Windows attributed a TCP flow to the included test process. TCP round trips and captured UDP DNS through a local SOCKS fixture passed. Another three starts used the Rust mixed relay and a local VLESS peer checking the CONNECT header, requested IPv4 address, port and payload for TCP and DNS. All passed. These are isolated fixtures, not production providers. The lab uses a normal local listener and does not exercise the desktop-only listener PID guard. The adapter and routes were gone after shutdown. The final route table contained only loopback and no persistent routes. |
| Desktop | Native inspection | Viewed seven rows, globe, per-row metrics, the six inactive imported app records and the settings page. Confirmed the three-way mode popup and cancelled without changing the saved rules. The OS disabled animation on this machine. Only the title bar appeared in the accessibility tree. |

## Interpreting the results

The affected WireGuard peer had no usable UDP reply via its public endpoint on Wi-Fi. The public address matched the observed Wi-Fi egress. This is consistent with a hairpin NAT issue. It does not establish router firmware behavior. The authenticated local peer succeeded against the existing WireGuard public key. It is tied to the profile fingerprint, NIC and gateway identity, with validation before reuse. No private endpoint values or user profiles are part of the archive.

Dashboard probes use the original server address via Windows ICMP. One peer had no ICMP replies even when forwarded HTTPS worked. The ICMP loss column is not an end-to-end tunnel health measurement. A working loopback listener or adapter alone is not proof of working Internet egress.

## Reproduction

1. Run the locked formatting, Clippy and test commands in README.md. For a cross-build run the produced tests on Windows as well.
2. On the source workstation run `audit --verify-migration`. Pass the reference data to `audit --check` through a private, in-memory pipe. Never save the input to a file or log.
3. For each profile use `audit --local ID ALIAS` and keep stdin open. Use the printed loopback address for both HTTP CONNECT and SOCKS5h, verify TLS and the HTTP response, then close stdin. Confirm the listening socket is gone. Check WireGuard counters separately. To exercise a temporary app binding, append the client executable name and adapter alias. No test should modify system proxy or host routes.
4. Only in a disposable, offline Windows Sandbox, put tunlab.exe and the verified Wintun DLL together. Run `tunlab.exe --sandbox-test` elevated. Inspect the printed PASS lines and the final IPv4 table. Never run this mode on the physical machine. The lab rejects an existing default IPv4 route or a Stable adapter.
5. Check the installed controller, protected data checksum, system proxy and host tunnel before and after. Keep the two data directories separate.

## Remaining release blockers

- The isolated adapter and real outside proxies were tested separately. The complete desktop TUN session with live providers, DNS policy, handover, sleep, interrupted shutdown and recovery remains unverified. Captured non-DNS UDP is dropped. IPv6 and more-specific Windows routes may bypass capture. Domain sniffing and all raw policy combinations are incomplete.
- Two interfaces and different public IPv4 exits do not establish independent upstream providers or resilience to provider failure. No physical NIC was disconnected.
- Multi-peer WireGuard, additional carrier combinations and full Stable provider coverage including managed VPN clients remain incomplete.
- The Rust desktop still needs subscription refresh, full profile and settings editing, the rest of the secondary Pulse views, full localization, accessibility, physical multi-DPI and frame pacing checks. This was not a clean Windows 10/11 upgrade, rollback or MSVC release test.
- Do not replace Stable or publish this build. The Windows application itself is unsigned.
