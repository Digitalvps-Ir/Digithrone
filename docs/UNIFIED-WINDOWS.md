# DigiThrone 3.0.6 on Windows

## Local WireGuard gateway (3.0.6)

For a single-peer tunnel hosted on the local router, the WireGuard editor can remember an optional private IPv4 gateway and UDP port. Set the field while directly attached to that gateway. The original endpoint remains in the profile. The override is applied only at connection time when the current gateway address and link-layer identifier match. An explicit uplink choice restricts the match to that adapter. Clear the field to forget it. To enroll a replacement router at the same address, clear and save first, then enter the new value. A MAC address is a routing hint. Authentication still depends on the configured WireGuard keys. If the network changes, reconnect to re-evaluate the endpoint.

If an included Windows application can connect to numeric IPs but name resolution fails, the per-profile Include DNS selector can use the profile DNS rules for all applications during that TUN session. This can send DNS lookups from other applications to the profile resolver. Application traffic selection still follows Split Apps. The option leaves global settings, Exclude mode and custom DNS objects unchanged. New profiles retain the standard per-app policy by default.

The Windows controller may expose its loopback API before it finishes checking core privileges. On a pre-change privilege error, the bridge checks current capabilities and retries for at most six seconds while the answer is pending. A definitive denial, a conflicting tunnel or an ambiguous transport error is not retried.

## WireGuard in 3.0.5

DigiThrone runs a userspace WireGuard endpoint. The encrypted profile stays typed as WireGuard. At startup the native raw endpoint API receives the exact peer networks. This bypasses the older controller's WireGuard serializer. An ordinary Direct rule can send traffic outside a peer. An Include app rule takes precedence over ordinary destination rules.

* Edit a legacy profile and choose its original file if the network ranges are missing. Private and preshared keys remain hidden. Retain the placeholders to keep the stored keys. Repeated Address, DNS and AllowedIPs and multiple peers are supported. The first DNS address is active. Other addresses remain in the profile. With a custom DNS object use the inherited policy. Unsupported scripts, Table directives and DNS search domains are rejected.
* The full-tunnel default probes TCP port 443 on Cloudflare or Quad9. Configure a reachable IP:port within the peer network for private access. A profile with no suitable target stays unverified. This check measures one TCP destination. It cannot verify every peer, DNS or the last handshake. Traffic charts aggregate direct and proxy data.
* Local non-WireGuard profiles can run while external WireGuard is active. An internal WireGuard connection requires a separate session. External adapter reuse has been removed. Switching from or to WireGuard can interrupt connections. The Kill Switch refuses that rebuild.
* The [Windows workflow](https://github.com/Digitalvps-Ir/Digithrone/actions/runs/53132945154) exercises a disposable WireGuard peer, out-of-range destinations, peer shutdown, local and system modes, TUN capture, process inclusion and exclusion. These tests cannot verify live providers, physical adapter failover or all DNS and IPv6 paths.


The program, engine and routing rules belong to DigiThrone. Pulse is the visual theme. The setup and ZIP now use the DigiThrone name. The existing installation directory, executable, encrypted store and application ID remain compatible with earlier builds.

## Before upgrading

1. Disconnect the old client and exit it. Keep its installer and the original user data. Keep personal backups off GitHub.
2. Close the classic client before launching version 3. Check that the installer and ZIP belong to the same build as their [verified checksums](VERIFY.md).
3. Install with the same Windows account. The setup retains the 2.x Pulse application ID to replace it in place. It removes the obsolete PulseCore executable. An independently installed classic copy has its own uninstaller. Do not use that uninstaller to migrate data.

## 3.0.6 verification

The [Windows build](https://github.com/Digitalvps-Ir/Digithrone/actions/runs/53179968763) and [artifact verification](https://github.com/Digitalvps-Ir/Digithrone/actions/runs/53181503829) passed. An offline Windows Sandbox upgraded 3.0.5 to 3.0.6 with the release installers. It checked the registered version, shortcut, native engine and preservation of the encrypted store. The packaged bridge retained the DNS policy across restart, masked the private key in the editor and rejected an invalid gateway. Uninstall removed the binaries and retained user settings.

Separate tests used two temporary WireGuard peers with Keepalive or a preshared key. Across ten TUN starts, the test process reached the expected HTTP fixture unless explicitly excluded. An offline fixture cannot demonstrate public internet connectivity or reachability of a particular provider.

## 3.0.5 verification

The [Windows build](https://github.com/Digitalvps-Ir/Digithrone/actions/runs/53132945154) and [draft verification](https://github.com/Digitalvps-Ir/Digithrone/actions/runs/53134138948) cover the published packages. An offline Windows Sandbox upgraded 3.0.4 to 3.0.5 and retained the encrypted settings, a custom listener and the DNS timeout. The test also restarted the bridge, verified the IP family setting and uninstalled the test installation.

Two disposable peer configurations exercised TUN, inclusion, exclusion of a different process, exclusion of the test process and a second TUN startup. The test checked a server-specific HTTP response inside WireGuard. The excluded process did not reach that peer. The offline test cannot establish public internet access for Direct traffic or connectivity to third-party providers. Do not activate the same client identity in two clients for a comparison.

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

The bridge materializes a working database for the native engine. Local uses headless mode. Every mode starts the installed engine at the same path. No engine executable is copied into a disposable session. WireGuard diagnostics close their temporary session. The endpoint-specific reachability check cannot succeed through a Direct rule. System Proxy and TUN use the standard native controller. The process controller is bound to loopback. The per-session files are private and can contain credentials. On normal disconnect the session is closed and the working directory is removed. After a crash, keep recovery data private and make sure no process owns the session before cleaning it up. Native edits made directly in the disposable session do not update the durable store.

## Recovery

Settings → General → Backup and recovery creates a same-user checkpoint in `digithrone-v3.restore`. Restoring writes a safety copy to `digithrone-v3.before-restore` first. Keep a separate offline copy before replacing the single checkpoint. This feature does not export credentials held by Windows RAS and is not a portable cross-machine migration tool.

To return to [3.0.1](https://github.com/Digitalvps-Ir/Digithrone/releases/tag/v3.0.1), disconnect and close DigiThrone, keep a private copy of the data directory and run the verified 3.0.1 setup. Restore the matching pre-upgrade data if needed. That version will not apply the new [DNS family policy](DUAL_UPLINK.md#dns-on-ipv4-only-networks) or offer [reconnect after standby](WINDOWS-RAS-LAB.md#digithrone-302-windows-10-sleep-and-recovery).

For rollback to [3.0.0](https://github.com/Digitalvps-Ir/Digithrone/releases/tag/v3.0.0), exit DigiThrone and confirm the engine and worker have stopped. Keep a private backup of the current data directory. Install the verified 3.0.0 setup in the same account. Restore the pre-upgrade data directory if you need to undo settings changes. Settings introduced in 3.0.1 are unavailable in the older UI.

An offline Windows Sandbox test installed 3.0.1 and set a non-default listener and DNS timeout. The verified 3.0.2 installer upgraded it in place. The encrypted store was byte-identical immediately after setup. The installed bridge read the previous values and initially returned automatic address selection. Selecting IPv4-only persisted across a bridge restart along with the backup path preference. Uninstall removed the app and bridge and retained the private store for recovery.

An offline Windows Sandbox test installed 3.0.0, saved non-default listener and DNS settings, installed 3.0.1, verified the encrypted store was unchanged and read the settings through the installed bridge. Saving the new failover preference worked. Uninstall removed the desktop executable and bridge and kept the user store.

To roll back to 2.8.0, close version 3, preserve the v3 files separately and reinstall the [verified 2.8.0 installer](https://github.com/Digitalvps-Ir/Digithrone/releases/tag/pulse-2.8.0) with the same Windows account. Keep the 2.x files `profiles-v1.dpapi`, `workspace.dpapi` and `preferences.json` together. They represent the pre-upgrade state. Changes made in 3.0.0 do not appear in 2.x. Preserve the original classic database if it existed.

## Verification limits

The [Windows workflow](https://github.com/Digitalvps-Ir/Digithrone/actions/runs/53109041484) runs unit, packaged bridge and UI checks, a local HTTP forwarding test through the native backend, protocol fixtures and disposable Windows network tests. These do not establish live PPTP/L2TP provider support, physical sleep recovery, or failover between unrelated carriers. Local WireGuard diagnostics do not validate TUN capture or DNS leak protection. See the [network paths guide](DUAL_UPLINK.md).
