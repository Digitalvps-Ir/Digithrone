# DigiThrone 3.0.2 for Windows x64 · Pulse UI

Pulse is the interface. Local, System Proxy, TUN and WireGuard diagnostics use the DigiThrone 2.6.1 native engine. The separate PulseCore executable is no longer included. The local transport uses the native headless API. Windows System Proxy and TUN use the native desktop controller. The Windows VPN panel uses Windows RAS.

## Changes in 3.0.2

* On IPv4-only links Pulse now uses IPv4 for direct DNS and endpoint resolution by default. In IPv4-only TUN sessions for ordinary proxy profiles it also suppresses AAAA replies through the managed remote resolver. Advanced settings let you choose automatic, IPv4 DNS or existing manual behavior. Automatic mode respects explicit address strategies. Custom DNS objects, literal addresses, third-party DNS and Windows adapter settings are outside this control.
* Fixed a DNS timeout in editable Raw profiles whose first rule is a plain sniff. Session generation now lets the bundled engine run discovery before DNS and per-app routing. Stored, locked and custom DNS routes are preserved.
* Windows VPN offers one optional reconnect after suspend for the current PPTP or L2TP/IPsec session. The default is off. A stopped session, an authentication error, a competing connection or a pending network review prevents automatic dialing. A changed network still needs review. You can cancel while waiting.
* Immediately after acknowledging a network change, a new L2TP request waits for a stable adapter snapshot before dialing. The countdown resets on a changed address or gateway. A wait expires after 90 seconds. This reduces rapid retries and cannot guarantee provider availability.
* Windows 10 isolated tests with two adapters observed separate process egress, backup and return while running sing-box TUN. Switching still restarts the tunnel. Read the interruption warning below.

[Build verification](https://github.com/Digitalvps-Ir/Digithrone/blob/main/docs/VERIFY.md) · [Network tests](https://github.com/Digitalvps-Ir/Digithrone/blob/main/docs/DUAL_UPLINK.md) · [Windows VPN tests](https://github.com/Digitalvps-Ir/Digithrone/blob/main/docs/WINDOWS-RAS-LAB.md)

## Install and upgrade

Install the Windows x64 setup under the same user account. Close the old client first. Keep WebView2 Runtime installed. The installer retains the Pulse installation ID and shortcuts so 2.8.0 upgrades in place. It removes the obsolete PulseCore.exe from that installation. A separately installed classic client is preserved for recovery. Do not run both clients at the same time.

Only upgrade after backing up the classic database, the Pulse data directory and the previous setup. Do not share personal databases, encrypted backups or profile files in bug reports.

* On first launch DigiThrone imports the existing classic database or its protected Pulse snapshot, profile edits, feeds, group assignments, routes, per-profile WireGuard DNS and preferences. If both source databases exist and the main tables differ, automatic migration stops. Reconcile the two copies before retrying. Never remove your only working copy.
* The single durable store is %LOCALAPPDATA%/DigiThronePulseDesktop/digithrone-v3.dpapi. It contains the SQLite base and the edits needed for undo. It is protected by Windows DPAPI. Older input files remain unchanged. Changes in version 3 do not sync back into earlier clients.
* In Settings > General, create or restore an encrypted local checkpoint. Restoring keeps a pre-restore copy. Windows VPN passwords remain in Windows. Use the same Windows account and machine for recovery.
* The engine uses a private working directory with a materialized SQLite database during each connection. Normal shutdown removes it. A crash can leave session files containing secrets. Runtime logs, traffic counters and edits made directly inside the temporary engine are not a persistent source of settings.

## Connections

Select a profile and choose Local, System Proxy or TUN. Local opens a loopback listener. TUN requires Windows privileges. Disconnect before changing profiles or routing policy. Existing external VPNs and system proxy ownership can block startup. The application checks HTTPS before reporting a successful connection. ICMP loss and jitter describe reachability of the server address, not the tunneled link.

* WireGuard supports single-peer file import and per-profile DNS settings. The diagnostic action checks four HTTPS sites with a temporary proxy-only route and bypasses adblock downloads for that diagnostic session. Regular connections keep their original filter policy. DNS can use Windows or an external HTTPS resolver. Matching an official Windows tunnel by adapter name and local IPv4 address allows direct reuse without attempting a second peer. It does not verify the peer key.
* Windows PPTP and L2TP/IPsec controls remain experimental. Do not assume provider connectivity based on profile creation. PPTP is obsolete. Review Windows routes and DNS after disconnect warnings.
* Import self-contained OpenVPN profiles or compatible IKEv2 and MASQUE JSON with the native parser. External certificate files and interactive sign-ins are not supported by this importer.
* The subscription editor accepts supported VLESS, Shadowsocks and VMess links over HTTPS. Subscription refresh is manual. Some advanced chains, custom DNS objects, profile types and rule editors are not exposed in Pulse. Session auto-updates remain disabled. The native engine is not modified by this release.

## Network paths

Open the cable icon while disconnected. Select running process names, browse for one or more local executables, or enter an executable name. Assign a direct adapter to each app, optionally assign a backup, then connect with sing-box TUN. A direct path bypasses the proxy. Leave the proxy uplink on Automatic for WireGuard and other VPN endpoints.

* These rules apply to connections captured by sing-box TUN. They do not override DNS policy, explicit application proxies, locked Raw profiles, custom full configs or ZelTun.
* The saved adapter ID survives DHCP and renames. A backup is selected at connection time when the primary lacks a usable address or gateway. By default Pulse only warns during a session. Internet reachability is separate from gateway presence.
* Optional HTTPS tests send direct requests to Google through each eligible IPv4 and IPv6 path using Windows DNS. Times include connection setup, TLS and HTTP.

* **Optional live switching** requires an enabled app rule with an explicit backup. Three matching polls (about 12 seconds) trigger a full tunnel reconnect, including when the primary returns. The switch affects all apps. Existing connections may break and traffic may follow Windows routes outside the tunnel during the gap. Leave it off for remote sessions or if any direct traffic is unacceptable. Kill Switch disables this feature. A provider outage with a working gateway does not trigger switching.
* If the new session fails, Pulse attempts the previous assignment once if all its adapters are still available. Otherwise it reports failure. No third network is selected. Reconnect manually after a failed switch.

## Verification and build

Verify GitHub build attestations and SHA256SUMS for this tag. Windows Authenticode signing is not included. Test provider behavior and network transitions on your own hardware before relying on them for remote access.

The Windows build uses core.sh for the authenticated API helper, ras-build.cmd for Windows VPN support, and package.ps1 with the pinned SDK and native archive. See .github/workflows/pulse-windows.yml. The test suite includes python -m unittest discover, integration.py, native_smoke.py, qa.cjs and Windows runner network fixtures. The release uses the existing Pulse filenames for upgrade compatibility.
