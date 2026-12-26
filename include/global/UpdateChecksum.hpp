#pragma once

#include <QByteArray>
#include <QString>

namespace UpdateChecksum {
    // Fail closed when the manifest is absent, malformed, ambiguous, or does not name this exact asset.
    bool Verify(const QByteArray &manifest, const QString &assetName, const QString &assetPath);
}
