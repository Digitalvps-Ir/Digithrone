# Coding Conventions

## Core Sections (Required)

### 1) Naming Rules
C++ uses namespaces and named classes such as `Engine::SettingsService` and `StartCoordinator`; existing file names mix styles. Go packages use lowercase names.

### 2) Formatting and Linting
CMake requires C++20. No root `.clang-format` or `golangci` configuration was found by the repository scan; follow nearby source formatting.

### 3) Import and Module Conventions
C++ project headers use `include/...` paths; the Go core uses module `ThroneCore` and Go modules.

### 4) Error and Logging Conventions
Service operations return `std::optional<ServiceError>` before mutation where possible; runtime messages use `LOG_INFO`/`LOG_WARN` and Qt UI messages.

### 5) Testing Conventions
Windows smoke scripts use `PASS:` assertions and disposable data; no source-formatting quality gate is visible in the preview workflow.

### 6) Evidence
- `CMakeLists.txt`; `core/go.mod`; `src/engine/services/SettingsService.cpp`
- `include/engine/services/ServiceTypes.h`; `script/ci/e2e/windows_tun_smoke.ps1`; `.github/workflows/windows-preview.yml`
