# File: scripts/lib/misses.ps1
# Purpose: read what one press of the Transform Text shortcut did from the cue.log text written since the press, so a repeat harness can count misses by reason. Every app line is named in scripts/lib/log-lines.json and matched with Test-LogText (scripts/lib/wait.ps1, dot-sourced by the caller).
# Contents: $selectionEnds (the lines that end a press), Test-PressEnded, Get-PressOutcome.

# Log lines that end a press, by log-lines.json name (a pair is a name and its first capture): the strip shown, a gate, a capture result or a notice. Anything else is still in progress.
$selectionEnds = "strip_visible", "press_ignored", "focus_moved", "not_proved", @("copy_outcome", "none"), "nothing_selected", "selection_unknown", "no_action", "not_on_screen", "too_long", "selection_stopped", "selection_cancelled", "problem"

# Returns whether the log text since a press holds a line that ends the press. Input: the log text.
function Test-PressEnded($log) { [bool]($selectionEnds | Where-Object { Test-LogText $log @($_)[0] @($_)[1] }) }

# Returns the rest of the first line in the log text that starts with the named log-lines.json line, or $null. Inputs: the log text, the line's name.
function Get-LineRest($log, $name) {
  $found = [regex]::Match($log, (Get-LogPattern $name) + "([^\r\n]+)")
  if ($found.Success) { $found.Groups[$found.Groups.Count - 1].Value }
}

# Returns the outcome of one press from the log text since it: "copied", "none (no update)", "refused proof", "focus moved", "empty (field said nothing selected)", "press ignored: <reason>", "never reached on_press", "problem: <text>" or "other". Input: the log text.
function Get-PressOutcome($log) {
  if (-not (Test-LogText $log "selection_press")) { return "never reached on_press" }
  $ignored = Get-LineRest $log "press_ignored"
  if ($ignored) { return "press ignored: $ignored" }
  if (Test-LogText $log "focus_moved") { return "focus moved" }
  if (Test-LogText $log "not_proved") { return "refused proof" }
  if (Test-LogText $log "no_update") { return "none (no update)" }
  if ((Test-LogText $log "copy_outcome" "copied") -and (Test-LogText $log "strip_visible")) { return "copied" }
  if ((Test-LogText $log "field_state" "Empty") -and (Test-LogText $log "nothing_selected")) { return "empty (field said nothing selected)" }
  $problem = Get-LineRest $log "problem"
  if ($problem) { return "problem: $problem" }
  "other"
}
