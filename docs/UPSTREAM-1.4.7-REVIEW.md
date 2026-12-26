# Throne 1.4.7 compatibility review for Windows

The [upstream 1.4.7 release](https://github.com/throneproj/Throne/releases/tag/1.4.7)
adds IKEv2, generic MASQUE, compound testing, accessibility changes and core
updates. DigiThrone still derives from 1.4.6 and contains separate routing,
UI, installer and Zeltun code. This is a compatibility review, not a claim of
1.4.7 feature parity.

| Upstream change | Current DigiThrone behavior | Safe next step |
| --- | --- | --- |
| IKEv2 profiles | No IKEv2 profile or runtime. Import reports unsupported type. | Port profile, parser, core dependency and live fixture together. |
| Generic MASQUE | WARP key-based MASQUE exists. HTTP-credential MASQUE fields are now explicitly rejected rather than discarded. | Port the separate generic client and core support, then test both variants. |
| Compound test | Separate profile tests exist; no combined action. | Port test orchestration without replacing existing result columns or cancel behavior. |
| Accessibility | Existing custom DigiThrone UI diverges from upstream. | Audit keyboard focus and screen reader names in the Windows build. |
| Dependencies | Windows uses Qt 6.12.1. The build toolchain is updated to Go 1.27.5; core modules remain at their reviewed versions. | Update core modules as one isolated build and network regression, not a blind merge. |

`windows_service.ps1` exercises an unsupported IKEv2 and generic MASQUE import
against the built app. Existing Core Only, sing-box TUN and Zeltun TUN tests
remain the regression gate for changes to protocol or core code. A release of
the current Windows app does not require unused upstream protocols to be
silently accepted. The user's existing Shadowsocks and WireGuard profiles are
preserved through installer updates; real server reachability remains separate
from these synthetic CI tests.
