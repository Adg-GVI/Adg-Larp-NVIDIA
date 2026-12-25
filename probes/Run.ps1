# One unattended larp run on the user's game, for the benchmark and A/B pairs
# (docs/topics/benchmark.md "Core 3", docs/topics/core3-additions.md "Benchmark"). Larp's runtime set-up as
# probes\Play.ps1 has it (the Agility SDK 620 beside the exe, the replacement shaders, DLSS and
# Streamline, DRED), and the run's hygiene:
# - its own cache: -CacheDir (default E:\CGBJ\Work\cache-bench), copied once from the
#   user's play cache E:\CGBJ\Cache, which a run never touches;
# - its own data: -DataDir (default E:\CGBJ\Work\data-bench), put back before every run
#   from -DataBase (default E:\CGBJ\Work\data-bench-base, copied once from
#   E:\CGBJ\Data): every run starts from the same save and settings, whatever the
#   last run autosaved;
# - VICTORY_NO_CRASH_DIALOG=1 (a crashed larp ends instead of waiting on Windows' dialog) and
#   VICTORY_WINDOW_FRONT=1 (a window behind others is presented at 33.3 ms on this PC; -NoFront
#   leaves it);
# - the NVIDIA profile's setting for this exe's path (`larp.exe nvprofile` must say it is set: two
#   runs without it lost the device); no launch while Work\device-lost.txt exists;
# - the build lock for the whole run, held while no victory, larp, cargo or rustc runs.
# The log (stderr and stdout together) is E:\CGBJ\Logs\probe-<Tag>.log, for runlog.py. The run
# ends when larp ends, at -Wait seconds, when the log has not grown for -Stall seconds (a hang), or
# at a removed device (then Work\device-lost.txt is written).
#
#
# -PresentMon (C3SHOWN): PresentMon 2.6.1 (Intel's, E:\CGBJ-deps\tools\presentmon) records larp's
# frames to the screen (generated ones included) into E:\CGBJ\Logs\presentmon-<Tag>.csv, started
# once larp runs. It needs administrator rights: Windows asks once a run (the user answers).
# `python probes\runlog.py presentmon <Tag>` cuts it by bench segment.
#
# -ClassicConsole (C3OPEN): larp as the only program of a classic console window (conhost), as after a double click
# on Windows 10: that window then counts as larp's own (probes\focusflip.py puts it in front).
#
#   powershell -NoProfile -File probes\Run.ps1 -Tag c3x -Exe E:\CGBJ\Work\target-c3bench\release\larp.exe -Wait 600
param([Parameter(Mandatory = $true)][string]$Tag, [Parameter(Mandatory = $true)][string]$Exe,
      [int]$Wait = 900, [int]$Stall = 180, [string]$Extra = '', [switch]$NoFront, [switch]$Bench, [switch]$PresentMon, [switch]$ClassicConsole,
      [string]$Game = 'E:\GTA 6',
      [string]$CacheDir = 'E:\CGBJ\Work\cache-bench',
      [string]$DataDir = 'E:\CGBJ\Work\data-bench',
      [string]$DataBase = 'E:\CGBJ\Work\data-bench-base',
      [int]$LockWait = 7200)
$lock = 'E:\CGBJ\Work\build.lock'
$locklog = 'E:\CGBJ\Logs\build-lock.log'
$lost = 'E:\CGBJ\Work\device-lost.txt'
# Our own words, then Windows' for the two removals (0x887A0005, 0x887A0006): a run may write only those,
# and was called finished then.
$gonePattern = 'host GPU device removed|device removed: |host device was removed|GPU device instance has been suspended|0x887A000[5-7]'
$log = "E:\CGBJ\Logs\probe-$Tag.log"
$who = "Run.ps1 ${Tag}: $Exe"
foreach ($play in 'E:\CGBJ\Cache', 'E:\CGBJ\Data') {
  if ($CacheDir.TrimEnd('\') -ieq $play -or $DataDir.TrimEnd('\') -ieq $play -or $DataBase.TrimEnd('\') -ieq $play) {
    Write-Host "not on the user's own ${play}: a run has its own copy"; exit 1
  }
}
if (-not (Test-Path $Exe)) { Write-Host "no ${Exe}: no run"; exit 1 }
if (Test-Path $lost) {
  Write-Host 'NO LAUNCH: a run removed the host device and its cause is not fixed yet:'
  Get-Content $lost | Write-Host
  exit 4
}
$freeGb = (Get-PSDrive E).Free / 1GB
Write-Host ("E: free {0:N1} GB" -f $freeGb)
if ($freeGb -lt 20) { Write-Host 'under 20 GB free on E: no run (CLAUDE.md)'; exit 3 }
# The driver's shader heap setting for this path (docs/topics/core3.md "Building and running").
& $Exe nvprofile 2>&1 | Select-Object -Last 3 | ForEach-Object { Write-Host "nvprofile: $_" }
if ($LASTEXITCODE -ne 0) {
  Write-Host "NO LAUNCH: the NVIDIA profile's setting is not set for $Exe (exit $LASTEXITCODE): run '$Exe nvprofile' once as administrator"
  exit 7
}
# The cache copy, once (5.9 GB on 2026-12-06): pipelines the runs add stay in it.
if (-not (Test-Path (Join-Path $CacheDir 'pipelines'))) {
  $need = (Get-ChildItem 'E:\CGBJ\Cache' -Recurse -File -ErrorAction SilentlyContinue | Measure-Object Length -Sum).Sum / 1GB
  if ($freeGb - $need -lt 20) { Write-Host ("no room for the cache copy ({0:N1} GB): under 20 GB would be left" -f $need); exit 3 }
  Write-Host ("copying the play cache to {0} ({1:N1} GB, once)" -f $CacheDir, $need)
  robocopy 'E:\CGBJ\Cache' $CacheDir /E /NFL /NDL /NJH /NJS /NP /R:1 /W:1 | Out-Null
  if ($LASTEXITCODE -ge 8) { Write-Host "cache copy failed (robocopy $LASTEXITCODE)"; exit 1 }
}
if (-not (Test-Path $DataBase)) {
  Write-Host "pinning the data folder: E:\CGBJ\Data -> $DataBase (once)"
  robocopy 'E:\CGBJ\Data' $DataBase /E /NFL /NDL /NJH /NJS /NP /R:1 /W:1 | Out-Null
  if ($LASTEXITCODE -ge 8) { Write-Host "data copy failed (robocopy $LASTEXITCODE)"; exit 1 }
}
$agility = Join-Path (Split-Path $Exe) 'D3D12'
if (-not (Test-Path (Join-Path $agility 'D3D12Core.dll'))) {
  New-Item -ItemType Directory -Force $agility | Out-Null
  Copy-Item 'C:\Program Files\Microsoft PIX\2611.19\AgilitySDK\D3D12Core.dll', 'C:\Program Files\Microsoft PIX\2611.19\AgilitySDK\d3d12SDKLayers.dll' $agility
}
$env:LARP_GAME_DIR = $Game
$env:LARP_CACHE_DIR = $CacheDir
$env:LARP_DATA_DIR = $DataDir
$env:LARP_SHADER_REPLACE = Join-Path (Split-Path $PSScriptRoot) 'target\shader-replace'
# CGBJ C3NORT: the set without ray tracing, as this checkout's build compiled it (apps/larp/build.rs).
$env:LARP_SHADER_REPLACE_NORT = Join-Path (Split-Path $PSScriptRoot) 'target\shader-replace-nort'
$env:LARP_DLSS_PATH = 'E:\CGBJ-deps\streamline-v2.14.16\bin\x64'
$env:LARP_STREAMLINE_DIR = 'E:\CGBJ-deps\streamline-v2.14.16\bin\x64'
# DLSS 5's runtime (NVIDIA's signed nvngx_dlssnr.dll; on with the dlss5 setting or LARP_DLSS5=1).
$env:LARP_DLSS5_PATH = 'E:\CGBJ-deps\ngx-sdk-dlnr-2\lib\Windows_x86_64\rel'
# XeSS frame generation (frame_generator = xess): Intel's signed libraries, SDK 3.0.2.
$env:LARP_XESS_PATH = 'E:\CGBJ-deps\xess-sdk-3.0.2\bin'
# (The crash recorder, LARP_D3D12_DRED=1, only when asked for: it costs every frame; docs/topics/workflow.md.)
Remove-Item Env:LARP_D3D12_DRED -ErrorAction SilentlyContinue
# CGBJ C3SPOTIFY: no run takes the user's key and starts their player; one that needs Spotify asks (docs/topics/spotify.md).
$env:LARP_SPOTIFY = '0'
$env:VICTORY_NO_CRASH_DIALOG = '1'
if ($NoFront) { $env:VICTORY_WINDOW_FRONT = '0' } else { $env:VICTORY_WINDOW_FRONT = '1' }
foreach ($kv in ($Extra -split ';' | Where-Object { $_ -match '=' })) {
  $k, $v = $kv -split '=', 2; Set-Item "env:$($k.Trim())" $v.Trim()
}
$got = $false
$until = (Get-Date).AddSeconds($LockWait)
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
  # The same save and settings every run.
  robocopy $DataBase $DataDir /MIR /NFL /NDL /NJH /NJS /NP /R:1 /W:1 | Out-Null
  if ($LASTEXITCODE -ge 8) { Write-Host "data reset failed (robocopy $LASTEXITCODE)"; exit 1 }
  Remove-Item $log, "$log.out" -ErrorAction SilentlyContinue
  $exeGame = Join-Path $Game 'game_scarlett_master.exe'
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
  }
  $size = -1; $grewAt = Get-Date; $seen = $false
  while ($true) {
    Start-Sleep 3
    $t = ((Get-Date) - $started).TotalSeconds
    $larp = Get-Process larp -ErrorAction SilentlyContinue | Where-Object { $_.Path -ieq $Exe }
    if ($larp -and -not $seen -and $PresentMon) {
      # C3SHOWN: started once larp runs, so it ends with larp (and at -Wait at the latest).
      $pm = 'E:\CGBJ-deps\tools\presentmon\PresentMon-2.6.1-x64.exe'
      $pmCsv = "E:\CGBJ\Logs\presentmon-$Tag.csv"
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
    if ($Bench -and (Select-String -Path "$log.out" -Pattern '^benchmark +not available' -Quiet -ErrorAction SilentlyContinue)) {
      $why = 'the benchmark is not available in this run (its line in the output says why)'; $code = 6; break
    }
    if (((Get-Date) - $grewAt).TotalSeconds -gt $Stall) { $why = "the log did not grow for $Stall s (a hang?)"; $code = 5; break }
    if ($t -gt $Wait) { $why = "the wait of $Wait s ran out"; $code = 8; break }
  }
  Get-Process larp -ErrorAction SilentlyContinue | Where-Object { $_.Path -ieq $Exe } | Stop-Process -Force
  Start-Sleep 2
  if (Test-Path "$log.out") {
    $all = [IO.File]::ReadAllLines("$log.out") + $(if (Test-Path $log) { [IO.File]::ReadAllLines($log) } else { @() })
    [IO.File]::WriteAllLines($log, [string[]]$all)
    Remove-Item "$log.out"
  }
  if ($code -eq 4) {
    $gone = Select-String -Path $log -Pattern $gonePattern -List
    $head = (& git -C E:\CGBJ rev-parse --short HEAD 2>$null)
    $text = ($gone.Line -replace '\x1b\[[0-9;]*m', '')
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
  "{0}: stopped after {1:N0} s ({2})" -f $Tag, ((Get-Date) - $started).TotalSeconds, $why | Write-Host
} finally {
  Remove-Item $lock -ErrorAction SilentlyContinue
  Add-Content $locklog "$(Get-Date -Format s) released: $who"
}
exit $code
