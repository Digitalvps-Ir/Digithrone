# Windows release verification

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
