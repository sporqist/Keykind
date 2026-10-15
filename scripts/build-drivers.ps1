<#
.SYNOPSIS
Builds the Neo project's native keyboard layout drivers (kbdneo2.dll and friends) for x64, ARM64 and 32-bit WOW64.

.DESCRIPTION
The drivers are the Neo project's (GPL-3.0, https://git.neo-layout.org/neo/neo-layout), built from a checkout at a
fixed commit so the result can be traced to its source. Uses the compiler flags of the project's own build scripts
(windows/kbdneo2/build/build_variant_*.cmd), adds ARM64, and writes drivers.json with each file's SHA-256 for the
installer's checks.

Output: <OutDir>\x64\, arm64\ (System32 on 64-bit and ARM64 Windows) and wow64\ (SysWOW64, 32-bit programs).

.EXAMPLE
.\scripts\build-drivers.ps1 -NeoLayout ..\neo-layout
#>
param(
    # Checkout of https://git.neo-layout.org/neo/neo-layout
    [Parameter(Mandatory)] [string]$NeoLayout,
    [string]$OutDir = "dist\drivers",
    [string[]]$Layouts = @("neo2", "bone", "gr2", "mine", "koy", "noted")
)

$ErrorActionPreference = "Stop"
$source = Join-Path (Resolve-Path $NeoLayout) "windows\kbdneo2\source"
$commit = (git -C $NeoLayout rev-parse HEAD).Trim()
# Every Visual Studio with C++ tools, newest first; each target uses the first one that has its compiler (the ARM64
# tools may be installed in an older Visual Studio only)
$installations = @(& "${env:ProgramFiles(x86)}\Microsoft Visual Studio\Installer\vswhere.exe" -products * -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -sort -property installationPath)
if (-not $installations) { throw "Visual Studio with C++ build tools not found" }
# vcvarsall looks for vswhere on PATH
$env:PATH = "${env:ProgramFiles(x86)}\Microsoft Visual Studio\Installer;$env:PATH"

$common = "/nologo /Brepro /W4 /WX /O2 /D WIN32_LEAN_AND_MEAN=1 /D _WIN32_WINNT=0x0A00 /D WINVER=0x0A00 /D WINNT=1 /D NTDDI_VERSION=0x0A000007 /D _WINDLL /Gm- /MD /GS /guard:cf /fp:precise /Zc:wchar_t- /Zc:forScope /Zc:inline /TC"
# Linker flags from the Neo build: one merged read-execute section, no entry point. /Brepro (compiler and linker):
# no timestamps, so the same source and compiler give the same file and the hash in drivers.json stays stable
$link = "/NOLOGO /Brepro /INCREMENTAL:NO /NOENTRY /DLL /DYNAMICBASE /NXCOMPAT /guard:cf /IGNORE:4198,4010,4037,4039,4065,4070,4078,4087,4089,4221,4108,4088,4218,4235,4254 -merge:.edata=.data -merge:.rdata=.data -merge:.text=.data -merge:.bss=.data -section:.data,re"
$variants = [ordered]@{
    x64   = @{ Env = "x64";       Cl = "/D _WIN64 /D _AMD64_ /D AMD64 /Gz"; Rc = "/D _WIN64 /D _AMD64_=1 /D AMD64"; Machine = "X64" }
    arm64 = @{ Env = "x64_arm64"; Cl = "/D _WIN64 /D _ARM64_ /D ARM64";     Rc = "/D _WIN64 /D _ARM64_=1 /D ARM64"; Machine = "ARM64" }
    wow64 = @{ Env = "x64_x86";   Cl = "/D _X86_=1 /D STD_CALL /D BUILD_WOW6432 /Gz"; Rc = "/D _X86_=1 /D BUILD_WOW6432"; Machine = "X86" }
}
# The compiler for each target, under VC\Tools\MSVC\<version>\bin\Hostx64
$targets = @{ x64 = "x64"; arm64 = "arm64"; wow64 = "x86" }
function Find-VisualStudio([string]$target) {
    foreach ($vs in $installations) {
        $hostBin = Get-ChildItem (Join-Path $vs "VC\Tools\MSVC") -ErrorAction SilentlyContinue | Sort-Object Name | Select-Object -Last 1 | ForEach-Object { Join-Path $_.FullName "bin\Hostx64" }
        if ($hostBin -and (Test-Path (Join-Path $hostBin "$target\cl.exe"))) { return $vs }
    }
    return $null
}

$files = @()
foreach ($arch in $variants.Keys) {
    $v = $variants[$arch]
    $vs = Find-VisualStudio $targets[$arch]
    if (-not $vs) {
        Write-Warning "No C++ compiler for $arch in any Visual Studio; skipping (Visual Studio Installer: MSVC $arch build tools)"
        continue
    }
    $vcvars = Join-Path $vs "VC\Auxiliary\Build\vcvarsall.bat"
    $out = Join-Path $OutDir $arch
    New-Item -ItemType Directory -Force $out | Out-Null
    $out = (Resolve-Path $out).Path
    foreach ($layout in $Layouts) {
        $dir = Join-Path $source "kbd$layout"
        $obj = Join-Path $env:TEMP "keykind-drivers-$arch-$layout"
        New-Item -ItemType Directory -Force $obj | Out-Null
        $commands = @(
            "call `"$vcvars`" $($v.Env) >nul",
            "cd /d `"$dir`"",
            "cl /c $common $($v.Cl) /Fo`"$obj\\`" kbd$layout.c",
            "rc /nologo $($v.Rc) /l 0x0409 /fo `"$obj\kbd$layout.res`" kbd$layout.rc",
            "link $link /MACHINE:$($v.Machine) /DEF:kbd$layout.def /OUT:`"$out\kbd$layout.dll`" `"$obj\kbd$layout.res`" `"$obj\kbd$layout.obj`" kernel32.lib user32.lib"
        )
        cmd /c ($commands -join " && ")
        if ($LASTEXITCODE -ne 0) { throw "Building kbd$layout for $arch failed" }
        # The linker's import library and export file are of no use for a layout driver
        Remove-Item (Join-Path $out "kbd$layout.lib"), (Join-Path $out "kbd$layout.exp") -ErrorAction SilentlyContinue
        $dll = Join-Path $out "kbd$layout.dll"
        $files += [ordered]@{ arch = $arch; file = "kbd$layout.dll"; sha256 = (Get-FileHash $dll -Algorithm SHA256).Hash.ToLower() }
        Write-Host "Built $arch\kbd$layout.dll"
    }
}
[ordered]@{ source = "https://git.neo-layout.org/neo/neo-layout"; commit = $commit; files = $files } |
    ConvertTo-Json -Depth 4 | Set-Content -Encoding utf8 (Join-Path $OutDir "drivers.json")
Write-Host "Wrote $(Join-Path $OutDir 'drivers.json') (neo-layout $commit)"
