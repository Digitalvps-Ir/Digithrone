@echo off
setlocal
cd /d "%~dp0"
for /f "tokens=*" %%i in ('"%ProgramFiles(x86)%\Microsoft Visual Studio\Installer\vswhere.exe" -latest -products * -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath') do set "VSROOT=%%i"
if not defined VSROOT exit /b 1
call "%VSROOT%\VC\Auxiliary\Build\vcvars64.bat"
if errorlevel 1 exit /b 1
if not exist build mkdir build
if not exist out mkdir out
cl /nologo /O2 /std:c++20 /EHsc /MT /LD /I.. /DUNICODE /D_UNICODE /DNOMINMAX /D_WIN32_WINNT=0x0A00 /Fobuild\ pulse_ras.cpp ..\src\sys\windows\NativeVpn.cpp /link /OUT:out\PulseRas.dll /IMPLIB:build\PulseRas.lib rasapi32.lib iphlpapi.lib ws2_32.lib shell32.lib ole32.lib advapi32.lib user32.lib
exit /b %errorlevel%
