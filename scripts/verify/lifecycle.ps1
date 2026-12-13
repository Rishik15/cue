# File: scripts/verify/lifecycle.ps1
# Purpose: the hard check that stays on every pull request: the release app starts, shows its tray, opens and closes settings repeatedly, ends with only its own process, and leaves no orphan process when it is ended while settings is open. It asserts states and process counts, never memory or CPU numbers (those are tracked by bench). With -Gpui it checks cue-gpui, which has no settings window yet: it starts, shows its tray and is two processes at idle, the app and its warm window process, with no window; a second launch exits and has the first open the Settings window in that process, a launch while it is open raises the same one, and closing it keeps the same process, $Cycles times; the Kit window (`--open-kit`) does the same and is asked for five times at once; a killed window process is started again by itself and the next window opens; one that cannot start is tried a bounded number of times and harms nothing; it goes with the app when that is killed or quits; `--quit` ends both with no process left.
# Contents: Test-Settings (repeated open and close, close and reopen at once), Start-App, then for -Gpui: Test-Resident (second launch opens Settings, a launch while open raises it, close, reopen), Open-Kit, Wait-Kit, Close-Window (the same process stays), Restart-Window (kill it), Test-Windows, Test-FailedStart, Test-ParentDeath (what can happen to the window process), Stop-Gpui (the explicit quit); user data set aside (Enter-UserData), start, Test-Settings or the -Gpui tests, end, orphan check, verdict.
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

# Launches cue-gpui again $Cycles times while it runs: each second launch must exit and have the first open its Settings window ("Cue") in the window process, as Tauri's second launch does; a launch while it is open must raise that same window, never a second one; closing it (WM_CLOSE, as the system closes it) must leave both processes as they were, ready to open again.
function Test-Resident {
  for ($i = 1; $i -le $Cycles; $i++) {
    $second = Start-Process $Exe -PassThru
    $null = Await "the second launch $i to exit" { $second.HasExited } 15000
    $null = Await "the first to open its Settings window after launch $i" { Visible $child.Id $null "Cue" } 15000
    $open = Win $child.Id $null "Cue"
    Check "second launch ${i}: exits, Settings is in the window process" ((-not $p.HasExited) -and $open -ne [IntPtr]::Zero -and -not (DictionaryVisible) -and @(Get-Process cue-gpui -ErrorAction SilentlyContinue).Count -eq 2)
    $third = Start-Process $Exe -PassThru
    $null = Await "the launch $i while Settings is open to exit" { $third.HasExited } 15000
    Start-Sleep -Milliseconds 1000
    Check "launch ${i} while Settings is open: the same one window, no second" ((Win $child.Id $null "Cue") -eq $open -and [Win32]::IsWindowVisible($open) -and @(Get-Process cue-gpui -ErrorAction SilentlyContinue).Count -eq 2)
    Close-Window "Cue" "closing the Settings window $i"
  }
}

# Waits until the Kit window shows in the window process. Input: the step, for the timeout's message.
function Wait-Kit($step) {
  $null = Await "the Kit window to show ($step)" { Visible $child.Id $null "Cue Kit - rest" } 20000
}

# Asks the running app to open the Kit window and waits until it shows. Input: the step.
function Open-Kit($step) {
  $asker = Start-Process $Exe -ArgumentList "--open-kit" -PassThru
  $null = Await "the --open-kit launch to exit ($step)" { $asker.HasExited } 15000
  Wait-Kit $step
}

# Closes the window of that title by WM_CLOSE and checks that it is gone while the app and the same window process stay, past the 2 s a window may take to close. Inputs: the title and the check's name.
function Close-Window($title, $name) {
  $null = [Win32]::PostMessage((Win $child.Id $null $title), 0x10, [IntPtr]::Zero, [IntPtr]::Zero)
  $null = Await "the window to go ($name)" { (Win $child.Id $null $title) -eq [IntPtr]::Zero } 15000
  Start-Sleep -Milliseconds 2500
  $now = @(WindowProcess $p.Id)
  Check "${name}: the app and the same window process stay" ((-not $p.HasExited) -and $now.Count -eq 1 -and $now[0].Id -eq $child.Id)
}

# Kills the window process, as a crash ends it, and waits until the app has started another, which becomes $child. Input: the check's name.
function Restart-Window($name) {
  $mark = Get-LogMark; $old = $child.Id
  Stop-Process -Id $old -Force
  $script:child = Wait-WindowProcess $p.Id $mark
  Check "${name}: the app stays and starts another window process" ((-not $p.HasExited) -and $child.Id -ne $old -and @(Get-Process cue-gpui -ErrorAction SilentlyContinue).Count -eq 2)
}

# The warm window process: a window opens in it and closes by its own close button; killed with a window up and with none, it is started again and the next window opens; five requests at once (which may count as one: the event that carries them resets itself) give one window in the same process. A window process started by hand opens nothing.
function Test-Windows {
  Open-Kit "first open"
  Close-Window "Cue Kit - rest" "closing the Kit window"
  Open-Kit "before the kill"
  Restart-Window "killed with a window up"
  Open-Kit "after the kill"
  Close-Window "Cue Kit - rest" "closing the window after a restart"
  Restart-Window "killed with no window up"
  $askers = @(1..5 | ForEach-Object { Start-Process $Exe -ArgumentList "--open-kit" -PassThru })
  $null = Await "five --open-kit launches at once to exit" { @($askers | Where-Object { -not $_.HasExited }).Count -eq 0 } 15000
  Start-Sleep -Milliseconds 2500
  Wait-Kit "five open requests at once"
  Check "five open requests at once (may coalesce): one window, the same process, no hang" ((WindowProcess $p.Id).Id -eq $child.Id -and @(Get-Process cue-gpui -ErrorAction SilentlyContinue).Count -eq 2)
  Close-Window "Cue Kit - rest" "closing the window after five requests"
  $lone = Start-Process $Exe -ArgumentList "--window" -PassThru
  $null = Await "a window process started by hand to exit" { $lone.HasExited } 15000
  Check "a window process started by hand exits, the app stays" ((-not $p.HasExited) -and (WindowProcess $p.Id).Id -eq $child.Id)
}

# Returns how many times the log since a mark says the window process failed. Input: the mark.
function Failures($mark) { [regex]::Matches((Read-LogSince $mark), (Get-LogPattern "gpui_surface_failed")).Count }

# A window process that cannot start, for real: while the app runs, its exe is moved aside and the window process killed, so each new start fails; then the exe is also replaced by a program that ends at once, so it never connects, and a window asked for. The app must stay with no window process and stop trying: the kill and two more starts, then one start for the request (made once the 10 s between two such starts are over). The exe is put back and, after those 10 s again, the next open works.
function Test-FailedStart {
  $away = Join-Path (Split-Path $Exe) "cue-gpui-away.exe"
  foreach ($case in "a missing exe", "an exe that ends at once") {
    $first = $case -eq "a missing exe"
    if (-not $first) { Start-Sleep -Seconds 11 }
    $mark = Get-LogMark
    Move-Item -LiteralPath $Exe -Destination $away
    try {
      if ($first) { Stop-Process -Id $child.Id -Force } else {
        Copy-Item -LiteralPath (Join-Path $env:SystemRoot "System32\whoami.exe") -Destination $Exe
        $asker = Start-Process $away -ArgumentList "--open-kit" -PassThru
        $null = Await "the --open-kit launch to exit ($case)" { $asker.HasExited } 15000
      }
      $want = if ($first) { 3 } else { 1 }
      $null = Await "the failed starts to be logged ($case)" { (Failures $mark) -ge $want } 20000
      Start-Sleep -Seconds 2
      Check "${case}: logged, no endless restarts, the app stays alone" ((-not $p.HasExited) -and (Failures $mark) -eq $want -and @(WindowProcess $p.Id).Count -eq 0)
    } finally {
      $null = Await "the stand-in exe to be removed" { Remove-Item -LiteralPath $Exe -Force -ErrorAction SilentlyContinue; -not (Test-Path -LiteralPath $Exe) } 10000
      Move-Item -LiteralPath $away -Destination $Exe
    }
  }
  Start-Sleep -Seconds 11
  $mark = Get-LogMark
  $asker = Start-Process $Exe -ArgumentList "--open-kit" -PassThru
  $null = Await "the --open-kit launch to exit (after the failed starts)" { $asker.HasExited } 15000
  $script:child = Wait-WindowProcess $p.Id $mark
  Wait-Kit "after the failed starts"
  Check "a window opens again after failed starts" $true
}

# Kills the app while its window is open: the window process must go with it. Then starts the app again.
function Test-ParentDeath {
  Wait-Kit "before the app is killed"
  Stop-Process -Id $p.Id -Force
  Check "killing the app ends its window process" ($null -ne (WaitUntil { -not (Get-Process -Id $child.Id -ErrorAction SilentlyContinue) } 15000))
  $null = Await "the killed app to be gone" { -not (Get-Process cue-gpui -ErrorAction SilentlyContinue) } 15000
  Start-App
}

# Quits cue-gpui the explicit way, as the tray's Quit does: `--quit` asks the running one through its single-instance event. Checks that it exits by itself and that no cue-gpui process (the --quit launch included) is left, waiting for the list to empty: an exited process stays listed until Windows tears it down (Stop-Cue's invariant).
function Stop-Gpui {
  $asker = Start-Process $Exe -ArgumentList "--quit" -PassThru
  $null = Await "the --quit launch to exit" { $asker.HasExited } 15000
  $quit = $null -ne (WaitUntil { $p.HasExited } 15000)
  Check "--quit ends the running app by itself" $quit
  Check "no cue-gpui process is left" ($quit -and $null -ne (WaitUntil { -not (Get-Process cue-gpui -ErrorAction SilentlyContinue) } 10000))
}

# Starts the app as at login and waits until its tray window exists, cue-gpui's window process is ready and its threads settle; sets $p, and $child to that process.
function Start-App {
  $mark = Get-LogMark
  $script:p = Start-Process $Exe -ArgumentList "--background" -PassThru
  $null = Await "the launched process to own the tray window" { [Win32]::OwnsWindow([uint32]$p.Id, "tray_icon_app") } 20000
  if ($Gpui) { $script:child = Wait-WindowProcess $p.Id $mark }
  $null = Wait-Stable "the thread count to stop changing after start" { (Snapshot $p.Id $true).Threads } 0 30000
}

$p = $null; $child = $null
$target = if ($Gpui) { "cue-gpui", $null } else { "cue", "Cue" }
if ($Gpui) { Stop-Cue }
Enter-UserData @target
try {
  New-Item -Force -ItemType Directory -Path $dir | Out-Null
  Set-Content -Path $settings -Value '{"onboarded":true}'
  Start-App
  Check "tray window appears" $true
  $atIdle = if ($Gpui) { 2 } else { 1 }
  Check "idle app is $atIdle process(es)" ((Snapshot $p.Id $true).Procs -eq $atIdle)
  if ($Gpui) {
    Check "the window process has no window at idle" (-not (DictionaryVisible) -and -not (Visible $child.Id $null "Cue") -and -not (Visible $child.Id $null "Cue Kit - rest"))
    Test-Resident
    Test-Windows
    Test-FailedStart
    Test-ParentDeath
    Open-Kit "before the quit"
  } else { Test-Settings }
  $kids = @(Tree $p.Id $true | Where-Object { $_.Id -ne $p.Id } | ForEach-Object Id)
  Check $(if ($Gpui) { "the window process shows a window at the quit" } else { "settings open has web view child processes" }) $(if ($Gpui) { $kids.Count -eq 1 } else { $kids.Count -gt 0 })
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
