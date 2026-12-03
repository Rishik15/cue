# File: scripts/verify/gpui-memory.ps1
# Purpose: the memory measurement behind the GPUI port's memory decision (gpui-port ticket 03, spec gate 1). It reports and judges nothing. For each case a fresh cue-gpui is started headless and its idle private bytes taken as the baseline, then the dictionary window is opened over the helper window and closed $Cycles times, each cycle sampled once memory stops moving while open and again after close: "card" is the Card (no text field) over the selected word, "search" the Search window (the kit's text field) with nothing selected. Each sample has private and working-set MB, handles, threads and the private MB above the headless baseline; a Card sample also says whether the helper window kept the foreground (a Card must not take the keyboard). It prints one table and writes the rows to -Json. Skips when no dictionary Pack is installed. Your settings, notes and looked-up words are set aside and restored; the clipboard's text is put back, and a clipboard holding more than plain text is refused before anything changes.
# Contents: Sample, Measure-Cycles, Start-Gpui, the two cases, the table and the JSON.
# Needs cue-gpui's release exe (scripts\gpui.ps1) and an unlocked desktop. Usage: pwsh scripts/verify/gpui-memory.ps1 [-Exe target\release\cue-gpui.exe] [-Cycles 5] [-Json bench\latest-gpui-memory.json]
param(
  [string]$Exe = (Join-Path $PSScriptRoot "..\..\target\release\cue-gpui.exe"),
  [int]$Cycles = 5,
  [string]$Json = (Join-Path $PSScriptRoot "..\..\bench\latest-gpui-memory.json")
)
$ErrorActionPreference = "Stop"
. (Join-Path $PSScriptRoot "..\lib\require-unlocked.ps1")
. (Join-Path $PSScriptRoot "..\lib\wait.ps1")
. (Join-Path $PSScriptRoot "..\lib\win32.ps1")
. (Join-Path $PSScriptRoot "..\lib\keys.ps1")
. (Join-Path $PSScriptRoot "..\lib\proc.ps1")
. (Join-Path $PSScriptRoot "..\lib\settings-window.ps1")
. (Join-Path $PSScriptRoot "..\lib\userdata.ps1")
. (Join-Path $PSScriptRoot "..\lib\clipformats.ps1")
. (Join-Path $PSScriptRoot "..\lib\dictionary-host.ps1")
Add-Type -AssemblyName System.Windows.Forms
$null = [Win32]::SetProcessDPIAware()
$title = "Cue Dictionary"
$pack = Join-Path $env:LOCALAPPDATA "dev.cue.app\models\dictionary\dictionary-en\dictionary.db"
if (-not (Test-Path $pack)) { "SKIPPED: no dictionary Pack is installed ($pack not found); install the English Pack in Cue's settings and run this again."; exit 0 }
if (-not (Test-Path $Exe)) { throw "Build cue-gpui's release exe first (scripts\gpui.ps1). Not found: $Exe" }

# One sample of cue-gpui once its private memory stops moving. Inputs: the case, the cycle (0 for the headless baseline), the phase, the baseline private MB. Returns the row.
function Sample($case, $cycle, $phase, $base) {
  $null = Wait-Stable "private memory to stop moving ($case $cycle $phase)" { (Snapshot $app.Id).PrivateMB } 0.5 60000
  $s = Snapshot $app.Id
  [pscustomobject]@{
    case = $case; cycle = $cycle; phase = $phase; private_mb = $s.PrivateMB; above_headless_mb = [math]::Round($s.PrivateMB - $base, 2)
    working_set_mb = $s.WorkingSetMB; handles = (Get-Process -Id $app.Id).HandleCount; threads = $s.Threads; helper_in_front = $null
  }
}

# Opens and closes the case's window $Cycles times with the dictionary shortcut (Left Ctrl + Left Alt + D) and Escape, sampling while open and after close. Inputs: the case, the baseline private MB and the helper window's handle. Returns the rows.
function Measure-Cycles($case, $base, $helperWindow) {
  for ($i = 1; $i -le $Cycles; $i++) {
    Chord @($LCTRL, $LALT) 0x44 0x20
    $null = Await "the $case window to show in cycle $i" { Visible $app.Id $null $title } 10000
    $front = [Win32]::GetForegroundWindow() -eq $helperWindow
    if ($case -eq "search") { $null = Await "the Search window to take the keyboard in cycle $i" { [Win32]::GetForegroundWindow() -eq (Win $app.Id $null $title) } 5000 }
    $open = Sample $case $i "open" $base
    if ($case -eq "card") { $open.helper_in_front = $front }
    $open
    Tap 0x1B 0x01
    $null = Await "the $case window to close in cycle $i" { (Win $app.Id $null $title) -eq [IntPtr]::Zero } 5000
    Sample $case $i "closed" $base
  }
}

# Starts a fresh cue-gpui in the tray and waits until its keyboard hook is up. Sets $script:app.
function Start-Gpui {
  Stop-Cue "cue-gpui" $null
  Set-Content $settings '{"onboarded":true}'
  $mark = Get-LogMark
  $script:app = Start-Process $Exe -ArgumentList "--background" -PassThru
  $null = Await "the tray window to exist" { (Win $app.Id "tray_icon_app" $null) -ne [IntPtr]::Zero } 20000
  Wait-Hotkeys $mark
}

Assert-TextClipboard
$clipboard = [System.Windows.Forms.Clipboard]::GetText()
$app = $null
Stop-Cue
Enter-UserData "cue-gpui" $null
try {
  New-Item -ItemType Directory -Force $dir | Out-Null
  $rows = @()
  foreach ($case in "card", "search") {
    Start-Gpui
    $headless = Sample $case 0 "headless" 0
    $headless.above_headless_mb = 0
    $rows += $headless
    $helper = Start-Host
    try {
      $helperWindow = Win $helper.Id $null "Cue Dictionary Check Host"
      [System.Windows.Forms.Clipboard]::SetText("ORIGINAL CLIPBOARD")
      if ($case -eq "search") {
        Tap 0x27 0x4D $true
        $null = Await "the helper's selection to be gone" { (Win $helper.Id $null "Cue Dictionary Check Host Caret") -ne [IntPtr]::Zero } 5000
      }
      $rows += Measure-Cycles $case $headless.private_mb $helperWindow
    } finally { Stop-Process $helper -Force -ErrorAction SilentlyContinue }
  }
  $rows | Format-Table -AutoSize | Out-String -Width 200
  $commit = if ($env:CUE_BENCH_COMMIT) { $env:CUE_BENCH_COMMIT } elseif ($env:GITHUB_SHA) { $env:GITHUB_SHA } else { "local" }
  [ordered]@{ schema = 1; commit = $commit; os_build = [Environment]::OSVersion.Version.ToString(); cycles = $Cycles; rows = $rows } | ConvertTo-Json -Depth 4 | Set-Content $Json
  "rows written to $Json; nothing is judged here: the memory decision is the owner's."
} catch {
  if ($app) { Dump-Failure "gpui-memory failed: $($_.Exception.Message)" $app.Id }
  throw
} finally {
  try { Exit-UserData "cue-gpui" $null } finally {
    if ($clipboard) { [System.Windows.Forms.Clipboard]::SetText($clipboard) } else { [System.Windows.Forms.Clipboard]::Clear() }
  }
}
