#include "include/sys/windows/WindowChrome.h"

#include <windows.h>
#include <dwmapi.h>

void Windows_ApplyWindowChrome(WId windowId, const QColor &background, const QColor &foreground) {
    const auto hwnd = reinterpret_cast<HWND>(windowId);
    if (hwnd == nullptr) return;

    // Windows 11 supports per-window caption colours. Older builds simply ignore these attributes.
    const COLORREF caption = RGB(background.red(), background.green(), background.blue());
    const COLORREF text = RGB(foreground.red(), foreground.green(), foreground.blue());
    const BOOL dark = background.lightness() < 128;
    constexpr DWORD captionColor = 35; // DWMWA_CAPTION_COLOR
    constexpr DWORD textColor = 36;    // DWMWA_TEXT_COLOR
    constexpr DWORD darkMode = 20;     // DWMWA_USE_IMMERSIVE_DARK_MODE
    DwmSetWindowAttribute(hwnd, darkMode, &dark, sizeof(dark));
    DwmSetWindowAttribute(hwnd, captionColor, &caption, sizeof(caption));
    DwmSetWindowAttribute(hwnd, textColor, &text, sizeof(text));
}
