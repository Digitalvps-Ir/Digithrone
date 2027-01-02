# DigiThrone Rust preview verification

This is the separate Rust preview channel. Stable remains the read-only reference. It is not replaced automatically.

## Preview 7 checks

Exercise fragmented sniffing and payload replay, synthetic name round trips, reject stale addresses, discard ambiguous DNS hints, verify JSON rollback, usage retention and clearing, PAC and quality ranking. Verify a two-hop proxy handshake and first-hop denial with local peers. On Windows check the Hysteria2 parser and TLS requirements. Run tunlab on an isolated Sandbox to exercise synthetic UDP replies using the original virtual address. Verify upgrade from Preview 6 in the guest. Keep external QUIC providers, real adapter changes and sleep/resume as separate acceptance checks.

For the optional QUIC test, start a disposable offline Windows Sandbox. Map the verified upstream Hysteria 2.14.2 amd64 binary and Test-QuicGuest.ps1 read-only into C:\QAIn, tunlab.exe read-only into C:\Tools and a fresh results directory at C:\QAOut. Run the script as WDAGUtilityAccount and require wrong-pin rejection, authenticated TCP and UDP reply lines, and the final pass marker in quic.txt. The guest creates a disposable certificate, a temporary 198.51.100.40/32 loopback address and a local server. The address and server are removed in the cleanup handler. Never include these test files in the release ZIP.

## Preview 6 checks

Run the resolver tests for independent preset selection, settings upgrade and corruption, rejection of out-of-range values, positive cache lifetime, eviction, isolation and actual loopback request counts. The cache defaults to zero. Test the F9 menu with the pointer and keyboard in an isolated library. Confirm cancelling preserves the current setting, defaults can be restored independently, and cache capacity survives restart. Use a disposable guest for install and Wintun tests.

## Preview 5 checks

Run the locked test suite on Linux with OpenSSL available on PATH. The test process creates a short-lived certificate in memory. Its test-only trust anchor is scoped to one asynchronous task and is never installed. Fixtures cover HTTP CONNECT, SOCKS5 authentication, relay selection, rejection of fragmented and mismatched UDP, and TLS failure without plaintext fallback. The Linux tests additionally exercise authenticated HTTPS, Trojan TCP and UDP, a mismatched certificate name and encrypted DNS over a loopback proxy. Run Windows CI for native storage, input and packaging regressions.

In an isolated guest verify a fresh install, a second launch, removal, and Wintun cleanup. In the subscription editor use synthetic proxy links and verify the protocol labels, disabled HTTP UDP diagnostic and DNS persistence. Keep upstream-client observations separate from test results. Never designate this build Stable based only on fixture tests.

## Preview 4 checks

Exercise F9 in the guest with synthetic DNS addresses. Verify changed and cleared values, rejection of malformed input, restart persistence and editing while the listener is busy. The offline Wintun fixture sends a UDP query to one destination, expects the configured TCP DNS target at a different IP and port on the synthetic VLESS peer, and checks delivery to the original socket. The portable DNS tests cover framing, truncation, invalid replies, name matching, blocked targets and ordered IP rules. Public DoT and physical uplink handoff require separate acceptance.

Check that setting keys and their translated labels are searchable independently of profile search. F8 must be passive. Exercise both themes, the smallest desktop window, navigation and recovery. Confirm network preference boundaries, restart persistence and restoration of older libraries. Verify that changing a physical interface does not silently select a different adapter for a pinned lookup.

The separate CI artifact contains the same revision of the offline Wintun harness. Use it with wintun.dll from the verified desktop package inside a disposable Windows guest with networking disabled. The harness must read back 1380 bytes on its temporary adapter before installing the pair of IPv4 routes. Test packets, cleanup and reconnect. Do not start it on a live workstation.

## Preview 2 checks

Run the locked test suite on Windows and Linux. The new fixtures cover fragmented VMess WebSocket replies and control frames, strict TLS option parsing, SOCKS5 UDP domain framing over Shadowsocks and DNS inside an isolated WireGuard pair. Windows tests cover account-protected checkpoint validation and undo, stale edit detection, adapter pin retention and changed route identities. The layout matrix checks hit targets across desktop sizes. The source branch workflow packages the x64 preview separately from Stable.

Manual checks should use a disposable library. Verify F7, F2, keyboard navigation, recovery confirmation, a second launch and cleanup. Live routes, network handover, hardware sleep, independent provider endpoints and accessibility tools require separate testing.

## Preview 1 verification

Use the GitHub Actions run at the release commit for the exact Linux and Windows MSVC results. The pipeline checks formatting, strict Clippy and locked tests. Its Windows job builds the release executable and stages the verified rules and Wintun binaries. An ephemeral runner tests per-user setup, launch, ordinary close, a second install, relaunch and uninstall. A second install exercises a same-version reinstall. It does not demonstrate an upgrade from Stable or an operating system rollback.

Additional tests cover opt-in subscription consent, retry timing and reset, exclusive library access, route translation, protocol-specific decisions, and DNS path selection. Scheduled download tests use synthetic data. They do not prove an unattended live provider refresh. A valid package digest is not a publisher signature.

## Historical development runs

The results below are earlier measurements, not live provider acceptance for Preview 1.

The final Windows GNU x64 binary is a development build. All 45 native Windows tests (35 library, 8 compatibility, 1 paths, 1 relay) and all 36 Linux tests (26 library, 8 compatibility, 1 paths, 1 relay) passed. These suites overlap. Formatting and strict all-target Clippy passed for both targets.

## Persian typography preview

Two additional native desktop tests passed. Windows GDI selected Vazirmatn Regular, Medium and SemiBold with weights 400, 500 and 600. Measurements at 96, 120, 144, 168 and 192 DPI and a return to 96 DPI checked the font heights and representative button widths. A 17 px Persian heading exceeded the 28 px line box at 96 DPI. The 16 px heading measured 27 px there and fit at the remaining test scales. These are Windows font metrics, not physical monitor handoff tests. The other test covered mixed script labels, display counts, numeric endpoints and Persian search normalization.

The Windows desktop was inspected in a separate QA library across Profiles, Routing, Settings, Split Apps and Subscriptions. Checked both color themes, mouse focus and keyboard input. A synthetic profile with a Persian name, Persian digit and Latin protocol was found using Arabic kaf and the matching ASCII digit. A different digit yielded no matches. No connection was started.

The 45 Windows library and integration tests also passed when rerun. No networking implementation was changed. The previous network results below remain historical.

## Manual subscription preview

- The Windows compatibility check read the current v3 snapshot and matched the reference reader. The in-memory migration and rejected replacement check passed.
- A manual HTTPS read from one saved source validated two profiles in memory. This was a parsing check only. No provider tunnel or network handover was tested.
- Native Windows tests use an in-memory SQLite database and user DPAPI. These cover duplicate rejection, retention of identical profiles, stale writes, invalid replacement, reset and scoping an overlay to its source. Import tests include single-peer WireGuard links.
- The Windows desktop check opened Subscriptions with F6, used Insert to enter a synthetic HTTP URL, observed masking and rejection, and cancelled with Esc. No real URL was typed or recorded. This check is separate from testing the download and storage layers.
- The archive contains the GNU x64 development executable, local rule sets, verified Wintun DLL, licenses and documentation. No user data or audit utilities are required in the archive.

### Isolated desktop acceptance

The final preview was started with the repository's Start-IsolatedPreview.ps1 helper and a fresh QA session. F6 and Insert opened the masked field. A synthetic localhost VLESS URI imported one profile while the app remained disconnected. Repeating the same import showed a duplicate warning. The disposable SQLite library had one local profile, no subscription records, and a successful integrity check. Neither the fixture name nor its host appeared in plaintext. Restarting with the same session restored that single profile. Four Tab presses from Profiles reached Subscriptions. The final build also rejected a plain HTTP URL.

A separate Windows Security dialog for the Python launcher obscured part of the window and prevented mouse verification. No firewall permission was granted. Keyboard paths were exercised. An end-to-end live write and reset from the desktop and visual checks at different physical DPI settings are still outstanding.

## Earlier network preview results

The following observations belong to earlier builds. The subscription preview did not repeat the live adapter or provider matrix.


| Path | Result | Scope |
| --- | --- | --- |
| Store | PASS | Compared the protected v3 snapshot in memory against the existing reader. Includes group and profile fingerprints, settings, preference and workspace overlays, raw routes and rule counts. Verified rollback on invalid replacement. |
| Real proxies | Intermittent | 24/28 HTTPS 204 responses through HTTP CONNECT and SOCKS5h. Four failures on one WireGuard profile. All 14 temporary listeners released their ports. |
| VLESS | PASS for two saved profiles | Both transports completed real requests. This includes REALITY with XHTTP and encrypted VLESS over WebSocket with TLS. Results cover these specific parameters only. |
| WireGuard | Partial | During a separate same-host comparison an earlier binary and this build each returned both HTTPS responses on Wi-Fi via the authenticated LAN peer. Neither received a WireGuard reply on Ethernet via the public endpoint. Affected profile only. The other profile had two successful HTTPS requests on each adapter. |
| Split Apps, local | PASS | A real client made verified HTTPS requests with its explicit adapter opposite the server uplink. Both responses returned 200. Windows socket ownership and the local address matched each requested NIC. |
| Split Apps, policy | PASS | Checked precedence for reject, missing owner, direct destination, explicit NIC, exclusion and the selected app. This includes the six cases in tests/paths.rs. |
| Wintun | Three runs passed in an offline Windows Sandbox | Each run created a real Wintun adapter and two temporary IPv4 /1 routes. The Rust mixed relay connected to a local VLESS peer. Verified TCP and captured DNS, Windows UDP owner attribution, Split Apps include, four general UDP round trips of 19, 1200, 91 and 1370 bytes through one association and a separate blocked destination. No connection for the blocked address arrived at the peer during the observation window. Routes were restored on shutdown. This lab uses a normal local listener and does not exercise the desktop-only listener PID guard. |
| Desktop | Native inspection | Independently observed Shadowsocks 2/3 and VLESS 3/3 after changing selection with F4 tests on the Windows default route. The correct result remained on each row. This is separate from tests explicitly pinned to a NIC. Only the title bar appeared in the accessibility tree. |

## Local UDP ASSOCIATE checks

An encrypted loopback test checked three replies on one association, rejection of a packet from the wrong source and a fragmented request, and port release after closing TCP. Offline file import tests covered four Base64 encodings, line wrapping, malformed batches and a nested envelope.

Each full external round used six queries per profile per adapter through a single SOCKS5 UDP association. Seven profiles, an IPv4 DNS target, a fresh query ID and a four-second deadline per sample. No retransmission. An unanswered association can account for six misses. These are counts of valid replies and are not estimates of general packet loss.

| Round | Ethernet | Wi-Fi |
| --- | --- | --- |
| 1 | 34/42 | 35/42 |
| 2 | 35/42 | 29/42 |

One public WireGuard endpoint gave no Ethernet responses in either round. The corresponding LAN path returned 6/6 then 5/6 over Wi-Fi. A VMess Wi-Fi association gave 0/6 then 6/6. A Shadowsocks Wi-Fi association gave 6/6 then 0/6. Some requests ran alongside other network checks. The adapter counters showed no local discard or error increments. These observations do not isolate an upstream cause.

## Final paired diagnostic

The Rust CLI ran three queries per cell on each adapter. Session uses one local UDP ASSOCIATE control connection and the configured destination policy. Fresh uses a new carrier association per sample on the same listener. They are separate tests. They do not establish equivalent behavior for every policy.

| Profile family | Wi-Fi session | Wi-Fi fresh | Ethernet session | Ethernet fresh |
| --- | --- | --- | --- | --- |
| WireGuard A | 2/3 | 3/3 | 0/3 | 0/3 |
| Shadowsocks A | 0/3 | 0/3 | 3/3 | 3/3 |
| Shadowsocks B | 0/3 | 0/3 | 3/3 | 3/3 |
| VMess | 2/3 | 3/3 | 3/3 | 3/3 |
| WireGuard B | 3/3 | 3/3 | 3/3 | 3/3 |
| VLESS A | 3/3 | 3/3 | 3/3 | 3/3 |
| VLESS B | 3/3 | 3/3 | 3/3 | 3/3 |
| Total | 13/21 | 15/21 | 18/21 | 18/21 |

A separate SOCKS test for Shadowsocks A then succeeded on both adapters with three valid replies each. Windows reported a UDP source on the requested adapter during each repeat. A separate Split Apps override sent verified HTTPS through the opposite NIC in both directions. Each gateway answered 5/5 ICMP requests and each physically bound HTTPS control returned 204 from gstatic and 200 from GitHub. Both Windows packet-error counters remained zero. No conclusion about a specific ISP, service or the root cause of intermittent UDP follows.

The native dashboard was opened again from the packaged binary after localization changes. Refresh showed seven profiles. Settings listed 238 imported entries. The app list showed six inactive entries. No host proxy or TUN change was made. The guest Wintun tests used the same packet-processing code.

## Earlier baseline on the previous build

These are three sequential rounds of the three-sample profile diagnostic. Each round covered two WireGuard, two Shadowsocks, one VMess and two VLESS profiles on both adapters. The test sent an example.com A query to 1.1.1.1 port 53 through a fresh UDP association with a four-second deadline, checked the question and response header, and counted incomplete runs as failures. No user TUN or OS proxy was toggled. This path is separate from DNS-over-TCP in the TUN packet handler.

| Round | Ethernet | Wi-Fi | Total |
| --- | --- | --- | --- |
| 1 | 18/21 | 12/21 | 30/42 |
| 2 | 21/21 | 19/21 | 40/42 |
| 3 | 21/21 | 20/21 | 41/42 |
| Aggregate | 60/63 | 51/63 | 111/126 |

The first round missed three responses for one WireGuard profile on each adapter and all six Shadowsocks responses on Wi-Fi. In rounds two and three only Shadowsocks on Wi-Fi missed responses. Direct UDP controls to two public DNS resolvers also received no valid responses in 12 attempts. These observations cannot isolate a particular driver, app, network or provider as the cause. The ratio is diagnostic success, not a general packet-loss measurement. No QUIC or game traffic is inferred from DNS replies.

## Interpreting the results

The affected WireGuard peer had no usable UDP reply via its public endpoint on Wi-Fi. The public address matched the observed Wi-Fi egress. This is consistent with a hairpin NAT issue. It does not establish router firmware behavior. The authenticated local peer succeeded against the existing WireGuard public key. It is tied to the profile fingerprint, NIC and gateway identity, with validation before reuse. No private endpoint values or user profiles are part of the archive.

Dashboard probes use the original server address via Windows ICMP. One peer had no ICMP replies even when forwarded HTTPS worked. The ICMP loss column is not an end-to-end tunnel health measurement. A working loopback listener or adapter alone is not proof of working Internet egress.

## Reproduction

1. Run the locked formatting, Clippy and test commands in README.md. For a cross-build run the produced tests on Windows as well.
2. On the source workstation run `audit --verify-migration`. Pass the reference data to `audit --check` through a private, in-memory pipe. Never save the input to a file or log.
3. For each profile use `audit --local ID ALIAS` and keep stdin open. Use the printed loopback address for both HTTP CONNECT and SOCKS5h, verify TLS and the HTTP response, then close stdin. Confirm the listening socket is gone. Check WireGuard counters separately. To exercise a temporary app binding, append the client executable name and adapter alias. No test should modify system proxy or host routes.
4. Run `audit --udp-session ID ALIAS` for the SOCKS path. Run `audit --udp ID ALIAS` for each carrier and adapter. Record failures as well as successes. Only the fresh carrier probe operates independently of destination rules. The desktop F4 action checks the destination rule first.
5. Only in a disposable, offline Windows Sandbox, put tunlab.exe and the verified Wintun DLL together. Run `tunlab.exe --sandbox-test` elevated. Inspect the printed PASS lines and the final IPv4 table. Never run this mode on the physical machine. The lab rejects an existing default IPv4 route or a Stable adapter.
6. Check the installed controller, protected data checksum, system proxy and host tunnel before and after. Keep the two data directories separate.

## Remaining Stable blockers

- The isolated adapter and real outside proxies were tested separately. The complete desktop TUN session with live providers, DNS policy, handover, sleep, interrupted shutdown and recovery remains unverified. SOCKS5 UDP domain names, IP fragmentation and attribution behind the shared Windows DNS service remain unsupported. Sustained UDP throughput, roaming and loss recovery on Wi-Fi remain unverified. IPv6 and more-specific Windows routes may bypass capture. Domain sniffing and all raw policy combinations are incomplete.
- Two interfaces and different public IPv4 exits do not establish independent upstream providers or resilience to provider failure. No physical NIC was disconnected.
- Multi-peer WireGuard, additional carrier combinations and full Stable provider coverage including managed VPN clients remain incomplete.
- The Rust desktop still needs live unattended subscription validation, full profile and settings editing, the rest of the secondary Pulse views, full localization, accessibility, physical multi-DPI and frame pacing checks. This was not a clean Windows 10/11 upgrade, rollback or MSVC release test.
- Do not promote this preview to Stable. The Windows application itself is unsigned.
