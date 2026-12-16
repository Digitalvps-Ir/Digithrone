#include "include/ui/mainwindow.h"

#include "include/ui/utils/ThemedIcon.hpp"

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
}
