# DigiThrone 2.1.7

This release includes the previously unreleased 2.1.6 changes: a compact WireGuard protocol icon, restoration of the previous Windows System Proxy state after normal shutdown, and preservation of profiles/settings during silent uninstall. See [the 2.1.6 notes](RELEASE_NOTES-v2.1.6.md) for details and limits.

The built-in Windows updater now refuses an installer when the release lacks `SHA256SUMS`, the manifest does not contain exactly one entry for that installer, or its SHA-256 differs. Hashing reads the installer in chunks. Missing-checksum notices are translated into Persian, and the remaining group-deletion error uses DigiThrone branding.

The [full-app audit](FULL_APP_AUDIT-2026-12-26.md) distinguishes successful isolated tests from source review and pending physical-network or visual acceptance. The disposable [Windows CI run](https://github.com/Digitalvps-Ir/Digithrone/actions/runs/51924299945) built and launched the app, verified the checksum gate, installed and uninstalled it, and passed the Core Only, sing-box/Zeltun TUN, routing and per-app split matrix. It did not switch the user's live network or test a real WireGuard peer.
