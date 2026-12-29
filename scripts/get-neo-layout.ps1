<#
.SYNOPSIS
Checks out the driver sources of the Neo project's repository at the commit in drivers\neo-layout.json.

.DESCRIPTION
Their server often drops larger downloads halfway, so it only fetches the folder needed, and tries three times.
#>
param([string]$OutDir = "..\neo-layout")

$ErrorActionPreference = "Stop"
$pin = Get-Content -Raw (Join-Path $PSScriptRoot "..\drivers\neo-layout.json") | ConvertFrom-Json
if (Test-Path $OutDir) { throw "$OutDir exists already" }
git init --quiet $OutDir
if ($LASTEXITCODE -ne 0) { throw "git init failed" }
git -C $OutDir remote add origin "$($pin.source).git"
# Files come with the checkout, and only those in these paths
git -C $OutDir config remote.origin.promisor true
git -C $OutDir config remote.origin.partialclonefilter blob:none
git -C $OutDir sparse-checkout set --no-cone /COPYING /windows/kbdneo2/
if ($LASTEXITCODE -ne 0) { throw "git sparse-checkout failed" }
foreach ($try in 1..3) {
    git -C $OutDir fetch --quiet --depth 1 --filter=blob:none origin $pin.commit
    if ($LASTEXITCODE -eq 0) { git -C $OutDir checkout --quiet --detach $pin.commit }
    if ($LASTEXITCODE -eq 0) { break }
    if ($try -eq 3) { throw "Fetching $($pin.commit) from $($pin.source) failed" }
    Start-Sleep -Seconds (10 * $try)
}
