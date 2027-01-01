# Personal backup recovery. Only the Windows user who created the backup can decrypt it.
[CmdletBinding()]
param([switch]$Extract)
$ErrorActionPreference='Stop'
Add-Type -AssemblyName System.Security
Add-Type -AssemblyName System.IO.Compression
Add-Type -AssemblyName System.IO.Compression.FileSystem
$source=Join-Path $PSScriptRoot 'PrivateState.zip.dpapi'
$data=[Security.Cryptography.ProtectedData]::Unprotect([IO.File]::ReadAllBytes($source),$null,[Security.Cryptography.DataProtectionScope]::CurrentUser)
$memory=[IO.MemoryStream]::new($data,$false)
$zip=[IO.Compression.ZipArchive]::new($memory,[IO.Compression.ZipArchiveMode]::Read)
try{
 foreach($f in 'config/throne.db','config/throne_stats.db','Pulse/preferences.json','Pulse/workspace.dpapi'){
  if(!$zip.GetEntry($f)){throw "Missing $f"}
 }
 Write-Output 'Verified local snapshot'
 if($Extract){
  $target=Join-Path $PSScriptRoot ('Recovered-'+[guid]::NewGuid().ToString('N'))
  [IO.Compression.ZipFileExtensions]::ExtractToDirectory($zip,$target)
  Write-Output "Private data extracted to $target. Keep it outside source control."
 }
}finally{$zip.Dispose();$memory.Dispose();[Array]::Clear($data,0,$data.Length)}
