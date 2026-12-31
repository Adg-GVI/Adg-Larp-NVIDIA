# Runs the play build (target\release\larp.exe) on the user's game, for a play session:
# under the build lock, with the play cache (Cache) and the user's data and saves
# (Data), the Agility SDK runtime 620 from PIX beside the exe, and the log in
# Logs\play-<time>.log. (The user's own launcher is GTA6_Larp.bat, the same set-up
# in a console of its own.)
#
#   powershell -NoProfile -File probes\Play.ps1 [-Wait] [-Extra 'LARP_X=1;LARP_Y=2']
param([string]$Exe = '',
      [string]$Game = '', [string]$Extra = '', [int]$LockWait = 3600)
. (Join-Path $PSScriptRoot 'paths.ps1')
. (Join-Path $PSScriptRoot 'crash-evidence.ps1')
if (-not $Game) { $Game = Find-Game }
$Exe = Resolve-Ours $Exe
if (-not $Exe) { $Exe = "$Root\target\release\larp.exe" }
$lock = "$Root\Work\build.lock"
$locklog = "$Root\Logs\build-lock.log"
$who = "orchestrator: larp play session ($Exe)"
if (-not (Test-Path $Exe)) { Write-Host "no $Exe"; exit 1 }
if (Test-Path "$Root\Work\device-lost.txt") { Write-Host 'device-lost.txt present: no launch'; exit 1 }
$agility = Join-Path (Split-Path $Exe) 'D3D12'
if (-not (Test-Path (Join-Path $agility 'D3D12Core.dll'))) {
  New-Item -ItemType Directory -Force $agility | Out-Null
  Copy-Item "$env:ProgramFiles\Microsoft PIX\2611.19\AgilitySDK\D3D12Core.dll", "$env:ProgramFiles\Microsoft PIX\2611.19\AgilitySDK\d3d12SDKLayers.dll" $agility
}
$env:LARP_GAME_DIR = $Game
$env:LARP_CACHE_DIR = "$Root\Cache"
$env:LARP_DATA_DIR = "$Root\Data"
# The replacement shaders larp's build compiles into its source tree's target\shader-replace.
$env:LARP_SHADER_REPLACE = Join-Path (Split-Path $PSScriptRoot) 'target\shader-replace'
# C3NORT: the set without ray tracing, as this checkout's build compiled it (apps/larp/build.rs).
$env:LARP_SHADER_REPLACE_NORT = Join-Path (Split-Path $PSScriptRoot) 'target\shader-replace-nort'
# DLSS (upscaling and frame generation): NVIDIA's model DLLs, from the Streamline SDK core 1 uses.
$env:LARP_DLSS_PATH = "$Deps\streamline-v2.14.16\bin\x64"
# Frame generation goes through Streamline from src (1).zip on: sl.interposer and its plugins.
$env:LARP_STREAMLINE_DIR = "$Deps\streamline-v2.14.16\bin\x64"
# DLSS 5's runtime (NVIDIA's signed nvngx_dlssnr.dll; on with the dlss5 setting or LARP_DLSS5=1).
$env:LARP_DLSS5_PATH = "$Deps\ngx-sdk-dlnr-2\lib\Windows_x86_64\rel"
# XeSS frame generation (frame_generator = xess): Intel's signed libraries, SDK 3.0.2.
$env:LARP_XESS_PATH = "$Deps\xess-sdk-3.0.2\bin"
# FSR (frame_generator = fsr, and the upscaler on other cards): AMD's signed FidelityFX runtime, FSR SDK 2.4.0.
$fsr = "$Deps\fsr-sdk-2.4.0\signedbin"
if (Test-Path (Join-Path $fsr 'amd_fidelityfx_loader_dx12.dll')) { $env:LARP_FSR_PATH = $fsr }
# Device-removed data (a removal names the faulting command, program and address) only when
# asked for, -Extra 'LARP_D3D12_DRED=1': it costs every frame (docs/topics/workflow.md).
Remove-Item Env:LARP_D3D12_DRED, Env:LARP_DRED_REQUIRED -ErrorAction SilentlyContinue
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
  $lost = "$Root\Work\device-lost.txt"
  if (Test-Path -LiteralPath $lost) { Write-Host 'device-lost.txt present: no launch'; exit 1 }
  $beforeCrashes = Get-LarpCrashOffsets $env:LARP_DATA_DIR
  $started = Get-Date
  $log = "$Root\Logs\play-$(Get-Date -Format yyyyMMdd-HHmmss).log"
  Write-Host "launch $(Get-Date -Format s), log $log"
  $exeGame = Join-Path $Game 'game_scarlett_master.exe'
  $p = Start-Process -FilePath $Exe -ArgumentList 'run', "`"$exeGame`"", '--execute' -WorkingDirectory (Split-Path $Exe) `
    -RedirectStandardError $log -RedirectStandardOutput "$log.out" -PassThru
  $null = $p.Handle
  $p.WaitForExit()
  Start-Sleep 10
  while (Get-Process larp -ErrorAction SilentlyContinue) { Start-Sleep 10 }
  Write-Host "larp ended $(Get-Date -Format s), exit $($p.ExitCode)"
  $code = $p.ExitCode
  $why = "play exited with code $code"
  if (Select-String -LiteralPath $log,"$log.out" -Pattern (Get-LarpDeviceLossPattern) -Quiet) {
    $code = 4
    $why = 'the host device was removed'
    "play at $(Get-Date -Format s): $why (log $log)" | Set-Content -LiteralPath $lost
  }
  $name = [IO.Path]::GetFileNameWithoutExtension($log)
  try {
    Save-LarpCrashEvidence -DataDir $env:LARP_DATA_DIR -Before $beforeCrashes -Folder "$Root\Logs\crash-$name" `
      -Log $log -Exe $Exe -Started $started -Code $code -Reason $why -Interlock $lost
  } catch { Write-Warning "Crash evidence incomplete: $_" }
  if ($code -eq 4) { exit 4 }
} finally {
  Remove-Item $lock -ErrorAction SilentlyContinue
  Add-Content $locklog "$(Get-Date -Format s) released: $who"
}
