# Windows validation

Use a disposable Windows VM with a snapshot, console access, and a test
proxy profile. Record the commit SHA, Windows version, architecture, build
artifact, and route profile type. Use a controlled endpoint or sanitized
fixtures. A successful response proves reachability. Verify the matched rule
and outbound in the client logs to establish the actual route.

## Check each connection mode

Capture a pre-test baseline for LAN access, DNS, IPv4 routes, and system proxy
settings. Test System Proxy and TUN in separate runs. Use a client configured
to honor the system proxy for the first run, and verify adapter and route
creation inside the VM for the TUN run.

| Test | Expected evidence |
| --- | --- |
| Local HTTP service on a private IPv4 address | Reachable from the VM and shown on the expected direct or excluded route |
| Iranian domain and an IP from the selected IR rule set | Accessible through the expected direct route. Record both results and the rule set version |
| Host outside both rule sets | Follows the configured fallback outbound |
| DNS for both direct and proxied hosts | Resolution and expected DNS path in each mode. Test structured and Raw route profiles separately for TUN |
| Stop or restart the application | Local service remains reachable after the stop. Routes, adapter state, and system proxy recover to the expected baseline |
| Change the mixed inbound port while connected | New listener serves requests, old listener closes, and `/v1/status.reload_recovery.state` is `applied` |
| Cause a config-build failure during a port reload | The previous listener and route remain usable, the saved port returns to its former value, and reload status is `retained` with `build_failed` |

Mark each result pass, fail, or untested and retain only sanitized logs. If a
test interrupts connectivity, collect evidence from the VM console and restore
the snapshot. Keep the workstation's live routes, proxy, and remote session
outside the test environment.
