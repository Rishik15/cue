# File: scripts/verify/gpui-first-paint.ps1
# Purpose: how long cue-gpui's real Card and Search window take from the shortcut press to their first paint, so builds that draw them in different places (the app's own process on git main before gpui-port ticket 13b, a process started at each press, the warm window process) can be compared on the same machine. Nothing in the app takes part, so every build is measured alike: the screen is read before the press, and the first paint is the first moment the card's place on it has changed while the window is visible. It reports and judges nothing. For each case the window is opened over the helper window $Rounds times and closed with Escape; it prints each round and the medians: press to visible (the window flag, which comes before anything is drawn), press to first paint, and the app's own "shown" line. Skips when no dictionary Pack is installed. Your settings, notes and looked-up words are set aside and restored; the clipboard's text is put back, and a clipboard holding more than plain text is refused before anything changes. Keep hands off and the desktop still while it runs: anything moving behind the window counts as paint.
# Contents: Read-Screen, Test-Painted, Measure-Round, Measure-Case, the run, the table and the JSON.
# shortcut: a reading of the screen takes a few ms and DWM shows a frame up to 17 ms late, so a paint is known to about 20 ms, the same for every build; use PresentMon when a smaller difference matters.
# Needs a cue-gpui release exe of each build (scripts\gpui.ps1 in each copy) and an unlocked desktop. Usage: pwsh scripts/verify/gpui-first-paint.ps1 [-Exe target\release\cue-gpui.exe] [-Label warm] [-Rounds 5] [-Json bench\latest-gpui-first-paint-warm.json]
param(
  [string]$Exe = (Join-Path $PSScriptRoot "..\..\target\release\cue-gpui.exe"),
  [string]$Label = "warm",
  [int]$Rounds = 5,
  [string]$Json = (Join-Path $PSScriptRoot "..\..\bench\latest-gpui-first-paint-$Label.json")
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
Add-Type -AssemblyName System.Windows.Forms, System.Drawing
$null = [Win32]::SetProcessDPIAware()
$pack = Join-Path $env:LOCALAPPDATA "dev.cue.app\models\dictionary\dictionary-en\dictionary.db"
if (-not (Test-Path $pack)) { "SKIPPED: no dictionary Pack is installed ($pack not found); install the English Pack in Cue's settings and run this again."; exit 0 }
if (-not (Test-Path $Exe)) { throw "Build cue-gpui's release exe first (scripts\gpui.ps1). Not found: $Exe" }

# Returns a picture of a rectangle of the screen. Inputs: left, top, width, height.
function Read-Screen($x, $y, $w, $h) {
  $picture = New-Object Drawing.Bitmap $w, $h
  $canvas = [Drawing.Graphics]::FromImage($picture)
  try { $canvas.CopyFromScreen($x, $y, 0, 0, $picture.Size) } finally { $canvas.Dispose() }
  $picture
}

# Returns whether the dictionary window has painted: at least 8 of 64 points spread over its middle (clear of the transparent margin) differ from the screen before the press; a blinking caret below it touches one or two. Inputs: the picture of the whole screen before the press and that screen's bounds.
function Test-Painted($before, $screen) {
  $r = New-Object Win32+RECT
  if (-not [Win32]::GetWindowRect((DictionaryWindow), [ref]$r)) { return $false }
  $w = $r.Right - $r.Left; $h = $r.Bottom - $r.Top
  if ($w -le 0 -or $h -le 0) { return $false }
  $now = Read-Screen $r.Left $r.Top $w $h
  try {
    $changed = 0
    foreach ($i in 0..7) {
      foreach ($j in 0..7) {
        $x = [int]($w * (0.2 + 0.6 * $i / 7)); $y = [int]($h * (0.2 + 0.6 * $j / 7))
        $bx = $r.Left + $x - $screen.Left; $by = $r.Top + $y - $screen.Top
        if ($bx -ge 0 -and $by -ge 0 -and $bx -lt $before.Width -and $by -lt $before.Height -and $now.GetPixel($x, $y) -ne $before.GetPixel($bx, $by)) { $changed++ }
      }
    }
    $changed -ge 8
  } finally { $now.Dispose() }
}

# Presses the shortcut once and times the window, then closes it with Escape and waits until cue-gpui is back to the processes it has at idle (a warm build keeps its window process, one that starts a process at each press must end it). The keys are held through the wait for the window as briefly as a person does (Chord). Inputs: the case and the round. Returns one row.
function Measure-Round($case, $round) {
  $screen = [System.Windows.Forms.SystemInformation]::VirtualScreen
  $before = Read-Screen $screen.Left $screen.Top $screen.Width $screen.Height
  try {
    $mark = Get-LogMark
    $pressed = [Diagnostics.Stopwatch]::StartNew()
    Chord @($LCTRL, $LALT) 0x44 0x20
    $null = Await "the $case window to show in round $round" { DictionaryVisible } 10000
    $visible = $pressed.ElapsedMilliseconds
    $null = Await "the $case window to paint in round $round" { Test-Painted $before $screen } 5000
    $painted = $pressed.ElapsedMilliseconds
  } finally { $before.Dispose() }
  $null = Await "the $case window to be logged as $case in round $round" { Test-LogLine $mark "dictionary_decided" $case } 5000
  Start-Sleep -Milliseconds 300
  $shown = [regex]::Match((Read-LogSince $mark), "dictionary: (card shown|search window has the keyboard) at (\d+) ms")
  Tap 0x1B 0x01
  $null = Await "the $case window to close in round $round" { (DictionaryWindow) -eq [IntPtr]::Zero } 5000
  $null = Await "cue-gpui to be back to $idle processes after round $round" { @(Get-Process cue-gpui -ErrorAction SilentlyContinue).Count -eq $idle } 10000
  [pscustomobject]@{ build = $Label; case = $case; round = $round; visible_ms = $visible; first_paint_ms = $painted; app_shown_ms = $(if ($shown.Success) { [int]$shown.Groups[2].Value }) }
}

# Opens the case's window once unmeasured (a cold disk and shader cache belong to no build), then $Rounds times. Input: the case. Returns the rows.
function Measure-Case($case) {
  $null = Measure-Round $case 0
  for ($i = 1; $i -le $Rounds; $i++) { Measure-Round $case $i }
}

Assert-TextClipboard
$clipboard = [System.Windows.Forms.Clipboard]::GetText()
$app = $null
Stop-Cue
Stop-Cue "cue-gpui" $null
Enter-UserData "cue-gpui" $null
try {
  New-Item -ItemType Directory -Force $dir | Out-Null
  Set-Content $settings '{"onboarded":true,"theme_mode":"Dark"}'
  $mark = Get-LogMark
  $app = Start-Process (Resolve-Path $Exe) -ArgumentList "--background" -PassThru
  $null = Await "the tray window to exist" { (Win $app.Id "tray_icon_app" $null) -ne [IntPtr]::Zero } 20000
  Wait-Hotkeys $mark
  $null = Wait-Stable "the private memory to stop moving after start" { (Snapshot $app.Id $true).PrivateMB } 0.5 60000
  $idle = @(Get-Process cue-gpui -ErrorAction SilentlyContinue).Count
  $helper = Start-Host
  try {
    [System.Windows.Forms.Clipboard]::SetText("ORIGINAL CLIPBOARD")
    $rows = @(Measure-Case "card")
    Tap 0x27 0x4D $true
    $null = Await "the helper's selection to be gone" { (Win $helper.Id $null "Cue Dictionary Check Host Caret") -ne [IntPtr]::Zero } 5000
    $rows += Measure-Case "search"
  } finally { Stop-Process $helper -Force -ErrorAction SilentlyContinue }
  $rows | Format-Table -AutoSize | Out-String -Width 200
  $medians = foreach ($case in "card", "search") {
    $of = @($rows | Where-Object case -eq $case)
    [pscustomobject]@{ build = $Label; case = $case; rounds = $of.Count; visible_ms = (Percentile $of.visible_ms 50); first_paint_ms = (Percentile $of.first_paint_ms 50); app_shown_ms = (Percentile $of.app_shown_ms 50) }
  }
  "medians:"; $medians | Format-Table -AutoSize | Out-String -Width 200
  [ordered]@{ schema = 1; build = $Label; os_build = [Environment]::OSVersion.Version.ToString(); medians = @($medians); rows = $rows } | ConvertTo-Json -Depth 4 | Set-Content $Json
  "rows written to $Json; nothing is judged here: a slower build is the owner's decision."
} catch {
  if ($app) { Dump-Failure "gpui-first-paint failed: $($_.Exception.Message)" $app.Id }
  throw
} finally {
  try { Exit-UserData "cue-gpui" $null } finally {
    if ($clipboard) { [System.Windows.Forms.Clipboard]::SetText($clipboard) } else { [System.Windows.Forms.Clipboard]::Clear() }
  }
}
