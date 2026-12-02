# TP #133 spike: start a Houdini GUI that loads the thTumbleViewHook DSO and
# runs the measurement driver (hpath/python3.13libs/spike133.py), which builds
# the scenes, times them, writes results.json + screenshots and quits.
#
# Build first (from the repo root):
#   cmake -B build-hook-windows-houdini22 -S src/delegate -A x64 "-DHFS=<HFS>" `
#         -DTH_RUST_TARGET_DIR=<private rust target dir> -DTH_BUILD_SCENE_HOOK=ON
#   cmake --build build-hook-windows-houdini22 --config Release --target thTumbleViewHook
#   copy build-hook-windows-houdini22/Release/thTumbleViewHook.dll to plugins/houdini22/thTumbleViewHook/dso/
# and the delegate (for the LOP runs): .ci/build_delegate.py into plugins/houdini22/hdThPlayblast.
#
#   launch.ps1 -Plan all -Tag run1 -Out C:\temp\tp133
#   uv run --no-project python summarize.py C:\temp\tp133\run_run1\results.json
param(
    [string]$Plan = "all",          # all | obj | cornell | heavy | lop | diag
    [string]$Tag = "run",
    [string]$Seconds = "5",
    [string]$Out = (Join-Path $env:TEMP "tp133"),
    [string]$Hfs = "C:\Program Files\Side Effects Software\Houdini 22.0.508",
    [string]$Exe = "houdinifx.exe",
    [string]$Extra = "",            # "K=V;K=V" more environment
    [string]$Dso = ""               # the folder holding thTumbleViewHook.dll (default: the plugins tree)
)
$ErrorActionPreference = "Stop"
$here = $PSScriptRoot
$tree = (Resolve-Path (Join-Path $here "..\..\..\..")).Path
$out = Join-Path $Out "run_$Tag"
New-Item -ItemType Directory -Force $out | Out-Null
$prefs = Join-Path $Out "prefs__HVER__"

$env:HOUDINI_PACKAGE_SKIP = "1"
if (-not $Dso) { $Dso = Join-Path $tree "plugins\houdini22\thTumbleViewHook\dso" }
$env:HOUDINI_DSO_PATH = "$Dso;&"
# hpath: the driver; the composite shader from the package root's glsl/.
$env:HOUDINI_PATH = "$here\hpath;&"
$env:HOUDINI_GLSL_PATH = (Join-Path $tree "glsl") + ";&"
$env:HOUDINI_USER_PREF_DIR = $prefs
$env:HOUDINI_USE_HFS_OCL = "0"
$env:HOUDINI_NO_START_PAGE_SPLASH = "1"
$env:HOUDINI_ANONYMOUS_STATISTICS = "0"
$env:PXR_PLUGINPATH_NAME = "$tree\plugins\houdini22\hdThPlayblast\resources"
$env:TH_HOOK_DLL = Join-Path $Dso "thTumbleViewHook.dll"
$env:TH_HOOK_LOG = "$out\hook.log"
$env:TH_HOOK_STDERR = "$out\stderr.log"
$env:TH_PLAYBLAST_TIMING = "1"
$env:TH_SPIKE_OUT = $out
$env:TH_SPIKE_PLAN = $Plan
$env:TH_SPIKE_SECONDS = $Seconds
foreach ($kv in ($Extra -split ";")) {
    if ($kv -match "^([^=]+)=(.*)$") { Set-Item -Path "env:$($Matches[1])" -Value $Matches[2] }
}
$p = Start-Process -FilePath "$Hfs\bin\$Exe" -WorkingDirectory $out -PassThru
"$($p.Id)" | Out-File -Encoding ascii (Join-Path $out "pid.txt")
Write-Output "started $Exe pid $($p.Id) -> $out"
