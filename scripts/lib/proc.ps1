# File: scripts/lib/proc.ps1
# Purpose: process-tree, memory and stop helpers shared by the harnesses, so every one measures the same tree the same way and stops Cue the same way (owned windows and the settings round trip are in settings-window.ps1).
# Contents: Tree (the processes under a root, without the speech worker unless asked), Snapshot (count, memory, threads and CPU seconds of that tree), Percentile, Start-PeakSampler and Stop-PeakSampler (the largest private byte count of the tree, sampled on a background runspace), Dump-Failure (what still runs under a failed run), Stop-Cue (end every Cue process, matched by name and product, and make sure they are gone).
# Usage: . "$PSScriptRoot\..\lib\proc.ps1" after win32.ps1 is loaded.

# Returns the process tree under a root id, leaving out the speech worker unless asked (the bench reports the worker separately through `Snapshot $id $true`; lifecycle must see it). Inputs: root process id, whether to keep the worker.
function Tree($rootId, [bool]$withWorker = $false) {
  $all = Get-CimInstance Win32_Process | Where-Object { $withWorker -or $_.CommandLine -notmatch "--speech-worker" } | Select-Object ProcessId, ParentProcessId
  $ids = @($rootId); $grew = $true
  while ($grew) {
    $kids = $all | Where-Object { $ids -contains $_.ParentProcessId -and $ids -notcontains $_.ProcessId } | ForEach-Object ProcessId
    $grew = [bool]$kids; $ids += $kids
  }
  Get-Process -Id $ids -ErrorAction SilentlyContinue
}

# Returns process count, memory, thread count and CPU seconds summed over the tree. Memory comes as raw bytes (PrivateBytes, WorkingSetBytes) and as MB to two decimals for display. Inputs: root process id, whether to keep the speech worker.
function Snapshot($rootId, [bool]$withWorker = $false) {
  $t = Tree $rootId $withWorker
  $private = [long](($t | Measure-Object PrivateMemorySize64 -Sum).Sum); $working = [long](($t | Measure-Object WorkingSet64 -Sum).Sum)
  [pscustomobject]@{
    Procs = @($t).Count
    PrivateBytes = $private
    WorkingSetBytes = $working
    PrivateMB = [math]::Round($private / 1MB, 2)
    WorkingSetMB = [math]::Round($working / 1MB, 2)
    Threads = ($t | ForEach-Object { $_.Threads.Count } | Measure-Object -Sum).Sum
    Cpu = ($t | Measure-Object CPU -Sum).Sum
  }
}

# Returns the pct-th percentile of a list, or $null when it is empty. Inputs: values, percentile 0-100.
function Percentile($values, $pct) { $s = @($values | Sort-Object); if (-not $s) { return $null }; $s[[math]::Min($s.Count - 1, [int][math]::Ceiling($pct / 100 * $s.Count) - 1)] }

# Starts sampling the tree's private bytes on a background runspace (one tree query, then 100 ms, again until stopped), so the sampling never delays the caller's own timing; any error in a sample stops the sampler. Inputs: root process id, whether to count the speech worker. Returns the sampler for Stop-PeakSampler.
function Start-PeakSampler($rootId, [bool]$withWorker) {
  $state = [hashtable]::Synchronized(@{ Run = $true; Peak = [long]0 })
  $ps = [powershell]::Create().AddScript({
    param($lib, $id, $w, $s)
    $ErrorActionPreference = "Stop"
    . $lib
    while ($s.Run) { $s.Peak = [math]::Max($s.Peak, (Snapshot $id $w).PrivateBytes); Start-Sleep -Milliseconds 100 }
  }).AddArgument($PSCommandPath).AddArgument($rootId).AddArgument($withWorker).AddArgument($state)
  [pscustomobject]@{ Ps = $ps; Handle = $ps.BeginInvoke(); State = $state }
}

# Stops a sampler from Start-PeakSampler, waits for its last sample and frees it; an error that stopped the sampler is rethrown. Input: the sampler. Returns the largest private byte count it saw.
function Stop-PeakSampler($sampler) {
  $sampler.State.Run = $false
  try { $null = $sampler.Ps.EndInvoke($sampler.Handle) } finally { $sampler.Ps.Dispose() }
  [long]$sampler.State.Peak
}

# Prints what still runs under Cue (processes, windows, log tail) for a run that failed. Inputs: a label line, the root process id.
function Dump-Failure($label, $rootId) {
  $label
  $ids = @(Tree $rootId | ForEach-Object Id)
  Get-CimInstance Win32_Process | Where-Object { $ids -contains $_.ProcessId } | ForEach-Object { "  {0} parent {1} {2}: {3}" -f $_.ProcessId, $_.ParentProcessId, $_.Name, ("$($_.CommandLine)" -replace '\s+', ' ' -replace '^(.{150}).+$', '$1') }
  "windows:"; [Win32]::WindowsOf([uint32[]]$ids) | ForEach-Object { "  $_" }
  $log = Join-Path $env:APPDATA "dev.cue.app\cue.log"; if (Test-Path $log) { "cue.log:"; Get-Content $log -Tail 15 | ForEach-Object { "  $_" } }
}

# Stops every process of that name whose exe says it is that product (Cue's exe carries ProductName "Cue"), so another program that happens to be named cue.exe is left alone, and waits up to 10 s until none of them is listed; throws "Cue did not exit within 10 s" when one remains. It polls the list instead of Wait-Process, which returns once a killed process has exited while Windows still lists it until its memory is torn down (100-200 ms for 1.5 GB). Inputs: process name and product name (the self-checks pass a stand-in's).
function Stop-Cue($name = "cue", $product = "Cue") {
  $ours = { Get-Process $name -ErrorAction SilentlyContinue | Where-Object { $_.Product -eq $product } }
  & $ours | Stop-Process -Force -ErrorAction SilentlyContinue
  $sw = [Diagnostics.Stopwatch]::StartNew()
  while (& $ours) {
    if ($sw.ElapsedMilliseconds -ge 10000) { throw "Cue did not exit within 10 s" }
    Start-Sleep -Milliseconds 50
  }
}
