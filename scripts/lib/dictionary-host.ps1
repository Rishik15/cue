# File: scripts/lib/dictionary-host.ps1
# Purpose: the helper window the dictionary checks press the shortcut over: a plain Windows text box holding a known word, selected and focused, so the selection reads like any app's. Its title says its state: "Starting" until the word is selected and focused, then the plain title, and "Caret" once a key leaves no selection.
# Contents: $word, $hostCode, Start-Host.
# Usage: . "$PSScriptRoot\..\lib\dictionary-host.ps1" after wait.ps1, win32.ps1 and settings-window.ps1.
$word = "water"
# The helper window's code: a form with one text box that holds the word, selected and focused. Its title says its state: "Starting" until the word is selected and focused, then the plain title, and "Caret" once a key leaves no selection.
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
  $null = Await "the helper window to take the keyboard with its word selected" { $h = Win $p.Id $null "Cue Dictionary Check Host"; $h -ne [IntPtr]::Zero -and [Win32]::GetForegroundWindow() -eq $h } 20000
  $p
}

