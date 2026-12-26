# External Integrations

## Core Sections (Required)

### 1) Integration Inventory
The app fetches subscriptions and rule assets; the updater uses DigiThrone GitHub Releases and `SHA256SUMS`; optional WebDAV backup and a local authenticated control API are present.

### 2) Data Stores
Profiles, routes and settings are stored in SQLite with WAL mode. Export uses a SQLite snapshot rather than a raw live-file copy.

### 3) Secrets and Credentials Handling
Profile secrets and subscription URLs are local data. Do not copy their values into logs, docs or CI. The API has a local key file; verify permissions before enabling external access.

### 4) Reliability and Failure Behavior
The updater verifies downloaded bytes against a published SHA-256 list. Subscription processing has optional duplicate, invalid and insecure-profile filters and test-based filtering.

### 5) Observability for Integrations
The UI provides logs and test results; the API exposes status, profile and traffic information.

### 6) Evidence
- `src/ui/mainWindow/mainwindow_system.cpp`; `src/global/UpdateChecksum.cpp`
- `src/configs/sub/GroupUpdater.cpp`; `src/engine/services/WebDavBackup.cpp`
- `include/database/Database.h`; `src/database/Database.cpp`; `src/api/remote/Router.cpp`
