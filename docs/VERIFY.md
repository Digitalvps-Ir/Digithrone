# Windows release verification

## DigiThrone 3.0.6 for Windows x64

Download all three files together. Check the expected build commit and workflow for each file in PowerShell. GitHub provenance does not provide Windows Authenticode signing.

```powershell
$repo = 'Digitalvps-Ir/Digithrone'
$sha = 'bc6dd080498ee002a199d05026e52f7bd92c8689'
foreach ($file in 'SHA256SUMS','DigiThrone-Setup-x64.exe','DigiThrone-Windows-x64.zip') {
    gh attestation verify $file --repo $repo --source-digest $sha --source-ref refs/heads/main --signer-workflow "$repo/.github/workflows/pulse-windows.yml"
    if ($LASTEXITCODE) { throw "Verification failed for $file" }
}
```

[Windows 3.0.6 build and tests](https://github.com/Digitalvps-Ir/Digithrone/actions/runs/53179968763) and [release verification](https://github.com/Digitalvps-Ir/Digithrone/actions/runs/53181503829) cover all three assets. After verifying provenance, check both file hashes against SHA256SUMS.

| Windows x64 | SHA-256 |
| --- | --- |
| Setup | `281666ed9b829a9e6c3ebc9e63a97729290a0d48e110d2f7696d07e8caf1b4b8` |
| ZIP | `2f4f3543f819452b2c248b7909f4d4bb22d9a671b388bc2ea5be115aee4b2058` |

## DigiThrone 3.0.5 for Windows x64

Download all three files together. Check the expected build commit and workflow for each file in PowerShell. GitHub provenance does not provide Windows Authenticode signing.

```powershell
$repo = 'Digitalvps-Ir/Digithrone'
$sha = 'c9050214edbfb9fa151a181dacbd1533151c03bd'
foreach ($file in 'SHA256SUMS','DigiThrone-Setup-x64.exe','DigiThrone-Windows-x64.zip') {
    gh attestation verify $file --repo $repo --source-digest $sha --source-ref refs/heads/main --signer-workflow "$repo/.github/workflows/pulse-windows.yml"
    if ($LASTEXITCODE) { throw "Verification failed for $file" }
}
```

[Windows 3.0.5 build and tests](https://github.com/Digitalvps-Ir/Digithrone/actions/runs/53132945154) and [release verification](https://github.com/Digitalvps-Ir/Digithrone/actions/runs/53134138948) cover all three assets. After verifying provenance, check both file hashes against SHA256SUMS.

| Windows x64 | SHA-256 |
| --- | --- |
| Setup | `7dafabe074178c435f2175cb01d3137a79b466a239ee5ac8ab4bd52aeb4e3ca5` |
| ZIP | `ac3287f01c12e6e9ef470eee13fac5a1986a5d2e501ad7fd38ae538dfb4531de` |

## DigiThrone 3.0.4 for Windows x64

Download all three files together. Check the expected build commit and workflow for each file in PowerShell. GitHub provenance does not provide Windows Authenticode signing.

```powershell
$repo = 'Digitalvps-Ir/Digithrone'
$sha = '066d881ea3f6d8460870a9b847e43082c4ebec0a'
foreach ($file in 'SHA256SUMS','DigiThrone-Setup-x64.exe','DigiThrone-Windows-x64.zip') {
    gh attestation verify $file --repo $repo --source-digest $sha --source-ref refs/heads/main --signer-workflow "$repo/.github/workflows/pulse-windows.yml"
    if ($LASTEXITCODE) { throw "Verification failed for $file" }
}
```

[Windows 3.0.4 build and tests](https://github.com/Digitalvps-Ir/Digithrone/actions/runs/53126195036) and [release verification](https://github.com/Digitalvps-Ir/Digithrone/actions/runs/53127004717) cover all three assets. After verifying provenance, check both file hashes against SHA256SUMS.

| Windows x64 | SHA-256 |
| --- | --- |
| Setup | `3349b1e430caffdc8f5f9c368b04575145b6e71a7c4cadaff81e3162a807e141` |
| ZIP | `dfe739aaedc967931dfc9cbc6f0f88f2d4d59f50ba8d206e3513d075fc2665f6` |

## DigiThrone 3.0.3 for Windows x64

Download all three files together. Check the expected build commit and workflow for each file in PowerShell. GitHub provenance does not provide Windows Authenticode signing.

```powershell
$repo = 'Digitalvps-Ir/Digithrone'
$sha = '9c653c7d42dcaa413b89b50051aee020274f573e'
foreach ($file in 'SHA256SUMS','DigiThrone-Setup-x64.exe','DigiThrone-Windows-x64.zip') {
    gh attestation verify $file --repo $repo --source-digest $sha --source-ref refs/heads/main --signer-workflow "$repo/.github/workflows/pulse-windows.yml"
    if ($LASTEXITCODE) { throw "Verification failed for $file" }
}
```

[Windows 3.0.3 build and tests](https://github.com/Digitalvps-Ir/Digithrone/actions/runs/53121089008) and [release verification](https://github.com/Digitalvps-Ir/Digithrone/actions/runs/53121876717) cover all three assets. After verifying provenance, check both file hashes against SHA256SUMS.

| Windows x64 | SHA-256 |
| --- | --- |
| Setup | `d408ccfada27bf4908925603cd23157af6fbca6b64e1eb755a819379691984c3` |
| ZIP | `459cf382972952b80befa738b162951e56c8e34f3cc495d8e6b5abc556fff7d8` |

For 3.0.2 and earlier, use the original filenames `DigiThrone-Pulse-Setup-x64.exe` and `DigiThrone-Pulse-Windows-x64.zip` in the command above.

For [DigiThrone 3.0.2](https://github.com/Digitalvps-Ir/Digithrone/releases/tag/v3.0.2), use its own assets and set `$sha` to `3ab377559f4645b952ad76d981301e877b1233f1`.

[Windows 3.0.2 build and tests](https://github.com/Digitalvps-Ir/Digithrone/actions/runs/53109041484) and [release verification](https://github.com/Digitalvps-Ir/Digithrone/actions/runs/53109749410) cover all three assets. After verifying provenance, compare both file hashes with SHA256SUMS.

For [DigiThrone 3.0.1](https://github.com/Digitalvps-Ir/Digithrone/releases/tag/v3.0.1), use its own assets and set `$sha` to `c4d2e1ad4ae07900ad8448867391bfafa88102d4`.

[Windows 3.0.1 build and tests](https://github.com/Digitalvps-Ir/Digithrone/actions/runs/53103574140) and [release verification](https://github.com/Digitalvps-Ir/Digithrone/actions/runs/53104267780) cover the three published artifacts. Check the SHA256SUMS entries against the downloaded files.

For [DigiThrone 3.0.0](https://github.com/Digitalvps-Ir/Digithrone/releases/tag/v3.0.0), use its own assets and set `$sha` to `a712c6dc33d876eb8511a1eaacef74718fbd47e3`.

For [Pulse 2.8.0](https://github.com/Digitalvps-Ir/Digithrone/releases/tag/pulse-2.8.0), use its own assets and set `$sha` to `ecd253d367d89d6807d46e6df6202a990fae9f51`.

For [Pulse 2.7.1](https://github.com/Digitalvps-Ir/Digithrone/releases/tag/pulse-2.7.1), use its own assets and set `$sha` to `91ffb93d5249dfe24dc4948855ba2e166dfcb702`.

For [Pulse 2.7.0 recovery](../backups/windows/pulse-2.7.0), use its own three assets and set `$sha` to `59ccb5d4c70c8b6079687d008b84cf9373db9c36`.

[Windows test run for 3.0.0](https://github.com/Digitalvps-Ir/Digithrone/actions/runs/53100892859) covers local peers and Windows VPN profile management. Successful profile creation does not establish connectivity to a PPTP or L2TP/IPsec provider. Physical sleep and resume and independent ISP failover still require device testing.

### When TUF is unreachable

For 3.0.2 the setup SHA-256 is `38554d67139b86ae169954140ad3800b0781f3615d39d039881b763c29d3824b`.

For 3.0.1 the setup SHA-256 is `16bd8db9e0d36fba39888f5ea7a2ba66411c224eb946ed56ff65464336624fcf`. Verify provenance independently of the download.

If GitHub CLI cannot reach the Sigstore CDN, run `gh attestation trusted-root > trusted-root.jsonl` on a trusted connected machine. Transfer this file through a trusted channel. Add `--custom-trusted-root .\trusted-root.jsonl` to each verification command above. Do not take a trust file from an unknown download mirror. Refresh the file for future checks.

Maintainers can also run [Export public verification roots](../.github/workflows/verification-roots.yml) on the reviewed main branch. Check the run's repository, workflow revision and successful outcome, then compare the SHA-256 of the extracted JSONL with its logged checksum. This option relies on trust in the repository and the GitHub-hosted runner. The export expires after three days. It contains public verification material only.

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
