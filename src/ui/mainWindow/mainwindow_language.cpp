#include "include/ui/mainwindow.h"

#include <QAction>
#include <QApplication>
#include <QKeySequence>
#include <QMenu>
#include <QToolButton>

#include "include/database/GroupsRepo.h"
#include "include/ui/utils/CommandPalette.h"
#include "include/ui/utils/ConnectionsFilterHeader.h"
#include "include/ui/utils/ConnectionsTreeModel.h"
#include "include/ui/utils/ProfilesTableFilterHeader.h"
#include "include/ui/utils/ProfilesTableModel.h"

// Runs from changeEvent(QEvent::LanguageChange): Qt sends that event to every widget after
// GuiStartup::ReloadTranslator() installs or removes a translator, so the window switches
// languages in place. ui->retranslateUi covers everything declared in mainwindow.ui; the
// steps below refresh text and tooltips the window sets in code.
void MainWindow::retranslateAll() {
    if (ui == nullptr) return;

    // The group tabs show database names. retranslateUi resets tab 0 to the .ui's empty title,
    // so preserve them across the call.
    QStringList groupTabTitles;
    for (int i = 0; i < ui->tabWidget->count(); ++i) groupTabTitles << ui->tabWidget->tabText(i);
    ui->retranslateUi(this);
    // Names set in code are cached by accessibility clients; refresh them
    // alongside the visible text when the language changes.
    ui->data_view->setAccessibleName(tr("Status"));
    ui->profilesTableView->setAccessibleName(tr("Profiles"));
    ui->tabWidget->setAccessibleName(tr("Profile Groups"));
    ui->stats_widget->setAccessibleName(tr("Status and Logs"));
    ui->connections->setAccessibleName(tr("Connections"));
    ui->masterLogBrowser->setAccessibleName(tr("Logs"));
    ui->logSearchEdit->setAccessibleName(tr("Search logs"));
    ui->logSearchCase->setAccessibleName(tr("Match case"));
    ui->logSearchRegex->setAccessibleName(tr("Regular expression"));
    for (int i = 0; i < groupTabTitles.size() && i < ui->tabWidget->count(); ++i)
        ui->tabWidget->setTabText(i, groupTabTitles.at(i));

    // Header, connection strip, status bar and tray status.
    updateHeaderControls();
    last_test_time = 0;
    refresh_status();
    refresh_startstop_button();
    refresh_pin_action();
    refresh_action_states();
    refresh_tray_menu_texts();
    refresh_tray_tooltip();

    // Profile filter button in the group tab corner.
    if (auto *filterButton = ui->tabWidget->findChild<QToolButton *>(QStringLiteral("profilesFilterButton"))) {
        filterButton->setToolTip(QStringLiteral("%1 (%2)").arg(filterButton->isChecked() ? tr("Disable Filter") : tr("Enable Filter"),
                                                    QKeySequence(QKeySequence::Find).toString(QKeySequence::NativeText)));
        filterButton->setAccessibleName(tr("Filter profiles"));
    }

    // Connections, logs and traffic graph corners.
    if (connectionsFilterButton != nullptr)
        connectionsFilterButton->setToolTip(connectionsFilterButton->isChecked() ? tr("Disable Filter") : tr("Enable Filter"));
    if (connectionsFilterButton != nullptr) connectionsFilterButton->setAccessibleName(tr("Filter connections"));
    if (connectionCloseAllButton != nullptr)
        connectionCloseAllButton->setToolTip(tr("Close every connection listed below"));
    if (connectionCloseAllButton != nullptr) connectionCloseAllButton->setAccessibleName(connectionCloseAllButton->toolTip());
    if (graphOptionsButton != nullptr)
        graphOptionsButton->setToolTip(tr("Graph options"));
    if (graphOptionsButton != nullptr) graphOptionsButton->setAccessibleName(graphOptionsButton->toolTip());
    syncConnectionExpandButton();
    if (logFilterButton != nullptr)
        logFilterButton->setToolTip(logFilterButton->isChecked() ? tr("Disable Filter") : tr("Enable Filter"));
    if (logFilterButton != nullptr) logFilterButton->setAccessibleName(tr("Filter logs"));
    if (logJumpLatestButton != nullptr)
        logJumpLatestButton->setToolTip(tr("Scroll to the newest logs and keep following them."));
    if (logJumpLatestButton != nullptr) logJumpLatestButton->setAccessibleName(tr("Jump to latest logs"));
    updateLogStatus();

    // Command palette (the popup caches its labels and sections: rebuild it on next open).
    if (commandPaletteAction != nullptr) commandPaletteAction->setText(tr("Search Settings"));
    if (commandPalette) {
        commandPalette->close();
        commandPalette->deleteLater();
        commandPalette = nullptr;
    }

    // Traffic graph action and row captions.
    if (m_trafficStatsChartAction != nullptr) m_trafficStatsChartAction->setText(tr("Open Traffic Statistics"));
    set_traffic_lines(m_trafficLines);
    refresh_traffic_graph_settings();

    // Group tab tooltips, filter placeholders and model headers are built from tr() when queried.
    for (const int gid : Configs::dataManager->groupsRepo->GetGroupsTabOrder()) updateTabToolTip(gid);
    if (connectionFilterHeader != nullptr) connectionFilterHeader->retranslateUi();
    if (auto *profileHeader = dynamic_cast<ProfilesTableFilterHeader *>(ui->profilesTableView->horizontalHeader()))
        profileHeader->retranslateUi();
    if (profilesTableModel != nullptr)
        profilesTableModel->headerDataChanged(Qt::Horizontal, 0, ProfilesTableModel::ColumnCount - 1);
    if (connectionsModel != nullptr)
        connectionsModel->headerDataChanged(Qt::Horizontal, 0, ConnectionsTreeModel::ColumnCount - 1);
    ui->profilesTableView->viewport()->update();
    ui->connections->viewport()->update();
    UpdateDataView(true);

    applyTopBarMetrics();
}

// Routing and tray menu entries that are created with tr() in code rather than in mainwindow.ui.
void MainWindow::refresh_tray_menu_texts() {
    if (routingExitMenu != nullptr)
        routingExitMenu->setTitle(QCoreApplication::translate("DialogManageRoutes", "Exit through"));
    if (routingDownloadMenu != nullptr)
        routingDownloadMenu->setTitle(tr("Download routing profile"));
    if (routingChooseHeading != nullptr)
        routingChooseHeading->setText(tr("Choose profile:"));
    if (routingMoreMenu != nullptr)
        routingMoreMenu->setTitle(tr("More"));
    for (QAction *action : routingDownloadCountryActions) {
        if (action == nullptr || !action->isEnabled()) continue;
        const QString country = action->property("routeCountry").toString();
        if (country == QLatin1String("China")) action->setText(tr("China"));
        else if (country == QLatin1String("Iran")) action->setText(tr("Iran"));
        else if (country == QLatin1String("Russia")) action->setText(tr("Russia"));
    }
    if (trayOtpCodesAction != nullptr) trayOtpCodesAction->setText(tr("OTP codes"));
    if (trayProgramMenu != nullptr) trayProgramMenu->setTitle(tr("Program"));
    if (trayRestartMenu != nullptr) trayRestartMenu->setTitle(tr("Restart"));
    refreshTrayMenu();
}
