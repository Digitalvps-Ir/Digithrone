# Windows Sandbox guest only. No host paths for generated credentials.
$ErrorActionPreference='Stop'
if($env:USERNAME -ne 'WDAGUtilityAccount' -or @(Get-NetRoute -AddressFamily IPv4 -DestinationPrefix '0.0.0.0/0' -ErrorAction SilentlyContinue).Count){throw 'Isolated guest required'}
$server='C:\QAIn\hysteria-windows-amd64.exe'
if((Get-FileHash $server).Hash -ne 'a7d5d91c9ebdb3e20415cb3baadb76d5c3a64ec44674c48bc843ac4d4fa7edf8'){throw 'Unexpected Hysteria 2.14.2 build'}
$work=New-Item -ItemType Directory -Path (Join-Path $env:TEMP ([guid]::NewGuid().ToString('N')))
$progress='C:\QAOut\quic.txt'
function Write-Check([string]$line){$line|Add-Content -LiteralPath $progress -Encoding Ascii}
function Write-Pem([string]$file,[string]$kind,[byte[]]$bytes){
 $data=[Convert]::ToBase64String($bytes,'InsertLineBreaks')
 [IO.File]::WriteAllText((Join-Path $work.FullName $file),"-----BEGIN $kind-----" + [Environment]::NewLine + $data + [Environment]::NewLine + "-----END $kind-----" + [Environment]::NewLine,[Text.Encoding]::ASCII)
}
$stage='certificate'
$service=$null
$ip=$null
try{
 $params=[Security.Cryptography.CngKeyCreationParameters]::new()
 $params.ExportPolicy=[Security.Cryptography.CngExportPolicies]::AllowPlaintextExport
 $key=[Security.Cryptography.CngKey]::Create([Security.Cryptography.CngAlgorithm]::ECDsaP256,[System.Management.Automation.Language.NullString]::Value,$params)
 $signer=[Security.Cryptography.ECDsaCng]::new($key)
 $req=[Security.Cryptography.X509Certificates.CertificateRequest]::new('CN=localhost',$signer,[Security.Cryptography.HashAlgorithmName]::SHA256)
 $cert=$req.CreateSelfSigned([DateTimeOffset]::UtcNow.AddMinutes(-1),[DateTimeOffset]::UtcNow.AddHours(1))
 Write-Pem 'key.pem' 'PRIVATE KEY' $key.Export([Security.Cryptography.CngKeyBlobFormat]::Pkcs8PrivateBlob)
 Write-Pem 'cert.pem' 'CERTIFICATE' $cert.RawData
 $env:DT_LAB_PIN=(Get-FileHash -InputStream ([IO.MemoryStream]::new($cert.RawData))).Hash
 $env:DT_LAB_AUTH=[guid]::NewGuid().ToString('N')
 $stage='guest-address'
 # Use an actual guest-local peer, so the authenticated source and requested target agree.
 $idx=(Get-NetIPAddress -IPAddress 127.0.0.1).InterfaceIndex
 $ip=New-NetIPAddress -InterfaceIndex $idx -IPAddress 198.51.100.40 -PrefixLength 32 -AddressFamily IPv4 -SkipAsSource $true -PolicyStore ActiveStore
 $stage='server'
 $spec=@{
  listen='127.0.0.1:29126'
  tls=@{cert='cert.pem';key='key.pem'}
  auth=@{type='password';password=$env:DT_LAB_AUTH}
  acl=@{rules=@(@{outbound='direct';match='cidr("198.51.100.40")'},@{outbound='direct';match='cidr("127.0.0.1")'},@{outbound='reject'})}
 }
 $spec |ConvertTo-Json -Depth 6 |Set-Content -LiteralPath "$($work.FullName)\config.json" -Encoding ASCII
 $service=Start-Process $server -ArgumentList 'server','-c','config.json','--disable-update-check' -WorkingDirectory $work.FullName -WindowStyle Hidden -PassThru -RedirectStandardError "$($work.FullName)\server.log"
 Start-Sleep -Seconds 2
 if($service.HasExited){throw "Server exited $($service.ExitCode)"}
 Write-Check 'Server started on guest loopback'
 $stage='handshake'
 $ErrorActionPreference='Continue'
 $lines=& 'C:\Tools\tunlab.exe' --sandbox-quic 2>&1
 $rc=$LASTEXITCODE
 $ErrorActionPreference='Stop'
 $lines | Where-Object {$_ -match '^Hysteria2 .* PASS$'} |ForEach-Object {Write-Check $_}
 if ($rc -ne 0 -or @($lines|Where-Object {$_ -match '^Hysteria2 .* PASS$'}).Count -ne 3){throw 'Missing transport evidence'}
 Write-Check 'PASS Hysteria2 guest'
}catch{
 Write-Check "FAIL $stage at line $($_.InvocationInfo.ScriptLineNumber) error $($_.Exception.GetType().Name)"
 exit 1
}finally{
 if($service -and !$service.HasExited){$service.Kill();$service.WaitForExit()}
 $env:DT_LAB_PIN=$null
 $env:DT_LAB_AUTH=$null
 foreach($file in 'config.json','key.pem','cert.pem','server.log'){
  $path=Join-Path $work.FullName $file
  if(Test-Path -LiteralPath $path){Remove-Item -LiteralPath $path -Force}
 }
 if($ip){Remove-NetIPAddress -InputObject $ip -Confirm:$false}
 if($cert){$cert.Dispose()}
 if($signer){$signer.Dispose()}
 if($key){$key.Dispose()}
}
