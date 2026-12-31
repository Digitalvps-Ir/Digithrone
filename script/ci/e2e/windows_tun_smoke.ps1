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
$PSNativeCommandUseErrorActionPreference = $false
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

function Test-InboundListener([int]$port) {
    return @(Get-NetTCPConnection -LocalPort $port -State Listen -ErrorAction SilentlyContinue).Count -gt 0
}

# The mode matrix below runs only on a disposable Windows runner.
function Set-FixtureRoute([string]$action, [int]$routeId, [int]$profileId) {
    $rules = @{ proxy = ''; direct = ''; block = '' }
    $rules[$action] = "ip:${target}`n"
    $body = @{ simple = $rules } | ConvertTo-Json -Compress
    Invoke-Ctl -arguments @('--timeout', '60s', 'call', 'PUT', "v1/routes/$routeId", '--body', $body) | Out-Null
    Invoke-Ctl -arguments @('--timeout', '90s', 'call', 'PUT', 'v1/connection', '--body', (@{ profile = $profileId; restart = $true } | ConvertTo-Json -Compress)) | Out-Null
    Wait-For "route $action applied" 30 { (Get-Status).state -eq 'running' -and -not (Get-Status).restart_needed }
}

function Get-FixtureConnectCount {
    if (-not (Test-Path -LiteralPath $fixtureLog)) { return 0 }
    return @((Get-Content -LiteralPath $fixtureLog) | Where-Object {
        $_ -match "CONNECT (?:$([regex]::Escape($target))|127\.0\.0\.1):$httpPort -> 127\.0\.0\.1:$httpPort ok"
    }).Count
}

function Invoke-Target([int]$timeoutSeconds = 8) {
    $code = & curl.exe -4 --noproxy '*' --silent --show-error --connect-timeout 3 --max-time $timeoutSeconds --output NUL --write-out '%{http_code}' "http://${target}:$httpPort/" 2>$null
    return [pscustomobject]@{ Code = $code; Exit = $LASTEXITCODE }
}

function Move-InboundPort([int]$oldPort, [int]$newPort, [string]$tunAdapter = '') {
    if (-not (Test-InboundListener $oldPort) -or (Test-InboundListener $newPort)) {
        throw "Unexpected listener state before moving inbound $oldPort -> $newPort"
    }
    Invoke-Ctl -arguments @('settings', 'set', "inbound_port=$newPort") | Out-Null
    Wait-For "inbound moved to $newPort" 40 {
        $s = Get-Status
        $adapterReady = -not $tunAdapter -or (Get-NetAdapter -Name $tunAdapter -ErrorAction SilentlyContinue).Status -eq 'Up'
        $s.state -eq 'running' -and [int]$s.inbound.port -eq $newPort -and -not $s.restart_needed -and
            (Test-InboundListener $newPort) -and -not (Test-InboundListener $oldPort) -and $adapterReady -and
            $s.reload_recovery.state -eq 'applied' -and [int]$s.reload_recovery.previous_port -eq $oldPort -and
            [int]$s.reload_recovery.requested_port -eq $newPort
    }
}

function Test-BuildFailureRetainsConnection([int]$oldPort, [int]$newPort, [int]$profileId, [int]$originalRouteId,
                                           [string]$tunAdapter = '') {
    $auxFile = Join-Path $work "aux-$newPort.txt"
    Set-Content -LiteralPath $auxFile -Value "socks5://127.0.0.1:$($socksPort + $newPort % 100)#unused-aux-$newPort" -Encoding ascii
    $aux = Invoke-Ctl -arguments @('--json', 'import', $auxFile) | ConvertFrom-Json
    if ($aux.imported -ne 1 -or -not $aux.profile_ids) { throw 'Auxiliary profile was not imported' }
    $auxId = [int]$aux.profile_ids[0]
    $routeBody = @{
        kind = 'rules'; name = "e2e-failed-reload-$newPort"; default_outbound = -1
        simple = @{ proxy = "ip:${target}`n" }
        rules = @(@{ type = 'custom'; name = 'unused-auxiliary'; attributes = @{
            action = 'route'; outbound = $auxId; domain_suffix = @('unused.invalid')
        } })
    } | ConvertTo-Json -Depth 8 -Compress
    $created = Invoke-Ctl -arguments @('--json', 'call', 'POST', 'v1/routes', '--body', $routeBody) | ConvertFrom-Json
    $brokenRouteId = [int]$created.route.id
    if ($brokenRouteId -lt 0) { throw 'Failure fixture route was not created' }
    Invoke-Ctl -arguments @('--timeout', '60s', 'route', "$brokenRouteId") | Out-Null
    Invoke-Ctl -arguments @('--timeout', '90s', 'call', 'PUT', 'v1/connection', '--body',
        (@{ profile = $profileId; restart = $true } | ConvertTo-Json -Compress)) | Out-Null
    Wait-For 'auxiliary route started' 30 { (Get-Status).state -eq 'running' -and -not (Get-Status).restart_needed }
    $deleted = Invoke-Ctl -arguments @('--json', 'call', 'DELETE', 'v1/profiles', '--body',
        (@{ profiles = @($auxId); wait = $true } | ConvertTo-Json -Compress)) | ConvertFrom-Json
    if ([int]$deleted.deleted -ne 1) { throw 'Auxiliary profile was not deleted' }
    if ((Get-Status).state -ne 'running') { throw 'Deleting the unused auxiliary stopped the old connection' }
    Invoke-Ctl -arguments @('settings', 'set', "inbound_port=$newPort") | Out-Null
    Wait-For 'failed reload kept the previous listener' 40 {
        $s = Get-Status
        $adapterReady = -not $tunAdapter -or (Get-NetAdapter -Name $tunAdapter -ErrorAction SilentlyContinue).Status -eq 'Up'
        $s.state -eq 'running' -and [int]$s.inbound.port -eq $oldPort -and
            $s.reload_recovery.state -eq 'retained' -and $s.reload_recovery.reason -eq 'build_failed' -and
            [int]$s.reload_recovery.previous_port -eq $oldPort -and [int]$s.reload_recovery.requested_port -eq $newPort -and
            (Test-InboundListener $oldPort) -and -not (Test-InboundListener $newPort) -and $adapterReady
    }
    $code = & curl.exe -4 --proxy "http://127.0.0.1:$oldPort" --noproxy '' --silent --show-error --connect-timeout 5 --max-time 12 --output NUL --write-out '%{http_code}' "http://${target}:$httpPort/"
    if ($LASTEXITCODE -ne 0 -or $code -ne '204') { throw 'Previous proxy listener did not survive the failed config build' }
    if ($tunAdapter) {
        $direct = Invoke-Target
        if ($direct.Exit -ne 0 -or $direct.Code -ne '204') { throw 'Previous TUN route did not survive the failed config build' }
    }
    Write-Host "PASS: $($tunAdapter ? $tunAdapter : 'Core Only') retained its previous connection and saved port after a real build failure"
    Invoke-Ctl -arguments @('--timeout', '60s', 'route', "$originalRouteId") | Out-Null
    Invoke-Ctl -arguments @('--timeout', '90s', 'call', 'PUT', 'v1/connection', '--body',
        (@{ profile = $profileId; restart = $true } | ConvertTo-Json -Compress)) | Out-Null
    Wait-For 'original route restored after failure fixture' 30 { (Get-Status).state -eq 'running' -and -not (Get-Status).restart_needed }
}

function Restart-WithAppSplit([string]$mode, [string]$selectedApp, [int]$profileId, [string]$engine = 'sing-box') {
    Invoke-Ctl -arguments @('--timeout', '60s', 'call', 'POST', 'v1/shutdown') | Out-Null
    Wait-For 'headless shutdown' 30 { $appProcess.HasExited }
    Wait-For 'previous TUN adapters down' 30 {
        (Get-NetAdapter -Name 'throne-tun' -ErrorAction SilentlyContinue).Status -ne 'Up' -and
        (Get-NetAdapter -Name 'throne-zeltun' -ErrorAction SilentlyContinue).Status -ne 'Up'
    }
    $dbPath = Join-Path $dataDir 'config/throne.db'
    $python = 'import json,sqlite3,sys; db=sqlite3.connect(sys.argv[1]); db.executemany("INSERT INTO settings (key,value) VALUES (?,?) ON CONFLICT(key) DO UPDATE SET value=excluded.value", [("split_tunnel_mode",sys.argv[2]),("split_tunnel_apps",json.dumps([sys.argv[3]])),("tun_engine",sys.argv[4])]); db.commit(); db.close()'
    & python -c $python $dbPath $mode $selectedApp $engine
    if ($LASTEXITCODE -ne 0) { throw 'Could not set isolated split-tunnel settings' }
    $script:appProcess = Start-Process -FilePath $appExe -ArgumentList @('--headless', '--no-resume', '--data-dir', $dataDir) -PassThru -WindowStyle Hidden
    # The API address and key file belong to this disposable data directory and survive a
    # process restart. Re-launching --print-connection here can hand off to the just-started
    # instance instead of printing, making the test fail despite a healthy API.
    Wait-For 'headless API after split change' 60 {
        if ($appProcess.HasExited) { throw "DigiThrone exited while starting split mode $mode" }
        try { (Get-Status).core } catch { $false }
    }
    Invoke-Ctl -arguments @('--timeout', '60s', 'tun', 'on') | Out-Null
    Invoke-Ctl -arguments @('--timeout', '90s', 'connect', "$profileId") | Out-Null
    $adapterName = if ($engine -eq 'zeltun') { 'throne-zeltun' } else { 'throne-tun' }
    Wait-For 'TUN after app split change' 30 { (Get-NetAdapter -Name $adapterName -ErrorAction SilentlyContinue).Status -eq 'Up' }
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

    $upstreamFile = Join-Path $work 'upstream-147.json'
    [IO.File]::WriteAllText($upstreamFile,
        '{"outbounds":[{"type":"ikev2-client","tag":"ike-fixture","server":"127.0.0.1","server_port":500,"auth":"psk","pre_shared_key":"fixture-secret"},{"type":"masque-client","tag":"masque-fixture","server":"127.0.0.1","server_port":443,"username":"user","password":"fixture-secret","path":"/vpn","tls":{"enabled":true}}]}')
    $newProfiles = Invoke-Ctl -arguments @('--json', 'import', $upstreamFile) | ConvertFrom-Json
    if ($newProfiles.imported -ne 2 -or $newProfiles.profile_ids.Count -ne 2) {
        throw ("Protocol fixture import failed: imported=" + $newProfiles.imported + " failed=" + $newProfiles.failed + " issues=" + (($newProfiles.issues | ForEach-Object message) -join "; "))
    }
    $storedTypes = @()
    foreach ($fixtureId in @($newProfiles.profile_ids)) {
        $fixtureConfig = Invoke-Ctl -arguments @('--json', 'call', 'GET', "v1/profiles/$fixtureId/config") | ConvertFrom-Json
        $storedTypes += $fixtureConfig.type
        if ($fixtureConfig.outbound.type -ne $fixtureConfig.type) { throw 'Protocol fixture changed type after import' }
    }
    if ($storedTypes -notcontains 'ikev2' -or $storedTypes -notcontains 'masque-client') {
        throw 'Protocol fixtures were not retained as IKEv2 and generic MASQUE'
    }
    $removed = Invoke-Ctl -arguments @('--json', 'call', 'DELETE', 'v1/profiles', '--body',
        (@{ profiles = @($newProfiles.profile_ids); wait = $true } | ConvertTo-Json -Compress)) | ConvertFrom-Json
    if ($removed.deleted -ne 2) { throw 'Protocol fixtures were not cleaned up' }
    Write-Host 'PASS: IKEv2 and generic MASQUE imported and were removed'
    Set-Content -LiteralPath $profileFile -Value "socks5://127.0.0.1:$socksPort#e2e-windows-tun" -Encoding ascii
    $imported = Invoke-Ctl -arguments @('--json', 'import', $profileFile) | ConvertFrom-Json
    if ($imported.imported -ne 1 -or -not $imported.profile_ids) { throw 'Fixture profile was not imported' }
    $profileId = [int]$imported.profile_ids[0]
    # Emulate the exact exclusive RAS lease from another process. No network changes.
    $leasePath = Join-Path $env:LOCALAPPDATA 'DigiThrone-network-v1.lock'
    $lease = [IO.File]::Open($leasePath, 'OpenOrCreate', 'ReadWrite', 'None')
    try {
        $attempt = & $Thronectl --timeout 15s connect "$profileId" 2>&1
        if ($LASTEXITCODE -eq 0) { throw 'Profile accepted while RAS reserved the network' }
        $current = Get-Status
        if ($current.state -ne 'idle' -or $current.tun) { throw 'Busy profile attempt changed state' }
        $null = & $Thronectl --timeout 15s tun on 2>&1
        if ((Get-Status).tun) { throw 'TUN enabled over an exclusive RAS lease' }
    } finally { $lease.Dispose() }
    Write-Host 'PASS: external Windows VPN lease excludes profiles and TUN'
    $routeBody = @{ kind = 'rules'; name = 'e2e-split'; default_outbound = -1; simple = @{ proxy = "ip:${target}`n" } } | ConvertTo-Json -Compress
    $created = Invoke-Ctl -arguments @('--json', 'call', 'POST', 'v1/routes', '--body', $routeBody) | ConvertFrom-Json
    $routeId = [int]$created.route.id
    if ($routeId -lt 0) { throw 'Fixture split route was not created' }
    Invoke-Ctl -arguments @('--timeout', '60s', 'route', "$routeId") | Out-Null
    Invoke-Ctl -arguments @('--timeout', '90s', 'connect', "$profileId") | Out-Null
    $status = Get-Status
    if ($status.state -ne 'running' -or $status.tun -or -not $status.inbound.enabled) { throw 'Core-only mixed inbound did not start' }
    $inbound = $status.inbound
    $mixedUrl = "http://$($inbound.address):$($inbound.port)"
    $mixedCode = & curl.exe -4 --proxy $mixedUrl --noproxy '' --silent --show-error --connect-timeout 5 --max-time 12 --output NUL --write-out '%{http_code}' "http://${target}:$httpPort/"
    if ($LASTEXITCODE -ne 0 -or $mixedCode -ne '204' -or (Get-FixtureConnectCount) -lt 1) { throw 'Core-only mixed inbound did not proxy through the selected SOCKS profile' }
    Write-Host 'PASS: core-only mixed inbound traversed the selected profile'

    if ([int]$inbound.port -ne 2080) { throw "Disposable app did not start on the expected old port 2080: $($inbound.port)" }
    Move-InboundPort -oldPort 2080 -newPort 10808
    $mixedUrl = 'http://127.0.0.1:10808'
    $before = Get-FixtureConnectCount
    $movedCode = & curl.exe -4 --proxy $mixedUrl --noproxy '' --silent --show-error --connect-timeout 5 --max-time 12 --output NUL --write-out '%{http_code}' "http://${target}:$httpPort/"
    if ($LASTEXITCODE -ne 0 -or $movedCode -ne '204' -or (Get-FixtureConnectCount) -le $before) {
        throw 'Core-only request did not use the new mixed inbound port'
    }
    $oldCode = & curl.exe -4 --proxy 'http://127.0.0.1:2080' --noproxy '' --silent --connect-timeout 2 --max-time 3 --output NUL --write-out '%{http_code}' "http://${target}:$httpPort/" 2>$null
    if ($LASTEXITCODE -eq 0 -or $oldCode -eq '204') { throw 'Old port 2080 still accepts proxy requests' }
    Write-Host 'PASS: Core Only automatically moved 2080 to 10808; the old port closed and the new port proxied'

    Test-BuildFailureRetainsConnection -oldPort 10808 -newPort 19084 -profileId $profileId -originalRouteId $routeId

    & $Thronectl settings set 'inbound_port=5533' 2>$null | Out-Null
    if ($LASTEXITCODE -eq 0 -or [int](Get-Status).inbound.port -ne 10808 -or -not (Test-InboundListener 10808)) {
        throw 'A conflicting DNS/mixed inbound port was not rejected cleanly'
    }
    Write-Host 'PASS: conflicting inbound port was rejected without disturbing the current listener'

    $occupied = [System.Net.Sockets.TcpListener]::new([System.Net.IPAddress]::Loopback, 19081)
    $occupied.Start()
    try {
        & $Thronectl settings set 'inbound_port=19081' 2>$null | Out-Null
        $accepted = $LASTEXITCODE -eq 0
        if ($accepted -or [int](Get-Status).inbound.port -ne 10808 -or -not (Test-InboundListener 10808)) {
            throw 'An externally occupied inbound port was accepted or disrupted the active listener'
        }
    } finally {
        $occupied.Stop()
    }
    Write-Host 'PASS: externally occupied inbound port was rejected before reloading the active connection'

    Set-FixtureRoute -action 'direct' -routeId $routeId -profileId $profileId
    $before = Get-FixtureConnectCount
    $direct = & curl.exe -4 --proxy $mixedUrl --noproxy '' --silent --connect-timeout 3 --max-time 7 --output NUL --write-out '%{http_code}' "http://${target}:$httpPort/" 2>$null
    $appLog = Get-Content -LiteralPath (Join-Path $dataDir 'config/logs/throne.log') -Raw
    if ($direct -eq '204' -or (Get-FixtureConnectCount) -ne $before -or
        $appLog -notmatch "outbound/direct\[direct\]: outbound connection to $([regex]::Escape($target)):$httpPort") {
        throw "Direct split route did not use the direct outbound (HTTP $direct)"
    }
    Write-Host 'PASS: direct split route bypassed the selected proxy'

    Set-FixtureRoute -action 'block' -routeId $routeId -profileId $profileId
    $before = Get-FixtureConnectCount
    $blocked = & curl.exe -4 --proxy $mixedUrl --noproxy '' --silent --connect-timeout 3 --max-time 7 --output NUL --write-out '%{http_code}' "http://${target}:$httpPort/" 2>$null
    if ($blocked -eq '204' -or (Get-FixtureConnectCount) -ne $before) { throw "Block split route unexpectedly used the SOCKS profile (HTTP $blocked)" }
    Write-Host 'PASS: block split route rejected traffic before the selected proxy'

    Set-FixtureRoute -action 'proxy' -routeId $routeId -profileId $profileId
    $mixedCode = & curl.exe -4 --proxy $mixedUrl --noproxy '' --silent --show-error --connect-timeout 5 --max-time 12 --output NUL --write-out '%{http_code}' "http://${target}:$httpPort/"
    if ($LASTEXITCODE -ne 0 -or $mixedCode -ne '204') { throw 'Proxy split route did not recover after direct/block transitions' }
    Write-Host 'PASS: proxy split route recovered after route changes'

    Invoke-Ctl -arguments @('--timeout', '60s', 'tun', 'on') | Out-Null
    Wait-For 'TUN adapter' 30 { (Get-NetAdapter -Name 'throne-tun' -ErrorAction SilentlyContinue).Status -eq 'Up' }
    $status = Get-Status
    if ($status.state -ne 'running' -or -not $status.tun) { throw 'Profile did not reach running TUN state' }

    $before = Get-FixtureConnectCount
    $response = Invoke-Target
    if ($response.Exit -ne 0 -or $response.Code -ne '204') { throw "TUN fixture returned $($response.Code)" }
    Wait-For 'TUN SOCKS fixture record' 10 { (Get-FixtureConnectCount) -gt $before }
    Write-Host 'PASS: direct HTTP request traversed throne-tun and the selected SOCKS profile'

    Move-InboundPort -oldPort 10808 -newPort 19082 -tunAdapter 'throne-tun'
    $before = Get-FixtureConnectCount
    $movedTun = Invoke-Target
    if ($movedTun.Exit -ne 0 -or $movedTun.Code -ne '204' -or (Get-FixtureConnectCount) -le $before) {
        throw 'sing-box TUN did not use the changed mixed inbound port after restart'
    }
    Write-Host 'PASS: sing-box TUN automatically moved 10808 to 19082 without a stale listener or broken traffic'

    # --resolve supplies only an IP to TUN. The HTTP Host must be sniffed before
    # this modifiable Raw route can match its domain rule; otherwise final=direct
    # hits the unreachable documentation address instead of the SOCKS fixture.
    $rawJson = @{ rules = @(@{ domain = @('fixture.test'); action = 'route'; outbound = -1 }); final = -2; rule_set = @(@{ type = 'local'; tag = 'geoip-ir'; format = 'binary'; path = 'Z:\missing-old-pc\geoip-ir.srs' }) } | ConvertTo-Json -Compress -Depth 6
    $rawBody = @{ kind = 'raw'; name = 'e2e-raw-domain'; raw_route = $rawJson; prevent_modifications = $false } | ConvertTo-Json -Compress -Depth 6
    $rawCreated = Invoke-Ctl -arguments @('--json', 'call', 'POST', 'v1/routes', '--body', $rawBody) | ConvertFrom-Json
    $rawRouteId = [int]$rawCreated.route.id
    if ($rawRouteId -lt 0) { throw 'Raw domain routing fixture was not created' }
    Invoke-Ctl -arguments @('--timeout', '60s', 'route', "$rawRouteId") | Out-Null
    Invoke-Ctl -arguments @('--timeout', '90s', 'call', 'PUT', 'v1/connection', '--body',
        (@{ profile = $profileId; restart = $true } | ConvertTo-Json -Compress)) | Out-Null
    Wait-For 'Raw domain route applied' 30 { (Get-Status).state -eq 'running' -and -not (Get-Status).restart_needed }
    $before = Get-FixtureConnectCount
    $rawDomainCode = & curl.exe -4 --resolve "fixture.test:${httpPort}:${target}" --noproxy '*' --silent --show-error --connect-timeout 4 --max-time 10 --output NUL --write-out '%{http_code}' "http://fixture.test:$httpPort/"
    if ($LASTEXITCODE -ne 0 -or $rawDomainCode -ne '204' -or (Get-FixtureConnectCount) -le $before) {
        throw 'Raw TUN domain rule did not proxy traffic identified by sniffing'
    }
    Write-Host 'PASS: modifiable Raw TUN route sniffed Host and matched the domain rule'
    Invoke-Ctl -arguments @('--timeout', '60s', 'route', "$routeId") | Out-Null
    Invoke-Ctl -arguments @('--timeout', '90s', 'call', 'PUT', 'v1/connection', '--body',
        (@{ profile = $profileId; restart = $true } | ConvertTo-Json -Compress)) | Out-Null
    Wait-For 'structured route restored' 30 { (Get-Status).state -eq 'running' -and -not (Get-Status).restart_needed }

    Set-FixtureRoute -action 'block' -routeId $routeId -profileId $profileId
    Wait-For 'TUN after split-route restart' 30 { (Get-NetAdapter -Name 'throne-tun' -ErrorAction SilentlyContinue).Status -eq 'Up' }
    $before = Get-FixtureConnectCount
    $blockedTun = Invoke-Target
    if ($blockedTun.Code -eq '204' -or (Get-FixtureConnectCount) -ne $before) { throw 'TUN block route unexpectedly reached the selected SOCKS profile' }
    Write-Host 'PASS: TUN block split route rejected traffic before the selected proxy'

    Set-FixtureRoute -action 'proxy' -routeId $routeId -profileId $profileId
    Wait-For 'TUN after proxy-route restart' 30 { (Get-NetAdapter -Name 'throne-tun' -ErrorAction SilentlyContinue).Status -eq 'Up' }
    $recoveredTun = Invoke-Target
    if ($recoveredTun.Exit -ne 0 -or $recoveredTun.Code -ne '204') { throw 'TUN proxy route did not recover after the block route' }
    Write-Host 'PASS: TUN proxy split route recovered after the block route'

    foreach ($cycle in 1..3) {
        Invoke-Ctl -arguments @('--timeout', '60s', 'tun', 'off') | Out-Null
        Wait-For 'TUN stopped between toggles' 30 {
            -not (Get-Status).tun -and (Get-NetAdapter -Name 'throne-tun' -ErrorAction SilentlyContinue).Status -ne 'Up'
        }
        Invoke-Ctl -arguments @('--timeout', '60s', 'tun', 'on') | Out-Null
        Wait-For 'TUN restored without another connect' 30 {
            $current = Get-Status
            $current.state -eq 'running' -and $current.tun -and (Get-NetAdapter -Name 'throne-tun' -ErrorAction SilentlyContinue).Status -eq 'Up'
        }
        $baselineCount = Get-FixtureConnectCount
        $afterToggle = Invoke-Target
        if ($afterToggle.Exit -ne 0 -or $afterToggle.Code -ne '204') {
            throw "TUN toggle $cycle did not carry traffic through the selected SOCKS profile"
        }
        Wait-For "SOCKS fixture after toggle $cycle" 10 { (Get-FixtureConnectCount) -gt $baselineCount }
        Write-Host "PASS: TUN toggle $cycle carried traffic without another connect"
    }

    Invoke-Ctl -arguments @('--timeout', '90s', 'tun', 'off') | Out-Null
    Wait-For 'TUN disabled in status' 30 { -not (Get-Status).tun }
    Wait-For 'TUN adapter removed or down' 30 { (Get-NetAdapter -Name 'throne-tun' -ErrorAction SilentlyContinue).Status -ne 'Up' }
    Invoke-Ctl -arguments @('--timeout', '60s', 'disconnect') | Out-Null
    Write-Host 'PASS: TUN shut down and the adapter is no longer up'

    Restart-WithAppSplit -mode 'exclude' -selectedApp 'curl.exe' -profileId $profileId
    $before = Get-FixtureConnectCount
    $excluded = Invoke-Target
    if ($excluded.Code -eq '204' -or (Get-FixtureConnectCount) -ne $before) { throw 'Per-app exclude mode did not bypass the SOCKS profile for curl.exe' }
    Write-Host 'PASS: per-app exclude mode bypassed the selected profile'

    Restart-WithAppSplit -mode 'include' -selectedApp 'notepad.exe' -profileId $profileId
    $before = Get-FixtureConnectCount
    $notIncluded = Invoke-Target
    if ($notIncluded.Code -eq '204' -or (Get-FixtureConnectCount) -ne $before) { throw 'Per-app include mode proxied an unlisted application' }
    Write-Host 'PASS: per-app include mode bypassed an unlisted application'

    Restart-WithAppSplit -mode 'include' -selectedApp 'curl.exe' -profileId $profileId
    $before = Get-FixtureConnectCount
    $included = Invoke-Target
    if ($included.Exit -ne 0 -or $included.Code -ne '204' -or (Get-FixtureConnectCount) -le $before) {
        throw 'Per-app include mode did not proxy the listed curl.exe application'
    }
    Write-Host 'PASS: per-app include mode proxied the listed application'

    Invoke-Ctl -arguments @('--timeout', '90s', 'tun', 'off') | Out-Null
    Invoke-Ctl -arguments @('--timeout', '60s', 'disconnect') | Out-Null

    Restart-WithAppSplit -mode 'off' -selectedApp 'curl.exe' -profileId $profileId -engine 'zeltun'
    $before = Get-FixtureConnectCount
    $zeltunDefault = Invoke-Target
    if ($zeltunDefault.Exit -ne 0 -or $zeltunDefault.Code -ne '204' -or (Get-FixtureConnectCount) -le $before) {
        throw 'Zeltun did not carry TUN traffic through the selected SOCKS profile'
    }
    Write-Host 'PASS: Zeltun carried TUN traffic through the selected profile'

    Move-InboundPort -oldPort 19082 -newPort 19083 -tunAdapter 'throne-zeltun'
    $before = Get-FixtureConnectCount
    $movedZeltun = Invoke-Target
    if ($movedZeltun.Exit -ne 0 -or $movedZeltun.Code -ne '204' -or (Get-FixtureConnectCount) -le $before) {
        throw 'Zeltun did not use the changed mixed inbound port after restart'
    }
    Write-Host 'PASS: Zeltun moved 19082 to 19083 without a stale listener or broken traffic'

    Restart-WithAppSplit -mode 'exclude' -selectedApp 'curl.exe' -profileId $profileId -engine 'zeltun'
    $before = Get-FixtureConnectCount
    $zeltunExcluded = Invoke-Target
    if ($zeltunExcluded.Code -eq '204' -or (Get-FixtureConnectCount) -ne $before) {
        throw 'Zeltun exclude mode did not bypass the listed curl.exe application'
    }
    Write-Host 'PASS: Zeltun exclude mode bypassed the selected profile'

    Restart-WithAppSplit -mode 'include' -selectedApp 'curl.exe' -profileId $profileId -engine 'zeltun'
    $before = Get-FixtureConnectCount
    $zeltunIncluded = Invoke-Target
    if ($zeltunIncluded.Exit -ne 0 -or $zeltunIncluded.Code -ne '204' -or (Get-FixtureConnectCount) -le $before) {
        throw 'Zeltun include mode did not proxy the listed curl.exe application'
    }
    Write-Host 'PASS: Zeltun include mode proxied the listed application'

    Test-BuildFailureRetainsConnection -oldPort 19083 -newPort 19085 -profileId $profileId -originalRouteId $routeId -tunAdapter 'throne-zeltun'

    Invoke-Ctl -arguments @('--timeout', '90s', 'tun', 'off') | Out-Null
    Wait-For 'Zeltun adapter removed or down' 30 { (Get-NetAdapter -Name 'throne-zeltun' -ErrorAction SilentlyContinue).Status -ne 'Up' }
    Invoke-Ctl -arguments @('--timeout', '60s', 'disconnect') | Out-Null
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
