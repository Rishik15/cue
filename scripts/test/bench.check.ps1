# File: scripts/test/bench.check.ps1
# Purpose: self-check of scripts/verify/bench.ps1's argument guard: -Gpui with -Expansions fails with a clear message before it stops a process or moves user data (run in a child PowerShell over a throwaway APPDATA and TEMP).
# Contents: the throwaway folders, the case, the verdict.
# Usage: & scripts/test/bench.check.ps1   (cue.ps1 test runs it; it never touches a real Cue or the user's folders)
$ErrorActionPreference = "Stop"
. (Join-Path $PSScriptRoot "..\lib\check.ps1")
$saved = @{ APPDATA = $env:APPDATA; TEMP = $env:TEMP }
$root = Join-Path ([IO.Path]::GetTempPath()) ("cue-bench-check-" + [guid]::NewGuid())
try {
  $data = Join-Path $root "appdata\dev.cue.app"
  New-Item -ItemType Directory -Path $data, (Join-Path $root "temp") | Out-Null
  $user = Join-Path $data "settings.json"; Set-Content -LiteralPath $user "user settings"
  $env:APPDATA = Join-Path $root "appdata"; $env:TEMP = Join-Path $root "temp"
  $bench = Join-Path $PSScriptRoot "..\verify\bench.ps1"
  $ErrorActionPreference = "Continue"
  $out = & (Join-Path $PSHOME "powershell.exe") -NoProfile -ExecutionPolicy Bypass -File $bench -Gpui -Expansions 1 -Exe (Join-Path $PSHOME "powershell.exe") -Json (Join-Path $root "out.json") 2>&1 | Out-String
  $ErrorActionPreference = "Stop"
  $code = $LASTEXITCODE; $global:LASTEXITCODE = 0
  Check "-Gpui with -Expansions fails" ($code -ne 0)
  Check "-Gpui with -Expansions names the conflict" ($out -match "-Gpui cannot take -Expansions")
  Check "-Gpui with -Expansions leaves the user data in place" (((Get-Content -LiteralPath $user -Raw).Trim() -eq "user settings") -and -not (Test-Path (Join-Path $env:TEMP "cue-userdata-backup")))
} finally {
  $env:APPDATA = $saved.APPDATA; $env:TEMP = $saved.TEMP
  Remove-Item -LiteralPath $root -Recurse -Force -ErrorAction SilentlyContinue
}
Complete-Checks
