[Setup]
AppId=DigitalVPS.DigiThrone.RustPreview
AppName=DigiThrone Rust Preview
AppVersion=0.1.0-preview.6
AppPublisher=DigitalVPS
DefaultDirName={localappdata}\Programs\DigiThrone-Rust-Preview
DisableDirPage=yes
UsePreviousAppDir=no
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
OutputDir=target\preview-dist
OutputBaseFilename=DigiThrone-Rust-Preview-Setup-x64
SetupIconFile=..\res\branding\digithrone.ico
UninstallDisplayIcon={app}\DigiThrone-Rust.exe
Compression=lzma2/fast
SolidCompression=yes
CloseApplications=no
RestartApplications=no
WizardStyle=modern
[Files]
Source: "target\preview-stage\*"; DestDir: "{app}"; Flags: ignoreversion recursesubdirs createallsubdirs
[Icons]
Name: "{userprograms}\DigiThrone Rust Preview"; Filename: "{app}\DigiThrone-Rust.exe"
[Code]
function PrepareToInstall(var NeedsRestart: Boolean): String;
begin
  Result := '';
  if CompareText(ExpandConstant('{app}'), ExpandConstant('{localappdata}\Programs\DigiThrone-Rust-Preview')) <> 0 then
    Result := 'Use the dedicated DigiThrone Rust Preview folder.';
end;
