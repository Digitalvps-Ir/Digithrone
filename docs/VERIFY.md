# Windows release verification

## DigiThrone 3.0.1 with Pulse UI

Download all three files together. Check the expected build commit and workflow for each file in PowerShell. GitHub provenance does not provide Windows Authenticode signing.

```powershell
$repo = 'Digitalvps-Ir/Digithrone'
$sha = 'c4d2e1ad4ae07900ad8448867391bfafa88102d4'
foreach ($file in 'SHA256SUMS','DigiThrone-Pulse-Setup-x64.exe','DigiThrone-Pulse-Windows-x64.zip') {
    gh attestation verify $file --repo $repo --source-digest $sha --source-ref refs/heads/main --signer-workflow "$repo/.github/workflows/pulse-windows.yml"
    if ($LASTEXITCODE) { throw "Verification failed for $file" }
}
```

[Windows 3.0.1 build and tests](https://github.com/Digitalvps-Ir/Digithrone/actions/runs/53103574140) and [release verification](https://github.com/Digitalvps-Ir/Digithrone/actions/runs/53104267780) cover the three published artifacts. Check the SHA256SUMS entries against the downloaded files.

For [DigiThrone 3.0.0](https://github.com/Digitalvps-Ir/Digithrone/releases/tag/v3.0.0), use its own assets and set `$sha` to `a712c6dc33d876eb8511a1eaacef74718fbd47e3`.

For [Pulse 2.8.0](https://github.com/Digitalvps-Ir/Digithrone/releases/tag/pulse-2.8.0), use its own assets and set `$sha` to `ecd253d367d89d6807d46e6df6202a990fae9f51`.

For [Pulse 2.7.1](https://github.com/Digitalvps-Ir/Digithrone/releases/tag/pulse-2.7.1), use its own assets and set `$sha` to `91ffb93d5249dfe24dc4948855ba2e166dfcb702`.

For [Pulse 2.7.0 recovery](../backups/windows/pulse-2.7.0), use its own three assets and set `$sha` to `59ccb5d4c70c8b6079687d008b84cf9373db9c36`.

[Windows test run for 3.0.0](https://github.com/Digitalvps-Ir/Digithrone/actions/runs/53100892859) covers local peers and Windows VPN profile management. Successful profile creation does not establish connectivity to a PPTP or L2TP/IPsec provider. Physical sleep and resume and independent ISP failover still require device testing.

## Classic releases


For stable tags built with the provenance workflow, download the installer,
ZIP and SHA256SUMS from the same GitHub release. Use a recent GitHub CLI in
PowerShell and supply the exact tag shown on the release page.

```powershell
$tag = Read-Host 'Stable release tag including v'
if ($tag -notmatch '^v[0-9]+\.[0-9]+\.[0-9]+$') { throw 'Expected a stable tag' }
$repo = 'Digitalvps-Ir/Digithrone'
foreach ($file in 'SHA256SUMS','DigiThrone-Setup-x64.exe','DigiThrone-Windows-x64.zip') {
    gh attestation verify $file --repo $repo --source-ref "refs/tags/$tag" --signer-workflow "$repo/.github/workflows/windows-preview.yml"
    if ($LASTEXITCODE) { throw "No verified provenance for $file" }
}
```

This checks which repository, tag and workflow produced the files. A missing
attestation is not a successful check. Historical releases through v2.6.0
and rolling previews do not carry these attestations. Compare their SHA-256
hashes with the published manifest, taking into account that both come from
the same release.

GitHub provenance does not identify a trusted Windows publisher. For an
isolated Authenticode test on Windows with PowerShell 7.3 or later, run
`./script/Test-LocalSignature.ps1 -Source ./DigiThrone-Setup-x64.exe` on
an unsigned build. The test signs a temporary copy with a short-lived,
in-memory test key, checks detection of a changed byte and removes the copy.
It never installs a root or signs the published artifacts.
