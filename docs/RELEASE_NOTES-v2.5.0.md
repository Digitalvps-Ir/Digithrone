# DigiThrone 2.5.0 for Windows x64

## What's changed

- Automatic profile startup pauses when requested TUN mode cannot be enabled. After a successful Windows core grant, the app can retry the same profile once. A newer start or stop cancels that retry. If you decline the prompt, enable TUN and start your profile manually when ready.
- The Connections view updates live traffic without rebuilding unchanged rows. Log rendering retains a bounded history during bursts.
- Relay icons adapt to light and dark themes. The tray, installer and desktop app share the same mark. Compact switches and tabs respect reduced motion.
- The optional Windows VPN Lab offers a guarded retry after a dropped connection and asks before accepting a changed network.

## Upgrade

Verify the installer or portable archive against SHA256SUMS. These packages are unsigned. Back up your configuration first. Setup defers replacement while the application or core is running. Arrange an independent connection before quitting an active remote tunnel. Windows may ask you to renew the administrator grant for the new core. Check the active profile and TUN status after upgrading.

## Scope and limitations

The stable channel covers the Windows x64 desktop client. **Program → Add PPTP / L2TP profile… (Lab)** remains experimental. PPTP is obsolete and insecure. Windows manages these sessions independently of DigiThrone split routes. Stop other tunnels before dialing. If a session survives a crash, disconnect it in Windows VPN settings.

Automated checks exercise upgrades from 2.3.0 and 2.4.1, local protocol servers, routing, proxy recovery and TUN. The grant test simulates approval and denial. Physical Windows 11 sleep, independent ISPs, third-party VPN providers and machine certificate authentication have incomplete coverage. See [Windows VPN Lab results](https://github.com/Digitalvps-Ir/Digithrone/blob/v2.5.0/docs/WINDOWS-RAS-LAB.md).
