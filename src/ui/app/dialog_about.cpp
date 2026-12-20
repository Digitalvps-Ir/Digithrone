#include "include/ui/app/dialog_about.h"

#include <QDesktopServices>
#include <QDialogButtonBox>
#include <QFormLayout>
#include <QFrame>
#include <QHBoxLayout>
#include <QHash>
#include <QIcon>
#include <QLabel>
#include <QProcess>
#include <QPushButton>
#include <QTimer>
#include <QUrl>
#include <QVBoxLayout>

#include "NkrVersion.h"
#include "include/global/Configs.hpp"
#include "include/ui/utils/Language.hpp"

DialogAbout::DialogAbout(QWidget *parent) : QDialog(parent) {
    setWindowTitle(tr("About %1").arg(QStringLiteral("DigiThrone")));
    setMinimumWidth(520);

    auto *root = new QVBoxLayout(this);
    root->setContentsMargins(22, 20, 22, 20);
    root->setSpacing(14);

    // Hero: brand mark, title and version chip.
    auto *icon = new QLabel(this);
    icon->setObjectName(QStringLiteral("aboutBrand"));
    icon->setPixmap(QIcon(QStringLiteral(":/DigiThrone/DigiThrone.png")).pixmap(QSize(58, 58), devicePixelRatioF()));
    icon->setAlignment(Qt::AlignCenter);

    auto *title = new QLabel(QStringLiteral("DigiThrone"), this);
    title->setObjectName(QStringLiteral("aboutTitle"));
    auto *versionChip = new QLabel(QStringLiteral(NKR_VERSION), this);
    versionChip->setObjectName(QStringLiteral("aboutVersion"));

    auto *titleRow = new QHBoxLayout;
    titleRow->setSpacing(10);
    titleRow->addWidget(title);
    titleRow->addWidget(versionChip, 0, Qt::AlignVCenter);
    titleRow->addStretch(1);

    auto *description = new QLabel(tr("Desktop proxy client by DigitalVPS, built on open-source sing-box and Xray cores."), this);
    description->setObjectName(QStringLiteral("aboutDescription"));
    description->setWordWrap(true);

    auto *titleCol = new QVBoxLayout;
    titleCol->setSpacing(5);
    titleCol->addLayout(titleRow);
    titleCol->addWidget(description);

    auto *hero = new QHBoxLayout;
    hero->setSpacing(16);
    hero->addWidget(icon, 0, Qt::AlignTop);
    hero->addLayout(titleCol, 1);
    root->addLayout(hero);

    // Component versions in a section card, matching the Split Tunneling pane.
    const auto valueLabel = [this](const QString &text) {
        auto *label = new QLabel(text, this);
        label->setObjectName(QStringLiteral("aboutValue"));
        label->setTextFormat(Qt::PlainText);
        label->setTextInteractionFlags(Qt::TextSelectableByMouse);
        return label;
    };
    auto *singBoxVersion = valueLabel(QStringLiteral("."));
    auto *xrayVersion = valueLabel(QStringLiteral("."));
    auto *goVersion = valueLabel(QStringLiteral("."));

    auto *card = new QFrame(this);
    card->setObjectName(QStringLiteral("aboutCard"));
    auto *cardLayout = new QVBoxLayout(card);
    cardLayout->setContentsMargins(16, 14, 16, 14);
    cardLayout->setSpacing(10);
    auto *cardTitle = new QLabel(tr("Version:"), card);
    cardTitle->setObjectName(QStringLiteral("aboutCardTitle"));
    cardLayout->addWidget(cardTitle);

    auto *versions = new QFormLayout;
    versions->setContentsMargins(0, 0, 0, 0);
    versions->setHorizontalSpacing(18);
    versions->setVerticalSpacing(8);
    const auto addVersion = [&](const QString &name, QLabel *value) {
        auto *key = new QLabel(name, card);
        key->setObjectName(QStringLiteral("aboutKey"));
        versions->addRow(key, value);
    };
    addVersion(QStringLiteral("sing-box"), singBoxVersion);
    addVersion(QStringLiteral("Xray-core"), xrayVersion);
    addVersion(QStringLiteral("Qt"), valueLabel(QString::fromLatin1(qVersion())));
    addVersion(QStringLiteral("Go"), goVersion);
    cardLayout->addLayout(versions);
    root->addWidget(card);

    // Footer actions.
    auto *github = new QPushButton(QStringLiteral("GitHub"), this);
    github->setAutoDefault(false);
    connect(github, &QPushButton::clicked, this, [] {
        QDesktopServices::openUrl(QUrl(QStringLiteral("https://github.com/Digitalvps-Ir/Digithrone")));
    });
    auto *issues = new QPushButton(tr("Report issue"), this);
    issues->setAutoDefault(false);
    connect(issues, &QPushButton::clicked, this, [] {
        QDesktopServices::openUrl(QUrl(QStringLiteral("https://github.com/Digitalvps-Ir/Digithrone/issues/new/choose")));
    });
    auto *support = new QPushButton(QStringLiteral("DigitalVPS"), this);
    support->setAutoDefault(false);
    connect(support, &QPushButton::clicked, this, [] {
        QDesktopServices::openUrl(QUrl(QStringLiteral("https://digitalvps.ir/")));
    });
    for (QPushButton *button : {github, issues, support}) {
        button->setProperty("pill", true);
        button->setCursor(Qt::PointingHandCursor);
    }

    auto *buttons = new QDialogButtonBox(QDialogButtonBox::Close, this);
    if (auto *close = buttons->button(QDialogButtonBox::Close)) close->setDefault(true);
    connect(buttons, &QDialogButtonBox::rejected, this, &QDialog::accept);

    auto *footer = new QHBoxLayout;
    footer->setSpacing(8);
    footer->addWidget(github);
    footer->addWidget(issues);
    footer->addWidget(support);
    footer->addStretch(1);
    footer->addWidget(buttons);
    root->addLayout(footer);

    Language::onRetranslate(this, [this, description, cardTitle, issues] {
        setWindowTitle(tr("About %1").arg(QStringLiteral("DigiThrone")));
        description->setText(tr("Desktop proxy client by DigitalVPS, built on open-source sing-box and Xray cores."));
        cardTitle->setText(tr("Version:"));
        issues->setText(tr("Report issue"));
        issues->setToolTip(tr("Open a new issue on GitHub"));
    });
    adjustSize();

    // A core predating --version still prints its sing-box and Xray lines before failing for want of a GUI socket.
    auto *core = new QProcess(this);
    core->setStandardInputFile(QProcess::nullDevice());
    const auto showCoreVersions = [=, this](const QByteArray &output) {
        QHash<QString, QString> found;
        for (const auto &line : QString::fromUtf8(output).split(QLatin1Char('\n'))) {
            const auto colon = line.indexOf(QLatin1String(": "));
            if (colon > 0) found.insert(line.left(colon), line.mid(colon + 2).trimmed());
        }
        const auto unknown = tr("Unknown");
        singBoxVersion->setText(found.value(QStringLiteral("sing-box"), unknown));
        xrayVersion->setText(found.value(QStringLiteral("Xray-core"), unknown));
        goVersion->setText(found.value(QStringLiteral("Go"), unknown));
    };
    connect(core, &QProcess::finished, this, [=] { showCoreVersions(core->readAllStandardOutput()); });
    connect(core, &QProcess::errorOccurred, this, [=](QProcess::ProcessError error) {
        if (error == QProcess::FailedToStart) showCoreVersions({});
    });
    QTimer::singleShot(3000, core, [core] { core->kill(); });
    core->start(Configs::FindCoreRealPath(), {QStringLiteral("--version")});
}
