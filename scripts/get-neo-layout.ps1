<#
.SYNOPSIS
Checks out the Neo project's repository at the commit in drivers\neo-layout.json.

.DESCRIPTION
Their server sometimes drops the connection halfway, so it tries three times.
#>
param([string]$OutDir = "..\neo-layout")

$ErrorActionPreference = "Stop"
$pin = Get-Content -Raw (Join-Path $PSScriptRoot "..\drivers\neo-layout.json") | ConvertFrom-Json
if (Test-Path $OutDir) { throw "$OutDir exists already" }
git init --quiet $OutDir
if ($LASTEXITCODE -ne 0) { throw "git init failed" }
foreach ($try in 1..3) {
    git -C $OutDir fetch --quiet --depth 1 "$($pin.source).git" $pin.commit
    if ($LASTEXITCODE -eq 0) { break }
    if ($try -eq 3) { throw "Fetching $($pin.commit) from $($pin.source) failed" }
    Start-Sleep -Seconds (10 * $try)
}
git -C $OutDir checkout --quiet --detach $pin.commit
if ($LASTEXITCODE -ne 0) { throw "git checkout failed" }
