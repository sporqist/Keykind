<#
.SYNOPSIS
Tests the automatic update end to end, without GitHub.

.DESCRIPTION
Builds two test setups (-UpdateTest: they fetch updates from http://127.0.0.1:8765 instead of GitHub), v1.99.0 and
v1.99.1, and serves v1.99.1 like a GitHub release (releases/latest, the setup, SHA256SUMS) on 127.0.0.1:8765.

  1. .\scripts\update-test.ps1 -NeoLayout ..\neo-layout       builds both and starts the server (leave it running)
  2. install dist\update-test\Keykind-Setup-v1.99.0.exe         (admin)
  3. Settings, Updates: "check now", then install; or wait for the check after start
  4. the tray shows v1.99.1 afterwards; the server window logs the requests

Afterwards install a normal build again: test builds keep looking at 127.0.0.1.
#>
param(
    [string]$NeoLayout = "",
    # Only start the server (setups already built)
    [switch]$ServeOnly
)

$ErrorActionPreference = "Stop"
$out = "dist\update-test"
$server = Join-Path $out "server"

if (-not $ServeOnly) {
    if (Test-Path $out) { Remove-Item -Recurse -Force $out }
    foreach ($version in "v1.99.0", "v1.99.1") {
        & (Join-Path $PSScriptRoot "package-rust.ps1") -Version $version -OutDir $out -Installer -NeoLayout $NeoLayout -UpdateTest
    }
    New-Item -ItemType Directory -Force (Join-Path $server "releases") | Out-Null
    $setup = "Keykind-Setup-v1.99.1.exe"
    Copy-Item (Join-Path $out $setup) $server
    $hash = (Get-FileHash (Join-Path $server $setup) -Algorithm SHA256).Hash.ToLower()
    Set-Content -Encoding ascii (Join-Path $server "SHA256SUMS") "$hash  $setup"
    $base = "http://127.0.0.1:8765"
    $release = [ordered]@{
        tag_name = "v1.99.1"; html_url = "$base/"; draft = $false; prerelease = $false
        assets = @(
            [ordered]@{ name = $setup; browser_download_url = "$base/$setup" },
            [ordered]@{ name = "SHA256SUMS"; browser_download_url = "$base/SHA256SUMS" }
        )
    }
    # Written without BOM: Keykind parses it as JSON
    [IO.File]::WriteAllText((Resolve-Path (Join-Path $server "releases")).Path + "\latest", ($release | ConvertTo-Json -Depth 4))
}

Write-Host "Serving $server on http://127.0.0.1:8765 (Ctrl+C stops)"
python -m http.server 8765 --bind 127.0.0.1 --directory $server
