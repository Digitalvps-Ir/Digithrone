#pragma once

#include <QJsonDocument>
#include <QJsonObject>
#include <QHostAddress>
#include <QNetworkInterface>
#include <QSet>
#include <QStringList>

#ifdef Q_OS_WIN
#include <winsock2.h>
#include <iphlpapi.h>
#include <vector>
#endif

namespace Configs::NetworkPaths {
    struct AppRule {
        QString app;
        QString interfaceName;
    };

#ifdef Q_OS_WIN
    inline bool HasDefaultGateway(const QString &interfaceName) {
        // Qt reports Hyper-V internal switches as Ethernet. A usable address alone
        // does not make one a routed uplink, so require a Windows default gateway.
        ULONG bytes = 15 * 1024;
        std::vector<BYTE> buffer(bytes);
        DWORD result = ERROR_BUFFER_OVERFLOW;
        for (int attempt = 0; attempt < 3 && result == ERROR_BUFFER_OVERFLOW; ++attempt) {
            result = GetAdaptersAddresses(AF_UNSPEC, GAA_FLAG_INCLUDE_GATEWAYS |
                                                       GAA_FLAG_SKIP_ANYCAST |
                                                       GAA_FLAG_SKIP_MULTICAST |
                                                       GAA_FLAG_SKIP_DNS_SERVER,
                                          nullptr, reinterpret_cast<IP_ADAPTER_ADDRESSES *>(buffer.data()), &bytes);
            if (result == ERROR_BUFFER_OVERFLOW) buffer.resize(bytes);
        }
        if (result != NO_ERROR) return false;
        for (auto *adapter = reinterpret_cast<IP_ADAPTER_ADDRESSES *>(buffer.data()); adapter;
             adapter = adapter->Next) {
            if (adapter->OperStatus != IfOperStatusUp || !adapter->FriendlyName ||
                QString::fromWCharArray(adapter->FriendlyName).compare(interfaceName, Qt::CaseInsensitive) != 0)
                continue;
            for (auto *gateway = adapter->FirstGatewayAddress; gateway; gateway = gateway->Next) {
                const auto *socketAddress = gateway->Address.lpSockaddr;
                if (socketAddress && (socketAddress->sa_family == AF_INET || socketAddress->sa_family == AF_INET6))
                    return true;
            }
        }
        return false;
    }
#endif

    // sing-box bind_interface uses the Windows friendly name, as do the existing Direct profile editor controls.
    inline QStringList ActivePhysicalInterfaces() {
        QStringList names;
        for (const auto &nic : QNetworkInterface::allInterfaces()) {
            const auto flags = nic.flags();
            if (!flags.testFlag(QNetworkInterface::IsUp) || !flags.testFlag(QNetworkInterface::IsRunning)) continue;
            if (nic.type() != QNetworkInterface::Ethernet && nic.type() != QNetworkInterface::Wifi) continue;
            bool hasUsableAddress = false;
            for (const auto &entry : nic.addressEntries()) {
                const auto ip = entry.ip();
                if (!ip.isNull() && !ip.isLoopback() && !ip.isLinkLocal() && !ip.isMulticast()) {
                    hasUsableAddress = true;
                    break;
                }
            }
            if (!hasUsableAddress) continue;
            const QString name = nic.humanReadableName().trimmed();
#ifdef Q_OS_WIN
            if (!HasDefaultGateway(name)) continue;
#endif
            if (!name.isEmpty() && !names.contains(name)) names.append(name);
        }
        names.sort(Qt::CaseInsensitive);
        return names;
    }

    inline QString OutboundTag(int index) {
        return QStringLiteral("digithrone-uplink-direct-%1").arg(index);
    }

    inline QString EncodeRule(const AppRule &rule) {
        return QString::fromUtf8(QJsonDocument(QJsonObject{{"app", rule.app}, {"interface", rule.interfaceName}})
                                     .toJson(QJsonDocument::Compact));
    }

    inline bool DecodeRules(const QStringList &raw, QList<AppRule> &rules, QString &error) {
        rules.clear();
        QSet<QString> seen;
        for (const QString &item : raw) {
            QJsonParseError parseError;
            const auto doc = QJsonDocument::fromJson(item.toUtf8(), &parseError);
            const auto obj = doc.object();
            const QString app = obj.value("app").toString().trimmed();
            const QString interfaceName = obj.value("interface").toString().trimmed();
            if (parseError.error != QJsonParseError::NoError || !doc.isObject() || app.isEmpty() ||
                interfaceName.isEmpty() || app.size() > 1024 || interfaceName.size() > 256) {
                error = QStringLiteral("Invalid per-app network path setting");
                return false;
            }
            const QString key = app.toCaseFolded();
            if (seen.contains(key)) {
                error = QStringLiteral("An application has more than one network path: %1").arg(app);
                return false;
            }
            seen.insert(key);
            rules.append({app, interfaceName});
        }
        return true;
    }

    inline bool ValidateInterfaces(const QString &vpnInterface, const QList<AppRule> &rules, QString &error) {
        const auto active = ActivePhysicalInterfaces();
        auto valid = [&active, &error](const QString &name) {
            if (active.contains(name)) return true;
            error = QStringLiteral("Network interface '%1' is unavailable. Reconnect it or select another interface.").arg(name);
            return false;
        };
        if (!vpnInterface.isEmpty() && !valid(vpnInterface)) return false;
        for (const auto &rule : rules) if (!valid(rule.interfaceName)) return false;
        return true;
    }
}
