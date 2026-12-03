# File: scripts/verify/gpui-kit-shot.ps1
# Purpose: screenshot the dev Kit window of cue-gpui (`cue-gpui.exe --kit`, every cue-ui kit component) for comparison with the design (Artifact v19): at rest, with the Shortcut behavior select open (reached by the keyboard: Tab, Tab, Enter, so the focus ring shows too), with the recording popover up (scripted live caps Ctrl and Alt), with it showing Cue's refusal of a bare Space, scrolled to the page's end, and with the lookups list scrolled part way. Needs a release build first (scripts/gpui.ps1 run builds it and starts the tray app, which this stops).
# Contents: Stop-Gpui, Assert-Focus, Input-Step, Shot and the run. The Kit window names its state in its title (`Cue Kit - rest|select|recording|refused|scrolled|lookup`), which each shot asserts. `scrolled` means the page is at its real bottom boundary (footer whole), not any offset. Any loss of the foreground or a wrong state throws (non-zero exit, no Saved line). -RestState overrides the first shot's expected state, to prove a wrong state fails; -Notches and -Wheel set the wheel events of the scroll and the units of each (120 is a notch), so one small event proves a partial scroll fails.
# Usage: powershell -File scripts/verify/gpui-kit-shot.ps1 [-Exe path] [-Shots folder]
param(
  [string]$Exe = (Join-Path $PSScriptRoot "..\..\target\release\cue-gpui.exe"),
  [string]$Shots = (Join-Path $env:TEMP "cue-gpui-kit-shots"),
  [string]$RestState = "rest",
  [int]$Notches = 30,
  [int]$Wheel = 120
)
$ErrorActionPreference = "Stop"
. (Join-Path $PSScriptRoot "..\lib\wait.ps1")
. (Join-Path $PSScriptRoot "..\lib\win32.ps1")
. (Join-Path $PSScriptRoot "..\lib\keys.ps1")
. (Join-Path $PSScriptRoot "..\lib\settings-window.ps1")
Add-Type -AssemblyName System.Windows.Forms, System.Drawing
$null = [Win32]::SetProcessDPIAware()
$title = "Cue Kit"
if (-not (Test-Path $Exe)) { throw "Build the release exe first (scripts\gpui.ps1 run). Not found: $Exe" }
New-Item -ItemType Directory -Force $Shots | Out-Null

# Ends every Cue and cue-gpui process and waits until none is listed.
function Stop-Gpui {
  cmd /c "taskkill /F /IM cue.exe >nul 2>&1 & taskkill /F /IM cue-gpui.exe >nul 2>&1"
  $null = Await "Cue and cue-gpui to exit" { -not (Get-Process cue, cue-gpui -ErrorAction SilentlyContinue) } 10000
}
# Throws unless the Kit window's title names the expected state. Input: the state and what is about to be saved.
function Assert-State($state, $what) {
  $want = "$title - $state"
  $null = Await "the Kit window to be titled '$want' before $what" { [Win32]::Titles($app.Id) -contains $want } 2000
}
# Throws unless the Kit window has the keyboard, so no input or capture ever lands on another app. Input: what is about to happen.
function Assert-Focus($what) {
  if ([Win32]::GetForegroundWindow() -ne $hwnd) { throw "Foreground lost before ${what}: another window took the keyboard" }
}
# Runs an input sequence after checking the Kit window has the keyboard. Input: what it does and the script block.
function Input-Step($what, $body) { Assert-Focus $what; & $body }
# Saves a picture of the Kit window's rectangle as a PNG after checking the foreground and that the window shows the expected state. Input: file name and state.
function Shot($name, $state) {
  Assert-Focus "capturing $name"
  Assert-State $state $name
  $r = New-Object Win32+RECT; $null = [Win32]::GetWindowRect($hwnd, [ref]$r)
  $bmp = New-Object Drawing.Bitmap ($r.Right - $r.Left), ($r.Bottom - $r.Top)
  [Drawing.Graphics]::FromImage($bmp).CopyFromScreen($r.Left, $r.Top, 0, 0, $bmp.Size)
  Assert-Focus "saving $name"
  $bmp.Save((Join-Path $Shots $name), [Drawing.Imaging.ImageFormat]::Png); $bmp.Dispose()
}

Stop-Gpui
$app = Start-Process (Resolve-Path $Exe) -ArgumentList "--kit" -PassThru
try {
  $null = Await "the Kit window" { (Win $app.Id $null "$title - rest") -ne [IntPtr]::Zero } 15000
  $hwnd = Win $app.Id $null "$title - rest"
  $null = Await "the Kit window to take the keyboard" { [Win32]::GetForegroundWindow() -eq $hwnd } 5000; Start-Sleep -Milliseconds 800
  Shot "kit-rest.png" $RestState
  Input-Step "opening the select" { Tap 0x09 0x0F; Tap 0x09 0x0F; Tap 0x0D 0x1C; Start-Sleep -Milliseconds 400 }
  Shot "kit-select-open.png" "select"
  Input-Step "closing the select" { Tap 0x1B 0x01; Start-Sleep -Milliseconds 300 }
  Input-Step "starting the recording" { Chord @(,$LSHIFT) 0x09 0x0F $false; Tap 0x0D 0x1C; Start-Sleep -Milliseconds 400 }
  Shot "kit-recording.png" "recording"
  Input-Step "refusing a combination" { Tap 0x0D 0x1C; Start-Sleep -Milliseconds 400 }
  Shot "kit-refused.png" "refused"
  Input-Step "leaving the recording" { Tap 0x0D 0x1C; Start-Sleep -Milliseconds 300 }
  Input-Step "scrolling" {
    $r = New-Object Win32+RECT; $null = [Win32]::GetWindowRect($hwnd, [ref]$r)
    [Windows.Forms.Cursor]::Position = New-Object Drawing.Point (($r.Left + $r.Right) / 2), (($r.Top + $r.Bottom) / 2)
    1..$Notches | ForEach-Object { [Win32]::mouse_event(0x0800, 0, 0, [uint32](4294967296 - $Wheel), [UIntPtr]::Zero); Start-Sleep -Milliseconds 30 }; Start-Sleep -Milliseconds 800
  }
  Shot "kit-scrolled.png" "scrolled"
  Input-Step "scrolling the lookups" {
    $r = New-Object Win32+RECT; $null = [Win32]::GetWindowRect($hwnd, [ref]$r)
    [Windows.Forms.Cursor]::Position = New-Object Drawing.Point (($r.Left + $r.Right) / 2), ($r.Top + 0.8 * ($r.Bottom - $r.Top))
    [Win32]::mouse_event(0x0800, 0, 0, [uint32](4294967296 - 60), [UIntPtr]::Zero); Start-Sleep -Milliseconds 800
  }
  Shot "kit-lookup-scrolled.png" "lookup"
  "Saved: $Shots"
} finally { Stop-Gpui }
