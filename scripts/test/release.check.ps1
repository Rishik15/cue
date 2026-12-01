# File: scripts/test/release.check.ps1
# Purpose: self-check of scripts/lib/release.ps1 in a temp folder: a fresh exe and an exe older than a source file or a manifest; cue-gpui's sources take the GPUI crates and the theme, fonts and tray icon it embeds, and leave out the rest of the frontend.
# Contents: the temp repo, the cases, the verdict.
# Usage: & scripts/test/release.check.ps1   (cue.ps1 test runs it)
$ErrorActionPreference = "Stop"
. (Join-Path $PSScriptRoot "..\lib\check.ps1")
. (Join-Path $PSScriptRoot "..\lib\release.ps1")
$root = Join-Path ([IO.Path]::GetTempPath()) "cue-release-check-$PID"
try {
  $exe = Join-Path $root "target\release\cue.exe"
  $source = Join-Path $root "src-tauri\src\main.rs"
  $manifest = Join-Path $root "package.json"
  foreach ($f in $exe, $source, $manifest) { New-Item -ItemType File -Force $f | Out-Null }
  $old = (Get-Date).AddHours(-1)
  foreach ($f in $source, $manifest) { (Get-Item $f).LastWriteTime = $old }
  Check "a fresh exe is not stale" ((Get-StaleSource $root $exe) -eq "")
  (Get-Item $source).LastWriteTime = (Get-Date).AddMinutes(5)
  Check "a newer source file makes it stale" ((Get-StaleSource $root $exe) -eq (Get-Item $source).FullName)
  (Get-Item $source).LastWriteTime = $old
  (Get-Item $manifest).LastWriteTime = (Get-Date).AddMinutes(5)
  Check "a newer manifest makes it stale" ((Get-StaleSource $root $exe) -eq (Get-Item $manifest).FullName)
  Check "a frontend manifest does not make cue-gpui stale" ((Get-StaleSource $root $exe $GpuiSources) -eq "")
  $crate = Join-Path $root "crates\cue-app\src\main.rs"
  New-Item -ItemType File -Force $crate | Out-Null
  (Get-Item $crate).LastWriteTime = (Get-Date).AddMinutes(5)
  (Get-Item $manifest).LastWriteTime = $old
  Check "a newer GPUI crate file makes cue-gpui stale" ((Get-StaleSource $root $exe $GpuiSources) -eq (Get-Item $crate).FullName)
  Check "a GPUI crate file does not make Cue stale" ((Get-StaleSource $root $exe) -eq "")
  (Get-Item $crate).LastWriteTime = $old
  foreach ($embedded in "src\themes.json", "src-tauri\assets\fonts\Inter-Regular.ttf", "src-tauri\icons\tray.png") {
    $file = Join-Path $root $embedded
    New-Item -ItemType File -Force $file | Out-Null
    (Get-Item $file).LastWriteTime = (Get-Date).AddMinutes(5)
    Check "a newer embedded $embedded makes cue-gpui stale" ((Get-StaleSource $root $exe $GpuiSources) -eq (Get-Item $file).FullName)
    Check "a newer embedded $embedded makes Cue stale" ((Get-StaleSource $root $exe) -eq (Get-Item $file).FullName)
    (Get-Item $file).LastWriteTime = $old
  }
  $page = Join-Path $root "src\main.tsx"
  New-Item -ItemType File -Force $page | Out-Null
  (Get-Item $page).LastWriteTime = (Get-Date).AddMinutes(5)
  Check "a frontend source file does not make cue-gpui stale" ((Get-StaleSource $root $exe $GpuiSources) -eq "")
} finally {
  Remove-Item $root -Recurse -Force -ErrorAction SilentlyContinue
}
Complete-Checks
