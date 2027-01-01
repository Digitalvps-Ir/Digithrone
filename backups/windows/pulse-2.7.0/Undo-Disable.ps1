# Run from the local rollback folder with the journal. Verification only by default.
[CmdletBinding()]
param([switch]$RestoreAll)
$ErrorActionPreference='Stop'
$actions=Get-Content -LiteralPath (Join-Path $PSScriptRoot 'actions.json') -Raw | ConvertFrom-Json
foreach($a in $actions){
 if($a.kind -notin 'binary','pin','shortcut'){throw 'Unknown item'}
 if($a.kind -eq 'binary' -and ($a.path -notlike '*.exe' -or $a.disabled -ne ($a.path+'.disabled'))){throw 'Unexpected launcher'}
 if($a.kind -ne 'binary' -and ($a.path -notlike '*.lnk' -or (Split-Path $a.disabled) -ne $PSScriptRoot)){throw 'Unexpected shortcut'}
 if((Get-FileHash -LiteralPath $a.disabled).Hash -ne $a.hash){throw "Backup changed: $($a.disabled)"}
 if($a.kind -ne 'pin' -and (Test-Path -LiteralPath $a.path)){throw "Destination already exists: $($a.path)"}
 if($a.kind -eq 'pin' -and (Test-Path -LiteralPath $a.path)){
  $pin=(New-Object -ComObject WScript.Shell).CreateShortcut($a.path)
  if($pin.TargetPath -ne "$env:LOCALAPPDATA\Programs\DigiThrone-Pulse\Stable\DigiThrone-Pulse.exe"){throw 'Taskbar shortcut changed'}
 }
}
Write-Output "Verified $($actions.Count) items"
if(!$RestoreAll){return}
if(Get-Process -Name DigiThrone,DigiThrone-Pulse,PulseCore,PulseBridge,DigiThroneCore -ErrorAction SilentlyContinue){throw 'Close DigiThrone and Pulse first'}
foreach($a in $actions){
 if($a.kind -eq 'binary'){Rename-Item -LiteralPath $a.disabled -NewName (Split-Path $a.path -Leaf)}
 else{Copy-Item -LiteralPath $a.disabled -Destination $a.path -Force}
}
Write-Output 'Previous launchers and shortcuts restored. No application was started.'
