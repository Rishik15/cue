# File: scripts/verify/gpui-check.ps1
# Purpose: measure cue-gpui (the GPUI experiment) the way dictionary-check.ps1 measures Cue's webview dictionary (ADR 0021), with the release build: a known word selected in a small helper window, the dictionary shortcut (Left Ctrl + Left Alt + D) must open the Card; with nothing selected it must open the Search window. For each it reports press to shown (the window visible, and the app's own "shown" log line), private MB (the app and its window process together) idle before the first window, while open and after close, then 20 more open and close cycles and the private MB after them (drift); it saves one screenshot of each window. Your settings and looked-up words are set aside and restored, and the clipboard's text is put back.
# Contents: Stop-Gpui, Close-Window, Shot, Type-Word, Seed-Recent, Drive-Search, Shown-Ms, Measure-Case, Cycles, Start-Host and the run.
# -SearchOnly measures the Search window alone, pressed in an empty text box: nothing is selected, so nothing is copied and the clipboard is never touched (its sequence number is checked instead of the plain-text guard, which it turns into a no-op), and it runs whatever the clipboard holds.
# -Seed opens a comma list of words from the Search window first (each typed, opened with Enter, closed), so its "Recent" list has rows; with an empty -Query, -Downs then walks that list.
# -Query types letters into the Search window after its first screenshot, presses Down -Downs times and saves gpui-search-rows.png (the highlighted row's reveal); with -Open it then presses Enter and saves gpui-search-entry.png (the entry page, for its italics) before stepping back.
# Needs a release build first (scripts/gpui.ps1 run). Usage: powershell -File scripts/verify/gpui-check.ps1 [-Exe path] [-Shots folder] [-Cycles 20] [-SearchOnly] [-Seed "a,b"] [-Query ho] [-Downs 7] [-Open]
param(
  [string]$Exe = (Join-Path $PSScriptRoot "..\..\target\release\cue-gpui.exe"),
  [string]$Shots = (Join-Path $env:TEMP "cue-gpui-shots"),
  [int]$Cycles = 20,
  [switch]$SearchOnly,
  [string]$Seed = "",
  [string]$Query = "",
  [int]$Downs = 0,
  [switch]$Open
)
$ErrorActionPreference = "Stop"
. (Join-Path $PSScriptRoot "..\lib\wait.ps1")
. (Join-Path $PSScriptRoot "..\lib\win32.ps1")
. (Join-Path $PSScriptRoot "..\lib\keys.ps1")
. (Join-Path $PSScriptRoot "..\lib\proc.ps1")
. (Join-Path $PSScriptRoot "..\lib\settings-window.ps1")
. (Join-Path $PSScriptRoot "..\lib\check.ps1")
. (Join-Path $PSScriptRoot "..\lib\userdata.ps1")
. (Join-Path $PSScriptRoot "..\lib\clipformats.ps1")
Add-Type -AssemblyName System.Windows.Forms, System.Drawing
$null = [Win32]::SetProcessDPIAware()
$word = if ($SearchOnly) { "" } else { "water" }
$pack = Join-Path $env:LOCALAPPDATA "dev.cue.app\models\dictionary\dictionary-en\dictionary.db"
if (-not (Test-Path $pack)) { "SKIPPED: no dictionary Pack is installed ($pack not found)."; exit 0 }
if (-not (Test-Path $Exe)) { throw "Build the release exe first (scripts\gpui.ps1 run). Not found: $Exe" }
New-Item -ItemType Directory -Force $Shots | Out-Null

# Ends every Cue and cue-gpui process and waits until none is listed (cue-gpui.exe carries no product name for Stop-Cue to match).
function Stop-Gpui {
  cmd /c "taskkill /F /IM cue.exe >nul 2>&1 & taskkill /F /IM cue-gpui.exe >nul 2>&1"
  $null = Await "Cue and cue-gpui to exit" { -not (Get-Process cue, cue-gpui -ErrorAction SilentlyContinue) } 10000
}
# Presses Escape and waits until the dictionary window is gone, its process staying; throws when the window stays or the process was replaced.
function Close-Window {
  Tap 0x1B 0x01
  $null = Await "the dictionary window to close" { (DictionaryWindow) -eq [IntPtr]::Zero } 5000
  if (@(WindowProcess $app.Id).Id -ne $child.Id) { throw "the window process did not survive the close" }
}
# Saves a picture of the dictionary window's rectangle (with its transparent margin) as a PNG. Input: file name.
function Shot($name) {
  $r = New-Object Win32+RECT; $null = [Win32]::GetWindowRect((DictionaryWindow), [ref]$r)
  $bmp = New-Object Drawing.Bitmap ($r.Right - $r.Left), ($r.Bottom - $r.Top)
  [Drawing.Graphics]::FromImage($bmp).CopyFromScreen($r.Left, $r.Top, 0, 0, $bmp.Size)
  $bmp.Save((Join-Path $Shots $name), [Drawing.Imaging.ImageFormat]::Png); $bmp.Dispose()
}
# Types a word's letters (A to Z) into the window that has the keyboard. Input: the word.
function Type-Word($w) { foreach ($c in $w.ToUpper().ToCharArray()) { Tap ([byte]$c) 0 } }
# Opens each $Seed word from the Search window (press, type, Enter, then Escape back and closed), so it is recorded in Looked Up.
function Seed-Recent {
  foreach ($w in ($Seed -split "," | Where-Object { $_ })) {
    Chord @($LCTRL, $LALT) 0x44 0x20
    $null = Await "the Search window to take the keyboard" { [Win32]::GetForegroundWindow() -eq (DictionaryWindow) } 5000
    Type-Word $w; Start-Sleep -Milliseconds 400
    Tap 0x0D 0x1C; Start-Sleep -Milliseconds 600
    Tap 0x1B 0x01; Start-Sleep -Milliseconds 200
    Close-Window
  }
}
# Types $Query into the open Search window, presses Down $Downs times and saves gpui-search-rows.png; with $Open presses Enter, saves gpui-search-entry.png and steps back with Escape.
function Drive-Search {
  Type-Word $Query
  Start-Sleep -Milliseconds 500
  for ($i = 0; $i -lt $Downs; $i++) { Tap 0x28 0x50 $true; Start-Sleep -Milliseconds 60 }
  Start-Sleep -Milliseconds 400
  Shot "gpui-search-rows.png"
  if (-not $Open) { return }
  Tap 0x0D 0x1C; Start-Sleep -Milliseconds 800
  Shot "gpui-search-entry.png"
  Tap 0x1B 0x01; Start-Sleep -Milliseconds 300
}
# The ms from the press to the app's own "shown" line written since a log mark (the Card placed at its height, or the Search window holding the keyboard), or "-" when it never came. Input: the mark.
function Shown-Ms($mark) {
  $m = [regex]::Match((Read-LogSince $mark), "dictionary: (card shown|search window has the keyboard) at (\d+) ms")
  if ($m.Success) { $m.Groups[2].Value } else { "-" }
}
# Presses the shortcut and measures one window: ms to visible, the app's shown line, private MB once settled while open, and after close. Inputs: label, shot file name, the decision the log must show. Returns one table row.
function Measure-Case($label, $shot, $want) {
  $mark = Get-LogMark
  $pressed = [Diagnostics.Stopwatch]::StartNew()
  Chord @($LCTRL, $LALT) 0x44 0x20
  $ms = if ($null -ne (WaitUntil { DictionaryVisible } 5000)) { $pressed.ElapsedMilliseconds }
  Check "$label : window shown" ($null -ne $ms)
  if ($null -eq $ms) { return }
  Check "$label : decided $want" (Test-LogLine $mark "dictionary_decided" $want)
  if ($want -eq "search") { $null = Await "the Search window to take the keyboard" { [Win32]::GetForegroundWindow() -eq (DictionaryWindow) } 5000 }
  $open = Wait-Stable "private memory to settle while open" { (Snapshot $app.Id).PrivateMB } 0.5 30000
  Shot $shot
  if ($want -eq "search" -and ($Query -or $Downs)) { Drive-Search }
  Close-Window
  $after = Wait-Stable "private memory to settle after close" { (Snapshot $app.Id).PrivateMB } 0.5 30000
  [pscustomobject]@{ Case = $label; VisibleMs = $ms; ShownMs = (Shown-Ms $mark); IdleMB = $cold.PrivateMB; OpenMB = $open; ClosedMB = $after }
}
# Opens and closes the window `n` times (each open waited for, each Escape waited out) and returns private MB once settled after the last, and the visible ms of each open. Inputs: label, count.
function Cycles($label, $n) {
  $times = foreach ($i in 1..$n) {
    $sw = [Diagnostics.Stopwatch]::StartNew()
    Chord @($LCTRL, $LALT) 0x44 0x20
    $null = Await "$label open $i" { DictionaryVisible } 5000
    $sw.ElapsedMilliseconds
    Start-Sleep -Milliseconds 150
    Close-Window
    Start-Sleep -Milliseconds 100
  }
  $mb = Wait-Stable "private memory to settle after $n cycles" { (Snapshot $app.Id).PrivateMB } 0.5 30000
  [pscustomobject]@{ Case = "$label x$n"; MedianMs = (Percentile $times 50); MaxMs = (Percentile $times 100); AfterMB = $mb; Handles = (Get-Process -Id $child.Id).HandleCount }
}
# The helper window: one text box holding the word, selected and focused; its title says "Caret" once a key leaves no selection.
$hostCode = @"
Add-Type -AssemblyName System.Windows.Forms
`$f = New-Object Windows.Forms.Form; `$f.Text = 'Cue Dictionary Check Host Starting'; `$f.TopMost = `$true; `$f.StartPosition = 'CenterScreen'; `$f.Width = 400; `$f.Height = 120
`$t = New-Object Windows.Forms.TextBox; `$t.Font = New-Object Drawing.Font('Segoe UI', 20); `$t.Text = '$word'; `$t.Dock = 'Top'; `$f.Controls.Add(`$t)
`$f.Add_Shown({ `$f.Activate(); `$t.Focus(); `$t.SelectAll(); `$f.Text = 'Cue Dictionary Check Host' })
`$t.Add_KeyUp({ if (`$t.SelectionLength -eq 0) { `$f.Text = 'Cue Dictionary Check Host Caret' } })
[Windows.Forms.Application]::Run(`$f)
"@
# Starts the helper window and waits until it holds the keyboard with its word selected. Returns its process.
function Start-Host {
  $encoded = [Convert]::ToBase64String([Text.Encoding]::Unicode.GetBytes($hostCode))
  $p = Start-Process powershell -ArgumentList "-NoProfile", "-STA", "-EncodedCommand", $encoded -PassThru
  $null = Await "the helper window to take the keyboard" { $h = Win $p.Id $null "Cue Dictionary Check Host"; $h -ne [IntPtr]::Zero -and [Win32]::GetForegroundWindow() -eq $h } 20000
  $p
}


$sequence = [Win32]::GetClipboardSequenceNumber()
if ($SearchOnly) { function Assert-TextClipboard {} }
Assert-TextClipboard
$clipboard = [System.Windows.Forms.Clipboard]::GetText()
Stop-Gpui
Enter-UserData "cue-gpui"
$rows = @(); $drift = @()
try {
  New-Item -ItemType Directory -Force $dir | Out-Null
  Set-Content $settings '{"onboarded":true,"theme_mode":"Dark"}'
  $mark = Get-LogMark
  $app = Start-Process (Resolve-Path $Exe) -PassThru
  $null = Await "the tray window to exist" { (Win $app.Id "tray_icon_app" $null) -ne [IntPtr]::Zero } 10000
  Wait-Hotkeys $mark
  $child = Wait-WindowProcess $app.Id $mark
  Check "no window before the first press" (-not (DictionaryVisible))
  $null = Wait-Stable "idle private memory" { (Snapshot $app.Id).PrivateMB } 0.5 60000
  $cold = Snapshot $app.Id
  $helper = Start-Host
  try {
    if (-not $SearchOnly) {
      [System.Windows.Forms.Clipboard]::SetText("ORIGINAL CLIPBOARD")
      $rows += Measure-Case "card" "gpui-card.png" "card"
      $drift += Cycles "card" $Cycles
      Tap 0x27 0x4D $true
      $null = Await "the helper's selection to be gone" { (Win $helper.Id $null "Cue Dictionary Check Host Caret") -ne [IntPtr]::Zero } 5000
    }
    Seed-Recent
    $rows += Measure-Case "search" "gpui-search.png" "search"
    $drift += Cycles "search" $Cycles
  } finally { Stop-Process $helper -Force -ErrorAction SilentlyContinue }
  $rows | Format-Table -AutoSize | Out-String
  $drift | Format-Table -AutoSize | Out-String
  "threads idle {0}, handles of the window process now {1}; screenshots in {2}" -f $cold.Threads, (Get-Process -Id $child.Id).HandleCount, $Shots
} finally {
  Stop-Gpui
  try { Exit-UserData "cue-gpui" } finally {
    if ($SearchOnly) { Check "the clipboard was never touched" ($sequence -eq [Win32]::GetClipboardSequenceNumber()) }
    elseif ($clipboard) { [System.Windows.Forms.Clipboard]::SetText($clipboard) } else { [System.Windows.Forms.Clipboard]::Clear() }
  }
}
Complete-Checks
