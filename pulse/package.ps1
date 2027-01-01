# Run sh core.sh first. Requires Node, Python 3.14 with PyInstaller 6.22.3 and the extracted WebView2 1.0.2903.40 NuGet package.
param([Parameter(Mandatory)][string]$Sdk,[string]$Python="python")
$ErrorActionPreference="Stop"
Set-Location $PSScriptRoot
function Confirm-PulseBuild { if ($LASTEXITCODE -ne 0) { throw "Build failed ($LASTEXITCODE)" } }
$archive=Join-Path $PSScriptRoot 'build\DigiThrone-Windows-x64.zip'
if(!(Test-Path $archive)){gh release download v2.6.1 -R Digitalvps-Ir/Digithrone -p DigiThrone-Windows-x64.zip -D build;Confirm-PulseBuild}
if((Get-FileHash $archive).Hash -ne '592225a8d5fd27e0c9d691485fcb1fc0f5c734fae4310fa78b9db99da659cb16'){throw 'Invalid native runtime hash'}
$nativeCore = Join-Path $PSScriptRoot '..\core-artifact\ThroneCore.exe'
if(!(Test-Path -LiteralPath $nativeCore)){throw 'Compile the matching Go core as in pulse-windows.yml before packaging'}
if(!(Test-Path out\engine)){[IO.Compression.ZipFile]::ExtractToDirectory($archive,"$PSScriptRoot\out\engine")}
$z=[IO.Compression.ZipFile]::OpenRead($archive)
try{foreach($e in $z.Entries){
 if($e.FullName -eq 'DigiThroneCore.exe'){continue}
 $stream=$e.Open()
 try{if((Get-FileHash -InputStream $stream).Hash -ne (Get-FileHash (Join-Path out\engine $e.FullName)).Hash){throw 'Native runtime mismatch'}}finally{$stream.Dispose()}
}}finally{$z.Dispose()}
Copy-Item -LiteralPath $nativeCore -Destination out\engine\DigiThroneCore.exe -Force
if(Test-Path -LiteralPath 'out\PulseCore.exe'){throw 'Stale independent engine in output directory'}
foreach($file in 'PulseCtl.exe','PulseRas.dll'){ if(!(Test-Path "out\$file")){throw 'Run core.sh first'} }
Copy-Item "$Sdk\lib\net462\Microsoft.Web.WebView2.Core.dll","$Sdk\lib\net462\Microsoft.Web.WebView2.WinForms.dll","$Sdk\runtimes\win-x64\native\WebView2Loader.dll",..\LICENSE,Notices.txt,README.md out
Copy-Item "$Sdk\LICENSE.txt" out\WebView2-LICENSE.txt
Copy-Item "$Sdk\NOTICE.txt" out\WebView2-NOTICE.txt
$base=& $Python -c 'import sys; print(sys.base_prefix)'
Copy-Item "$base\LICENSE.txt" out\Python-LICENSE.txt
& $Python ui.py
Confirm-PulseBuild
& "$env:WINDIR\Microsoft.NET\Framework64\v4.0.30319\csc.exe" /nologo /target:winexe /platform:x64 /win32icon:..\res\branding\digithrone.ico /out:out\DigiThrone-Pulse.exe /r:out\Microsoft.Web.WebView2.Core.dll /r:out\Microsoft.Web.WebView2.WinForms.dll Pulse.cs
Confirm-PulseBuild
& $Python -m PyInstaller --clean -y --log-level WARN --onedir --distpath build\dist --add-data "schema.sql:." --name PulseBridge bridge.py
Confirm-PulseBuild
Copy-Item build\dist\PulseBridge\* out -Recurse -Force
node qa.cjs
Confirm-PulseBuild
