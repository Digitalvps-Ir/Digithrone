# DigiThrone 2.1.6

WireGuard profiles now show the recognizable WireGuard symbol in the compact
protocol column. The icon is bundled locally and does not change profile data,
connection modes, ports, or row height. Its source and attribution are recorded
in `res/branding/WIREGUARD_ICON.md`.

On Windows, turning off DigiThrone's System Proxy now restores the proxy flags
and server that were present before DigiThrone took over. If a user or another
application changes the proxy afterward, DigiThrone leaves that new setting
untouched, including on a later profile restart. An isolated Windows test
covers a previous manual proxy, an empty proxy, and a later external change.

This restoration covers normal mode changes and shutdown. It does not claim to
restore the proxy after an abrupt process termination; that case requires a
separate recovery mechanism.

Silent uninstall now keeps profiles and settings by default. An interactive
uninstall still offers an explicit choice to remove them. Windows CI verifies
that a silent uninstall preserves a profile-data marker.

The disposable Windows runner exercises Core Only, TUN startup and teardown,
proxy/direct/block routing changes, and per-application include/exclude split
tunneling on both the sing-box and Zeltun TUN engines with a local SOCKS
fixture. These tests do not establish that every
remote server, physical LAN, or WireGuard peer is reachable.
