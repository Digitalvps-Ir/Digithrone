#include "include/global/UpdateChecksum.hpp"

#include <QCryptographicHash>
#include <QFile>
#include <QRegularExpression>

namespace UpdateChecksum {
    bool Verify(const QByteArray &manifest, const QString &assetName, const QString &assetPath) {
        if (manifest.isEmpty() || assetName.isEmpty()) return false;
        static const QRegularExpression entry(QStringLiteral("^([a-fA-F0-9]{64})[ \\t]+\\*?([^\\r\\n]+)$"));
        QByteArray expected;
        for (const QByteArray &rawLine : manifest.split('\n')) {
            const auto match = entry.match(QString::fromUtf8(rawLine).trimmed());
            if (!match.hasMatch() || match.captured(2) != assetName) continue;
            if (!expected.isEmpty()) return false;
            expected = match.captured(1).toLatin1().toLower();
        }
        if (expected.isEmpty()) return false;

        QFile asset(assetPath);
        if (!asset.open(QIODevice::ReadOnly)) return false;
        QCryptographicHash hash(QCryptographicHash::Sha256);
        while (!asset.atEnd()) {
            const QByteArray chunk = asset.read(64 * 1024);
            if (chunk.isEmpty()) return false;
            hash.addData(chunk);
        }
        return asset.error() == QFileDevice::NoError && hash.result().toHex() == expected;
    }
}
