# File: scripts/gpui.ps1
# Purpose: build, check and start cue-gpui, the GPUI experiment (src-gpui: Cue's dictionary Card and Search window in GPUI), on Windows. From WSL: scripts/wsl/winsync ps scripts/gpui.ps1 [mode]. It runs instead of Cue, so every mode that starts it stops Cue first (both would fight over the shortcut).
# Contents: Step; Stop-Both; the modes: run (default: stop Cue and cue-gpui, which holds its exe open, then release build and start cue-gpui in the tray), check (rustfmt, clippy -D warnings, tests), stop.
# Needs the Rust MSVC toolchain and Visual Studio's C++ tools with the Windows SDK (fxc.exe) and CMake, which lib/vsenv.ps1 puts on PATH; it installs nothing.
param([string]$Mode = "run")
$ErrorActionPreference = "Stop"
. (Join-Path $PSScriptRoot "lib/vsenv.ps1")
Set-Location (Join-Path $PSScriptRoot "..\src-gpui")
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
    Step "cargo build --release (src-gpui)" { cargo build --release }
    $p = Start-Process (Resolve-Path $exe) -PassThru
    Write-Host "cue-gpui started (pid $($p.Id)); it sits in the tray. Its log is $env:APPDATA\dev.cue.app\cue.log."
  }
  "check" {
    Step "cargo fmt --check (src-gpui)" { cargo fmt --check }
    Step "cargo clippy (src-gpui)" { cargo clippy --all-targets -- -D warnings }
    Step "cargo test (src-gpui)" { cargo test }
  }
  "stop" { Stop-Both }
  default { throw "Unknown mode '$Mode'. Modes: run, check, stop." }
}
