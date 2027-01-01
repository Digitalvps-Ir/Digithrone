[Setup]
AppId=DigitalVPS.DigiThrone.Pulse
AppName=DigiThrone
AppVersion=3.0.6
AppVerName=DigiThrone 3.0.6
VersionInfoVersion=3.0.6.0
AppPublisher=DigitalVPS
DefaultDirName={localappdata}\Programs\DigiThrone-Pulse\Stable
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
OutputDir=release
OutputBaseFilename=DigiThrone-Setup-x64
SetupIconFile=..\res\branding\digithrone.ico
UninstallDisplayIcon={app}\DigiThrone-Pulse.exe
Compression=lzma2/fast
SolidCompression=yes
AppMutex=Local\DigiThronePulseDesktop261
CloseApplications=no
RestartApplications=no
WizardStyle=modern
[InstallDelete]
Type: files; Name: "{userdesktop}\DigiThrone Pulse.lnk"
Type: files; Name: "{userprograms}\DigiThrone Pulse.lnk"
Type: files; Name: "{app}\PulseCore.exe"
[Files]
Source: "out\*"; DestDir: "{app}"; Flags: ignoreversion recursesubdirs createallsubdirs
[Icons]
Name: "{userprograms}\DigiThrone Desktop"; Filename: "{app}\DigiThrone-Pulse.exe"
Name: "{userdesktop}\DigiThrone Desktop"; Filename: "{app}\DigiThrone-Pulse.exe"
[Run]
Filename: "{app}\DigiThrone-Pulse.exe"; Description: "Launch DigiThrone"; Flags: nowait postinstall skipifsilent
