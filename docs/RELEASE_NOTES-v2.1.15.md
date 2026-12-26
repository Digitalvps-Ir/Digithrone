# DigiThrone v2.1.15

Windows x64 maintenance release.

- Removed network-manager-specific conditional control fields from the DigiThrone API and its Windows test fixture. Network decisions belong to the separate network manager application.
- Removed the network-manager design and roadmap from the DigiThrone documentation.
- Preserved DigiThrone's internal running-revision guard for safe inbound-port recovery, its existing routing, profiles, and normal API commands.
- Disposable Windows CI continues to test installation, Core Only, split routing, sing-box TUN, and Zeltun TUN.

The installer and portable archive remain unsigned pending a trusted signing certificate. SHA-256 hashes accompany the release.
