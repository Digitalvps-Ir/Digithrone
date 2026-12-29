#Requires -Version 7.2
<#
Exercise the implicit API listener and its client discovery on a disposable
GitHub Actions runner. If the OS already denies the default port, verify the
loopback fallback. A manually added netsh exclusion cannot reliably simulate
that denial because Windows may still allow an explicit bind.
#>
param(
    [Parameter(Mandatory)][string]$AppDir,
    [Parameter(Mandatory)][string]$Thronectl
)

$ErrorActionPreference = 'Stop'
if ($env:GITHUB_ACTIONS -ne 'true' -or -not $env:RUNNER_TEMP) {
    throw 'API fallback smoke requires a disposable GitHub Actions runner'
}
$appExe = Join-Path $AppDir 'DigiThrone.exe'
foreach ($file in @($appExe, $Thronectl)) {
    if (-not (Test-Path -LiteralPath $file -PathType Leaf)) { throw "Missing test input: $file" }
}

$work = Join-Path $env:RUNNER_TEMP 'digithrone-api-fallback-smoke'
if (Test-Path -LiteralPath $work) { throw "Test directory already exists: $work" }
New-Item -ItemType Directory -Path $work | Out-Null
$app = $null
$oldAddr = [Environment]::GetEnvironmentVariable('THRONE_ADDR', 'Process')
$oldKey = [Environment]::GetEnvironmentVariable('THRONE_KEY_FILE', 'Process')
$proxyBefore = Get-ItemProperty 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Internet Settings'
$tunBefore = @(Get-NetAdapter -Name 'throne-tun', 'throne-zeltun' -ErrorAction SilentlyContinue |
    Where-Object Status -eq 'Up' | Select-Object -ExpandProperty Name)

try {
    if (@(Get-NetTCPConnection -LocalPort 9095 -State Listen -ErrorAction SilentlyContinue).Count) {
        throw 'Default API port is occupied by a listener, not a Windows exclusion'
    }
    $probe = [Net.Sockets.TcpListener]::new([Net.IPAddress]::Loopback, 9095)
    $defaultBindDenied = $false
    try { $probe.Start() } catch [Net.Sockets.SocketException] { $defaultBindDenied = $true } finally { $probe.Stop() }

    $dataDir = Join-Path $work 'data'
    New-Item -ItemType Directory -Path $dataDir | Out-Null
    $coldOut = Join-Path $work 'cold.stdout'
    $coldErr = Join-Path $work 'cold.stderr'
    $cold = Start-Process -FilePath $appExe -ArgumentList "--print-connection --data-dir `"$dataDir`"" `
        -NoNewWindow -Wait -PassThru -RedirectStandardOutput $coldOut -RedirectStandardError $coldErr
    if ($cold.ExitCode -eq 0 -or (Get-Content -LiteralPath $coldOut -Raw -ErrorAction SilentlyContinue) -match 'THRONE_ADDR=') {
        throw '--print-connection guessed an API address without a running instance'
    }
    $app = Start-Process -FilePath $appExe -ArgumentList "--headless --no-resume --data-dir `"$dataDir`"" -WindowStyle Hidden -PassThru
    $addr = $null
    $key = $null
    $deadline = [Diagnostics.Stopwatch]::StartNew()
    while ($deadline.Elapsed.TotalSeconds -lt 40 -and (-not $addr -or -not $key)) {
        if ($app.HasExited) { throw "DigiThrone exited before the API started: $($app.ExitCode)" }
        $stdout = Join-Path $work 'connection.stdout'
        $stderr = Join-Path $work 'connection.stderr'
        $client = Start-Process -FilePath $appExe -ArgumentList "--print-connection --data-dir `"$dataDir`"" `
            -NoNewWindow -Wait -PassThru -RedirectStandardOutput $stdout -RedirectStandardError $stderr
        if ($client.ExitCode -eq 0) {
            foreach ($line in @(Get-Content -LiteralPath $stdout -ErrorAction SilentlyContinue)) {
                if ($line -match '^export THRONE_ADDR=(.*)$') { $addr = $Matches[1].Trim("'") }
                if ($line -match '^export THRONE_KEY_FILE=(.*)$') { $key = $Matches[1].Trim("'") }
            }
        }
        if (-not $addr -or -not $key) { Start-Sleep -Milliseconds 500 }
    }
    if (-not $addr -or -not $key) { throw 'The selected API address or key was not discoverable through --print-connection' }
    if ($addr -notmatch '^127\.0\.0\.1:(\d+)$') {
        throw "The API was not bound to IPv4 loopback: $addr"
    }
    $selectedPort = [int]$Matches[1]
    if ($defaultBindDenied -eq ($selectedPort -eq 9095)) {
        throw "Unexpected API port $selectedPort (default bind denied: $defaultBindDenied)"
    }
    if (-not (Get-NetTCPConnection -LocalAddress '127.0.0.1' -LocalPort $selectedPort -State Listen -ErrorAction SilentlyContinue |
        Where-Object OwningProcess -eq $app.Id)) {
        throw "The discovered address is not held by the running DigiThrone process: $addr"
    }
    [Environment]::SetEnvironmentVariable('THRONE_ADDR', $addr, 'Process')
    [Environment]::SetEnvironmentVariable('THRONE_KEY_FILE', $key, 'Process')
    $status = & $Thronectl --json status 2>&1
    $ctlExit = $LASTEXITCODE
    $parsedStatus = ($status -join "`n") | ConvertFrom-Json
    # --no-resume intentionally has no selected profile, so core=false and
    # state=idle are healthy for this API-only check.
    if ($ctlExit -ne 0 -or $parsedStatus.version -notmatch '^\d+\.\d+\.\d+' -or $parsedStatus.state -ne 'idle') {
        throw "thronectl could not use the discovered API (exit=$ctlExit, state=$($parsedStatus.state))"
    }
    $proxyAfter = Get-ItemProperty 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Internet Settings'
    if ($proxyAfter.ProxyEnable -ne $proxyBefore.ProxyEnable -or $proxyAfter.ProxyServer -ne $proxyBefore.ProxyServer) {
        throw 'API fallback changed Windows System Proxy'
    }
    $tunAfter = @(Get-NetAdapter -Name 'throne-tun', 'throne-zeltun' -ErrorAction SilentlyContinue |
        Where-Object Status -eq 'Up' | Select-Object -ExpandProperty Name)
    if (($tunBefore -join ',') -ne ($tunAfter -join ',')) { throw 'API fallback changed a DigiThrone TUN adapter' }
    Write-Host "PASS: default bind denied=$defaultBindDenied, selected $addr; --print-connection and thronectl agree"
} finally {
    [Environment]::SetEnvironmentVariable('THRONE_ADDR', $oldAddr, 'Process')
    [Environment]::SetEnvironmentVariable('THRONE_KEY_FILE', $oldKey, 'Process')
    if ($app -and -not $app.HasExited) {
        Get-CimInstance Win32_Process -Filter "ParentProcessId = $($app.Id)" -ErrorAction SilentlyContinue |
            Where-Object Name -eq 'DigiThroneCore.exe' | ForEach-Object { Stop-Process -Id $_.ProcessId -Force -ErrorAction SilentlyContinue }
        Stop-Process -Id $app.Id -Force -ErrorAction SilentlyContinue
    }
}
