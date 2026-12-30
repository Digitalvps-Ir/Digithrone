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

## Windows PowerShell 5.1 discovery check

On a disposable Windows client, extract the tested portable ZIP and use the
matching thronectl validation client built by the Windows workflow. Run from
the repository root, adjusting the two paths to the test files.

```powershell
.\script\ci\e2e\windows_client_discovery.ps1 -AppExe .\preview\DigiThrone.exe -Thronectl .\thronectl.exe
```

The test starts its own headless process without resuming a profile. It
checks the UTF-8 key path and listener ownership before any authenticated
command. It removes its own temporary directory on exit. Record the Windows
build, token type, UAC state and artifact hashes separately. This local API
check does not exercise a tunnel or a VPN provider.

[Client results for previews 157 and 158](WINDOWS-CLIENT-2026-12-30.md)

## Public Windows release gate

The supported DigiThrone installer is Windows 10/11 x64. A passing x64 run
does not certify ARM64, x86, other operating systems, every VPN provider, or
every network. Publish only supported combinations; label the rest untested.

The automated disposable Windows runner must pass a fresh installer launch
and uninstall, encrypted System Proxy recovery after a killed process, an
external-proxy takeover, Core Only HTTP/SOCKS, sing-box and Zeltun TUN,
direct/proxy/block routing, per-app include/exclude, port moves and failed
reload retention. It must also exercise a modifiable Raw route with an HTTP
domain rule and a bundled rule-set whose old absolute path is missing.

Before a stable release, record VM results for Windows 10 and 11 x64 with a
standard-user account and UAC. Include a Windows account with a non-ASCII
profile path and a second install under a path containing spaces. Run both installer and portable packages from
clean profiles, then upgrade a previous profile without losing its servers,
routes or settings. Repeat connection modes on Wi-Fi and Ethernet, with
IPv4-only and dual-stack DNS, private LAN hosts, a direct domain, a proxied
domain, sleep/resume, a network change, normal quit and forced termination.
Check WinINet and WinHTTP proxy values, routes, adapters, the actual matched
outbound, and recovery after each stop. Keep provider credentials out of logs.

User-supplied Raw route files are explicit overrides. An existing local
rule-set is never silently replaced by the bundled copy. A modifiable Raw
profile can fall back to a bundled built-in rule-set when its old local path
does not exist; unknown missing files must produce an actionable error. A
verbatim Raw profile (`prevent_modifications`) remains wholly user-managed.

Any failed supported-combination test blocks the release. A combination that
has not been exercised must remain marked untested in the release notes.
