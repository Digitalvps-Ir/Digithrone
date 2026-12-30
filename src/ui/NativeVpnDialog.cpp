#include "include/sys/NativeVpn.hpp"
#include "include/database/DatabaseManager.h"
#include "include/engine/connection/ConnectionManager.h"
#include "include/sys/KillSwitch.hpp"
#include <QApplication>
#include <QComboBox>
#include <QDesktopServices>
#include <QDialog>
#include <QLabel>
#include <QMenu>
#include <QMessageBox>
#include <QPushButton>
#include <QTimer>
#include <QUrl>
#include <QVBoxLayout>

namespace NativeVpn {
namespace {
    QString message() {
        switch (phase()) {
        case Phase::Connected: return QObject::tr("Connected through Windows VPN. Other profiles are paused.");
        case Phase::Dialing: return QObject::tr("Connecting through Windows…");
        case Phase::Stopping: return QObject::tr("Waiting for Windows to release the VPN and restore routes and DNS…");
        case Phase::Review: return QObject::tr("Network state differs. Check Windows VPN, DNS and routes. Other profiles remain blocked.");
        case Phase::Idle: break;
        }
        switch (result()) {
        case Result::MissingCredentials: return QObject::tr("Save this profile’s credentials in Windows VPN first.");
        case Result::Busy: return QObject::tr("Another VPN, proxy, profile or unavailable network state prevents a safe start.");
        case Result::Policy: return QObject::tr("Profile changed or IPsec unavailable. Refresh the list and check Windows VPN.");
        case Result::Error: return QObject::tr("Windows VPN ended. RAS code %1.").arg(errorCode());
        case Result::Timeout: return QObject::tr("Windows VPN timed out.");
        case Result::Changed: return QObject::tr("Network state restored.");
        case Result::Ok: return QObject::tr("Disconnected");
        }
        return {};
    }
    bool idle(Engine::ConnectionManager *manager) {
        const auto &s = Configs::dataManager->settingsRepo;
        return manager->connectionState() == Engine::ConnectionState::Idle && !manager->stopPending() &&
               !s->prepare_exit && !s->spmode_vpn && !s->spmode_system_proxy && !s->kill_switch &&
               Sys::KillSwitch::instance()->state() == Sys::KillSwitch::State::Disabled;
    }
}

void installMenu(QMenu *menu, QWidget *parent, Engine::ConnectionManager *manager) {
    auto action = menu->addAction(QObject::tr("Windows VPN · PPTP / L2TP (Lab)"));
    auto dialog = new QDialog(parent);
    dialog->setWindowTitle(action->text());
    auto layout = new QVBoxLayout(dialog);
    auto explanation = new QLabel(QObject::tr("Uses a saved Windows VPN entry. Windows controls system routes and DNS. Split rules do not apply. Turn off TUN, System Proxy and Kill Switch first."));
    explanation->setWordWrap(true);
    layout->addWidget(explanation);
    auto choices = new QComboBox;
    layout->addWidget(choices);
    auto status = new QLabel;
    status->setWordWrap(true);
    status->setTextFormat(Qt::PlainText);
    layout->addWidget(status);
    auto row = new QHBoxLayout;
    layout->addLayout(row);
    auto settings = new QPushButton(QObject::tr("Windows VPN"));
    auto refresh = new QPushButton(QObject::tr("Refresh"));
    auto toggle = new QPushButton;
    for (auto button : {settings, refresh, toggle}) row->addWidget(button);
    auto items = std::make_shared<std::vector<Entry>>();
    auto reload = [=] {
        if (phase() != Phase::Idle) return;
        choices->clear();
        if (!entries(*items)) {
            status->setText(QObject::tr("Cannot read the Windows VPN phonebook."));
            return;
        }
        for (const auto &e : *items)
            choices->addItem((e.pptp ? QStringLiteral("PPTP · ") : QStringLiteral("L2TP/IPsec · ")) + QString::fromStdWString(e.name));
        status->setText(items->empty() ? QObject::tr("Create a personal PPTP or L2TP/IPsec profile in Windows, then refresh.") : message());
    };
    auto update = [=] {
        const bool free = phase() == Phase::Idle;
        choices->setEnabled(free);
        settings->setEnabled(free);
        refresh->setEnabled(free);
        toggle->setText(free ? QObject::tr("Connect") : QObject::tr("Disconnect"));
        toggle->setEnabled(free ? choices->currentIndex() >= 0 : phase() == Phase::Connected || phase() == Phase::Dialing);
        action->setText(free ? dialog->windowTitle() : QObject::tr("Windows VPN · Manage active session"));
        if (!free || choices->count()) status->setText(message());
    };
    QObject::connect(settings, &QPushButton::clicked, dialog, [] { QDesktopServices::openUrl(QUrl(QStringLiteral("ms-settings:network-vpn"))); });
    QObject::connect(refresh, &QPushButton::clicked, dialog, [=] { reload(); update(); });
    QObject::connect(action, &QAction::triggered, dialog, [=] {
        if (!dialog->isVisible()) reload();
        update();
        dialog->show();
        dialog->raise();
        dialog->activateWindow();
    });
    QObject::connect(toggle, &QPushButton::clicked, dialog, [=] {
        if (phase() != Phase::Idle) {
            disconnect();
            update();
            return;
        }
        if (choices->currentIndex() < 0) return;
        const auto e = items->at(choices->currentIndex());
        QMessageBox confirm(QMessageBox::Warning, dialog->windowTitle(),
            e.pptp ? QObject::tr("PPTP is obsolete and insecure. Avoid sensitive traffic. Connect this Windows profile for this session?")
                   : QObject::tr("Connect this Windows L2TP/IPsec profile for this session? System routes and DNS may change."),
            QMessageBox::Yes | QMessageBox::No, dialog);
        confirm.setTextFormat(Qt::PlainText);
        confirm.setInformativeText(QString::fromStdWString(e.name));
        confirm.setDefaultButton(QMessageBox::No);
        if (confirm.exec() != QMessageBox::Yes) return;
        if (!idle(manager)) {
            status->setText(QObject::tr("Stop all profiles and disable TUN, System Proxy and Kill Switch first."));
            return;
        }
        dial(e);
        update();
    });
    auto timer = new QTimer(dialog);
    QObject::connect(timer, &QTimer::timeout, dialog, [=] {
        if (phase() == Phase::Idle) return;
        poll();
        update();
    });
    timer->start(500);
    QObject::connect(qApp, &QCoreApplication::aboutToQuit, qApp, &shutdown);
    dialog->resize(435, 185);
}
} // namespace NativeVpn
