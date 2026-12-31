# DigiThrone Pulse for Windows x64 · 2.7.0-preview.1

Extract to a new local folder and launch DigiThrone-Pulse.exe. Requires WebView2 Runtime and an existing per-user DigiThrone 2.6.x installation with profiles under %LOCALAPPDATA%/Programs/DigiThrone/config/throne.db. The interface is Persian. Python is bundled in the portable distribution.

Pulse reads a snapshot of the installed database. Reopen Pulse to refresh it. The original client remains the editor for profiles, subscriptions, routes and settings beyond the controls shown in Pulse. Preferences persist separately under %LOCALAPPDATA%/DigiThronePulseDesktop. Do not share that folder. A native session creates a temporary private database there and removes it on normal shutdown. If Pulse crashes, close the associated client before removing leftover session folders.

* Local uses separate loopback ports. Supported configurations are Xray VLESS, VMess, Shadowsocks and WireGuard with compatible raw routing, local SRS files and HTTPS DNS. The optional WireGuard DNS switch sends encrypted DNS via the current Windows route outside the WireGuard tunnel in local mode only.
* System Proxy and TUN use the installed DigiThrone engine with an isolated settings copy. Quit the original client first. Pulse rejects a detected DigiThrone process or active Windows proxy/PAC. Do not run another VPN or restart the main client during a Pulse session. These modes change Windows networking and can interrupt remote sessions. Disconnect before exiting.
* Ping, jitter and loss use ten IPv4 ICMP probes per endpoint on the current system route. Up to 32 profiles are tested automatically on opening. Larger lists require an explicit test. Jitter averages consecutive successful RTT differences. ICMP filtering can produce 100% loss even with working HTTPS. HTTPS checks request generate_204 from Google through the local listener and respect routing rules. A handshake alone does not count as success.

## Build from the repository

Use a fresh checkout. Run sh pulse/core.sh with Go 1.27 on Linux. In pulse, install the pinned npm dependencies, then run package.ps1 on Windows with -Sdk pointing to an extracted Microsoft.Web.WebView2 1.0.2903.40 package (including its LICENSE.txt and NOTICE.txt), and -Python pointing to Python 3.14 with PyInstaller 6.22.3. The UI test requires Chrome. Distribute only the clean out directory. Run python smoke.py for a read-only inventory. The optional --live performs real ICMP and HTTPS tests and starts only local listeners.

This is an experimental side-by-side build. It does not replace the stable client. No Authenticode signature or stable CI attestation is claimed. See the repository license and bundled notices.
