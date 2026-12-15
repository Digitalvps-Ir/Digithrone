# Contributing

1. For a bug or feature, open an [issue](https://github.com/Digitalvps-Ir/Digithrone/issues/new/choose)
   with the use case and expected behavior. For general Throne issues, check
   the [upstream tracker](https://github.com/throneproj/Throne/issues).
2. Create a branch from `main` and keep the change focused. Use
   [docs/BUILD.md](docs/BUILD.md) to check the source tree.
3. For Windows routing, DNS, proxy, or TUN changes, record the results from
   the [Windows test plan](docs/WINDOWS-VALIDATION.md), including scenarios
   still awaiting a live test.
4. Open a pull request describing the change, its test evidence, and any
   upstream issue it addresses.

Use synthetic or sanitized fixtures. Keep subscription URLs, account
credentials, private endpoints, and installed user profiles outside the
repository and attachments.
