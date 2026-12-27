#pragma once

#include <QString>

// Per-platform. Both return what failed (empty on success) and may be called from any thread.

// windowsFormat is the Proxy Format setting, e.g. "{ip}:{port}" or "socks={ip}:{port}"; other platforms ignore it.
QString SystemProxy_Apply(const QString &host, int port, const QString &windowsFormat);

// Restores the previous proxy flags and server only where this process still owns the setting.
// Changes made by another app or the user after Apply are left untouched.
QString SystemProxy_Clear();

// Restores only settings still matching a DigiThrone proxy left by a dead process.
// Must run once at GUI startup before the proxy is applied again.
QString SystemProxy_Recover();
