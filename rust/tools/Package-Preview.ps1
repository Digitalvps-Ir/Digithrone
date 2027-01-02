[CmdletBinding()]
param([switch]$SmokeTest)
$ErrorActionPreference='Stop'
Set-Location (Split-Path -Parent $PSScriptRoot)
$stage = Join-Path $PWD 'target\preview-stage'
$out = Join-Path $PWD 'target\preview-dist'
foreach ($dir in $stage,$out) {
    if (Test-Path -LiteralPath $dir) { throw "Use a clean target directory. Existing $dir" }
    New-Item -ItemType Directory -Path $dir | Out-Null
}
function Assert-FileDigest($file,$expected) {
    if ((Get-FileHash -LiteralPath $file).Hash -ne $expected) { throw "Digest mismatch for $file" }
}
$exe='target\x86_64-pc-windows-msvc\release\digithrone-rust.exe'
# Inspect the actual PE import table. Hosted runners have the redist installed.
$finder=Join-Path ${env:ProgramFiles(x86)} 'Microsoft Visual Studio\Installer\vswhere.exe'
$tool=(& $finder -latest -products '*' -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -find 'VC\Tools\MSVC\**\bin\Hostx64\x64\dumpbin.exe' | Select-Object -First 1)
if (!$tool) {throw 'Cannot locate MSVC dumpbin'}
$imports=& $tool /nologo /dependents $exe
if ($LASTEXITCODE -or !($imports -match 'kernel32\.dll') -or ($imports -match '^\s*(vcruntime|msvcp|concrt|vcomp)\d+.*\.dll')) {throw 'The preview must run without a separate Visual C++ Redistributable'}
Write-Host 'PE runtime check PASS'
Copy-Item -LiteralPath $exe -Destination "$stage\DigiThrone-Rust.exe"
Assert-FileDigest '..\res\zeltun\wintun.dll' 'e5da8447dc2c320edc0fc52fa01885c103de8c118481f683643cacc3220dafce'
foreach ($file in @('..\res\zeltun\wintun.dll','assets\Wintun-LICENSE.txt','assets\Xray-Rust-LICENSE.txt','assets\flag-icons-LICENSE.txt','..\res\font\Vazirmatn-OFL.txt','..\LICENSE','..\LICENSING.md','..\Apache-2.0.txt','README.md','VALIDATION.md','THIRD_PARTY_NOTICES.md')) {
    Copy-Item -LiteralPath $file -Destination $stage
}
Copy-Item -LiteralPath '..\res\icon\lucide\LICENSE' -Destination "$stage\Lucide-LICENSE.txt"
python ./tools/collect-notices.py
if ($LASTEXITCODE) {throw 'Failed to collect package notices'}
Copy-Item -LiteralPath 'Cargo.lock' -Destination $stage
# Only take the two published binary data files. Never package workstation state.
$source=Join-Path $PWD 'target\public-rules-source.zip'
Invoke-WebRequest -Uri 'https://github.com/Digitalvps-Ir/Digithrone/releases/download/v3.0.6/DigiThrone-Windows-x64.zip' -OutFile $source -MaximumRetryCount 3
Assert-FileDigest $source '2f4f3543f819452b2c248b7909f4d4bb22d9a671b388bc2ea5be115aee4b2058'
New-Item -ItemType Directory -Path "$stage\rule-sets"|Out-Null
$zip=[IO.Compression.ZipFile]::OpenRead($source)
try {
    foreach ($name in 'geoip-ir.srs','geosite-ir.srs') {
        $parts=@($zip.Entries|Where-Object {$_.Name -eq $name})
        if ($parts.Count -ne 1) {throw "Missing or ambiguous $name"}
        [IO.Compression.ZipFileExtensions]::ExtractToFile($parts[0],"$stage\rule-sets\$name")
    }
} finally { $zip.Dispose() }
$archive="$out\DigiThrone-Rust-Preview-x64.zip"
Compress-Archive -Path "$stage\*" -DestinationPath $archive
& "${env:ProgramFiles(x86)}\Inno Setup 6\ISCC.exe" preview.iss
if ($LASTEXITCODE) { throw 'Failed to build setup' }
$setup="$out\DigiThrone-Rust-Preview-Setup-x64.exe"
if ($SmokeTest) {
    if ($env:GITHUB_ACTIONS -ne 'true' -or $env:DT_RUNNER_KIND -ne 'github-hosted') { throw 'Use an ephemeral GitHub-hosted runner' }
    $dest=Join-Path $env:LOCALAPPDATA 'Programs\DigiThrone-Rust-Preview'
    if (Test-Path $dest) { throw 'Refusing a pre-existing install' }
    function Invoke-SetupStep($program) {
        $process=Start-Process -FilePath $program -ArgumentList '/VERYSILENT','/SUPPRESSMSGBOXES','/NORESTART' -PassThru -Wait -WindowStyle Hidden
        if ($process.ExitCode) {throw "Installer exit $($process.ExitCode)"}
    }
    foreach ($i in 1,2) {
        Invoke-SetupStep $setup
        Assert-FileDigest "$dest\DigiThrone-Rust.exe" (Get-FileHash $exe).Hash
        $probe=& .\tools\Start-IsolatedPreview.ps1 -Executable "$dest\DigiThrone-Rust.exe" -Session 'installer'
        $process=Get-Process -Id $probe.Id
        for ($j=0; $j -lt 50 -and !$process.MainWindowHandle; $j++) { Start-Sleep -Milliseconds 100; $process.Refresh() }
        if (!$process.Responding -or !$process.CloseMainWindow() -or !$process.WaitForExit(15000) -or $process.ExitCode) { throw 'Startup or shutdown failed' }
    }
    Invoke-SetupStep "$dest\unins000.exe"
    if (Test-Path "$dest\DigiThrone-Rust.exe") {throw 'Failed to remove application'}
}
Get-ChildItem $out -File | Sort-Object Name | ForEach-Object { (Get-FileHash $_.FullName).Hash.ToLowerInvariant()+'  '+$_.Name } | Set-Content "$out\SHA256SUMS" -Encoding ascii
