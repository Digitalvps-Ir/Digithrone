# DigiThrone for Windows · Rust preview

This is an independent migration target. Stable still uses the previous desktop and engine. This preview has no auto-start, service registration, auto-connect or automatic OS proxy changes. It does not launch a Python, Qt, WebView2 or Go controller. It uses native Windows APIs and libraries including bundled SQLite, so a Rust application build is distinct from a dependency tree written entirely in Rust.

## Build and test

On x64 Windows use stable Rust with MSVC build tools. From this directory run

```sh
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
cargo build --locked --release --bin digithrone-rust
```

For cross builds, install MinGW and the Windows GNU Rust target. The generated test executables still need to run on Windows.

```sh
rustup target add x86_64-pc-windows-gnu
cargo test --locked --release --target x86_64-pc-windows-gnu --no-run
cargo build --locked --release --target x86_64-pc-windows-gnu
```

Keep the executable named **digithrone-rust.exe**. Stable uses process names to identify its controller. If the selected route references local binary rule sets, put matching files in a directory named `rule-sets` next to the executable. If the directory is absent, the loader checks the existing per-user Stable rule directory. Missing or unsupported rule files prevent activation.

## Using the preview

| Control | Behavior |
| --- | --- |
| Profiles, Routing, Settings or Tab | Navigate with arrow keys, Home, End and Page Up/Down. |
| Import file or I | While idle, import a single-peer WireGuard .conf or a UTF-8 file of supported ss, vmess or vless links. The limit is 1 MiB and 2048 entries per file. One invalid entry rejects the batch. No external commands run. |
| Delete | Confirm removal of a locally imported profile. Stable entries cannot be removed here. |
| Refresh or R | Reload the v3 snapshot and Rust library. Reset any session-only route override. |
| Test all or T | Sample each configured host ten times using IPv4 ICMP over the current system route. Timeouts count as loss. DNS or API failures show N/A. Jitter uses adjacent replies. A ping does not prove a VPN handshake. |
| Routing → Use route | Validate the selected raw route before using it for this session. The underlying Stable record stays unchanged. |
| Settings → Change port | Enter digits and press Enter to save. Escape cancels. Zero lets Windows choose a free port. The port is exclusive to this preview and is used on the next local start. Occupied ports fail without stopping other software. |
| Start local or Enter on a profile | Listen on IPv4 loopback for SOCKS5 CONNECT, HTTP CONNECT and ordinary HTTP. Any local process able to reach this address can use it. Selecting another row does not silently switch a running connection. |
| Enable system proxy | Explicitly request a WinINet proxy only from an empty direct state. Existing proxy or PAC state prevents activation. |
| Stop local | Release owned proxy settings and close the listener and active connections. Normal exit also attempts cleanup. |
| Restore proxy | After abnormal exit, request cleanup of an exact matching ownership record. Check Windows settings on error. There is no crash watchdog. |

The program reads the current user's encrypted v3 snapshot in memory. New installations can start empty with a LAN-direct route. Explicit imports are protected individually with Windows DPAPI in `%LOCALAPPDATA%\DigiThroneRust\local-v1.sqlite`. A checksum catches accidental damage to the stored envelope. The preview does not rewrite, copy or delete the original Stable database. It still needs that database to display Stable entries. The separate library persists only imported profiles and the local port. An unreadable database is an error.

## Coverage and outstanding work

| Area | Working path | Outstanding before Stable replacement |
| --- | --- | --- |
| Profiles | v3 group, profile, edit and preference overlay, transactional file imports and local deletion | Older stores, independent transfer of the v3 workspace, subscription refresh, full editing and recovery |
| Desktop | Native Win32 list, ICMP metrics, listener controls, WireGuard counters, route selection and port input | Full Pulse design, language support, accessibility, globe, tray, settings editors and diagnostics |
| Proxy | Shadowsocks AEAD, VMess AEAD over TCP, standard VLESS TCP or WebSocket with optional validated TLS | REALITY, XHTTP, additional VLESS encryption, fingerprint emulation, unsupported transports, UDP relay and remaining providers |
| WireGuard | One peer with BoringTun and an isolated smoltcp IPv4 stack, in-tunnel DNS and TCP, permitted IP checks and pinned LAN gateway validation | Multiple peers, general UDP forwarding, physical router validation, handover and IPv6 |
| Destination policy | Ordered raw destination rules, local binary domain and IP sets, reject, direct and proxy | Full rule grammar, DNS interception and sniffing. Direct uses the current OS route, which may include another VPN. |
| Windows networking | WinINet ownership and recovery, adapter inventory, socket owner lookup, interface binding, in-memory TCP packet ingress with application policy | A live Windows TUN adapter and its routes, UDP and DNS handling, VPN uplink selection, live Split Apps and dual ISP validation, recovery after sleep and network changes |
| Distribution | Local Windows and Linux test targets and separate preview workflow | Signed release pipeline decisions, upgrade and rollback, clean-machine coverage and full regression testing |

The `audit` binary reads the Stable snapshot. Its default report excludes profile names, endpoints and secrets. `--local ID` starts a loopback listener for a supported Stable profile until standard input closes. Do not pipe private configuration into logs or commit user data. Offline integration tests include synthetic encrypted WireGuard packets, a TCP exchange through the packet ingress, a fragmented WebSocket response and proxy ownership conflicts.
