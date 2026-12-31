# DigiThrone 2.6.0 for Windows x64

## TUN reconnect fix

- Select one profile and enable TUN to start it directly, including from Not Running. Turning TUN off keeps the active profile in Core mode. If no single row is selected, the switch uses the active profile when available.
- The main switch, tray action and keyboard shortcut share the same mode change logic. During a transition, only the most recent toggle is retried, for up to ten seconds. A newer profile start or manual stop cancels the pending request.
- The connection status and kill switch indicator use the running profile's TUN state. The switch itself represents the requested mode.

## Verification

On Windows, three manual cycles with the Preview 177 desktop controls restored a VLESS profile without pressing Play. One cycle included a full profile stop before selection. All three returned HTTP 204 via the system and local SOCKS paths with a TUN route and increasing adapter counters. The [automated Windows tests](https://github.com/Digitalvps-Ir/Digithrone/actions/runs/52900562875) also check three cycles against a controlled SOCKS server.

## Upgrade

Verify the installer or portable archive against SHA256SUMS. These packages are unsigned. Back up your configuration first. Setup defers replacement while the application or core is running. Arrange an independent connection before quitting an active remote tunnel. Windows may ask you to renew the administrator grant for the new core. Check the active profile and TUN status after upgrading.

## Scope and limitations

The stable channel covers the Windows x64 desktop client. **Program → Add PPTP / L2TP profile… (Lab)** remains experimental. PPTP is obsolete and insecure. Windows manages these sessions independently of DigiThrone split routes. Stop other tunnels before dialing. If a session survives a crash, disconnect it in Windows VPN settings.

Automated checks exercise upgrades from 2.3.0 and 2.4.1, local protocol servers, routing, proxy recovery and TUN. The grant test simulates approval and denial. Physical Windows 11 sleep, independent ISPs, third-party VPN providers and machine certificate authentication have incomplete coverage. See [Windows VPN Lab results](https://github.com/Digitalvps-Ir/Digithrone/blob/v2.6.0/docs/WINDOWS-RAS-LAB.md).
