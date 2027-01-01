# DigiThrone for Windows · Rust preview

This directory is an independent migration target. The current Stable installer and its update channel still use the existing application. The preview has no installer, automatic startup, service registration or automatic network changes.

## Running locally

Use the current stable Rust toolchain on x64 Windows with the MSVC C++ build tools, or cross-compile from Linux using the Windows GNU target and MinGW. SQLite is bundled for compatibility with the v3 database. The application uses native Windows APIs for the UI, data protection and endpoint measurements. The preview does not load WebView2, Python, the Qt controller or the Go core.

```sh
cd rust
cargo test --locked
cargo build --locked --release --bin digithrone-rust
```

For cross-compilation, install the x86_64-w64-mingw32-gcc linker and run the following from this directory.

```sh
rustup target add x86_64-pc-windows-gnu
cargo build --release --locked --target x86_64-pc-windows-gnu
```

Launch **digithrone-rust.exe** under its own name. Stable uses process names to detect a running controller. Renaming this executable to DigiThrone.exe can interfere with that check.

## Controls

| Action | Behavior |
| --- | --- |
| Profiles, Routing, Settings or Tab | Switch between read-only views. Arrow keys, Home, End and Page Up/Down navigate the list. |
| Refresh or R | Reload the current Windows user's v3 snapshot while idle. |
| Test all or T | Sample each configured host ten times using IPv4 ICMP over the existing OS route. Timeouts count as loss. DNS or API failures show N/A. Jitter uses adjacent replies only. A ping does not prove a VPN handshake. |
| Start local or Enter | Open an ephemeral loopback TCP listener for a supported Shadowsocks AEAD profile. Point a test client at the displayed address. Any local process able to reach it can use it. |
| Stop local | Close the listener and active connections. Closing the window also stops it. |
| Check config | Parse a single-peer WireGuard configuration and initialize its packet state locally. No packet is sent to the configured router. |

The local listener accepts SOCKS5 CONNECT and HTTP CONNECT. It never falls back to a direct connection. It uses the current Windows route for the outer connection, which can include another VPN. It does not apply the displayed TUN, DNS, interface or routing policies.

## Architecture and migration gates

| Area | Implemented in Rust | Still required before replacing Stable |
| --- | --- | --- |
| Storage | DPAPI unlock, in-memory v3 SQLite integrity check, subscription and manual edits, raw rule ordering and current settings | Empty installation, migration from older stores, editing, import, subscriptions, atomic protected writes and recovery. Confirm parity on more workspaces. |
| Desktop | Native Win32 list, metrics and listener controls | Complete Pulse layout, localization, accessibility, globe, import dialogs, settings editors, logs, tray and lifecycle. |
| Transport | Shadowsocks AEAD TCP using the shadowsocks crate | UDP, other ciphers, VMess, VLESS including TLS/WS and REALITY/XHTTP, remaining Stable protocols and provider integrations. |
| WireGuard | BoringTun peer, packet bounds, source and destination filtering, AllowedIPs probe selection and local encrypted round trips | Live UDP driver, LAN gateway identity, multi-peer support, DNS, handover, TCP/IP integration and tests with physical routers. |
| Routing | Split and interface conflict checks, adapter identity and fallback planning | Runtime inventory, DNS, rule-set evaluation, process matching, actual routing, TUN, proxy ownership, rollback and network transition tests. |
| Distribution | Isolated test workflow without publishing permissions | Clean Windows 10 and 11 installs, upgrade and rollback, compatibility testing, packaging and explicit Stable cutover. |

The audit executable reports counts and protocol support. Its check mode consumes private comparison data on standard input. Never store that input in a file, terminal history, test fixture, CI job or issue. Tests create synthetic data in memory and use loopback sockets with ephemeral keys. Keep production credentials and all generated artifacts outside Git.
