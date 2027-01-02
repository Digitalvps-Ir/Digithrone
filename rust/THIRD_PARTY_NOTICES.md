# DigiThrone Rust preview

This is an experimental Windows x64 build. The project licensing statement is in LICENSING.md. Dependency versions and source revisions are recorded in Cargo.lock.

- Windows VLESS transport uses selected Rust crates from [xray-rust](https://github.com/aimalygin/xray-rust/tree/e5a24f82946cf8d33c10cdaa34a7e2195b0125fa), revision e5a24f82946cf8d33c10cdaa34a7e2195b0125fa. The linked upstream source is unmodified. See Xray-Rust-LICENSE.txt in the archive for the Mozilla Public License 2.0.
- Experimental TUN uses the amd64 Wintun 0.14.1 DLL from [WireGuard LLC](https://www.wintun.net/builds/wintun-0.14.1.zip). The original DLL is unmodified. Keep Wintun-LICENSE.txt with the DLL. The preview checks the file hash before loading. The driver signature does not sign the application.
- The preview embeds unmodified Vazirmatn Regular, Medium and SemiBold from the repository. Copyright 2015 The Vazirmatn Project Authors. See Vazirmatn-OFL.txt for the SIL Open Font License 1.1.
- Flag artwork is derived from flag-icons. See flag-icons-LICENSE.txt.
- The two bundled Iran rule files, geoip-ir.srs and geosite-ir.srs, are from [Chocolate4U/Iran-sing-box-rules](https://github.com/Chocolate4U/Iran-sing-box-rules) under GPLv3. The snapshot is taken from the SHA-256 verified [DigiThrone v3.0.6 archive](https://github.com/Digitalvps-Ir/Digithrone/releases/tag/v3.0.6). Its download definitions are pinned in [srslist.h](https://github.com/throneproj/routeprofiles/blob/5447b09e7a1de62bffa83f4a9715c8686854036c/srslist.h). No automatic updates to these files are performed.
- The archive includes the Lucide license, Cargo.lock and a generated Rust-dependency-notices.txt with the package inventory and available notices. The source code and build scripts accompany the corresponding release tag in [DigiThrone](https://github.com/Digitalvps-Ir/Digithrone).
