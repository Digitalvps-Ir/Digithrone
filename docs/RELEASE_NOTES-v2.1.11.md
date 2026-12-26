# DigiThrone v2.1.11

Windows x64 release.

- Show the latest automatic mixed-inbound reload result in the desktop connection label and `/v1/status` as `reload_recovery`.
- Distinguish an applied port change, a failed build that kept the previous connection, and a successful or failed restoration after a stopped connection.
- Exercise an actual config-build failure in Core Only and Zeltun TUN on a disposable Windows runner. The regression checks require the old listener and TUN route to keep working and the saved port to return to its previous value.

`reload_recovery` is runtime status for the current process. Its `state` may be `none`, `reloading`, `applied`, `restoring`, `retained`, `restored`, `failed`, or `superseded`; `reason` is a short failure category. No profile contents or raw core errors are exposed.

The installer and portable archive are not digitally signed. Their SHA-256 hashes are published in `SHA256SUMS`. Code signing remains deferred until a certificate is available.
