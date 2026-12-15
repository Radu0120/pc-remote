; PC Remote installer (Inno Setup 6). Per user, no admin: the user picks the folder (default
; %LOCALAPPDATA%\Programs\PC Remote). The exe keeps its data (config.json, scripts\, logs\) in that folder.
;
; Build: ISCC.exe /DAppVersion=1.2.3 web\installer\pc-remote.iss
;   -> web\installer\out\pc-remote-setup-1.2.3.exe   (needs web\server\target\release\pc-remote.exe)
; Silent update (what the app runs): pc-remote-setup-x.exe /VERYSILENT /SUPPRESSMSGBOXES /NORESTART /SP- /DIR=<folder>

#ifndef AppVersion
  #define AppVersion "0.0.0"
#endif

[Setup]
AppId={{22d827cc-2e86-46b1-8397-344bfbb75771}
AppName=PC Remote
AppVersion={#AppVersion}
AppVerName=PC Remote {#AppVersion}
AppPublisher=radu0120
AppPublisherURL=https://github.com/Radu0120/pc-remote
AppSupportURL=https://github.com/Radu0120/pc-remote/issues
AppUpdatesURL=https://github.com/Radu0120/pc-remote/releases
VersionInfoVersion={#AppVersion}
PrivilegesRequired=lowest
PrivilegesRequiredOverridesAllowed=
DefaultDirName={autopf}\PC Remote
UsePreviousAppDir=yes
DisableDirPage=no
DisableProgramGroupPage=yes
DisableReadyPage=yes
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0.17134
OutputDir=out
OutputBaseFilename=pc-remote-setup-{#AppVersion}
SetupIconFile=..\server\assets\icon.ico
UninstallDisplayIcon={app}\pc-remote.exe
UninstallDisplayName=PC Remote
WizardStyle=modern
Compression=lzma2/max
SolidCompression=yes
; The app is stopped with its own --quit (PrepareToInstall), not Restart Manager.
CloseApplications=no
RestartApplications=no
LicenseFile=..\..\LICENSE

[Files]
Source: "..\server\target\release\pc-remote.exe"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{userprograms}\PC Remote"; Filename: "{app}\pc-remote.exe"; WorkingDir: "{app}"

[Tasks]
Name: autostart; Description: "Start with Windows (in the tray, so your phone can always reach this PC)"; Check: not IsUpgrade

[Run]
Filename: "{app}\pc-remote.exe"; Parameters: "--autostart on"; Tasks: autostart; Flags: runhidden
Filename: "{app}\pc-remote.exe"; Description: "Open PC Remote"; Flags: postinstall nowait skipifsilent
; A silent install is an update: start it again (opens the window, so the user sees it's back).
; /NOSTART=1 skips that (testing the installer next to a running copy).
Filename: "{app}\pc-remote.exe"; Flags: nowait; Check: WizardSilent and not NoStart

[UninstallRun]
Filename: "{app}\pc-remote.exe"; Parameters: "--cleanup"; Flags: runhidden waituntilterminated; RunOnceId: "cleanup"

[UninstallDelete]
Type: filesandordirs; Name: "{app}\logs"
Type: files; Name: "{app}\serve-routes.json"
Type: dirifempty; Name: "{app}"

[Code]
function NoStart: Boolean;
begin
  Result := ExpandConstant('{param:NOSTART|0}') = '1';
end;

function IsUpgrade: Boolean;
begin
  Result := FileExists(ExpandConstant('{app}\pc-remote.exe'));
end;

// Stop the running copy (server, tray, window) before replacing the exe.
function PrepareToInstall(var NeedsRestart: Boolean): String;
var
  Code: Integer;
  Exe: String;
begin
  Result := '';
  Exe := ExpandConstant('{app}\pc-remote.exe');
  if FileExists(Exe) then
  begin
    Exec(Exe, '--quit', '', SW_HIDE, ewWaitUntilTerminated, Code);
    if Code <> 0 then
      Result := 'PC Remote is still running. Quit it from its tray icon, then try again.';
  end;
end;

procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
begin
  if CurUninstallStep = usPostUninstall then
    if DirExists(ExpandConstant('{app}')) and not UninstallSilent then
      MsgBox('PC Remote is removed. Your config.json and your own scripts are still in ' +
        ExpandConstant('{app}') + ' (delete the folder if you don''t need them).', mbInformation, MB_OK);
end;
