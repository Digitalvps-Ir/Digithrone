# Physical network paths (Windows preview)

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
