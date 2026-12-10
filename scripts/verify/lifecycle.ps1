# File: scripts/verify/lifecycle.ps1
# Purpose: the hard check that stays on every pull request: the release app starts, shows its tray, opens and closes settings repeatedly, ends with only its own process, and leaves no orphan process when it is ended while settings is open. It asserts states and process counts, never memory or CPU numbers (those are tracked by bench). With -Gpui it checks cue-gpui, which has no settings window yet: it starts, shows its tray and is one process at idle; a second launch exits and opens the Search window in the first, closing that last window leaves the process resident, and it reopens, $Cycles times; a window in its own process (the Kit, `--open-kit`) opens, closes, is killed, fails to start and is asked for five times at once without harm to the resident one, and goes with it when it is killed or quits; `--quit` ends it with no process left.
# Contents: Test-Settings (repeated open and close, close and reopen at once), Test-Resident (-Gpui: second launch, close the last window, reopen), Get-Surface, Open-Surface, Wait-Surface, Wait-NoSurface (-Gpui: the window processes), Test-Surfaces, Test-FailedStart, Test-ParentDeath (-Gpui: what can happen to them), Stop-Gpui (-Gpui: the explicit quit), Start-App, user data set aside (Enter-UserData), start, Test-Settings or Test-Resident, end, orphan check, verdict.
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

# Returns the resident app's window processes (its children).
function Get-Surface { Tree $p.Id $true | Where-Object { $_.Id -ne $p.Id } }

# Waits until exactly one window process runs and shows the Kit window. Input: the step, for the timeout's message. Returns the process.
function Wait-Surface($step) {
  $null = Await "one window process to show the Kit ($step)" {
    $up = @(Get-Surface)
    $up.Count -eq 1 -and @([Win32]::Titles([uint32]$up[0].Id) | Where-Object { $_ -like "Cue Kit*" }).Count -gt 0
  } 20000
  @(Get-Surface)[0]
}

# Asks the resident app to open the Kit window in its own process and waits until it shows. Inputs: the step. Returns the window's process.
function Open-Surface($step) {
  $asker = Start-Process $Exe -ArgumentList "--open-kit" -PassThru
  $null = Await "the --open-kit launch to exit ($step)" { $asker.HasExited } 15000
  Wait-Surface $step
}

# Waits until no window process is left, then checks that the resident app still runs. Input: the check's name.
function Wait-NoSurface($name) {
  $null = Await "no window process to be left ($name)" { @(Get-Surface).Count -eq 0 } 15000
  Check $name (-not $p.HasExited)
}

# A window in its own process: opened and closed by its own close button (WM_CLOSE), killed, and asked for five times at once; after each the resident app runs and the next open works. Requests that come together may count as one (the event that carries them resets itself), so five of them promise one window, no orphan and no hang, not five opens. A window process started by hand opens nothing.
function Test-Surfaces {
  $child = Open-Surface "first open"
  Check "a window opens in its own process" ((Snapshot $p.Id $true).Procs -eq 2)
  $null = [Win32]::PostMessage((Win $child.Id $null "Cue Kit - rest"), 0x10, [IntPtr]::Zero, [IntPtr]::Zero)
  Wait-NoSurface "closing the window ends its process, the app stays"
  $child = Open-Surface "before the kill"
  Stop-Process -Id $child.Id -Force
  Wait-NoSurface "killing the window's process leaves the app running"
  $askers = @(1..5 | ForEach-Object { Start-Process $Exe -ArgumentList "--open-kit" -PassThru })
  $null = Await "five --open-kit launches at once to exit" { @($askers | Where-Object { -not $_.HasExited }).Count -eq 0 } 15000
  $null = Wait-Surface "five open requests at once"
  $null = Wait-Stable "the process count to settle after five open requests at once" { (Snapshot $p.Id $true).Procs } 0 30000
  Check "five open requests at once (may coalesce): one window, no orphan, no hang" ((Snapshot $p.Id $true).Procs -eq 2 -and @(Get-Process cue-gpui -ErrorAction SilentlyContinue).Count -eq 2)
  Stop-Process -Id (Wait-Surface "after five open requests at once").Id -Force
  Wait-NoSurface "the last window's process is gone"
  $lone = Start-Process $Exe -ArgumentList "--window", "kit" -PassThru
  $null = Await "a window process started by hand to exit" { $lone.HasExited } 15000
  Check "a window process started by hand exits, the app stays" ((-not $p.HasExited) -and (Snapshot $p.Id $true).Procs -eq 1)
}

# A window process that cannot start, for real: while the app runs, its exe is moved aside (so the start fails), then also replaced by a program that ends at once (so it never connects). Each failure must reach the log and leave the app running with no window process; the exe is put back and the next open works.
function Test-FailedStart {
  $away = Join-Path (Split-Path $Exe) "cue-gpui-away.exe"
  foreach ($case in "a missing exe", "an exe that ends at once") {
    $mark = Get-LogMark
    Move-Item -LiteralPath $Exe -Destination $away
    try {
      if ($case -ne "a missing exe") { Copy-Item -LiteralPath (Join-Path $env:SystemRoot "System32\whoami.exe") -Destination $Exe }
      $asker = Start-Process $away -ArgumentList "--open-kit" -PassThru
      $null = Await "the --open-kit launch to exit ($case)" { $asker.HasExited } 15000
      $null = Await "the failed start to be logged ($case)" { Test-LogLine $mark "gpui_surface_failed" } 20000
      Wait-NoSurface "${case}: logged, the app stays"
    } finally {
      $null = Await "the stand-in exe to be removed" { Remove-Item -LiteralPath $Exe -Force -ErrorAction SilentlyContinue; -not (Test-Path -LiteralPath $Exe) } 10000
      Move-Item -LiteralPath $away -Destination $Exe
    }
  }
  $child = Open-Surface "after the failed starts"
  Check "a window opens again after failed starts" ($null -ne $child)
}

# Kills the app while its window is open: the window's process must go with it. Then starts the app again.
function Test-ParentDeath {
  $child = Wait-Surface "before the app is killed"
  Stop-Process -Id $p.Id -Force
  Check "killing the app ends its window's process" ($null -ne (WaitUntil { -not (Get-Process -Id $child.Id -ErrorAction SilentlyContinue) } 15000))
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

# Starts the app as at login and waits until its tray window exists and its threads settle; sets $p.
function Start-App {
  $script:p = Start-Process $Exe -ArgumentList "--background" -PassThru
  $null = Await "the launched process to own the tray window" { [Win32]::OwnsWindow([uint32]$p.Id, "tray_icon_app") } 20000
  $null = Wait-Stable "the thread count to stop changing after start" { (Snapshot $p.Id $true).Threads } 0 30000
}

$p = $null
$target = if ($Gpui) { "cue-gpui", $null } else { "cue", "Cue" }
if ($Gpui) { Stop-Cue }
Enter-UserData @target
try {
  New-Item -Force -ItemType Directory -Path $dir | Out-Null
  Set-Content -Path $settings -Value '{"onboarded":true}'
  Start-App
  Check "tray window appears" $true
  Check "idle app is one process" ((Snapshot $p.Id $true).Procs -eq 1)
  if ($Gpui) {
    Test-Resident
    Test-Surfaces
    Test-FailedStart
    Test-ParentDeath
    $null = Open-Surface "before the quit"
  } else { Test-Settings }
  $kids = @(Tree $p.Id $true | Where-Object { $_.Id -ne $p.Id } | ForEach-Object Id)
  Check $(if ($Gpui) { "one window process is open at the quit" } else { "settings open has web view child processes" }) $(if ($Gpui) { $kids.Count -eq 1 } else { $kids.Count -gt 0 })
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
