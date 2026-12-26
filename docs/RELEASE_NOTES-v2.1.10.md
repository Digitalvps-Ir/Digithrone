# DigiThrone v2.1.10

Windows x64 release.

- Restore the previous saved settings and retry the previous profile when an automatic mixed inbound port reload fails during config build, TUN setup, strict routing, or core start, provided no newer edit or connection change has taken ownership.
- Keep the previous running listener and restore its saved port if config building fails before the old connection is stopped.
- Preserve the pre-save check for an already occupied new inbound port.

The installer and portable archive are not digitally signed. Their SHA-256 hashes are published in `SHA256SUMS`. Code signing is deferred until a certificate is available.
