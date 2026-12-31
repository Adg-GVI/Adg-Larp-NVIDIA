# One benchmark run (docs/topics/benchmark.md): the built-in benchmark (Addons/benchmark) flies the same path through the
# chosen spots (VICTORY_BENCH), the host times every segment and logs `bench: result` lines, writes
# Logs\bench-<tag>-segments.csv and -frames.csv, and ends the game 3 s after the benchmark ends
# (VICTORY_BENCH_EXIT=1). Built by Build.ps1 and run by Run.ps1 (its own cache and data copies in
# Work\, the same save every run). The game starts by itself (VICTORY_AUTOSTART=1) and needs neither
# the window in front nor input.
#
#   powershell -NoProfile -File probes\Run-Bench.ps1 -Tag bench1
#   powershell -NoProfile -File probes\Run-Bench.ps1 -Tag bench2 -Spots downtown,beach -Phases look,circle -Passes 2
#   powershell -NoProfile -File probes\Run-Bench.ps1 -Tag bench3 -Clock 17:30 -Weather rain -Shots
#   powershell -NoProfile -File probes\Run-Bench.ps1 -Tag c3bench1 -TargetDir Work\target-c3bench -NoBuild -Shots
#
# -Spots: 'all' or slugs / 1-based numbers, comma-separated (spots.rs: downtown, industrial,
#   airport, suburbs-north, suburbs-south, key-lento, hamlet, marsh, stone-hills, beach).
# -Phases: some of settle, look, route, climb, circle, dash, or all (by default the world's: street level in the real one,
#   all in the clean one; flown in that order).
# -Passes: the whole plan this many times (1-20).
# -Clock HH:MM / -Weather <name>: what the benchmark holds (VICTORY_BENCH_CLOCK, default 13:00;
#   VICTORY_BENCH_WEATHER, default clear). The loaded save's clock (VICTORY_CLOCK) is set to
#   the same time, so the host's hold after a load does not undo the benchmark's.
# -Shots: a picture of the window's own content (PrintWindow, no focus needed) at about the middle
#   of each segment but travel, in Logs\bench-<tag>-shots\bench-<seq>-<spot>-<phase>.png. The
#   host cannot save frames in a release build (its capture is diagnostics-only); these shots are
#   timed from the log as it is read (to ~1 s), for looking, not for measuring.
# -NoPanel: without the benchmark's own panel (benchhud.rs) and the F3 stats on the picture, for pictures compared pixel by pixel.
# Frame generation is off in every bench run (the user, 2026-12-11; LARP_FRAME_GENERATION wins over the run's
#   settings copy); -FG leaves it to the settings.
# -Extra: more switches ('A=1;B=2'), passed on.
# -DataBase: another folder of saves and settings to begin from (Run.ps1 copies it over the run's own).
# -World real|clean (VICTORY_BENCH_WORLD, C3BENCH 2026-12-06): real (the default) leaves traffic,
#   parked vehicles and people to the game and flies the street-level phases (settle, look, route)
#   unless -Phases names others; clean is the deterministic one: no traffic, parked cars or people,
#   all phases. Runs of the two worlds are not compared (docs/topics/benchmark.md "Real and clean").
# -TargetDir (default target, the play build) holds release\larp.exe, which needs the NVIDIA
#   profile's setting for its path (Run.ps1 refuses without it); -NoBuild runs the exe as it is.
# -Cuts (C3SIXTY round 5): larp's cuts one state a pass, in order, e.g.
#   -Passes 4 -Cuts none,marks+feed,marks+feed,none (LARP_SIXTY_CUTS=passes:..., states none, marks,
#   feed, marks+feed); read with `runlog.py sixty-passes <tag>` (docs/topics/core3-sixty.md).
# -Windows (C3READY): with -Cuts, the states change every 5 s inside each pass instead, each pass beginning one state
#   further on (LARP_SIXTY_CUTS=windows:..., LARP_SIXTY=2); the frame table's `cuts` column has each frame's bits. Read
#   with `runlog.py windows <tag> [lead [settle ms]]`; a state named twice in a row is held 10 s (for one whose change costs time). Two like passes differ by ~1.8 ms; with three states in 7 passes it shows ~1.5 (docs/topics/benchmark.md).
# -Flavor tracy (C3MAP): runs <TargetDir>\tracy\larp.exe, the Tracy client build (`cargo build
#   --profile tracy -p larp --features tracy`, built beforehand: pass -NoBuild).
# -CpuTrace <seconds> (C3CPU): Windows' kernel trace beside the run (Run.ps1), with LARP_SIXTY and LARP_JOBS in -Extra.
# -CacheDir <folder> (C3CPU): another cache than Work\cache-bench, with its folder `pipelines` made beforehand: an
#   empty one is a first launch, which holds the title at its menu for its pipelines; -Hold <seconds> more to wait for it.
# -Live (C3LIVE): the flight can be watched and measured as it runs (Run.ps1 -Live); the benchmark keeps every input for itself.
#   Only dev builds have the live line: it takes -Flavor devrel (Build.ps1 -Dev -Full, a release build's speed) or, if given, quick (-Dev).
# -Tracy <phase>:<seconds>[:<pass>] (C3MAP): at the first segment of that phase (of that pass, by
#   default 1) tracy-capture (<deps>\tracy-0.14.1) records that many seconds into
#   Work\tmp\<tag>.tracy; read with tracy-csvexport (docs/topics/core3-sixty.md "The frame's map").
param([Parameter(Mandatory = $true)][string]$Tag, [string]$Spots = 'all', [string]$Phases = '', [int]$Passes = 1,
      [string]$Clock = '', [string]$Weather = '', [switch]$Shots, [switch]$NoPanel, [string]$Extra = '',
      [ValidateSet('real', 'clean')][string]$World = 'real',
      [string]$TargetDir = '', [switch]$NoBuild, [string]$Cuts = '',
      [ValidateSet('release', 'tracy', 'devrel', 'quick')][string]$Flavor = 'release', [string]$Tracy = '', [switch]$PresentMon, [int]$CpuTrace = 0, [switch]$FG, [switch]$Windows, [string]$DataBase = '',
      [string]$CacheDir = '', [int]$Hold = 0, [switch]$Live)
. (Join-Path $PSScriptRoot 'paths.ps1')
$TargetDir = Resolve-Ours $TargetDir
if ($Live -and $Flavor -eq 'release') { $Flavor = 'devrel' }
$dev = $Flavor -in 'devrel', 'quick'
if ($Live) {
  $there = Join-Path $(if ($TargetDir) { $TargetDir } else { "$Root\target" }) "$Flavor\larp.exe"
  if (-not $dev -or ($NoBuild -and -not ((Test-Path $there) -and (Test-DevExe $there)))) {
    Write-Host "no run: -Live needs a dev build, and $there is none (without -NoBuild it is built; -Flavor quick takes that of Build.ps1 -Dev)"; exit 1
  }
}
# (Not 'Stop': cargo writes its progress to stderr, which Windows PowerShell turns into errors,
# and Build.ps1 runs in this session: run benchs1 stopped at "Compiling" with no build.)
$ErrorActionPreference = 'Continue'
$plan = $Spots.Trim()
if ($Phases.Trim()) { $plan = "$plan/$($Phases.Trim())" }
if ($Passes -lt 1 -or $Passes -gt 20) { Write-Host "-Passes ${Passes}: 1 to 20"; exit 1 }
if ($Passes -gt 1) { $plan = "$plan*$Passes" }
if ($plan -match '[;="]') { Write-Host "the plan '$plan' may not hold ; = or `""; exit 1 }
# The wait (a ceiling: the run ends itself after the benchmark): 300 s to load and start (the benchmark starts on the host's go: in play and no pipeline building for 2 s; 180 s after its own start at most), per stop the flight (90 s at most) plus 30 s for the teleport and the landing's 5 s check, 30 s spare.
# Phase lengths from the benchmark (bench.rs); route depends on the spot: its most, 25 s.
$secs = @{ settle = 5; look = 10; route = 25; climb = 12; circle = 28; dash = 10 }
# (The real world's default: the street-level phases; bench.rs World::default_phases.)
$names = if ($Phases.Trim()) { @($Phases -split ',' | ForEach-Object { $_.Trim().ToLower() } | Where-Object { $_ }) } elseif ($World -eq 'real') { @('settle', 'look', 'route') } else { @($secs.Keys) }
if ($names -contains 'all') { $names = @($secs.Keys) }
$flight = 0
foreach ($n in $names) {
  if (-not $secs.ContainsKey($n)) { Write-Host "no phase '$n' (settle, look, route, climb, circle, dash)"; exit 1 }
  $flight += $secs[$n]
}
$stops = if ($Spots.Trim() -eq '' -or $Spots.Trim() -eq 'all') { 10 } else { @($Spots -split ',' | Where-Object { $_.Trim() }).Count }
$wait = 300 + ($flight + 30) * $stops * $Passes + 30
# (larp queues every pipeline of earlier runs before the title starts; 600 s more for it.)
$wait += 600 + $Hold
$out = "$Root\Logs\bench-$Tag"
$set = "VICTORY_BENCH=$plan;VICTORY_BENCH_EXIT=1;VICTORY_AUTOSTART=1;VICTORY_BENCH_OUT=$out;VICTORY_BENCH_WORLD=$World"
if (-not $FG) { $set = "$set;LARP_FRAME_GENERATION=off" }
# The benchmark's panel on the picture (benchhud.rs) shows in every run, with -Shots too (the user, 2026-12-10).
if ($NoPanel) { $set = "$set;VICTORY_BENCH_HUD=0" }
if ($Clock) { $set = "$set;VICTORY_BENCH_CLOCK=$Clock" }
if ($Weather) { $set = "$set;VICTORY_BENCH_WEATHER=$Weather" }
if ($Cuts) {
  $states = @($Cuts -split ',' | ForEach-Object { $_.Trim() } | Where-Object { $_ })
  # A state: none, or marks, feed, jobs (C3SIXTY round 11), defer (C3DEFER), runs (C3RUNS), close, long, pace, picture (C3PICTURE), or a port's word (docs/topics/dropit-ports.md) joined by '+'.
  $bad = @($states | Where-Object { $_ -ne 'none' -and @($_ -split '\+' | ForEach-Object { $_ -replace '^-', '' } | Where-Object { $_ -notin @('marks', 'feed', 'jobs', 'defer', 'runs', 'close', 'long', 'pace', 'picture', 'pass', 'quick', 'slabs', 'ahead', 'place', 'order', 'side', 'wake', 'denorm', 'join', 'bind', 'locks', 'lean', 'stream', 'audio', 'tex', 'sweep', 'waits', 'rtwaits', 'objplace', 'level', 'ready', 'lmb', 'base', 'bv', 'weigh', 'boost', 'rtread', 'gap', 'binder', 'plain', 'spans', 'diff', 'slots', 'held', 'xma', 'reverb', 'opus', 'scratch', 'still', 'blocks', 'near', 'rtpool', 'now', 'v9', 'clwb', 'pieces', 'warm', 'once', 'depth', 'sig', 'readers', 'surplus', 'holds', 'apart', 'native', 'tallies', 'persist', 'rest', 'steps', 'roots', 'sides', 'halves', 'compute', 'heavy', 'second', 'bytitle', 'rtjoin', 'fullturn', 'rttops', 'rtkeep', 'rtsame', 'rtsuncopy', 'bvhhead', 'grouponce', 'groupall') }).Count -gt 0 })
  if ($bad.Count -gt 0) { Write-Host "-Cuts states are none, or marks, feed, jobs, defer, runs, close, long, pace, picture, pass, quick, slabs, ahead, place, order, side, wake, denorm, join, bind, locks, lean, stream, audio, tex, sweep, waits, rtwaits, objplace, level, ready, lmb, weigh, boost, rtread, gap, binder, plain, spans, diff, slots, held, xma, reverb, opus, scratch, still, blocks, near, rtpool, clwb, pieces, warm, once, depth, sig, readers, surplus, holds, apart, native, tallies, persist, rest, steps, roots, sides, halves, compute, heavy, second, bytitle, rtjoin, fullturn, rttops, rtkeep, rtsame, rtsuncopy, bvhhead, grouponce, groupall, or now (the default ones), base (those without C3BV's), bv (C3BV's) and v9 (C3V9's), joined by '+' (a word with '-' in front is taken away): '$Cuts'"; exit 1 }
  if (-not $Windows -and $states.Count -ne $Passes) { Write-Host "-Cuts names $($states.Count) states for $Passes passes (one a pass)"; exit 1 }
  if ($Windows) { $set = "$set;LARP_SIXTY=2;LARP_SIXTY_CUTS=windows:$($states -join ',')" } else { $set = "$set;LARP_SIXTY_CUTS=passes:$($states -join ',')" }
}
if ($Extra) { $set = "$set;$Extra" }
Remove-Item "$out-segments.csv", "$out-frames.csv" -ErrorAction SilentlyContinue
$began = Get-Date
Write-Host "world $World, plan '$plan': $stops stops x $Passes passes, flight $flight s a stop; wait $wait s"
$log = "$Root\Logs\probe-$Tag.log"
$job = $null
$tjob = $null
if ($Tracy) {
  $tp = $Tracy -split ':'
  if ($tp.Count -lt 2 -or -not $secs.ContainsKey($tp[0])) { Write-Host "-Tracy is <phase>:<seconds>[:<pass>]: '$Tracy'"; exit 1 }
  $tpass = if ($tp.Count -ge 3) { [int]$tp[2] } else { 1 }
  $tfile = "$Root\Work\tmp\$Tag.tracy"
  Remove-Item $tfile -ErrorAction SilentlyContinue
  $tjob = Start-Job -ArgumentList $log, $tp[0], [int]$tp[1], $tpass, $tfile, ($wait + 600), "$Deps\tracy-0.14.1\tracy-capture.exe" -ScriptBlock {
    param($log, $phase, $seconds, $pass, $file, $most, $capture)
    $began = Get-Date; $pos = 0; $carry = ''
    while (((Get-Date) - $began).TotalSeconds -lt $most) {
      Start-Sleep -Milliseconds 250
      if (-not (Test-Path $log) -or (Get-Item $log).LastWriteTime -lt $began) { continue }
      $hit = $false
      try {
        $fs = [IO.File]::Open($log, 'Open', 'Read', 'ReadWrite')
        if ($fs.Length -gt $pos) {
          $fs.Seek($pos, 'Begin') | Out-Null
          $sr = New-Object IO.StreamReader $fs
          $chunk = $carry + $sr.ReadToEnd(); $pos = $fs.Length
          $cut = $chunk.LastIndexOf("`n")
          if ($cut -ge 0) { $lines = $chunk.Substring(0, $cut) -split "`n"; $carry = $chunk.Substring($cut + 1) } else { $lines = @(); $carry = $chunk }
          foreach ($l in $lines) { if ($l -match "bench: segment \d+ $pass \S+ $phase ") { $hit = $true } }
        }
        $fs.Dispose()
      } catch {}
      if ($hit) {
        & $capture -o $file -a 127.0.0.1 -s $seconds -f 2>&1 | Select-Object -Last 3
        return
      }
    }
    'tracy: the phase never began'
  }
}
if ($Shots) {
  $folder = "$out-shots"
  if (Test-Path $folder) { Get-ChildItem $folder -Filter 'bench-*.png' | ForEach-Object { [IO.File]::Delete($_.FullName) } }
  New-Item -ItemType Directory -Force $folder | Out-Null
  $game = 'larp'
  # (Its path too: in c3raw2 another session's larp.exe ran while this run waited for the lock: 0 shots.)
  $ours = Join-Path $(if ($TargetDir) { $TargetDir } else { "$Root\target" }) "$Flavor\larp.exe"
  $job = Start-Job -ArgumentList $log, $folder, ($wait + 7200), $game, $ours -ScriptBlock {
    param($log, $folder, $most, $game, $ours)
    Add-Type -AssemblyName System.Drawing
    Add-Type @'
using System; using System.Runtime.InteropServices;
public static class BenchShot {
  [StructLayout(LayoutKind.Sequential)] public struct RECT { public int L, T, R, B; }
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out RECT r);
  [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
  [DllImport("user32.dll")] public static extern bool PrintWindow(IntPtr h, IntPtr dc, uint flags);
}
'@
    [BenchShot]::SetProcessDPIAware() | Out-Null
    $began = Get-Date
    $pos = 0; $carry = ''; $due = @(); $gameId = $null; $seg = ''; $segEnd = $began; $segTurn = ''
    while (((Get-Date) - $began).TotalSeconds -lt $most) {
      Start-Sleep -Milliseconds 250
      # The game's own process: a victory.exe started after this job, with a window. (C2METER
      # round 3: in rb3 another session's windowless `victory translate` ran while this run waited
      # for the build lock; the job took it for the game and ended when it did: 0 shots.)
      if ($gameId) {
        $p = Get-Process -Id $gameId -ErrorAction SilentlyContinue
        if (-not $p) { break }
      } else {
        $p = Get-Process $game -ErrorAction SilentlyContinue | Where-Object {
          try { $_.Path -ieq $ours -and $_.StartTime -ge $began.AddSeconds(-5) -and $_.MainWindowHandle -ne [IntPtr]::Zero } catch { $false }
        } | Select-Object -First 1
        if ($p) { $gameId = $p.Id }
      }
      if (-not (Test-Path $log) -or (Get-Item $log).LastWriteTime -lt $began) { continue }
      try {
        $fs = [IO.File]::Open($log, 'Open', 'Read', 'ReadWrite')
        if ($fs.Length -lt $pos) { $pos = 0; $carry = '' }
        if ($fs.Length -gt $pos) {
          $fs.Seek($pos, 'Begin') | Out-Null
          $sr = New-Object IO.StreamReader $fs
          $chunk = $carry + $sr.ReadToEnd()
          $pos = $fs.Length
          $cut = $chunk.LastIndexOf("`n")
          if ($cut -ge 0) { $lines = $chunk.Substring(0, $cut) -split "`n"; $carry = $chunk.Substring($cut + 1) } else { $lines = @(); $carry = $chunk }
          foreach ($l in $lines) {
            if ($l -match 'bench: segment (\d+) \d+ (\S+) (\S+) ([\d.]+)') {
              $seg = ('bench-{0}-{1}-{2}' -f $Matches[1], $Matches[2], $Matches[3])
              $segEnd = if ($Matches[3] -ne 'travel') { (Get-Date).AddSeconds([double]$Matches[4]) } else { $began }
              $segTurn = ''
              if ($Matches[3] -ne 'travel') { $due += [pscustomobject]@{ At = (Get-Date).AddSeconds([double]$Matches[4] / 2); Name = $seg; Seg = $true } }
            }
          }
        }
        $fs.Dispose()
      } catch {}
      $now = Get-Date
      foreach ($d in @($due | Where-Object { $_.At -le $now })) {
        if ($p) {
          try {
            $r = New-Object BenchShot+RECT
            [BenchShot]::GetWindowRect($p.MainWindowHandle, [ref]$r) | Out-Null
            $w = $r.R - $r.L; $h = $r.B - $r.T
            if ($w -gt 0 -and $h -gt 0) {
              $bmp = New-Object System.Drawing.Bitmap $w, $h
              $g = [System.Drawing.Graphics]::FromImage($bmp)
              $dc = $g.GetHdc()
              try { [BenchShot]::PrintWindow($p.MainWindowHandle, $dc, 2) | Out-Null } finally { $g.ReleaseHdc($dc) }
              $shot = if ($d.Seg -and $segTurn) { "$($d.Name)-$segTurn" } else { $d.Name }
              $bmp.Save((Join-Path $folder "$shot.png"))
              $g.Dispose(); $bmp.Dispose()
            }
          } catch {}
        }
      }
      $due = @($due | Where-Object { $_.At -gt $now })
    }
  }
}
# The loaded save's clock (VICTORY_CLOCK) is the benchmark's own: the host holds far moves of the
# clock for 30 s after a load, and in run benchs1 (VICTORY_CLOCK 17:30) it held the benchmark's
# 13:00 ("clock: setter 13:00:00 at 14.7 s after the load ... held"); the world stayed 17:31.
$benchClock = if ($Clock) { $Clock } else { '13:00' }
try {
  $dir = if ($TargetDir) { $TargetDir } else { "$Root\target" }
  if (-not $NoBuild) {
    & (Join-Path $PSScriptRoot 'Build.ps1') -TargetDir $dir -Who "Run-Bench $Tag" -Dev:$dev -Full:($Flavor -eq 'devrel')
    if ($LASTEXITCODE -ne 0) { Write-Host 'build failed: no run'; exit 1 }
  }
  $exe = Join-Path $dir "$Flavor\larp.exe"
  $set = "$set;VICTORY_CLOCK=$benchClock"
  $data = if ($DataBase) { @{ DataBase = $DataBase } } else { @{} }
  $cache = @{}; if ($CacheDir) { $cache.CacheDir = $CacheDir }
  & (Join-Path $PSScriptRoot 'Run.ps1') -Tag $Tag -Exe $exe -Extra $set -Wait $wait -Bench -Live:$Live -PresentMon:$PresentMon -CpuTrace $CpuTrace @data @cache
  $code = $LASTEXITCODE
} finally {
  if ($job) { Wait-Job $job -Timeout 30 | Out-Null; Stop-Job $job -ErrorAction SilentlyContinue; Remove-Job $job -Force -ErrorAction SilentlyContinue }
  if ($tjob) {
    Wait-Job $tjob -Timeout 60 | Out-Null
    Receive-Job $tjob -ErrorAction SilentlyContinue | ForEach-Object { Write-Host "tracy-capture: $_" }
    Stop-Job $tjob -ErrorAction SilentlyContinue; Remove-Job $tjob -Force -ErrorAction SilentlyContinue
    if (Test-Path $tfile) { Write-Host ("tracy: {0} ({1:N0} MB)" -f $tfile, ((Get-Item $tfile).Length / 1MB)) }
  }
}
# C3HUNT. Device loss while closing a completed benchmark invalidates that run too.
if ($code -eq 4) {
  Write-Host "benchmark invalid: device loss interlock, see Work\device-lost.txt"
  exit 4
}
# (The message, not the target: the log's target names carry colour codes.)
# (This run's log: one refused before its launch leaves an older one of the same tag.)
$ended = (Test-Path $log) -and (Get-Item $log).LastWriteTime -gt $began -and (Select-String -Path $log -Pattern 'summary run plan=' -SimpleMatch -Quiet)
if ($ended) {
  Write-Host "benchmark ended: $out-segments.csv, $out-frames.csv"
  if ($Shots) { Write-Host ("shots: {0} in $out-shots" -f @(Get-ChildItem "$out-shots" -Filter 'bench-*.png' -ErrorAction SilentlyContinue).Count) }
  Write-Host "python probes\runlog.py bench $Tag"
  exit 0
}
Write-Host "no benchmark summary in the log (run exit $code)"
Write-Host "python probes\runlog.py bench $Tag"
exit 1
