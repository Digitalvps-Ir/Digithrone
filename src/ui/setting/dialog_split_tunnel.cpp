#include "include/ui/setting/dialog_split_tunnel.h"

#include <QButtonGroup>
#include <QCheckBox>
#include <QComboBox>
#include <QDialogButtonBox>
#include <QDir>
#include <QEvent>
#include <QFileInfo>
#include <QFont>
#include <QFrame>
#include <QHBoxLayout>
#include <QKeySequence>
#include <QLabel>
#include <QLineEdit>
#include <QMessageBox>
#include <QListWidget>
#include <QPushButton>
#include <QRadioButton>
#include <QShortcut>
#include <QSignalBlocker>
#include <QTimer>
#include <QAbstractItemView>
#include <QSizePolicy>
#include <QStyle>
#include <QVBoxLayout>

#include "include/engine/EngineHost.h"
#include "include/engine/connection/ConnectionManager.h"
#include "include/engine/services/SettingsService.h"
#include "include/global/Configs.hpp"
#include "include/ui/setting/ProcessPicker.h"
#include "include/ui/utils/GuiUtils.hpp"
#include "include/ui/utils/InstalledApps.h"
#include "include/ui/utils/Language.hpp"
#include "include/ui/utils/NativeFileDialog.h"
#include "include/ui/utils/ProcessIcon.h"
#include "include/ui/widget/ConnectionModeControl.hpp"

namespace {
    bool looksLikePath(const QString &value) {
        return value.contains(u'/') || value.contains(u'\\');
    }
}

DialogSplitTunnel::DialogSplitTunnel(QWidget *parent) : QDialog(parent) {
    setWindowTitle(tr("Split Tunneling"));
    setMinimumSize(620, 560);
    resize(700, 665);

    // Resolve installed programs once so process-name rows show their real application icon.
    for (const auto &app : InstalledApps::List()) m_iconPaths.insert(app.rule.toLower(), app.path);

    auto *root = new QVBoxLayout(this);
    root->setContentsMargins(20, 18, 20, 18);
    root->setSpacing(12);

    // Header: title, description and the master switch.
    auto *headerRow = new QHBoxLayout;
    headerRow->setSpacing(12);
    auto *titleCol = new QVBoxLayout;
    titleCol->setSpacing(2);
    auto *title = new QLabel(tr("Split Tunneling"), this);
    title->setObjectName(QStringLiteral("splitTitle"));
    auto *subtitle = new QLabel(tr("Send only the apps you choose through TUN, or let chosen apps skip the tunnel while everything else uses it."), this);
    subtitle->setObjectName(QStringLiteral("splitSubtitle"));
    subtitle->setWordWrap(true);
    titleCol->addWidget(title);
    titleCol->addWidget(subtitle);
    headerRow->addLayout(titleCol, 1);
    enabledCheck = new ConnectionModeControl(this);
    enabledCheck->setObjectName(QStringLiteral("splitEnabled"));
    enabledCheck->setText(tr("Enable split tunneling"));
    enabledCheck->setCursor(Qt::PointingHandCursor);
    QFont toggleFont = enabledCheck->font();
    toggleFont.setWeight(QFont::DemiBold);
    enabledCheck->setFont(toggleFont);
    headerRow->addWidget(enabledCheck, 0, Qt::AlignTop);
    root->addLayout(headerRow);

    // Mode card: two selectable option cards sharing one button group.
    auto *modeCard = new QFrame(this);
    modeCard->setObjectName(QStringLiteral("splitCard"));
    auto *modeLayout = new QVBoxLayout(modeCard);
    modeLayout->setContentsMargins(14, 12, 14, 14);
    modeLayout->setSpacing(8);
    auto *modeTitle = new QLabel(tr("Mode"), modeCard);
    modeTitle->setObjectName(QStringLiteral("splitModeTitle"));
    modeLayout->addWidget(modeTitle);

    auto *modeRow = new QHBoxLayout;
    modeRow->setSpacing(10);
    modeGroup = new QButtonGroup(this);
    const auto makeOption = [this, modeCard, modeRow](const QString &frameName, const QString &radioName, QRadioButton *&radio,
                                                       QFrame *&frame, int id, const QString &titleText, const QString &captionText) {
        frame = new QFrame(modeCard);
        frame->setObjectName(frameName);
        frame->setProperty("option", true);
        frame->setCursor(Qt::PointingHandCursor);
        auto *layout = new QVBoxLayout(frame);
        layout->setContentsMargins(12, 10, 12, 10);
        layout->setSpacing(2);
        radio = new QRadioButton(titleText, frame);
        radio->setObjectName(radioName);
        radio->setProperty("option", true);
        auto *caption = new QLabel(captionText, frame);
        caption->setObjectName(frameName + QStringLiteral("Caption"));
        caption->setWordWrap(true);
        caption->setCursor(Qt::PointingHandCursor);
        layout->addWidget(radio);
        layout->addWidget(caption);
        modeGroup->addButton(radio, id);
        frame->installEventFilter(this);
        caption->installEventFilter(this);
        modeRow->addWidget(frame, 1);
    };
    makeOption(QStringLiteral("splitIncludeOption"), QStringLiteral("splitIncludeRadio"), includeRadio, includeFrame, 0,
               tr("Only selected apps use VPN"), tr("Everything else connects directly."));
    makeOption(QStringLiteral("splitExcludeOption"), QStringLiteral("splitExcludeRadio"), excludeRadio, excludeFrame, 1,
               tr("Selected apps bypass VPN"), tr("Everything else uses VPN."));
    modeLayout->addLayout(modeRow);
    root->addWidget(modeCard);

    // Applications card: toolbar, presets and the list (or its empty state).
    auto *appsCard = new QFrame(this);
    appsCard->setObjectName(QStringLiteral("splitCard"));
    auto *appsLayout = new QVBoxLayout(appsCard);
    appsLayout->setContentsMargins(14, 12, 14, 14);
    appsLayout->setSpacing(10);

    auto *appsHeader = new QHBoxLayout;
    appsHeader->setSpacing(8);
    auto *appsTitle = new QLabel(tr("Applications"), appsCard);
    appsTitle->setObjectName(QStringLiteral("splitApplicationsTitle"));
    countLabel = new QLabel(appsCard);
    countLabel->setObjectName(QStringLiteral("splitCount"));
    appsHeader->addWidget(appsTitle);
    appsHeader->addWidget(countLabel);
    appsHeader->addStretch(1);

    addRunningButton = new QPushButton(tr("Add running app"), appsCard);
    addRunningButton->setObjectName(QStringLiteral("splitAddRunning"));
    addAllAppsButton = new QPushButton(tr("All apps"), appsCard);
    addAllAppsButton->setObjectName(QStringLiteral("splitAddAll"));
    removeButton = new QPushButton(tr("Remove"), appsCard);
    removeButton->setObjectName(QStringLiteral("splitRemove"));
    removeButton->setProperty("pill", true);
    auto *clearButton = new QPushButton(tr("Clear"), appsCard);
    clearButton->setObjectName(QStringLiteral("splitClearButton"));
    clearButton->setProperty("pill", true);
    for (QPushButton *button : {addRunningButton, addAllAppsButton, removeButton, clearButton}) {
        button->setCursor(Qt::PointingHandCursor);
        // Ordinary dialog buttons would otherwise become the dialog's default and pick up the primary fill.
        button->setAutoDefault(false);
        button->setDefault(false);
    }
    appsHeader->addWidget(addRunningButton);
    appsHeader->addWidget(addAllAppsButton);
    appsHeader->addWidget(removeButton);
    appsHeader->addWidget(clearButton);
    appsLayout->addLayout(appsHeader);

    auto *presetsRow = new QHBoxLayout;
    presetsRow->setSpacing(6);
    auto *presetsLabel = new QLabel(tr("Quick presets"), appsCard);
    presetsLabel->setObjectName(QStringLiteral("splitPresetsLabel"));
    presetsRow->addWidget(presetsLabel);
    const QList<QPair<QString, QString>> presets = {
        {QStringLiteral("Discord"), QStringLiteral("Discord.exe")},
        {QStringLiteral("Telegram"), QStringLiteral("Telegram.exe")},
        {QStringLiteral("Chrome"), QStringLiteral("chrome.exe")},
        {QStringLiteral("Steam"), QStringLiteral("steam.exe")},
    };
    for (const auto &preset : presets) {
        auto *button = new QPushButton(preset.first, appsCard);
        button->setProperty("pill", true);
        button->setCursor(Qt::PointingHandCursor);
        button->setAutoDefault(false);
        button->setDefault(false);
        button->setToolTip(tr("Add %1 to the list").arg(preset.second));
        connect(button, &QPushButton::clicked, this, [this, exe = preset.second] { addApps({exe}); });
        presetsRow->addWidget(button);
    }
    presetsRow->addStretch(1);
    appsLayout->addLayout(presetsRow);

    dnsCheck = new QCheckBox(tr("Per-app DNS routing"), appsCard);
    dnsCheck->setObjectName(QStringLiteral("splitDnsCheck"));
    dnsCheck->setToolTip(tr("Send DNS queries of the selected apps through the matching side: remote DNS for included apps, direct DNS for excluded apps and everything outside the include list."));
    dnsCheck->setCursor(Qt::PointingHandCursor);
    auto *optionsRow = new QHBoxLayout;
    optionsRow->addWidget(dnsCheck);
    optionsRow->addStretch(1);
    networkPathsButton = new QPushButton(tr("Network paths…"), appsCard);
    networkPathsButton->setObjectName(QStringLiteral("splitNetworkPaths"));
    networkPathsButton->setAutoDefault(false);
    networkPathsButton->setCursor(Qt::PointingHandCursor);
    optionsRow->addWidget(networkPathsButton);
    appsLayout->addLayout(optionsRow);
    connect(networkPathsButton, &QPushButton::clicked, this, &DialogSplitTunnel::editNetworkPaths);

    appList = new QListWidget(appsCard);
    appList->setObjectName(QStringLiteral("splitAppList"));
    appList->setSelectionMode(QAbstractItemView::SingleSelection);
    appList->setSelectionBehavior(QAbstractItemView::SelectRows);
    appList->setIconSize(QSize(20, 20));
    appList->setSpacing(2);
    appList->setMinimumHeight(120);
    appList->setTextElideMode(Qt::ElideMiddle);
    appList->setSizePolicy(QSizePolicy::Expanding, QSizePolicy::Expanding);

    emptyBox = new QFrame(appsCard);
    emptyBox->setObjectName(QStringLiteral("splitEmptyBox"));
    emptyBox->setMinimumHeight(120);
    emptyBox->setSizePolicy(QSizePolicy::Expanding, QSizePolicy::Expanding);
    auto *emptyLayout = new QVBoxLayout(emptyBox);
    emptyLayout->setContentsMargins(16, 16, 16, 16);
    auto *emptyLabel = new QLabel(tr("No apps yet.\nAdd a running app, browse for an .exe, or pick a preset."), emptyBox);
    emptyLabel->setObjectName(QStringLiteral("splitEmptyLabel"));
    emptyLabel->setAlignment(Qt::AlignCenter);
    emptyLabel->setWordWrap(true);
    emptyLayout->addWidget(emptyLabel);
    appsLayout->addWidget(appList, 1);
    appsLayout->addWidget(emptyBox, 1);
    root->addWidget(appsCard, 1);

    // Context notice: explains what the current selection will do.
    noticeFrame = new QFrame(this);
    noticeFrame->setObjectName(QStringLiteral("splitNotice"));
    noticeFrame->setProperty("tone", QStringLiteral("info"));
    auto *noticeLayout = new QHBoxLayout(noticeFrame);
    noticeLayout->setContentsMargins(12, 9, 12, 9);
    noticeLabel = new QLabel(noticeFrame);
    noticeLabel->setObjectName(QStringLiteral("splitNoticeText"));
    noticeLabel->setWordWrap(true);
    noticeLayout->addWidget(noticeLabel, 1);
    root->addWidget(noticeFrame);

    auto *buttons = new QDialogButtonBox(QDialogButtonBox::Cancel, this);
    saveButton = buttons->addButton(tr("Save"), QDialogButtonBox::AcceptRole);
    saveButton->setObjectName(QStringLiteral("splitSaveButton"));
    saveButton->setDefault(true);
    connect(buttons, &QDialogButtonBox::accepted, this, &DialogSplitTunnel::accept);
    connect(buttons, &QDialogButtonBox::rejected, this, &QDialog::reject);
    root->addWidget(buttons);

    connect(enabledCheck, &QCheckBox::toggled, this, [this] { refreshState(); });
    connect(includeRadio, &QRadioButton::toggled, this, [this](bool checked) { if (checked) refreshState(); });
    connect(excludeRadio, &QRadioButton::toggled, this, [this](bool checked) { if (checked) refreshState(); });
    connect(appList, &QListWidget::itemSelectionChanged, this, [this] { refreshState(); });
    connect(addRunningButton, &QPushButton::clicked, this, [this] {
        addApps(ProcessPicker::Pick(this, {ProcessPicker::Match::Name, ProcessPicker::Match::Path}));
    });
    connect(addAllAppsButton, &QPushButton::clicked, this, [this] {
        addApps(pickInstalledApps(this));
    });
    connect(removeButton, &QPushButton::clicked, this, &DialogSplitTunnel::removeSelected);
    connect(clearButton, &QPushButton::clicked, this, [this] {
        appList->clear();
        refreshState();
    });
    auto *deleteShortcut = new QShortcut(QKeySequence::Delete, appList);
    deleteShortcut->setContext(Qt::WidgetShortcut);
    connect(deleteShortcut, &QShortcut::activated, this, &DialogSplitTunnel::removeSelected);

    // Load the saved state.
    const auto *settings = Configs::dataManager->settingsRepo.get();
    const QString mode = settings->split_tunnel_mode.trimmed().toLower();
    includeRadio->setChecked(mode != QLatin1String("exclude"));
    excludeRadio->setChecked(mode == QLatin1String("exclude"));
    dnsCheck->setChecked(settings->split_tunnel_dns);
    vpnUplinkInterface = settings->vpn_uplink_interface.trimmed();
    originalAppNetworkRules = settings->app_uplink_rules;
    QString networkError;
    if (!Configs::NetworkPaths::DecodeRules(settings->app_uplink_rules, appNetworkRules, networkError)) {
        // Keep malformed data in the settings store until the owner deliberately edits it.
        networkPathsButton->setToolTip(networkError);
    }
    addApps(settings->split_tunnel_apps);
    enabledCheck->setChecked(mode == QLatin1String("include") || mode == QLatin1String("exclude"));
    refreshState();

    Language::onRetranslate(this, [this] {
        const auto label = [this](const char *name) { return findChild<QLabel *>(QString::fromLatin1(name)); };
        setWindowTitle(tr("Split Tunneling"));
        if (auto *w = label("splitTitle")) w->setText(tr("Split Tunneling"));
        if (auto *w = label("splitSubtitle")) w->setText(tr("Send only the apps you choose through TUN, or let chosen apps skip the tunnel while everything else uses it."));
        if (auto *w = label("splitModeTitle")) w->setText(tr("Mode"));
        enabledCheck->setText(tr("Enable split tunneling"));
        includeRadio->setText(tr("Only selected apps use VPN"));
        excludeRadio->setText(tr("Selected apps bypass VPN"));
        if (auto *w = label("splitIncludeOptionCaption")) w->setText(tr("Everything else connects directly."));
        if (auto *w = label("splitExcludeOptionCaption")) w->setText(tr("Everything else uses VPN."));
        if (auto *w = label("splitApplicationsTitle")) w->setText(tr("Applications"));
        if (auto *w = label("splitPresetsLabel")) w->setText(tr("Quick presets"));
        if (auto *w = label("splitEmptyLabel")) w->setText(tr("No apps yet.\nAdd a running app, browse for an .exe, or pick a preset."));
        addRunningButton->setText(tr("Add running app"));
        addAllAppsButton->setText(tr("All apps"));
        removeButton->setText(tr("Remove"));
        if (auto *button = findChild<QPushButton *>(QStringLiteral("splitClearButton"))) button->setText(tr("Clear"));
        dnsCheck->setText(tr("Per-app DNS routing"));
        networkPathsButton->setText(tr("Network paths…"));
        dnsCheck->setToolTip(tr("Send DNS queries of the selected apps through the matching side: remote DNS for included apps, direct DNS for excluded apps and everything outside the include list."));
        if (saveButton != nullptr) saveButton->setText(tr("Save"));
        refreshState();
    });
}

bool DialogSplitTunnel::eventFilter(QObject *watched, QEvent *event) {
    if (event->type() == QEvent::MouseButtonRelease && enabledCheck->isChecked()) {
        const auto *widget = qobject_cast<QWidget *>(watched);
        if (widget != nullptr && (widget == includeFrame || includeFrame->isAncestorOf(widget))) {
            includeRadio->setChecked(true);
            return true;
        }
        if (widget != nullptr && (widget == excludeFrame || excludeFrame->isAncestorOf(widget))) {
            excludeRadio->setChecked(true);
            return true;
        }
    }
    return QDialog::eventFilter(watched, event);
}

QStringList DialogSplitTunnel::currentApps() const {
    QStringList apps;
    apps.reserve(appList->count());
    for (int i = 0; i < appList->count(); ++i) {
        const QString value = appList->item(i)->data(Qt::UserRole).toString().trimmed();
        if (!value.isEmpty()) apps << value;
    }
    return apps;
}

QIcon DialogSplitTunnel::appIcon(const QString &value) const {
    if (looksLikePath(value)) return ProcessIcon::ForPath(value);
    const auto it = m_iconPaths.constFind(value.toLower());
    return ProcessIcon::ForPath(it == m_iconPaths.cend() ? QString() : it.value());
}

QString DialogSplitTunnel::displayName(const QString &value) {
    if (!looksLikePath(value)) return value;
    const QString name = QFileInfo(value).fileName();
    const QString native = QDir::toNativeSeparators(value);
    return name.isEmpty() ? native : name + QStringLiteral("  —  ") + native;
}

QStringList DialogSplitTunnel::pickInstalledApps(QWidget *parent) {
    const QList<InstalledApps::App> apps = InstalledApps::List();

    QDialog dialog(parent);
    dialog.setWindowTitle(tr("All apps"));
    dialog.setMinimumSize(620, 520);
    dialog.resize(660, 560);

    auto *root = new QVBoxLayout(&dialog);
    root->setContentsMargins(20, 18, 20, 18);
    root->setSpacing(12);

    auto *title = new QLabel(tr("All apps"), &dialog);
    title->setObjectName(QStringLiteral("splitTitle"));
    auto *subtitle = new QLabel(tr("Pick one or more installed programs to add to the split tunneling list."), &dialog);
    subtitle->setObjectName(QStringLiteral("splitSubtitle"));
    subtitle->setWordWrap(true);
    root->addWidget(title);
    root->addWidget(subtitle);

    auto *search = new QLineEdit(&dialog);
    search->setPlaceholderText(tr("Search apps"));
    search->setClearButtonEnabled(true);
    root->addWidget(search);

    auto *list = new QListWidget(&dialog);
    list->setObjectName(QStringLiteral("splitAppList"));
    list->setSelectionMode(QAbstractItemView::ExtendedSelection);
    list->setIconSize(QSize(22, 22));
    list->setSpacing(2);
    list->setMinimumHeight(220);
    list->setTextElideMode(Qt::ElideMiddle);
    list->setSizePolicy(QSizePolicy::Expanding, QSizePolicy::Expanding);
    for (const auto &app : apps) {
        auto *item = new QListWidgetItem(ProcessIcon::ForPath(app.path), app.name, list);
        item->setData(Qt::UserRole, app.rule);
        const QString nativePath = QDir::toNativeSeparators(app.path);
        item->setData(Qt::UserRole + 1, app.name + QLatin1Char('\n') + nativePath);
        item->setToolTip(app.rule + QLatin1Char('\n') + nativePath);
    }
    root->addWidget(list, 1);

    auto *emptyBox = new QFrame(&dialog);
    emptyBox->setObjectName(QStringLiteral("splitEmptyBox"));
    emptyBox->setMinimumHeight(220);
    emptyBox->setSizePolicy(QSizePolicy::Expanding, QSizePolicy::Expanding);
    auto *emptyLayout = new QVBoxLayout(emptyBox);
    emptyLayout->setContentsMargins(16, 16, 16, 16);
    auto *emptyLabel = new QLabel(tr("No installed apps were found. Use Browse .exe… to pick a program manually."), emptyBox);
    emptyLabel->setObjectName(QStringLiteral("splitEmptyLabel"));
    emptyLabel->setAlignment(Qt::AlignCenter);
    emptyLabel->setWordWrap(true);
    emptyLayout->addWidget(emptyLabel);
    root->addWidget(emptyBox, 1);
    const bool hasApps = !apps.isEmpty();
    list->setVisible(hasApps);
    emptyBox->setVisible(!hasApps);

    auto *footer = new QHBoxLayout;
    footer->setSpacing(8);
    auto *browseButton = new QPushButton(tr("Browse .exe…"), &dialog);
    browseButton->setAutoDefault(false);
    browseButton->setCursor(Qt::PointingHandCursor);
    footer->addWidget(browseButton);
    footer->addStretch(1);
    auto *cancelButton = new QPushButton(tr("Cancel"), &dialog);
    cancelButton->setAutoDefault(false);
    cancelButton->setCursor(Qt::PointingHandCursor);
    auto *addButton = new QPushButton(tr("Add selected"), &dialog);
    addButton->setDefault(true);
    addButton->setCursor(Qt::PointingHandCursor);
    addButton->setEnabled(false);
    footer->addWidget(cancelButton);
    footer->addWidget(addButton);
    root->addLayout(footer);

    QStringList result;
    const auto collectSelected = [&] {
        result.clear();
        for (QListWidgetItem *item : list->selectedItems()) {
            if (item->isHidden()) continue;
            const QString rule = item->data(Qt::UserRole).toString();
            if (!rule.isEmpty() && !result.contains(rule, Qt::CaseInsensitive)) result << rule;
        }
    };
    const auto acceptSelected = [&] {
        collectSelected();
        if (!result.isEmpty()) dialog.accept();
    };

    QObject::connect(search, &QLineEdit::textChanged, &dialog, [list](const QString &text) {
        const QString needle = text.trimmed();
        for (int i = 0; i < list->count(); ++i) {
            QListWidgetItem *item = list->item(i);
            const bool match = needle.isEmpty() || item->text().contains(needle, Qt::CaseInsensitive) ||
                               item->data(Qt::UserRole).toString().contains(needle, Qt::CaseInsensitive) ||
                               item->data(Qt::UserRole + 1).toString().contains(needle, Qt::CaseInsensitive);
            if (!match && item->isSelected()) item->setSelected(false);
            item->setHidden(!match);
        }
    });
    QObject::connect(list, &QListWidget::itemSelectionChanged, &dialog, [list, addButton] {
        bool any = false;
        for (QListWidgetItem *item : list->selectedItems()) {
            if (!item->isHidden()) {
                any = true;
                break;
            }
        }
        addButton->setEnabled(any);
    });
    QObject::connect(addButton, &QPushButton::clicked, &dialog, acceptSelected);
    QObject::connect(list, &QListWidget::itemDoubleClicked, &dialog, [&](QListWidgetItem *item) {
        if (item == nullptr || item->isHidden()) return;
        result = {item->data(Qt::UserRole).toString()};
        if (!result.first().isEmpty()) dialog.accept();
    });
    QObject::connect(cancelButton, &QPushButton::clicked, &dialog, &QDialog::reject);
    QObject::connect(browseButton, &QPushButton::clicked, &dialog, [&] {
#ifdef Q_OS_WIN
        const QString filter = tr("Programs (*.exe);;All files (*)");
#else
        const QString filter = tr("All files (*)");
#endif
        const QStringList files = NativeFileDialog::getOpenFileNames(&dialog, tr("Choose applications"), {}, filter);
        if (files.isEmpty()) return;
        result.clear();
        for (const QString &file : files) {
            QString path = QFileInfo(file).canonicalFilePath();
            if (path.isEmpty()) path = file;
            result << QDir::toNativeSeparators(path);
        }
        dialog.accept();
    });
    // Enter inside the list activates the highlighted row; the search field keeps Enter harmless.
    search->setFocus();
    if (dialog.exec() == QDialog::Accepted) return result;
    return {};
}

void DialogSplitTunnel::addApps(const QStringList &values) {
    for (const QString &raw : values) {
        const QString value = raw.trimmed();
        if (value.isEmpty()) continue;
        bool exists = false;
        for (int i = 0; i < appList->count(); ++i) {
            if (appList->item(i)->data(Qt::UserRole).toString().compare(value, Qt::CaseInsensitive) == 0) {
                exists = true;
                break;
            }
        }
        if (exists) continue;
        auto *item = new QListWidgetItem(appIcon(value), displayName(value), appList);
        item->setData(Qt::UserRole, value);
        item->setToolTip(QDir::toNativeSeparators(value));
    }
    refreshState();
}

void DialogSplitTunnel::removeSelected() {
    const auto selected = appList->selectedItems();
    for (QListWidgetItem *item : selected) delete appList->takeItem(appList->row(item));
    if (!selected.isEmpty()) refreshState();
}

void DialogSplitTunnel::setNotice(const QString &text, bool warning) {
    noticeLabel->setText(text);
    const QString tone = warning ? QStringLiteral("warn") : QStringLiteral("info");
    if (noticeFrame->property("tone").toString() != tone) {
        noticeFrame->setProperty("tone", tone);
        noticeFrame->style()->unpolish(noticeFrame);
        noticeFrame->style()->polish(noticeFrame);
        noticeFrame->update();
    }
}

void DialogSplitTunnel::refreshState() {
    const bool enabled = enabledCheck->isChecked();
    includeFrame->setEnabled(enabled);
    excludeFrame->setEnabled(enabled);
    const bool includeActive = enabled && includeRadio->isChecked();
    const bool excludeActive = enabled && !includeRadio->isChecked();
    const auto markFrame = [](QFrame *frame, bool checked) {
        if (frame->property("checked").toBool() == checked) return;
        frame->setProperty("checked", checked);
        frame->style()->unpolish(frame);
        frame->style()->polish(frame);
        frame->update();
    };
    markFrame(includeFrame, includeActive);
    markFrame(excludeFrame, excludeActive);

    const int count = appList->count();
    countLabel->setText(tr("%1 selected").arg(count));
    dnsCheck->setEnabled(enabled);
    removeButton->setEnabled(!appList->selectedItems().isEmpty());
    emptyBox->setVisible(count == 0);
    appList->setVisible(count > 0);

    const bool tunOn = Configs::dataManager->settingsRepo->spmode_vpn;
    const QString tunSuffix = tunOn ? QString() : QStringLiteral(" ") + tr("Turn on TUN Mode in the connection bar to apply it.");
    const bool hasPaths = !vpnUplinkInterface.isEmpty() || !appNetworkRules.isEmpty();
    if (hasPaths && (!enabled || count > 0)) {
        const auto summary = !enabled
            ? tr("Split is off. Network paths still apply in sing-box TUN mode.")
            : tr("Split and network paths are configured. Check direct app paths before connecting.");
        setNotice(summary + tunSuffix, false);
    } else if (!enabled) {
        setNotice(tr("Off — the active routing profile handles all traffic. Split tunneling works in TUN mode."), false);
    } else if (count == 0) {
        setNotice(tr("Add at least one app to continue."), true);
    } else if (includeActive) {
        setNotice(tr("On — only the listed apps use the VPN; everything else connects directly.") + tunSuffix, false);
    } else {
        setNotice(tr("On — the listed apps connect directly; everything else uses the VPN.") + tunSuffix, false);
    }
    if (saveButton != nullptr) saveButton->setEnabled(!enabled || count > 0);
    if (networkPathsButton != nullptr) {
        const int paths = appNetworkRules.size() + (vpnUplinkInterface.isEmpty() ? 0 : 1);
        networkPathsButton->setText(paths ? tr("Network paths (%1)…").arg(paths) : tr("Network paths…"));
    }
}

void DialogSplitTunnel::editNetworkPaths() {
    QDialog dialog(this);
    dialog.setWindowTitle(tr("Network paths"));
    dialog.setMinimumSize(570, 470);
    auto *layout = new QVBoxLayout(&dialog);
    layout->setContentsMargins(18, 16, 18, 16);
    layout->setSpacing(10);
    auto *description = new QLabel(tr("Automatic follows Windows and does not combine connections. Choose a proxy interface for sing-box or Xray VLESS, or send apps directly over a specific interface. Requires sing-box TUN. DNS follows your existing rules."), &dialog);
    description->setWordWrap(true);
    layout->addWidget(description);

    QStringList interfaces = Configs::NetworkPaths::ActivePhysicalInterfaces();
    auto populateInterfaces = [&](QComboBox *combo, const QString &current, const QString &placeholder) {
        const QSignalBlocker blocker(combo);
        combo->clear();
        combo->addItem(placeholder, QString());
        for (const QString &name : interfaces) combo->addItem(name, name);
        if (!current.isEmpty() && !interfaces.contains(current))
            combo->addItem(tr("Unavailable: %1").arg(current), current);
        combo->setCurrentIndex(qMax(0, combo->findData(current)));
    };
    auto *vpnLabel = new QLabel(tr("Proxy uplink (sing-box / Xray VLESS)"), &dialog);
    layout->addWidget(vpnLabel);
    auto *vpnCombo = new QComboBox(&dialog);
    vpnLabel->setBuddy(vpnCombo);
    populateInterfaces(vpnCombo, vpnUplinkInterface, tr("Automatic (Windows default)"));
    layout->addWidget(vpnCombo);
    auto *appLabel = new QLabel(tr("Apps with a direct physical path"), &dialog);
    layout->addWidget(appLabel);
    auto *list = new QListWidget(&dialog);
    list->setSelectionMode(QAbstractItemView::ExtendedSelection);
    appLabel->setBuddy(list);
    list->setMinimumHeight(190);
    layout->addWidget(list, 1);
    const auto addRule = [&](const Configs::NetworkPaths::AppRule &rule) {
        auto *item = new QListWidgetItem(displayName(rule.app) + QStringLiteral("  →  ") + rule.interfaceName, list);
        item->setData(Qt::UserRole, rule.app);
        item->setData(Qt::UserRole + 1, rule.interfaceName);
    };
    for (const auto &rule : appNetworkRules) addRule(rule);
    auto *appInterface = new QComboBox(&dialog);
    appInterface->setAccessibleName(tr("Select a physical interface"));
    populateInterfaces(appInterface, {}, tr("Select a physical interface"));
    // Refresh only while editing. Never rewrite a rule as a side effect of discovery.
    QTimer refresh;
    connect(&refresh, &QTimer::timeout, &dialog, [&] {
        if (!dialog.isActiveWindow() || vpnCombo->view()->isVisible() || appInterface->view()->isVisible()) return;
        const auto next = Configs::NetworkPaths::ActivePhysicalInterfaces();
        if (interfaces == next) return;
        interfaces = next;
        for (auto *combo : {vpnCombo, appInterface})
            populateInterfaces(combo, combo->currentData().toString(), combo->itemText(0));
    });
    refresh.start(3000);
    layout->addWidget(appInterface);
    connect(list, &QListWidget::itemSelectionChanged, &dialog, [=] {
        const auto selected = list->selectedItems();
        const auto current = selected.size() == 1 ? selected.first()->data(Qt::UserRole + 1).toString() : QString();
        populateInterfaces(appInterface, current, tr("Select a physical interface"));
    });
    connect(appInterface, &QComboBox::currentIndexChanged, &dialog, [=](int index) {
        if (index <= 0) return;
        for (auto *item : list->selectedItems()) {
            item->setData(Qt::UserRole + 1, appInterface->currentData());
            item->setText(displayName(item->data(Qt::UserRole).toString()) + QStringLiteral("  →  ") + appInterface->currentText());
        }
    });
    auto *actions = new QHBoxLayout;
    auto *running = new QPushButton(tr("Add running app"), &dialog);
    auto *installed = new QPushButton(tr("All apps"), &dialog);
    auto *remove = new QPushButton(tr("Remove"), &dialog);
    remove->setEnabled(false);
    connect(list, &QListWidget::itemSelectionChanged, &dialog, [list, remove] {
        remove->setEnabled(!list->selectedItems().isEmpty());
    });
    actions->addWidget(running);
    actions->addWidget(installed);
    actions->addWidget(remove);
    actions->addStretch(1);
    layout->addLayout(actions);
    const auto addAppsToNetwork = [&](const QStringList &apps) {
        const QString iface = appInterface->currentData().toString();
        if (!interfaces.contains(iface)) {
            QMessageBox::warning(&dialog, dialog.windowTitle(), tr("Select a physical interface first."));
            return;
        }
        for (const QString &raw : apps) {
            const QString app = raw.trimmed();
            if (app.isEmpty()) continue;
            QListWidgetItem *existing = nullptr;
            for (int i = 0; i < list->count(); ++i) {
                if (list->item(i)->data(Qt::UserRole).toString().compare(app, Qt::CaseInsensitive) == 0) {
                    existing = list->item(i);
                    break;
                }
            }
            if (!existing) {
                addRule({app, iface});
            } else {
                const auto original = existing->data(Qt::UserRole).toString();
                existing->setData(Qt::UserRole + 1, iface);
                existing->setText(displayName(original) + QStringLiteral("  →  ") + iface);
                list->scrollToItem(existing);
            }
        }
    };
    connect(running, &QPushButton::clicked, &dialog, [&] {
        addAppsToNetwork(ProcessPicker::Pick(&dialog, {ProcessPicker::Match::Name, ProcessPicker::Match::Path}));
    });
    connect(installed, &QPushButton::clicked, &dialog, [&] { addAppsToNetwork(pickInstalledApps(&dialog)); });
    connect(remove, &QPushButton::clicked, &dialog, [=] {
        for (auto *item : list->selectedItems()) delete list->takeItem(list->row(item));
    });
    auto *buttons = new QDialogButtonBox(QDialogButtonBox::Save | QDialogButtonBox::Cancel, &dialog);
    layout->addWidget(buttons);
    connect(buttons, &QDialogButtonBox::rejected, &dialog, &QDialog::reject);
    connect(buttons, &QDialogButtonBox::accepted, &dialog, [&] {
        QList<Configs::NetworkPaths::AppRule> next;
        for (int i = 0; i < list->count(); ++i) {
            const auto *item = list->item(i);
            next.append({item->data(Qt::UserRole).toString(), item->data(Qt::UserRole + 1).toString()});
        }
        QString error;
        if (!Configs::NetworkPaths::ValidateInterfaces(vpnCombo->currentData().toString(), next, error)) {
            QMessageBox::warning(&dialog, dialog.windowTitle(), error);
            return;
        }
        vpnUplinkInterface = vpnCombo->currentData().toString();
        appNetworkRules = next;
        networkPathsEdited = true;
        refreshState();
        dialog.accept();
    });
    dialog.exec();
}

void DialogSplitTunnel::accept() {
    const bool enabled = enabledCheck->isChecked();
    const QStringList apps = currentApps();
    if (enabled && apps.isEmpty()) {
        setNotice(tr("Add at least one app to continue."), true);
        return;
    }
    const QString mode = !enabled ? QStringLiteral("off")
                       : includeRadio->isChecked() ? QStringLiteral("include")
                                                   : QStringLiteral("exclude");
    const auto *currentSettings = Configs::dataManager->settingsRepo.get();
    if ((!vpnUplinkInterface.isEmpty() || !appNetworkRules.isEmpty()) &&
        currentSettings->tun_engine.trimmed().compare(QStringLiteral("zeltun"), Qt::CaseInsensitive) == 0) {
        setNotice(tr("Network paths require the sing-box TUN engine. Change the TUN engine before saving."), true);
        return;
    }
    QString interfaceError;
    if (!Configs::NetworkPaths::ValidateInterfaces(vpnUplinkInterface, appNetworkRules, interfaceError)) {
        setNotice(interfaceError, true);
        return;
    }
    Engine::SettingsService::ApplyResult result;
    const auto error = Engine::SettingsService::Update([&](Configs::SettingsValues &values) {
        values.split_tunnel_mode = mode;
        values.split_tunnel_apps = apps;
        values.split_tunnel_dns = dnsCheck->isChecked();
        values.vpn_uplink_interface = vpnUplinkInterface;
        if (networkPathsEdited) {
            values.app_uplink_rules.clear();
            for (const auto &rule : appNetworkRules)
                values.app_uplink_rules.append(Configs::NetworkPaths::EncodeRule(rule));
        } else {
            values.app_uplink_rules = originalAppNetworkRules;
        }
    }, {.interactive = true}, &result);
    if (error) {
        MessageBoxWarning(windowTitle(), SettingsApplyErrorText(*error));
        return;
    }
    if (result.restartNeeded) {
        if (Engine::EngineHost *engine = Engine::host(); engine != nullptr && engine->connection() != nullptr)
            engine->connection()->applyPendingRestart();
    }
    QDialog::accept();
}
