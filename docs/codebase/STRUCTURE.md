# Codebase Structure

## Core Sections (Required)

### 1) Top-Level Map
`src/` and `include/` hold the C++ application; `core/` holds Go networking; `res/` holds UI assets and optional DLLs; `script/` and `cmake/` hold packaging/build logic; `.github/` holds CI.

### 2) Entry Points
The UI starts at `src/main.cpp`; the Go core starts at `core/main.go`.

### 3) Module Boundaries
`src/ui/` handles widgets, `src/engine/` coordinates connection state, `src/configs/` builds and imports configs, `src/database/` persists them, and `src/api/remote/` serves authenticated control.

### 4) Naming and Organization Rules
The C++ tree mixes PascalCase types/files with snake_case legacy files, so do not impose one new naming rule globally. New networking changes should stay in the engine/config boundary.

### 5) Evidence
- `README.md`; `src/main.cpp`; `core/main.go`
- `src/engine/EngineHost.cpp`; `src/configs/generate_route.cpp`; `src/database/Database.cpp`; `src/api/remote/Router.cpp`
