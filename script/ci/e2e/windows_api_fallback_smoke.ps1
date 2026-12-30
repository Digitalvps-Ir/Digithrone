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
$secondApp = $null
$explicitApp = $null
$envApp = $null
$savedApp = $null
$savedBlocker = $null
$oldSeedKey = [Environment]::GetEnvironmentVariable('DIGITHRONE_CI_KEY', 'Process')
$oldAddr = [Environment]::GetEnvironmentVariable('THRONE_ADDR', 'Process')
$oldKey = [Environment]::GetEnvironmentVariable('THRONE_KEY_FILE', 'Process')
$oldListen = [Environment]::GetEnvironmentVariable('THRONE_API_LISTEN', 'Process')
[Environment]::SetEnvironmentVariable('THRONE_API_LISTEN', $null, 'Process')
$proxyBefore = Get-ItemProperty 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Internet Settings'
$tunBefore = @(Get-NetAdapter -Name 'throne-tun', 'throne-zeltun' -ErrorAction SilentlyContinue |
    Where-Object Status -eq 'Up' | Select-Object -ExpandProperty Name)

function Read-Connection([string]$dataDir, [string]$label) {
    $stdout = Join-Path $work "$label.stdout"
    $stderr = Join-Path $work "$label.stderr"
    $client = Start-Process -FilePath $appExe -ArgumentList "--print-connection --data-dir `"$dataDir`"" `
        -NoNewWindow -Wait -PassThru -RedirectStandardOutput $stdout -RedirectStandardError $stderr
    $address = $null
    $keyFile = $null
    foreach ($line in @(Get-Content -LiteralPath $stdout -Encoding UTF8 -ErrorAction SilentlyContinue)) {
        if ($line -match '^export THRONE_ADDR=(.*)$') { $address = $Matches[1].Trim("'") }
        if ($line -match '^export THRONE_KEY_FILE=(.*)$') { $keyFile = $Matches[1].Trim("'") }
    }
    return [pscustomobject]@{ Address = $address; KeyFile = $keyFile; ExitCode = $client.ExitCode }
}

function Stop-TestInstance($process) {
    if (-not $process -or $process.HasExited) { return }
    Get-CimInstance Win32_Process -Filter "ParentProcessId = $($process.Id)" -ErrorAction SilentlyContinue |
        Where-Object Name -eq 'DigiThroneCore.exe' | ForEach-Object { Stop-Process -Id $_.ProcessId -Force -ErrorAction SilentlyContinue }
    Stop-Process -Id $process.Id -Force -ErrorAction SilentlyContinue
    $process.WaitForExit(5000) | Out-Null
}

function Snapshot-Network {
    $routes = @(Get-NetRoute -AddressFamily IPv4 -DestinationPrefix '0.0.0.0/0' -ErrorAction Stop |
        Sort-Object InterfaceIndex, NextHop, RouteMetric |
        ForEach-Object { "$($_.InterfaceIndex)|$($_.NextHop)|$($_.RouteMetric)" })
    $dns = @(Get-DnsClientServerAddress -AddressFamily IPv4 -ErrorAction Stop |
        Sort-Object InterfaceIndex |
        ForEach-Object { "$($_.InterfaceIndex)|$($_.ServerAddresses -join ',')" })
    return ($routes -join ';') + '|' + ($dns -join ';')
}
$networkBefore = Snapshot-Network

try {
    if (@(Get-NetTCPConnection -LocalPort 9095 -State Listen -ErrorAction SilentlyContinue).Count) {
        throw 'Default API port is occupied by a listener, not a Windows exclusion'
    }
    $probe = [Net.Sockets.TcpListener]::new([Net.IPAddress]::Loopback, 9095)
    $defaultBindDenied = $false
    try { $probe.Start() } catch [Net.Sockets.SocketException] { $defaultBindDenied = $true } finally { $probe.Stop() }

    $dataDir = Join-Path $work ('data ' + [char]0x645 + [char]0x633 + [char]0x6F22)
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
    while ($deadline.Elapsed.TotalSeconds -lt 60 -and (-not $addr -or -not $key)) {
        if ($app.HasExited) { throw "DigiThrone exited before the API started: $($app.ExitCode)" }
        $stdout = Join-Path $work 'connection.stdout'
        $stderr = Join-Path $work 'connection.stderr'
        $client = Start-Process -FilePath $appExe -ArgumentList "--print-connection --data-dir `"$dataDir`"" `
            -NoNewWindow -Wait -PassThru -RedirectStandardOutput $stdout -RedirectStandardError $stderr
        if ($client.ExitCode -eq 0) {
            foreach ($line in @(Get-Content -LiteralPath $stdout -Encoding UTF8 -ErrorAction SilentlyContinue)) {
                if ($line -match '^export THRONE_ADDR=(.*)$') { $addr = $Matches[1].Trim("'") }
                if ($line -match '^export THRONE_KEY_FILE=(.*)$') { $key = $Matches[1].Trim("'") }
            }
        }
        if (-not $addr -or -not $key) { Start-Sleep -Milliseconds 500 }
    }
    if (-not $addr -or -not $key) {
        $recentLog = Join-Path $dataDir 'config/logs/throne.log'
        Write-Host "Discovery client exit=$($client.ExitCode), stdout=$(Get-Content -LiteralPath $stdout -Raw -ErrorAction SilentlyContinue), stderr=$(Get-Content -LiteralPath $stderr -Raw -ErrorAction SilentlyContinue)"
        if (Test-Path -LiteralPath $recentLog) { Get-Content -LiteralPath $recentLog -Tail 30 | Write-Host }
        throw 'The selected API address or key was not discoverable through --print-connection'
    }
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
    # Reject lossy ANSI conversion even when the API listener is healthy.
    if (-not (Test-Path -LiteralPath $key -PathType Leaf) -or
        [IO.Path]::GetFullPath($key) -ne [IO.Path]::GetFullPath((Join-Path $dataDir 'config/api.key'))) {
        throw 'Discovery did not preserve the Unicode API key path'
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
    [Environment]::SetEnvironmentVariable('THRONE_ADDR', $oldAddr, 'Process')
    [Environment]::SetEnvironmentVariable('THRONE_KEY_FILE', $oldKey, 'Process')
    # When the OS reserves the default, each disposable instance must choose a
    # different loopback listener. A normally occupied default belongs to the
    # first instance and must never be silently stolen by the second one.
    $secondDir = Join-Path $work 'data-second'
    New-Item -ItemType Directory -Path $secondDir | Out-Null
    $secondApp = Start-Process -FilePath $appExe -ArgumentList "--headless --no-resume --data-dir `"$secondDir`"" -WindowStyle Hidden -PassThru
    $second = $null
    $deadline.Restart()
    while ($deadline.Elapsed.TotalSeconds -lt 20) {
        if ($secondApp.HasExited) { throw "Second DigiThrone instance exited: $($secondApp.ExitCode)" }
        $second = Read-Connection $secondDir 'second-connection'
        if ($second.Address) { break }
        Start-Sleep -Milliseconds 500
    }
    if ($defaultBindDenied) {
        if (-not $second.Address -or $second.Address -notmatch '^127\.0\.0\.1:(\d+)$' -or $second.Address -eq $addr) {
            throw "Reserved-port instances did not select distinct loopback ports: first=$addr second=$($second.Address)"
        }
        if (-not (Get-NetTCPConnection -LocalAddress '127.0.0.1' -LocalPort ([int]$Matches[1]) -State Listen -ErrorAction SilentlyContinue |
            Where-Object OwningProcess -eq $secondApp.Id)) { throw 'Second instance does not hold its discovered port' }
    } elseif ($second.Address) {
        throw "Second instance silently claimed a port despite the first owning 9095: $($second.Address)"
    }
    Stop-TestInstance $secondApp
    Stop-TestInstance $app

    # A restart must bind again and report its actual address. It may choose a
    # new ephemeral port when Windows reserves 9095.
    $app = Start-Process -FilePath $appExe -ArgumentList "--headless --no-resume --data-dir `"$dataDir`"" -WindowStyle Hidden -PassThru
    $restarted = $null
    $deadline.Restart()
    while ($deadline.Elapsed.TotalSeconds -lt 40) {
        if ($app.HasExited) { throw "Restarted DigiThrone exited: $($app.ExitCode)" }
        $restarted = Read-Connection $dataDir 'restart-connection'
        if ($restarted.Address) { break }
        Start-Sleep -Milliseconds 500
    }
    if (-not $restarted.Address -or $restarted.Address -notmatch '^127\.0\.0\.1:(\d+)$') {
        throw "Restarted instance did not publish a loopback listener: $($restarted.Address)"
    }
    if ($defaultBindDenied -eq ([int]$Matches[1] -eq 9095)) { throw 'Restart ignored default-port reservation state' }

    # An explicit flag must never be replaced with an auto-selected port.
    $portProbe = [Net.Sockets.TcpListener]::new([Net.IPAddress]::Loopback, 0)
    $portProbe.Start()
    $explicitPort = ([Net.IPEndPoint]$portProbe.LocalEndpoint).Port
    $portProbe.Stop()
    $explicitDir = Join-Path $work 'data-explicit'
    New-Item -ItemType Directory -Path $explicitDir | Out-Null
    $explicitApp = Start-Process -FilePath $appExe -ArgumentList "--headless --no-resume --data-dir `"$explicitDir`" --api-listen 127.0.0.1:$explicitPort" -WindowStyle Hidden -PassThru
    $explicit = $null
    $deadline.Restart()
    while ($deadline.Elapsed.TotalSeconds -lt 40) {
        if ($explicitApp.HasExited) { throw "Explicit-listener DigiThrone exited: $($explicitApp.ExitCode)" }
        $explicit = Read-Connection $explicitDir 'explicit-connection'
        if ($explicit.Address) { break }
        Start-Sleep -Milliseconds 500
    }
    if ($explicit.Address -ne "127.0.0.1:$explicitPort") { throw "Explicit --api-listen was changed: $($explicit.Address)" }
    Stop-TestInstance $explicitApp

    # An environment-selected listener is also authoritative.
    $portProbe = [Net.Sockets.TcpListener]::new([Net.IPAddress]::Loopback, 0)
    $portProbe.Start()
    $envPort = ([Net.IPEndPoint]$portProbe.LocalEndpoint).Port
    $portProbe.Stop()
    $envDir = Join-Path $work 'data-env'
    New-Item -ItemType Directory -Path $envDir | Out-Null
    [Environment]::SetEnvironmentVariable('THRONE_API_LISTEN', "127.0.0.1:$envPort", 'Process')
    $envApp = Start-Process -FilePath $appExe -ArgumentList "--headless --no-resume --data-dir `"$envDir`"" -WindowStyle Hidden -PassThru
    [Environment]::SetEnvironmentVariable('THRONE_API_LISTEN', $oldListen, 'Process')
    $envSelected = $null
    $deadline.Restart()
    while ($deadline.Elapsed.TotalSeconds -lt 40) {
        if ($envApp.HasExited) { throw "Environment-listener DigiThrone exited: $($envApp.ExitCode)" }
        $envSelected = Read-Connection $envDir 'env-connection'
        if ($envSelected.Address) { break }
        Start-Sleep -Milliseconds 500
    }
    if ($envSelected.Address -ne "127.0.0.1:$envPort") { throw "THRONE_API_LISTEN was changed: $($envSelected.Address)" }
    Stop-TestInstance $envApp

    # A saved port is operator-owned. When it is available, the listener must
    # use it exactly; when another process owns it, it must not fall back.
    $savedDir = Join-Path $work 'data-saved'
    $savedConfig = Join-Path $savedDir 'config'
    New-Item -ItemType Directory -Path $savedConfig -Force | Out-Null
    $portProbe = [Net.Sockets.TcpListener]::new([Net.IPAddress]::Loopback, 0)
    $portProbe.Start()
    $savedPort = ([Net.IPEndPoint]$portProbe.LocalEndpoint).Port
    $portProbe.Stop()
    $keyBytes = New-Object byte[] 32
    [Security.Cryptography.RandomNumberGenerator]::Fill($keyBytes)
    $testKey = [Convert]::ToBase64String($keyBytes).TrimEnd('=').Replace('+', '-').Replace('/', '_')
    [Environment]::SetEnvironmentVariable('DIGITHRONE_CI_KEY', $testKey, 'Process')
    $seed = 'import os,sqlite3,sys; db=sqlite3.connect(sys.argv[1]); db.execute("CREATE TABLE settings (key TEXT PRIMARY KEY, value TEXT NOT NULL)"); db.executemany("INSERT INTO settings (key,value) VALUES (?,?)", [("remote_api_enable","true"),("remote_api_lan","false"),("remote_api_port",sys.argv[2]),("remote_api_key",os.environ["DIGITHRONE_CI_KEY"])]); db.commit(); db.close()'
    & python -c $seed (Join-Path $savedConfig 'throne.db') $savedPort
    if ($LASTEXITCODE -ne 0) { throw 'Could not seed the saved API settings fixture' }
    [Environment]::SetEnvironmentVariable('DIGITHRONE_CI_KEY', $oldSeedKey, 'Process')
    $savedApp = Start-Process -FilePath $appExe -ArgumentList "--headless --no-resume --data-dir `"$savedDir`"" -WindowStyle Hidden -PassThru
    $saved = $null
    $deadline.Restart()
    while ($deadline.Elapsed.TotalSeconds -lt 40) {
        if ($savedApp.HasExited) { throw "Saved-settings DigiThrone exited: $($savedApp.ExitCode)" }
        $saved = Read-Connection $savedDir 'saved-connection'
        if ($saved.Address) { break }
        Start-Sleep -Milliseconds 500
    }
    if ($saved.Address -ne "127.0.0.1:$savedPort") { throw "Saved API port was renumbered: $($saved.Address)" }
    if (-not (Get-NetTCPConnection -LocalAddress '127.0.0.1' -LocalPort $savedPort -State Listen -ErrorAction SilentlyContinue |
        Where-Object OwningProcess -eq $savedApp.Id)) { throw 'Saved API port is not owned by DigiThrone' }
    Stop-TestInstance $savedApp
    $savedBlocker = [Net.Sockets.TcpListener]::new([Net.IPAddress]::Loopback, $savedPort)
    $savedBlocker.Start()
    $savedApp = Start-Process -FilePath $appExe -ArgumentList "--headless --no-resume --data-dir `"$savedDir`"" -WindowStyle Hidden -PassThru
    Start-Sleep -Seconds 5
    if ($savedApp.HasExited) { throw "Saved blocked-port DigiThrone exited: $($savedApp.ExitCode)" }
    $blocked = Read-Connection $savedDir 'saved-blocked-connection'
    if ($blocked.Address) { throw "Blocked saved port fell back to $($blocked.Address)" }
    if (Get-NetTCPConnection -OwningProcess $savedApp.Id -State Listen -ErrorAction SilentlyContinue |
        Where-Object LocalAddress -eq '127.0.0.1') { throw 'Blocked saved API started an unexpected loopback listener' }
    Stop-TestInstance $savedApp
    $savedBlocker.Stop()
    $savedBlocker = $null

    $proxyAfter = Get-ItemProperty 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Internet Settings'
    if ($proxyAfter.ProxyEnable -ne $proxyBefore.ProxyEnable -or $proxyAfter.ProxyServer -ne $proxyBefore.ProxyServer) {
        throw 'API fallback changed Windows System Proxy'
    }
    $tunAfter = @(Get-NetAdapter -Name 'throne-tun', 'throne-zeltun' -ErrorAction SilentlyContinue |
        Where-Object Status -eq 'Up' | Select-Object -ExpandProperty Name)
    if (($tunBefore -join ',') -ne ($tunAfter -join ',')) { throw 'API fallback changed a DigiThrone TUN adapter' }
    if ((Snapshot-Network) -ne $networkBefore) { throw 'API fallback changed default routes or DNS servers' }
    Write-Host "PASS: default denied=$defaultBindDenied, selected=$addr, second=$($second.Address), restart=$($restarted.Address), explicit, env and saved ports authoritative"
} finally {
    [Environment]::SetEnvironmentVariable('THRONE_ADDR', $oldAddr, 'Process')
    [Environment]::SetEnvironmentVariable('THRONE_KEY_FILE', $oldKey, 'Process')
    [Environment]::SetEnvironmentVariable('THRONE_API_LISTEN', $oldListen, 'Process')
    [Environment]::SetEnvironmentVariable('DIGITHRONE_CI_KEY', $oldSeedKey, 'Process')
    Stop-TestInstance $savedApp
    if ($savedBlocker) { $savedBlocker.Stop() }
    Stop-TestInstance $envApp
    Stop-TestInstance $explicitApp
    Stop-TestInstance $secondApp
    Stop-TestInstance $app
}
