# DigiThrone Pulse 2.7.0 · Windows x64 recovery

[Stable installer](https://github.com/Digitalvps-Ir/Digithrone/releases/tag/pulse-2.7.0) · [Classic 2.6.0](https://github.com/Digitalvps-Ir/Digithrone/releases/tag/v2.6.0) · [Pulse Preview 4](https://github.com/Digitalvps-Ir/Digithrone/releases/tag/pulse-2.7.0-preview.4)

این پوشه شامل نسخهٔ پشتیبان کد رابط و کنترل‌کنندهٔ Pulse و ابزارهای بازیابی ویندوز است. فایل‌های اجرایی کامل در بخش Releases نگهداری می‌شوند. برای بازیابی تنظیمات شخصی به فایل رمزگذاری‌شدهٔ محلی و همان حساب ویندوز نیاز دارید. فایل‌های خصوصی و گزارش مسیرهای محلی را در گیت‌هاب قرار ندهید.

## Recover a clean application

Download this directory from the official repository. Run the following from the folder in PowerShell. The default is Stable. Select Classic or Preview1 through Preview4 to extract a previous package into a separate, empty folder. This does not modify the installed client, launch a VPN or change network settings.

```powershell
.\Restore-Package.ps1 -Version Stable
.\Restore-Package.ps1 -Version Preview4
```

The installer and ZIP files are maintained as GitHub release assets. [releases.json](releases.json) pins six ZIP files by tag and SHA-256. To restore offline use the original ZIP, for example `.\Restore-Package.ps1 -Version Preview4 -Archive .\Preview4.zip`. Add `-VerifyOnly` to check the hash and entry point without extraction. Early previews require the compatible classic engine. Close Pulse before launching another version. Preview builds may share settings with Stable.

## Local rollback

Only use the following tools in the trusted **local** backup directory produced on the original computer. Keep this directory private. It contains hashes, paths, original links, a Windows DPAPI archive and the offline Preview4 package. The disabled programs must remain in their original locations.

* `.\Undo-Disable.ps1` verifies the original files and shortcut backups without changing them. With the apps closed, `-RestoreAll` restores the old launchers and shortcuts. This intentionally reintroduces multiple launch options. It does not start any programs.
* `.\Recover-Private.ps1` decrypts and checks the personal snapshot in memory. The optional `-Extract` writes a new private recovery directory. Treat the extracted databases as secrets. Nothing is overwritten. The original classic config holds the profile database. The Pulse user directory holds preferences and encrypted changes. Do not replace live SQLite files or mix a database with another snapshot's WAL.
* For a normal rollback the existing profile databases remain in place, so private extraction is unnecessary. Neither this repository nor a public ZIP can reconstruct lost credentials.

## Source snapshots

The two source archives contain the tracked Pulse UI, bridge and helper entry points from [Stable](https://github.com/Digitalvps-Ir/Digithrone/tree/59ccb5d4c70c8b6079687d008b84cf9373db9c36) and [Preview 4](https://github.com/Digitalvps-Ir/Digithrone/tree/96dfd95e09b7d9f3fffb67ec3de4e314306591e5). Use the linked commits for the full build trees and dependencies. The archives contain no personal profile data.
