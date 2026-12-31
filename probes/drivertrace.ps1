# Which driver holds a processor (C3HUNT; docs/topics/chapter3-play.md "What stops the mixer"): Windows' own trace of every
# interrupt and of the work drivers put off to after it, beside a run. Windows asks once for an administrator's consent; what runs
# with it is the part below "With an administrator's rights" alone: it starts that trace, waits, ends it, and goes.
#
#   powershell -NoProfile -File probes\drivertrace.ps1 -Start [-Minutes 30]   returns once the trace runs
#   powershell -NoProfile -File probes\drivertrace.ps1 -Stop                  returns once the file is whole
#   python probes\drivertrace.py <tag>                                        who held which processor at the stops of the run's log
#   python probes\drivertrace.py --windows 17:43:20-17:43:29=pictures ...     each window (UTC) by driver
#
# The file, Work\tmp\drivertrace\kernel.etl, holds the last 4 GB (some minutes): stop soon after a stop of the sound. Delete it after.
param([switch]$Start, [switch]$Stop, [int]$Minutes = 30, [string]$Elevated = '')
$ErrorActionPreference = 'Stop'

if ($Elevated) {
  # With an administrator's rights. $Elevated: the folder to write to.
  $said = Join-Path $Elevated 'said.txt'; $end = Join-Path $Elevated 'stop'; $name = 'NT Kernel Logger'
  try {
    $out = & logman.exe start $name -p 'Windows Kernel Trace' '(process,img,dpc,isr)' -o (Join-Path $Elevated 'kernel.etl') -ets -ct perf -bs 1024 -nb 64 256 -f bincirc -max 4096 2>&1
    if ($LASTEXITCODE -ne 0) { Set-Content $said "failed: $out"; exit 1 }
    Set-Content $said 'runs'
    $until = (Get-Date).AddMinutes($Minutes)
    while (-not (Test-Path $end) -and (Get-Date) -lt $until) { Start-Sleep -Milliseconds 500 }
    $out = & logman.exe stop $name -ets 2>&1
    Set-Content $said $(if ($LASTEXITCODE -eq 0) { 'ended' } else { "failed to end: $out" })
  } catch { Set-Content $said "failed: $_" }
  exit
}

. (Join-Path $PSScriptRoot 'paths.ps1')
$folder = Join-Path $Root 'Work\tmp\drivertrace'; $said = Join-Path $folder 'said.txt'; $end = Join-Path $folder 'stop'
function Wait-Said([string]$what, [int]$seconds) {
  for ($i = 0; $i -lt 2 * $seconds; $i++) {
    $now = if (Test-Path $said) { "$(Get-Content $said -Raw)".Trim() } else { '' }
    if ($now -eq $what) { return $true }
    if ($now -like 'failed*') { Write-Host $now; return $false }
    Start-Sleep -Milliseconds 500
  }
  Write-Host "no '$what' in $seconds s"; return $false
}
if ($Start) {
  if ((Get-PSDrive $Root.Substring(0, 1)).Free -lt 25GB) { Write-Host 'under 25 GB free'; exit 1 }
  New-Item -ItemType Directory -Force $folder | Out-Null
  Get-ChildItem $folder -File | Where-Object Name -In 'said.txt', 'stop', 'kernel.etl' | Remove-Item -Force
  $all = "-NoProfile -ExecutionPolicy Bypass -File `"$PSCommandPath`" -Minutes $Minutes -Elevated `"$folder`""
  try { Start-Process powershell.exe -Verb RunAs -WindowStyle Hidden -ArgumentList $all } catch { Write-Host "not granted: $($_.Exception.Message)"; exit 2 }
  if (-not (Wait-Said 'runs' 30)) { exit 1 }
  Write-Host "the trace runs, $Minutes minutes at most"
} elseif ($Stop) {
  Set-Content $end 'stop'
  if (-not (Wait-Said 'ended' 90)) { exit 1 }
  Write-Host ('kernel.etl: {0:N0} MB' -f ((Get-Item (Join-Path $folder 'kernel.etl')).Length / 1MB))
} else { Write-Host '-Start or -Stop'; exit 1 }
