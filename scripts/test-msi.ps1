<#
.SYNOPSIS
Installs, updates and removes the MSI for real and checks what it leaves behind. Only for a throwaway machine: it stops,
replaces and removes any Keykind on it. Needs administrator rights.
#>
param(
    [Parameter(Mandatory)] [string]$Msi,
    # A second build. Installing the same file again would only be a repair, not an update.
    [Parameter(Mandatory)] [string]$OtherMsi,
    # The setup program before the MSI, for the move from it
    [string]$OldSetup = "",
    [Parameter(Mandatory)] [string]$LogDir
)

$ErrorActionPreference = "Stop"
if ($env:CI -ne "true") { throw "This installs and removes Keykind for real. It only runs on a CI machine." }
$first = (Resolve-Path $Msi).Path
$second = (Resolve-Path $OtherMsi).Path
New-Item -ItemType Directory -Force $LogDir | Out-Null
$pc = "$env:ProgramFiles\Keykind"
$mine = "$env:LOCALAPPDATA\Programs\Keykind"
$settings = "$env:APPDATA\Keykind"
$sid = [Security.Principal.WindowsIdentity]::GetCurrent().User.Value
$arch = "$([Runtime.InteropServices.RuntimeInformation]::OSArchitecture)".ToLower()
$script:failed = 0
$script:step = 0

function Check([string]$what, $ok) {
    if ($ok) { Write-Host "  ok    $what" } else { Write-Host "  WRONG $what"; $script:failed++ }
}
function Run-Msi([string]$title, [string]$arguments, [int]$expected = 0) {
    $script:step++
    $log = Join-Path (Resolve-Path $LogDir).Path ("{0:d2}.log" -f $script:step)
    Write-Host "== $title"
    $time = Measure-Command { $script:code = (Start-Process msiexec.exe "$arguments /qn /norestart /l*v `"$log`"" -Wait -PassThru).ExitCode }
    Check "exit code $expected (is $script:code, $([int]$time.TotalSeconds) s, log $($script:step))" ($script:code -eq $expected)
    if ($script:code -ne $expected) { Select-String -Path $log -Pattern "return value 3" -Context 12, 0 | Select-Object -First 1 | Out-Host }
}
function Record([string]$root, [string]$name) { (Get-ItemProperty "${root}:\Software\Keykind" -ErrorAction SilentlyContinue).$name }
# The key itself can be missing: Windows Installer removes it with its last value
function Start-Entry { (Get-ItemProperty "HKCU:\Software\Microsoft\Windows\CurrentVersion\Run" -ErrorAction SilentlyContinue).Keykind }
function Task { Get-ScheduledTask -TaskName Keykind -ErrorAction SilentlyContinue }
function Wait-Keykind { for ($i = 0; $i -lt 40; $i++) { if (Get-Process keykind -ErrorAction SilentlyContinue) { return $true }; Start-Sleep -Milliseconds 250 }; $false }
function Clear-Settings { Remove-Item -Recurse -Force "$env:APPDATA\Keykind" -ErrorAction SilentlyContinue }

Run-Msi "whole PC, Bone" "/i `"$first`" KEYKIND_FAMILY=Bone"
Check "program in Program Files" (Test-Path "$pc\keykind.exe")
Check "all five families, no config.default.json" ((Get-ChildItem "$pc\families").Count -eq 5 -and -not (Test-Path "$pc\config.default.json"))
Check "drivers and compose files" ((Test-Path "$pc\drivers\x64\kbdneo2.dll") -and (Test-Path "$pc\compose\en_US.module"))
Check "helper is not installed" (-not (Get-ChildItem -Recurse $pc -Filter "*helper*"))
Check "record: $(Record HKLM InstallDir), $(Record HKLM Family), $(Record HKLM Autostart), $(Record HKLM NewAccounts)" `
    ((Record HKLM InstallDir) -eq "$pc\" -and (Record HKLM Family) -eq "Bone" -and (Record HKLM Autostart) -eq "on" -and (Record HKLM NewAccounts) -eq "on")
$task = Task
Check "task for all accounts with the highest rights" ($task.Principal.GroupId -and "$($task.Principal.RunLevel)" -eq "Highest")
Check "task: $($task.Actions[0].Execute) $($task.Actions[0].Arguments)" ($task.Actions[0].Execute -eq "$pc\keykind.exe" -and $task.Actions[0].Arguments -eq '--at-sign-in $(Arg0)')
Check "every account may run the task" ((New-Object -ComObject Schedule.Service | ForEach-Object { $_.Connect(); $_.GetFolder("\").GetTask("Keykind").GetSecurityDescriptor(4) }) -match "\(A;;[^;]*;;;BU\)")
Check "Start menu entry" (Test-Path "$env:ProgramData\Microsoft\Windows\Start Menu\Programs\Keykind.lnk")
Check "Keykind runs" (Wait-Keykind)
Start-Sleep 3
Check "settings in APPDATA start with Bone" ((Test-Path "$settings\config.json") -and (Get-Content -Raw "$settings\config.json" | ConvertFrom-Json).standaloneLayout -eq "Bone")
& "$pc\keykind.exe" --driver install kbdneo2.dll --out "$env:TEMP\driver.json" | Out-Null
Start-Sleep 2
Check "driver installed: $(Get-Content "$env:TEMP\driver.json")" (Test-Path "$env:SystemRoot\System32\kbdneo2.dll")
function Same([string]$one, [string]$other) { (Get-FileHash $one).Hash -eq (Get-FileHash $other).Hash }
Check "it is the one for $arch, with the one for 32-bit programs" ((Same "$env:SystemRoot\System32\kbdneo2.dll" "$pc\drivers\$arch\kbdneo2.dll") -and (Same "$env:SystemRoot\SysWOW64\kbdneo2.dll" "$pc\drivers\wow64\kbdneo2.dll"))

Run-Msi "update keeps everything, now only for me" "/i `"$second`" KEYKIND_ONLY_ME=1 KEYKIND_UPDATES=notify"
Check "still Bone" ((Record HKLM Family) -eq "Bone")
Check "off for others, on for me: $(Record HKLM NewAccounts), $(Record HKLM EnabledAccounts)" ((Record HKLM NewAccounts) -eq "off" -and (Record HKLM EnabledAccounts) -eq $sid)
Check "update policy" ((Record HKLM Updates) -eq "notify")
Check "driver still there" (Test-Path "$env:SystemRoot\System32\kbdneo2.dll")
Check "one entry in the app list" (@(Get-ItemProperty "HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\*" | Where-Object DisplayName -eq "Keykind").Count -eq 1)
Check "Keykind runs again" (Wait-Keykind)

Run-Msi "update without a word" "/i `"$first`""
Check "accounts and family kept" ((Record HKLM NewAccounts) -eq "off" -and (Record HKLM EnabledAccounts) -eq $sid -and (Record HKLM Family) -eq "Bone")
Check "update policy kept: $(Record HKLM Updates)" ((Record HKLM Updates) -eq "notify")

Run-Msi "only for me next to it is refused" "/i `"$second`" MSIINSTALLPERUSER=1" 1603
Check "the PC's stays" ((Test-Path "$pc\keykind.exe") -and (Task))

Run-Msi "uninstall" "/x `"$first`""
Check "program, task, Start menu entry and record gone" (-not (Test-Path "$pc\keykind.exe") -and -not (Task) -and -not (Record HKLM InstallDir) -and -not (Test-Path "$env:ProgramData\Microsoft\Windows\Start Menu\Programs\Keykind.lnk"))
Check "driver gone" (-not (Test-Path "$env:SystemRoot\System32\kbdneo2.dll"))
Check "Keykind stopped" (-not (Get-Process keykind -ErrorAction SilentlyContinue))
Check "settings stay" (Test-Path "$settings\config.json")

Run-Msi "no start at sign-in, not started" "/i `"$first`" KEYKIND_AUTOSTART=0 KEYKIND_START=0"
Check "no task, record says off" (-not (Task) -and (Record HKLM Autostart) -eq "off")
Check "not started" (-not (Get-Process keykind -ErrorAction SilentlyContinue))
& "$pc\keykind.exe" --driver install kbdneo2.dll --out "$env:TEMP\driver.json" | Out-Null
Start-Sleep 2
Run-Msi "uninstall, drivers stay" "/x `"$first`" KEEP_DRIVERS=1"
Check "driver still there, and still recorded as Keykind's" ((Test-Path "$env:SystemRoot\System32\kbdneo2.dll") -and (Get-ItemProperty "HKLM:\SOFTWARE\Keykind\Drivers").'kbdneo2.dll')

Clear-Settings
Run-Msi "only for me" "/i `"$first`" MSIINSTALLPERUSER=1 KEYKIND_FAMILY=Noted"
Check "program in the account's folder" ((Test-Path "$mine\keykind.exe") -and -not (Test-Path "$pc\keykind.exe"))
Check "no task, but a start at sign-in: $((Start-Entry))" (-not (Task) -and (Start-Entry) -eq "`"$mine\keykind.exe`" --at-sign-in")
Check "recorded for the account only" ((Record HKCU Family) -eq "Noted" -and -not (Record HKLM Family))
Check "Keykind runs" (Wait-Keykind)
Start-Sleep 3
Check "settings in APPDATA, not in the program folder" ((Test-Path "$settings\config.json") -and -not (Test-Path "$mine\config.json"))
Run-Msi "whole PC next to it is refused" "/i `"$second`"" 1603
Run-Msi "update only for me" "/i `"$second`" MSIINSTALLPERUSER=1"
Check "still Noted" ((Record HKCU Family) -eq "Noted")
Check "still starts at sign-in" ((Start-Entry) -eq "`"$mine\keykind.exe`" --at-sign-in")
Run-Msi "uninstall" "/x `"$second`""
Check "all gone" (-not (Test-Path "$mine\keykind.exe") -and -not (Record HKCU InstallDir) -and -not (Start-Entry))

if ($OldSetup) {
    Clear-Settings
    Write-Host "== the setup program before the MSI"
    Set-Content "$env:TEMP\setup.inf" "[Setup]`r`nTasks=autostart" -Encoding ascii
    Start-Process (Resolve-Path $OldSetup).Path "/VERYSILENT /SUPPRESSMSGBOXES /NORESTART /TASKS=autostart" -Wait
    Check "installed with its task" ((Test-Path "$pc\keykind.exe") -and (Task))
    $key = "HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\{2CD52E1D-A0E4-4031-BE85-9E460B0E72BD}_is1"
    # As if 3l had been picked on its page, in a setup from before the registry record
    Set-ItemProperty $key "Inno Setup CodeFile: Family" "3l"
    Remove-ItemProperty "HKLM:\SOFTWARE\Keykind" Family
    New-Item -ItemType Directory -Force $settings | Out-Null
    Set-Content "$settings\config.json" '{ "language": "english" }' -Encoding ascii
    Run-Msi "moves over to the MSI" "/i `"$first`""
    Check "the old setup is gone, its files too" (-not (Test-Path $key) -and -not (Test-Path "$pc\unins000.exe") -and -not (Test-Path "$pc\config.default.json"))
    Check "the MSI's program and task are there" ((Test-Path "$pc\keykind.exe") -and (Task).Actions[0].Arguments -match "at-sign-in")
    Check "family and record: $(Record HKLM Family), $(Record HKLM InstallDir), $(Record HKLM NewAccounts)" ((Record HKLM Family) -eq "3l" -and (Record HKLM InstallDir) -and (Record HKLM NewAccounts) -eq "on")
    Check "settings kept" ((Get-Content -Raw "$settings\config.json") -match "english")
    Run-Msi "uninstall" "/x `"$first`""
}

Write-Host "$script:failed wrong"
if ($script:failed) { exit 1 }
