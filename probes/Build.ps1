# Builds larp.exe under the build lock (E:\CGBJ\Work\build.lock): waits while
# another job holds it or a game (victory, larp) runs, refuses under 20 GB free on E:, builds
# larp.exe into <TargetDir>\release (or \diag with -Diag, \capture with -Capture: release with
# frame capture alone, docs/topics/replay.md), and exits with cargo's code, so a
# script that launches afterwards can refuse a stale exe. DXC is the dxc 1.10 the replacement
# shaders need (the Windows Kits' dxc 1.6 refuses two; docs/topics/core3.md "Building and
# running"). E:\CGBJ\target is the play build's folder (the user's warm exe); an agent's line
# builds into E:\CGBJ\Work\target-<line>.
#
# The Z-ROX trainer (the mod menu) is built into larp.exe by crates/victory-zrox's build
# script; a build without it says "built without the Z-ROX mod menu" (shown here).
#
#   powershell -NoProfile -File probes\Build.ps1 -TargetDir E:\CGBJ\Work\target-c3bench
#   powershell -NoProfile -File probes\Build.ps1 -TargetDir E:\CGBJ\target -Diag
#   powershell -NoProfile -File probes\Build.ps1 -TargetDir E:\CGBJ\Work\target-c3nort -Capture
# -Fast (C3LMB): the release exe with link-time optimisation over everything, one codegen unit and the instructions
# of x86-64-v3 (AVX2, which the title itself needs): slower to build, for the play build and for judging frames. With
# E:\CGBJ-deps\pgo\larp.profdata there, laid out by what that run went through (docs/topics/lmb-ports.md "Built from a
# profile"; functions changed since are built as without it). Both kinds are built with --target and the same features: a
# crate's id holds them, and the profile knows a function by its crate's id (C3V9: until 2026-12-22 -Fast had no --target
# and got nothing of the profile, without a word). pgo_ids.py says after each such build which crates the profile knows.
# The exe goes to <TargetDir>\release as ever.
# -Collect: the build that gathers such a profile, slow to run, into <TargetDir>\x86_64-pc-windows-msvc\release. Fly it, then
# probes\Build.ps1 -Merge makes the profile of what it wrote.
# -ProfileData: another file than that for -Merge and -Fast, for a line whose code is not main's yet.
param([string]$TargetDir = '', [switch]$Diag, [switch]$Capture, [switch]$Fast, [switch]$Collect, [switch]$Merge, [int]$LockWait = 7200,
      [string]$Dxc = 'E:\CGBJ-deps\dxc-1.10.2611\bin\x64\dxc.exe', [string]$Who = '',
      [string]$ProfileData = 'E:\CGBJ-deps\pgo\larp.profdata')
$profdata = $ProfileData; $raw = 'E:\CGBJ\Work\pgo-raw'
if ($Merge) {
  $files = @(Get-ChildItem $raw -Filter *.profraw -ErrorAction SilentlyContinue)
  if (-not $files) { Write-Host "no profile in $raw"; exit 1 }
  $tool = Join-Path (rustc --print sysroot).Trim() 'lib\rustlib\x86_64-pc-windows-msvc\bin\llvm-profdata.exe'
  New-Item -ItemType Directory -Force (Split-Path $profdata) | Out-Null
  & $tool merge -o $profdata $files.FullName
  $code = $LASTEXITCODE
  Write-Host ("merge exit {0}: {1} files, {2:N1} MB" -f $code, $files.Count, ((Get-Item $profdata).Length / 1MB))
  if ($code -eq 0) { Remove-Item $files.FullName }
  exit $code
}
if (-not $TargetDir) { Write-Host 'no -TargetDir'; exit 1 }
if (-not (Test-Path $Dxc)) { Write-Host "no dxc at $Dxc"; exit 1 }
# The main checkout's lock, also when run from a worktree.
$lock = 'E:\CGBJ\Work\build.lock'
$locklog = 'E:\CGBJ\Logs\build-lock.log'
$repo = Split-Path $PSScriptRoot
$what = "Build.ps1 ($(if ($Who) { $Who } else { "pid $PID" })): larp into $TargetDir"
$until = (Get-Date).AddSeconds($LockWait)
$got = $false
while (-not $got -and (Get-Date) -lt $until) {
  if (-not (Get-Process victory, larp -ErrorAction SilentlyContinue)) {
    try {
      New-Item -ItemType File $lock -ErrorAction Stop | Out-Null
      Set-Content $lock "$what $(Get-Date -Format s)"
      Add-Content $locklog "$(Get-Date -Format s) taken: $what"
      $got = $true
    } catch { }
  }
  if (-not $got) { Start-Sleep 15 }
}
if (-not $got) { Write-Host 'LOCK NOT TAKEN: no build'; exit 2 }
$code = 1
try {
  Write-Host ("E: free {0:N1} GB" -f ((Get-PSDrive E).Free / 1GB))
  if ((Get-PSDrive E).Free / 1GB -lt 20) { Write-Host 'under 20 GB free on E: no build (CLAUDE.md)'; exit 3 }
  Set-Location $repo
  $env:DXC = $Dxc
  if ($Fast -or $Collect) {
    $env:CARGO_PROFILE_RELEASE_LTO = 'fat'
    $env:CARGO_PROFILE_RELEASE_CODEGEN_UNITS = '1'
    $guided = if ($Collect) { "-C profile-generate=$raw" } elseif (Test-Path $profdata) { "-C profile-use=$profdata" }
    # (--cfg larp_pgo and not a feature: a feature would change the crate's id.)
    if ($Collect) { $guided += ' --cfg larp_pgo' }
    $env:RUSTFLAGS = ($env:RUSTFLAGS, '-C target-cpu=x86-64-v3', $guided | Where-Object { $_ }) -join ' '
  }
  $triple = 'x86_64-pc-windows-msvc'
  $sw = [Diagnostics.Stopwatch]::StartNew()
  # @(...) keeps one argument an array: a lone string would splat character by character.
  $kind = @(if ($Diag) { '--profile', 'diag', '--features', 'diagnostics' }
            elseif ($Capture) { '--profile', 'capture', '--features', 'capture' }
            # (With --target the flags stay off the build scripts, which would write profiles of their own.)
            elseif ($Collect -or $Fast) { '--release', '--target', $triple }
            else { '--release' })
  & cargo build @kind -p larp --target-dir $TargetDir 2>&1 |
    Select-String -Pattern '^error|Finished|could not compile|without the Z-ROX mod menu|the trainer''s build' | Select-Object -Last 12
  $code = $LASTEXITCODE
  if ($Fast -and -not $Diag -and -not $Capture -and $code -eq 0) {
    # Where the play build, the benchmark and the package look for it.
    New-Item -ItemType Directory -Force "$TargetDir\release" | Out-Null
    # (A plain build's exe there is a hard link to cargo's own in deps: written over, cargo would take ours for it.)
    try {
      Remove-Item "$TargetDir\release\larp.exe", "$TargetDir\release\larp.pdb" -ErrorAction SilentlyContinue
      Copy-Item "$TargetDir\$triple\release\larp.exe", "$TargetDir\$triple\release\larp.pdb" "$TargetDir\release" -ErrorAction Stop
    } catch { Write-Host "not copied to $TargetDir\release: $_"; $code = 4 }
    if (Test-Path $profdata) {
      & python (Join-Path $PSScriptRoot 'pgo_ids.py') $profdata "$TargetDir\$triple\release"
      if ($LASTEXITCODE -ne 0) { Write-Host "THE PROFILE DOES NOT KNOW ALL OF THIS BUILD: collect again (-Collect, a flight, -Merge)" }
    }
  }
  $head = (git -C $repo log --oneline -1 | Out-String).Trim()
  Write-Host ("build exit {0} in {1:N0} s at {2}" -f $code, $sw.Elapsed.TotalSeconds, $head.Substring(0, [Math]::Min(8, $head.Length)))
} finally {
  Remove-Item $lock -ErrorAction SilentlyContinue
  Add-Content $locklog "$(Get-Date -Format s) released: $what"
}
exit $code
