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

The DigiThrone theme uses the DigitalVPS palette and Motion Studio icons.
The main window exposes System Proxy and TUN as separate controls beside
the current connection. See the [artwork sources](res/branding/README.md).

Routing validation covers Iranian domains and IP prefixes, local networks,
and DNS in Raw routing profiles.

## Get started

- **Use the application today** — get the baseline Windows package from
  [Throne 1.4.6 Releases](https://github.com/throneproj/Throne/releases/tag/1.4.6).
  Check [DigiThrone Releases](https://github.com/Digitalvps-Ir/Digithrone/releases)
  for project packages when they become available.
- **Preview DigiThrone on Windows x64** — use the artifact from a successful
  [Windows preview build](https://github.com/Digitalvps-Ir/Digithrone/actions/workflows/windows-preview.yml).
- **Develop** — clone this repository and follow the [build guide](docs/BUILD.md).
  The imported executable and installer retain the upstream product identity.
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
