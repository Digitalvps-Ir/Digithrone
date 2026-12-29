#Requires -Version 7.2
<#
Exercise the implicit API listener when Windows excludes its default port.
Only run on a disposable GitHub Actions runner. The exclusion is active-store
only and removed in finally; no VPN route, adapter or System Proxy is enabled.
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
$addedExclusion = $false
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
    $free = $false
    try { $probe.Start(); $free = $true } catch [Net.Sockets.SocketException] {} finally { $probe.Stop() }
    if ($free) {
        & netsh interface ipv4 add excludedportrange protocol=tcp startport=9095 numberofports=1 store=active | Out-Null
        if ($LASTEXITCODE -ne 0) { throw 'Could not reserve the default API port on the disposable runner' }
        $addedExclusion = $true
    }
    try { $probe.Start(); throw 'Default API port remained bindable after exclusion' }
    catch [Net.Sockets.SocketException] {} finally { $probe.Stop() }

    $dataDir = Join-Path $work 'data'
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
    if ($addr -notmatch '^127\.0\.0\.1:(\d+)$' -or [int]$Matches[1] -eq 9095) {
        throw "Fallback was not a different IPv4 loopback port: $addr"
    }
    [Environment]::SetEnvironmentVariable('THRONE_ADDR', $addr, 'Process')
    [Environment]::SetEnvironmentVariable('THRONE_KEY_FILE', $key, 'Process')
    $status = & $Thronectl --json status 2>&1
    if ($LASTEXITCODE -ne 0 -or -not (($status -join "`n") | ConvertFrom-Json).core) {
        throw "thronectl could not use the discovered API: $status"
    }
    $proxyAfter = Get-ItemProperty 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Internet Settings'
    if ($proxyAfter.ProxyEnable -ne $proxyBefore.ProxyEnable -or $proxyAfter.ProxyServer -ne $proxyBefore.ProxyServer) {
        throw 'API fallback changed Windows System Proxy'
    }
    $tunAfter = @(Get-NetAdapter -Name 'throne-tun', 'throne-zeltun' -ErrorAction SilentlyContinue |
        Where-Object Status -eq 'Up' | Select-Object -ExpandProperty Name)
    if (($tunBefore -join ',') -ne ($tunAfter -join ',')) { throw 'API fallback changed a DigiThrone TUN adapter' }
    Write-Host "PASS: excluded 9095 fell back to $addr; --print-connection and thronectl agree"
} finally {
    [Environment]::SetEnvironmentVariable('THRONE_ADDR', $oldAddr, 'Process')
    [Environment]::SetEnvironmentVariable('THRONE_KEY_FILE', $oldKey, 'Process')
    if ($app -and -not $app.HasExited) {
        Get-CimInstance Win32_Process -Filter "ParentProcessId = $($app.Id)" -ErrorAction SilentlyContinue |
            Where-Object Name -eq 'DigiThroneCore.exe' | ForEach-Object { Stop-Process -Id $_.ProcessId -Force -ErrorAction SilentlyContinue }
        Stop-Process -Id $app.Id -Force -ErrorAction SilentlyContinue
    }
    if ($addedExclusion) {
        & netsh interface ipv4 delete excludedportrange protocol=tcp startport=9095 numberofports=1 store=active | Out-Null
        if ($LASTEXITCODE -ne 0) { Write-Warning 'Could not remove the temporary active-store TCP exclusion' }
    }
}
