# DigiThrone 2.4.1 for Windows x64

Windows VPN checks for active sing-tun adapters from older clients before dialing, including virtual adapter type 53. Version 2.4.0 was skipped before publication.

Setup now defers an upgrade if the installed client or its core is running, or if Setup cannot verify process ownership. It does not force-close the active tunnel. Wait until you have a separate access path before quitting a remote session. Back up your config before upgrading. Verify SHA256SUMS. Windows packages are unsigned and an elevated core grant may need renewal.

## Optional Windows VPN Lab

Open **Program → Add PPTP / L2TP profile… (Lab)** or **Tools → Windows VPN → + Add profile**. Create a personal Windows profile with MS-CHAP v2 and L2TP/IPsec PSK, an installed machine certificate, or legacy PPTP. Saving a profile does not connect. Windows stores credentials. PPTP is insecure.

Native VPN dialing remains experimental and outside stable connection support. Stop other VPNs, core profiles, TUN, System Proxy and Kill Switch before dialing. Windows routes and DNS apply independently of DigiThrone split rules. A crash can leave a Windows session active. Disconnect it through Windows VPN. Immediate L2TP retry after authentication failure can fail. Independent providers, certificate-based connections, sleep/resume and network transitions are not fully validated. See [test scope and recovery](https://github.com/Digitalvps-Ir/Digithrone/blob/v2.4.1/docs/WINDOWS-RAS-LAB.md).

The Windows release workflow checks credential storage and profile creation in a disposable phonebook, lifecycle simulations, installation and upgrade from 2.3.0, connection modes, split routing and proxy recovery on a disposable runner.
