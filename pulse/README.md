# DigiThrone Pulse for Windows x64 · 2.7.0 Preview 3

Extract the complete archive to a new local directory. Run DigiThrone-Pulse.exe on Windows x64 with WebView2 Runtime. This Persian-language desktop package includes Python, the Pulse helpers and the DigiThrone 2.6.1 Windows engine. No separate DigiThrone installation is required.

## Getting started

* With no original database Pulse starts with an empty Local group. With an existing per-user install it reads a snapshot of %LOCALAPPDATA%/Programs/DigiThrone/config/throne.db on startup. It does not write to that database.
* Use + for a single-peer WireGuard file, Shadowsocks AEAD, VMess TCP or VLESS TCP/TLS. Imported WireGuard uses Pulse DNS and rejects scripts. Use the sliders beside the profile count to edit an endpoint, change groups, copy or remove a selection. Restore original entries under Settings > All.
* The cloud button opens subscriptions. Paste a trusted HTTPS URL or refresh an existing group. Supported feeds contain plain or Base64 text with VLESS TCP/WS/XHTTP, Shadowsocks AEAD and VMess TCP links. Other formats, redirects and unsupported options may be rejected. Downloads are manual. An invalid refresh retains the previous list. Reset returns an imported group to its original state or removes a Pulse-only subscription. Restore local profile edits before refreshing the group.
* Settings > Routes selects the active route and adds domain, suffix or CIDR rules to raw routes. Settings > DNS accepts a DoH URL and a direct IPv4 resolver or local. Blank fields revert overrides. The optional WireGuard DNS switch sends encrypted DNS through Windows outside WireGuard in local mode only.
* Local uses separate loopback ports. Local mode supports the above protocols with compatible raw routing, local SRS files and HTTPS DNS. Advanced chains, custom DNS objects, rule builders and some settings still require the classic client. A failed internet probe also blocks LAN-only tunnels.
* System Proxy and TUN use the bundled native engine and a temporary database. Quit the original client first. Pulse rejects detected DigiThrone processes and active Windows proxy/PAC configurations. Do not start a second VPN or restart the classic client during a Pulse session. These modes change Windows networking and can interrupt remote sessions. Disconnect before exiting.
* Ping, jitter and loss use ten IPv4 ICMP probes per endpoint on the current system route. Up to 32 profiles are tested automatically on opening. Larger lists require an explicit test. Jitter averages consecutive successful RTT differences. ICMP filtering can produce 100% loss even with working HTTPS. HTTPS checks request generate_204 from Google through the local listener and respect routing rules. A handshake alone does not count as success.

## Data and verification

Profile, subscription and route changes use Windows user DPAPI in workspace.dpapi under %LOCALAPPDATA%/DigiThronePulseDesktop. Other preferences are stored separately. Treat that directory as private. Temporary session databases include credentials and are removed after normal shutdown. If Pulse crashes, close the associated client before removing leftover session folders. The distribution includes no user data.

On Linux run sh pulse/core.sh with Go 1.27. In pulse install the pinned npm dependencies. On Windows run package.ps1 with -Sdk pointing to an extracted Microsoft.Web.WebView2 1.0.2903.40 package and -Python pointing to Python 3.14 with PyInstaller 6.22.3. The script uses GitHub CLI to retrieve the pinned native release, verifies its SHA-256 and checks extracted files. The UI test requires Chrome. Run python -m unittest test_workspace test_feeds and python integration.py. Run python smoke.py for a read-only inventory of an existing installation. Optional --live performs real ICMP and HTTPS tests via local listeners.

This is an experimental side-by-side release. No Authenticode signature or stable CI attestation is claimed for the Pulse package. See the repository license and bundled notices.
