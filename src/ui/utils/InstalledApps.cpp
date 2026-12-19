#include "include/ui/utils/InstalledApps.h"

#include <QDir>
#include <QDirIterator>
#include <QFileInfo>
#include <QHash>
#include <QRegularExpression>
#include <QSet>
#include <QSettings>
#include <QStandardPaths>

#include <algorithm>
#include <cwchar>

#ifdef Q_OS_WIN
#include <windows.h>
#include <objbase.h>
#include <shlobj.h>
#include <memory>
#endif

namespace {
#ifdef Q_OS_WIN
    QString expandEnvironment(QString text) {
        text = text.trimmed();
        if (text.size() >= 2 && text.startsWith(u'"') && text.endsWith(u'"')) text = text.mid(1, text.size() - 2);
        if (text.isEmpty()) return {};
        const DWORD needed = ExpandEnvironmentStringsW(reinterpret_cast<LPCWSTR>(text.utf16()), nullptr, 0);
        if (needed > 1) {
            std::wstring buffer(needed, L'\0');
            if (ExpandEnvironmentStringsW(reinterpret_cast<LPCWSTR>(text.utf16()), buffer.data(), needed) > 0) {
                while (!buffer.empty() && buffer.back() == L'\0') buffer.pop_back();
                text = QString::fromWCharArray(buffer.data());
            }
        }
        text = text.trimmed();
        if (text.size() >= 2 && text.startsWith(u'"') && text.endsWith(u'"')) text = text.mid(1, text.size() - 2);
        return text;
    }

    bool isIgnoredExe(const QString &fileLower) {
        // Shortcuts to shell applets, uninstallers and DigiThrone's own binaries are not useful split-tunnel targets.
        static const QSet<QString> ignored = {
            QStringLiteral("explorer.exe"), QStringLiteral("control.exe"), QStringLiteral("mmc.exe"),
            QStringLiteral("rundll32.exe"), QStringLiteral("wscript.exe"), QStringLiteral("cscript.exe"),
            QStringLiteral("mshta.exe"), QStringLiteral("cmd.exe"), QStringLiteral("throne.exe"),
            QStringLiteral("thronecore.exe"), QStringLiteral("digitthrone.exe"), QStringLiteral("digitthronecore.exe"),
        };
        return ignored.contains(fileLower) || fileLower.startsWith(QStringLiteral("unins")) ||
               fileLower.contains(QStringLiteral("uninstall"));
    }

    bool isUsableTarget(const QString &path) {
        const QFileInfo info(path);
        if (!info.exists() || !info.isFile()) return false;
        if (info.suffix().compare(QStringLiteral("exe"), Qt::CaseInsensitive) != 0) return false;
        return !isIgnoredExe(info.fileName().toLower());
    }

    struct ShortcutInfo {
        QString target;
        QString arguments;
    };

    ShortcutInfo resolveShortcut(const QString &lnkPath) {
        ShortcutInfo out;
        IShellLinkW *link = nullptr;
        if (FAILED(CoCreateInstance(CLSID_ShellLink, nullptr, CLSCTX_INPROC_SERVER, IID_PPV_ARGS(&link)))) return out;
        IPersistFile *file = nullptr;
        if (SUCCEEDED(link->QueryInterface(IID_PPV_ARGS(&file)))) {
            const QString native = QDir::toNativeSeparators(lnkPath);
            if (SUCCEEDED(file->Load(reinterpret_cast<LPCOLESTR>(native.utf16()), STGM_READ))) {
                auto buffer = std::make_unique<wchar_t[]>(32768);
                if (SUCCEEDED(link->GetPath(buffer.get(), 32768, nullptr, 0))) out.target = QString::fromWCharArray(buffer.get());
                if (SUCCEEDED(link->GetArguments(buffer.get(), 32768))) out.arguments = QString::fromWCharArray(buffer.get());
            }
            file->Release();
        }
        link->Release();
        return out;
    }

    // Squirrel/Electron launchers such as Discord's Update.exe --processStart Discord.exe name the real app in their arguments.
    QString processFromArguments(const QString &arguments) {
        static const QRegularExpression re(
            QStringLiteral("--processStart(?:=|\\s+)(?:\"([^\"]+)\"|([^\\s\"]+))"),
            QRegularExpression::CaseInsensitiveOption);
        const auto match = re.match(arguments);
        if (!match.hasMatch()) return {};
        return match.captured(1).isEmpty() ? match.captured(2) : match.captured(1);
    }
#endif
}

namespace InstalledApps {
    QList<App> List() {
        QList<App> apps;
#ifdef Q_OS_WIN
        const HRESULT com = CoInitializeEx(nullptr, COINIT_APARTMENTTHREADED);
        const bool uninitCom = SUCCEEDED(com);

        QHash<QString, App> byRule;
        const auto addApp = [&byRule](QString displayName, const QString &path, QString rule) {
            displayName = displayName.simplified();
            if (displayName.isEmpty()) displayName = QFileInfo(path).completeBaseName();
            rule = QFileInfo(rule).fileName().trimmed();
            if (rule.isEmpty()) return;
            if (!rule.endsWith(QStringLiteral(".exe"), Qt::CaseInsensitive)) rule += QStringLiteral(".exe");
            const QString ruleKey = rule.toLower();
            if (isIgnoredExe(ruleKey)) return;
            if (byRule.contains(ruleKey)) return;
            byRule.insert(ruleKey, App{displayName, QDir::toNativeSeparators(QDir::cleanPath(path)), rule});
        };

        // Start Menu shortcuts cover normal desktop installs, including packaged apps whose exe lives in a versioned folder.
        QStringList startMenuRoots;
        const auto addRoot = [&startMenuRoots](const QString &root) {
            const QString clean = QDir::cleanPath(root);
            if (clean.isEmpty() || clean == QLatin1String(".")) return;
            if (!startMenuRoots.contains(clean, Qt::CaseInsensitive)) startMenuRoots << clean;
        };
        const QString programData = qEnvironmentVariable("ProgramData");
        if (!programData.isEmpty()) addRoot(QDir(programData + QStringLiteral("/Microsoft/Windows/Start Menu/Programs")).absolutePath());
        const QString appData = qEnvironmentVariable("APPDATA");
        if (!appData.isEmpty()) addRoot(QDir(appData + QStringLiteral("/Microsoft/Windows/Start Menu/Programs")).absolutePath());
        for (const QString &location : QStandardPaths::standardLocations(QStandardPaths::ApplicationsLocation)) addRoot(location);

        QSet<QString> scannedFiles;
        for (const QString &root : startMenuRoots) {
            if (!QDir(root).exists()) continue;
            QDirIterator it(root, QStringList{QStringLiteral("*.lnk")}, QDir::Files, QDirIterator::Subdirectories);
            while (it.hasNext()) {
                const QString lnk = it.next();
                const QString key = QDir::cleanPath(lnk).toLower();
                if (scannedFiles.contains(key)) continue;
                scannedFiles.insert(key);
                const ShortcutInfo link = resolveShortcut(lnk);
                const QString target = expandEnvironment(link.target);
                if (!isUsableTarget(target)) continue;

                QString name = QFileInfo(lnk).completeBaseName().trimmed();
                if (name.endsWith(QStringLiteral(" - Shortcut"), Qt::CaseInsensitive)) name.chop(11);
                if (name.startsWith(QStringLiteral("Uninstall"), Qt::CaseInsensitive)) continue;

                QString rule = QFileInfo(target).fileName();
                if (rule.compare(QStringLiteral("Update.exe"), Qt::CaseInsensitive) == 0) {
                    if (const QString fromArgs = processFromArguments(link.arguments); !fromArgs.isEmpty())
                        rule = QFileInfo(fromArgs).fileName();
                }
                addApp(name, target, rule);
            }
        }

        // App Paths registry entries cover apps without a Start Menu shortcut.
        const QStringList appPathRoots = {
            QStringLiteral("HKEY_LOCAL_MACHINE\\SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\App Paths"),
            QStringLiteral("HKEY_LOCAL_MACHINE\\SOFTWARE\\WOW6432Node\\Microsoft\\Windows\\CurrentVersion\\App Paths"),
            QStringLiteral("HKEY_CURRENT_USER\\SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\App Paths"),
        };
        for (const QString &root : appPathRoots) {
            QSettings reg(root, QSettings::NativeFormat);
            for (const QString &exe : reg.childGroups()) {
                reg.beginGroup(exe);
                const QString value = reg.value(QStringLiteral(".")).toString();
                reg.endGroup();
                if (value.trimmed().isEmpty()) continue;
                const QString target = expandEnvironment(value);
                if (!isUsableTarget(target)) continue;
                // Prefer the Start Menu display name when the same program was already collected.
                if (byRule.contains(QFileInfo(target).fileName().toLower())) continue;
                addApp(QFileInfo(target).completeBaseName(), target, QFileInfo(target).fileName());
            }
        }

        apps = byRule.values();
        std::sort(apps.begin(), apps.end(), [](const App &a, const App &b) {
            const int cmp = QString::compare(a.name, b.name, Qt::CaseInsensitive);
            return cmp != 0 ? cmp < 0 : QString::compare(a.rule, b.rule, Qt::CaseInsensitive) < 0;
        });

        if (uninitCom) CoUninitialize();
#else
        Q_UNUSED(apps)
#endif
        return apps;
    }
}
