<#
.SYNOPSIS
Downloads the layout drivers built by .github\workflows\drivers.yml and checks them.

.DESCRIPTION
Every file has to match drivers\drivers.json in this repository, and that has to be for the commit in
drivers\neo-layout.json; a release that was changed afterwards doesn't get through.
#>
param(
    [string]$OutDir = "dist\drivers",
    # A drivers.zip that is already here, instead of downloading it
    [string]$Zip = "",
    # Tests only: another drivers.json and pin
    [string]$PinDir = (Join-Path $PSScriptRoot "..\drivers")
)

$ErrorActionPreference = "Stop"
$pin = Get-Content -Raw (Join-Path $PinDir "neo-layout.json") | ConvertFrom-Json
$manifestFile = Join-Path $PinDir "drivers.json"
$manifest = Get-Content -Raw $manifestFile | ConvertFrom-Json
if ($manifest.commit -ne $pin.commit) { throw "drivers.json is for $($manifest.commit), not for $($pin.commit): copy the one from the drivers release" }
if (Test-Path $OutDir) { Remove-Item -Recurse -Force $OutDir }
New-Item -ItemType Directory -Force $OutDir | Out-Null
$download = Join-Path $OutDir "drivers.zip"
if ($Zip) {
    Copy-Item $Zip $download
} else {
    $ProgressPreference = "SilentlyContinue"
    $url = "https://github.com/sporqist/Keykind/releases/download/drivers-$($pin.commit.Substring(0, 7))/drivers.zip"
    Invoke-WebRequest -UseBasicParsing $url -OutFile $download
}
Expand-Archive $download $OutDir
Remove-Item $download
Copy-Item -Force $manifestFile (Join-Path $OutDir "drivers.json")
foreach ($entry in $manifest.files) {
    $path = Join-Path $OutDir "$($entry.arch)\$($entry.file)"
    if (-not (Test-Path $path)) { throw "$path is missing" }
    if ((Get-FileHash $path -Algorithm SHA256).Hash -ne $entry.sha256) { throw "$path doesn't match drivers\drivers.json" }
}
$dlls = @(Get-ChildItem -Recurse -File $OutDir -Filter *.dll)
if ($dlls.Count -ne @($manifest.files).Count) { throw "$OutDir has $($dlls.Count) drivers, drivers.json $(@($manifest.files).Count)" }
Write-Host "$($dlls.Count) drivers from neo-layout $($pin.commit) checked"
