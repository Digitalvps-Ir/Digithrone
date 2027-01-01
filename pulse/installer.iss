[Setup]
AppId=DigitalVPS.DigiThrone.Pulse
AppName=DigiThrone
AppVersion=3.0.2
AppVerName=DigiThrone 3.0.2 · Pulse
VersionInfoVersion=3.0.2.0
AppPublisher=DigitalVPS
DefaultDirName={localappdata}\Programs\DigiThrone-Pulse\Stable
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
OutputDir=release
OutputBaseFilename=DigiThrone-Pulse-Setup-x64
SetupIconFile=..\res\branding\digithrone.ico
UninstallDisplayIcon={app}\DigiThrone-Pulse.exe
Compression=lzma2/fast
SolidCompression=yes
AppMutex=Local\DigiThronePulseDesktop261
CloseApplications=no
RestartApplications=no
WizardStyle=modern
[InstallDelete]
Type: files; Name: "{app}\PulseCore.exe"
[Files]
Source: "out\*"; DestDir: "{app}"; Flags: ignoreversion recursesubdirs createallsubdirs
[Icons]
Name: "{userprograms}\DigiThrone Pulse"; Filename: "{app}\DigiThrone-Pulse.exe"
Name: "{userdesktop}\DigiThrone Pulse"; Filename: "{app}\DigiThrone-Pulse.exe"
[Run]
Filename: "{app}\DigiThrone-Pulse.exe"; Description: "Launch DigiThrone Pulse"; Flags: nowait postinstall skipifsilent
