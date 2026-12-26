# Codebase Concerns

## Core Sections (Required)

### 1) Top Risks (Prioritized)
1. TUN changes can briefly interrupt traffic; the owner's remote workstation needs isolated acceptance before live switching.
2. The fork describes its base as Throne 1.4.6 while upstream has released 1.4.7; upstream protocol and maintenance changes need review.
3. Windows installer 2.1.8 is unsigned on the owner's workstation; signing needs a trusted certificate and release process.

### 2) Technical Debt
The app still lacks upstream 1.4.7 IKEv2 and compound tests; MASQUE support in this fork is WARP-specific. The current branch adds an occupied-port preflight before an automatic inbound reload.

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
