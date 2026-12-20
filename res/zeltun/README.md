# Zeltun binaries

These files are redistributed unmodified for the optional Windows TUN engine:

- `zeltun.dll` — Zeltun 2.5.0 (Rust Wintun TUN engine), https://github.com/devlsam/Zeltun
  - SHA-256: see `SHA256SUMS` in the release or compute it locally with `Get-FileHash`.
- `wintun.dll` — Wintun 0.14.1 from the Zeltun repository (WireGuard LLC).
- `LICENSE` — MIT licence of Zeltun and the Wintun third-party notice.

DigiThrone loads `zeltun.dll` dynamically from the core process only when
`tun_engine = zeltun` is enabled. On other platforms the setting is hidden and
the DLLs are unused.
