# Windows VPN lab

DigiThrone 2.4.1 includes an experimental Windows VPN manager. Its connections are outside stable support pending [issue 27](https://github.com/Digitalvps-Ir/Digithrone/issues/27). No native VPN is started automatically.

## Using the lab

Use a disposable local Windows session with an independent recovery path. A Windows VPN can replace the system default route and DNS and interrupt remote access. Open **Program → Add PPTP / L2TP profile…** or **Tools → Windows VPN · PPTP / L2TP (Lab) → + Add profile**. Choose L2TP/IPsec with a PSK, L2TP/IPsec with an installed machine certificate, or legacy PPTP. Supply a unique profile name, hostname or IP, username and password. The gateway checkbox controls the Windows IPv4 default route on connection. Save creates a personal Windows RAS entry with Windows-managed credentials, independent of the app database. It does not dial. Windows settings remains available for editing or removing saved entries. Choose an entry and confirm for this session only. Stop it in the same dialog before starting a core profile. Closing the dialog keeps the session alive. Quitting the app requests disconnect.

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

## 2026-12-31 Windows 10 guest validation

Tested the native connection implementation at d9357b6a. The Windows 10 Pro 19045 guest ran the C++ backend probe as a standard user with UAC enabled. The harness used the same createProfile, dial, poll, disconnect, lease and recovery code as DigiThrone. An administrator process inside the disposable VM controlled adapters and power states. No host phonebook or production VPN profiles were used. This is a backend integration test, not GUI automation.

The Linux network namespace had loopback and private TAP interfaces only, with no route to the public Internet. The peers were SoftEther L2TP/IPsec with a PSK and pptpd with MPPE-128. The probe checked the projected PPP IPv4 address, bound ICMP to it, and checked the response source and payload. It checked mutual exclusion with core startup and another dial. Successful cleanup required idle state, no RAS session, a matching route, metric and DNS snapshot, and a new core lease.

| Scenario | PPTP | L2TP/IPsec |
| --- | --- | --- |
| Wrong password followed by correct credentials on the same entry | 691, immediate retry passed | 691, immediate retry passed |
| Temporary IPv4 address change and return | Session ended, clean recovery and fresh connection passed | Same session passed PPP echo after return |
| Switch between two Ethernet adapters and back | Session ended, clean recovery and fresh connection passed | Same session passed PPP echo after return |
| Guest ACPI S3 sleep and wake | Session ended, clean recovery and fresh connection passed | Session ended, clean recovery and fresh connection passed |

The credential retry used a new probe process and the existing phonebook entry. Windows received updated credentials through RasSetCredentialsW. The failed entry was not recreated. Windows RAS originally reported an invalid handle or a generic failure on polling. The callback now preserves the first error for its own dial generation. Tests cover late notifications from a prior attempt.

During adapter failover the guest selected the second subnet and completed a TCP connection to the lab peer there. After the first interface returned Windows selected the first subnet. The TCP check proves alternate underlay reachability. It does not prove uninterrupted VPN payload delivery during the transition. The fresh connections following the events were explicit test actions, not automatic reconnects.

With the basic display driver, Windows rejected standby. Those attempts were excluded. In a separate attempt a power-off and boot did not prove S4 recovery. With the signed VirtIO GPU DOD driver Windows offered S3. For each protocol QMP observed suspended, issued system_wakeup after eight seconds and observed running. The Windows standby call returned true in the original guest process. Both sessions ended with an invalidated handle. The UI now explains that the Windows session ended and suggests checking the network before reconnecting.

[Windows CI run 165](https://github.com/Digitalvps-Ir/Digithrone/actions/runs/52867994383) passed independently, including 8 simulated lifecycle scenarios per protocol, missing credentials, disposable entry creation, upgrade deferral and TUN exclusion. These results do not cover Windows 11 physical sleep, real wireless roaming, a permanently changed default network, Modern Standby, hibernation, third-party providers, machine certificate authentication or full-tunnel public egress.

## DigiThrone 3.0.1 Windows 10 guest validation

A fresh probe compiled the native RAS source at `c4d2e1ad4ae07900ad8448867391bfafa88102d4` into a test executable. This exercised the native code in Windows 10 Pro 19045 against isolated pptpd and SoftEther peers. The test ran as a standard guest user. It did not dial a personal profile. It did not automate the Pulse window. No physical adapters were toggled.

* Both protocols returned Windows error 691 on the deliberate invalid login. Updating the saved test credentials and dialing the same entry succeeded. The probe required a valid PPP interface, a source-bound echo, exclusion of a concurrent engine claim and an overlapping dial, then successful cleanup.
* For each protocol the guest disabled its primary virtual adapter, selected the other subnet, and completed a TCP connection to the peer over that subnet. The network review state held the lease and recorded zero unrequested redials. The initial adapter was re-enabled and Windows selected the original path again. This checks underlay change handling. It does not demonstrate continuous VPN traffic during the handover.
* One immediate L2TP/IPsec reconnection after returning to the first adapter timed out. Subsequent dials and source-bound echo passed. A fresh run with an extra 20-second pause after the first adapter returned passed the L2TP/IPsec dial, PPP echo and cleanup. One pass does not establish a universal timeout. Rapid redial remains a limitation. A failed attempt must not be counted as a working connection.
* Two low-memory guest runs reported that standby was unavailable. The suspend API calls returned false, so the successful pings in that run are excluded from sleep evidence. An earlier interrupted test was also excluded.
* A separate run with 800 MiB guest RAM and a working VirtIO display driver advertised S3. For PPTP and L2TP/IPsec separately the guest accepted standby and QMP confirmed suspended, then running after wake. Each session returned to idle with zero automatic redials. Cleanup succeeded and a fresh connection passed the PPP echo for each protocol. These results establish recovery by reconnecting. Neither session persisted through sleep. They do not establish hardware sleep behavior or uninterrupted remote access.

The release uses the same native implementation behind the Windows VPN panel. The probe exercised the retry-enabled native call, while the Pulse panel uses a user-initiated dial without automatic redial. Physical handover, third-party provider compatibility and hardware power management remain device-specific tests.

## DigiThrone 3.0.2 Windows 10 sleep and recovery

On Windows 10 Pro, the Pulse VPN manager called the packaged native RAS library with a temporary standard-user profile on a private, isolated network. The test explicitly selected one reconnect on wake. For each protocol it required a connected session and an ICMP reply from the private VPN peer before standby. QEMU observed the guest in S3, waited eight seconds and confirmed it was running after wake. Windows returned success from standby. The harness called the manager's suspend and resume methods directly, so the desktop window's power notification delivery was outside this test.

| Protocol | After S3 | Stable network wait | Result |
| --- | --- | --- | --- |
| L2TP/IPsec | Old handle invalid | 20 seconds | One redial, connected, PPP peer replied, stop released the session |
| PPTP | Old handle invalid | 6 seconds | One redial, connected, PPP peer replied, stop released the session |

This option defaults to off. The observed reconnects created new sessions. Applications may lose open connections. A different network needs review. These checks do not establish continuous Internet service, physical laptop sleep, Modern Standby or interoperability with commercial providers.
