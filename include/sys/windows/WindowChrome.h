#pragma once

#include <QColor>
#include <QWidget>

// Matches the native Windows caption to the selected DigiThrone surface.
void Windows_ApplyWindowChrome(WId windowId, const QColor &background, const QColor &foreground);
