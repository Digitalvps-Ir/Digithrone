#include "include/sys/NativeVpn.hpp"
#include "include/database/DatabaseManager.h"
#include "include/engine/connection/ConnectionManager.h"
#include "include/sys/KillSwitch.hpp"
#include <QApplication>
#include <QCheckBox>
#include <QDialogButtonBox>
#include <QFormLayout>
#include <QHostAddress>
#include <QLineEdit>
#include <QRegularExpression>
#include <QComboBox>
#include <QDesktopServices>
#include <QDialog>
#include <QLabel>
#include <QMenu>
#include <QMessageBox>
#include <QPushButton>
#include <QTimer>
#include <QSignalBlocker>
#include <QUrl>
#include <QVBoxLayout>

namespace NativeVpn {
namespace {
    QString editProfile(QWidget *parent) {
        QDialog form(parent);
        form.setWindowTitle(QObject::tr("Add PPTP / L2TP profile"));
        auto layout = new QVBoxLayout(&form);
        auto fields = new QFormLayout;
        layout->addLayout(fields);
        auto type = new QComboBox;
        type->addItems({QObject::tr("L2TP/IPsec · Pre-shared key"), QObject::tr("L2TP/IPsec · Machine certificate"), QStringLiteral("PPTP")});
        fields->addRow(QObject::tr("VPN type"), type);
        auto line = [&](const QString &title, const QString &hint, bool hidden = false) {
            auto field = new QLineEdit;
            field->setPlaceholderText(hint);
            if (hidden) field->setEchoMode(QLineEdit::Password);
            fields->addRow(title, field);
            return field;
        };
        auto name = line(QObject::tr("Profile name"), QObject::tr("Work VPN"));
        auto server = line(QObject::tr("Server"), QStringLiteral("vpn.example.com"));
        auto user = line(QObject::tr("Username"), QObject::tr("Username or user@domain"));
        auto password = line(QObject::tr("Password"), QObject::tr("VPN password"), true);
        auto key = line(QObject::tr("IPsec key"), QObject::tr("Pre-shared key (PSK)"), true);
        auto full = new QCheckBox(QObject::tr("Use VPN as the default IPv4 gateway"));
        full->setChecked(true);
        layout->addWidget(full);
        auto note = new QLabel;
        note->setWordWrap(true);
        layout->addWidget(note);
        auto changed = [=] {
            const int mode = type->currentIndex();
            key->setVisible(mode == 0);
            fields->labelForField(key)->setVisible(mode == 0);
            if (mode != 0) key->clear();
            QString prefix;
            if (mode == 2) prefix = QObject::tr("PPTP is insecure. Use only for legacy networks. ");
            if (mode == 1) prefix = QObject::tr("Requires an installed Windows machine certificate. ");
            note->setText(prefix + QObject::tr("Windows saves this personal profile and credentials. Saving does not connect."));
        };
        QObject::connect(type, &QComboBox::currentIndexChanged, &form, changed);
        changed();
        auto error = new QLabel;
        error->setWordWrap(true);
        layout->addWidget(error);
        auto buttons = new QDialogButtonBox(QDialogButtonBox::Save | QDialogButtonBox::Cancel);
        layout->addWidget(buttons);
        QObject::connect(buttons, &QDialogButtonBox::rejected, &form, &QDialog::reject);
        QObject::connect(buttons, &QDialogButtonBox::accepted, &form, [=, &form] {
            const auto host = server->text().trimmed();
            static const QRegularExpression dns(QStringLiteral(R"(\A(?![0-9.]+\z)[a-zA-Z0-9](?:[a-zA-Z0-9-]{0,61}[a-zA-Z0-9])?(?:\.[a-zA-Z0-9](?:[a-zA-Z0-9-]{0,61}[a-zA-Z0-9])?)*\z)"));
            if (!dns.match(host).hasMatch() && QHostAddress(host).isNull()) {
                error->setText(QObject::tr("Enter a server IP or hostname without a URL or port."));
                return;
            }
            if (name->text().trimmed().isEmpty() || user->text().trimmed().isEmpty() ||
                password->text().isEmpty() || (type->currentIndex() == 0 && key->text().isEmpty())) {
                error->setText(QObject::tr("Complete all visible fields."));
                return;
            }
            auto pass = password->text().toStdWString();
            auto psk = key->text().toStdWString();
            const auto rc = createProfile(name->text().trimmed().toStdWString(), host.toStdWString(),
                type->currentIndex() == 2, user->text().trimmed().toStdWString(), pass, psk, full->isChecked());
            for (auto secret : {&pass, &psk}) {
                volatile wchar_t *ptr = secret->data();
                for (size_t i = 0; i < secret->size(); ++i) ptr[i] = 0;
            }
            if (rc) {
                error->setText(rc == 183 ? QObject::tr("That profile already exists. Choose another name.")
                    : QObject::tr("Could not save. Check the name, field lengths and Windows permissions. Error %1.").arg(rc));
                return;
            }
            form.accept();
        });
        form.setMinimumWidth(440);
        name->setFocus();
        const bool ok = form.exec() == QDialog::Accepted;
        password->clear();
        key->clear();
        return ok ? name->text().trimmed() : QString();
    }
    QString message() {
        switch (phase()) {
        case Phase::Connected: return QObject::tr("Connected through Windows VPN. Other profiles are paused.");
        case Phase::Dialing: return QObject::tr("Connecting through Windows…");
        case Phase::Stopping: return QObject::tr("Waiting for Windows to release the VPN and restore routes and DNS…");
        case Phase::RetryWait: return QObject::tr("Original network restored. Retrying once after 6 seconds. You can cancel now.");
        case Phase::Review: return QObject::tr("Check Windows VPN, DNS and routes. If you changed networks, you can accept the new state once stable. Other profiles remain blocked.");
        case Phase::Idle: break;
        }
        switch (result()) {
        case Result::MissingCredentials: return QObject::tr("Save this profile’s credentials in Windows VPN first.");
        case Result::Busy: return QObject::tr("Another VPN, proxy, profile or unavailable network state prevents a safe start.");
        case Result::Policy: return QObject::tr("Profile changed or IPsec unavailable. Refresh the list and check Windows VPN.");
        case Result::Error:
            if (errorCode() == 691) return QObject::tr("Windows rejected VPN authentication. Check your credentials and the server policy (691).");
            if (errorCode() == 6 || errorCode() == 668 || !errorCode())
                return QObject::tr("Windows ended the VPN session. Check the network after a change or resume, then reconnect.");
            return QObject::tr("Windows VPN ended. RAS code %1.").arg(errorCode());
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

void installMenu(QMenu *menu, QMenu *program, QWidget *parent, Engine::ConnectionManager *manager) {
    auto action = menu->addAction(QObject::tr("Windows VPN · PPTP / L2TP (Lab)"));
    auto shortcut = new QAction(QObject::tr("Add PPTP / L2TP profile… (Lab)"), program);
    program->insertAction(program->actions().value(0), shortcut);
    auto dialog = new QDialog(parent);
    dialog->setWindowTitle(action->text());
    auto layout = new QVBoxLayout(dialog);
    auto explanation = new QLabel(QObject::tr("Experimental Windows VPN. Windows manages routes and DNS. DigiThrone split rules do not apply. Before connecting, stop TUN, System Proxy and Kill Switch."));
    explanation->setWordWrap(true);
    layout->addWidget(explanation);
    auto choices = new QComboBox;
    layout->addWidget(choices);
    auto retry = new QCheckBox(QObject::tr("Retry once if Windows ends this connection"));
    retry->setToolTip(QObject::tr("Only after the original routes and DNS return. Use Disconnect here to prevent a retry."));
    layout->addWidget(retry);
    auto status = new QLabel;
    status->setWordWrap(true);
    status->setTextFormat(Qt::PlainText);
    layout->addWidget(status);
    auto row = new QHBoxLayout;
    layout->addLayout(row);
    auto add = new QPushButton(QObject::tr("+ Add profile"));
    auto settings = new QPushButton(QObject::tr("Windows settings"));
    auto refresh = new QPushButton(QObject::tr("Refresh"));
    auto toggle = new QPushButton;
    for (auto button : {add, settings, refresh, toggle}) row->addWidget(button);
    auto items = std::make_shared<std::vector<Entry>>();
    auto reload = [=] {
        if (phase() != Phase::Idle) return;
        const auto previous = choices->currentText();
        choices->clear();
        if (!entries(*items)) {
            status->setText(QObject::tr("Cannot read the Windows VPN phonebook."));
            return;
        }
        for (const auto &e : *items)
            choices->addItem((e.pptp ? QStringLiteral("PPTP · ") : QStringLiteral("L2TP/IPsec · ")) + QString::fromStdWString(e.name));
        const auto index = choices->findText(previous);
        if (index >= 0) choices->setCurrentIndex(index);
        status->setText(items->empty() ? QObject::tr("Choose + Add profile to create a Windows VPN.") : message());
    };
    auto timer = new QTimer(dialog);
    auto update = [=] {
        const bool free = phase() == Phase::Idle;
        if (free) timer->stop();
        else if (!timer->isActive()) timer->start(500);
        choices->setEnabled(free);
        retry->setEnabled(free);
        add->setEnabled(free);
        shortcut->setEnabled(free);
        settings->setEnabled(free);
        refresh->setEnabled(free);
        if (phase() == Phase::Review) {
            toggle->setText(QObject::tr("Accept network"));
            toggle->setEnabled(canAcceptNetwork());
        } else {
            toggle->setText(retryPending() ? QObject::tr("Cancel retry") : free ? QObject::tr("Connect") : QObject::tr("Disconnect"));
            toggle->setEnabled(free ? choices->currentIndex() >= 0 : retryPending() || phase() == Phase::Connected || phase() == Phase::Dialing);
        }
        action->setText(free ? dialog->windowTitle() : QObject::tr("Windows VPN · Manage active session"));
        if (!free || choices->count()) status->setText(message());
    };
    QObject::connect(shortcut, &QAction::triggered, dialog, [=] {
        action->trigger();
        if (phase() == Phase::Idle) add->click();
    });
    QObject::connect(add, &QPushButton::clicked, dialog, [=] {
        const auto saved = editProfile(dialog);
        if (saved.isEmpty()) return;
        reload();
        update();
        for (int i = 0; i < choices->count(); ++i) {
            if (items->at(i).name == saved.toStdWString()) {
                choices->setCurrentIndex(i);
                status->setText(QObject::tr("Saved in Windows. Stop other connections before dialing."));
                return;
            }
        }
        choices->setCurrentIndex(-1);
        update();
        status->setText(QObject::tr("Saved in Windows. Refresh to check the new entry."));
    });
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
        if (phase() == Phase::Review) {
            if (!canAcceptNetwork()) return;
            // Pin the reviewed snapshot while the modal question processes events.
            const QSignalBlocker pause(timer);
            if (QMessageBox::question(dialog, QObject::tr("Accept network change"),
                    QObject::tr("Have you checked that Windows VPN is disconnected and the new DNS and routes are expected? This unlocks profiles without changing Windows or connecting."),
                    QMessageBox::Yes | QMessageBox::No, QMessageBox::No) == QMessageBox::Yes)
                acceptNetwork();
            update();
            return;
        }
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
        confirm.setInformativeText(QString::fromStdWString(e.name) + QStringLiteral("\n\n") +
            QObject::tr("Experimental. Remote access may be interrupted. If the client crashes, disconnect this session in Windows VPN."));
        confirm.setDefaultButton(QMessageBox::No);
        if (retry->isChecked())
            confirm.setInformativeText(confirm.informativeText() + QStringLiteral("\n") +
                QObject::tr("One retry is enabled, even if Windows closes the session. Disconnect here to cancel it."));
        if (confirm.exec() != QMessageBox::Yes) return;
        if (!idle(manager)) {
            status->setText(QObject::tr("Stop all profiles and disable TUN, System Proxy and Kill Switch first."));
            return;
        }
        dial(e, retry->isChecked());
        retry->setChecked(false);
        update();
    });
    QObject::connect(timer, &QTimer::timeout, dialog, [=] {
        if (phase() == Phase::Idle) return;
        if (retryPending() && !idle(manager)) cancelRetry();
        poll();
        update();
    });
    QObject::connect(qApp, &QCoreApplication::aboutToQuit, qApp, &shutdown);
    dialog->resize(500, 185);
}
} // namespace NativeVpn
