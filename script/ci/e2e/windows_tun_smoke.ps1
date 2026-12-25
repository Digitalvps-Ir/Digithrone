#Requires -Version 7.2
<#
Disposable Windows runner only: verify a direct HTTP request crosses DigiThrone TUN
and the selected SOCKS fixture, then verify TUN teardown. Never run on a live workstation.
#>
param(
    [Parameter(Mandatory)][string]$AppDir,
    [Parameter(Mandatory)][string]$Thronectl,
    [Parameter(Mandatory)][string]$Fixtures
)

$ErrorActionPreference = 'Stop'
if ($env:GITHUB_ACTIONS -ne 'true' -or -not $env:RUNNER_TEMP) {
    throw 'This network-changing test is restricted to an ephemeral GitHub Actions runner'
}
$appExe = Join-Path $AppDir 'DigiThrone.exe'
$work = Join-Path $env:RUNNER_TEMP 'digithrone-tun-smoke'
$dataDir = Join-Path $work 'data'
$fixtureLog = Join-Path $work 'fixture.log'
$fixtureReady = Join-Path $work 'fixture.ready'
$profileFile = Join-Path $work 'profile.txt'
$target = '203.0.113.10'
$httpPort = 18380
$socksPort = 11380
$fixtureProcess = $null
$appProcess = $null
$lastConnectionCode = $null
$lastConnectionError = ''

foreach ($file in @($appExe, $Thronectl, $Fixtures)) {
    if (-not (Test-Path -LiteralPath $file -PathType Leaf)) { throw "Missing test input: $file" }
}
if (Test-Path -LiteralPath $work) { throw "Test directory already exists: $work" }
New-Item -ItemType Directory -Path $work, $dataDir | Out-Null

function Wait-For([string]$description, [int]$seconds, [scriptblock]$condition) {
    $timer = [Diagnostics.Stopwatch]::StartNew()
    while ($timer.Elapsed.TotalSeconds -lt $seconds) {
        if (& $condition) { Write-Host "Ready: $description"; return }
        Start-Sleep -Milliseconds 500
    }
    throw "Timed out: $description"
}

function Invoke-Ctl([string[]]$arguments) {
    $output = & $Thronectl @arguments 2>&1
    if ($LASTEXITCODE -ne 0) { throw "thronectl $($arguments -join ' ') failed: $output" }
    return ($output -join "`n")
}

function Get-Status {
    Invoke-Ctl -arguments @('--json', 'status') | ConvertFrom-Json
}

# DigiThrone is a GUI-subsystem executable on Windows: direct PowerShell invocation does not wait for the client result.
function Invoke-AppClient([string]$mode) {
    $outFile = Join-Path $work 'client.out'
    $errFile = Join-Path $work 'client.err'
    $process = Start-Process -FilePath $appExe -ArgumentList "$mode --data-dir `"$dataDir`"" -Wait -PassThru -NoNewWindow -RedirectStandardOutput $outFile -RedirectStandardError $errFile
    [pscustomobject]@{
        Code = $process.ExitCode
        Out  = (Get-Content -LiteralPath $outFile -Raw -ErrorAction SilentlyContinue)
        Err  = (Get-Content -LiteralPath $errFile -Raw -ErrorAction SilentlyContinue)
    }
}

try {
    $fixtureProcess = Start-Process -FilePath 'python' -ArgumentList @('-I', $Fixtures, '--listen', '127.0.0.1', '--http-port', "$httpPort", '--socks-port', "$socksPort", '--alias', $target, '--log', $fixtureLog, '--ready-file', $fixtureReady) -PassThru -WindowStyle Hidden
    Wait-For 'HTTP and SOCKS fixtures' 10 { (Test-Path -LiteralPath $fixtureReady) -and -not $fixtureProcess.HasExited }

    $appProcess = Start-Process -FilePath $appExe -ArgumentList @('--headless', '--data-dir', $dataDir) -PassThru -WindowStyle Hidden
    Wait-For 'DigiThrone headless database' 20 { (Test-Path -LiteralPath (Join-Path $dataDir 'config/throne.db')) -and -not $appProcess.HasExited }

    $connectionLines = @()
    Wait-For 'headless API connection file' 30 {
        if ($appProcess.HasExited) { throw "DigiThrone headless exited with $($appProcess.ExitCode) before the API was ready" }
        $client = Invoke-AppClient '--print-connection'
        $script:connectionLines = @($client.Out -split "`r?`n")
        $script:lastConnectionCode = $client.Code
        $script:lastConnectionError = $client.Err
        $script:lastConnectionCode -eq 0 -and $script:connectionLines.Count -gt 0
    }
    foreach ($line in $connectionLines) {
        if ($line -match '^export (THRONE_ADDR|THRONE_KEY_FILE)=(.*)$') {
            $value = $Matches[2].Trim("'")
            [Environment]::SetEnvironmentVariable($Matches[1], $value, 'Process')
        }
    }
    if (-not $env:THRONE_ADDR -or -not $env:THRONE_KEY_FILE) { throw 'Missing API connection data' }
    Wait-For 'headless API and TUN capability' 30 { try { $s = Get-Status; $s.core -and $s.capabilities.tun } catch { $false } }

    Set-Content -LiteralPath $profileFile -Value "socks5://127.0.0.1:$socksPort#e2e-windows-tun" -Encoding ascii
    $imported = Invoke-Ctl -arguments @('--json', 'import', $profileFile) | ConvertFrom-Json
    if ($imported.imported -ne 1 -or -not $imported.profile_ids) { throw 'Fixture profile was not imported' }
    $profileId = [int]$imported.profile_ids[0]
    Invoke-Ctl -arguments @('--timeout', '60s', 'tun', 'on') | Out-Null
    Invoke-Ctl -arguments @('--timeout', '90s', 'connect', "$profileId") | Out-Null
    Wait-For 'TUN adapter' 30 { (Get-NetAdapter -Name 'throne-tun' -ErrorAction SilentlyContinue).Status -eq 'Up' }
    $status = Get-Status
    if ($status.state -ne 'running' -or -not $status.tun) { throw 'Profile did not reach running TUN state' }

    $httpCode = & curl.exe -4 --noproxy '*' --silent --show-error --connect-timeout 5 --max-time 12 --output NUL --write-out '%{http_code}' "http://${target}:$httpPort/"
    if ($LASTEXITCODE -ne 0 -or $httpCode -ne '204') { throw "TUN fixture returned $httpCode" }
    $fixtureText = Get-Content -LiteralPath $fixtureLog -Raw
    if ($fixtureText -notmatch "CONNECT $([regex]::Escape($target)):$httpPort -> 127\.0\.0\.1:$httpPort ok") {
        throw 'TUN request did not traverse the selected SOCKS fixture'
    }
    Write-Host 'PASS: direct HTTP request traversed throne-tun and the selected SOCKS profile'

    Invoke-Ctl -arguments @('--timeout', '90s', 'tun', 'off') | Out-Null
    Wait-For 'TUN disabled in status' 30 { -not (Get-Status).tun }
    Wait-For 'TUN adapter removed or down' 30 { (Get-NetAdapter -Name 'throne-tun' -ErrorAction SilentlyContinue).Status -ne 'Up' }
    Invoke-Ctl -arguments @('--timeout', '60s', 'disconnect') | Out-Null
    Write-Host 'PASS: TUN shut down and the adapter is no longer up'
} catch {
    Write-Warning "TUN smoke failed: $_"
    Write-Host "Headless exit: $(if ($appProcess -and $appProcess.HasExited) { $appProcess.ExitCode } else { 'running' }); --print-connection exit: $lastConnectionCode"
    if ($lastConnectionError) { Write-Host "--print-connection stderr: $lastConnectionError" }
    $log = Join-Path $dataDir 'config/logs/throne.log'
    if (Test-Path -LiteralPath $log) {
        Get-Content -LiteralPath $log -Tail 40 | Where-Object { $_ -notmatch '(?i)key|password|token' } | ForEach-Object { Write-Host "app: $_" }
    }
    throw
} finally {
    if ($env:THRONE_ADDR -and $env:THRONE_KEY_FILE -and (Test-Path -LiteralPath $Thronectl)) {
        try { & $Thronectl --timeout 30s tun off 2>$null | Out-Null } catch { Write-Warning "TUN cleanup: $_" }
        try { & $Thronectl --timeout 30s disconnect 2>$null | Out-Null } catch { Write-Warning "Disconnect cleanup: $_" }
    }
    if ($appProcess -and -not $appProcess.HasExited) { Stop-Process -Id $appProcess.Id -Force -ErrorAction SilentlyContinue }
    if ($fixtureProcess -and -not $fixtureProcess.HasExited) { Stop-Process -Id $fixtureProcess.Id -Force -ErrorAction SilentlyContinue }
}
