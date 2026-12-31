#include "include/ui/widget/ConnectionModeControl.hpp"
#include "include/ui/widget/TabAccent.hpp"
#include "include/ui/widget/StatusDot.hpp"
#include "include/ui/utils/ThemedIcon.hpp"
#include <QComboBox>
#include <QRadioButton>
#include <cmath>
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

static double luminance(QColor c) {
    auto linear = [](double x) { return x <= .04045 ? x / 12.92 : std::pow((x + .055) / 1.055, 2.4); };
    return .2126 * linear(c.redF()) + .7152 * linear(c.greenF()) + .0722 * linear(c.blueF());
}

// Inspect composited pixels, including alpha and downsampling of thin strokes.
static bool visibleInk(const QImage &image, QColor bg) {
    if (image.isNull()) return false;
    const double b = luminance(bg) + .05;
    int count = 0;
    for (int y = 0; y < image.height(); ++y)
        for (int x = 0; x < image.width(); ++x) {
            const auto ink = image.pixelColor(x, y);
            auto mix = [a = ink.alphaF()](int src, int dst) { return qRound(src*a + dst*(1-a)); };
            const double f = luminance(QColor(mix(ink.red(),bg.red()), mix(ink.green(),bg.green()),
                                               mix(ink.blue(),bg.blue()))) + .05;
            if (qMax(b,f) / qMin(b,f) >= 3 && ++count >= 3) return true;
        }
    return false;
}

int main(int argc, char **argv) {
    QApplication app(argc, argv);
    app.setStyle("Fusion");
    app.setProperty("digithroneRelay", true);
    QList<QImage> trayStates;
    for (const QString &name : QStringList{"Off","Connecting","Core","Proxy","Tun"}) {
        const auto image = QIcon(":/Throne/" + name + ".png").pixmap(16,16).toImage();
        if (image.isNull() || trayStates.contains(image)) return 9;
        trayStates.append(image);
    }
    app.setFont(QFont("Segoe UI", 10));
    // Reuse the same engines through dark -> light -> dark to catch stale cache entries.
    const auto proxyIcon = ThemedIcon("switch");
    const auto tunIcon = ThemedIcon("tun");
    for (int pass = 0; pass < 3; ++pass) {
        const bool dark = pass != 1;
        const bool rtl = pass == 2;
        motion = !rtl;
        QFile sheet(dark ? ":/qss/digithrone.css" : ":/qss/digithrone-light.css");
        if (!sheet.open(QIODevice::ReadOnly)) return 1;
        QPalette pal;
        pal.setColor(QPalette::Window, QColor(dark ? "#09090b" : "#fafafa"));
        pal.setColor(QPalette::WindowText, QColor(dark ? "#fafafa" : "#18181b"));
        pal.setColor(QPalette::Button, QColor(dark ? "#18181b" : "#f4f4f5"));
        pal.setColor(QPalette::ButtonText, pal.color(QPalette::WindowText));
        pal.setColor(QPalette::Link, QColor(dark ? "#f43f5e" : "#e11d48"));
        pal.setColor(QPalette::HighlightedText, pal.color(QPalette::WindowText));
        pal.setColor(QPalette::Disabled, QPalette::ButtonText, QColor(dark ? "#858590" : "#797982"));
        app.setPalette(pal);
        app.setStyleSheet(QString::fromUtf8(sheet.readAll()));
        for (auto mode : {QIcon::Normal, QIcon::Disabled}) {
            const auto ink = tunIcon.pixmap(32,32,mode).toImage();
            bool rose = false;
            for (int y = 0; y < ink.height(); ++y)
                for (int x = 0; x < ink.width(); ++x) {
                    const auto pixel = ink.pixelColor(x,y);
                    if (pixel.alpha() > 150 && pixel.red() > pixel.green()+60) rose = true;
                }
            if (rose != (mode == QIcon::Normal)) return 10;
        }
        for (const QString &name : QStringList{"menu","switch","network","folder","compare","settings","filter",
                "pin","route","terminal","server","moon","sun","expand","collapse","close","trash","play","stop",
                "groups","testing","tun","split","alert","clock","copy","edit","eye","globe","hide","info",
                "lock","message","qr","refresh","menu-dots","chev","control-check","control-minus","control-dot"}) {
            const auto icon = name == "switch" ? proxyIcon : name == "network" ? tunIcon : ThemedIcon(name);
            for (auto mode : {QIcon::Normal, QIcon::Active, QIcon::Disabled, QIcon::Selected}) {
                for (qreal dpr : {1., 1.5, 2.}) {
                    if (!visibleInk(icon.pixmap(QSize(16,16), dpr, mode).toImage(), pal.color(QPalette::Button))) {
                        std::fprintf(stderr, "Unreadable %s pass %d mode %d scale %.1f\n", qPrintable(name), pass, int(mode), dpr);
                        return 7;
                    }
                }
            }
        }
        for (const QString &name : QStringList{"chev","menu-dots"}) {
            const auto path = ":/motion/" + name + (dark ? ".png" : "-light.png");
            if (!app.styleSheet().contains(path) ||
                !visibleInk(QIcon(path).pixmap(name == "chev" ? 12 : 14).toImage(), pal.color(QPalette::Button))) {
                std::fprintf(stderr, "Unreadable stylesheet asset: %s\n", qPrintable(path));
                return 8;
            }
        }
        QDialog root;
        root.setAttribute(Qt::WA_DontShowOnScreen);
        root.setLayoutDirection(rtl ? Qt::RightToLeft : Qt::LeftToRight);
        auto *stack = new QVBoxLayout(&root);
        auto *header = new QWidget;
        header->setObjectName("headerBar");
        auto *head = new QHBoxLayout(header);
        auto *mark = new QLabel;
        mark->setPixmap(QPixmap(":/DigiThrone/DigiThrone.png").scaled(30,30,Qt::KeepAspectRatio,Qt::SmoothTransformation));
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
            b->setIcon(ThemedIcon(name == "Program" ? "menu" : name == "Routing" ? "route" : "testing"));
            b->setToolButtonStyle(Qt::ToolButtonTextBesideIcon);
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
        proxy->setIcon(proxyIcon);
        tun->setIcon(tunIcon);
        line->addWidget(proxy);
        line->addWidget(tun);
        auto *split = new QToolButton;
        split->setObjectName("toolButton_split");
        split->setText("Split");
        split->setIcon(ThemedIcon("split"));
        split->setToolButtonStyle(Qt::ToolButtonTextBesideIcon);
        line->addWidget(split);
        line->addStretch();
        stack->addWidget(strip);
        auto *tabs = new QTabWidget;
        tabs->setObjectName("stats_widget");
        for (auto name : {"Traffic", "Connections", "Logs"}) tabs->addTab(new QWidget, name);
        tabs->setTabIcon(0, ThemedIcon("route"));
        tabs->setTabIcon(1, ThemedIcon("network"));
        tabs->setTabIcon(2, ThemedIcon("terminal"));
        auto *row = new QHBoxLayout(tabs->widget(1));
        auto *combo = new QComboBox;
        combo->addItem("Default");
        row->addWidget(combo);
        auto *partial = new QCheckBox("Mixed");
        partial->setCheckState(Qt::PartiallyChecked);
        partial->setEnabled(false);
        row->addWidget(partial);
        auto *radio = new QRadioButton("Selected");
        radio->setChecked(true);
        radio->setEnabled(false);
        row->addWidget(radio);
        auto *filter = new QToolButton;
        filter->setIcon(ThemedIcon("filter"));
        filter->setDisabled(true);
        row->addWidget(filter);
        auto *accent = new TabAccent(tabs->tabBar());
        stack->addWidget(tabs);
        root.resize(rtl ? 520 : 640, 230);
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
    std::puts("PASS: 40 Relay icons, five tray states, two inks, Qt switches, rapid reversal, tab marker, light, dark and RTL reduced motion");
}
