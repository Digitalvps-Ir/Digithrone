#include "include/ui/widget/ConnectionModeControl.hpp"
#include "include/ui/widget/TabAccent.hpp"
#include "include/ui/widget/StatusDot.hpp"
#include <QApplication>
#include <QDialog>
#include <QIcon>
#include <QImage>
#include <QFile>
#include <QBoxLayout>
#include <QLabel>
#include <QToolButton>
#include <QTabWidget>
#include <QEventLoop>
#include <QTimer>
#include <cstdio>

// No core, configuration store, system proxy or Windows network calls.
static bool motion = true;
bool MotionPrefs::enabled() { return motion; }
static void settle(int ms) {
    QEventLoop loop;
    QTimer::singleShot(ms, &loop, &QEventLoop::quit);
    loop.exec();
}

int main(int argc, char **argv) {
    QApplication app(argc, argv);
    app.setStyle("Fusion");
    app.setFont(QFont("Segoe UI", 10));
    for (int pass = 0; pass < 3; ++pass) {
        const bool dark = pass != 1;
        const bool rtl = pass == 2;
        motion = !rtl;
        QFile sheet(dark ? "res/theme/digithrone.qss" : "res/theme/digithrone-light.qss");
        if (!sheet.open(QIODevice::ReadOnly)) return 1;
        QPalette pal;
        pal.setColor(QPalette::Window, QColor(dark ? "#09090b" : "#fafafa"));
        pal.setColor(QPalette::WindowText, QColor(dark ? "#fafafa" : "#18181b"));
        pal.setColor(QPalette::Button, QColor(dark ? "#18181b" : "#f4f4f5"));
        pal.setColor(QPalette::ButtonText, pal.color(QPalette::WindowText));
        pal.setColor(QPalette::Link, QColor(dark ? "#fb7185" : "#be123c"));
        app.setPalette(pal);
        app.setStyleSheet(QString::fromUtf8(sheet.readAll()));
        QDialog root;
        root.setAttribute(Qt::WA_DontShowOnScreen);
        root.setLayoutDirection(rtl ? Qt::RightToLeft : Qt::LeftToRight);
        auto *stack = new QVBoxLayout(&root);
        auto *header = new QWidget;
        header->setObjectName("headerBar");
        auto *head = new QHBoxLayout(header);
        auto *mark = new QLabel;
        mark->setPixmap(QPixmap("res/branding/digithrone-mark.png").scaled(30,30,Qt::KeepAspectRatio,Qt::SmoothTransformation));
        head->addWidget(mark);
        auto *title = new QLabel("DigiThrone");
        title->setObjectName("brandWordmark");
        head->addWidget(title);
        auto *dot = new StatusDot;
        head->addWidget(dot);
        dot->setState(true, false);
        head->addStretch();
        for (const QString &name : QStringList{"Program", "Routing", "Testing"}) {
            auto *b = new QToolButton;
            b->setObjectName("toolButton_" + name.toLower());
            b->setText(name);
            head->addWidget(b);
        }
        stack->addWidget(header);
        auto *strip = new QFrame;
        strip->setObjectName("connectionStrip");
        strip->setProperty("state", "running");
        auto *line = new QHBoxLayout(strip);
        auto *proxy = new ConnectionModeControl;
        auto *tun = new ConnectionModeControl;
        proxy->setText(rtl ? QString::fromUtf8(u8"پروکسی سیستم") : QString("System Proxy"));
        tun->setText(rtl ? QString::fromUtf8(u8"حالت تونل") : QString("TUN Mode"));
        proxy->setIcon(QIcon("res/branding/motion/switch.png"));
        tun->setIcon(QIcon("res/branding/motion/network.png"));
        line->addWidget(proxy);
        line->addWidget(tun);
        auto *split = new QToolButton;
        split->setObjectName("toolButton_split");
        split->setText("Split");
        line->addWidget(split);
        line->addStretch();
        stack->addWidget(strip);
        auto *tabs = new QTabWidget;
        tabs->setObjectName("stats_widget");
        for (auto name : {"Traffic", "Connections", "Logs"}) tabs->addTab(new QWidget, name);
        auto *accent = new TabAccent(tabs->tabBar());
        stack->addWidget(tabs);
        root.resize(rtl ? 520 : 640, 185);
        root.show();
        settle(40);
        const auto off = tun->grab().toImage();
        tun->setChecked(true);
        tabs->setCurrentIndex(2);
        settle(70);
        const auto mid = tun->grab().toImage();
        tabs->setCurrentIndex(1);
        proxy->setChecked(true);
        proxy->setChecked(false);
        settle(240);
        const auto on = tun->grab().toImage();
        if (!tun->isChecked() || proxy->isChecked() || off == on || on.isNull()) return 2;
        if (motion ? (mid == off || mid == on) : (mid != on)) return 3;
        if (!tabs->tabBar()->tabRect(1).contains(accent->geometry().center())) return 4;
        if (tun->width() < tun->sizeHint().width() || proxy->geometry().intersects(tun->geometry())) return 5;
        if (!root.grab().save(QString("build/controls-%1.png").arg(pass))) return 6;
        root.hide();
        tun->setChecked(false);
    }
    std::puts("PASS: Qt switches, rapid reversal, tab marker, light, dark and RTL reduced motion");
}
