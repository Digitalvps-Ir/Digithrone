# DigiThrone 3.0.4 on Windows

The program, engine and routing rules belong to DigiThrone. Pulse is the visual theme. The setup and ZIP now use the DigiThrone name. The existing installation directory, executable, encrypted store and application ID remain compatible with earlier builds.

## Before upgrading

1. Disconnect the old client and exit it. Keep its installer and the original user data. Keep personal backups off GitHub.
2. Close the classic client before launching version 3. Check that the installer and ZIP belong to the same build as their [verified checksums](VERIFY.md).
3. Install with the same Windows account. The setup retains the 2.x Pulse application ID to replace it in place. It removes the obsolete PulseCore executable. An independently installed classic copy has its own uninstaller. Do not use that uninstaller to migrate data.

## 3.0.4 switching and motion checks

To switch while connected, select a profile and confirm Change server. The quality numbers and map preview reflect the selection. The traffic label follows the live profile. The controller rejects a stale selection and checks the actual native profile ID, current mode and port before confirming success. For ordinary profiles it reuses the existing engine session. When protocol settings or app-path bindings need a separate engine session, it checks for a stopped process and available port before reopening. A different system VPN, a diagnostic proxy or an armed Kill Switch can prevent this transition. Recovery is best effort. If the previous endpoint or adapter also fails, the UI must not report a successful switch.

The native switch smoke test starts two loopback SOCKS peers. Each responds with its own identifier to a request through DigiThrone's mixed listener. In Local, System Proxy and TUN, the test checks three switches and one deliberately closed target per mode. The former profile must pass a new traffic check on rollback. The process ID and listener must stay unchanged for these profiles. The test uses controlled HTTP 204 responses instead of a public HTTPS service. Separate Windows CI routing checks exercise OS-level interception and split routing. These tests do not establish uninterrupted external TCP sessions or live-provider coverage.

In a Windows Chromium measurement using synthetic profiles, a 1366 × 768 viewport changed from 24.2 to 144.2 globe draws per second with about 144 animation callbacks per second. In a 384 × 691 viewport the result changed from 24.0 to 144.1. A draw is a canvas update, not a guarantee of hardware presentation. A synthetic scheduler also exercised 60, 90, 120 and 144 Hz. Scrolling, selection and test results were checked in a small viewport. Physical phone frame rates are unverified.

## Upgrade verification for 3.0.4

An offline Windows Sandbox upgraded the verified 3.0.3 installer to 3.0.4. It checked the new interface, app shortcut, engine, encrypted store, saved listener and timeout, address family after relaunch and uninstall with the private store retained.

## Upgrade verification for 3.0.3

An offline Windows Sandbox installed 3.0.2, configured a non-default listener and DNS timeout, then upgraded in place with the verified 3.0.3 installer. The encrypted store was byte-identical after setup. The packaged bridge retained the listener and timeout. IPv4 preference and automatic adapter switching persisted through restart. Uninstall removed DigiThrone and its bridge and kept the encrypted user store for recovery.

## Data lifecycle

At first launch the bridge reads the existing Pulse snapshot or the classic database in read-only mode. It validates SQLite integrity, checks profiles, groups, routing profiles and settings for conflicts, and checks whether edits still refer to their original records. If these checks fail, restore matching sources or explicitly reconcile them before migrating. No automatic merge occurs when both histories have diverged.

The new file is `%LOCALAPPDATA%\DigiThronePulseDesktop\digithrone-v3.dpapi`. It contains a serialized SQLite database and a UI metadata table with the overrides, local preferences and undo information. DPAPI protects this file for the current Windows user. The bridge validates each new store before replacing the previous one. Original inputs are not synchronized after migration.

The bridge materializes a working database for the native engine. Local uses headless mode. Every mode starts the installed engine at the same path. No engine executable is copied into a disposable session. WireGuard diagnostics skip remote adblock downloads and direct routing rules only for the explicit test session. System Proxy and TUN use the standard native controller. The process controller is bound to loopback. The per-session files are private and can contain credentials. On normal disconnect the session is closed and the working directory is removed. After a crash, keep recovery data private and make sure no process owns the session before cleaning it up. Native edits made directly in the disposable session do not update the durable store.

## Recovery

Settings → General → Backup and recovery creates a same-user checkpoint in `digithrone-v3.restore`. Restoring writes a safety copy to `digithrone-v3.before-restore` first. Keep a separate offline copy before replacing the single checkpoint. This feature does not export credentials held by Windows RAS and is not a portable cross-machine migration tool.

To return to [3.0.1](https://github.com/Digitalvps-Ir/Digithrone/releases/tag/v3.0.1), disconnect and close DigiThrone, keep a private copy of the data directory and run the verified 3.0.1 setup. Restore the matching pre-upgrade data if needed. That version will not apply the new [DNS family policy](DUAL_UPLINK.md#dns-on-ipv4-only-networks) or offer [reconnect after standby](WINDOWS-RAS-LAB.md#digithrone-302-windows-10-sleep-and-recovery).

For rollback to [3.0.0](https://github.com/Digitalvps-Ir/Digithrone/releases/tag/v3.0.0), exit DigiThrone and confirm the engine and worker have stopped. Keep a private backup of the current data directory. Install the verified 3.0.0 setup in the same account. Restore the pre-upgrade data directory if you need to undo settings changes. Settings introduced in 3.0.1 are unavailable in the older UI.

An offline Windows Sandbox test installed 3.0.1 and set a non-default listener and DNS timeout. The verified 3.0.2 installer upgraded it in place. The encrypted store was byte-identical immediately after setup. The installed bridge read the previous values and initially returned automatic address selection. Selecting IPv4-only persisted across a bridge restart along with the backup path preference. Uninstall removed the app and bridge and retained the private store for recovery.

An offline Windows Sandbox test installed 3.0.0, saved non-default listener and DNS settings, installed 3.0.1, verified the encrypted store was unchanged and read the settings through the installed bridge. Saving the new failover preference worked. Uninstall removed the desktop executable and bridge and kept the user store.

To roll back to 2.8.0, close version 3, preserve the v3 files separately and reinstall the [verified 2.8.0 installer](https://github.com/Digitalvps-Ir/Digithrone/releases/tag/pulse-2.8.0) with the same Windows account. Keep the 2.x files `profiles-v1.dpapi`, `workspace.dpapi` and `preferences.json` together. They represent the pre-upgrade state. Changes made in 3.0.0 do not appear in 2.x. Preserve the original classic database if it existed.

## Verification limits

The [Windows workflow](https://github.com/Digitalvps-Ir/Digithrone/actions/runs/53109041484) runs unit, packaged bridge and UI checks, a local HTTP forwarding test through the native backend, protocol fixtures and disposable Windows network tests. These do not establish live PPTP/L2TP provider support, physical sleep recovery, or failover between unrelated carriers. Local WireGuard diagnostics do not validate TUN capture or DNS leak protection. See the [network paths guide](DUAL_UPLINK.md).
