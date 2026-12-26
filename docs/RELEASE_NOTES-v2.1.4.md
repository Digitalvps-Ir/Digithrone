# DigiThrone 2.1.4

This maintenance release keeps the DigiThrone 2.1.3 desktop interface and
network behavior. It makes the Windows release pipeline publish only packages
that passed the launch, isolated installer, and disposable-runner TUN checks.

- Stable version tags on `main` publish the tested Windows installer, portable
  archive, and `SHA256SUMS` directly from the successful workflow.
- Manual runs on `main` refresh the rolling preview release after the same
  checks.
- The installer and portable binaries are unsigned. Compare each download's
  SHA-256 hash with the included `SHA256SUMS` before running it.

The isolated CI checks do not replace testing against a real proxy profile and
the intended routing rules on the target workstation. The current live TUN
connection was not restarted for this release.
