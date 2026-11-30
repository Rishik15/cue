# File: scripts/test/misses.check.ps1
# Purpose: self-check of scripts/lib/misses.ps1 on log text shaped like cue.log, so the repeat harness counts each kind of press under the right reason.
# Contents: the cases, the verdict.
# Usage: & scripts/test/misses.check.ps1   (cue.ps1 test runs it)
$ErrorActionPreference = "Stop"
. (Join-Path $PSScriptRoot "..\lib\check.ps1")
. (Join-Path $PSScriptRoot "..\lib\wait.ps1")
. (Join-Path $PSScriptRoot "..\lib\misses.ps1")
$press = "[1] selection: press`r`n"
$copied = $press + "[1] selection: copied in 40 ms`r`n[1] text: read text in notepad (Notepad) copy 40 late - total 170`r`n[1] strip: visible at 300 ms`r`n"
$none = $press + "[3] selection: no clipboard update in 300 ms, clipboard 5 (was 5)`r`n[3] selection: Nothing selected`r`n"

Check "an empty log never reached on_press" ((Get-PressOutcome "") -eq "never reached on_press")
Check "an empty log has not ended" (-not (Test-PressEnded ""))
Check "a press only has not ended" (-not (Test-PressEnded $press))
Check "a shown strip after a copy is copied" ((Get-PressOutcome $copied) -eq "copied" -and (Test-PressEnded $copied))
Check "a copy whose strip is not shown yet has not ended" (-not (Test-PressEnded ($press + "[1] selection: copied in 40 ms`r`n")))
Check "a timeout is none (no update)" ((Get-PressOutcome $none) -eq "none (no update)" -and (Test-PressEnded $none))
Check "a gate names its reason" ((Get-PressOutcome ($press + "[1] selection: press ignored: busy with dictation`r`n")) -eq "press ignored: busy with dictation")
Check "a moved focus is focus moved" ((Get-PressOutcome ($press + "[1] selection: the focus left the window or its control before Ctrl+C, nothing was sent (press 0x1 (Notepad) control 0x2, now 0x1 (Notepad) control 0x3)`r`n")) -eq "focus moved")
Check "an unproved copy is refused proof" ((Get-PressOutcome ($press + "[1] selection: copied in 40 ms`r`n[1] selection: the clipboard changed but not provably by the target, nothing used (Signs)`r`n[1] selection: Cue could not tell what was selected, so it used nothing`r`n")) -eq "refused proof")
Check "a copy with no text is empty" ((Get-PressOutcome ($press + "[1] selection: copied in 40 ms`r`n[1] selection: Nothing selected`r`n")) -eq "empty (copy held no text)")
Check "a cancelled read has ended" (Test-PressEnded ($press + "[1] selection: cancelled before the copy was used`r`n"))
Check "a password field has ended" (Test-PressEnded ($press + "[1] selection: stopped: a password field, nothing was read`r`n"))
Check "a reported problem names it" ((Get-PressOutcome ($press + "[1] problem: Cue is busy with another clipboard operation. Try again.`r`n")) -eq "problem: Cue is busy with another clipboard operation. Try again.")
Check "a notice ends a press without a named outcome" ((Test-PressEnded ($press + "[1] selection: Selection is too long`r`n")) -and (Get-PressOutcome ($press + "[1] selection: Selection is too long`r`n")) -eq "other")
Check "a field that is not empty is not empty" ((Get-PressOutcome ($press + "[1] selection: field Other in notepad (Notepad)`r`n[1] selection: Nothing selected, or Cue cannot see it`r`n")) -eq "other")
Complete-Checks
