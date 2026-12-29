#Requires -Version 7.2
<#
Real protocol handshakes and HTTP forwarding through DigiThrone, restricted to a
disposable Windows runner. The endpoints use sing-box's internal stack; this
test does not create a VPN adapter or change the runner's default route.
#>
param(
    [Parameter(Mandatory)][string]$AppDir,
    [Parameter(Mandatory)][string]$Thronectl,
    [Parameter(Mandatory)][string]$SingBox
)

$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $false
if ($env:GITHUB_ACTIONS -ne 'true' -or -not $env:RUNNER_TEMP) {
    throw 'Protocol integration tests require a disposable GitHub Actions runner'
}
$appExe = Join-Path $AppDir 'DigiThrone.exe'
foreach ($file in @($appExe, $Thronectl, $SingBox)) {
    if (-not (Test-Path -LiteralPath $file -PathType Leaf)) { throw "Missing test input: $file" }
}
$work = Join-Path $env:RUNNER_TEMP 'digithrone-protocol-smoke'
$dataDir = Join-Path $work 'data'
if (Test-Path -LiteralPath $work) { throw "Protocol test directory already exists: $work" }
New-Item -ItemType Directory -Path $work, $dataDir | Out-Null
$serverProcess = $null
$httpProcess = $null
$appProcess = $null
$oldAddr = [Environment]::GetEnvironmentVariable('THRONE_ADDR', 'Process')
$oldKey = [Environment]::GetEnvironmentVariable('THRONE_KEY_FILE', 'Process')
$proxyBefore = Get-ItemProperty 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Internet Settings'

function Wait-For([string]$what, [int]$seconds, [scriptblock]$condition) {
    $timer = [Diagnostics.Stopwatch]::StartNew()
    while ($timer.Elapsed.TotalSeconds -lt $seconds) {
        if (& $condition) { return }
        Start-Sleep -Milliseconds 500
    }
    throw "Timed out: $what"
}
function Invoke-Ctl([string[]]$arguments) {
    $output = & $Thronectl @arguments 2>&1
    if ($LASTEXITCODE -ne 0) { throw "thronectl $($arguments[0]) failed: $output" }
    return ($output -join "`n")
}
function Get-Status { Invoke-Ctl -arguments @('--json', 'status') | ConvertFrom-Json }

try {
    $route = Get-NetRoute -AddressFamily IPv4 -DestinationPrefix '0.0.0.0/0' |
        Where-Object { $_.NextHop -ne '0.0.0.0' } |
        Sort-Object RouteMetric, InterfaceMetric | Select-Object -First 1
    if (-not $route) { throw 'No physical IPv4 default route on the disposable runner' }
    $target = Get-NetIPAddress -AddressFamily IPv4 -InterfaceIndex $route.InterfaceIndex |
        Where-Object { $_.IPAddress -notmatch '^(127\.|169\.254\.)' } |
        Select-Object -First 1 -ExpandProperty IPAddress
    if (-not $target) { throw 'Default-route adapter has no usable IPv4 address' }
    $httpPort = 19041
    $python = (Get-Command python.exe -ErrorAction Stop).Source
    $httpProcess = Start-Process -FilePath $python -ArgumentList @('-m', 'http.server', "$httpPort", '--bind', $target, '--directory', $work) `
        -WindowStyle Hidden -PassThru -RedirectStandardOutput (Join-Path $work 'http.stdout') -RedirectStandardError (Join-Path $work 'http.stderr')
    Wait-For 'HTTP target' 10 {
        if ($httpProcess.HasExited) { throw 'HTTP test target exited' }
        $code = & curl.exe -4 --noproxy '*' --silent --max-time 2 --output NUL --write-out '%{http_code}' "http://${target}:$httpPort/"
        $LASTEXITCODE -eq 0 -and $code -eq '200'
    }

    $openssl = (Get-Command openssl.exe -ErrorAction SilentlyContinue).Source
    if (-not $openssl) { $openssl = 'C:\Program Files\Git\usr\bin\openssl.exe' }
    if (-not (Test-Path -LiteralPath $openssl)) { throw 'OpenSSL is required for disposable TLS certificates' }
    $cert = Join-Path $work 'fixture-cert.pem'
    $key = Join-Path $work 'fixture-key.pem'
    & $openssl req -x509 -nodes -days 1 -newkey rsa:2048 -keyout $key -out $cert -subj '/CN=localhost' `
        -addext 'subjectAltName=DNS:localhost,IP:127.0.0.1' -addext 'extendedKeyUsage=serverAuth' `
        -addext 'keyUsage=digitalSignature,keyEncipherment' 2>$null | Out-Null
    if ($LASTEXITCODE -ne 0) { throw 'Could not generate disposable TLS certificate' }
    $psk = [guid]::NewGuid().ToString('N')
    $userPassword = [guid]::NewGuid().ToString('N')
    $serverConfig = @{
        log = @{ level = 'info' }
        endpoints = @(
            @{ type = 'masque-server'; tag = 'masque-fixture'; listen = '127.0.0.1'; listen_port = 19443;
               version = @(2); tls = @{ enabled = $true; certificate_path = $cert; key_path = $key };
               address = @('10.233.0.1/24'); advertise_routes = @( "$target/32" ); system = $false },
            @{ type = 'ikev2-server'; tag = 'ikev2-fixture'; listen = '127.0.0.1'; listen_port = 19500;
               nat_traversal_port = 19501; pre_shared_key = $psk; address = @('10.234.0.1/24');
               advertise_routes = @( "$target/32" ); system = $false },
            @{ type = 'openvpn-server'; tag = 'openvpn-fixture'; listen = '127.0.0.1'; listen_port = 11945;
               network = 'udp'; address = @('10.235.0.1/24'); users = @(@{ username = 'fixture'; password = $userPassword });
               tls = @{ certificate_path = $cert; key_path = $key; verify_client_certificate = 'none' };
               push = @{ routes = @( "$target/32" ) }; system = $false }
        )
        outbounds = @(@{ type = 'direct'; tag = 'direct' })
        route = @{ final = 'direct' }
    }
    $serverFile = Join-Path $work 'server.json'
    $serverConfig | ConvertTo-Json -Depth 20 | Set-Content -LiteralPath $serverFile -Encoding utf8
    & $SingBox check -c $serverFile
    if ($LASTEXITCODE -ne 0) { throw 'Disposable protocol server config failed validation' }
    $serverLog = Join-Path $work 'server.stdout'
    $serverProcess = Start-Process -FilePath $SingBox -ArgumentList @('run', '-c', "`"$serverFile`"") `
        -WindowStyle Hidden -PassThru -RedirectStandardOutput $serverLog -RedirectStandardError (Join-Path $work 'server.stderr')
    Wait-For 'protocol server listeners' 10 {
        if ($serverProcess.HasExited) { throw 'Disposable protocol server exited' }
        @(Get-NetTCPConnection -LocalPort 19443 -State Listen -ErrorAction SilentlyContinue).Count -gt 0
    }

    $appProcess = Start-Process -FilePath $appExe -ArgumentList "--headless --no-resume --data-dir `"$dataDir`"" -WindowStyle Hidden -PassThru
    Wait-For 'headless DigiThrone database' 20 {
        if ($appProcess.HasExited) { throw 'DigiThrone exited before the API started' }
        Test-Path -LiteralPath (Join-Path $dataDir 'config/throne.db')
    }
    $clientOut = Join-Path $work 'connection.stdout'
    $clientErr = Join-Path $work 'connection.stderr'
    Wait-For 'headless API connection file' 30 {
        $client = Start-Process -FilePath $appExe -ArgumentList "--print-connection --data-dir `"$dataDir`"" `
            -NoNewWindow -Wait -PassThru -RedirectStandardOutput $clientOut -RedirectStandardError $clientErr
        if ($client.ExitCode -ne 0) { return $false }
        foreach ($line in @(Get-Content -LiteralPath $clientOut -ErrorAction SilentlyContinue)) {
            if ($line -match '^export (THRONE_ADDR|THRONE_KEY_FILE)=(.*)$') {
                [Environment]::SetEnvironmentVariable($Matches[1], $Matches[2].Trim("'"), 'Process')
            }
        }
        $env:THRONE_ADDR -and $env:THRONE_KEY_FILE
    }
    Wait-For 'headless API' 20 { try { (Get-Status).core } catch { $false } }

    # Private destinations are direct by default. Force this test destination
    # through the selected endpoint so a 200 response cannot be a bypass hit.
    $routeBody = @{ kind = 'rules'; name = 'protocol-smoke'; default_outbound = -1;
                    simple = @{ proxy = "ip:${target}`n" } } | ConvertTo-Json -Compress
    $created = Invoke-Ctl -arguments @('--json', 'call', 'POST', 'v1/routes', '--body', $routeBody) | ConvertFrom-Json
    $routeId = [int]$created.route.id
    if ($routeId -lt 0) { throw 'Protocol routing fixture was not created' }
    Invoke-Ctl -arguments @('--timeout', '60s', 'route', "$routeId") | Out-Null

    $profiles = @(
        @{ label = 'MASQUE'; type = 'masque-client'; serverTag = 'masque-fixture';
           outbound = @{ type = 'masque-client'; tag = 'masque-smoke'; server = '127.0.0.1'; server_port = 19443;
                         version = 2; tls = @{ enabled = $true; insecure = $true }; system = $false } },
        @{ label = 'IKEv2'; type = 'ikev2'; serverTag = 'ikev2-fixture';
           outbound = @{ type = 'ikev2-client'; tag = 'ikev2-smoke'; server = '127.0.0.1'; server_port = 19500;
                         nat_traversal_port = 19501; pre_shared_key = $psk; system = $false } },
        @{ label = 'OpenVPN'; type = 'openvpn'; serverTag = 'openvpn-fixture' }
    )
    foreach ($profile in $profiles) {
        if ($profile.label -eq 'OpenVPN') {
            # Exercise the user-facing .ovpn importer, including embedded CA
            # and credentials, before testing the actual VPN data path.
            $file = Join-Path $work 'OpenVPN.ovpn'
            $ovpn = @"
client
dev tun
proto udp
remote 127.0.0.1 11945
remote-cert-tls server
<ca>
$(Get-Content -LiteralPath $cert -Raw)
</ca>
<auth-user-pass>
fixture
$userPassword
</auth-user-pass>
"@
            Set-Content -LiteralPath $file -Value $ovpn -Encoding utf8
        } else {
            $file = Join-Path $work ("$($profile.label).json")
            @{ outbounds = @($profile.outbound) } | ConvertTo-Json -Depth 20 | Set-Content -LiteralPath $file -Encoding utf8
        }
        $imported = Invoke-Ctl -arguments @('--json', 'import', $file) | ConvertFrom-Json
        if ($imported.imported -ne 1 -or @($imported.profile_ids).Count -ne 1) {
            throw "$($profile.label) import failed"
        }
        $id = [int]$imported.profile_ids[0]
        $stored = Invoke-Ctl -arguments @('--json', 'call', 'GET', "v1/profiles/$id/config") | ConvertFrom-Json
        if ($stored.type -ne $profile.type -or $stored.outbound.type -ne $profile.type) {
            throw "$($profile.label) profile changed type after import: stored=$($stored.type), outbound=$($stored.outbound.type), expected=$($profile.type)"
        }
        $body = @{ profile = $id; restart = $true } | ConvertTo-Json -Compress
        Invoke-Ctl -arguments @('--timeout', '90s', 'call', 'PUT', 'v1/connection', '--body', $body) | Out-Null
        Wait-For "$($profile.label) connection" 30 {
            $status = Get-Status
            $status.state -eq 'running' -and -not $status.tun -and $status.inbound.enabled
        }
        $status = Get-Status
        $proxy = "http://$($status.inbound.address):$($status.inbound.port)"
        Wait-For "$($profile.label) HTTP through endpoint" 30 {
            $code = & curl.exe -4 --proxy $proxy --noproxy '' --silent --connect-timeout 3 --max-time 5 --output NUL `
                --write-out '%{http_code}' "http://${target}:$httpPort/" 2>$null
            $LASTEXITCODE -eq 0 -and $code -eq '200'
        }
        $serverErr = Join-Path $work 'server.stderr'
        try {
            Wait-For "$($profile.label) server-side forwarding evidence" 5 {
                @((Get-Content -LiteralPath $serverLog,$serverErr -ErrorAction SilentlyContinue) |
                    Where-Object { $_ -match "\[$([regex]::Escape($profile.serverTag))\].*inbound connection to $([regex]::Escape($target)):$httpPort" }).Count -gt 0
            }
        } catch {
            Write-Host 'Disposable protocol server log (last 30 lines):'
            Get-Content -LiteralPath $serverLog,$serverErr -Tail 30 -ErrorAction SilentlyContinue | Write-Host
            throw
        }
        Write-Host "PASS: $($profile.label) authenticated and forwarded HTTP through DigiThrone Core Only"
    }
    $after = Get-ItemProperty 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Internet Settings'
    if ($after.ProxyEnable -ne $proxyBefore.ProxyEnable -or $after.ProxyServer -ne $proxyBefore.ProxyServer) {
        throw 'Protocol test changed Windows System Proxy'
    }
    if ((Get-NetAdapter -Name 'throne-tun', 'throne-zeltun' -ErrorAction SilentlyContinue | Where-Object Status -eq 'Up').Count) {
        throw 'Protocol test unexpectedly enabled a TUN adapter'
    }
} finally {
    if ($env:THRONE_ADDR -and $env:THRONE_KEY_FILE) {
        try { Invoke-Ctl -arguments @('--timeout', '15s', 'call', 'POST', 'v1/shutdown') | Out-Null } catch { Write-Warning $_ }
    }
    foreach ($process in @($appProcess, $serverProcess, $httpProcess)) {
        if ($process -and -not $process.HasExited) { Stop-Process -Id $process.Id -Force -ErrorAction SilentlyContinue }
    }
    [Environment]::SetEnvironmentVariable('THRONE_ADDR', $oldAddr, 'Process')
    [Environment]::SetEnvironmentVariable('THRONE_KEY_FILE', $oldKey, 'Process')
}
