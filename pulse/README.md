# DigiThrone 3.0.6 for Windows x64

DigiThrone owns the engine, connection state, profiles and routing rules. Pulse is the visual theme. Local, System Proxy, TUN and WireGuard diagnostics use the DigiThrone native runtime with the Go core built with this release. The separate PulseCore executable is no longer included. The local transport uses the native headless API. Windows System Proxy and TUN use the native desktop controller. The Windows VPN panel uses Windows RAS.

## Changes in 3.0.6

* The WireGuard editor can remember a local gateway and port for a single peer. The local endpoint is used when the current gateway address and hardware identifier match. The original public endpoint is retained. Reconnect after changing networks.
* Include mode has an optional per-profile DNS policy for Windows DNS Client lookups. Choosing shared DNS can send DNS requests from other apps to the profile resolver. Application traffic still follows Split Apps. The default stays unchanged.
* The desktop bridge waits for a pending TUN privilege check and reports a missing grant separately from a failed tunnel probe. It does not retry rejected permissions or ambiguous network errors.

## WireGuard in 3.0.5

* Import a WireGuard file in Profiles. Reopen the editor to replace a file or edit its peers. Leave the private and preshared key placeholders intact to preserve those secrets. Old profiles without AllowedIPs need their original file before use. The app never guesses their network scope.
* Local, System Proxy and TUN now use the same internal WireGuard endpoint. The WireGuard app and its service are unnecessary. Stop any external WireGuard tunnel before starting an internal one. Unrelated local proxies can run while an external tunnel is active.
* The internal endpoint accepts multiple peers, repeated addresses, AllowedIPs, keepalives, an explicit listen port and optional uplink selection. The editor retains the DNS address list and selects its first server. Global DNS routing stays enabled when configured. Resolve custom DNS conflicts explicitly. Scripts, Table directives and DNS search domains are rejected.
* A separate TCP check goes through the endpoint, even when a Direct rule matches that destination. The default full-tunnel checks use Cloudflare or Quad9 IPs on port 443. Set a reachable IP:port inside the peer network for private tunnels. A profile without a target stays unverified. A failed target may also indicate filtering. This check measures TCP, not the time of the last handshake, ICMP or the success of every remote peer.
* Profile changes involving WireGuard still rebuild the session. Kill Switch blocks disruptive transitions. Use the cable panel to set Split Apps in TUN. A new Windows integration test uses an ephemeral WireGuard peer, an out-of-range address, a stopped peer and included and excluded processes.
* The native controller remains pinned for compatibility. WireGuard now goes through its raw endpoint interface, bypassing the older WireGuard serializer. The matching Go engine checks the selected endpoint. Diagnostics no longer replace routing with an empty policy.

## Previous changes in 3.0.4

* The desktop globe follows display refresh, keeps traffic moving during drags and decelerates after release. Flags move below the marker near the upper edge. Scroll vertically on touch screens or drag horizontally to rotate. Use Home to recenter.
* Selecting a profile retains the globe and scroll position. Traffic is labelled with the connected profile during preview. Explicit country tags such as [DE] work without guessing from ordinary two-letter words. WireGuard has a separate protocol icon.
* Chart smoothing follows the graph and motion preferences. New installations enable smooth charts by default.

## Previous improvements in 3.0.3

* The Pulse theme shows a rotatable offline globe, live core traffic and a compact profile list. Country markers use previously recorded profile countries or flag hints. They are approximate and do not identify a verified exit IP. Moving lines represent measured traffic direction, not a geographic route trace. Drag or use the arrow keys to rotate. Home recenters. Reduced motion and the application animation preference are respected.

* Settings now group network paths, routing, DNS, tunnel options and recovery in one searchable window. Search supports Persian labels and technical names. Advanced controls and reset are separate from everyday settings.

* Split Apps now detects overlapping executable names and paths across the two lists, including imported rules. Direct assignments remain independent of Include and Exclude. Startup checks use the proxy even in Include mode.
* Optional switching moves new connections between the two selected adapters within the running sing-box TUN. An adapter loss may break its existing connections. Detection checks the adapter and gateway, so it cannot detect every provider outage.
* Optional per-app IPv4 DNS uses the selected direct adapter for intercepted queries with a matching process. Queries go directly to the selected resolver over UDP. Shared Windows DNS and encrypted browser DNS may not match. Leave the field empty to preserve normal DNS routing.
* The installer contains an updated native core. Windows may ask for administrator approval on first TUN use. The build has GitHub provenance and no Authenticode signature.

[Build verification](https://github.com/Digitalvps-Ir/Digithrone/blob/main/docs/VERIFY.md) · [Network tests](https://github.com/Digitalvps-Ir/Digithrone/blob/main/docs/DUAL_UPLINK.md) · [Windows VPN tests](https://github.com/Digitalvps-Ir/Digithrone/blob/main/docs/WINDOWS-RAS-LAB.md)

## Install and upgrade

Install the Windows x64 setup under the same user account. Close the old client first. Keep WebView2 Runtime installed. The installer retains the Pulse installation ID and shortcuts so 2.8.0 upgrades in place. It removes the obsolete PulseCore.exe from that installation. A separately installed classic client is preserved for recovery. Do not run both clients at the same time.

Only upgrade after backing up the classic database, the DigiThrone data directory and the previous setup. Do not share personal databases, encrypted backups or profile files in bug reports.

* On first launch DigiThrone imports the existing classic database or its protected Pulse snapshot, profile edits, feeds, group assignments, routes, per-profile WireGuard DNS and preferences. If both source databases exist and the main tables differ, automatic migration stops. Reconcile the two copies before retrying. Never remove your only working copy.
* The single durable store is %LOCALAPPDATA%/DigiThronePulseDesktop/digithrone-v3.dpapi. It contains the SQLite base and the edits needed for undo. It is protected by Windows DPAPI. Older input files remain unchanged. Changes in version 3 do not sync back into earlier clients.
* In Settings > General, create or restore an encrypted local checkpoint. Restoring keeps a pre-restore copy. Windows VPN passwords remain in Windows. Use the same Windows account and machine for recovery.
* The engine uses a private working directory with a materialized SQLite database during each connection. Normal shutdown removes it. A crash can leave session files containing secrets. Runtime logs, traffic counters and edits made directly inside the temporary engine are not a persistent source of settings.

## Connections

Select a profile and choose Local, System Proxy or TUN. Local opens a loopback listener. TUN requires Windows privileges. Select a new profile and confirm Change server. DigiThrone checks the target, mode, listener and HTTPS traffic and attempts to restore the previous server on failure. Changes can interrupt existing connections. Protocol-specific options or a live app path channel can require a new engine session. With Kill Switch enabled, incompatible switches are refused. Disconnect before editing routing policy. Existing external VPNs and system proxy ownership can block startup. The application checks HTTPS before reporting a successful connection. ICMP loss and jitter describe reachability of the server address, not the tunneled link.

* WireGuard uses the same routing policy as other profiles. The temporary check closes its own session.
* Windows PPTP and L2TP/IPsec controls remain experimental. Do not assume provider connectivity based on profile creation. PPTP is obsolete. Review Windows routes and DNS after disconnect warnings.
* Import self-contained OpenVPN profiles or compatible IKEv2 and MASQUE JSON with the native parser. External certificate files and interactive sign-ins are not supported by this importer.
* The subscription editor accepts supported VLESS, Shadowsocks and VMess links over HTTPS. Subscription refresh is manual. Some advanced chains, custom DNS objects, profile types and rule editors are not exposed in Pulse. Session auto-updates remain disabled. The native engine is not modified by this release.

## Network paths

Open the cable icon while disconnected. Select running process names, browse for one or more local executables, or enter an executable name. Assign a direct adapter to each app, optionally assign a backup, then connect with sing-box TUN. A direct path bypasses the proxy. WireGuard supports adapter selection. Other VPN endpoints may require Automatic.

* These rules apply to connections captured by sing-box TUN. Unless you explicitly configure a per-app resolver they preserve DNS policy. They cannot override explicit application proxies, locked Raw profiles, custom full configs or ZelTun.
* The saved adapter ID survives DHCP and renames. A backup is selected at connection time when the primary lacks a usable address or gateway. By default DigiThrone only warns during a session. Internet reachability is separate from gateway presence.
* Optional HTTPS tests send direct requests to Google through each eligible IPv4 and IPv6 path using Windows DNS. Times include connection setup, TLS and HTTP.

* **Optional live switching** requires an enabled app rule with an explicit backup. Three matching polls (about 12 seconds) trigger a switch of new connections. Return to the primary has a 60-second cooldown. Kill Switch disables this feature. A provider outage with a working gateway does not trigger switching.
* If the controller loses contact, switching stops. Reconnect manually to refresh the available adapters.

## Verification and build

Verify GitHub build attestations and SHA256SUMS for this tag. Windows Authenticode signing is not included. Test provider behavior and network transitions on your own hardware before relying on them for remote access.

The Windows build uses core.sh for the authenticated API helper, ras-build.cmd for Windows VPN support, and package.ps1 with the pinned SDK and native archive. See .github/workflows/pulse-windows.yml. The test suite includes python -m unittest discover, integration.py, native_smoke.py, qa.cjs and Windows runner network fixtures. The public downloads use the DigiThrone name. The installed directory, desktop executable and encrypted store retain their existing names for upgrade compatibility.
