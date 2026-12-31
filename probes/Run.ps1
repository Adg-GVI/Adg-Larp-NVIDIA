# One unattended larp run on the user's game, for the benchmark and A/B pairs
# (docs/topics/benchmark.md "Core 3", docs/topics/core3-additions.md "Benchmark"). Larp's runtime set-up as
# probes\Play.ps1 has it (the Agility SDK 620 beside the exe, the replacement shaders, DLSS and
# Streamline, DRED), and the run's hygiene:
# - its own cache: -CacheDir (default Work\cache-bench), copied once from the
#   user's play cache Cache, which a run never touches;
# - its own data: -DataDir (default Work\data-bench), put back before every run
#   from -DataBase (default Work\data-bench-base, copied once from
#   Data): every run starts from the same save and settings, whatever the
#   last run autosaved;
# - VICTORY_NO_CRASH_DIALOG=1 (a crashed larp ends instead of waiting on Windows' dialog) and
#   VICTORY_WINDOW_FRONT=1 (a window behind others is presented at 33.3 ms on this PC; -NoFront
#   leaves it);
# - the NVIDIA profile's setting for this exe's path (`larp.exe nvprofile` must say it is set: two
#   runs without it lost the device); no launch while Work\device-lost.txt exists;
# - the build lock for the whole run, held while no victory, larp, cargo or rustc runs.
# The log (stderr and stdout together) is Logs\probe-<Tag>.log, for runlog.py. The run
# ends when larp ends, at -Wait seconds, when the log has not grown for -Stall seconds (a hang), or
# at a removed device (then Work\device-lost.txt is written). C3CPU: and where it is no use: the display
# changed under the game (a remote session connecting: in c3bv6 and c3cpu1 the card stood within half a minute),
# or the picture was held at Present for 20 s (c3rr1, c3cpu1). It starts none while a Parsec session is open:
# it waits for its end (at most -LockWait).
#
#
# -Live (C3LIVE): the run can be watched and played while it goes, by its tag (docs/topics/live.md "In your own runs").
#   Dev builds alone can (Build.ps1 -Dev, or -Dev -Full for a release build's speed): with any other exe there is no launch.
# -PresentMon (C3SHOWN): PresentMon 2.6.1 (Intel's, <deps>\tools\presentmon) records larp's
# frames to the screen (generated ones included) into Logs\presentmon-<Tag>.csv, started
# once larp runs. It needs administrator rights: Windows asks once a run (the user answers).
# `python probes\runlog.py presentmon <Tag>` cuts it by bench segment.
#
# -CpuTrace <seconds> (C3CPU): Windows' kernel trace of the processors (Trace-Cpu.ps1) for that long, from the run's line
# "sixty jobs: events begin" (LARP_JOBS), into Logs\cputrace-<Tag>.etl. It needs administrator rights: Windows asks
# once, before the game starts (the user answers; without a yes the run goes on without the trace). `Trace-Cpu.ps1 -Ask
# -Tag <Tag> -Seconds <n>` asks beforehand; the recorder then waits, two hours at most, and the run asks no more.
#
# -ClassicConsole (C3OPEN): larp as the only program of a classic console window (conhost), as after a double click
# on Windows 10: that window then counts as larp's own (probes\focusflip.py puts it in front).
#
#   powershell -NoProfile -File probes\Run.ps1 -Tag c3x -Exe Work\target-c3bench\release\larp.exe -Wait 600
param([Parameter(Mandatory = $true)][string]$Tag, [Parameter(Mandatory = $true)][string]$Exe,
      [int]$Wait = 900, [int]$Stall = 180, [string]$Extra = '', [switch]$Live, [switch]$NoFront, [switch]$Bench, [switch]$PresentMon, [switch]$ClassicConsole, [int]$CpuTrace = 0,
      [string]$Game = '',
      [string]$CacheDir = '', [string]$DataDir = '', [string]$DataBase = '',
      [int]$LockWait = 7200)
. (Join-Path $PSScriptRoot 'paths.ps1')
. (Join-Path $PSScriptRoot 'crash-evidence.ps1')
if (-not $Game) { $Game = Find-Game }
$Exe = Resolve-Ours $Exe; $CacheDir = Resolve-Ours $CacheDir; $DataDir = Resolve-Ours $DataDir; $DataBase = Resolve-Ours $DataBase
if (-not $CacheDir) { $CacheDir = "$Root\Work\cache-bench" }
if (-not $DataDir) { $DataDir = "$Root\Work\data-bench" }
if (-not $DataBase) { $DataBase = "$Root\Work\data-bench-base" }
$lock = "$Root\Work\build.lock"
$locklog = "$Root\Logs\build-lock.log"
$lost = "$Root\Work\device-lost.txt"
# Our own words, then Windows' for the two removals (0x887A0005, 0x887A0006): a run may write only those,
# and was called finished then.
$gonePattern = Get-LarpDeviceLossPattern
$log = "$Root\Logs\probe-$Tag.log"
$who = "Run.ps1 ${Tag}: $Exe"
foreach ($play in "$Root\Cache", "$Root\Data") {
  if ($CacheDir.TrimEnd('\') -ieq $play -or $DataDir.TrimEnd('\') -ieq $play -or $DataBase.TrimEnd('\') -ieq $play) {
    Write-Host "not on the user's own ${play}: a run has its own copy"; exit 1
  }
}
if (-not (Test-Path $Exe)) { Write-Host "no ${Exe}: no run"; exit 1 }
if ($Live -and -not (Test-DevExe $Exe)) { Write-Host "no run: -Live needs a dev build, and $Exe is none (probes\Build.ps1 -Dev, with -Full for frame times)"; exit 1 }
if (Test-Path $lost) {
  Write-Host 'NO LAUNCH: a run removed the host device and its cause is not fixed yet:'
  Get-Content $lost | Write-Host
  exit 4
}
$freeGb = (Get-PSDrive E).Free / 1GB
Write-Host ("E: free {0:N1} GB" -f $freeGb)
if ($freeGb -lt 20) { Write-Host 'under 20 GB free on E: no run (CLAUDE.md)'; exit 3 }
# The driver's shader heap setting for this path (docs/topics/core3.md "Building and running").
# C3HUNT: a reduced process environment can omit the Windows application data path used by NVAPI.
# Then even a configured profile looks absent. Restore the standard path for this run and its children.
if (-not $env:ALLUSERSPROFILE) {
  $common = [Environment]::GetFolderPath('CommonApplicationData')
  if ($common -and (Test-Path -LiteralPath $common -PathType Container)) { $env:ALLUSERSPROFILE = $common }
}
& $Exe nvprofile 2>&1 | Select-Object -Last 3 | ForEach-Object { Write-Host "nvprofile: $_" }
if ($LASTEXITCODE -ne 0) {
  Write-Host "NO LAUNCH: the NVIDIA profile's setting is not set for $Exe (exit $LASTEXITCODE): run '$Exe nvprofile' once as administrator"
  exit 7
}
# The cache copy, once (5.9 GB on 2026-12-06): pipelines the runs add stay in it.
if (-not (Test-Path (Join-Path $CacheDir 'pipelines'))) {
  $need = (Get-ChildItem "$Root\Cache" -Recurse -File -ErrorAction SilentlyContinue | Measure-Object Length -Sum).Sum / 1GB
  if ($freeGb - $need -lt 20) { Write-Host ("no room for the cache copy ({0:N1} GB): under 20 GB would be left" -f $need); exit 3 }
  Write-Host ("copying the play cache to {0} ({1:N1} GB, once)" -f $CacheDir, $need)
  robocopy "$Root\Cache" $CacheDir /E /NFL /NDL /NJH /NJS /NP /R:1 /W:1 | Out-Null
  if ($LASTEXITCODE -ge 8) { Write-Host "cache copy failed (robocopy $LASTEXITCODE)"; exit 1 }
}
if (-not (Test-Path $DataBase)) {
  Write-Host "pinning the data folder: $Root\Data -> $DataBase (once)"
  robocopy "$Root\Data" $DataBase /E /NFL /NDL /NJH /NJS /NP /R:1 /W:1 | Out-Null
  if ($LASTEXITCODE -ge 8) { Write-Host "data copy failed (robocopy $LASTEXITCODE)"; exit 1 }
}
$agility = Join-Path (Split-Path $Exe) 'D3D12'
if (-not (Test-Path (Join-Path $agility 'D3D12Core.dll'))) {
  New-Item -ItemType Directory -Force $agility | Out-Null
  Copy-Item "$env:ProgramFiles\Microsoft PIX\2611.19\AgilitySDK\D3D12Core.dll", "$env:ProgramFiles\Microsoft PIX\2611.19\AgilitySDK\d3d12SDKLayers.dll" $agility
}
$env:LARP_GAME_DIR = $Game
$env:LARP_CACHE_DIR = $CacheDir
$env:LARP_DATA_DIR = $DataDir
$env:LARP_SHADER_REPLACE = Join-Path (Split-Path $PSScriptRoot) 'target\shader-replace'
# C3NORT: the set without ray tracing, as this checkout's build compiled it (apps/larp/build.rs).
$env:LARP_SHADER_REPLACE_NORT = Join-Path (Split-Path $PSScriptRoot) 'target\shader-replace-nort'
$env:LARP_DLSS_PATH = "$Deps\streamline-v2.14.16\bin\x64"
$env:LARP_STREAMLINE_DIR = "$Deps\streamline-v2.14.16\bin\x64"
# DLSS 5's runtime (NVIDIA's signed nvngx_dlssnr.dll; on with the dlss5 setting or LARP_DLSS5=1).
$env:LARP_DLSS5_PATH = "$Deps\ngx-sdk-dlnr-2\lib\Windows_x86_64\rel"
# XeSS frame generation (frame_generator = xess): Intel's signed libraries, SDK 3.0.2.
$env:LARP_XESS_PATH = "$Deps\xess-sdk-3.0.2\bin"
# FSR (frame_generator = fsr, and the upscaler on other cards): AMD's signed FidelityFX runtime, FSR SDK 2.4.0.
$fsr = "$Deps\fsr-sdk-2.4.0\signedbin"
if (Test-Path (Join-Path $fsr 'amd_fidelityfx_loader_dx12.dll')) { $env:LARP_FSR_PATH = $fsr }
# C3HUNT. Keep release timings free of inherited probes. Request diagnostics
# explicitly through -Extra (docs/topics/workflow.md).
Remove-Item Env:LARP_D3D12_DRED, Env:LARP_DRED_REQUIRED, Env:LARP_SIXTY -ErrorAction SilentlyContinue
# C3SPOTIFY: no run takes the user's key and starts their player; one that needs Spotify asks (docs/topics/spotify.md).
$env:LARP_SPOTIFY = '0'
$env:VICTORY_NO_CRASH_DIALOG = '1'
# (Not in the data folder, which is put back before every run.)
$env:VICTORY_METERS_DIR = "$Root\Logs\meters-$Tag"
if ($NoFront) { $env:VICTORY_WINDOW_FRONT = '0' } else { $env:VICTORY_WINDOW_FRONT = '1' }
foreach ($kv in ($Extra -split ';' | Where-Object { $_ -match '=' })) {
  $k, $v = $kv -split '=', 2; Set-Item "env:$($k.Trim())" $v.Trim()
}
if ($Live) {
  New-Item -ItemType Directory -Force "$Root\Work\live" | Out-Null
  $env:LARP_LIVE = "$Root\Work\live\run-$Tag.json"
  if ($Extra -notmatch 'LARP_LIVE_IDLE=') { $env:LARP_LIVE_IDLE = '0' }
  if (-not $env:VICTORY_ZROX) { $env:VICTORY_ZROX = '1' } # (the line's teleports, cars and camera are the trainer's)
  Write-Host "live: python probes\live.py wait $Tag, or live_join $Tag (docs/topics/live.md)"
} elseif ($Extra -notmatch 'LARP_LIVE=') { Remove-Item Env:LARP_LIVE -ErrorAction SilentlyContinue }
if ($CpuTrace -gt 0) {
  & "$PSScriptRoot\Trace-Cpu.ps1" -Ask -Tag $Tag -Seconds $CpuTrace
  if ($LASTEXITCODE -ne 0) { Write-Host 'CpuTrace: the run goes on without it' }
}
# C3CPU: whether someone looks at this PC through Parsec: its log's last word about a session (nothing of it is shown).
# C3DLAA: only a guest's own line counts ("<name>#<number> connected."). Parsec says "IPC AS Client Connected." of its own service at
# every start, and "Client Status received" of a session from this PC to another one: neither touches the display here. A start of
# Parsec ends the session before it, which then has no "disconnected." line.
function Test-RemoteSession([string]$l = (Join-Path $env:APPDATA 'Parsec\log.txt')) {
  if (-not (Test-Path $l) -or -not (Get-Process parsecd -ErrorAction SilentlyContinue)) { return $false }
  $last = Get-Content $l -Tail 4000 -ErrorAction SilentlyContinue |
    Where-Object { $_ -cmatch '#\d+ (connected|disconnected)\.\s*$|Parsec getting initial user data' } | Select-Object -Last 1
  return [bool]($last -and $last -cmatch '#\d+ connected\.\s*$')
}
$got = $false
$until = (Get-Date).AddSeconds($LockWait)
if (Test-RemoteSession) {
  Write-Host 'a Parsec session is open: the run waits until it is closed'
  while ((Test-RemoteSession) -and (Get-Date) -lt $until) { Start-Sleep 3 }
  if (Test-RemoteSession) { Write-Host 'the Parsec session stayed open: no run'; exit 9 }
  Start-Sleep 15 # (the screens come back)
}
while (-not $got -and (Get-Date) -lt $until) {
  if (-not (Get-Process victory, larp, cargo, rustc -ErrorAction SilentlyContinue)) {
    try { New-Item -ItemType File $lock -ErrorAction Stop | Out-Null; $got = $true } catch { }
  }
  if (-not $got) { Start-Sleep 5 }
}
if (-not $got) { Write-Host 'LOCK NOT TAKEN: no run'; exit 2 }
$why = 'larp ended'
$code = 0
try {
  Set-Content $lock "$who $(Get-Date -Format s)"
  Add-Content $locklog "$(Get-Date -Format s) taken: $who"
  # C3HUNT: another run may have lost its device while we were waiting for this lock.
  if (Test-Path -LiteralPath $lost) {
    Write-Host 'NO LAUNCH: the prior run lost the device'
    Get-Content -LiteralPath $lost | Write-Host
    exit 4
  }
  # The same save and settings every run.
  robocopy $DataBase $DataDir /MIR /NFL /NDL /NJH /NJS /NP /R:1 /W:1 | Out-Null
  if ($LASTEXITCODE -ge 8) { Write-Host "data reset failed (robocopy $LASTEXITCODE)"; exit 1 }
  Remove-Item $log, "$log.out" -ErrorAction SilentlyContinue
  if ($Live) { Remove-Item $env:LARP_LIVE -ErrorAction SilentlyContinue } # (the last run's, of the same tag)
  $exeGame = Join-Path $Game 'game_scarlett_master.exe'
  $beforeCrashes = Get-LarpCrashOffsets $DataDir
  $started = Get-Date
  Write-Host "launch $(Get-Date -Format s), log $log"
  # stderr (the tracing log) and stdout (the start's lines: build, mod menu, settings) apart, put
  # together at the end: stdout first, as the log's head.
  if ($ClassicConsole) {
    # cmd ends at once and leaves larp the console's only program; conhost lives as long as larp.
    $line = "cmd.exe /c start `"`" /b `"$Exe`" run `"$exeGame`" --execute 1>`"$log.out`" 2>`"$log`""
    $shell = Start-Process -FilePath conhost.exe -ArgumentList $line -WorkingDirectory (Split-Path $Exe) -WindowStyle Normal -PassThru
  } else {
    $shell = Start-Process -FilePath $Exe -ArgumentList 'run', "`"$exeGame`"", '--execute' -WorkingDirectory (Split-Path $Exe) `
      -RedirectStandardError $log -RedirectStandardOutput "$log.out" -PassThru
    # Windows PowerShell may discard the exit status if first queried after the process is gone.
    $null = $shell.Handle
  }
  $size = -1; $grewAt = Get-Date; $seen = $false
  while ($true) {
    Start-Sleep 3
    $t = ((Get-Date) - $started).TotalSeconds
    $larp = Get-Process larp -ErrorAction SilentlyContinue | Where-Object { $_.Path -ieq $Exe }
    if ($larp -and -not $seen -and $PresentMon) {
      # C3SHOWN: started once larp runs, so it ends with larp (and at -Wait at the latest).
      $pm = "$Deps\tools\presentmon\PresentMon-2.6.1-x64.exe"
      $pmCsv = "$Root\Logs\presentmon-$Tag.csv"
      Remove-Item $pmCsv -ErrorAction SilentlyContinue
      $pmArgs = "--process_name larp.exe --output_file `"$pmCsv`" --date_time --v2_metrics --no_console_stats " +
        "--session_name larp_pm --stop_existing_session --timed $($Wait + 60) --terminate_after_timed"
      # One elevated wrapper (one prompt): PresentMon's own --terminate_on_proc_exit did not end it
      # when larp ended (c3pm2: it held the CSV until its --timed), and an elevated PresentMon cannot
      # be stopped from here. The wrapper ends the session once no larp.exe runs.
      $wrap = "`$p = Start-Process -FilePath '$pm' -ArgumentList '$($pmArgs -replace "'", "''")' -WindowStyle Hidden -PassThru; " +
        "Start-Sleep 5; while (Get-Process larp -ErrorAction SilentlyContinue) { Start-Sleep 2 }; Start-Sleep 3; " +
        "& '$pm' --terminate_existing_session --session_name larp_pm | Out-Null; Start-Sleep 3; " +
        "if (-not `$p.HasExited) { Stop-Process -Id `$p.Id -Force }"
      try {
        Start-Process -FilePath powershell -ArgumentList '-NoProfile', '-WindowStyle', 'Hidden', '-Command', $wrap -Verb RunAs -WindowStyle Hidden | Out-Null
        Write-Host "PresentMon: recording to $pmCsv"
      } catch { Write-Host "PresentMon: not started ($($_.Exception.Message))" }
    }
    if ($larp) { $seen = $true }
    if ($seen -and -not $larp) { break }
    if (-not $seen -and $shell.HasExited) { $why = 'larp did not start'; $code = 1; break }
    $now = (Get-Item $log -ErrorAction SilentlyContinue).Length
    if ($now -ne $size) { $size = $now; $grewAt = Get-Date }
    if (Select-String -Path $log -Pattern $gonePattern -Quiet -ErrorAction SilentlyContinue) {
      $why = 'the host device was removed'; $code = 4; Start-Sleep 5; break
    }
    # C3CPU: ended by us while the card still answers: such a run's figures count for nothing.
    if (Select-String -Path $log -Pattern 'window: the display is now' -Quiet -ErrorAction SilentlyContinue) {
      $why = 'the display changed under the game (a remote session?): the run does not count'; $code = 9; break
    }
    if (Select-String -Path $log -Pattern 'the picture has been held at Present for' -Quiet -ErrorAction SilentlyContinue) {
      $why = 'the picture was held at Present for 20 s (its lines in the log say what else was on the screen): the run does not count'; $code = 10; break
    }
    if ($Bench -and (Select-String -Path "$log.out" -Pattern '^benchmark +not available' -Quiet -ErrorAction SilentlyContinue)) {
      $why = 'the benchmark is not available in this run (its line in the output says why)'; $code = 6; break
    }
    if (((Get-Date) - $grewAt).TotalSeconds -gt $Stall) { $why = "the log did not grow for $Stall s (a hang?)"; $code = 5; break }
    if ($t -gt $Wait) { $why = "the wait of $Wait s ran out"; $code = 8; break }
  }
  if ($code -eq 0 -and !$ClassicConsole -and $shell.HasExited -and $null -ne $shell.ExitCode -and $shell.ExitCode -ne 0) {
    $why = "larp exited with code $($shell.ExitCode)"
    $code = 1
  }
  Get-Process larp -ErrorAction SilentlyContinue | Where-Object { $_.Path -ieq $Exe } | Stop-Process -Force
  Start-Sleep 2
  if (Test-Path "$log.out") {
    $all = [IO.File]::ReadAllLines("$log.out") + $(if (Test-Path $log) { [IO.File]::ReadAllLines($log) } else { @() })
    [IO.File]::WriteAllLines($log, [string[]]$all)
    Remove-Item "$log.out"
  }
  # C3HUNT: a removal and exit can both happen between polls. Check the completed streams too.
  $gone = Select-String -LiteralPath $log -Pattern $gonePattern -List -ErrorAction SilentlyContinue
  if ($gone) {
    $code = 4
    $why = 'the host device was removed'
  }
  if ($code -eq 4) {
    # Keep the interlock even if copying a dump or collecting Windows records fails.
    "run $Tag at $(Get-Date -Format s): host device removed (log $log)" | Set-Content -LiteralPath $lost
  }
  # The title's own dump of a crash lies in the run's data, which the next launch resets: kept, to be read and then deleted (300 MB).
  $dumps = @(Get-ChildItem $DataDir -Recurse -File -Include '*.dmp', '*.crash.log' -ErrorAction SilentlyContinue |
      Where-Object { $_.LastWriteTime -ge $started })
  if ($dumps) {
    $kept = "$Root\Logs\crash-$Tag"
    New-Item -ItemType Directory -Force $kept | Out-Null
    $dumps | Move-Item -Destination $kept -Force
    Write-Host "THE TITLE CRASHED: its dump is kept in $kept"
  }
  if ($code -eq 4) {
    $head = (& git -C $Root rev-parse --short HEAD 2>$null)
    $text = if ($gone) { $gone.Line -replace '\x1b\[[0-9;]*m', '' } else { $why }
    # Windows' own records of the run: when it called the card hung (its dump's name) and reset it. They tell
    # whether our waits ended because of the reset, which our log cannot. And whether the display changed
    # under the game (a remote session connecting): that run's figures do not count.
    $records = foreach ($q in @{ LogName = 'System'; ProviderName = 'nvlddmkm'; StartTime = $started },
      @{ LogName = 'Microsoft-Windows-WerKernel/Operational'; StartTime = $started }) {
      try { Get-WinEvent -FilterHashtable $q -MaxEvents 20 -ErrorAction Stop } catch { }
    }
    $records = @($records | Sort-Object TimeCreated | ForEach-Object {
        # (The card driver's words are in the record's data, without a message.)
        $said = "$(if ($_.Message) { $_.Message } else { $_.Properties.Value -join ' ' })" -replace '\s+', ' '
        '  {0:HH:mm:ss.fff} {1} {2}: {3}' -f $_.TimeCreated, $_.ProviderName, $_.Id, $said.Substring(0, [Math]::Min(200, $said.Length))
      })
    $shown = @(Select-String -Path $log -Pattern 'window: the display is now' -ErrorAction SilentlyContinue).Count
    @(
      "run $Tag at $(Get-Date -Format s), main ${head}: the host device was removed (log $log)",
      $text.Substring(0, [Math]::Min(400, $text.Length)),
      "The display changed $shown times during the run. Windows' records of it:",
      $(if ($records) { $records } else { '  none' }),
      'Find the cause from the code and the log, commit the fix, then delete this file in that commit.'
    ) | Set-Content $lost
    Write-Host "DEVICE LOST: $lost written; every launch refuses until the fix's commit deletes it"
  }
  try {
    Save-LarpCrashEvidence -DataDir $DataDir -Before $beforeCrashes -Folder "$Root\Logs\crash-$Tag" -Log $log `
      -Exe $Exe -Started $started -Code $code -Reason $why -Interlock $lost
  } catch { Write-Warning "Crash evidence incomplete: $_" }
  "{0}: stopped after {1:N0} s ({2})" -f $Tag, ((Get-Date) - $started).TotalSeconds, $why | Write-Host
} finally {
  Remove-Item $lock -ErrorAction SilentlyContinue
  Add-Content $locklog "$(Get-Date -Format s) released: $who"
}
exit $code
