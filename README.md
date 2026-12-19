# DigiThrone

<img src="res/branding/digithrone-mark.png" width="112" height="112" alt="DigiThrone logo">

Windows-focused development of the [Throne](https://github.com/throneproj/Throne)
desktop proxy client. The initial source baseline is
[Throne 1.4.6](https://github.com/throneproj/Throne/releases/tag/1.4.6).

[فارسی](docs/README.fa.md) · [Build guide](docs/BUILD.md) ·
[Windows test plan](docs/WINDOWS-VALIDATION.md) · [Upstream and license](docs/UPSTREAM.md)

## What is available

The imported Qt client manages profiles and subscriptions, supports Shadowsocks
and other upstream protocols, and can operate in System Proxy or TUN mode. See
the [upstream documentation](https://throneproj.github.io/) for supported formats
and settings.

The DigiThrone interface uses a Shadcn-inspired design system with zinc
surfaces and a rose accent in dark and light variants, switchable from the
header together with a Persian/English language toggle that retranslates and
mirrors the window in place, without restarting. The main window exposes
System Proxy and TUN as separate controls beside the current connection. See
the [artwork sources](res/branding/README.md).

Routing validation covers Iranian domains and IP prefixes, local networks,
and DNS in Raw routing profiles.

Per-app split tunneling is available from the **Split** button in the connection
bar, or from the Routing and Tools menus. In TUN mode it can send only the
chosen apps through the VPN, or let the chosen apps bypass the VPN while
everything else uses it. Apps are added from the running process picker, the
**All apps** installed-program picker (which also offers a `.exe` browser), or
the Discord, Telegram, Chrome, and Steam quick presets.
The chosen rules are stored as portable settings and appear in generated
routing profiles as process rules (the active routing profile's own rules are
overridden only in the include mode, where everything else goes direct).

## Get started

- **Install DigiThrone on Windows x64** — download the latest
  `DigiThrone-Setup-x64.exe` installer (or the portable
  `DigiThrone-Windows-x64.zip`) from
  [DigiThrone Releases](https://github.com/Digitalvps-Ir/Digithrone/releases).
  The Windows preview is built, installed and launch-tested by CI on every run.
- **Build from source** — clone this repository and follow the [build guide](docs/BUILD.md).
  Use the [Windows test plan](docs/WINDOWS-VALIDATION.md) before running test builds.
- **Report a problem** — use the
  [issue templates](https://github.com/Digitalvps-Ir/Digithrone/issues/new/choose).
  Include your build, operating mode, route type, and sanitized evidence.

## Source layout

| Path | Contents |
| --- | --- |
| `src/`, `include/`, `res/` | Qt application, routing configuration, and resources |
| `core/` | Go networking core and RPC definitions |
| `script/`, `cmake/`, `dist/` | Build, validation, and packaging files |
| `docs/` | DigiThrone guides and upstream provenance |

Community resources · [Contributing](CONTRIBUTING.md) ·
[Security reports](SECURITY.md) · [Upstream changelog](CHANGELOG.md) · [GPL-3.0](LICENSE)
