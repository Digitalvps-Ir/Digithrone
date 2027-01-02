# Storage isolation only. This does not isolate networking, proxy settings or TUN.
[CmdletBinding()]
param(
    [Parameter(Mandatory=$true)]
    [string]$Executable,
    [ValidatePattern('^[a-zA-Z0-9_-]{1,48}$')]
    [string]$Session = [Guid]::NewGuid().ToString('N')
)
$ErrorActionPreference = 'Stop'
$file = Get-Item -LiteralPath $Executable
if ($file.Name -ne 'digithrone-rust.exe' -or $file.PSIsContainer) {
    throw 'Select the Rust preview executable.'
}
$root = Join-Path ([System.IO.Path]::GetTempPath()) "DigiThroneRust-QA-$Session"
[void][System.IO.Directory]::CreateDirectory($root)
$folder = Get-Item -LiteralPath $root
if (($folder.Attributes -band [System.IO.FileAttributes]::ReparsePoint) -or
    (Test-Path -LiteralPath (Join-Path $root 'DigiThronePulseDesktop'))) {
    throw 'Expected a separate QA directory without a v3 source.'
}
$library = Join-Path $root 'DigiThroneRust'
if ((Test-Path -LiteralPath $library) -and
    ((Get-Item -LiteralPath $library).Attributes -band [System.IO.FileAttributes]::ReparsePoint)) {
    throw 'The preview library cannot be a directory link.'
}
$start = New-Object System.Diagnostics.ProcessStartInfo
$start.FileName = $file.FullName
$start.WorkingDirectory = $file.DirectoryName
$start.UseShellExecute = $false
$start.EnvironmentVariables['LOCALAPPDATA'] = $root
$process = [System.Diagnostics.Process]::Start($start)
try {
    if (-not $process.WaitForInputIdle(15000) -or $process.HasExited) {
        throw 'Preview did not become ready.'
    }
    [pscustomobject]@{ Id=$process.Id; Session=$Session; Library=$library }
} finally {
    $process.Dispose()
}
