# Codebase Concerns

## Core Sections (Required)

### 1) Top Risks (Prioritized)
1. TUN changes can briefly interrupt traffic; the owner's remote workstation needs isolated acceptance before live switching.
2. The Throne 1.4.7 merge touches protocol, UI and core code; disposable Windows regression tests and live endpoint acceptance remain important.
3. Windows installers remain unsigned; signing needs a trusted certificate and release process.

### 2) Technical Debt
IKEv2, generic MASQUE and compound tests are integrated in source. Synthetic CI import does not verify a real remote handshake. The custom UI needs keyboard and screen-reader acceptance on Windows.

### 3) Security Concerns
`net_insecure` can disable TLS verification when enabled; default is false. Optional prebuilt Zeltun/Wintun DLLs require provenance and integrity review when updated.

### 4) Performance and Scaling Concerns
Large subscription post-update tests can take time; the UI warns about this. [TODO] Measure latency, memory and large-group behavior on the current release.

### 5) Fragile/High-Churn Areas
Recent commits concentrate in `.github/workflows/windows-preview.yml`, `script/ci/e2e/windows_tun_smoke.ps1`, `CMakeLists.txt` and UI/theme files; review changes there with Windows CI.

### 6) `[ASK USER]` Questions
1. [ASK USER] Is Windows x64 the only release target, or should macOS/Linux parity be a product goal?
2. [ASK USER] Is a trusted Windows code-signing certificate available for DigiThrone releases?

### 7) Evidence
- `README.md`; `.github/workflows/windows-preview.yml`; `script/windows_installer.iss`
- `src/global/HTTPRequestHelper.cpp`; `src/configs/outbounds/masque.cpp`; `src/configs/sub/GroupUpdater.cpp`
- `docs/codebase-scan.txt`; `res/zeltun/README.md`
