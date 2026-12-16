; The installer, built by tools/Publish.ps1, which passes Version, Bin (the folder
; with the signed exes) and the "sign" tool.
;
; Program Files is required: Windows gives uiAccess only to signed programs there.

#define Name "Corsair Tray"
#define Tray "corsair-tray.exe"
#define RunKey "Software\Microsoft\Windows\CurrentVersion\Run"

[Setup]
AppId={{6B0E0C0D-5B0F-4C55-9C0B-3A1BE31B1C01}
AppName={#Name}
AppVersion={#Version}
AppVerName={#Name} {#Version}
AppPublisher=Gustav Sivander
VersionInfoVersion={#Version}
DefaultDirName={autopf}\corsair-tray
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
OutputBaseFilename=corsair-tray-setup-{#Version}
SolidCompression=yes
SignTool=sign
SignedUninstaller=yes
; Done below, so the mouse is put back in hardware mode first.
CloseApplications=no

[Tasks]
; Only offered as ticked the first time; an update keeps the user's choice.
Name: startup; Description: "Start with Windows"; Flags: checkedonce

[Files]
Source: "{#Bin}\corsair-tray.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#Bin}\corsair-settings.exe"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\{#Name}"; Filename: "{app}\{#Tray}"

[Registry]
Root: HKCU; Subkey: "{#RunKey}"; ValueType: string; ValueName: "corsair-tray"; ValueData: """{app}\{#Tray}"" --background"; Tasks: startup
Root: HKCU; Subkey: "{#RunKey}"; ValueType: none; ValueName: "corsair-tray"; Flags: uninsdeletevalue dontcreatekey

[Run]
; Version 0.1 started the app through scheduled tasks.
Filename: "{sys}\schtasks.exe"; Parameters: "/delete /f /tn ""\corsair-tray\At login"""; Flags: runhidden; Check: OldTasks
Filename: "{sys}\schtasks.exe"; Parameters: "/delete /f /tn ""\corsair-tray\Start"""; Flags: runhidden; Check: OldTasks
; As the user, not as the administrator who installs.
Filename: "{app}\{#Tray}"; Parameters: "--background"; Flags: shellexec runasoriginaluser nowait

[Messages]
FinishedLabel=[name] is running: look for the blue mouse next to the clock. Click it to open the settings.
FinishedLabelNoIcons=[name] is running: look for the blue mouse next to the clock. Click it to open the settings.

[Code]
const
  WM_CLOSE = $0010;
  Mutex = 'Local\corsair-tray-single-instance';

function OldTasks: Boolean;
begin
  Result := FileExists(ExpandConstant('{sys}\Tasks\corsair-tray\Start'));
end;

{ Ask the app to quit the normal way and wait for it. It must not be killed:
  that would leave the mouse in software mode, with dead buttons. An open
  settings window saves before it closes. }
function StopApp: Boolean;
var
  I: Integer;
  Settings, Tray: HWND;
begin
  for I := 1 to 100 do
  begin
    Settings := FindWindowByWindowName('Corsair mouse settings');
    Tray := FindWindowByClassName('corsair-tray-session');
    if (Settings = 0) and (Tray = 0) and not CheckForMutexes(Mutex) then
    begin
      Sleep(300); { the exe file is free a moment later }
      Result := True;
      Exit;
    end;
    if Settings <> 0 then PostMessage(Settings, WM_CLOSE, 0, 0);
    if Tray <> 0 then PostMessage(Tray, WM_CLOSE, 0, 0);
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
