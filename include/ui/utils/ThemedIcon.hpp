#pragma once

#include <QIcon>

class QColor;

// Tint a Motion Studio mask with the current palette or a supplied semantic color.
QIcon ThemedIcon(const QString &name);
QIcon ThemedIcon(const QString &name, const QColor &color);
