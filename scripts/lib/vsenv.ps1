# File: scripts/lib/vsenv.ps1
# Purpose: the Visual Studio C++ build environment for a script that builds Rust on Windows (scripts/cue.ps1, scripts/gpui.ps1): where Visual Studio is, and its vcvars64 variables (MSVC, the Windows SDK with fxc.exe, and Visual Studio's CMake on PATH).
# Contents: Get-VsRoot, Import-VsEnv.

# Returns the Visual Studio install folder that has the C++ tools, or nothing.
function Get-VsRoot {
  $pf = ${env:ProgramFiles(x86)}
  if (-not $pf) { return }
  $vswhere = Join-Path $pf "Microsoft Visual Studio\Installer\vswhere.exe"
  if (Test-Path $vswhere) { & $vswhere -products * -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath | Select-Object -First 1 }
}

# Loads the Visual Studio build environment variables into this session unless they are already set.
function Import-VsEnv {
  if ($env:VSCMD_VER) { return }
  $root = Get-VsRoot
  $vcvars = if ($root) { Join-Path $root "VC\Auxiliary\Build\vcvars64.bat" }
  if (-not $vcvars -or -not (Test-Path $vcvars)) { return }
  cmd /c "`"$vcvars`" >nul && set" | ForEach-Object { if ($_ -match "^([^=]+)=(.*)$") { Set-Item "env:$($Matches[1])" $Matches[2] } }
}
