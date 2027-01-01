# Windows validation for DigiThrone 3.0.0

Build input [a712c6dc](https://github.com/Digitalvps-Ir/Digithrone/commit/a712c6dc33d876eb8511a1eaacef74718fbd47e3). The tests below used this source and the Windows x64 runtime. No user profiles, endpoints, credentials or local paths are included.

| Check | Outcome | Boundary |
| --- | --- | --- |
| Python unit suite | 36 passed | Includes failed write, damaged checkpoint, source conflict, adapter selection and WireGuard DNS isolation |
| Packaged bridge | Passed | Fresh start, one-time migration, restart without the classic database, add/edit/remove, encrypted checkpoint and restore |
| Browser automation | Passed | Four viewport widths and mocked app state. This does not cover every native Windows dialog |
| Windows Sandbox | Passed | Three cycles each of Local, System Proxy and TUN with distinct ports. The fixture returned its expected HTTP payload. System Proxy was also checked from a separate process. All nine sessions cleaned up |
| Core installation path | Passed | No additional native engine executable in session directories |
| Local listener with existing profiles | Passed | Seven HTTPS checks across VLESS, VMess, Shadowsocks and WireGuard on one workstation. This does not prove that every application or destination follows the intended TUN route |
| WireGuard diagnostics | Passed after a correction | Both tested peers received four successful HTTP or redirect responses. Diagnostics bypass remote adblock downloads. Normal routing retains the filter policy |
| Existing Windows WireGuard tunnel | Passed | Rejected a duplicate connection, reused only the matching adapter and left the Windows tunnel running after disconnect |
| Independent hosted runner | [CI details](https://github.com/Digitalvps-Ir/Digithrone/actions/runs/53100892859) | Includes native VPN profile creation, disposable local protocol fixtures, API discovery and Windows split routing |

The acceptance boundary excludes real PPTP and L2TP/IPsec provider credentials, unrelated ISP failover, broad IPv6 coverage and physical sleep/resume. Authenticode is not included. Use [the verification guide](VERIFY.md) for GitHub provenance, and [the migration guide](UNIFIED-WINDOWS.md) for rollback.
