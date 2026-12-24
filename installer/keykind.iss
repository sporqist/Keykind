; Keykind setup (Inno Setup 6). Built by scripts/package-rust.ps1 -Installer from its staging folder:
;   iscc /DSource=<staging>\Keykind /DFamilies=<staging>\families /DAppVersion=<version> /O<out> installer\keykind.iss
;
; Installs for all users to Program Files (only administrators can change files there, which matters because Keykind
; runs elevated), lets the user pick the layout family, and starts Keykind at logon through a scheduled task with the
; highest available rights, so it also works in programs running as administrator. Each account can switch that off or
; on for itself; "only for me" makes off the default for the others. Settings stay per user in %APPDATA%\Keykind and
; survive updates.
;
; Keykind was called ReNeo before: an installed ReNeo 2.0 (its own AppId) is uninstalled silently first, its
; autostart task goes with it, and Keykind copies the settings from %APPDATA%\ReNeo at its first start (the old
; folder stays untouched).

#ifndef AppVersion
  #define AppVersion "dev"
#endif
#ifndef Source
  #define Source "..\dist\staging\Keykind"
#endif
#ifndef Families
  #define Families "..\dist\staging\families"
#endif
; "x64" (also runs on ARM64 Windows, emulated) or "arm64" (native build, only for ARM64 Windows)
#ifndef Arch
  #define Arch "x64"
#endif
#if Arch == "arm64"
  #define Architectures "arm64"
  #define Suffix "-arm64"
  ; Architecture of the Windows App Runtime that keykind-settings.exe needs
  #define RuntimeArch "Arm64"
#else
  #define Architectures "x64compatible"
  #define Suffix ""
  #define RuntimeArch "X64"
#endif

[Setup]
AppId={{2CD52E1D-A0E4-4031-BE85-9E460B0E72BD}
AppName=Keykind
AppVersion={#AppVersion}
AppVerName=Keykind {#AppVersion}
AppPublisher=Keykind contributors
AppPublisherURL=https://github.com/sporqist/Keykind
AppSupportURL=https://github.com/sporqist/Keykind/issues
DefaultDirName={autopf}\Keykind
DisableProgramGroupPage=yes
PrivilegesRequired=admin
ArchitecturesAllowed={#Architectures}
ArchitecturesInstallIn64BitMode={#Architectures}
MinVersion=10.0.17763
LicenseFile={#Source}\COPYING
OutputBaseFilename=Keykind-Setup-{#AppVersion}{#Suffix}
SetupIconFile=..\res\keykind.ico
; The tile from the tray icon at the top right of every page, in two sizes for high DPI
WizardSmallImageFile=..\res\setup_small_64.png,..\res\setup_small_128.png
UninstallDisplayIcon={app}\keykind.exe
UninstallDisplayName=Keykind
WizardStyle=modern
Compression=lzma2/max
SolidCompression=yes
; Keykind is stopped by the code below; the Restart Manager dialog would only confuse
CloseApplications=no
RestartApplications=no

[Languages]
Name: "de"; MessagesFile: "compiler:Languages\German.isl"
Name: "en"; MessagesFile: "compiler:Default.isl"

[CustomMessages]
de.FamilyTitle=Tastaturlayout
de.FamilyDescription=Welche Layout-Familie möchtest du tippen?
de.FamilyHint=Das Layout lässt sich später jederzeit im Tray-Menü oder in den Einstellungen ändern.
de.FamilyNeo=Neo
de.FamilyNeoQwertz=NeoQwertz: Buchstaben wie QWERTZ, dazu Neos Ebenen 3 bis 6
de.FamilyBone=Bone
de.FamilyThreeL=3l
de.FamilyNoted=Noted
de.TaskAutostart=Mit Windows starten (auch für Programme mit Administratorrechten)
de.TaskOnlyMe=Nur für mich: Andere Konten schalten es bei Bedarf selbst in den Einstellungen ein
de.RunNow=Keykind jetzt starten
de.ShortcutComment=Neo und andere Tastaturlayouts für Windows
de.RuntimeMissing=Für das Einstellungsfenster fehlt die Windows App Runtime 2.4. Keykind funktioniert auch ohne; die Einstellungen öffnen sich dann als config.json im Editor.%n%nDie Runtime gibt es kostenlos bei Microsoft:%nhttps://learn.microsoft.com/windows/apps/windows-app-sdk/downloads
de.RemoveSettings=Sollen auch deine Einstellungen gelöscht werden?%n%n%1
en.FamilyTitle=Keyboard layout
en.FamilyDescription=Which layout family do you want to type?
en.FamilyHint=You can change the layout any time in the tray menu or the settings.
en.FamilyNeo=Neo
en.FamilyNeoQwertz=NeoQwertz: letters like QWERTZ, plus Neo's layers 3 to 6
en.FamilyBone=Bone
en.FamilyThreeL=3l
en.FamilyNoted=Noted
en.TaskAutostart=Start with Windows (also for programs running as administrator)
en.TaskOnlyMe=Only for me: other accounts can switch it on in the settings
en.RunNow=Start Keykind now
en.ShortcutComment=Neo and other keyboard layouts for Windows
en.RuntimeMissing=The settings window needs the Windows App Runtime 2.4, which is missing. Keykind works without it; settings then open as config.json in an editor.%n%nGet the runtime for free from Microsoft:%nhttps://learn.microsoft.com/windows/apps/windows-app-sdk/downloads
en.RemoveSettings=Also delete your settings?%n%n%1

[Icons]
; In the Start menu, so Windows search finds Keykind; started again while it runs, it opens the settings. Its app ID
; lets Windows show Keykind's update notifications with buttons (toast.rs APP_ID).
Name: "{autoprograms}\Keykind"; Filename: "{app}\keykind.exe"; WorkingDir: "{app}"; Comment: "{cm:ShortcutComment}"; AppUserModelID: "Keykind"

[Tasks]
Name: "autostart"; Description: "{cm:TaskAutostart}"
Name: "autostart\onlyme"; Description: "{cm:TaskOnlyMe}"; Flags: unchecked

[Registry]
; What Keykind reads about its installation (crates/keykind-win/src/install.rs); RecordAccounts fills the last two.
; Uninstalling deletes the values, never the key: the drivers Keykind installed are recorded below it.
Root: HKLM; Subkey: "Software\Keykind"; Flags: uninsdeletekeyifempty
Root: HKLM; Subkey: "Software\Keykind"; ValueType: string; ValueName: "InstallDir"; ValueData: "{app}"; Flags: uninsdeletevalue
Root: HKLM; Subkey: "Software\Keykind"; ValueType: string; ValueName: "Family"; ValueData: "{code:ChosenFamily}"; Flags: uninsdeletevalue
Root: HKLM; Subkey: "Software\Keykind"; ValueType: string; ValueName: "Autostart"; ValueData: "on"; Flags: uninsdeletevalue; Tasks: autostart
Root: HKLM; Subkey: "Software\Keykind"; ValueType: string; ValueName: "Autostart"; ValueData: "off"; Flags: uninsdeletevalue; Tasks: not autostart
Root: HKLM; Subkey: "Software\Keykind"; ValueType: none; ValueName: "NewAccounts"; Flags: uninsdeletevalue
Root: HKLM; Subkey: "Software\Keykind"; ValueType: none; ValueName: "EnabledAccounts"; Flags: uninsdeletevalue

[InstallDelete]
; The English README was README_EN.md before it became README.md
Type: files; Name: "{app}\README_EN.md"
Type: files; Name: "{app}\README_EN.html"
; Not shipped any more: CC BY-SA 3.0 does not fit GPL-3.0
Type: files; Name: "{app}\compose\klingon.module"
Type: files; Name: "{app}\compose\klingon-kp.module"

[Files]
Source: "{#Source}\keykind.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#Source}\keykind_debug.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#Source}\keykind-settings.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#Source}\layouts.json"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#Source}\keysymdef.h"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#Source}\COPYING"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#Source}\THIRD-PARTY-LICENSES.html"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#Source}\README*"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#Source}\compose\*"; DestDir: "{app}\compose"; Flags: ignoreversion recursesubdirs
Source: "{#Source}\docs\*"; DestDir: "{app}\docs"; Flags: ignoreversion recursesubdirs
; The Neo project's layout drivers with drivers.json (installed into Windows only on request, from the settings)
Source: "{#Source}\drivers\*"; DestDir: "{app}\drivers"; Flags: ignoreversion recursesubdirs skipifsourcedoesntexist
; The chosen family's defaults; the user's own settings live in %APPDATA%\Keykind
Source: "{#Families}\Neo.json"; DestDir: "{app}"; DestName: "config.default.json"; Flags: ignoreversion; Check: IsFamily('Neo')
Source: "{#Families}\NeoQwertz.json"; DestDir: "{app}"; DestName: "config.default.json"; Flags: ignoreversion; Check: IsFamily('NeoQwertz')
Source: "{#Families}\Bone.json"; DestDir: "{app}"; DestName: "config.default.json"; Flags: ignoreversion; Check: IsFamily('Bone')
Source: "{#Families}\3l.json"; DestDir: "{app}"; DestName: "config.default.json"; Flags: ignoreversion; Check: IsFamily('3l')
Source: "{#Families}\Noted.json"; DestDir: "{app}"; DestName: "config.default.json"; Flags: ignoreversion; Check: IsFamily('Noted')

[Run]
; Through the task, so Keykind runs with the same rights as at logon (no extra admin prompt). --now replaces $(Arg0) in
; the task's arguments: Keykind starts even if this account has it off at sign-in, e.g. after an update.
Filename: "{sys}\WindowsPowerShell\v1.0\powershell.exe"; Parameters: "-NoProfile -NonInteractive -ExecutionPolicy Bypass -Command ""$s = New-Object -ComObject Schedule.Service; $s.Connect(); $s.GetFolder('\').GetTask('Keykind').Run('--now')"""; Description: "{cm:RunNow}"; Flags: postinstall nowait runhidden; Tasks: autostart
Filename: "{app}\keykind.exe"; WorkingDir: "{app}"; Description: "{cm:RunNow}"; Flags: postinstall nowait runasoriginaluser; Tasks: not autostart

[UninstallRun]
Filename: "{sys}\schtasks.exe"; Parameters: "/End /TN Keykind"; Flags: runhidden; RunOnceId: "EndTask"
Filename: "{sys}\taskkill.exe"; Parameters: "/F /IM keykind.exe /IM keykind_debug.exe /IM keykind-settings.exe"; Flags: runhidden; RunOnceId: "StopKeykind"
Filename: "{sys}\schtasks.exe"; Parameters: "/Delete /TN Keykind /F"; Flags: runhidden; RunOnceId: "DeleteTask"

[Code]
var
  FamilyPage: TInputOptionWizardPage;

const
  FamilyNames = 'Neo,NeoQwertz,Bone,3l,Noted';
  // ReNeo 2.0's setup (Keykind's old name), with its AppId
  OldUninstallKey = 'Software\Microsoft\Windows\CurrentVersion\Uninstall\{6B1E4C0A-2F7D-4D1C-9B3E-5A8F2C7D9E41}_is1';

function FamilyName(Index: Integer): String;
var
  Names: TStringList;
begin
  Names := TStringList.Create;
  try
    Names.CommaText := FamilyNames;
    Result := Names[Index];
  finally
    Names.Free;
  end;
end;

function IsFamily(Name: String): Boolean;
begin
  Result := FamilyName(FamilyPage.SelectedValueIndex) = Name;
end;

function ChosenFamily(Param: String): String;
begin
  Result := FamilyName(FamilyPage.SelectedValueIndex);
end;

procedure InitializeWizard;
var
  Previous: String;
  I: Integer;
begin
  FamilyPage := CreateInputOptionPage(wpSelectDir, CustomMessage('FamilyTitle'), CustomMessage('FamilyDescription'),
    CustomMessage('FamilyHint'), True, False);
  FamilyPage.Add(CustomMessage('FamilyNeo'));
  FamilyPage.Add(CustomMessage('FamilyNeoQwertz'));
  FamilyPage.Add(CustomMessage('FamilyBone'));
  FamilyPage.Add(CustomMessage('FamilyThreeL'));
  FamilyPage.Add(CustomMessage('FamilyNoted'));
  // On updates, keep the family chosen last time (also in ReNeo's setup)
  FamilyPage.SelectedValueIndex := 0;
  if not RegQueryStringValue(HKLM, OldUninstallKey, 'Inno Setup CodeFile: Family', Previous) then
    Previous := 'Neo';
  Previous := GetPreviousData('Family', Previous);
  for I := 0 to 4 do
    if FamilyName(I) = Previous then
      FamilyPage.SelectedValueIndex := I;
end;

procedure RegisterPreviousData(PreviousDataKey: Integer);
begin
  SetPreviousData(PreviousDataKey, 'Family', FamilyName(FamilyPage.SelectedValueIndex));
end;

function RunHidden(Executable, Parameters: String): Integer;
begin
  if not Exec(Executable, Parameters, '', SW_HIDE, ewWaitUntilTerminated, Result) then
    Result := -1;
end;

function PowerShell(Command: String): Integer;
begin
  Result := RunHidden(ExpandConstant('{sys}\WindowsPowerShell\v1.0\powershell.exe'),
    '-NoProfile -NonInteractive -ExecutionPolicy Bypass -Command "' + Command + '"');
end;

// ReNeo 2.0 is Keykind under its old name: its uninstaller runs silently, which stops it and deletes its autostart
// task but keeps the settings in %APPDATA%\ReNeo (it only asks about them when not silent). An autostart task named
// ReNeo that starts a reneo.exe set up by hand (docs/autostart.md) goes too, so ReNeo doesn't start next to Keykind.
procedure RemoveReNeo;
var
  Uninstaller: String;
  Code: Integer;
begin
  if RegQueryStringValue(HKLM, OldUninstallKey, 'UninstallString', Uninstaller) then
  begin
    Log('Uninstalling ReNeo: ' + Uninstaller);
    Exec(RemoveQuotes(Uninstaller), '/VERYSILENT /SUPPRESSMSGBOXES /NORESTART', '', SW_HIDE, ewWaitUntilTerminated, Code);
    Log('ReNeo uninstaller finished: ' + IntToStr(Code));
  end;
  PowerShell('$task = Get-ScheduledTask -TaskName ReNeo -ErrorAction SilentlyContinue; ' +
    'if ($task -and ($task.Actions | Where-Object { $_.Execute -like ''*reneo.exe*'' })) { ' +
    'Unregister-ScheduledTask -TaskName ReNeo -Confirm:$false }');
end;

// A running Keykind keeps its files locked, and an open settings window too
function PrepareToInstall(var NeedsRestart: Boolean): String;
begin
  RemoveReNeo;
  RunHidden(ExpandConstant('{sys}\schtasks.exe'), '/End /TN Keykind');
  RunHidden(ExpandConstant('{sys}\taskkill.exe'), '/F /IM keykind.exe /IM keykind_debug.exe /IM keykind-settings.exe');
  Sleep(500);
  Result := '';
end;

function BoolText(Value: Boolean): String;
begin
  if Value then Result := 'true' else Result := 'false';
end;

// The logon task: for every user of the PC, with the highest rights they have, never stopped on battery or after
// a time limit (Task Scheduler's defaults would end Keykind when the laptop is unplugged, or after three days)
procedure RegisterTask;
var
  App: String;
begin
  App := ExpandConstant('{app}');
  PowerShell(
    '$action = New-ScheduledTaskAction -Execute ''' + App + '\keykind.exe'' -Argument ''--at-sign-in $(Arg0)'' -WorkingDirectory ''' + App + '''; ' +
    '$trigger = New-ScheduledTaskTrigger -AtLogOn; ' +
    '$principal = New-ScheduledTaskPrincipal -GroupId ''S-1-5-32-545'' -RunLevel Highest; ' +
    '$settings = New-ScheduledTaskSettingsSet -AllowStartIfOnBatteries -DontStopIfGoingOnBatteries ' +
    '-ExecutionTimeLimit ([TimeSpan]::Zero) -MultipleInstances IgnoreNew -StartWhenAvailable ' +
    '-RestartCount 3 -RestartInterval (New-TimeSpan -Minutes 1); ' +
    'Register-ScheduledTask -TaskName Keykind -Action $action -Trigger $trigger -Principal $principal ' +
    '-Settings $settings -Force | Out-Null');
end;

// Which accounts Keykind starts for while they haven't chosen themselves: all, or with "only for me" the one signed in
// here. Not the one running the setup, which can be an administrator whose password was typed in. A silent update keeps
// the list, whoever runs it. With nobody signed in (deployed by the system) there is no "me", so it's on for all.
procedure RecordAccounts;
begin
  if not WizardIsTaskSelected('autostart\onlyme') then
  begin
    RegWriteStringValue(HKLM, 'Software\Keykind', 'NewAccounts', 'on');
    RegWriteStringValue(HKLM, 'Software\Keykind', 'EnabledAccounts', '');
    exit;
  end;
  PowerShell(
    '$key = ''HKLM:\Software\Keykind''; $old = Get-ItemProperty $key; ' +
    '$list = @(); if ($old.NewAccounts -eq ''off'') { $list = @($old.EnabledAccounts -split '';'' | Where-Object { $_ }) }; ' +
    'if (-not ($list -and $' + BoolText(WizardSilent) + ')) { ' +
    '$session = (Get-Process -Id $PID).SessionId; ' +
    '$shell = Get-CimInstance Win32_Process -Filter ''Name=''''explorer.exe'''''' | Where-Object SessionId -eq $session | Select-Object -First 1; ' +
    'if ($shell) { $list += (Invoke-CimMethod -InputObject $shell -MethodName GetOwnerSid).Sid } }; ' +
    '$list = @($list | Where-Object { $_ } | Select-Object -Unique); ' +
    '$new = if ($list) { ''off'' } else { ''on'' }; ' +
    'Set-ItemProperty $key NewAccounts $new; Set-ItemProperty $key EnabledAccounts ($list -join '';'')');
end;

function RuntimeInstalled: Boolean;
begin
  Result := PowerShell('if (Get-AppxPackage -Name Microsoft.WindowsAppRuntime.2 | ' +
    'Where-Object { $_.Version -ge [version]''2.4'' -and $_.Architecture -eq ''{#RuntimeArch}'' }) { exit 0 } else { exit 1 }') = 0;
end;

procedure CurStepChanged(CurStep: TSetupStep);
begin
  if CurStep = ssPostInstall then
  begin
    RecordAccounts;
    if WizardIsTaskSelected('autostart') then
      RegisterTask
    else
      RunHidden(ExpandConstant('{sys}\schtasks.exe'), '/Delete /TN Keykind /F');
    if not RuntimeInstalled and not WizardSilent then
      MsgBox(CustomMessage('RuntimeMissing'), mbInformation, MB_OK);
  end;
end;

procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
var
  Settings: String;
begin
  if CurUninstallStep = usPostUninstall then
  begin
    Settings := ExpandConstant('{userappdata}\Keykind');
    if DirExists(Settings) and not UninstallSilent then
      if MsgBox(FmtMessage(CustomMessage('RemoveSettings'), [Settings]), mbConfirmation, MB_YESNO or MB_DEFBUTTON2) = IDYES then
        DelTree(Settings, True, True, True);
  end;
end;
