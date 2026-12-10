# File: scripts/lib/settings-window.ps1
# Purpose: owner-scoped window lookups and the Settings window round trip shared by the harnesses, so every one finds, opens, times and closes Cue's own windows the same way and never touches a user's window with the same title.
# Contents: Win and Visible (owner-scoped top-level window lookups), DictionaryWindow and DictionaryVisible (cue-gpui's dictionary window), WindowProcess and Wait-WindowProcess (the process cue-gpui shows its windows in), SettingsWindow (the settings window of one Cue), Open-Settings and Close-Settings (the settings window round trip).
# Usage: . "$PSScriptRoot\..\lib\settings-window.ps1" after wait.ps1, win32.ps1 and proc.ps1 are loaded.

# Returns the one top-level window the given processes own with that class and title ($null matches any), or zero; owner scope means a user's window with the same title or class is never raised, timed or closed. Throws when they own two. Inputs: process ids, class, title.
function Win($ids, $cls, $title) { [Win32]::WindowOf([uint32[]]@($ids), $cls, $title) }

# Returns whether that owned window exists and is visible. Inputs: process ids, class, title.
function Visible($ids, $cls, $title) { $h = Win $ids $cls $title; ($h -ne [IntPtr]::Zero) -and [Win32]::IsWindowVisible($h) }

# Returns cue-gpui's dictionary window (the Card or the Search window), whichever cue-gpui process owns it: the window process, or the app itself in a build from before ticket 13b. Returns the handle, or zero.
function DictionaryWindow { Win @(Get-Process cue-gpui -ErrorAction SilentlyContinue | ForEach-Object Id) $null "Cue Dictionary" }

# Returns whether cue-gpui's dictionary window exists and is visible.
function DictionaryVisible { $h = DictionaryWindow; ($h -ne [IntPtr]::Zero) -and [Win32]::IsWindowVisible($h) }

# Returns the processes cue-gpui's app started: its window process, and nothing else once that is up. Input: the app's process id.
function WindowProcess($appId) { Tree $appId $true | Where-Object { $_.Id -ne $appId } }

# Waits until the window process cue-gpui started since a log mark runs its app (it logs so), alone beside it; a timeout throws. Inputs: the app's process id, the mark. Returns that process.
function Wait-WindowProcess($appId, $mark) {
  $null = Await "cue-gpui's window process to be ready" { (Test-LogLine $mark "gpui_process_ready") -and @(WindowProcess $appId).Count -eq 1 } 20000
  @(WindowProcess $appId)[0]
}

# Returns the settings window: the top-level window titled "Cue" that the root process owns. Input: root process id. Returns the handle, or zero.
function SettingsWindow($rootId) { Win $rootId $null "Cue" }

# shortcut: the settings peak is the largest sample taken from the open request until the web view settles (one tree query plus 100 ms apart), so a spike between two samples is missed; upgrade to the peak of a job object created for the interval when a number from it is used to judge a change.
# Opens the settings window with a second launch and waits until it is shown and its web view processes stop changing, while a background sampler records memory from the open request on (the hidden web view initialises before the window shows, and its peak counts). The open time runs from the launch to the window being visible, as before. Inputs: root process id, exe path, whether to count the speech worker. Returns open time in ms, the settled snapshot (Stable) and the largest private byte count sampled while opening (PeakBytes); throws on a timeout. The wait for the window is 120 s because the first open on a cold web view profile builds its environment with no timeout: measured on a loaded windows-latest runner (150 fresh-profile opens, 4 busy loops) the build took p50 5.7 s, p95 15.2 s, max 21.2 s, and unloaded the first open reached 14 s; warm opens take 0.3-0.4 s.
function Open-Settings($rootId, $exe, [bool]$withWorker = $false) {
  $sampler = Start-PeakSampler $rootId $withWorker
  try {
    Start-Process $exe | Out-Null
    $ms = Await "the settings window to be shown" { $h = SettingsWindow $rootId; $h -ne [IntPtr]::Zero -and [Win32]::IsWindowVisible($h) } 120000
    $null = Await "the web view to start" { (Snapshot $rootId $withWorker).Procs -gt 1 } 5000
    $script:procCount = -1
    $null = Await "the web view process count to stop changing" { $now = (Snapshot $rootId $withWorker).Procs; $same = $now -eq $script:procCount; $script:procCount = $now; Start-Sleep -Milliseconds 400; $same } 30000
    $stable = Snapshot $rootId $withWorker
  } finally { $peak = Stop-PeakSampler $sampler }
  [pscustomobject]@{ Ms = $ms; Stable = $stable; PeakBytes = [math]::Max($peak, $stable.PrivateBytes) }
}

# Asks the root's settings window to close until it is gone; throws when it is still there after 30 s. Input: root process id.
function Close-Settings($rootId) {
  $sw = [Diagnostics.Stopwatch]::StartNew()
  while ((SettingsWindow $rootId) -ne [IntPtr]::Zero -and $sw.ElapsedMilliseconds -lt 30000) {
    [Win32]::PostMessage((SettingsWindow $rootId), 0x10, [IntPtr]::Zero, [IntPtr]::Zero) | Out-Null
    $null = WaitUntil { (SettingsWindow $rootId) -eq [IntPtr]::Zero } 1500
  }
  if ((SettingsWindow $rootId) -ne [IntPtr]::Zero) { throw "The settings window was still there 30 s after being asked to close." }
}
