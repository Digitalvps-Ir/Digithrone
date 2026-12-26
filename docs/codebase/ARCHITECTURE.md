# Architecture

## Core Sections (Required)

### 1) Architectural Style
Qt UI and headless API enter shared engine services; a separate Go core executes generated network configuration.

### 2) System Flow
A settings edit reaches `SettingsService::Apply`, checks port conflicts, persists the change, emits settings events, and asks `EngineHost` to apply effects. A connection start builds config and starts the core through `StartCoordinator`.

### 3) Layer/Module Responsibilities
UI and API collect input; services validate and commit; database repositories persist; config builders translate profiles/rules; connection and supervisor components manage runtime state.

### 4) Reused Patterns
Repository objects for SQLite entities, `ServiceError` for rejected commands, Qt signals for UI refresh, and asynchronous start/stop coordination.

### 5) Known Architectural Risks
Settings can be saved before a core reload succeeds; release 2.1.8 added automatic reload for inbound-port changes, but a core start failure still needs explicit recovery handling.

### 6) Evidence
- `src/engine/services/SettingsService.cpp`; `src/engine/EngineHost.cpp`
- `src/engine/connection/StartCoordinator.cpp`; `src/configs/generate_route.cpp`; `src/database/Database.cpp`
