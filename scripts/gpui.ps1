# File: scripts/gpui.ps1
# Purpose: build and start cue-gpui, the GPUI experiment (crates/cue-app with cue-ui and cue-features: Cue's dictionary Card and Search window in GPUI), on Windows. From WSL: scripts/wsl/winsync ps scripts/gpui.ps1 [mode]. It runs instead of Cue, so every mode that starts it stops Cue first (both would fight over the shortcut).
# Contents: Step; Stop-Both; the modes: run (default: stop Cue and cue-gpui, which holds its exe open, then release build and start cue-gpui in the tray), stop. Its rustfmt, clippy and tests run in scripts/cue.ps1 check and test (the whole workspace) and check-gpui and test-gpui (the GPUI crates alone, what .github/workflows/gpui.yml runs); lifecycle-gpui and bench-gpui check the exe this builds.
# Needs the Rust MSVC toolchain and Visual Studio's C++ tools with the Windows SDK (fxc.exe) and CMake, which lib/vsenv.ps1 puts on PATH; it installs nothing.
param([string]$Mode = "run")
$ErrorActionPreference = "Stop"
. (Join-Path $PSScriptRoot "lib/vsenv.ps1")
Set-Location (Join-Path $PSScriptRoot "..")
$exe = "target\release\cue-gpui.exe"

# Prints a step name, runs a script block and throws when its exit code is not 0. Inputs: description, script block.
function Step($what, [scriptblock]$cmd) {
  Write-Host "> $what" -ForegroundColor Cyan
  & $cmd
  if ($LASTEXITCODE -ne 0) { throw "$what failed (exit code $LASTEXITCODE)" }
}

# Ends every Cue and cue-gpui process and waits until none is listed.
function Stop-Both {
  cmd /c "taskkill /F /IM cue.exe >nul 2>&1 & taskkill /F /IM cue-gpui.exe >nul 2>&1"
  while (Get-Process cue, cue-gpui -ErrorAction SilentlyContinue) { Start-Sleep -Milliseconds 50 }
}

Import-VsEnv
foreach ($tool in "cl.exe", "fxc.exe", "cmake.exe") {
  if (-not (Get-Command $tool -ErrorAction SilentlyContinue)) { Write-Host "  missing on PATH after vcvars64: $tool" -ForegroundColor Yellow }
}
switch ($Mode) {
  "run" {
    Stop-Both
    Step "cargo build --release (cue-app)" { cargo build --release -p cue-app }
    $p = Start-Process (Resolve-Path $exe) -PassThru
    Write-Host "cue-gpui started (pid $($p.Id)); it sits in the tray. Its log is $env:APPDATA\dev.cue.app\cue.log."
  }
  "stop" { Stop-Both }
  default { throw "Unknown mode '$Mode'. Modes: run, stop." }
}
