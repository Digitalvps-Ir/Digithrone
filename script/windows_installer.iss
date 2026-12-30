#ifndef AppVersion
  #define AppVersion "1.4.6-digithrone"
#endif
#ifndef AppVersionMajor
  #define AppVersionMajor "1"
#endif
#ifndef AppVersionMinor
  #define AppVersionMinor "4"
#endif
#ifndef AppVersionPatch
  #define AppVersionPatch "6"
#endif
#ifndef AppVersionBuild
  #define AppVersionBuild "0"
#endif

[Setup]
AppId={{8E2F4C1A-6B7D-4E9A-B3C5-1D9A7F6E2B41}
AppName=DigiThrone
AppVersion={#AppVersion}
AppVerName=DigiThrone {#AppVersion}
AppPublisher=DigitalVPS
AppPublisherURL=https://github.com/Digitalvps-Ir/Digithrone
AppSupportURL=https://github.com/Digitalvps-Ir/Digithrone/issues
AppUpdatesURL=https://github.com/Digitalvps-Ir/Digithrone/releases
VersionInfoVersion={#AppVersionMajor}.{#AppVersionMinor}.{#AppVersionPatch}.{#AppVersionBuild}
VersionInfoProductName=DigiThrone
VersionInfoDescription=DigiThrone Setup
VersionInfoCompany=DigitalVPS
VersionInfoCopyright=DigitalVPS
SourceDir=..
OutputDir=deployment
OutputBaseFilename=DigiThrone-Setup
SetupIconFile=res\branding\digithrone.ico
UninstallDisplayName=DigiThrone
UninstallDisplayIcon={app}\DigiThrone.exe
WizardStyle=modern
PrivilegesRequired=lowest
PrivilegesRequiredOverridesAllowed=dialog
DefaultDirName={code:DefaultInstallDir}
DirExistsWarning=no
DisableProgramGroupPage=yes
ArchitecturesInstallIn64BitMode=win64
CloseApplications=no
RestartApplications=no
; Uninstall removes the associations DigiThrone registers at runtime, so Explorer has to reload them.
ChangesAssociations=yes
Compression=lzma2/ultra64
SolidCompression=yes
LZMAUseSeparateProcess=yes
LZMANumBlockThreads=4
; The default block is 4x the dictionary (256 MB), which would leave two of the four threads idle.
LZMABlockSize=118784

[Messages]
SelectDirBrowseLabel=To continue, click Next. If the folder you choose is not named DigiThrone, Setup creates a DigiThrone folder inside it, so uninstalling only ever removes DigiThrone's own folder.

[Files]
Source: "deployment\windows-amd64\*"; DestDir: "{app}"; Excludes: "*.pdb"; Flags: ignoreversion skipifsourcedoesntexist; Check: IsX64OS; MinVersion: 10.0.17763
Source: "deployment\windowslegacy-amd64\*"; DestDir: "{app}"; Excludes: "*.pdb"; Flags: ignoreversion skipifsourcedoesntexist; Check: IsX64OS; OnlyBelowVersion: 10.0.17763
Source: "deployment\windows-arm64\*"; DestDir: "{app}"; Excludes: "*.pdb"; Flags: ignoreversion skipifsourcedoesntexist; Check: IsArm64
Source: "deployment\windowslegacy-386\*"; DestDir: "{app}"; Excludes: "*.pdb"; Flags: ignoreversion skipifsourcedoesntexist; Check: IsX86OS

Source: "deployment\windows-amd64\rule-sets\*.srs"; DestDir: "{app}\rule-sets"; Flags: ignoreversion skipifsourcedoesntexist; Check: IsX64OS; MinVersion: 10.0.17763
Source: "deployment\windowslegacy-amd64\rule-sets\*.srs"; DestDir: "{app}\rule-sets"; Flags: ignoreversion skipifsourcedoesntexist; Check: IsX64OS; OnlyBelowVersion: 10.0.17763
Source: "deployment\windows-arm64\rule-sets\*.srs"; DestDir: "{app}\rule-sets"; Flags: ignoreversion skipifsourcedoesntexist; Check: IsArm64
Source: "deployment\windowslegacy-386\rule-sets\*.srs"; DestDir: "{app}\rule-sets"; Flags: ignoreversion skipifsourcedoesntexist; Check: IsX86OS

[Icons]
Name: "{autoprograms}\DigiThrone"; Filename: "{app}\DigiThrone.exe"
Name: "{autodesktop}\DigiThrone"; Filename: "{app}\DigiThrone.exe"

[Registry]
Root: HKA; Subkey: "Software\DigiThrone"; ValueType: string; ValueName: "InstallPath"; ValueData: "{app}"; Flags: uninsdeletekey

[UninstallDelete]
Type: files; Name: "{app}\updater.old"
Type: files; Name: "{app}\DigiThrone.zip"
Type: filesandordirs; Name: "{app}\update"

[Run]
Filename: "{app}\DigiThrone.exe"; Description: "{cm:LaunchProgram,DigiThrone}"; Flags: postinstall nowait skipifsilent

[UninstallRun]
; Removes this user's elevated-core task and protected DigiThroneCore copy; asks for UAC only when there is one.
Filename: "{app}\DigiThrone.exe"; Parameters: "--elevated-helper uninstall"; Flags: runhidden waituntilterminated; RunOnceId: "RevokeCoreElevation"

[Code]
var
  DeleteUserData: Boolean;

function DefaultInstallDir(Param: String): String;
begin
  if IsAdminInstallMode then
    Result := ExpandConstant('{autopf}\DigiThrone')
  else
    Result := ExpandConstant('{localappdata}\Programs\DigiThrone');
end;

function NextButtonClick(CurPageID: Integer): Boolean;
var
  Dir, Probe: String;
  Created: Boolean;
begin
  Result := True;
  if CurPageID <> wpSelectDir then
    Exit;
  Dir := RemoveBackslashUnlessRoot(WizardDirValue);
  // Uninstalling removes the application folder, so DigiThrone must get a folder of its own.
  if CompareText(ExtractFileName(Dir), 'DigiThrone') <> 0 then
  begin
    Dir := AddBackslash(Dir) + 'DigiThrone';
    WizardForm.DirEdit.Text := Dir;
  end;
  if IsAdminInstallMode then
    Exit;
  Created := not DirExists(Dir);
  Probe := AddBackslash(Dir) + '.digithrone-write-test';
  Result := ForceDirectories(Dir) and SaveStringToFile(Probe, '', False);
  DeleteFile(Probe);
  if Created then
    RemoveDir(Dir);
  if not Result then
    SuppressibleMsgBox('You do not have permission to install to "' + Dir + '".' + #13#10#13#10 +
      'Choose a different folder, or restart Setup and choose to install for all users.', mbError, MB_OK, IDOK);
end;

// Defer updates instead of interrupting an active tunnel.
function PrepareToInstall(var NeedsRestart: Boolean): String;
var
  Locator, Service, Processes, Process: Variant;
  Prefix, ExePath: String;
  I: Integer;
begin
  Result := '';
  Prefix := Lowercase(AddBackslash(ExpandConstant('{app}')));
  try
    Locator := CreateOleObject('WbemScripting.SWbemLocator');
    Service := Locator.ConnectServer('.', 'root\CIMV2');
    Processes := Service.ExecQuery('SELECT * FROM Win32_Process WHERE Name = ''DigiThrone.exe'' OR Name = ''DigiThroneCore.exe''');
    for I := 0 to Processes.Count - 1 do
    begin
      Process := Processes.ItemIndex(I);
      ExePath := '';
      if not VarIsNull(Process.ExecutablePath) then
        ExePath := Process.ExecutablePath;
      if (ExePath = '') or (Pos(Prefix, Lowercase(ExePath)) = 1) then
      begin
        Result := 'DigiThrone is running. Updating could interrupt remote access. Quit DigiThrone when safe, then retry Setup.';
        Log('DigiThrone upgrade deferred: running process');
        Exit;
      end;
    end;
  except
    Result := 'Cannot verify whether DigiThrone is running. Check Windows Management Instrumentation before upgrading.';
  end;
end;

procedure StopDigiThrone;
var
  Locator, Service, Processes, Process: Variant;
  Prefix, ExePath: String;
  I: Integer;
  Stopped: Boolean;
begin
  Prefix := Lowercase(AddBackslash(ExpandConstant('{app}')));
  Stopped := False;
  try
    Locator := CreateOleObject('WbemScripting.SWbemLocator');
    Service := Locator.ConnectServer('.', 'root\CIMV2');
    Processes := Service.ExecQuery('SELECT * FROM Win32_Process WHERE Name = ''DigiThrone.exe'' OR Name = ''DigiThroneCore.exe''');
    for I := 0 to Processes.Count - 1 do
    begin
      Process := Processes.ItemIndex(I);
      if not VarIsNull(Process.ExecutablePath) then
      begin
        // Pascal Script converts a Variant to String on assignment, but not when passed as a String parameter.
        ExePath := Process.ExecutablePath;
        if Pos(Prefix, Lowercase(ExePath)) = 1 then
        begin
          Process.Terminate(0);
          Stopped := True;
        end;
      end;
    end;
  except
    Log('Could not stop DigiThrone: ' + GetExceptionMessage);
  end;
  if Stopped then
    Sleep(1000);
end;

// DigiThrone writes these at runtime; an entry that points at another copy by now belongs to that copy.
function PointsAtApp(const SubKey: String): Boolean;
var
  Command: String;
begin
  Result := RegQueryStringValue(HKEY_CURRENT_USER, SubKey + '\shell\open\command', '', Command) and
    (Pos(Lowercase(ExpandConstant('{app}\DigiThrone.exe')), Lowercase(Command)) > 0);
end;

procedure RemoveOpenWith(const Ext: String);
begin
  RegDeleteValue(HKEY_CURRENT_USER, 'Software\Classes\' + Ext + '\OpenWithProgids', 'DigiThrone.Config');
end;

procedure RemoveAssociations;
begin
  if PointsAtApp('Software\Classes\throne') then
    RegDeleteKeyIncludingSubkeys(HKEY_CURRENT_USER, 'Software\Classes\throne');
  if PointsAtApp('Software\Classes\Applications\DigiThrone.exe') then
    RegDeleteKeyIncludingSubkeys(HKEY_CURRENT_USER, 'Software\Classes\Applications\DigiThrone.exe');
  if not PointsAtApp('Software\Classes\DigiThrone.Config') then
    Exit;
  RegDeleteKeyIncludingSubkeys(HKEY_CURRENT_USER, 'Software\Classes\DigiThrone.Config');
  RemoveOpenWith('.json');
  RemoveOpenWith('.conf');
  RemoveOpenWith('.yaml');
  RemoveOpenWith('.yml');
  // Claimed before 1.3.
  RemoveOpenWith('.ini');
  RemoveOpenWith('.txt');
end;

// DigiThrone writes these to HKLM when it runs elevated, so a per-user uninstall lacks the rights to remove them.
procedure RemoveCrashDumpKey(const ExeName: String);
var
  SubKey, Folder: String;
begin
  SubKey := 'SOFTWARE\Microsoft\Windows\Windows Error Reporting\LocalDumps\' + ExeName;
  if not RegQueryStringValue(HKEY_LOCAL_MACHINE, SubKey, 'DumpFolder', Folder) then
    Exit;
  Folder := Lowercase(AddBackslash(Folder));
  if (Pos(Lowercase(AddBackslash(ExpandConstant('{app}'))), Folder) = 1) or
     (Pos(Lowercase(ExpandConstant('{localappdata}\DigiThrone\')), Folder) = 1) then
    RegDeleteKeyIncludingSubkeys(HKEY_LOCAL_MACHINE, SubKey);
end;

procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
var
  App: String;
begin
  App := ExpandConstant('{app}');
  if CurUninstallStep = usUninstall then
  begin
    StopDigiThrone;
    RemoveAssociations;
    RemoveCrashDumpKey('DigiThrone.exe');
    RemoveCrashDumpKey('DigiThroneCore.exe');
    DeleteUserData := SuppressibleMsgBox('Also delete your DigiThrone profiles, settings and logs?' + #13#10#13#10 +
      'Choose No if you plan to reinstall DigiThrone later and want to keep them.', mbConfirmation, MB_YESNO, IDNO) = IDYES;
  end
  else if (CurUninstallStep = usPostUninstall) and DeleteUserData then
  begin
    if FileExists(App + '\config\throne.db') then
      DelTree(App + '\config', True, True, True);
    // Where DigiThrone keeps its config: Qt's AppConfigLocation.
    DelTree(ExpandConstant('{localappdata}\DigiThrone\config'), True, True, True);
    RemoveDir(ExpandConstant('{localappdata}\DigiThrone'));
    DelTree(ExpandConstant('{userappdata}\DigiThrone'), True, True, True);
    RemoveDir(App);
  end;
end;
