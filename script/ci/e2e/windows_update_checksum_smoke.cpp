#include "include/global/UpdateChecksum.hpp"

#include <QCoreApplication>
#include <QCryptographicHash>
#include <QFile>
#include <QTemporaryDir>
#include <QDebug>

int main(int argc, char **argv) {
    QCoreApplication app(argc, argv);
    QTemporaryDir directory;
    if (!directory.isValid()) return 1;
    const QString name = QStringLiteral("DigiThrone-Setup-x64.exe");
    const QString path = directory.filePath(name);
    QFile file(path);
    if (!file.open(QIODevice::WriteOnly) || file.write("installer fixture") != 17) return 2;
    file.close();
    const QByteArray digest = QCryptographicHash::hash("installer fixture", QCryptographicHash::Sha256).toHex();
    const QByteArray valid = digest + "  " + name.toUtf8() + "\n";
    const auto check = [&](bool expected, const QByteArray &manifest, const char *label) {
        const bool actual = UpdateChecksum::Verify(manifest, name, path);
        if (actual != expected) qCritical() << label << "expected" << expected << "got" << actual;
        return actual == expected;
    };
    if (!check(true, valid, "valid")) return 3;
    if (!check(true, digest + " *" + name.toUtf8() + "\n", "binary format")) return 4;
    if (!check(false, {}, "missing manifest")) return 5;
    if (!check(false, digest + "  other-" + name.toUtf8() + "\n", "wrong asset")) return 6;
    if (!check(false, QByteArray(64, 'x') + "  " + name.toUtf8() + "\n", "invalid digest")) return 7;
    if (!check(false, valid + valid, "duplicate asset")) return 8;
    if (!check(false, QByteArray(64, '0') + "  " + name.toUtf8() + "\n", "wrong digest")) return 9;
    if (!QFile::remove(path)) return 10;
    if (!check(false, valid, "deleted asset")) return 11;
    return 0;
}
