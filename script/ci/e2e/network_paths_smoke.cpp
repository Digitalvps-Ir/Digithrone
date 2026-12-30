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
    const auto v4 = AddressFamilyMask(QHostAddress(QStringLiteral("192.0.2.10")));
    const auto v6 = AddressFamilyMask(QHostAddress(QStringLiteral("2001:db8::1")));
    if (v4 != HasIPv4 || v6 != HasIPv6 || HasRoutedAddress(v4, v6) || HasRoutedAddress(v6, v4)) return 6;
    if (!HasRoutedAddress(v4 | v6, v6) || !HasRoutedAddress(v4, v4) || HasRoutedAddress(v4, 0)) return 7;
    for (auto ip : {"169.254.1.1", "fe80::1", "127.0.0.1", "0.0.0.0", "::", "::1", "ff02::1"})
        if (AddressFamilyMask(QHostAddress(QString::fromLatin1(ip)))) return 8;
    qInfo() << "Network path parser checks passed";
    return 0;
}
