# File: scripts/verify/lifecycle.ps1
# Purpose: the hard check that stays on every pull request: the release app starts, shows its tray, opens and closes settings repeatedly, ends with only its own process, and leaves no orphan process when it is ended while settings is open. It asserts states and process counts, never memory or CPU numbers (those are tracked by bench). With -Gpui it checks cue-gpui, which has no settings window yet: it starts, shows its tray and is one process at idle; a second launch exits and opens the Search window in the first, closing that last window leaves the process resident, and it reopens, $Cycles times; `--quit` ends it with no process left.
# Contents: Test-Settings (repeated open and close, close and reopen at once), Test-Resident (-Gpui: second launch, close the last window, reopen), Stop-Gpui (-Gpui: the explicit quit), user data set aside (Enter-UserData), start, Test-Settings or Test-Resident, end, orphan check, verdict.
# Usage: pwsh scripts/verify/lifecycle.ps1 [-Exe path] [-Cycles 3] [-Gpui]   (build first: cue.ps1 release, or scripts/gpui.ps1 for -Gpui with -Exe target\release\cue-gpui.exe)
param(
  [string]$Exe = (Join-Path $PSScriptRoot "..\..\target\release\cue.exe"),
  [int]$Cycles = 3,
  [switch]$Gpui
)
$ErrorActionPreference = "Stop"
. (Join-Path $PSScriptRoot "..\lib\wait.ps1")
. (Join-Path $PSScriptRoot "..\lib\win32.ps1")
. (Join-Path $PSScriptRoot "..\lib\proc.ps1")
. (Join-Path $PSScriptRoot "..\lib\settings-window.ps1")
. (Join-Path $PSScriptRoot "..\lib\check.ps1")
. (Join-Path $PSScriptRoot "..\lib\userdata.ps1")
if (-not (Test-Path $Exe)) { throw "Build a release exe first (cue.ps1 release). Not found: $Exe" }

# Opens and closes settings $Cycles times back to one process, then closes and reopens it at once $Cycles times, leaving it open (its web view child processes are the orphan check's subject).
function Test-Settings {
  for ($i = 1; $i -le $Cycles; $i++) {
    $null = Open-Settings $p.Id $Exe $true
    Close-Settings $p.Id
    $null = Await "the web view processes to exit after cycle $i" { (Snapshot $p.Id $true).Procs -eq 1 } 60000
  }
  Check "settings opens and closes $Cycles times, back to one process" ((Snapshot $p.Id $true).Procs -eq 1)

  $Visible = { @([Win32]::WindowsOf([uint32[]]@(Tree $p.Id $true | ForEach-Object Id)) | Where-Object { $_ -like '* "Cue" visible=True' }) }
  $null = Open-Settings $p.Id $Exe $true
  for ($i = 1; $i -le $Cycles; $i++) {
    $old = SettingsWindow $p.Id
    Check "close and reopen at once ${i}: close posted" ([Win32]::PostMessage($old, 0x10, [IntPtr]::Zero, [IntPtr]::Zero))
    Start-Process $Exe | Out-Null
    $null = Await "the old settings window to close, or a different one to show, in round $i" { $h = SettingsWindow $p.Id; -not [Win32]::IsWindow($old) -or ($h -ne $old -and [Win32]::IsWindowVisible($h)) } 60000
    $null = Await "exactly one visible settings window again in round $i" { (& $Visible).Count -eq 1 } 120000
    $count = (& $Visible).Count
    Check "close and reopen at once ${i}: app alive, one window, one app process" ((-not $p.HasExited) -and $count -eq 1 -and @(Get-Process cue -ErrorAction SilentlyContinue).Count -eq 1)
  }
}

# Launches cue-gpui again $Cycles times while it runs: each second launch must exit and have the first open its Search window; closing that window (WM_CLOSE, as the system closes it) must leave the first resident with no window, ready to open again.
function Test-Resident {
  $title = "Cue Dictionary"
  for ($i = 1; $i -le $Cycles; $i++) {
    $second = Start-Process $Exe -PassThru
    $null = Await "the second launch $i to exit" { $second.HasExited } 15000
    $null = Await "the first to open its window after launch $i" { Visible $p.Id $null $title } 15000
    Check "second launch ${i}: exits, the first opens its window, one process" ((-not $p.HasExited) -and @(Get-Process cue-gpui -ErrorAction SilentlyContinue).Count -eq 1)
    $null = [Win32]::PostMessage((Win $p.Id $null $title), 0x10, [IntPtr]::Zero, [IntPtr]::Zero)
    $null = Await "the window to close in round $i" { (Win $p.Id $null $title) -eq [IntPtr]::Zero } 15000
    $null = Wait-Stable "the thread count to settle after close $i" { (Snapshot $p.Id $true).Threads } 0 30000
    Check "closing the last window ${i}: still running, one process, no window" ((-not $p.HasExited) -and (Snapshot $p.Id $true).Procs -eq 1 -and (Win $p.Id $null $title) -eq [IntPtr]::Zero)
  }
}

# Quits cue-gpui the explicit way, as the tray's Quit does: `--quit` asks the running one through its single-instance event. Checks that it exits by itself and that no cue-gpui process (the --quit launch included) is left, waiting for the list to empty: an exited process stays listed until Windows tears it down (Stop-Cue's invariant).
function Stop-Gpui {
  $asker = Start-Process $Exe -ArgumentList "--quit" -PassThru
  $null = Await "the --quit launch to exit" { $asker.HasExited } 15000
  $quit = $null -ne (WaitUntil { $p.HasExited } 15000)
  Check "--quit ends the running app by itself" $quit
  Check "no cue-gpui process is left" ($quit -and $null -ne (WaitUntil { -not (Get-Process cue-gpui -ErrorAction SilentlyContinue) } 10000))
}

$p = $null
$target = if ($Gpui) { "cue-gpui", $null } else { "cue", "Cue" }
if ($Gpui) { Stop-Cue }
Enter-UserData @target
try {
  New-Item -Force -ItemType Directory -Path $dir | Out-Null
  Set-Content -Path $settings -Value '{"onboarded":true}'
  $p = Start-Process $Exe -ArgumentList "--background" -PassThru
  $null = Await "the launched process to own the tray window" { [Win32]::OwnsWindow([uint32]$p.Id, "tray_icon_app") } 20000
  Check "tray window appears" $true
  $null = Wait-Stable "the thread count to stop changing after start" { (Snapshot $p.Id $true).Threads } 0 30000
  Check "idle app is one process" ((Snapshot $p.Id $true).Procs -eq 1)
  if ($Gpui) { Test-Resident } else { Test-Settings }
  $kids = @(Tree $p.Id $true | Where-Object { $_.Id -ne $p.Id } | ForEach-Object Id)
  if (-not $Gpui) { Check "settings open has web view child processes" ($kids.Count -gt 0) }
  if ($Gpui) { Stop-Gpui } else { Stop-Process -Id $p.Id -Force }
  $gone = (-not $kids) -or $null -ne (WaitUntil { -not (Get-Process -Id $kids -ErrorAction SilentlyContinue) } 15000)
  Check "no child process outlives the app" $gone
  if ($kids) { Get-Process -Id $kids -ErrorAction SilentlyContinue | Stop-Process -Force }
} catch {
  if ($p) { Dump-Failure "lifecycle failed: $($_.Exception.Message)" $p.Id }
  throw
} finally {
  Exit-UserData @target
}
Complete-Checks
