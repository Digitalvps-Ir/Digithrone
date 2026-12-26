# Testing Patterns

## Core Sections (Required)

### 1) Test Stack and Commands
Windows CI builds the Go core and Qt app, runs Go Zeltun tests, package/install smoke checks and `windows_tun_smoke.ps1`.

### 2) Test Layout
Cross-component smoke scripts and local fixtures are under `script/ci/e2e/` and `script/ci/smoke_fixtures.py`; workflow definitions are in `.github/workflows/`.

### 3) Test Scope Matrix
The disposable Windows TUN suite checks Core Only, sing-box TUN, Zeltun TUN, app split routes, listener changes and teardown. It does not prove behavior of the owner's real servers or home router.

### 4) Mocking and Isolation Strategy
The TUN smoke script refuses non-GitHub-Actions environments and uses a synthetic SOCKS/HTTP fixture and disposable app data.

### 5) Coverage and Quality Signals
CI pass/fail and test logs are available; no repository-wide statement/branch coverage threshold was found in the preview workflow. [TODO] Add measured coverage before claiming a number.

### 6) Evidence
- `.github/workflows/windows-preview.yml`; `.github/workflows/checks.yml`
- `script/ci/e2e/windows_tun_smoke.ps1`; `script/ci/smoke_fixtures.py`; `core/internal/zeltun/`
