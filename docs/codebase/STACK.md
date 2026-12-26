# Technology Stack

## Core Sections (Required)

### 1) Runtime Summary
C++20/Qt 6 desktop UI and a Go 1.27 networking core; the supported DigiThrone release in this repository is Windows x64.

### 2) Production Frameworks and Dependencies
Qt Widgets and Network, SQLiteCpp/SQLite, sing-box and Xray in the Go core, plus optional Windows Zeltun/Wintun DLLs.

### 3) Development Toolchain
CMake/Ninja/MSVC on Windows, Go modules and protobuf generators, Inno Setup for the installer.

### 4) Key Commands
The exact Windows build and smoke commands are in `.github/workflows/windows-preview.yml`; `go test ./internal/zeltun` runs in `core/`.

### 5) Environment and Config
The installed app stores its SQLite data in its `config/` directory; CI builds with Qt 6.12.1 and Go 1.27.5. No repository `.env` template was found by the scan.

### 6) Evidence
- `CMakeLists.txt`; `core/go.mod`; `core/main.go`
- `README.md`; `script/windows_installer.iss`; `.github/workflows/windows-preview.yml`
