#pragma once

#include <QList>
#include <QString>

// Desktop programs found on this computer, for the Split Tunneling picker.
namespace InstalledApps {
    struct App {
        // Shortcut or program name shown in the picker.
        QString name;
        // Resolved executable path, used for the icon and tooltip.
        QString path;
        // Process name the split rule matches (for example Discord.exe or chrome.exe).
        QString rule;
    };

    // Start Menu shortcuts plus App Paths registry entries, deduplicated by process name and sorted by name.
    // Empty on platforms without these Windows sources.
    [[nodiscard]] QList<App> List();
}
