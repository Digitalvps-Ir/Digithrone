# DigiThrone v2.2.0

Windows x64 release integrating the Windows-relevant capabilities of Throne 1.4.7.

- Adds IKEv2 and generic MASQUE profile handling, the compound test, refreshed test summaries, group navigation and per-app Proxy/Direct traffic statistics.
- Incorporates upstream import, AdBlock, accessibility and core updates while preserving DigiThrone's custom UI, routing, Zeltun and profile storage.
- Bundles route preset rule-sets with the portable archive and installer for offline first use.
- Keeps the network manager as a separate application. DigiThrone does not take over network selection or the manager's automation rules.

Validation uses the disposable Windows x64 CI runner to build the core and desktop app, install the package, import synthetic protocol fixtures, and exercise Core Only, split routing and both TUN backends. Real IKEv2 and generic MASQUE server handshakes remain unverified without corresponding endpoints. The package is unsigned until a trusted code-signing certificate is supplied.