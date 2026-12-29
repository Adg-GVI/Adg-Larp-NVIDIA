# The first benchmarks on a processor of 24 threads or more (docs/topics/core3-cpu.md "Two halves"): what of larp's cuts built for one is
# worth turning on. Each step is one run of about 6 minutes at suburbs-south; read it before the next.
#
#   powershell -NoProfile -File probes\New-Cpu.ps1 -Step check                          what the PC is and how it is set; no run
#   powershell -NoProfile -File probes\New-Cpu.ps1 -Step place                          the threads' places: sides, halves, companions
#   powershell -NoProfile -File probes\New-Cpu.ps1 -Step chains -Best now+sides          the longest lists: recorded on a second thread
#                                                                                        (long), the ready ones first (ready)
#   powershell -NoProfile -File probes\New-Cpu.ps1 -Step binds -Best now+long+sides     Darner's draws and the card's waits on top of the best
#   powershell -NoProfile -File probes\New-Cpu.ps1 -Step lists -Best now+long+sides    the title's many lists (odd passes) against the
#                                                                                        joined ones: fewer, but the longest is longer
#   powershell -NoProfile -File probes\New-Cpu.ps1 -Step pool -Best now+long+sides -Workers 8    the title's second job pool with 8 workers
#                                                                                        (5, its own, in a run of its own to compare)
#   powershell -NoProfile -File probes\New-Cpu.ps1 -Step forms -Best now+long+sides    mesh programs as vertex programs (the regular
#                                                                                        form) against mesh programs (second)
#   powershell -NoProfile -File probes\New-Cpu.ps1 -Step flights -Best now+long+sides  two frames in flight, 20 s by turns: the card's
#                                                                                        work on one frame beside the next one's recording
#
# -More 'NAME=value;...': beside a step's own settings, such as LARP_UPSCALER_SCALE=0.5: more pixels, for a step whose card should be the limit.
# -TargetDir, -CacheDir: as Run-Bench.ps1's. -Any: also on a processor of fewer threads (to try the script itself).
param([Parameter(Mandatory = $true)][ValidateSet('check', 'place', 'chains', 'binds', 'lists', 'pool', 'forms', 'flights')][string]$Step, [string]$Best = 'now',
      [string]$TargetDir = 'target', [string]$CacheDir = '', [string]$Tag = 'newcpu', [switch]$Any, [string]$More = '',
      [ValidateSet(5, 6, 7, 8)][int]$Workers = 5)
$cpu = Get-CimInstance Win32_Processor
$threads = ($cpu | Measure-Object NumberOfLogicalProcessors -Sum).Sum
$ram = Get-CimInstance Win32_PhysicalMemory | Select-Object -First 1
$plan = (powercfg /getactivescheme) -replace '.*\((.*)\).*', '$1'
Write-Host "$($cpu.Name.Trim()): $threads threads; memory at $($ram.ConfiguredClockSpeed) MT/s; power plan: $plan"
# (On other plans AMD's driver may put one half to sleep while a game runs. By its number: the name is in Windows' language.)
if ((powercfg /getactivescheme) -notmatch '8c5e7fda-e8bf-4a96-9a85-a6e23a8c635c') { Write-Host 'the power plan is not High performance: one half of the processor may sleep while the game runs' }
if ($threads -lt 24 -and -not $Any) { Write-Host 'fewer than 24 threads: these steps are for more'; exit 1 }
if ($Step -eq 'check') { exit 0 }

function Start-Bench([string]$name, [string]$cuts, [string]$extra) {
  $more = @{}
  if ($CacheDir) { $more.CacheDir = $CacheDir }
  $set = 'LARP_NATIVE_CHECK=lead;LARP_APITIME=0;VICTORY_WINDOW_FRONT=1'
  if ($extra) { $set = "$set;$extra" }
  if ($More) { $set = "$set;$More" }
  & "$PSScriptRoot\Run-Bench.ps1" -Tag $name -Spots suburbs-south -Phases 'settle,look' -Passes 12 -Windows -Cuts $cuts -Shots -NoBuild -TargetDir $TargetDir -Extra $set @more
  Write-Host "read: python probes\runlog.py windows $name; python probes\runlog.py summary $name"
}

switch ($Step) {
  'place' { Start-Bench "$Tag-place" 'now,now+sides,now+halves,now+long+sides' '' }
  # (heavy took side's place on 16 threads, where highest threads took processors from the jobs: here there are some to spare.)
  'chains' { Start-Bench "$Tag-chains" "$Best,$Best+long,$Best+ready,$Best+long+ready,$Best+long+side" '' }
  'binds' { Start-Bench "$Tag-binds" "$Best,$Best+roots+compute+steps,$Best+waits+rtwaits" '' }
  # (By pass, not every 5 s: a state for the whole run, and the title's own code written over in the even passes.)
  'lists' {
    Start-Bench "$Tag-lists" $Best 'LARP_TITLE_LISTS=title;LARP_TITLE_TUNE=passes:|50403a0=xc3'
    Write-Host "and: python probes\tunepairs.py $Tag-lists"
  }
  # (Its workers are made as the title starts, so it cannot change inside a run: two runs' first states compared, and only 5 ms or more
  # trusted, which is what runs of one program differ by.)
  'pool' { Start-Bench "$Tag-pool$Workers" "$Best,$Best+waits" "LARP_JOB_WORKERS=$Workers" }
  # (The old form's pipelines are made as they are first asked for: read it from the pass on where `not_yet` is 0.)
  'forms' { Start-Bench "$Tag-forms" "$Best,$Best+second" 'LARP_SECOND_FORM=mesh:mesh' }
  'flights' {
    Start-Bench "$Tag-flights" $Best 'LARP_SIXTY_FLIGHTS=turns'
    Write-Host "and: python probes\runlog.py sixty $Tag-flights (its states flights=1 and flights=2)"
  }
}
