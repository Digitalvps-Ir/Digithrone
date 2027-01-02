# DigiThrone for Windows · Rust preview

This is an independent migration target. Stable still uses the previous desktop and engine. This preview has no auto-start, service registration, auto-connect or automatic OS proxy changes. It does not launch a Python, Qt, WebView2 or Go controller. It uses native Windows APIs and libraries including bundled SQLite, so a Rust application build is distinct from a dependency tree written entirely in Rust.

## Windows x64 preview

Install **DigiThrone-Rust-Preview-Setup-x64.exe** for the current account or extract the entire x64 ZIP to its own directory. Verify the SHA256SUMS file before opening it. The preview is unsigned. It has a dedicated Start menu entry and per-user folder. Do not copy it over Stable. The installed and ZIP applications share the Rust user library. Launching another copy of this build for the same library brings the existing window forward. Close older development builds before opening the preview. Uninstall removes program files and retains user data.

TUN is experimental. Test only in a disposable Windows environment with no other VPN or active remote session. Storage isolation alone does not isolate routing.

## Build and test

On x64 Windows use stable Rust with MSVC build tools and the Windows SDK. From this directory run

```sh
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
cargo build --locked --release --bin digithrone-rust
```

For a distributable MSVC build, use the static runtime and explicit target from PowerShell. A normal developer build may depend on the Visual C++ Redistributable. Packaging checks the PE imports and excludes that dependency.

~~~powershell
$env:CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_RUSTFLAGS='-C target-feature=+crt-static'
cargo build --target x86_64-pc-windows-msvc --release --locked --bin digithrone-rust
./tools/Package-Preview.ps1
~~~

For cross builds, install MinGW and the Windows GNU Rust target. The generated test executables still need to run on Windows.

```sh
rustup target add x86_64-pc-windows-gnu
cargo test --locked --release --target x86_64-pc-windows-gnu --no-run
cargo build --locked --release --target x86_64-pc-windows-gnu
```

Keep the executable named **digithrone-rust.exe**. Stable uses process names to identify its controller. If the selected route references local binary rule sets, put matching files in a directory named `rule-sets` next to the executable. If the directory is absent, the loader checks the existing per-user Stable rule directory. Missing or unsupported rule files prevent activation.

For a clean profile library during desktop tests, use the repository helper from PowerShell in this directory.

```powershell
.\tools\Start-IsolatedPreview.ps1 -Executable .\target\release\digithrone-rust.exe -Session demo
```

This directs the child process to a disposable local data directory. Reuse the same session name to check persistence, or omit it for a new directory. No data is automatically deleted. This isolates only application storage. Use synthetic profiles and leave the system proxy and TUN off. Use a disposable VM for network integration.

## Persian desktop text

The Windows executable embeds the repository's Vazirmatn Regular, Medium and SemiBold fonts. Windows loads them privately for this process. No system font installation is required. Keep Vazirmatn-OFL.txt with distributed binaries. Persian labels use 13 logical pixels for normal and medium text and 16 for headings. Technical fields such as host:port remain left-to-right. The profile search recognizes alternate Arabic and Persian letter forms and digits without changing stored names. Windows supplies its own fonts for system dialogs and menus.

## Preview 7 additions

* **B** or Shift + Test all runs a new ICMP measurement and selects one of the visible, supported profiles when idle. Ranking is by loss, ping, jitter and then ID. Incomplete samples are excluded. This does not dial a server or measure throughput.
* **F2 → Connection** can export a browser PAC for a fixed preview port, bypassing only loopback names and addresses. Configure the PAC in the browser yourself. Export does not change Windows settings. Regenerate after changing ports. Optional local usage history records proxy totals at normal session end, attributed to that UTC day. It stores up to 30 days of totals in a separate SQLite file, with no profile, host or app identifiers. Crashes can lose an unfinished session. Toggle off to stop recording or choose Clear to erase history.
* **F9** adds four independent, initially disabled options. HTTP Host and TLS SNI inspection uses a bounded first read on selected TCP ports without decryption. Reverse mapping remembers short-lived unambiguous IPv4 answers observed by the TUN resolver. A shared IP or encrypted client DNS can prevent identification. FakeIP synthesizes short-lived IPv4 addresses for eligible proxied DNS names in 198.18.0.0/15 and maps the name back for TCP and UDP. It reserves this range during capture. Reconnect clients after restarting the tunnel. Keep it off on networks using this range. **Proxy IPv4** explicitly uses the direct resolver for the final proxied destination and can reveal the hostname to it. Leave off for server-side name resolution.
* F9 accepts a small, versioned DigiThrone DNS JSON overlay, for example `{"version":1,"sniffing":true,"reverseMapping":true}`. Export a new file to inspect all supported fields. Invalid fields fail the whole import. Review changes before saving. Keep exported resolver names and hosts private.
* A two-hop TCP profile uses `chain://socks5://entry.example:1080|httpsproxy://exit.example:443#Office`. Each hop accepts SOCKS5, HTTP(S) CONNECT or Trojan. Only the entry is pinned to a physical adapter. The exit name is passed through the first hop. Both hops must succeed. No UDP or automatic fallback is provided. F7 edits the entry address and profile name.
* Windows can import single-port `hy2://password@server.example:443/?sni=server.example` and `hysteria2://` profiles. The Rust QUIC adapter supports authenticated TCP streams and server-enabled UDP datagrams. Certificate verification is mandatory. An optional `pinSHA256` specifies a trusted certificate fingerprint as 64 hex digits or colon-separated bytes. Obtain it from the server owner before importing. Port hopping and obfuscation parameters are rejected. Validate against your provider before relying on it.

### Windows VPN lab

At the bottom of F2 → Connection, create a personal profile with the Windows wizard or review eligible entries and explicitly dial one. Choose a fixed IKEv2, L2TP/IPsec or PPTP protocol and mandatory encryption. Weak authentication settings, automatic fallback, login credential reuse, reconnect flags and command hooks are rejected. PPTP is obsolete and suitable only for controlled compatibility tests. Windows handles authentication. Profiles in this section use Windows routing, outside the proxy and Split Apps engine.

Dialing can replace the default route and interrupt remote access. The preview checks the phonebook entry again after confirmation and refuses to start with a detected VPN, an active preview session or enabled proxy. It only requests disconnection of the same handle, entry GUID and correlation GUID. Windows can keep a connection alive after a crash. Check Windows VPN settings if ownership cannot be proven. Real-provider authentication and route restoration remain separate acceptance tests.

## Using the preview

| Control | Behavior |
| --- | --- |
| Profiles, Routing, Settings, Split Apps, Subscriptions or Tab | Navigate with arrow keys, Home, End and Page Up/Down. |
| Notification icon | Click to show the window. Right-click to open the menu for Settings (F2) or normal exit. Closing the window exits the preview. |
| Import file or I | While idle, import a single-peer WireGuard .conf or a UTF-8 file of supported ss, vmess, vless, wg, wireguard, socks, socks5, http, https or trojan links. A single Base64 envelope is accepted, including line wrapping, standard and URL-safe alphabets and optional padding. URLs are never fetched automatically. The limit is 1 MiB and 2048 entries per file. One invalid entry rejects the batch. No external commands run. |
| Subscriptions or F6 | While idle, press Insert to enter one masked profile URI or an HTTPS subscription. Enter imports the local profile without connecting or downloads the subscription. Esc cancels. In the list, press Enter to update the selected source. Delete asks for confirmation before removing a Rust-only group or restoring the original imported group. Esc returns to Profiles. |
| Delete on Profiles | Confirm removal of a locally imported profile. Stable entries cannot be removed here. |
| Folder icon | Copy the current protected v3 snapshot to the local library after confirmation. An invalid replacement rolls back. |
| F or click the search box | Search profile names, country and protocol. Ctrl+A selects the search text. Escape clears the search. The group button cycles the available groups. Select a metric header to sort. |
| Sun or moon, or L | Toggle the dark or light palette and save it in the local library. The local globe uses the profile country, flag or name. A pin is metadata, never proof of an exit address. |
| Globe in toolbar or U | While idle, cycle the selected profile between Windows routing and available uplinks. Applies to outer IPv4 server sockets only. Local proxy mode uses Windows routes for DNS and unpinned Direct traffic. TUN Direct sockets are bound to physical uplinks. Account protected bindings check the adapter identity and profile fingerprint. Missing adapters and changed profiles require reselection. |
| Refresh or R | Reload the v3 snapshot and Rust library. Reset any session-only route override. |
| Test all or T | Sample each filtered host 5, 10 (default) or 20 times using IPv4 ICMP over the current system route. Timeouts count as loss. DNS or API failures show N/A. Jitter uses adjacent replies. The row refresh icon tests a single host. These samples follow Windows routes even when a profile has an uplink pin. A ping does not prove a VPN handshake. |
| Test UDP or F4 | From Profiles while idle, run three independent UDP checks through the selected profile to the F9 target (default 1.1.1.1 port 53). The footer shows valid responses and the mean time for successes. Results stay with the profile in memory. At 936 logical pixels or more, the list includes a UDP column. A narrower window shows the selected result on the test button. Changing an uplink clears that profile's old result. Direct or blocked test destinations are refused by the UI. No system route is added. |
| Split Apps or F3 | While idle, choose an EXE with Insert. Select inclusion, exclusion or a physical uplink. M opens the list mode menu for an existing list. The off setting retains names. Delete removes a rule. Restore reloads the imported rules. Rules are stored separately with DPAPI. In local proxy mode only clients connecting to that listener are classified. |
| TUN IPv4 | Experimental and off on startup. Requires administrator rights, an empty WinINet proxy state, and the verified amd64 Wintun 0.14.1 DLL beside the EXE. Choose a server uplink with U if more than one is present. Use an isolated machine. Do not start alongside Stable, another VPN or a remote session. |
| Routing → Use route | Choose a route while idle. The preview validates and remembers the route in its private store. If the source policy changes, select a route again before connecting. |
| Edit or F7 | While idle, edit the name, server and port of a local profile. Editing an imported base or subscription endpoint creates an independent local copy. Its source is unchanged. |
| Settings or F2 | Use Left and Right for Appearance, Connection, Recovery, Status, Details and DNS (F9). Use Up, Down and Enter to choose an action. Appearance contains theme, motion and row spacing. Connection contains the listener port, ICMP sample count, Split Apps, IPv4 tunnel MTU, test concurrency and ping timeout. Press Enter to edit numeric values while idle, Enter again to save or Escape to cancel. Details filters imported settings by key or translated label with F. Sensitive values stay masked. |
| Status or F8 | Inspect the active or selected profile, listener, traffic, duration, per-profile quality and WireGuard reset counter. Opening the page does not send probes. |
| Settings → Recovery | Create a same-account checkpoint, restore it, or return to the state saved automatically just before the last restore. Hourly updates must be enabled again after restoration. |
| Settings → Connection → Local port | Enter digits and press Enter to save. Escape cancels. Zero lets Windows choose a free port. The port is exclusive to this preview and is used on the next local start. Occupied ports fail without stopping other software. |
| Start local or Enter on a profile | Listen on IPv4 loopback for SOCKS5 CONNECT and UDP ASSOCIATE, HTTP CONNECT and ordinary HTTP. Any local process able to reach this address can use it. Selecting another row does not silently switch a running connection. |
| Enable system proxy | Explicitly request a WinINet proxy only from an empty direct state. Existing proxy or PAC state prevents activation. |
| Stop local | Release owned proxy settings and close the listener and active connections. Normal exit also attempts cleanup. |
| Restore proxy | After abnormal exit, request cleanup of an exact matching ownership record. Check Windows settings on error. When system proxy is enabled, a second copy of this executable runs only as a recovery helper. |

The program reads the current user's encrypted v3 snapshot in memory. New installations can start empty with a LAN-direct route. Explicit imports are protected individually with Windows DPAPI in `%LOCALAPPDATA%\DigiThroneRust\local-v1.sqlite`. A checksum catches accidental damage to the stored envelope. The preview never writes the original Stable database. Unless you select the folder action it displays the current v3 file in memory. The folder action imports an independent DPAPI-protected snapshot, validates it in a transaction and preserves local additions. After import, Refresh reads the local snapshot. Reimport explicitly to update the base. The copy is tied to the same Windows user. The Rust library also persists its own imported profiles, interface pins, UI settings and listener port. An unreadable database is an error.

### Windows proxy recovery

The preview starts a same-user helper only when explicitly enabling the Windows proxy. It waits for the specific desktop process to exit and never opens a desktop window, starts a tunnel or installs a service. The desktop waits for its readiness before applying WinINet settings. A clean stop releases the proxy and ends the helper. If the desktop process alone exits unexpectedly, the helper checks the exclusive recovery file, session identifier and exact WinINet proxy server and flags. It leaves mismatched settings alone. If the helper stops first, the running desktop tries to release WinINet and keep its local listener available. A stopped local backend also triggers a cleanup attempt.

If both processes are terminated, the computer loses power or the previous port has already been reclaimed, review Windows settings and use **Restore proxy** from the stopped desktop after checking that no other application needs the address. Manual recovery supports older two-byte records. Older previews cannot read the new record, so recover before downgrading. This protects the Windows user proxy only. TUN has separate networking and recovery behavior.

### Subscription updates

Updates are manual by default. After a successful manual update select the subscription and press A or click the hourly control to opt in. Repeat to disable. Consent follows only that protected feed revision and its verified replacements. Reset clears consent. While the app is running and disconnected, a one-minute timer picks at most one eligible group. Updates are due after one hour. A failed automatic attempt has a 15-minute in-session cooldown. No timer changes an active connection. The desktop uses a worker with Windows Internet settings. Use a trusted HTTPS endpoint that returns HTTP 200 without redirects or interactive authentication. No URL credentials or fragments are accepted. The client requests no cookies or cache writes. The limit is 8192 UTF-8 bytes for the URL and 2 MiB for the response. A plaintext or single Base64 list must parse in full and contain 1 to 512 unique supported outbounds. There is no scheduled fetch on startup.

A refresh writes only the Rust library. An account-protected record contains the URL, timestamp and profiles. The transaction rejects duplicate sources and stale writes. Unchanged Rust outbounds retain their profile IDs across refreshes. A changed outbound gets a new identity and needs a new adapter choice. Bindings on the original v3 profiles stay with those profiles. A v3 group containing a manual edit, deletion or move is protected from refresh. Invalid payloads do not replace the previous copy. If another preview edits the same library, use R to reload it. There are limits of 128 saved overrides and 32 MiB of protected feed data.

Build the separate audit utility to run `audit --verify-feeds`. This contacts every saved v3 source using its stored URL and reports counts only. No local subscription refresh is committed. A parsed profile has not yet been tested for connectivity.

## Coverage and outstanding work

| Area | Working path | Outstanding before Stable replacement |
| --- | --- | --- |
| Profiles | v3 group, profile, edit and preference overlay, transactional imports, manual and opt-in hourly HTTPS refresh, reset, local endpoint editing and same-account rollback | Older stores, credential and transport editors, portable recovery |
| Desktop | Pulse Win32 RTL layout, country globe, relay counters, per-profile UDP check, ICMP, search, filters, saved route selection, profile editor and grouped settings | Secondary Pulse screens, complete localization and UI Automation support, settings editors and diagnostics |
| Proxy | Hysteria2 on Windows, two-hop TCP chains, SOCKS5 TCP and same-server UDP, HTTP(S) CONNECT, Trojan TCP/UDP over verified TLS, Shadowsocks AEAD, VMess AEAD over TCP, WebSocket and certificate-verified TLS, VLESS TCP, WebSocket, TLS, supported encrypted VLESS and REALITY XHTTP via a pinned Rust library on Windows | Additional combinations of transport, flow and encryption, fragmentation and remaining providers |
| WireGuard | One peer with BoringTun and an isolated smoltcp IPv4 stack, in-tunnel DNS, TCP and UDP, SOCKS5 hostname datagrams over peer DNS, permitted IP checks and pinned LAN gateway validation | Multiple peers, handover and IPv6 |
| Destination policy | Ordered raw and structured destination rules, TCP/UDP filters, IP version, ports and ranges, inversion, keyword matching, local binary domain and IP sets, reject, direct and proxy | Full rule grammar, encrypted client DNS and additional application protocols. Direct uses the current OS route, which may include another VPN. |
| Windows networking | WinINet ownership and recovery, adapter inventory, socket owner lookup, interface binding, Split Apps editor, Wintun capture with two owned IPv4 /1 routes, TCP, UDP, bounded IPv4 UDP reassembly and captured DNS | Other fragmentation, IPv6, DNS policy, full VPN and dual ISP validation, recovery after sleep and network changes |
| Distribution | Windows MSVC and Linux CI, preview installer, ZIP and SHA-256 manifest | Signed release pipeline decisions, upgrade and rollback, clean-machine coverage and full regression testing |

The `audit` binary reads the Stable snapshot. Its default report excludes profile names, endpoints and secrets. `--local ID` starts a loopback listener for a supported Stable profile until standard input closes. Do not pipe private configuration into logs or commit user data. Offline integration tests include synthetic encrypted WireGuard packets, a TCP exchange through the packet ingress, a fragmented WebSocket response and proxy ownership conflicts.

## Proxy profiles in Preview 5

Use **F6 → Insert** for a single link, **I** for a UTF-8 file or refresh a subscription. Choose a server and edit its public fields with the normal profile editor. Search for SOCKS5, HTTP, HTTPS or Trojan. Respect provider requirements before using a link.

* SOCKS5 supports username/password or no authentication. UDP ASSOCIATE requires the relay IP to match the TCP peer or be unspecified. Fragmented UDP and third-party relay addresses are refused.
* HTTP and HTTPS use CONNECT with optional Basic authentication. Proxy transport is TCP only. Plain HTTP and SOCKS5 do not encrypt proxy credentials. Use them only on trusted networks. For manual entry use `httpproxy://host:port` or `httpsproxy://host:port`. An ordinary HTTPS URL without user info remains a subscription in the single-link field. Files accept HTTP(S) proxy authorities with an explicit port. Web paths and subscription queries cannot become proxy settings.
* Trojan uses TCP with verified TLS, optional SNI and the standard UDP framing. WebSockets, gRPC, TLS verification bypass and unsupported query options are rejected. The TLS identity does not change when the tunnel pins a numeric server IP.
* Connection tests for the new protocols use local fixtures. Provider-specific options, automatic proxy chains and full desktop-client parity are still outstanding. Do not copy real credentials into tickets, screenshots or shell history.

## Connection preferences and DNS

The preview keeps these options in its own local database and includes them in restore points. The TUN MTU range is 1280–1500 bytes. The preview verifies the MTU on its newly created Wintun interface before adding capture routes. It never writes the MTU of a physical interface. Test concurrency is 1–16 and the ICMP timeout is 200–5000 milliseconds per attempt. These options apply to the next start or test.

### DNS controls in F9

Use the DNS tab in F2 or press F9. Stop the active listener before editing. Click a value or hit Enter. Enter saves and Esc cancels an address edit. Clear an address to restore its default. This does not edit the Windows resolver or imported profiles.

* **Resolver shortcuts** open on the direct, bootstrap and tunnel DNS rows. Pick HTTPS or TLS for [Cloudflare](https://developers.cloudflare.com/1.1.1.1/encryption/), [Google](https://developers.google.com/speed/public-dns/docs/secure-transports) or [Quad9](https://docs.quad9.net/services/). Choose the custom entry to edit the address, or the last entry to restore the default for just this role. Choosing a public resolver sends applicable DNS questions to that provider on subsequent use. Opening or cancelling the menu performs no query.
* **Direct DNS cache** starts disabled. Enter 1–1024 names to enable it for a custom direct DNS server, or clear the field to turn it off. A listener caches validated positive IPv4 responses in memory for up to five minutes, respecting the shortest A or CNAME TTL. It does not cache failures or reuse answers across interface aliases, resolvers or new sessions. Disconnect and reconnect to discard cached results. Windows resolver calls, bootstrap and DNS forwarded over the proxy do not share this cache.
* **Domain Strategy** cycles through AsIs, IPIfNonMatch and IPOnDemand. AsIs leaves proxy names alone. IPIfNonMatch checks IP rules if no explicit rule matched. IPOnDemand looks up names when an eligible IP rule precedes or overlaps the first name match. Both opt-in modes disclose names to the direct resolver. An explicit matching reject takes precedence. IP rules are evaluated in order and a direct dial reuses the selected answer. Proxied destinations keep the original name. DNS failure stops the request. IP-only packets from TUN have no original hostname to classify.
* **Direct DNS** resolves IPv4 names on direct paths and for IP rules. **Bootstrap DNS** resolves the proxy endpoint. With no override the normal resolver and adapter pin apply. Custom formats include an IPv4 address, udp://IP:port, tcp://IP:port, tls://hostname@IP:port, https://IP/dns-query or https://hostname@IP:port/dns-query. The host before the @ sign is the TLS name. The numeric address avoids a second lookup. HTTPS negotiates HTTP/2 or HTTP/1.1 via ALPN and uses POST with a bounded DNS message body. Redirects, credentials, query parameters, compression and ambiguous lengths are rejected. TLS validates the hostname against the bundled root set. A truncated UDP response retries the same resolver over TCP. An unsuccessful custom request does not retry through the OS.
* **TUN DNS** is an optional IPv4 TCP, DoT or DoH endpoint for captured proxied port 53 traffic. Encrypted requests are carried over the selected proxy and correlate the reply with the question. A conflicting TCP policy blocks translation to avoid sending an encrypted query in plaintext. The original owner and routing checks still apply. The proxy must be allowed to reach the new destination. This does not intercept browser DoH, rewrite split direct DNS or replace the in-peer WireGuard DNS service.
* **Tunnel query filter** defaults to Off. Click or press Enter to suppress AAAA, HTTPS/SVCB, or both for proxied TUN DNS requests on port 53. Matching queries receive NOERROR with no answer records. This can affect dual-stack connectivity and service discovery. It does not disable OS IPv6 or affect direct applications.
* **UDP probe server** sets the IPv4 DNS endpoint for the F4 diagnostic. Clear it to restore 1.1.1.1:53. The check requires a proxy route to that target. Changing DNS preferences clears previous measured UDP counts.
* **Hosts** accepts comma-separated exact names such as `app.example=192.0.2.1,db.example=192.0.2.2` for direct lookups and IP rule resolution. The editor is limited to 144 characters. **Direct timeout** accepts 200–5000 ms, default 5000. After changing physical networks on the same adapter or the default route, reconnect before using a cached direct result.

These controls cover part of the [Throne settings](https://github.com/throneproj/Throne/blob/4c7ce3f7b326c34f5435f71e6a5dc183cea77a69/src/database/SettingsSchema.cpp) and [v2rayN options](https://github.com/2dust/v2rayN/blob/1883178b5f1e222b6c6db2782e7a3d989b7cc18f/v2rayN/ServiceLib/Models/Configs/ConfigItems.cs). The JSON format above is specific to DigiThrone. Arbitrary core JSON is unsupported.

With default DNS, explicit physical uplinks use [DnsQueryEx](https://learn.microsoft.com/windows/win32/api/windns/ns-windns-dns_query_request) with a nonzero interface index for adapter-bound lookups. A missing or replaced adapter fails the binding. Unpinned direct mode still follows Windows. Profile ICMP is a separate host diagnostic. A response count is not evidence that third-party network policy, encrypted DNS, sleep/resume or separate ISP handoff works.

## Route compatibility

The first matching rule wins. Within a rule, alternative literal destinations are ORed, ports and ranges form another OR group, and other constraints must all match before inversion. A standalone sniff directive does not enable domain extraction. Domain matching requires an explicit name. Structured profiles with custom DNS, endpoints, unsupported active predicates or unknown outbounds cannot be selected. Split Apps is a separate editor. Native UDP addresses remain IPv4 only.

## IPv4 UDP fragments

On the owned Wintun interface the adapter reassembles IPv4 UDP packets before process identification and routing. A reply larger than the interface MTU can be split back into IPv4 fragments. The per-interface cache accepts up to 64 sets, 32 pieces per datagram and 8192 payload bytes, with an eight-second deadline. Incomplete, overlapping and malformed fragments are discarded. IP options and fragmented TCP are unsupported. Carrier limits still apply, in particular the WireGuard peer MTU. The SOCKS5 FRAG field remains unsupported.

## Local UDP and verification

SOCKS5 UDP ASSOCIATE accepts numeric IPv4 destinations and domain datagrams on supported proxy paths. Explicit Direct decisions can use names. On an application-pinned route Windows performs IPv4 resolution on the selected interface. Without a binding local direct traffic can use the current OS route. Loopback, link-local, multicast, unspecified, broadcast and rejected IP answers are excluded for UDP. The listener binds to loopback, matches the requested source address and port, verifies the first UDP sender against the TCP owner on Windows, and pins the client endpoint. Closing the TCP control socket tears down its UDP flows. Invalid headers, fragmented datagrams, unsafe destinations and unsupported address families are dropped. There are up to 16 flows per association. Direct and blocked destinations retain their routing and app rules. UDP DNS over the local SOCKS protocol stays UDP. No DNS requests are sent automatically for a failed packet.

An explicit physical adapter with one usable IPv4 address binds that source before setting IP_UNICAST_IF. Multiple local addresses leave address selection to Windows on the specified adapter. New sockets re-read the local addresses. This does not migrate an existing association after a network change.

Run `audit --udp-session ID ALIAS` for three queries over one SOCKS association and `audit --udp ID ALIAS` for fresh carrier associations. The session command follows local application and destination policy, which can include a direct route. Neither command changes system routes or tests Windows packet capture. A missing reply fails the command.

## Traffic boundaries

The Windows TUN path binds the server connection to an uplink and resolves the server before capture. Two temporary IPv4 routes cover both halves of the address space. The TUN listener checks the local TCP owner and rejects other processes. Existing more-specific routes, including local gateways, can still bypass it. This is not a kill switch. IPv6 remains outside capture. Captured IPv4 UDP including port 53 checks destination policy and Split Apps before forwarding. DNS to a proxy is converted to TCP only when the TCP route is also proxied. Otherwise the allowed UDP path is used. Windows DNS Client can own the socket on behalf of other processes. Rules see that socket owner and cannot infer the original process. UDP owner attribution uses the Windows UDP endpoint table. When a rule requires process identity, an unresolved owner cannot silently select a direct path. Each flow has one policy decision and one carrier. There are up to 128 flows, 24 queued outbound packets per flow and a 60-second inactivity limit. An endpoint change, expired session or changed app decision creates a new generation. A failed carrier does not switch to a different NIC. UDP packets exceeding the effective MTU are unsupported. UDP DNS follows a separate resolver path and does not inherit the original application's NIC choice. Windows DNS configuration is unchanged. Destination filtering in the packet path sees IP addresses, not original domain names. Block has priority over application overrides. Closing the preview removes the routes it created and stops the adapter.

For a WireGuard peer unreachable through its own public address, the diagnostic tool accepts an explicit private peer address with `audit --local ID ALIAS --lan-test IP:PORT` or `--lan-save`. The saved override is scoped to the profile, adapter and gateway. It cannot change the remote public key. With multiple adapters select the corresponding adapter with U. When only one physical uplink is available, the desktop can reuse its authenticated local peer without a pin. No network scanning or edits to the source profile are required.

## Native dashboard and test boundaries

The two series count TCP client payload after proxy negotiation and, during TUN capture, non-DNS UDP payload queued for forwarding or passed back to the packet stack. Queued bytes do not prove delivery. Each sample is the byte delta times eight divided by the actual elapsed seconds and one million. This includes routed direct traffic through the same listener. It excludes the initial forward HTTP header, protocol framing, handshake bytes and other applications outside this listener. Each session starts with an empty history. No simulated traffic is displayed.

The globe uses the tracked Pulse geography in `../pulse/earth.json`. The committed icon atlas and flags are rendered by `tools/assets.rs` from the project artwork and the existing pinned flag-icons dependency. The flag license is in `assets/flag-icons-LICENSE.txt`. Rebuilding these optional development assets requires Linux GDK Pixbuf with SVG support and Node. Neither is used by the Windows executable.

Run `audit --udp ID ALIAS` for an explicit carrier diagnostic independent of the TUN DNS translator. This CLI probe directly tests the chosen backend, separate from application routing. It uses three fresh UDP associations with a four-second deadline each. It checks the response ID, question, header and answer count for an example.com A query. It returns a nonzero exit code for partial responses. The probe does not establish support for arbitrary UDP destinations or prove TUN interception.

Run `audit --verify-migration` to test the current v3 store in an in-memory database without changing it. An optional adapter alias after `audit --local ID` binds that test listener's outer server connections only for that run. A listener opening is not evidence of upstream connectivity. The WireGuard diagnostic output distinguishes sent datagrams, received datagrams, decrypted network packets and established TCP flows. Transient UDP connection resets or refusals tolerate three consecutive receive errors on the same socket. WireGuard controls retransmission. Persistent failure is displayed separately from local proxy status and never selects a different adapter. Test an HTTPS request explicitly and close stdin to end the session.

## Preview 2 boundaries

Recovery points live in the separate recovery-v1.sqlite file next to the Rust library. Each contains a DPAPI-protected snapshot of the local store. Windows account recovery and moving between computers are outside this feature. A live read-only v3 source is not part of a checkpoint unless explicitly imported. A restore validates the protected content and turns off hourly jobs. Keep a separate backup before upgrading. No profile keys or credentials are displayed in the endpoint editor. An edit preserves transport details including explicit TLS server names, so use a trusted destination compatible with the original profile.

The local SOCKS5 listener accepts unfragmented IPv4 and validated domain UDP requests. Domain requests stay as names for proxy routing. The single-peer WireGuard backend uses its configured in-tunnel DNS and checks allowed IPs. Preview 4 adds direct hostname datagrams with the DNS behavior described above. VLESS, VMess and Shadowsocks integration fixtures exercise local peers. An offline peer test does not establish provider compatibility.
