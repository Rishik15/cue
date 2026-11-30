# File: scripts/test/proc.check.ps1
# Purpose: self-check of scripts/lib/proc.ps1: Percentile, which every bench number goes through (the nearest-rank median and 95th percentile of 1..10, and $null for an empty list), the peak sampler failing loudly when a sample fails, and Stop-Cue leaving a process of the same name but another product running, then waiting out a killed process that stays listed after it has exited (a stand-in with 1.5 GB touched takes 100-200 ms to leave the list). The settings round trip is checked in settings-window.check.ps1.
# Contents: the Percentile cases, the failed-sample cases, Stop-BigStandIn and the Stop-Cue case, the verdict.
# Usage: & scripts/test/proc.check.ps1   (cue.ps1 test runs it)
$ErrorActionPreference = "Stop"
. (Join-Path $PSScriptRoot "..\lib\check.ps1")
. (Join-Path $PSScriptRoot "..\lib\wait.ps1")
. (Join-Path $PSScriptRoot "..\lib\win32.ps1")
. (Join-Path $PSScriptRoot "..\lib\proc.ps1")
Check "the 50th percentile of 1..10 is 5" ((Percentile (10..1) 50) -eq 5)
Check "the 95th percentile of 1..10 is 10" ((Percentile (1..10) 95) -eq 10)
Check "the percentile of an empty list is null" ($null -eq (Percentile @() 50))

# A root id Get-Process cannot bind makes Snapshot fail inside the real sampler.
$sampler = Start-PeakSampler "no such id" $false
Check "a failed sample stops the sampler" ($null -ne (WaitUntil { $sampler.Handle.IsCompleted } 10000))
Check "a failed sample is thrown by Stop-PeakSampler" $(try { $null = Stop-PeakSampler $sampler; $false } catch { $true })

# Starts a copy of PowerShell under a unique name that touches 1.5 GB, waits until it holds it, asks Stop-Cue to stop that name for another product (it must survive), then stops it with Stop-Cue for its own product. Returns whether it survived the first, whether Stop-Cue threw and how many of that name were still listed after it.
function Stop-BigStandIn {
  $name = "cue-proc-check-" + [guid]::NewGuid().ToString("N").Substring(0, 8)
  $exe = Join-Path $env:TEMP "$name.exe"
  Copy-Item (Join-Path $PSHOME "powershell.exe") $exe
  try {
    $null = Start-Process $exe -ArgumentList '-NoProfile -Command "$a = New-Object byte[] 1500MB; for ($i = 0; $i -lt $a.Length; $i += 4096) { $a[$i] = 1 }; Start-Sleep 120"' -WindowStyle Hidden -PassThru
    $null = Await "the stand-in to touch 1.5 GB" { (Get-Process $name -ErrorAction SilentlyContinue).WorkingSet64 -gt 1400MB } 60000
    Stop-Cue $name "Not PowerShell"
    $survived = [bool](Get-Process $name -ErrorAction SilentlyContinue)
    $threw = try { Stop-Cue $name (Get-Item $exe).VersionInfo.ProductName; $false } catch { $true }
    [pscustomobject]@{ Survived = $survived; Threw = $threw; Left = @(Get-Process $name -ErrorAction SilentlyContinue).Count }
  } finally {
    Get-Process $name -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
    $null = WaitUntil { -not (Get-Process $name -ErrorAction SilentlyContinue) } 10000
    Remove-Item -LiteralPath $exe -Force
  }
}

$stop = Stop-BigStandIn
Check "Stop-Cue leaves a process of the same name but another product running" $stop.Survived
Check "Stop-Cue waits until a killed process has left the list" (-not $stop.Threw -and $stop.Left -eq 0)
Complete-Checks
