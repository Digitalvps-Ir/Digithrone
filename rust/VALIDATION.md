# DigiThrone Rust preview verification

These checks cover the local x64 preview only. Keep the installed Stable application and its network configuration intact. All protocol probes use explicitly addressed loopback listeners.

## Release decision

| Priority | Location | Before | Current behavior | Impact |
| --- | --- | --- | --- | --- |
| High | src/tun.rs:51, src/desktop/view.rs:395 | No complete native system tunnel | Testable TCP packet ingress, inactive TUN control | A system tunnel still requires adapter management, DNS, UDP, routes, live process policy and crash recovery. |
| High | src/stream.rs:94 | Advanced profiles can be loaded | Unsupported encryption and REALITY or XHTTP are rejected | Some existing profiles cannot carry traffic. No weaker connection is substituted. |
| High | src/egress.rs:17, src/uplink.rs:156 | One system path | A supported server can be pinned to an adapter. The pin is checked against the profile and adapter before binding. | System DNS and Direct traffic still follow Windows. The separate application policy is not active on a live TUN. |
| High | src/tunnel.rs:410 | Listener startup alone could be mistaken for a working connection | The dashboard shows the local listener, initial WireGuard wait and terminal failures separately. Diagnostic counters record UDP retries. | One WireGuard path had no returning packets on one adapter. A live listener never guarantees a working remote peer. |
| Medium | src/desktop.rs:325, src/desktop/view.rs:689 | Long list of imported settings | Local controls are separated from the read-only imported records | Editing all imported values, provider management and subscription refresh remain incomplete. |
| Medium | src/desktop.rs:1076 | Replacing a native search could append to the previous term | Ctrl+A selects the current field, Persian and English text are accepted | Verified that a Persian country query replaced a protocol name and returned the correct three rows. |
| Medium | src/layout.rs:138, src/pulse.rs:325 | No automated dashboard geometry checks | Hit testing covers 90 size and page combinations. Globe pixels were checked at four sizes in each palette. | Physical DPI transitions and motion timing need device tests. |
| Medium | src/library.rs:246 | Stable was a required source for existing data | Optional protected snapshot import validates contents before commit and rolls back on corruption | An imported snapshot is independent of future changes in Stable. |
| Medium | src/desktop/view.rs:204 | Custom-painted controls | Keyboard shortcuts and a native text control work | Many actions are still missing from the UI Automation tree. |

## Reproduction

1. Run the locked build, formatting, lint and test commands in README.md. Run the Windows test executables on Windows even when compiled elsewhere.
2. On the source workstation run `audit --verify-migration`. Compare the decoded snapshot in memory with the existing reader using `audit --check`. Keep this input out of logs and files.
3. Confirm the preview is inactive on launch. Switch theme and density, return to the original values, test search, inspect flags, then run the ICMP test. Windows motion preferences take priority.
4. For each eligible profile, run `audit --local ID ALIAS` with a specific adapter and keep stdin open. Test HTTPS through HTTP CONNECT and SOCKS5 with remote name resolution. Check the actual egress socket, response status and tunnel counters. Close stdin and verify the listener releases the port. A loopback connection alone is insufficient.
5. Recheck the source snapshot hash, system proxy and installed tunnel status. Do not change the active Stable tunnel to exercise this preview.

## Evidence and boundaries

- **Pass** for formatting, strict Clippy, 31 tests on native Windows x64 and 27 tests under Ubuntu-Dev. The suites overlap. The build used the GNU Windows target. MSVC was not run here. The window icon and F2 shortcut were checked on Windows.

- **Pass** on the source workstation for the encrypted snapshot comparison, all seven profile fingerprints, group and route data, 238 settings, workspace and preferences. The migration transaction test rejects invalid replacement data in memory.
- **Pass** for native search, filtering, dark and light appearance, compact and normal modes, profile flags and separate endpoint metrics. The ICMP measurements use the OS path and do not represent tunneled latency.
- **Pass** for the first Shadowsocks profile and VMess with HTTPS 204 through both local proxy protocols on Ethernet and Wi-Fi. In the first 20-request matrix, 17 returned HTTPS 204. A second Shadowsocks profile timed out once after HTTP CONNECT on Ethernet. Six follow-up requests across both proxy protocols succeeded. Concurrent Shadowsocks sessions used the expected Windows source interfaces. Two different ISPs were not established.
- **Partial** for two WireGuard profiles. Both completed HTTPS on Ethernet. One completed HTTPS on Wi-Fi. The other had no incoming UDP replies on Wi-Fi. A longer run of the revised worker sent four datagrams, handled three transient errors and recorded Windows ConnectionReset 10054. The failure source remains unresolved. There was no cross-adapter fallback.
- **Not verified** for the tray context menu on this workstation, live Windows TUN, real split-app traffic, system proxy takeover on this workstation, network handover, sleep and resume, clean Windows installations, multi-peer WireGuard, full IPv6, assistive technology, high-DPI transitions and frame pacing on a motion-enabled device.
- **Not complete** for Pulse screen parity, profile editing, subscriptions, remaining VPN protocol coverage, recovery, installation and rollback. See README.md for the supported subset.

**Block** Stable replacement and public release until the high-priority gaps and the remaining feature parity checks are closed.
