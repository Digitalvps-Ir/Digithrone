#include "include/ui/setting/dialog_split_tunnel.h"

#include <QButtonGroup>
#include <QCheckBox>
#include <QDialogButtonBox>
#include <QDir>
#include <QEvent>
#include <QFileInfo>
#include <QFont>
#include <QFrame>
#include <QHBoxLayout>
#include <QKeySequence>
#include <QLabel>
#include <QListWidget>
#include <QPushButton>
#include <QRadioButton>
#include <QShortcut>
#include <QSizePolicy>
#include <QStyle>
#include <QVBoxLayout>

#include "include/engine/EngineHost.h"
#include "include/engine/connection/ConnectionManager.h"
#include "include/engine/services/SettingsService.h"
#include "include/global/Configs.hpp"
#include "include/ui/setting/ProcessPicker.h"
#include "include/ui/utils/GuiUtils.hpp"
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
    modeTitle->setObjectName(QStringLiteral("splitSectionTitle"));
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
        caption->setObjectName(QStringLiteral("splitOptionCaption"));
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
    appsTitle->setObjectName(QStringLiteral("splitSectionTitle"));
    countLabel = new QLabel(appsCard);
    countLabel->setObjectName(QStringLiteral("splitCount"));
    appsHeader->addWidget(appsTitle);
    appsHeader->addWidget(countLabel);
    appsHeader->addStretch(1);

    addRunningButton = new QPushButton(tr("Add running app"), appsCard);
    addRunningButton->setObjectName(QStringLiteral("splitAddRunning"));
    addBrowseButton = new QPushButton(tr("Browse…"), appsCard);
    addBrowseButton->setObjectName(QStringLiteral("splitAddBrowse"));
    removeButton = new QPushButton(tr("Remove"), appsCard);
    removeButton->setObjectName(QStringLiteral("splitRemove"));
    removeButton->setProperty("pill", true);
    auto *clearButton = new QPushButton(tr("Clear"), appsCard);
    clearButton->setObjectName(QStringLiteral("splitClear"));
    clearButton->setProperty("pill", true);
    for (QPushButton *button : {addRunningButton, addBrowseButton, removeButton, clearButton}) {
        button->setCursor(Qt::PointingHandCursor);
        // Ordinary dialog buttons would otherwise become the dialog's default and pick up the primary fill.
        button->setAutoDefault(false);
        button->setDefault(false);
    }
    appsHeader->addWidget(addRunningButton);
    appsHeader->addWidget(addBrowseButton);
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
    connect(addBrowseButton, &QPushButton::clicked, this, [this] {
#ifdef Q_OS_WIN
        const QString filter = tr("Programs (*.exe);;All files (*)");
#else
        const QString filter = tr("All files (*)");
#endif
        const QStringList files = NativeFileDialog::getOpenFileNames(this, tr("Choose applications"), {}, filter);
        QStringList normalized;
        for (const QString &file : files) {
            QString path = QFileInfo(file).canonicalFilePath();
            if (path.isEmpty()) path = file;
            normalized << QDir::toNativeSeparators(path);
        }
        addApps(normalized);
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
    addApps(settings->split_tunnel_apps);
    enabledCheck->setChecked(mode == QLatin1String("include") || mode == QLatin1String("exclude"));
    refreshState();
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

QIcon DialogSplitTunnel::appIcon(const QString &value) {
    return ProcessIcon::ForPath(looksLikePath(value) ? value : QString());
}

QString DialogSplitTunnel::displayName(const QString &value) {
    if (!looksLikePath(value)) return value;
    const QString name = QFileInfo(value).fileName();
    const QString native = QDir::toNativeSeparators(value);
    return name.isEmpty() ? native : name + QStringLiteral("  —  ") + native;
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
    countLabel->setText(tr("%n app(s)", nullptr, count));
    removeButton->setEnabled(!appList->selectedItems().isEmpty());
    emptyBox->setVisible(count == 0);
    appList->setVisible(count > 0);

    const bool tunOn = Configs::dataManager->settingsRepo->spmode_vpn;
    const QString tunSuffix = tunOn ? QString() : QStringLiteral(" ") + tr("Turn on TUN Mode in the connection bar to apply it.");
    if (!enabled) {
        setNotice(tr("Off — the active routing profile handles all traffic. Split tunneling works in TUN mode."), false);
    } else if (count == 0) {
        setNotice(tr("Add at least one app to continue."), true);
    } else if (includeActive) {
        setNotice(tr("On — only the listed apps use the VPN; everything else connects directly.") + tunSuffix, false);
    } else {
        setNotice(tr("On — the listed apps connect directly; everything else uses the VPN.") + tunSuffix, false);
    }
    if (saveButton != nullptr) saveButton->setEnabled(!enabled || count > 0);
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
    Engine::SettingsService::ApplyResult result;
    const auto error = Engine::SettingsService::Update([&](Configs::SettingsValues &values) {
        values.split_tunnel_mode = mode;
        values.split_tunnel_apps = apps;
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
