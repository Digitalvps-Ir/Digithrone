# Upstream and licensing

| Item | Source |
| --- | --- |
| Original project | [throneproj/Throne](https://github.com/throneproj/Throne) |
| Initial version | [Throne 1.4.6](https://github.com/throneproj/Throne/releases/tag/1.4.6) |
| Baseline source | [f0c80f29b682a4cc29493c404ed2e5556de3b336](https://github.com/throneproj/Throne/commit/f0c80f29b682a4cc29493c404ed2e5556de3b336) |
| Source license | [GNU General Public License, version 3](../LICENSE) |

DigiThrone is a modified distribution of Throne. The initial import preserves the
upstream Git ancestry, source notices and vendored dependency notices; the
changes maintained here include the Shadcn-inspired dark/light themes, live
Persian/English interface switching, per-app Split Tunneling (including the
installed-app picker), lightweight live motion, updated branding and icons, the
Windows installer/updater flow, direct-request proxy bypass, and the tagged
stable-release pipeline.

The [upstream README at 1.4.6](https://github.com/throneproj/Throne/blob/1.4.6/README.md#credits)
lists the original credits and supporting projects, including sing-box,
Xray-core and Qt. Additional notices for artwork and fonts are recorded in
[res/branding/README.md](../res/branding/README.md) and the corresponding
resource directories.

## Zeltun (optional Windows TUN engine)

`res/zeltun/zeltun.dll` and `res/zeltun/wintun.dll` are redistributed with the
Windows builds so users can select the optional Zeltun engine in TUN settings.

| Item | Source | Licence |
| --- | --- | --- |
| Zeltun 2.5.0 (`zeltun.dll`) | [devlsam/Zeltun](https://github.com/devlsam/Zeltun) | MIT — copyright (c) 2026 devlsam |
| Wintun (`wintun.dll`) | [WireGuard wintun](https://www.wintun.net/) via the Zeltun repository | MIT / GPL-2.0 (dual-licensed by WireGuard LLC) |

The full Zeltun licence text and third-party notice are shipped in
[res/zeltun/LICENSE](../res/zeltun/LICENSE) and installed as
`ZELTUN-LICENSE.txt`. The DigiThrone core loads the DLL dynamically at runtime
only when `tun_engine` is set to `zeltun`; the standard sing-box TUN engine
remains the default and does not require these binaries.

DigiThrone is distributed under **GPL-3.0**. When redistributing a binary or a
modified build, keep the license and notices, link the build to its exact source
revision and build instructions, and make the corresponding source available as
required by the license. Release tags in this repository (for example `v2.0.0`)
identify the exact source used for the published installers. See
[LICENSE](../LICENSE) for the applicable terms.
