#include "include/ui/mainwindow.h"

#include "include/database/SettingsRepo.h"
#include "include/engine/services/SettingsService.h"
#include "include/global/Configs.hpp"
#include "include/ui/setting/ThemeManager.hpp"
#include "include/ui/utils/GuiUtils.hpp"
#include "include/ui/utils/ThemedIcon.hpp"

#include <QEvent>
#include <QLabel>
#include <QLocale>
#include <QPalette>
#include <QToolButton>

namespace {
    // Three-dot menu badge positioned as a child label so LTR and RTL keep identical spacing
    // from the button border and from the label text.
    class NavMenuBadge : public QLabel {
    public:
        explicit NavMenuBadge(QToolButton *button) : QLabel(button), m_button(button) {
            setObjectName(QStringLiteral("navMenuBadge"));
            setAttribute(Qt::WA_TransparentForMouseEvents);
            setFixedSize(16, 16);
            setAlignment(Qt::AlignCenter);
            m_button->installEventFilter(this);
            refresh();
        }

    protected:
        bool eventFilter(QObject *watched, QEvent *event) override {
            if (watched == m_button) {
                switch (event->type()) {
                    case QEvent::Resize:
                    case QEvent::Show:
                    case QEvent::StyleChange:
                    case QEvent::PaletteChange:
                    case QEvent::LayoutDirectionChange:
                        refresh();
                        break;
                    default:
                        break;
                }
            }
            return QLabel::eventFilter(watched, event);
        }

    private:
        void refresh() {
            QColor tint = m_button->palette().color(QPalette::Active, QPalette::ButtonText);
            tint.setAlphaF(0.72);
            setPixmap(ThemedIcon(QStringLiteral("menu-dots"), tint).pixmap(QSize(14, 14), devicePixelRatioF()));
            const bool rtl = m_button->layoutDirection() == Qt::RightToLeft;
            move(rtl ? 9 : m_button->width() - 9 - width(), (m_button->height() - height()) / 2);
            raise();
        }

        QToolButton *m_button;
    };

    bool effectivePersian() {
        const int language = Configs::dataManager->settingsRepo->language;
        if (language == 3) return true; // fa_IR
        if (language == 1) return false; // English
        return QLocale().name().startsWith(QStringLiteral("fa"));
    }
}

void MainWindow::setupThemedIcons() {
    ui->toolButton_program->setIcon(ThemedIcon(QStringLiteral("menu")));
    ui->toolButton_preferences->setIcon(ThemedIcon(QStringLiteral("settings")));
    ui->toolButton_testing->setIcon(ThemedIcon(QStringLiteral("folder")));
    ui->toolButton_routing->setIcon(ThemedIcon(QStringLiteral("route")));
    ui->toolButton_tools->setIcon(ThemedIcon(QStringLiteral("terminal")));
    ui->checkBox_SystemProxy->setIcon(ThemedIcon(QStringLiteral("switch")));
    ui->checkBox_VPN->setIcon(ThemedIcon(QStringLiteral("network")));
    ui->stats_widget->setTabIcon(0, ThemedIcon(QStringLiteral("terminal")));
    ui->stats_widget->setTabIcon(1, ThemedIcon(QStringLiteral("network")));
    ui->stats_widget->setTabIcon(2, ThemedIcon(QStringLiteral("route")));
    ui->stats_widget->setTabIcon(3, ThemedIcon(QStringLiteral("server")));
    setupHeaderControls();
}

void MainWindow::setupHeaderControls() {
    const bool rtl = layoutDirection() == Qt::RightToLeft;
    for (QToolButton *button : {ui->toolButton_program, ui->toolButton_preferences, ui->toolButton_testing,
                                ui->toolButton_routing, ui->toolButton_tools}) {
        button->setProperty("rtl", rtl);
        if (button->findChild<QLabel *>(QStringLiteral("navMenuBadge")) == nullptr) new NavMenuBadge(button);
    }
    ui->toolButton_theme->setCursor(Qt::PointingHandCursor);
    ui->toolButton_language->setCursor(Qt::PointingHandCursor);
    connect(ui->toolButton_theme, &QToolButton::clicked, this, &MainWindow::toggleThemeMode);
    connect(ui->toolButton_language, &QToolButton::clicked, this, &MainWindow::toggleLanguage);
    updateHeaderControls();
}

void MainWindow::updateHeaderControls() {
    const bool light = themeManager()->current_theme.compare(QStringLiteral("DigiThrone Light"), Qt::CaseInsensitive) == 0;
    ui->toolButton_theme->setIcon(ThemedIcon(light ? QStringLiteral("moon") : QStringLiteral("sun")));
    ui->toolButton_theme->setToolTip(light ? tr("Switch to dark mode") : tr("Switch to light mode"));
    ui->toolButton_theme->setAccessibleName(ui->toolButton_theme->toolTip());

    const bool persian = effectivePersian();
    ui->toolButton_language->setText(persian ? QStringLiteral("EN") : QStringLiteral("فا"));
    ui->toolButton_language->setToolTip(persian ? tr("Switch to English") : tr("Switch to Persian"));
    ui->toolButton_language->setAccessibleName(ui->toolButton_language->toolTip());
}

void MainWindow::toggleThemeMode() {
    const bool light = themeManager()->current_theme.compare(QStringLiteral("DigiThrone Light"), Qt::CaseInsensitive) == 0;
    const QString next = light ? QStringLiteral("DigiThrone") : QStringLiteral("DigiThrone Light");
    Configs::dataManager->settingsRepo->theme = next;
    Configs::dataManager->settingsRepo->Save();
    themeManager()->ApplyTheme(next);
}

void MainWindow::toggleLanguage() {
    // 1: English, 3: Persian (fa_IR). The setting commits through SettingsService, whose
    // settingsChanged -> applySettingsUi(UiLanguage) reloads the translator in place:
    // Qt sends LanguageChange to every widget and retranslateAll() refreshes the window.
    const int next = effectivePersian() ? 1 : 3;
    if (const auto error = Engine::SettingsService::Update([next](Configs::SettingsValues &values) { values.language = next; }, {}, nullptr)) {
        MessageBoxWarning(tr("Language"), SettingsApplyErrorText(*error));
    }
}
