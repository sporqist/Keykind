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

.EXAMPLE
.\scripts\package-rust.ps1 -Version v1.0.0 -Msi
Also builds Keykind-Setup-v1.0.0.msi with WiX (wix on PATH).
#>
param(
    # Shown in the tray menu, e.g. the release tag. Empty means development build.
    [string]$Version = "",
    [string]$OutDir = "dist",
    # Also build the setup program (installer\keykind.iss)
    [switch]$Installer,
    # Also build the installer package (installer\msi) with WiX 7, see scripts\build-msi.ps1
    [switch]$Msi,
    # And a second one, dist\test\other.msi, so scripts\test-msi.ps1 can test updating
    [switch]$SecondMsi,
    # Counts up in CI, so a newer development MSI replaces an older one
    [int]$Build = 1,
    # Checkout of the Neo project's repository: builds its native layout drivers into the package's drivers folder.
    # Every package has them; empty means ..\neo-layout.
    [string]$NeoLayout = "",
    # Or drivers that are built already (scripts\build-drivers.ps1 or get-drivers.ps1)
    [string]$Drivers = "",
    # x64 (also runs on ARM64 Windows) or a native ARM64 build; ARM64 file names end in "-arm64"
    [ValidateSet("x64", "arm64")] [string]$Arch = "x64",
    # Test builds only: updates come from a local server instead of GitHub (scripts\update-test.ps1)
    [switch]$UpdateTest
)

$ErrorActionPreference = "Stop"
# A package without drivers offers the driver install and fails after the admin password, so there is none
if (-not $NeoLayout) { $NeoLayout = "..\neo-layout" }
if ($Drivers) {
    if (-not (Test-Path (Join-Path $Drivers "drivers.json"))) { throw "$Drivers has no drivers.json" }
} elseif (-not (Test-Path (Join-Path $NeoLayout "windows\kbdneo2\source"))) {
    throw "Keykind packages need the Neo drivers: pass -NeoLayout <checkout of https://git.neo-layout.org/neo/neo-layout>"
}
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
    if ($Msi) { Build "keykind-install-helper" @() }
} finally {
    Remove-Item Env:\KEYKIND_VERSION -ErrorAction SilentlyContinue
}

$files = @("compose", "docs", "COPYING", "keysymdef.h", "layouts.json", "README.md", "README_DE.md")
$files += @("README.html", "README_DE.html") | Where-Object { Test-Path $_ }
Copy-Item -Recurse -Path $files -Destination $package
# Plans are for developers
Remove-Item -Recurse -Force (Join-Path $package "docs\plans")
# The license texts of every Rust library compiled in (MIT and Apache-2.0 require them in each copy)
cargo about generate --locked --fail -o (Join-Path $package "THIRD-PARTY-LICENSES.html") about.hbs
if ($LASTEXITCODE -ne 0) { throw "cargo about failed (cargo install --locked cargo-about)" }
$driverDir = Join-Path $package "drivers"
if ($Drivers) {
    Copy-Item -Recurse $Drivers $driverDir
} else {
    & (Join-Path $PSScriptRoot "build-drivers.ps1") -NeoLayout $NeoLayout -OutDir $driverDir
}
# Every driver for System32 and SysWOW64, each file matching drivers.json, as keykind.exe checks before installing
$manifest = Get-Content -Raw (Join-Path $driverDir "drivers.json") | ConvertFrom-Json
$system32 = if ($Arch -eq "arm64") { "arm64" } else { "x64" }
foreach ($folder in @($system32, "wow64")) {
    foreach ($dll in @("kbdneo2.dll", "kbdbone.dll", "kbdgr2.dll", "kbdmine.dll", "kbdkoy.dll", "kbdnoted.dll")) {
        $entry = $manifest.files | Where-Object { $_.arch -eq $folder -and $_.file -eq $dll }
        $path = Join-Path $driverDir "$folder\$dll"
        if (-not $entry -or -not (Test-Path $path)) { throw "drivers: $folder\$dll is missing" }
        if ((Get-FileHash $path -Algorithm SHA256).Hash -ne $entry.sha256) { throw "drivers: $folder\$dll doesn't match drivers.json" }
    }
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
if ($Installer -or $Msi) {
    $familyDir = Join-Path $staging "families"
    New-Item -ItemType Directory -Force $familyDir | Out-Null
    foreach ($family in $families.Keys) {
        Copy-Item $families[$family] (Join-Path $familyDir "$family.json")
    }
    $setupVersion = if ($Version) { $Version } else { "dev" }
}
if ($Msi) {
    $msis = @("Keykind-Setup-$setupVersion$suffix.msi")
    if ($SecondMsi) {
        New-Item -ItemType Directory -Force (Join-Path $OutDir "test") | Out-Null
        $msis += "test\other.msi"
    }
    foreach ($name in $msis) {
        & (Join-Path $PSScriptRoot "build-msi.ps1") -Source (Resolve-Path $package).Path -Families (Resolve-Path $familyDir).Path `
            -Helper (Resolve-Path "$release\keykind-install-helper.exe").Path -Version $setupVersion -Build $Build -Arch $Arch `
            -Out (Join-Path (Resolve-Path $OutDir).Path $name) -WorkDir (Join-Path (Resolve-Path $targetDir).Path "msi-$Arch")
    }
}
if ($Installer) {
    iscc /Q "/DSource=$((Resolve-Path $package).Path)" "/DFamilies=$((Resolve-Path $familyDir).Path)" "/DAppVersion=$setupVersion" "/DArch=$Arch" "/O$((Resolve-Path $OutDir).Path)" installer\keykind.iss
    if ($LASTEXITCODE -ne 0) { throw "iscc failed" }
    Write-Host "Created $(Join-Path $OutDir "Keykind-Setup-$setupVersion$suffix.exe")"
}
Remove-Item -Recurse -Force $staging

# SBOM (CycloneDX) of each program for this architecture, published next to the packages
cargo cyclonedx --format json --spec-version 1.5 --describe binaries --target $rustTarget
if ($LASTEXITCODE -ne 0) { throw "cargo cyclonedx failed (cargo install --locked cargo-cyclonedx)" }
$binaries = @(@("keykind-win", "keykind"), @("keykind-settings", "keykind-settings"), @("keykind-install-helper", "keykind-install-helper"))
foreach ($bin in $binaries) {
    $bom = Join-Path "crates\$($bin[0])" "$($bin[1])_bin.cdx.json"
    $sbom = Join-Path $OutDir "Keykind-SBOM-$($bin[1])$suffix.cdx.json"
    Move-Item -Force $bom $sbom
    Write-Host "Created $sbom"
}
if ($Msi) {
    # The MSI's pages are compiled from WixUI, which no Cargo.lock knows about
    $wixUi = [ordered]@{
        type = "library"; name = "WixToolset.UI.wixext"; version = "7.0.0"; purl = "pkg:nuget/WixToolset.UI.wixext@7.0.0"
        licenses = @(@{ license = @{ id = "MS-RL" } })
        externalReferences = @(@{ type = "vcs"; url = "https://github.com/wixtoolset/wix/tree/v7.0.0/src/ext/UI/wixlib" })
    }
    $bom = [ordered]@{
        bomFormat = "CycloneDX"; specVersion = "1.5"; version = 1
        metadata = @{ component = @{ type = "application"; name = "Keykind-Setup"; version = $setupVersion } }
        components = @($wixUi)
    }
    $sbom = Join-Path $OutDir "Keykind-SBOM-setup$suffix.cdx.json"
    $bom | ConvertTo-Json -Depth 8 | Set-Content -Encoding utf8 $sbom
    Write-Host "Created $sbom"
}
