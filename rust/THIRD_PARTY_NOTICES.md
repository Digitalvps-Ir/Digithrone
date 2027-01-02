# DigiThrone Rust preview

This is a local Windows x64 development build. The project licensing statement is in LICENSING.md. Dependency versions and source revisions are recorded in Cargo.lock.

- Windows VLESS transport uses selected Rust crates from [xray-rust](https://github.com/aimalygin/xray-rust/tree/e5a24f82946cf8d33c10cdaa34a7e2195b0125fa), revision e5a24f82946cf8d33c10cdaa34a7e2195b0125fa. The linked upstream source is unmodified. See Xray-Rust-LICENSE.txt in the local archive for the Mozilla Public License 2.0.
- Experimental TUN uses the amd64 Wintun 0.14.1 DLL from [WireGuard LLC](https://www.wintun.net/builds/wintun-0.14.1.zip). The original DLL is unmodified. Keep Wintun-LICENSE.txt with the DLL. The preview checks the file hash before loading. The driver signature does not sign the application.
- The preview embeds unmodified Vazirmatn Regular, Medium and SemiBold from the repository. Copyright 2015 The Vazirmatn Project Authors. See Vazirmatn-OFL.txt for the SIL Open Font License 1.1.
- Flag artwork is derived from flag-icons. See flag-icons-LICENSE.txt.
- The bundled rule files were copied from the local preview. Recheck their source, freshness and distribution terms before a public release. The package is for local evaluation only. Complete the distribution notice inventory before redistribution.
