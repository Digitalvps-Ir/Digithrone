# DigiThrone v2.1.13

Windows x64 maintenance release.

- Failed automatic inbound-port recovery now checks the running instance's
  revision. A newer manual start of the same profile cannot cause recovery to
  save the old port over the new running listener. A manual stop during recovery
  also remains in control and is not undone by an automatic retry.
- Import of HTTP-credential generic MASQUE fields fails explicitly until the
  corresponding protocol and core support are available. IKEv2 remains
  unsupported and is reported as such.
- Windows release builds use the Go 1.27.5 patch toolchain.
- Disposable Windows CI checks the unsupported import, installation, Core
  Only, sing-box TUN, Zeltun TUN, routing and failed reload recovery.

Trusted-network automation is designed in
[`TRUSTED_NETWORK_AUTOMATION.md`](TRUSTED_NETWORK_AUTOMATION.md) but remains
inactive on the owner's workstation. Upstream 1.4.7 feature gaps are recorded
in [`UPSTREAM-1.4.7-REVIEW.md`](UPSTREAM-1.4.7-REVIEW.md).

The installer and portable archive remain unsigned. Their hashes are in
`SHA256SUMS`; digital signing awaits a certificate.
