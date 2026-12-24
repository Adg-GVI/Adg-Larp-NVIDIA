# Runs the play build (E:\CGBJ\target\release\larp.exe) on the user's game, for a play session:
# under the build lock, with the play cache (E:\CGBJ\Cache) and the user's data and saves
# (E:\CGBJ\Data), the Agility SDK runtime 620 from PIX beside the exe, and the log in
# E:\CGBJ\Logs\play-<time>.log. (The user's own launcher is E:\CGBJ\GTA6_Larp.bat, the same set-up
# in a console of its own.)
#
#   powershell -NoProfile -File probes\Play.ps1 [-Wait] [-Extra 'LARP_X=1;LARP_Y=2']
param([string]$Exe = 'E:\CGBJ\target\release\larp.exe',
      [string]$Game = 'E:\GTA 6', [string]$Extra = '', [int]$LockWait = 3600)
$lock = 'E:\CGBJ\Work\build.lock'
$locklog = 'E:\CGBJ\Logs\build-lock.log'
$who = "orchestrator: larp play session ($Exe)"
if (-not (Test-Path $Exe)) { Write-Host "no $Exe"; exit 1 }
if (Test-Path 'E:\CGBJ\Work\device-lost.txt') { Write-Host 'device-lost.txt present: no launch'; exit 1 }
$agility = Join-Path (Split-Path $Exe) 'D3D12'
if (-not (Test-Path (Join-Path $agility 'D3D12Core.dll'))) {
  New-Item -ItemType Directory -Force $agility | Out-Null
  Copy-Item 'C:\Program Files\Microsoft PIX\2611.19\AgilitySDK\D3D12Core.dll', 'C:\Program Files\Microsoft PIX\2611.19\AgilitySDK\d3d12SDKLayers.dll' $agility
}
$env:LARP_GAME_DIR = $Game
$env:LARP_CACHE_DIR = 'E:\CGBJ\Cache'
$env:LARP_DATA_DIR = 'E:\CGBJ\Data'
# The replacement shaders larp's build compiles into its source tree's target\shader-replace.
$env:LARP_SHADER_REPLACE = Join-Path (Split-Path $PSScriptRoot) 'target\shader-replace'
# CGBJ C3NORT: the set without ray tracing, as this checkout's build compiled it (apps/larp/build.rs).
$env:LARP_SHADER_REPLACE_NORT = Join-Path (Split-Path $PSScriptRoot) 'target\shader-replace-nort'
# DLSS (upscaling and frame generation): NVIDIA's model DLLs, from the Streamline SDK core 1 uses.
$env:LARP_DLSS_PATH = 'E:\CGBJ-deps\streamline-v2.14.16\bin\x64'
# Frame generation goes through Streamline from src (1).zip on: sl.interposer and its plugins.
$env:LARP_STREAMLINE_DIR = 'E:\CGBJ-deps\streamline-v2.14.16\bin\x64'
# DLSS 5's runtime (NVIDIA's signed nvngx_dlssnr.dll; on with the dlss5 setting or LARP_DLSS5=1).
$env:LARP_DLSS5_PATH = 'E:\CGBJ-deps\ngx-sdk-dlnr-2\lib\Windows_x86_64\rel'
# XeSS frame generation (frame_generator = xess): Intel's signed libraries, SDK 3.0.2.
$env:LARP_XESS_PATH = 'E:\CGBJ-deps\xess-sdk-3.0.2\bin'
# Device-removed data (a removal names the faulting command, program and address) only when
# asked for, -Extra 'LARP_D3D12_DRED=1': it costs every frame (docs/topics/workflow.md).
Remove-Item Env:LARP_D3D12_DRED -ErrorAction SilentlyContinue
foreach ($kv in ($Extra -split ';' | Where-Object { $_ -match '=' })) {
  $k, $v = $kv -split '=', 2; Set-Item "env:$($k.Trim())" $v.Trim()
}
$got = $false
$until = (Get-Date).AddSeconds($LockWait)
while (-not $got -and (Get-Date) -lt $until) {
  if (-not (Get-Process victory, larp, cargo, rustc -ErrorAction SilentlyContinue)) {
    try { New-Item -ItemType File $lock -ErrorAction Stop | Out-Null; $got = $true } catch { }
  }
  if (-not $got) { Start-Sleep 2 }
}
if (-not $got) { Write-Host 'LOCK NOT TAKEN'; exit 2 }
try {
  Set-Content $lock "$who $(Get-Date -Format s)"
  Add-Content $locklog "$(Get-Date -Format s) taken: $who"
  $log = "E:\CGBJ\Logs\play-$(Get-Date -Format yyyyMMdd-HHmmss).log"
  Write-Host "launch $(Get-Date -Format s), log $log"
  $exeGame = Join-Path $Game 'game_scarlett_master.exe'
  $p = Start-Process -FilePath $Exe -ArgumentList 'run', "`"$exeGame`"", '--execute' -WorkingDirectory (Split-Path $Exe) `
    -RedirectStandardError $log -RedirectStandardOutput "$log.out" -PassThru
  $p.WaitForExit()
  Start-Sleep 10
  while (Get-Process larp -ErrorAction SilentlyContinue) { Start-Sleep 10 }
  Write-Host "larp ended $(Get-Date -Format s), exit $($p.ExitCode)"
} finally {
  Remove-Item $lock -ErrorAction SilentlyContinue
  Add-Content $locklog "$(Get-Date -Format s) released: $who"
}
