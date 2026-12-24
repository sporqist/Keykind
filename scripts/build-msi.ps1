<#
.SYNOPSIS
Builds Keykind-Setup-<version>[-arm64].msi with WiX 7 from a staged package (called by package-rust.ps1 -Msi).

.DESCRIPTION
One file for both languages: the English package with the German one embedded as a transform, which Windows picks by
the user's language. Checks at the end that nothing but Keykind's own helper program can run from the package.

WiX comes from `dotnet tool install --global wix --version 7.0.0`. It asks for its Open Source Maintenance Fee EULA to be
accepted; the fee is only for revenue-generating use, which Keykind is not (reneo-docs installer/msi-SPEC.md).
#>
param(
    [Parameter(Mandatory)] [string]$Source,
    [Parameter(Mandatory)] [string]$Families,
    [Parameter(Mandatory)] [string]$Helper,
    # Release tag like v1.2.0. Anything else is a development build: 0.0.<Build>, older than every release.
    [string]$Version = "dev",
    [int]$Build = 1,
    [ValidateSet("x64", "arm64")] [string]$Arch = "x64",
    [Parameter(Mandatory)] [string]$Out,
    [Parameter(Mandatory)] [string]$WorkDir
)

$ErrorActionPreference = "Stop"
$wixVersion = "7.0.0"
$eula = @("-acceptEula", "wix7")
$root = Split-Path $PSScriptRoot
$installer = Join-Path $root "installer\msi"

function Invoke-Wix {
    & wix @args @eula | Out-Host
    if ($LASTEXITCODE -ne 0) { throw "wix $($args[0]) failed" }
}

$installed = & wix --version
if ($LASTEXITCODE -ne 0 -or -not "$installed".StartsWith($wixVersion)) { throw "WiX $wixVersion is needed (dotnet tool install --global wix --version $wixVersion), found: $installed" }
Invoke-Wix extension add --global "WixToolset.UI.wixext/$wixVersion"

$msiVersion = if ($Version -match '^v?(\d+\.\d+\.\d+)$') { $Matches[1] } else { "0.0.$Build" }
# The same for both languages, or the transform wouldn't fit
$productCode = [guid]::NewGuid().ToString("B").ToUpperInvariant()
New-Item -ItemType Directory -Force $WorkDir | Out-Null

function Build-Language([string]$culture, [string]$texts) {
    $msi = Join-Path $WorkDir "$texts.msi"
    Invoke-Wix build -nologo -arch $Arch -culture $culture -loc (Join-Path $installer "$texts.wxl") -ext "WixToolset.UI.wixext/$wixVersion" `
        -d "Version=$msiVersion" -d "ProductCode=$productCode" -d "Source=$Source" -d "Families=$Families" -d "Helper=$Helper" `
        -d "Res=$(Join-Path $root 'res')" -d "Images=$installer" -intermediateFolder (Join-Path $WorkDir "obj-$texts") -pdbtype none `
        -o $msi (Join-Path $installer "keykind.wxs") (Join-Path $installer "ui.wxs")
    $msi
}

$english = Build-Language "en-US" "en"
$german = Build-Language "de-DE" "de"
$transform = Join-Path $WorkDir "1031.mst"
Invoke-Wix msi transform -nologo -t language $english $german -out $transform

# ─── The German texts go in, named by their language number, and the package says it speaks both ─────────────────────

function Invoke-Com($object, [string]$name, [string]$kind, [object[]]$arguments) {
    # COM doesn't take PowerShell's wrapped values
    $plain = [object[]]@($arguments | ForEach-Object { if ($_ -is [psobject]) { $_.PSObject.BaseObject } else { $_ } })
    $object.GetType().InvokeMember($name, $kind, $null, $object, $plain)
}
$windowsInstaller = New-Object -ComObject WindowsInstaller.Installer
$transacted = 1
$database = Invoke-Com $windowsInstaller "OpenDatabase" "InvokeMethod" @($english, $transacted)
$view = Invoke-Com $database "OpenView" "InvokeMethod" @('INSERT INTO `_Storages` (`Name`, `Data`) VALUES (?, ?)')
$record = Invoke-Com $windowsInstaller "CreateRecord" "InvokeMethod" @(2)
Invoke-Com $record "StringData" "SetProperty" @(1, "1031") | Out-Null
Invoke-Com $record "SetStream" "InvokeMethod" @(2, $transform) | Out-Null
Invoke-Com $view "Execute" "InvokeMethod" @($record) | Out-Null
Invoke-Com $view "Close" "InvokeMethod" @() | Out-Null
$summary = Invoke-Com $database "SummaryInformation" "GetProperty" @(1)
$template = 7
$platform = "$(Invoke-Com $summary "Property" "GetProperty" @($template))".Split(";")[0]
Invoke-Com $summary "Property" "SetProperty" @($template, "$platform;1033,1031") | Out-Null
Invoke-Com $summary "Persist" "InvokeMethod" @() | Out-Null

# ─── Only the helper may run: no WiX library, no script, nothing else ────────────────────────────────────────────────

function Get-Rows([string]$query, [int]$columns) {
    $view = Invoke-Com $database "OpenView" "InvokeMethod" @($query)
    Invoke-Com $view "Execute" "InvokeMethod" @() | Out-Null
    while ($row = Invoke-Com $view "Fetch" "InvokeMethod" @()) {
        , @(1..$columns | ForEach-Object { "$(Invoke-Com $row "StringData" "GetProperty" @($_))" })
    }
    Invoke-Com $view "Close" "InvokeMethod" @() | Out-Null
}
$allowedKinds = @(2, 19, 51) # a program from the package, an error message, setting a property
foreach ($row in Get-Rows 'SELECT `Action`, `Type`, `Source` FROM `CustomAction`' 3) {
    $kind = [int]$row[1] -band 0x3F
    if ($allowedKinds -notcontains $kind -or ($kind -eq 2 -and $row[2] -ne "Helper")) { throw "unexpected custom action: $($row -join ', ')" }
}
foreach ($row in Get-Rows 'SELECT `Name` FROM `Binary`' 1) {
    if ($row[0] -ne "Helper" -and $row[0] -notmatch '^WixUI_(Bmp|Ico)_') { throw "unexpected binary in the package: $($row[0])" }
}
Invoke-Com $database "Commit" "InvokeMethod" @() | Out-Null
foreach ($object in $view, $record, $summary, $database, $windowsInstaller) { [void][Runtime.InteropServices.Marshal]::ReleaseComObject($object) }
[GC]::Collect(); [GC]::WaitForPendingFinalizers()

# Windows Installer's own checks, without four that don't fit this package:
# ICE43 and ICE57 want the Start menu shortcut to belong to one account; here it goes where the program goes, to all
# accounts or to one. ICE61: installing the same version again is meant to replace it (development builds).
# ICE69: the sign-in entry names keykind.exe of another component; there is only one feature, so both always go together.
foreach ($msi in $english, $german) {
    Invoke-Wix msi validate -nologo $msi -sice ICE43 -sice ICE57 -sice ICE61 -sice ICE69
}

Copy-Item -Force $english $Out
Write-Host "Created $Out ($msiVersion)"
