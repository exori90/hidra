; The installer, built by tools/Publish.ps1, which passes Version, Bin (the folder
; with the signed exes) and the "sign" tool.
;
; Program Files is required: Windows gives uiAccess only to signed programs there.

#define Name "Hidra"
#define Tray "hidra.exe"
; APP_ID in crates\hidra-config.
#define AppId "GustavSivander.Hidra"
#define AppIdKey "Software\Classes\AppUserModelId\" + AppId
; What the app was called up to version 0.2. The AppId is the same, so this
; installer also updates that version.
#define OldName "corsair-tray"
#define RunKey "Software\Microsoft\Windows\CurrentVersion\Run"

[Setup]
AppId={{6B0E0C0D-5B0F-4C55-9C0B-3A1BE31B1C01}
AppName={#Name}
AppVersion={#Version}
AppVerName={#Name} {#Version}
AppPublisher=Gustav Sivander
VersionInfoVersion={#Version}
DefaultDirName={autopf}\Hidra
; Do not stay in the old folder.
UsePreviousAppDir=no
DisableDirPage=yes
DisableProgramGroupPage=yes
DisableReadyPage=yes
PrivilegesRequired=admin
; The Run value belongs to the user who installs, like in the app itself.
UsedUserAreasWarning=no
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0
WizardStyle=modern
SetupIconFile=..\assets\app.ico
UninstallDisplayIcon={app}\{#Tray}
OutputDir=..\target\dist
OutputBaseFilename=hidra-setup-{#Version}
SolidCompression=yes
SignTool=sign
SignedUninstaller=yes
; Done below, so the mouse is put back in hardware mode first.
CloseApplications=no

[Tasks]
; Only asked the first time: after that the choice is made in the app, and an
; update leaves it alone.
Name: startup; Description: "Start with Windows"; Check: FirstInstall

[Files]
Source: "{#Bin}\hidra.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#Bin}\hidra-settings.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\assets\notice.png"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\LICENSE-MIT"; DestDir: "{app}"; DestName: "LICENSE-MIT.txt"; Flags: ignoreversion
Source: "..\LICENSE-APACHE"; DestDir: "{app}"; DestName: "LICENSE-APACHE.txt"; Flags: ignoreversion
Source: "..\LICENSES-THIRD-PARTY.txt"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\{#Name}"; Filename: "{app}\{#Tray}"; AppUserModelID: "{#AppId}"

[InstallDelete]
Type: filesandordirs; Name: "{autopf}\{#OldName}"
Type: files; Name: "{autoprograms}\Corsair Tray.lnk"

[Registry]
; The name and icon on our notices.
Root: HKLM; Subkey: "{#AppIdKey}"; ValueType: string; ValueName: "DisplayName"; ValueData: "{#Name}"; Flags: uninsdeletekey
Root: HKLM; Subkey: "{#AppIdKey}"; ValueType: string; ValueName: "IconUri"; ValueData: "{app}\notice.png"
Root: HKCU; Subkey: "{#RunKey}"; ValueType: string; ValueName: "{#Name}"; ValueData: """{app}\{#Tray}"" --background"; Check: StartWithWindows
Root: HKCU; Subkey: "{#RunKey}"; ValueType: none; ValueName: "{#OldName}"; Flags: deletevalue dontcreatekey
Root: HKCU; Subkey: "{#RunKey}"; ValueType: none; ValueName: "{#Name}"; Flags: uninsdeletevalue dontcreatekey

[Run]
; As the user, not as the administrator who installs.
Filename: "{app}\{#Tray}"; Parameters: "--background"; Flags: shellexec runasoriginaluser nowait

[Messages]
FinishedLabel=[name] is running: look for the blue mouse next to the clock. Click it to open the settings.
FinishedLabelNoIcons=[name] is running: look for the blue mouse next to the clock. Click it to open the settings.

[Code]
const
  WM_CLOSE = $0010;
  Mutexes = 'Local\hidra-single-instance,Local\hidra-settings-single-instance,Local\hidra-widget-single-instance,Local\corsair-tray-single-instance';

var
  Installed, OldStarts: Boolean;

function InitializeSetup: Boolean;
begin
  { Asked now, because the entries above change the answers. }
  Installed := RegKeyExists(HKLM, 'Software\Microsoft\Windows\CurrentVersion\Uninstall\{6B0E0C0D-5B0F-4C55-9C0B-3A1BE31B1C01}_is1');
  OldStarts := RegValueExists(HKCU, '{#RunKey}', '{#OldName}');
  Result := True;
end;

function FirstInstall: Boolean;
begin
  Result := not Installed;
end;

function StartWithWindows: Boolean;
begin
  if Installed then
    Result := OldStarts
  else
    Result := WizardIsTaskSelected('startup');
end;

{ Ask the app to quit the normal way and wait for it. It must not be killed:
  that would leave the mouse in software mode, with dead buttons. An open
  settings window saves before it closes. }
function StopApp: Boolean;
var
  I, J: Integer;
  Windows: array of HWND;
  Found: Boolean;
begin
  SetArrayLength(Windows, 5);
  for I := 1 to 100 do
  begin
    Windows[0] := FindWindowByWindowName('Hidra settings');
    Windows[1] := FindWindowByClassName('hidra-session');
    Windows[2] := FindWindowByWindowName('Corsair mouse settings');
    Windows[3] := FindWindowByClassName('corsair-tray-session');
    Windows[4] := FindWindowByWindowName('Hidra widget');
    Found := CheckForMutexes(Mutexes);
    for J := 0 to 4 do
      if Windows[J] <> 0 then
      begin
        Found := True;
        PostMessage(Windows[J], WM_CLOSE, 0, 0);
      end;
    if not Found then
    begin
      Sleep(300); { the exe file is free a moment later }
      Result := True;
      Exit;
    end;
    Sleep(100);
  end;
  Result := False;
end;

function PrepareToInstall(var NeedsRestart: Boolean): String;
begin
  if not StopApp then
    Result := 'The running app did not quit. Quit it from its menu next to the clock and try again.';
end;

function InitializeUninstall: Boolean;
begin
  Result := StopApp;
  if not Result then
    MsgBox('The running app did not quit. Quit it from its menu next to the clock and try again.', mbError, MB_OK);
end;
