; Per-user installer. Build it with installer/build.ps1.

#ifndef AppVersion
  #error AppVersion must be defined
#endif
#ifndef AppDir
  #error AppDir must be defined
#endif

#define AppName "ScreenShift"
#define AppUrl "https://github.com/s0gg/ScreenShift"
#define TrayExe "screenshift-tray.exe"
; Keep in sync with WINDOW_CLASS and MUTEX in src/win32/tray.rs, including those of past releases.
#define TrayWindowClass "ScreenShiftTray"
#define TrayMutex "ScreenShiftTray.SingleInstance"

[Setup]
; Identifies the app across versions. If it ever changes, updates no longer replace older versions.
AppId={{3F5D36AF-1983-431D-A617-CF8D3ACBCA71}
AppName={#AppName}
AppVersion={#AppVersion}
AppPublisher=s0gg
AppPublisherURL={#AppUrl}
AppSupportURL={#AppUrl}/issues
AppUpdatesURL={#AppUrl}/releases/latest
VersionInfoVersion={#AppVersion}
; Installs for the current user only, so no administrator rights are needed.
PrivilegesRequired=lowest
DefaultDirName={autopf}\{#AppName}
DisableProgramGroupPage=yes
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0.17763
OutputBaseFilename=ScreenShift-Setup-x64
SetupIconFile={#AppDir}\screenshift.ico
UninstallDisplayIcon={app}\screenshift.ico
WizardStyle=modern
Compression=lzma2/max
SolidCompression=yes
; Never run two installers at once.
SetupMutex={#AppName}Setup
; The tray app is closed and restarted by the code below.
RestartApplications=no

[Tasks]
Name: startup; Description: "Start {#AppName} when I sign in"; Flags: unchecked

[InstallDelete]
; Recreated below if the task is still selected.
Type: files; Name: "{userstartup}\{#AppName}.lnk"

[Files]
Source: "{#AppDir}\*"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\{#AppName}"; Filename: "{app}\{#TrayExe}"; IconFilename: "{app}\screenshift.ico"
Name: "{userstartup}\{#AppName}"; Filename: "{app}\{#TrayExe}"; IconFilename: "{app}\screenshift.ico"; Tasks: startup

[Run]
Filename: "{app}\{#TrayExe}"; Description: "{cm:LaunchProgram,{#AppName}}"; Flags: nowait postinstall skipifsilent
; A silent update brings the app back only if it was running before.
Filename: "{app}\{#TrayExe}"; Flags: nowait skipifnotsilent; Check: WasTrayRunning

[Code]
const
  WM_CLOSE = $0010;
  CloseTimeoutMs = 10000;

var
  TrayWasRunning: Boolean;

function WasTrayRunning: Boolean;
begin
  Result := TrayWasRunning;
end;

{ Closes the tray app, wherever it was started from. Returns False if it keeps running. }
function CloseTray: Boolean;
var
  Window: HWND;
  Waited: Integer;
begin
  Window := FindWindowByClassName('{#TrayWindowClass}');
  if Window <> 0 then
    PostMessage(Window, WM_CLOSE, 0, 0);
  Waited := 0;
  while CheckForMutexes('{#TrayMutex}') and (Waited < CloseTimeoutMs) do
  begin
    Sleep(100);
    Waited := Waited + 100;
  end;
  Result := not CheckForMutexes('{#TrayMutex}');
end;

function PrepareToInstall(var NeedsRestart: Boolean): String;
begin
  Result := '';
  TrayWasRunning := CheckForMutexes('{#TrayMutex}');
  if TrayWasRunning and not CloseTray then
    Result := '{#AppName} is still running. Quit it from its tray icon, then try again.';
end;

function InitializeUninstall: Boolean;
begin
  Result := CloseTray;
  if not Result then
    SuppressibleMsgBox('{#AppName} is still running. Quit it from its tray icon, then try again.',
      mbError, MB_OK, IDOK);
end;
