#Requires -Version 7.2
<# Generated-config check on a disposable Windows runner. Never changes the runner's routes. #>
param([Parameter(Mandatory)][string]$AppDir, [Parameter(Mandatory)][string]$SourceDataDir)

$ErrorActionPreference = 'Stop'
if ($env:GITHUB_ACTIONS -ne 'true' -or -not $env:RUNNER_TEMP) {
    throw 'This smoke test is restricted to an ephemeral GitHub Actions runner'
}
$app = Join-Path $AppDir 'DigiThrone.exe'
$work = Join-Path $env:RUNNER_TEMP 'digithrone-network-paths'
$data = Join-Path $work 'data'
$dump = Join-Path $work 'dump'
New-Item -ItemType Directory -Force -Path $data,$dump | Out-Null
Copy-Item -Path (Join-Path $SourceDataDir '*') -Destination $data -Recurse -Force

$nic = Get-NetAdapter | Where-Object {
    $_.Status -eq 'Up' -and $_.Name -notmatch 'throne-(tun|zeltun)' -and
    @(Get-NetRoute -AddressFamily IPv4 -InterfaceIndex $_.ifIndex -DestinationPrefix '0.0.0.0/0' -ErrorAction SilentlyContinue).Count -gt 0
} | Select-Object -First 1
if (-not $nic) { throw 'Runner has no active physical uplink with a gateway' }

$db = Join-Path $data 'config/throne.db'
$seed = 'import json,sqlite3,sys; db=sqlite3.connect(sys.argv[1]); iface=sys.argv[2]; rule=json.dumps({"app":"curl.exe","interface":iface},separators=(",",":")); data=[("tun_engine","sing-box"),("vpn_uplink_interface",iface),("app_uplink_rules",json.dumps([rule]))]; db.executemany("INSERT INTO settings (key,value) VALUES (?,?) ON CONFLICT(key) DO UPDATE SET value=excluded.value",data); db.commit(); db.close()'
& python -c $seed $db $nic.Name
if ($LASTEXITCODE -ne 0) { throw 'Could not seed network-path settings' }
# The preceding TUN fixture uses a loopback SOCKS server, which must never bind to a
# physical NIC. Move only this disposable database copy to a documentation-range host.
$proxySeed = @'
import json, sqlite3, sys
db = sqlite3.connect(sys.argv[1])
row = db.execute("SELECT id,outbound_json FROM profiles WHERE type='socks' LIMIT 1").fetchone()
if row is None:
    raise SystemExit("No SOCKS fixture profile in the disposable database")
outbound = json.loads(row[1])
outbound["server"] = "203.0.113.8"
db.execute("UPDATE profiles SET outbound_json=? WHERE id=?", (json.dumps(outbound), row[0]))
db.commit()
db.close()
'@
& python -c $proxySeed $db
if ($LASTEXITCODE -ne 0) { throw 'Could not prepare the disposable remote SOCKS endpoint' }

$stdout = Join-Path $work 'dump.out'
$stderr = Join-Path $work 'dump.err'
$process = Start-Process -FilePath $app -ArgumentList @('-dump-configs',"`"$dump`"",'-appdata',"`"$data`"") `
    -Wait -PassThru -NoNewWindow -RedirectStandardOutput $stdout -RedirectStandardError $stderr
if ($process.ExitCode -ne 0) { throw "Config dump failed with $($process.ExitCode)" }

$matched = $false
foreach ($file in Get-ChildItem -LiteralPath $dump -Filter 'profile-*.tun.json') {
    $document = Get-Content -LiteralPath $file.FullName -Raw | ConvertFrom-Json
    if ($document.error -or -not $document.singbox) { continue }
    $route = $document.singbox.route
    $outbound = @($document.singbox.outbounds | Where-Object tag -eq 'digithrone-uplink-direct-0' | Select-Object -First 1)
    $boundProxies = @($document.singbox.outbounds | Where-Object {
        $_.server -and $_.server -notin @('127.0.0.1','::1','localhost') -and
        $_.bind_interface -eq $nic.Name
    })
    $rule = @($route.rules | Where-Object { @($_.process_name) -contains 'curl.exe' -and $_.outbound -eq 'digithrone-uplink-direct-0' })
    if ($route.auto_detect_interface -and -not $route.default_interface -and
        $boundProxies.Count -gt 0 -and $outbound.Count -eq 1 -and
        $outbound[0].bind_interface -eq $nic.Name -and $rule.Count -eq 1) {
        $matched = $true
        break
    }
}
if (-not $matched) { throw 'No generated TUN config contained the VPN and per-app physical path bindings' }
Write-Host 'PASS: generated TUN config binds the VPN and selected app to the physical uplink'

$missing = 'digithrone-unavailable-test-interface'
$seedMissing = 'import sqlite3,sys; db=sqlite3.connect(sys.argv[1]); db.execute("UPDATE settings SET value=? WHERE key=?", (sys.argv[2],"vpn_uplink_interface")); db.commit(); db.close()'
& python -c $seedMissing $db $missing
if ($LASTEXITCODE -ne 0) { throw 'Could not seed disconnected-interface setting' }
$missingDump = Join-Path $work 'missing-interface-dump'
New-Item -ItemType Directory -Path $missingDump | Out-Null
$process = Start-Process -FilePath $app -ArgumentList @('-dump-configs',"`"$missingDump`"",'-appdata',"`"$data`"") `
    -Wait -PassThru -NoNewWindow -RedirectStandardOutput $stdout -RedirectStandardError $stderr
if ($process.ExitCode -ne 0) { throw "Disconnected-interface config dump failed with $($process.ExitCode)" }
$rejected = @(Get-ChildItem -LiteralPath $missingDump -Filter 'profile-*.tun.json' | Where-Object {
    (Get-Content -LiteralPath $_.FullName -Raw | ConvertFrom-Json).error -match 'unavailable'
}).Count -gt 0
if (-not $rejected) { throw 'Unavailable interface did not fail closed during TUN config generation' }
Write-Host 'PASS: unavailable physical interface is rejected before a TUN config is accepted'
