# Use a fresh disposable profile. Never print the API key or connection exports.
[CmdletBinding()]
param(
    [Parameter(Mandatory)][string]$AppExe,
    [Parameter(Mandatory)][string]$Thronectl,
    [ValidateCount(2,2)][string[]]$Interfaces
)
$ErrorActionPreference = 'Stop'
$app = (Resolve-Path -LiteralPath $AppExe).ProviderPath
$ctl = (Resolve-Path -LiteralPath $Thronectl).ProviderPath
$dir = Join-Path $env:TEMP ('DigiThrone ' + [char]0x645 + [char]0x633 + [char]0x6F22 + '-' + [guid]::NewGuid())
$null = New-Item -ItemType Directory -Path $dir
function Invoke-PrivateClient($file, $arguments, $connection) {
    $info = [Diagnostics.ProcessStartInfo]::new($file, $arguments)
    $info.UseShellExecute = $false
    $info.CreateNoWindow = $true
    $info.RedirectStandardOutput = $true
    $info.RedirectStandardError = $true
    $info.StandardOutputEncoding = [Text.UTF8Encoding]::new($false, $true)
    if ($connection) {
        $info.EnvironmentVariables['THRONE_ADDR'] = $connection.Address
        $info.EnvironmentVariables['THRONE_KEY_FILE'] = $connection.Path
        $info.EnvironmentVariables.Remove('THRONE_KEY')
    }
    $client = [Diagnostics.Process]::Start($info)
    try {
        $outputTask = $client.StandardOutput.ReadToEndAsync()
        $errorsTask = $client.StandardError.ReadToEndAsync()
        if (!$client.WaitForExit(15000)) { $client.Kill(); throw 'Test client timed out' }
        if ($client.ExitCode -eq 0) { return $outputTask.GetAwaiter().GetResult() }
    } finally { $client.Dispose() }
}
$start = [Diagnostics.ProcessStartInfo]::new($app, ('--headless --no-resume --data-dir "' + $dir + '"'))
$start.UseShellExecute = $false
$start.RedirectStandardOutput = $true
$start.RedirectStandardError = $true
foreach ($name in 'THRONE_KEY','THRONE_KEY_FILE','THRONE_ADDR','THRONE_API_LISTEN') {
    $start.EnvironmentVariables.Remove($name)
}
$server = [Diagnostics.Process]::Start($start)
try {
    $stdout = $server.StandardOutput.ReadToEndAsync()
    $stderr = $server.StandardError.ReadToEndAsync()
    $clock = [Diagnostics.Stopwatch]::StartNew()
    do {
        if ($server.HasExited) { throw 'Test server exited early' }
        Start-Sleep -Milliseconds 750
        $lines = Invoke-PrivateClient $app ('--print-connection --data-dir "' + $dir + '"') $null
    } until ($lines -or $clock.Elapsed.TotalSeconds -gt 60)
    $found = @{}
    foreach ($line in ($lines -split '\r?\n')) {
        if ($line -match '^export THRONE_ADDR=(.*)$') { $found.Address = $Matches[1].Trim("'") }
        if ($line -match '^export THRONE_KEY_FILE=(.*)$') { $found.Path = $Matches[1].Trim("'").Replace("'\''","'") }
    }
    if ($found.Address -notmatch '^127\.0\.0\.1:(\d+)$') { throw 'No loopback address' }
    $port = [int]$Matches[1]
    if (!$found.Path -or [IO.Path]::GetFullPath($found.Path) -ne [IO.Path]::GetFullPath((Join-Path $dir 'config\api.key')) -or
        !(Test-Path -LiteralPath $found.Path -PathType Leaf)) { throw 'Key path round trip failed' }
    if (!(Get-NetTCPConnection -State Listen -LocalAddress 127.0.0.1 -LocalPort $port -OwningProcess $server.Id)) {
        throw 'Listener owner mismatch'
    }
    $status = (Invoke-PrivateClient $ctl '--json status' $found | ConvertFrom-Json)
    if ($status.state -ne 'idle') { throw 'Authenticated status failed' }
    $null = Invoke-PrivateClient $ctl 'shutdown --yes' $found
    if (!$server.WaitForExit(20000)) { throw 'Normal shutdown failed' }
    $logs = $stdout.GetAwaiter().GetResult() + $stderr.GetAwaiter().GetResult()
    if ($server.ExitCode -ne 0 -or $logs -match 'core process error \d+: Process crashed|core process exited: .*status=crash') {
        throw 'Unexpected process failure during shutdown'
    }
    if ($Interfaces) {
        & python.exe (Join-Path $PSScriptRoot 'windows_cross_uplink.py') $app $dir $Interfaces[0] $Interfaces[1]
        if ($LASTEXITCODE -ne 0) { throw 'Cross-interface validation failed' }
    }
    Write-Output 'PASS: Unicode discovery, listener ownership, idle status and normal shutdown'
} finally {
    if (!$server.HasExited) { $server.Kill(); $server.WaitForExit() }
    $server.Dispose()
    if ((Split-Path $dir -Parent) -eq $env:TEMP.TrimEnd('\') -and (Split-Path $dir -Leaf) -like 'DigiThrone *') {
        Remove-Item -LiteralPath $dir -Recurse -Force
    }
}
