# File: scripts/test/settings-settings-window.check.ps1
# Purpose: self-check of scripts/lib/settings-window.ps1: Open-Settings counting a memory peak that comes and goes before the window shows (a stand-in process the check owns, with a child for the web view, commits 300 MB, frees it, then shows a window titled "Cue" when Open-Settings launches its trigger) and timing the stand-in's window, not an unrelated window titled "Cue" that is already open, Close-Settings closing only the stand-in's window while the unrelated one stays open, and Win refusing two matching windows and matching the class.
# Contents: Start-Owned (a minimized PowerShell the caller owns), Open-StandIn (the stand-in round trip through Open-Settings), the ownership and peak cases, the verdict.
# Usage: & scripts/test/settings-settings-window.check.ps1   (cue.ps1 test runs it)
$ErrorActionPreference = "Stop"
. (Join-Path $PSScriptRoot "..\lib\check.ps1")
. (Join-Path $PSScriptRoot "..\lib\wait.ps1")
. (Join-Path $PSScriptRoot "..\lib\win32.ps1")
. (Join-Path $PSScriptRoot "..\lib\proc.ps1")
. (Join-Path $PSScriptRoot "..\lib\settings-window.ps1")

# Starts a script in a minimized PowerShell and adds the process to the caller's list before anything else runs, so the caller's finally ends it however the check ends. Inputs: the script path, the caller's list. Returns the process.
function Start-Owned($script, $owned) {
  $p = Start-Process (Join-Path $PSHOME "powershell.exe") -ArgumentList "-NoProfile -ExecutionPolicy Bypass -File `"$script`"" -WindowStyle Minimized -PassThru
  $owned.Add($p)
  $p
}

# Opens an unrelated window titled "Cue" first, then starts a stand-in (with a hidden child that lives as long as it does, standing in for the web view) that commits 300 MB, frees it and shows a window titled "Cue" once Open-Settings launches its trigger, measures it with the stand-in as the root, and closes the settings with Close-Settings on that root. Every process it starts is ended in finally with .NET calls (a cmdlet such as Stop-Process fails in a finally once Ctrl+C has stopped the pipeline), also after a throw or Ctrl+C. Returns what Open-Settings returned (Open), whether the stand-in owned the "Cue" window (Mine), whether Win refused the two "Cue" windows of both owners (Both) and found none with a wrong class (ClassMiss), whether it exited (Exited) and whether the unrelated window stayed open (OtherStays).
function Open-StandIn {
  $folder = Join-Path $env:TEMP ("cue-proc-check-" + [guid]::NewGuid())
  $owned = [Collections.Generic.List[Diagnostics.Process]]::new()
  New-Item -ItemType Directory -Path $folder | Out-Null
  try {
    Set-Content (Join-Path $folder "window.ps1") 'Add-Type -AssemblyName System.Windows.Forms; $f = New-Object Windows.Forms.Form; $f.Text = "Cue"; [Windows.Forms.Application]::Run($f)'
    Set-Content (Join-Path $folder "standin.ps1") 'Start-Process (Join-Path $PSHOME "powershell.exe") -ArgumentList "-NoProfile -Command Wait-Process -Id $PID" -WindowStyle Hidden; while (-not (Test-Path "$PSScriptRoot\go")) { Start-Sleep -Milliseconds 5 }; $m = [Runtime.InteropServices.Marshal]::AllocHGlobal(300MB); Start-Sleep -Milliseconds 1500; [Runtime.InteropServices.Marshal]::FreeHGlobal($m); & "$PSScriptRoot\window.ps1"'
    Set-Content (Join-Path $folder "go.cmd") '@type nul > "%~dp0go"'
    $other = Start-Owned (Join-Path $folder "window.ps1") $owned
    $null = Await "the unrelated window titled Cue" { [Win32]::Titles($other.Id) -contains "Cue" } 20000
    $standIn = Start-Owned (Join-Path $folder "standin.ps1") $owned
    $open = Open-Settings $standIn.Id (Join-Path $folder "go.cmd")
    $mine = [Win32]::Titles($standIn.Id) -contains "Cue"
    $both = try { $null = Win @($other.Id, $standIn.Id) $null "Cue"; $false } catch { $true }
    $classMiss = (Win $other.Id "NoSuchClass" "Cue") -eq [IntPtr]::Zero
    Close-Settings $standIn.Id
    $exited = $standIn.WaitForExit(10000)
    [pscustomobject]@{ Open = $open; Mine = $mine; Both = $both; ClassMiss = $classMiss; Exited = $exited; OtherStays = -not $other.HasExited -and ([Win32]::Titles($other.Id) -contains "Cue") }
  } finally {
    foreach ($p in $owned) { try { $p.Kill() } catch { }; $null = $p.WaitForExit(10000) }
    [IO.Directory]::Delete($folder, $true)
  }
}

$standIn = Open-StandIn
$open = $standIn.Open
Check "the stand-in owns the window titled Cue" $standIn.Mine
Check "Win throws when the owners hold two windows with that title" $standIn.Both
Check "Win matches the class as well as the title" $standIn.ClassMiss
Check "Close-Settings closes the stand-in's window" $standIn.Exited
Check "Close-Settings leaves an unrelated Cue window open" $standIn.OtherStays
Check "a peak freed before the window shows is counted" ($open.PeakBytes - $open.Stable.PrivateBytes -ge 200MB)
Check "the open time waits for the root's own window" ($open.Ms -ge 1500)
Complete-Checks
