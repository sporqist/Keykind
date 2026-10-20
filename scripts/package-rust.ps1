<#
.SYNOPSIS
Builds Keykind and packs one ZIP file per layout family: Keykind_<Family>.zip.

.DESCRIPTION
Run from the repository root. Each ZIP contains a Keykind folder with keykind.exe, the settings window
keykind-settings.exe, the debug version keykind_debug.exe
(writes a redacted log after asking), the data files and the family's config as config.default.json. README HTML
files are included if they exist (the release workflow renders them with Pandoc).

Builds go to target\package, so a Keykind running from target\release doesn't block the build.

.EXAMPLE
.\scripts\package-rust.ps1 -Version v1.0.0

.EXAMPLE
.\scripts\package-rust.ps1 -Version v1.0.0 -Installer
Also builds Keykind-Setup-v1.0.0.exe with Inno Setup (iscc on PATH), which lets the user pick the layout family.
#>
param(
    # Shown in the tray menu, e.g. the release tag. Empty means development build.
    [string]$Version = "",
    [string]$OutDir = "dist",
    # Also build the setup program (installer\keykind.iss)
    [switch]$Installer,
    # Checkout of the Neo project's repository: builds its native layout drivers into the package's drivers folder
    [string]$NeoLayout = "",
    # x64 (also runs on ARM64 Windows) or a native ARM64 build; ARM64 file names end in "-arm64"
    [ValidateSet("x64", "arm64")] [string]$Arch = "x64",
    # Test builds only: updates come from a local server instead of GitHub (scripts\update-test.ps1)
    [switch]$UpdateTest
)

$ErrorActionPreference = "Stop"
$targetDir = "target\package"
$rustTarget = if ($Arch -eq "arm64") { "aarch64-pc-windows-msvc" } else { "x86_64-pc-windows-msvc" }
$release = "$targetDir\$rustTarget\release"
$suffix = if ($Arch -eq "arm64") { "-arm64" } else { "" }
$families = [ordered]@{ Neo = "config.neo.json"; NeoQwertz = "config.neoqwertz.json"; Bone = "config.bone.json"; "3l" = "config.3l.json"; Noted = "config.noted.json" }

function Build([string]$crate, [string[]]$extraArgs) {
    cargo build --release --locked -p $crate --target $rustTarget --target-dir $targetDir @extraArgs
    if ($LASTEXITCODE -ne 0) { throw "cargo build -p $crate $extraArgs failed" }
}

$env:KEYKIND_VERSION = $Version
try {
    $staging = Join-Path $OutDir "staging"
    $package = Join-Path $staging "Keykind"
    if (Test-Path $staging) { Remove-Item -Recurse -Force $staging }
    New-Item -ItemType Directory -Force $package | Out-Null

    $test = if ($UpdateTest) { ",update-test" } else { "" }
    Build "keykind-win" @("--features", "file-log$test")
    Copy-Item "$release\keykind.exe" (Join-Path $package "keykind_debug.exe")
    Build "keykind-win" $(if ($UpdateTest) { @("--features", "update-test") } else { @() })
    Copy-Item "$release\keykind.exe" (Join-Path $package "keykind.exe")
    # The settings window. Needs the Windows App Runtime 2.4; without it, it opens config.json instead.
    Build "keykind-settings" @()
    Copy-Item "$release\keykind-settings.exe" (Join-Path $package "keykind-settings.exe")
} finally {
    Remove-Item Env:\KEYKIND_VERSION -ErrorAction SilentlyContinue
}

$files = @("compose", "docs", "COPYING", "keysymdef.h", "layouts.json", "README.md", "README_EN.md")
$files += @("README.html", "README_EN.html") | Where-Object { Test-Path $_ }
Copy-Item -Recurse -Path $files -Destination $package
# Plans are for developers
Remove-Item -Recurse -Force (Join-Path $package "docs\plans")
if ($NeoLayout) {
    & (Join-Path $PSScriptRoot "build-drivers.ps1") -NeoLayout $NeoLayout -OutDir (Join-Path $package "drivers")
}

foreach ($family in $families.Keys) {
    Copy-Item -Force $families[$family] (Join-Path $package "config.default.json")
    $zip = Join-Path (Resolve-Path $OutDir) "Keykind_$family$suffix.zip"
    if (Test-Path $zip) { Remove-Item $zip }
    # Zipped from the staging folder, so the entries are under "Keykind\"
    Push-Location $staging
    try {
        7z a -tzip $zip Keykind | Out-Null
        if ($LASTEXITCODE -ne 0) { throw "7z failed for $zip" }
    } finally {
        Pop-Location
    }
    Write-Host "Created $zip"
}
if ($Installer) {
    $familyDir = Join-Path $staging "families"
    New-Item -ItemType Directory -Force $familyDir | Out-Null
    foreach ($family in $families.Keys) {
        Copy-Item $families[$family] (Join-Path $familyDir "$family.json")
    }
    $setupVersion = if ($Version) { $Version } else { "dev" }
    iscc /Q "/DSource=$((Resolve-Path $package).Path)" "/DFamilies=$((Resolve-Path $familyDir).Path)" "/DAppVersion=$setupVersion" "/DArch=$Arch" "/O$((Resolve-Path $OutDir).Path)" installer\keykind.iss
    if ($LASTEXITCODE -ne 0) { throw "iscc failed" }
    Write-Host "Created $(Join-Path $OutDir "Keykind-Setup-$setupVersion$suffix.exe")"
}
Remove-Item -Recurse -Force $staging
