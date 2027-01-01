# Physical network paths on Windows

## DigiThrone 3.0.3

With DigiThrone disconnected, open the cable icon in the header or the split settings. The top selector chooses the **proxy uplink**. WireGuard supports Automatic or a selected adapter in sing-box TUN. Leave other VPN endpoints on Automatic. A row in the app list chooses a **direct** path for that application, bypassing the proxy. Apps without an override follow the ordinary split and routing policy.

1. Add a running process by executable name for all its installed copies, or browse to a specific local EXE to restrict the match to that path. Include child processes that make their own network connections. A full path may need updating after an application upgrade.
2. For example, select Wi-Fi for Discord.exe and Ethernet for a game. Choose a backup only if using that other network is acceptable. Clear a row's checkbox to pause it without deleting the selection. DigiThrone rejects conflicting name and path rules.
3. Save, then connect in sing-box TUN mode. In an active session with path rules, the cable icon shows configured paths and backup selection. It is not a packet counter. Existing TCP sessions may need reopening.
4. By default, if an adapter is lost, DigiThrone warns without tearing down the entire TUN session. Reconnect to evaluate the adapters again. A primary with an address and gateway but a failed Internet connection still counts as available. The direct HTTPS test is optional and has no effect on selection.

DigiThrone remembers a Windows adapter ID, not a specific wireless network. Using the same adapter on a different SSID can use a different Internet provider. Existing alias-only rules adopt adapter IDs when saved. Use the refresh icon after a network change. A replacement adapter with the same name must be explicitly selected. DigiThrone matches IPv4 and IPv6 independently. A link-local IPv6 router can supply the gateway for a usable IPv6 address. Presence in the list does not prove Internet reachability. DNS, traffic outside TUN and applications using an explicit proxy may follow different paths.

For a repeatable Windows configuration test, run `python ../script/ci/e2e/windows_pulse_dual.py "Ethernet" "Wi-Fi"` from the built `pulse` directory with two active adapter names. This uses synthetic SOCKS and VLESS profiles, tests executable name and full-path matches and swaps the two interfaces. It never opens a TUN or confirms live packet delivery.

### Split Apps with two adapters

The first applicable app rule wins in sing-box TUN. A direct adapter rule selects a physical interface and bypasses the proxy. Keep that executable out of the active Split Apps list. The editor lets you pause the physical rule before adding the executable to Split Apps. The bridge also checks restored and imported plans at connection time.

| Rule | Off | Include | Exclude |
| --- | --- | --- | --- |
| Direct adapter assigned | Assigned adapter | Assigned adapter | Assigned adapter |
| Listed in Split Apps only | Profile rules | Proxy | Direct using the default path |
| Neither list | Profile rules | Direct using the default path | Profile rules |

A name applies to all copies of an executable. A path applies to that copy. A name overlapping a full path is a conflict across the two active lists. A locked Raw profile cannot accept generated sing-box process rules. Choose an editable profile. These rules do not pin all DNS lookups to the selected interface. DNS from a browser or a shared Windows resolver can have a different process identity.

The bundled engine can apply Include's direct fallback to clients of the mixed listener too. An explicit local proxy setting alone therefore does not ensure that an unlisted process uses the proxy in this mode. DigiThrone adds the exact packaged worker path to the temporary Include list so its startup checks reach the proxy. The user's saved list stays unchanged. Keep the worker out of direct adapter rules and the Exclude list.

### Repeatable live egress check

Run `python ../script/ci/e2e/windows_pulse_egress.py "Ethernet" "Wi-Fi"` from the built `pulse` directory on Windows. Supply two active adapters with different IPv4 exits. The test sends HTTPS requests to Cloudflare over both adapters. It compares exit addresses in memory and prints only the assignment and outcome. If the exits are identical it cannot distinguish the paths.

The test takes the generated direct outbounds and process rules, uses a loopback-only listener with a reject fallback, and runs two temporary copies of Windows curl concurrently. It reverses the assignments and repeats. It leaves system routes, TUN and personal data alone. A separate guest test is needed to check TUN interception and failover. Error 10013 means Windows denied direct socket access. A VPN policy can cause this even with valid gateways.

### Windows validation

* Two real Windows adapters passed direct HTTPS checks separately and concurrently, followed by three DNS rounds against the assigned resolvers. On the same host, direct connections had previously returned 10013 while an external full tunnel was active. In that state the normal Windows route still worked. The direct checks succeeded after the external tunnel was no longer active and the wireless network had changed. These observations do not isolate the cause of the earlier denial.
* With different public egress addresses, the loopback-only test above matched the expected address on all eight requests across two assignments. The native configuration dump checked 12 combinations of two synthetic profile types, two adapter assignments, and Off, Include and Exclude.
* In a separate isolated Windows guest, four TCP processes and two UDP processes ran concurrently through TUN. Direct rules used both executable names and absolute paths. In Include only the selected test app reached the proxy. In Exclude the selected app went direct and the remaining unassigned app reached the proxy. With Include active and one adapter disabled, the four pinned TCP and UDP clients reached the backup while the selected app still reached the proxy. After the primary returned, the processes reached their original adapters on the first set of fresh connections. The guest used controlled local servers. The positive proxy check used an HTTP test response instead of public TLS.
* The packaged Windows bridge then tried the same Include profile against a deliberately unavailable upstream. Both HTTPS verification targets reached the proxy and the bridge reported failure as expected.
* These results do not guarantee survival of every session or physical ISP failover with the production TUN active. A gateway with a failed Internet link can remain present.

### DigiThrone 3.0.3 regression checks

* On Windows 11, both physical adapters passed the 12 configuration combinations, eight concurrent HTTPS requests in local mode and nine direct DNS queries. No host-wide TUN transition was performed.
* In an isolated Windows 10 guest, the test used a real sing-box TUN, two virtual network adapters and controlled endpoints. Each round checked four TCP clients, two UDP clients and two process-specific DNS queries. Exclude, Include, primary loss and recovery each matched the expected routes. The process ID of the native core stayed unchanged across both transitions.
* A persistent TCP connection on the unaffected adapter previously reset on a default route update. With separate connection tracking for directly bound app paths, that socket continued exchanging messages through both changes. Connections on the lost adapter may still need reopening.
* A separate packaged worker check rejected an intentionally unavailable proxy in Include mode. Both verification requests reached the test proxy.

### Optional live switching

The checkbox under the executable list is off by default. With at least one enabled app backup, DigiThrone compares the complete saved plan against available adapters every four seconds. An incomplete plan triggers no switch. Three matching checks switch new connections to a preconfigured adapter through the running sing-box selector. The primary returns after a 60-second cooldown and another stable sample. Loss of the control channel stops automatic changes and leaves the tunnel up. Reconnect manually to re-evaluate the plan.

Existing flows on a disconnected adapter can break. The checkbox is unavailable with Kill Switch. Switching is suppressed outside TUN and while Windows VPN or external WireGuard owns the connection. Detection relies on the adapter address and gateway, so a provider outage while the gateway remains available does not trigger it.

### Optional per-app DNS

Enable the DNS fields in the adapter editor and enter an IPv4 resolver for each applicable executable. A blank field preserves the ordinary DNS rules. When sing-box identifies an intercepted DNS query as coming from that process, it sends the query directly to that resolver over UDP port 53 via the assigned adapter. This discloses the query to the chosen network and resolver. The override takes priority over ordinary DNS routing. Use a trusted resolver reachable from both links. In managed IPv4-only mode AAAA queries get an empty answer. Custom DNS objects and FakeDNS are incompatible with this option. The Windows DNS Client service, caches, explicit proxies and application-encrypted DNS may prevent per-process attribution. No system resolver changes are made.

### DNS on IPv4-only networks

Open Advanced settings and choose the DNS address family while disconnected. Reconnect to apply it. The choice affects generated engine sessions. DigiThrone leaves Windows adapter bindings and stored route profiles alone.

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
- The proxy uplink selector supports sing-box proxy outbounds, WireGuard endpoints and generated Xray VLESS outbounds. Other Xray protocols and VPN endpoints, including OpenVPN and IKEv2, are not covered by that selector yet. The Zeltun engine, custom full configs and verbatim Raw routes do not support these physical-path settings.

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
