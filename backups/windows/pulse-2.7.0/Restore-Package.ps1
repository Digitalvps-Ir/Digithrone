# Restore official binaries into a new folder without launching or changing network settings.
[CmdletBinding()]
param(
 [ValidateSet('Stable','Classic','Preview1','Preview2','Preview3','Preview4')]
 [string]$Version='Stable',
 [string]$Archive,
 [string]$Destination,
 [switch]$VerifyOnly
)
$ErrorActionPreference='Stop'
$entry=(Get-Content -LiteralPath (Join-Path $PSScriptRoot 'releases.json') -Raw | ConvertFrom-Json).$Version
if(!$entry -or $entry.sha256 -notmatch '^[0-9a-f]{64}$' -or $entry.file -notmatch '^DigiThrone[-.0-9a-zA-Z]+\.zip$' -or $entry.tag -notmatch '^[.a-z0-9-]+$'){throw 'Invalid release manifest'}
if(!$Destination){$Destination=Join-Path $env:LOCALAPPDATA ("DigiThrone-Restored\"+$entry.tag)}
if(!$Archive){
 $cache=Join-Path $env:TEMP ('DigiThrone-Download-'+[guid]::NewGuid().ToString('N'))
 New-Item -ItemType Directory -Path $cache | Out-Null
 $Archive=Join-Path $cache $entry.file
 $url='https://github.com/Digitalvps-Ir/Digithrone/releases/download/'+$entry.tag+'/'+$entry.file
 Invoke-WebRequest -UseBasicParsing -Uri $url -OutFile $Archive
}
if((Get-FileHash -LiteralPath $Archive -Algorithm SHA256).Hash -ne $entry.sha256){throw 'Archive SHA256 mismatch'}
Add-Type -AssemblyName System.IO.Compression.FileSystem
$main=if($Version -eq 'Classic'){'DigiThrone.exe'}else{'DigiThrone-Pulse.exe'}
$zip=[IO.Compression.ZipFile]::OpenRead((Resolve-Path -LiteralPath $Archive).Path)
try{if(!$zip.GetEntry($main)){throw 'Launcher missing from archive'}}finally{$zip.Dispose()}
if($VerifyOnly){Write-Output "Verified $Version";return}
if(Test-Path -LiteralPath $Destination){throw 'Choose a new destination. Existing folders are never overwritten.'}
$dir=New-Item -ItemType Directory -Path $Destination
[IO.Compression.ZipFile]::ExtractToDirectory((Resolve-Path -LiteralPath $Archive).Path,$dir.FullName)
Write-Output ('Restored '+(Join-Path $dir.FullName $main))
