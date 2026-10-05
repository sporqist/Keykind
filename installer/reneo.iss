; ReNeo setup (Inno Setup 6). Built by scripts/package-rust.ps1 -Installer from its staging folder:
;   iscc /DSource=<staging>\ReNeo /DFamilies=<staging>\families /DAppVersion=<version> /O<out> installer\reneo.iss
;
; Installs for all users to Program Files (only administrators can change files there, which matters because ReNeo
; runs elevated), lets the user pick the layout family, and starts ReNeo at logon through a scheduled task with the
; highest available rights, so it also works in programs running as administrator. Settings stay per user in
; %APPDATA%\ReNeo and survive updates.

#ifndef AppVersion
  #define AppVersion "dev"
#endif
#ifndef Source
  #define Source "..\dist\staging\ReNeo"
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
#else
  #define Architectures "x64compatible"
  #define Suffix ""
#endif

[Setup]
AppId={{6B1E4C0A-2F7D-4D1C-9B3E-5A8F2C7D9E41}
AppName=ReNeo
AppVersion={#AppVersion}
AppVerName=ReNeo {#AppVersion}
AppPublisher=ReNeo contributors
AppPublisherURL=https://github.com/sporqist/ReNeo
AppSupportURL=https://github.com/sporqist/ReNeo/issues
DefaultDirName={autopf}\ReNeo
DisableProgramGroupPage=yes
PrivilegesRequired=admin
ArchitecturesAllowed={#Architectures}
ArchitecturesInstallIn64BitMode={#Architectures}
MinVersion=10.0.17763
LicenseFile={#Source}\COPYING
OutputBaseFilename=ReNeo-Setup-{#AppVersion}{#Suffix}
SetupIconFile=..\res\reneo.ico
; The tile from the tray icon at the top right of every page, in two sizes for high DPI
WizardSmallImageFile=..\res\setup_small_64.png,..\res\setup_small_128.png
UninstallDisplayIcon={app}\reneo.exe
UninstallDisplayName=ReNeo
WizardStyle=modern
Compression=lzma2/max
SolidCompression=yes
; ReNeo is stopped by the code below; the Restart Manager dialog would only confuse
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
de.RunNow=ReNeo jetzt starten
de.RuntimeMissing=Für das Einstellungsfenster fehlt die Windows App Runtime 2.4. ReNeo funktioniert auch ohne; die Einstellungen öffnen sich dann als config.json im Editor.%n%nDie Runtime gibt es kostenlos bei Microsoft:%nhttps://learn.microsoft.com/windows/apps/windows-app-sdk/downloads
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
en.RunNow=Start ReNeo now
en.RuntimeMissing=The settings window needs the Windows App Runtime 2.4, which is missing. ReNeo works without it; settings then open as config.json in an editor.%n%nGet the runtime for free from Microsoft:%nhttps://learn.microsoft.com/windows/apps/windows-app-sdk/downloads
en.RemoveSettings=Also delete your settings?%n%n%1

[Tasks]
Name: "autostart"; Description: "{cm:TaskAutostart}"

[Files]
Source: "{#Source}\reneo.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#Source}\reneo_debug.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#Source}\reneo-settings.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#Source}\layouts.json"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#Source}\keysymdef.h"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#Source}\COPYING"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#Source}\README*"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#Source}\compose\*"; DestDir: "{app}\compose"; Flags: ignoreversion recursesubdirs
Source: "{#Source}\docs\*"; DestDir: "{app}\docs"; Flags: ignoreversion recursesubdirs
; The Neo project's layout drivers with drivers.json (installed into Windows only on request, from the settings)
Source: "{#Source}\drivers\*"; DestDir: "{app}\drivers"; Flags: ignoreversion recursesubdirs skipifsourcedoesntexist
; The chosen family's defaults; the user's own settings live in %APPDATA%\ReNeo
Source: "{#Families}\Neo.json"; DestDir: "{app}"; DestName: "config.default.json"; Flags: ignoreversion; Check: IsFamily('Neo')
Source: "{#Families}\NeoQwertz.json"; DestDir: "{app}"; DestName: "config.default.json"; Flags: ignoreversion; Check: IsFamily('NeoQwertz')
Source: "{#Families}\Bone.json"; DestDir: "{app}"; DestName: "config.default.json"; Flags: ignoreversion; Check: IsFamily('Bone')
Source: "{#Families}\3l.json"; DestDir: "{app}"; DestName: "config.default.json"; Flags: ignoreversion; Check: IsFamily('3l')
Source: "{#Families}\Noted.json"; DestDir: "{app}"; DestName: "config.default.json"; Flags: ignoreversion; Check: IsFamily('Noted')

[Run]
; Through the task, so ReNeo runs with the same rights as at logon (no extra admin prompt)
Filename: "{sys}\schtasks.exe"; Parameters: "/Run /TN ReNeo"; Description: "{cm:RunNow}"; Flags: postinstall nowait runhidden; Tasks: autostart
Filename: "{app}\reneo.exe"; WorkingDir: "{app}"; Description: "{cm:RunNow}"; Flags: postinstall nowait runasoriginaluser; Tasks: not autostart

[UninstallRun]
Filename: "{sys}\schtasks.exe"; Parameters: "/End /TN ReNeo"; Flags: runhidden; RunOnceId: "EndTask"
Filename: "{sys}\taskkill.exe"; Parameters: "/F /IM reneo.exe /IM reneo_debug.exe /IM reneo-settings.exe"; Flags: runhidden; RunOnceId: "StopReNeo"
Filename: "{sys}\schtasks.exe"; Parameters: "/Delete /TN ReNeo /F"; Flags: runhidden; RunOnceId: "DeleteTask"

[Code]
var
  FamilyPage: TInputOptionWizardPage;

const
  FamilyNames = 'Neo,NeoQwertz,Bone,3l,Noted';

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
  // On updates, keep the family chosen last time
  FamilyPage.SelectedValueIndex := 0;
  Previous := GetPreviousData('Family', 'Neo');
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

// A running ReNeo keeps its files locked, and an open settings window too
function PrepareToInstall(var NeedsRestart: Boolean): String;
begin
  RunHidden(ExpandConstant('{sys}\schtasks.exe'), '/End /TN ReNeo');
  RunHidden(ExpandConstant('{sys}\taskkill.exe'), '/F /IM reneo.exe /IM reneo_debug.exe /IM reneo-settings.exe');
  Sleep(500);
  Result := '';
end;

function PowerShell(Command: String): Integer;
begin
  Result := RunHidden(ExpandConstant('{sys}\WindowsPowerShell\v1.0\powershell.exe'),
    '-NoProfile -NonInteractive -ExecutionPolicy Bypass -Command "' + Command + '"');
end;

// The logon task: for every user of the PC, with the highest rights they have, never stopped on battery or after
// a time limit (Task Scheduler's defaults would end ReNeo when the laptop is unplugged, or after three days)
procedure RegisterTask;
var
  App: String;
begin
  App := ExpandConstant('{app}');
  PowerShell(
    '$action = New-ScheduledTaskAction -Execute ''' + App + '\reneo.exe'' -WorkingDirectory ''' + App + '''; ' +
    '$trigger = New-ScheduledTaskTrigger -AtLogOn; ' +
    '$principal = New-ScheduledTaskPrincipal -GroupId ''S-1-5-32-545'' -RunLevel Highest; ' +
    '$settings = New-ScheduledTaskSettingsSet -AllowStartIfOnBatteries -DontStopIfGoingOnBatteries ' +
    '-ExecutionTimeLimit ([TimeSpan]::Zero) -MultipleInstances IgnoreNew -StartWhenAvailable ' +
    '-RestartCount 3 -RestartInterval (New-TimeSpan -Minutes 1); ' +
    'Register-ScheduledTask -TaskName ReNeo -Action $action -Trigger $trigger -Principal $principal ' +
    '-Settings $settings -Force | Out-Null');
end;

function RuntimeInstalled: Boolean;
begin
  Result := PowerShell('if (Get-AppxPackage -Name Microsoft.WindowsAppRuntime.2 | ' +
    'Where-Object { $_.Version -ge [version]''2.4'' -and $_.Architecture -eq ''X64'' }) { exit 0 } else { exit 1 }') = 0;
end;

procedure CurStepChanged(CurStep: TSetupStep);
begin
  if CurStep = ssPostInstall then
  begin
    if WizardIsTaskSelected('autostart') then
      RegisterTask
    else
      RunHidden(ExpandConstant('{sys}\schtasks.exe'), '/Delete /TN ReNeo /F');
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
    Settings := ExpandConstant('{userappdata}\ReNeo');
    if DirExists(Settings) and not UninstallSilent then
      if MsgBox(FmtMessage(CustomMessage('RemoveSettings'), [Settings]), mbConfirmation, MB_YESNO or MB_DEFBUTTON2) = IDYES then
        DelTree(Settings, True, True, True);
  end;
end;
