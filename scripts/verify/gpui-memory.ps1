# File: scripts/verify/gpui-memory.ps1
# Purpose: what cue-gpui's window process costs in memory and whether it leaks (the GPUI port's memory decision, gpui-port tickets 03 and 13b). It reports and judges nothing. For each kind of window a fresh cue-gpui is started and its window process measured once it is ready and quiet, before it ever showed a window; then the window is opened over the helper window and closed $Cycles times in that one process: "card" is the Card (no text field) over the selected word, "search" the Search window (the kit's text field) with nothing selected, "kit" the dev Kit window (`--open-kit`). Each cycle is sampled while open, once memory stops moving, and again after the close, once more than 6 s have passed (what GPUI, Direct3D and the heap give back late is then back) and memory stops moving. A sample is the window process alone: private bytes (PrivateUsage), working set, handles and threads, with the private bytes of the resident app beside it. The summary gives, for each kind, the first window's lasting cost and the least-squares slope of the settled private bytes, handles and threads over the cycles after the first $Warm (caches fill in those): a slope that stays above zero is a leak. A window process that is replaced on the way fails the run, as its numbers would start again. Card and Search are skipped when no dictionary Pack is installed. Your settings, notes and looked-up words are set aside and restored; the clipboard's text is put back, and a clipboard holding more than plain text is refused before anything changes.
# Contents: Sample, Slope, Show-Case, Hide-Case, Measure-Cycles, Summarize, Start-Gpui, Measure-Case, the run, the tables and the JSON.
# Needs cue-gpui's release exe (scripts\gpui.ps1) and an unlocked desktop; about 15 minutes. Usage: pwsh scripts/verify/gpui-memory.ps1 [-Exe target\release\cue-gpui.exe] [-Cycles 24] [-Kinds card,search,kit] [-Json bench\latest-gpui-memory.json]
param(
  [string]$Exe = (Join-Path $PSScriptRoot "..\..\target\release\cue-gpui.exe"),
  [ValidateRange(6, 1000)][int]$Cycles = 24,
  [string]$Kinds = "card,search,kit",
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
$pack = Join-Path $env:LOCALAPPDATA "dev.cue.app\models\dictionary\dictionary-en\dictionary.db"
$wanted = @($Kinds -split "," | ForEach-Object { $_.Trim() } | Where-Object { $_ })
if (@($wanted | Where-Object { $_ -notin "card", "search", "kit" }).Count -or -not $wanted.Count) { throw "-Kinds takes card, search and kit, not: $Kinds" }
if (-not (Test-Path $pack)) {
  "SKIPPED: card and search, no dictionary Pack is installed ($pack not found); install the English Pack in Cue's settings and run this again."
  $wanted = @($wanted | Where-Object { $_ -eq "kit" })
  if (-not $wanted.Count) { exit 0 }
}
if (-not (Test-Path $Exe)) { throw "Build cue-gpui's release exe first (scripts\gpui.ps1). Not found: $Exe" }

# The cycles left out of the slope, in which caches fill.
$Warm = 3

# One sample of the window process once its private memory stops moving; throws when it is no longer the process the case began with. Inputs: the case, the cycle (0 before the first window) and the phase. Returns the row.
function Sample($case, $cycle, $phase) {
  $null = Wait-Stable "private memory to stop moving ($case $cycle $phase)" { (Get-Process -Id $child.Id -ErrorAction Stop).PrivateMemorySize64 / 1MB } 0.1 60000
  $now = @(WindowProcess $app.Id)
  if ($now.Count -ne 1 -or $now[0].Id -ne $child.Id) { throw "the window process was replaced in $case cycle $cycle" }
  $s = $now[0]
  [pscustomobject]@{
    case = $case; cycle = $cycle; phase = $phase; private_bytes = $s.PrivateMemorySize64; private_mb = [math]::Round($s.PrivateMemorySize64 / 1MB, 2)
    working_set_mb = [math]::Round($s.WorkingSet64 / 1MB, 2); handles = $s.HandleCount; threads = $s.Threads.Count
    app_private_mb = [math]::Round((Get-Process -Id $app.Id).PrivateMemorySize64 / 1MB, 2); helper_in_front = $null
  }
}

# Returns the least-squares slope of rows over their cycle. Inputs: the rows (two at least) and the column.
function Slope($rows, $column) {
  $n = $rows.Count
  $x = ($rows.cycle | Measure-Object -Average).Average; $y = ($rows.$column | Measure-Object -Average).Average
  $up = 0.0; $over = 0.0
  foreach ($row in $rows) { $up += ($row.cycle - $x) * ($row.$column - $y); $over += [math]::Pow($row.cycle - $x, 2) }
  if ($n -lt 2 -or $over -eq 0) { throw "a slope needs two cycles" }
  [math]::Round($up / $over, 3)
}

# Returns the Kit window, or zero.
function KitWindow { Win $child.Id $null "Cue Kit - rest" }

# Opens the case's window and waits until it shows, the Search window also until it has the keyboard. Inputs: the case and the cycle.
function Show-Case($case, $i) {
  if ($case -eq "kit") {
    Start-Process $Exe -ArgumentList "--open-kit" | Out-Null
    $null = Await "the Kit window to show in cycle $i" { $h = KitWindow; $h -ne [IntPtr]::Zero -and [Win32]::IsWindowVisible($h) } 10000
    return
  }
  Chord @($LCTRL, $LALT) 0x44 0x20
  $null = Await "the $case window to show in cycle $i" { DictionaryVisible } 10000
  if ($case -eq "search") { $null = Await "the Search window to take the keyboard in cycle $i" { [Win32]::GetForegroundWindow() -eq (DictionaryWindow) } 5000 }
}

# Closes the case's window, the Kit by its close button and the others with Escape, and waits until it is destroyed. Inputs: the case and the cycle.
function Hide-Case($case, $i) {
  if ($case -eq "kit") { $null = [Win32]::PostMessage((KitWindow), 0x10, [IntPtr]::Zero, [IntPtr]::Zero) } else { Tap 0x1B 0x01 }
  $null = Await "the $case window to close in cycle $i" { $(if ($case -eq "kit") { KitWindow } else { DictionaryWindow }) -eq [IntPtr]::Zero } 5000
}

# Opens and closes the case's window $Cycles times, sampling while open and more than 6 s after each close. Inputs: the case and the helper window's handle. Returns the rows.
function Measure-Cycles($case, $helperWindow) {
  for ($i = 1; $i -le $Cycles; $i++) {
    Show-Case $case $i
    $front = [Win32]::GetForegroundWindow() -eq $helperWindow
    $open = Sample $case $i "open"
    if ($case -eq "card") { $open.helper_in_front = $front }
    $open
    Hide-Case $case $i
    Start-Sleep -Milliseconds 6500
    Sample $case $i "closed"
  }
}

# The summary of one case. Inputs: the case and all rows. Returns one row.
function Summarize($case, $rows) {
  $of = @($rows | Where-Object case -eq $case)
  $cold = $of | Where-Object cycle -eq 0
  $open = @($of | Where-Object phase -eq "open")
  $closed = @($of | Where-Object phase -eq "closed")
  $settled = @($closed | Where-Object cycle -gt $Warm)
  [pscustomobject]@{
    case = $case; cycles = $closed.Count; before_first_mb = $cold.private_mb
    open_median_mb = (Percentile $open.private_mb 50); closed_first_mb = $closed[0].private_mb; closed_last_mb = $closed[-1].private_mb
    slope_kb_per_cycle = [math]::Round((Slope $settled "private_bytes") / 1KB, 2); slope_handles = (Slope $settled "handles"); slope_threads = (Slope $settled "threads")
  }
}

# Starts a fresh cue-gpui in the tray and waits until its keyboard hook is up and its window process ready. Sets $script:app and $script:child.
function Start-Gpui {
  Stop-Cue "cue-gpui" $null
  Set-Content $settings '{"onboarded":true}'
  $mark = Get-LogMark
  $script:app = Start-Process $Exe -ArgumentList "--background" -PassThru
  $null = Await "the tray window to exist" { (Win $app.Id "tray_icon_app" $null) -ne [IntPtr]::Zero } 20000
  Wait-Hotkeys $mark
  $script:child = Wait-WindowProcess $app.Id $mark
}

# Measures one case in a fresh cue-gpui over a fresh helper window. Input: the case. Returns its rows.
function Measure-Case($case) {
  Start-Gpui
  Start-Sleep -Milliseconds 6500
  Sample $case 0 "before"
  $helper = Start-Host
  try {
    $helperWindow = Win $helper.Id $null "Cue Dictionary Check Host"
    [System.Windows.Forms.Clipboard]::SetText("ORIGINAL CLIPBOARD")
    if ($case -eq "search") {
      Tap 0x27 0x4D $true
      $null = Await "the helper's selection to be gone" { (Win $helper.Id $null "Cue Dictionary Check Host Caret") -ne [IntPtr]::Zero } 5000
    }
    Measure-Cycles $case $helperWindow
  } finally { Stop-Process $helper -Force -ErrorAction SilentlyContinue }
}

Assert-TextClipboard
$clipboard = [System.Windows.Forms.Clipboard]::GetText()
$app = $null; $child = $null
Stop-Cue
Enter-UserData "cue-gpui" $null
try {
  New-Item -ItemType Directory -Force $dir | Out-Null
  $rows = @(foreach ($case in $wanted) { Measure-Case $case })
  $rows | Select-Object * -ExcludeProperty private_bytes | Format-Table -AutoSize | Out-String -Width 200
  $summary = @(foreach ($case in $wanted) { Summarize $case $rows })
  "the window process, settled after each close (slope over the cycles after the first ${Warm}):"
  $summary | Format-Table -AutoSize | Out-String -Width 200
  $commit = if ($env:CUE_BENCH_COMMIT) { $env:CUE_BENCH_COMMIT } elseif ($env:GITHUB_SHA) { $env:GITHUB_SHA } else { "local" }
  [ordered]@{ schema = 2; commit = $commit; os_build = [Environment]::OSVersion.Version.ToString(); cycles = $Cycles; warm_cycles = $Warm; summary = $summary; rows = $rows } | ConvertTo-Json -Depth 4 | Set-Content $Json
  "rows written to $Json; nothing is judged here: the memory decision is the owner's."
} catch {
  if ($app) { Dump-Failure "gpui-memory failed: $($_.Exception.Message)" $app.Id }
  throw
} finally {
  try { Exit-UserData "cue-gpui" $null } finally {
    if ($clipboard) { [System.Windows.Forms.Clipboard]::SetText($clipboard) } else { [System.Windows.Forms.Clipboard]::Clear() }
  }
}
