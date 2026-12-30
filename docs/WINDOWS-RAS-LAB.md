# Windows VPN lab

This branch adds an opt-in session manager for Windows x64. Stable 2.3.0 does not include it. Keep it out of public builds pending the acceptance work in [issue 27](https://github.com/Digitalvps-Ir/Digithrone/issues/27).

## Using the lab

Use a disposable local Windows session with an independent recovery path. A Windows VPN can replace the system default route and DNS and interrupt remote access. In the feature/windows-ras CI preview, open **Program → Add PPTP / L2TP profile…** or **Tools → Windows VPN · PPTP / L2TP (Lab) → + Add profile**. For a local lab build set DIGITHRONE_RAS_LAB=1 for that process. Choose L2TP/IPsec with a PSK, L2TP/IPsec with an installed machine certificate, or legacy PPTP. Supply a unique profile name, hostname or IP, username and password. The gateway checkbox controls the Windows IPv4 default route on connection. Save creates a personal Windows RAS entry with Windows-managed credentials, independent of the app database. It does not dial. Windows settings remains available for editing or removing saved entries. Choose an entry and confirm for this session only. Stop it in the same dialog before starting a core profile. Closing the dialog keeps the session alive. Quitting the app requests disconnect.

Only personal phonebook entries explicitly set to PPTP or L2TP are eligible. Automatic fallback, all-user profiles, PAP, SPAP and automatic Windows logon credentials are excluded. Use a lab account with saved MS-CHAP v2 credentials. EAP prompts and interactive MFA are outside this test. Windows manages the L2TP/IPsec certificate or pre-shared key. The app rejects a disabled IPsec policy. PPTP is obsolete and insecure. Avoid sensitive traffic.

## Isolation and recovery

- Windows controls the VPN interface, DNS and routes. DigiThrone split rules, per-app selection and proxy chaining do not apply to this session.
- Stop TUN, core profiles, Kill Switch and System Proxy first. A shared file lease covers engine starts and running profiles within the same Windows account. An exclusive lease covers RAS dialing, operation and teardown. Older binaries and other user accounts do not honor the lease.
- The manager reads the saved password handle through [RasGetEntryDialParamsW](https://learn.microsoft.com/windows/win32/api/ras/nf-ras-rasgetentrydialparamsw). It never stores the password or PSK in the profile database. It rechecks the phonebook GUID and strategy before dialing, disables reconnect for that call and releases only the handle returned by [RasDialW](https://learn.microsoft.com/windows/win32/api/ras/nf-ras-rasdialw).
- A route, DNS and metric comparison waits for Windows cleanup. If the baseline differs, inspect Windows VPN and adapter state. The manager does not write old DNS or routes back over a DHCP change. After forced exit a pending marker blocks new core connections while RAS is still active. Disconnect the leftover session through Windows. Never assume ownership of an existing connection.
- The guard checks common active tunnel adapters and LAN manual proxy/PAC configuration. It cannot guarantee detection of every third-party filter, per-connectoid proxy, network compartment or concurrent external change.

## Reproduction

Build the Windows smoke binaries using the MSVC commands in the preview workflow. Run `ras_smoke.exe` to check read-only discovery and leases. Run `ras_lifecycle.exe` for disposable phonebooks and simulated transport outcomes. On an idle isolated client with no VPN server listening on localhost, `ras_lifecycle.exe --loopback` invokes Windows RAS against 127.0.0.1 with test-only credentials. It tests failure and cleanup only. Never use a saved personal profile for automated tests.

Release acceptance still requires successful controlled server authentication, traffic, wrong credentials, delayed disconnect, process termination, reconnect, physical network handover, sleep/resume and route/DNS restoration on Windows 10 and 11. Verify the two directions of exclusion with real TUN, system proxy, Kill Switch and a concurrent app instance. Test both certificate and PSK modes before advertising compatibility.

## Test evidence for preview 161

[Windows runner 52838875750](https://github.com/Digitalvps-Ir/Digithrone/actions/runs/52838875750) built commit 7edbf2c. With an external process holding the exclusive lease, the API refused profile startup and TUN stayed off. After release, core-only and split traffic, sing-box TUN, Zeltun, port migration, rollback on a failed configuration, MASQUE, IKEv2 and OpenVPN passed on the disposable runner.

The Windows 11 client opened the isolated preview dialog, refreshed the per-user entries and quit without dialing a personal profile. Separate native checks exercised a temporary phonebook, simulated transport outcomes, and real failed localhost dials with cleanup. The preview copy did not receive permission to run elevated on this machine.

A Windows 10 Pro 19045 guest with UAC and a standard user ran a harness compiled from the same NativeVpn.cpp. The host-side lab had only a private TAP interface and loopback. A SoftEther L2TP/IPsec PSK peer and a PPTP peer with MPPE-128 each accepted two sessions. Each session passed these checks:

1. Obtain a connected RAS handle, then refuse both a core lease and a second dial.
2. Query the projected PPP IPv4 address. Bind an ICMP echo to that address and verify the expected peer address and echoed bytes inside the private subnet.
3. Disconnect the owned handle, compare the route, DNS and metric snapshot, and reacquire the core lease.

The SoftEther administrative login counter remained zero despite the two successful PPP echo round trips. The test uses the client-side data path as its evidence. Both entries used Windows split routing. This does not certify public Internet egress, DNS leak prevention, full-tunnel routes, a certificate-based peer or interactions with a separately installed legacy client.

Both guest protocols rejected deliberately incorrect credentials and released the lease. PPTP reported 691. L2TP surfaced an invalidated RAS handle (6) and an immediate retry with correct credentials also failed. The cause of that retry remains unresolved. In fresh connected runs, forced termination left a live Windows VPN in both cases. A new process refused its core lease until the test fixture disconnected the orphan through Windows, then accepted it. No automatic hang-up of an unowned session is attempted.
