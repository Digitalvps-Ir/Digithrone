# Trusted-network automation: Windows design and activation gate

This document defines the Windows connection policy; it does not activate it.
The currently installed separate network manager is an observer. Its saved policy
is `observe`, its scheduled task is disabled, and a manual pause is set. Its
fixture tests cover route and network identity decisions without switching a
network or controlling DigiThrone.

## Decision inputs

1. Ask Windows for the selected IPv4 source address, interface and route to
   two independent public destinations using `Find-NetRoute`. Accept a
   physical default path only when both answers agree. A VPN/TUN adapter,
   more-specific route, differing gateways or missing source is `unknown`.
2. Read the Wi-Fi SSID from the connection profile for that **same adapter**.
   For Ethernet, use the gateway neighbor's MAC plus the network adapter ID.
   An IP such as `192.168.0.1` alone never proves that the router is trusted.
   A changed or unavailable MAC is `unknown`, not an automatic enrollment.
3. Match only a saved, explicitly enabled rule. Evaluate a manual pause before
   every other rule. Unknown networks and ambiguous route changes hold the
   current DigiThrone state.

Windows documents the selected route/source pair in
[`Find-NetRoute`](https://learn.microsoft.com/en-us/powershell/module/nettcpip/find-netroute)
and the adapter-bound SSID in
[`GetConnectedSsid`](https://learn.microsoft.com/en-us/uwp/api/windows.networking.connectivity.wlanconnectionprofiledetails.getconnectedssid).

## Controller contract before activation

The controller needs one authenticated loopback control channel into the
**existing** DigiThrone instance. A second headless process or a private copy
of a previous Throne installation is not an acceptable substitute. At present,
the desktop remote API defaults to disabled and the installer does not ship
`thronectl`; these prerequisites are not silently changed on the workstation.

The API status now returns `run_revision` as an exact decimal string. A control
request may include that value as `if_run_revision` in the JSON body of
`PUT /v1/connection`, `DELETE /v1/connection`, or `PUT /v1/modes`. The server
returns `409 stale_run` before changing anything when another start or stop
advanced the revision. An automation client must also verify the desktop
process ID and creation time, because the revision restarts with a new process.
The same requests accept `if_tun` and `if_system_proxy` booleans and return
`409 stale_mode` when the saved modes no longer match the earlier status.
This guard is a prerequisite for the controller, not an activation of it.

An automation start must record the DigiThrone instance ID, selected profile,
saved System Proxy/TUN state and a controller generation. A later stop may act
only when that same generation still owns the run. A manual profile change,
manual mode change, DigiThrone restart, missing API, route ambiguity or
controller crash revokes ownership. Never stop or reconfigure a manually
started connection. A failed start must restore the prior settings, avoid
repeated retries, and present an actionable error in the manager.

| Windows path | Proposed decision | Runtime write before opt-in |
| --- | --- | --- |
| Known trusted router on its selected Wi-Fi or Ethernet interface | Keep direct; stop only an automation-owned run after a stable transition | None |
| Known external Wi-Fi | Start the selected DigiThrone profile after a stable transition | None |
| Unknown Wi-Fi, Ethernet, VPN route or ambiguous path | Hold state and request classification | None |
| Manual pause or manual DigiThrone change | Hold; discard automation ownership | None |

The manager must show the route, interface, rule, proposed action, ownership
and rollback result in a dry-run view. Activation requires an explicit switch
with the current profile and rollback settings visible. Test Wi-Fi to Ethernet,
Ethernet to Wi-Fi, VPN route, repeated event, gateway-MAC change, API failure,
manual override and controller restart on a disposable Windows VM before any
live switch. The owner's remote workstation requires separate approval for a
live TUN, proxy, Wi-Fi or Ethernet transition.
