#pragma once

#include <QDialog>
#include <QHash>
#include <QIcon>
#include <QStringList>
#include "include/configs/NetworkPaths.hpp"

class QButtonGroup;
class QCheckBox;
class QEvent;
class QFrame;
class QLabel;
class QListWidget;
class QPushButton;
class QRadioButton;
class ConnectionModeControl;

// Per-app split tunneling for TUN mode: manage the process list and whether it is an
// include list (only these apps use the VPN) or an exclude list (these apps bypass it).
class DialogSplitTunnel : public QDialog {
    Q_OBJECT

public:
    explicit DialogSplitTunnel(QWidget *parent = nullptr);

    void accept() override;

protected:
    bool eventFilter(QObject *watched, QEvent *event) override;

private:
    ConnectionModeControl *enabledCheck = nullptr;
    QButtonGroup *modeGroup = nullptr;
    QRadioButton *includeRadio = nullptr;
    QRadioButton *excludeRadio = nullptr;
    QFrame *includeFrame = nullptr;
    QFrame *excludeFrame = nullptr;
    QFrame *noticeFrame = nullptr;
    QLabel *noticeLabel = nullptr;
    QLabel *countLabel = nullptr;
    QCheckBox *dnsCheck = nullptr;
    QListWidget *appList = nullptr;
    QFrame *emptyBox = nullptr;
    QPushButton *addRunningButton = nullptr;
    QPushButton *addAllAppsButton = nullptr;
    QPushButton *removeButton = nullptr;
    QPushButton *saveButton = nullptr;
    QPushButton *networkPathsButton = nullptr;
    QString vpnUplinkInterface;
    QList<Configs::NetworkPaths::AppRule> appNetworkRules;
    QStringList originalAppNetworkRules;
    bool networkPathsEdited = false;
    // Lowercase process name -> installed executable path, used for list icons.
    QHash<QString, QString> m_iconPaths;

    void addApps(const QStringList &values);
    void removeSelected();
    void editNetworkPaths();
    void refreshState();
    void setNotice(const QString &text, bool warning);
    [[nodiscard]] QStringList currentApps() const;
    [[nodiscard]] QIcon appIcon(const QString &value) const;
    [[nodiscard]] static QString displayName(const QString &value);
    // Installed-app picker: returns process names (or browsed exe paths) to add to the list.
    [[nodiscard]] static QStringList pickInstalledApps(QWidget *parent);
};
