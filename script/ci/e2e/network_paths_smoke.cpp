#include "include/configs/NetworkPaths.hpp"

#include <QCoreApplication>
#include <QDebug>

int main(int argc, char **argv) {
    QCoreApplication app(argc, argv);
    using namespace Configs::NetworkPaths;
    QList<AppRule> rules;
    QString error;
    const AppRule original{QStringLiteral("Game.exe"), QStringLiteral("Ethernet")};
    if (!DecodeRules({EncodeRule(original)}, rules, error) || rules.size() != 1 ||
        rules.first().app != original.app || rules.first().interfaceName != original.interfaceName) return 1;
    if (DecodeRules({QStringLiteral("garbage")}, rules, error) || error.isEmpty()) return 2;
    if (DecodeRules({EncodeRule(original), EncodeRule({QStringLiteral("game.EXE"), QStringLiteral("Wi-Fi")})}, rules, error)) return 3;
    if (OutboundTag(0) == OutboundTag(1)) return 4;
    if (ValidateInterfaces(QStringLiteral("definitely-not-an-interface"), {}, error)) return 5;
    qInfo() << "Network path parser checks passed";
    return 0;
}
