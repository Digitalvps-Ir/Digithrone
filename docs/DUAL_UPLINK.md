# Physical network paths on Windows

## Pulse 3.0.2

With Pulse disconnected, open the cable icon in the header or the split settings. The top selector chooses the **proxy uplink**. Leave it on Automatic for WireGuard or other VPN endpoints. A row in the app list chooses a **direct** path for that application, bypassing the proxy. Apps without an override follow the ordinary split and routing policy.

1. Add a running process by executable name for all its installed copies, or browse to a specific local EXE to restrict the match to that path. Include child processes that make their own network connections. A full path may need updating after an application upgrade.
2. For example, select Wi-Fi for Discord.exe and Ethernet for a game. Choose a backup only if using that other network is acceptable. Clear a row's checkbox to pause it without deleting the selection. Pulse rejects conflicting name and path rules.
3. Save, then connect in sing-box TUN mode. In an active session with path rules, the cable icon shows configured paths and backup selection. It is not a packet counter. Existing TCP sessions may need reopening.
4. By default, if an adapter is lost, Pulse warns without tearing down the entire TUN session. Reconnect to evaluate the adapters again. A primary with an address and gateway but a failed Internet connection still counts as available. The direct HTTPS test is optional and has no effect on selection.

Pulse remembers a Windows adapter ID, not a specific wireless network. Using the same adapter on a different SSID can use a different Internet provider. Existing alias-only rules adopt adapter IDs when saved. Use the refresh icon after a network change. A replacement adapter with the same name must be explicitly selected. Pulse matches IPv4 and IPv6 independently. A link-local IPv6 router can supply the gateway for a usable IPv6 address. Presence in the list does not prove Internet reachability. DNS, traffic outside TUN and applications using an explicit proxy may follow different paths.

For a repeatable Windows configuration test, run `python ../script/ci/e2e/windows_pulse_dual.py "Ethernet" "Wi-Fi"` from the built `pulse` directory with two active adapter names. This uses synthetic SOCKS and VLESS profiles, tests executable name and full-path matches and swaps the two interfaces. It never opens a TUN or confirms live packet delivery.

### Optional live switching

The checkbox under the executable list is off by default. With at least one enabled app backup, Pulse compares the complete saved plan against available adapters every four seconds. An incomplete plan triggers no switch. Three identical changes trigger reconnection of the same TUN profile. The old engine must exit before a new one can start. Primary return uses the same checks, with a 60-second cooldown after reconnection. A changed plan between checks cancels the switch or attempts recovery. A failed HTTPS check permits one rollback to the original adapter IDs if still available.

All apps may lose their current connections. Windows can send traffic outside the tunnel during reconnection. Do not enable this on a remote-only machine. Switching is disabled with Kill Switch, for non-TUN sessions and when Windows VPN or an external WireGuard tunnel owns the connection. This is adapter failover, not an ISP health monitor. A status check after resume does not automatically redial a stopped VPN.

### DNS on IPv4-only networks

Open Advanced settings and choose the DNS address family while disconnected. Reconnect to apply it. The choice affects generated engine sessions. Pulse leaves Windows adapter bindings and stored route profiles alone.

* **Automatic** considers addresses and gateways on active Ethernet and Wi-Fi adapters at connection time. With only IPv4 available, the direct resolver uses IPv4. Resolution of the outbound host follows the selected uplink. An ordinary proxy with IPv6 disabled on TUN also filters AAAA answers in the managed remote resolver. This last filter is skipped for WireGuard, OpenVPN, IKEv2, MASQUE and custom profiles.
* **IPv4 only** is useful when a network advertises an IPv6 gateway but cannot deliver IPv6 traffic. It limits the managed resolvers and outbound domain resolution even on a dual-stack network. An IPv6-only service can become unavailable.
* **Manual** keeps the existing profile behavior. Automatic mode also defers to explicit domain strategies. A custom DNS object takes precedence in all modes.

Automatic selection does not measure ISP health. It cannot change literal destinations, DNS inside applications, or Windows VPN behavior. A virtual VPN default route alone does not establish physical IPv6 connectivity.

### Validation for 3.0.2

* On an isolated Windows 10 guest with two IPv4 gateways, a test DNS server returned both A and AAAA records. An explicit request for A succeeded through both the core listener and TUN. In automatic and IPv4-only modes, requests for AAAA returned NOERROR with zero answers and no matching query at the direct peer. Manual mode forwarded both request types. Each mode also passed an HTTP payload through the test proxy.
* In Windows Sandbox with no eligible physical gateway, automatic mode kept the profile policy. With DNS over TCP via a local SOCKS test peer, the IPv4-only policy returned IPv4 answers and empty AAAA responses. The stricter assertion of zero upstream AAAA traffic failed on an immediate first A lookup on the local listener. A separate AAAA query for that A lookup's name was observed over IPv4. Its origin is unresolved. Repeated requests and a separate run after a 5-second wait with TUN queried first passed. This setting controls address selection and client-facing answers. It is not a firewall or a guarantee against every auxiliary DNS lookup.
* In a separate dual-stack run the guest reached an isolated IPv6 TCP endpoint through each adapter and the peer observed both expected source addresses. Two test processes reached distinct IPv4 interfaces, switched to the configured backup after one adapter went down and returned to their original paths when it came back. The availability check used a local HTTP peer in place of the public HTTPS target. No Internet was connected to either virtual adapter. This run preceded the final Raw DNS ordering fix.

* The final build's session logic was tested on two IPv4-only virtual links with the same two processes. One handover attempt reached the backup from both apps but failed before confirming the proxy payload. A repeat checked the primary paths, backup, automatic return and proxy payload at all three stages. The test covered new requests, not uninterrupted streams. Switching remains opt-in and can disrupt active connections.

### Validation for 3.0.1

* Windows generated two native TUN profiles for each of two opposite assignments. The tests checked process discovery, the outbound interface and name versus path matching. A separate configuration dump included IPv4 and IPv6 static DNS, NTP through the proxy, port, network, process name and process path rules in both profiles.
* On a Windows 11 machine with two gateways, direct IPv4 HTTPS returned 204 on each physical adapter separately and concurrently. A second destination saw different public IPv4 addresses. No addresses or profile data are included here. This does not establish independent providers or prove live TUN failover.
* Bound TCP and UDP on IPv6 loopback passed. Public IPv6 egress and IPv6-only hardware remain unverified.
* Windows Sandbox passed three rounds each of Local, System Proxy and TUN with a local test peer, listener and mode checks, and clean shutdown. Automated recovery tests used simulated adapter changes. They covered transient loss, cooldown, rollback, adapter replacement, VPN exclusion and Kill Switch. A physical two-provider handover and hardware suspend are still pending.

## Classic client

DigiThrone can bind a sing-box or Xray VLESS proxy uplink to a chosen Windows network interface and send selected applications directly through a chosen interface. Find both controls in **Split Tunneling → Network paths**. **Automatic** keeps the existing Windows default-route behavior.

**Automatic** follows Windows. Two connected adapters do not imply two independent Internet providers or automatic load balancing. If both adapters reach the same router, use the local source address of the core connection to check the selected interface. A public IP check alone cannot distinguish the two paths.

The open network picker refreshes every three seconds while focused. It waits for open menus to close and preserves unavailable selections until you reconnect or choose another path. A usable address and gateway must share an IP family. This checks local routing prerequisites, not Internet reachability. It does not change a running session automatically.

## Scope and precedence

- This setting applies to traffic captured by the built-in sing-box TUN. The proxy uplink binds network-dialing sing-box proxy outbounds or generated Xray VLESS outbounds; unbound Direct traffic follows the ordinary Windows route. It does not alter Windows adapter metrics, the default route, Wi-Fi association, or Ethernet settings.
- An explicit per-app physical path routes that app directly and takes precedence over the existing split-tunneling include/exclude list. Other apps continue to follow the selected routing profile.
- Interface names are local to this computer. They are stored as host settings and are not moved with portable profile backups.
- A selected proxy uplink overrides per-profile interface binding on network-dialing sing-box proxy outbounds and generated Xray VLESS outbounds, including XHTTP download dials. An outbound with a separate network strategy or source-address binding is rejected rather than silently combined with the new setting.
- Only active interfaces with a usable address and a Windows default gateway appear. This excludes internal WSL switches without a gateway while allowing an external Hyper-V switch that genuinely carries the LAN route. If a selected interface disappears, configuration generation fails with an error instead of silently switching that rule to another interface.
- Application DNS still follows DigiThrone's DNS rules and Windows resolver behavior. This preview does not guarantee that each app's DNS queries use the same physical interface as its data connection.
- The proxy uplink selector supports sing-box proxy outbounds and generated Xray VLESS outbounds. Other Xray protocols and VPN endpoints, including WireGuard, OpenVPN and IKEv2, are not covered by that selector yet. The Zeltun engine, custom full configs and verbatim Raw routes do not support these physical-path settings.

The app's own System Proxy may redirect a program to the mixed listener before TUN process matching. For accurate per-program physical routing, test that program with System Proxy off on a disposable machine or ensure it does not explicitly use the system proxy.

## If the second interface is missing

Check that both Ethernet and Wi-Fi are connected, have usable IP addresses and default gateways, and can reach the Internet independently. Windows Connection Manager can disconnect a Wi-Fi connection when Ethernet is active; its [simultaneous-connections policy](https://learn.microsoft.com/en-us/windows/client-management/mdm/policy-csp-admx-wcm) and the wireless driver may need attention. DigiThrone does not change that Windows policy or reconnect an interface automatically. Keep **Automatic** selected until both paths are available.

## Verification

`script/ci/e2e/network_paths_smoke.cpp` tests the persisted rule parser. The Windows preview workflow builds the app, runs the existing disposable TUN fixture, and then checks generated sing-box routing and outbound bindings in `windows_network_paths_smoke.ps1`.

On 2026-12-29, preview build 146 was also tested on a Windows workstation with live Ethernet and Wi-Fi Internet connections. With a generated Xray VLESS profile, the Xray server sockets used the selected Ethernet source address. A `curl.exe` rule used the Wi-Fi source address for direct HTTPS traffic and received HTTP 200. An unassigned PowerShell process used the proxy path and received HTTP 204 in three of five attempts; two attempts timed out. The generated TUN configuration contained the `curl.exe` rule and Wi-Fi direct binding, while the Xray outbound contained the Ethernet interface binding. This is one-machine acceptance evidence, not proof across all Windows adapters, networks, servers, or applications.

## Manual two-adapter validation

On Windows with Python 3.10+, run `python script/ci/e2e/windows_uplink_probe.py` to list IPv4 candidates. Append `INDEX_A INDEX_B HOSTNAME` with two distinct indexes and a controlled HTTPS host accepting HEAD on its root path. This sends direct traffic on each selected network individually and concurrently. The probe resolves the host once through system DNS and checks TCP, TLS and HTTP for that address. Redact local addresses before sharing results.

Repeat with TUN on and off in a disposable environment. Verify the actual DigiThrone proxy path separately by switching the proxy uplink and checking the local source address of new core connections. Cover two routers, a shared router, DHCP renewal, a missing gateway and disconnect/reconnect with the picker open. Confirm an unavailable selection is preserved. Restore the original selection.

### Cross-interface configuration test

Use the [PowerShell discovery test](WINDOWS-VALIDATION.md) on a Windows desktop
with Python 3.10+ and append `-Interfaces 'Wi-Fi','Ethernet'`, replacing
the example names with two active Windows adapter names. The script uses
a fresh data directory. It compares sing-box and generated Xray VLESS
configurations in both directions, checks missing interfaces on each side,
and checks Automatic after the manual selections. No tunnel is started.

On 30 December 2026, preview 158 passed all ten generated configurations
with Windows PowerShell 5.1 and PowerShell 7. Both physical adapters also
passed separate and concurrent IPv4 HTTPS requests with IP_UNICAST_IF.
Both shared a gateway. These checks establish local adapter reachability
and configuration generation. They do not measure independent providers,
failover or live TUN egress.
