# Builds larp.exe under the build lock (Work\build.lock): waits while
# another job holds it or a game (victory, larp) runs, refuses under 20 GB free on E:, builds
# larp.exe into <TargetDir>\release (or \diag with -Diag, \capture with -Capture: release with
# frame capture alone, docs/topics/replay.md), and exits with cargo's code, so a
# script that launches afterwards can refuse a stale exe. DXC is the dxc 1.10 the replacement
# shaders need (the Windows Kits' dxc 1.6 refuses two; docs/topics/core3.md "Building and
# running"). target is the play build's folder (the user's warm exe); an agent's line
# builds into Work\target-<line>.
#
# The Z-ROX trainer (the mod menu) is built into larp.exe by Addons/zrox's build
# script; a build without it says "built without the Z-ROX mod menu" (shown here).
#
#   powershell -NoProfile -File probes\Build.ps1 -TargetDir Work\target-c3bench
#   powershell -NoProfile -File probes\Build.ps1 -TargetDir target -Diag
#   powershell -NoProfile -File probes\Build.ps1 -TargetDir Work\target-c3nort -Capture
# -Dev (C3LIVE): the build to work with: made again in about ten seconds after a change where a release build takes a minute
# and a half, with the monitors and tools of the live line (docs/topics/live.md "The dev build"), into <TargetDir>\quick.
# -Test <crate>[:<filter>],...: those crates' tests after it, in the same turn at the lock and with the same compiled code.
# Not for frame times against a release build: -Dev -Full is the same at a release build's speed, and as slow to make, into
# <TargetDir>\devrel. No other build has any of the live line, the add-on in the F10 menu included: the finished exe is
# looked into, and one that has it fails the build (exit 6).
# -Fast (C3LMB): the release exe with link-time optimisation over everything, one codegen unit and the instructions
# of x86-64-v3 (AVX2, which the title itself needs): slower to build, for the play build and for judging frames. With
# <deps>\pgo\larp.profdata there, laid out by what that run went through (docs/topics/lmb-ports.md "Built from a
# profile"; functions changed since are built as without it). Both kinds are built with --target and the same features: a
# crate's id holds them, and the profile knows a function by its crate's id (C3V9: until 2026-12-22 -Fast had no --target
# and got nothing of the profile, without a word). pgo_ids.py says after each such build which crates the profile knows.
# The exe goes to <TargetDir>\release as ever.
# -Collect: the build that gathers such a profile, slow to run, into <TargetDir>\x86_64-pc-windows-msvc\release. Fly it, then
# probes\Build.ps1 -Merge makes the profile of what it wrote.
# -ProfileData: another file than that for -Merge and -Fast, for a line whose code is not main's yet.
param([string]$TargetDir = '', [switch]$Diag, [switch]$Capture, [switch]$Dev, [switch]$Full, [string[]]$Test = @(), [switch]$Fast, [switch]$Collect, [switch]$Merge, [int]$LockWait = 7200,
      [string]$Dxc = '', [string]$Who = '', [string]$ProfileData = '')
. (Join-Path $PSScriptRoot 'paths.ps1')
$TargetDir = Resolve-Ours $TargetDir; $Dxc = Resolve-Ours $Dxc; $ProfileData = Resolve-Ours $ProfileData
if (-not $Dxc) { $Dxc = "$Deps\dxc-1.10.2611\bin\x64\dxc.exe" }
if (-not $ProfileData) { $ProfileData = "$Deps\pgo\larp.profdata" }
$profdata = $ProfileData; $raw = "$Root\Work\pgo-raw"
if ($Merge) {
  $files = @(Get-ChildItem $raw -Filter *.profraw -ErrorAction SilentlyContinue)
  if (-not $files) { Write-Host "no profile in $raw"; exit 1 }
  $tool = Join-Path (rustc --print sysroot).Trim() 'lib\rustlib\x86_64-pc-windows-msvc\bin\llvm-profdata.exe'
  New-Item -ItemType Directory -Force (Split-Path $profdata) | Out-Null
  $fresh = "$raw\merged.profdata"
  & $tool merge -o $fresh $files.FullName
  $code = $LASTEXITCODE
  if ($code -ne 0) { Write-Host "merge exit ${code}: $profdata is as it was"; exit $code }
  # No block runs 10^13 times in a flight of minutes: such a count is a fault of the collecting (docs/topics/lmb-ports.md
  # "Built from a profile"), and it makes everything else look as if it hardly ran.
  $shown = @(& $tool show --topn=5 $fresh)
  $most = [double](($shown | Select-String -Pattern '^Maximum internal block count: (\d+)').Matches[0].Groups[1].Value)
  $shown | Select-String -Pattern '^Maximum|^Total|max count' | ForEach-Object { Write-Host $_.Line }
  if ($most -gt 1e13) { Write-Host "THE COUNTS ARE NOT POSSIBLE: $profdata is as it was, the refused profile is $fresh"; exit 5 }
  Move-Item -Force $fresh $profdata
  Write-Host ("merge exit {0}: {1} files, {2:N1} MB" -f $code, $files.Count, ((Get-Item $profdata).Length / 1MB))
  Remove-Item $files.FullName
  exit $code
}
if (-not $TargetDir) { Write-Host 'no -TargetDir'; exit 1 }
if (($Dev -and ($Diag -or $Capture -or $Fast -or $Collect)) -or ($Full -and -not $Dev)) { Write-Host '-Dev is a build of its own: alone, or with -Full'; exit 1 }
if (-not (Test-Path $Dxc)) { Write-Host "no dxc at $Dxc"; exit 1 }
# The main checkout's lock, also when run from a worktree.
$lock = "$Root\Work\build.lock"
$locklog = "$Root\Logs\build-lock.log"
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
  # (Links the exe in 2 s where the system's linker takes 20.)
  if ($Dev) { $env:CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_LINKER = 'rust-lld.exe' }
  $sw = [Diagnostics.Stopwatch]::StartNew()
  # @(...) keeps one argument an array: a lone string would splat character by character.
  $kind = @(if ($Diag) { '--profile', 'diag', '--features', 'diagnostics' }
            elseif ($Capture) { '--profile', 'capture', '--features', 'capture' }
            elseif ($Dev) { '--profile', $(if ($Full) { 'devrel' } else { 'quick' }), '--features', 'dev' }
            # (With --target the flags stay off the build scripts, which would write profiles of their own.)
            elseif ($Collect -or $Fast) { '--release', '--target', $triple }
            else { '--release' })
  & cargo build @kind -p larp --target-dir $TargetDir 2>&1 |
    ForEach-Object { "$_" } | Tee-Object -Variable said |
    Select-String -Pattern '^error|Finished|could not compile|without the Z-ROX mod menu|the trainer''s build' | Select-Object -Last 12
  $code = $LASTEXITCODE
  # Every error whole, and in a dev build the warnings: nobody has to build again to read them.
  if ($code -ne 0) { $said | Select-String -Pattern '^error' -Context 0, 14 | Select-Object -First 12 | ForEach-Object { Write-Host $_ } }
  elseif ($Dev) { $said | Select-String -Pattern '^warning: (?!`)' -Context 0, 4 | Select-Object -First 8 | ForEach-Object { Write-Host $_ } }
  $built = $sw.Elapsed.TotalSeconds
  if ($code -eq 0) {
    $folder = if ($Diag) { 'diag' } elseif ($Capture) { 'capture' } elseif ($Dev -and $Full) { 'devrel' } elseif ($Dev) { 'quick' }
              elseif ($Collect -or $Fast) { "$triple\release" } else { 'release' }
    if ((Test-DevExe "$TargetDir\$folder\larp.exe") -ne [bool]$Dev) {
      Write-Host "$(if ($Dev) { 'NO DEV TOOLS IN THIS DEV BUILD' } else { 'THE DEV TOOLS ARE IN THIS BUILD, which is none' }): $TargetDir\$folder\larp.exe (docs/topics/live.md `"The dev build`")"
      $code = 6
    }
  }
  foreach ($one in ($Test -split ',' | Where-Object { $_ })) {
    if ($code -ne 0) { break }
    $crate, $filter = $one -split ':', 2
    $features = if ($Dev) { @{ 'larp' = 'dev'; 'larp-gpu' = 'monitors'; 'larp-hle' = 'monitors'; 'victory-zrox' = 'live' }[$crate] }
    $how = @($kind | Where-Object { $_ -notin '--features', 'dev', 'diagnostics', 'capture' }) + @(if ($features) { '--features', $features })
    # C3HUNT: the mod menu's crates are no part of this workspace: their own manifest, their own plain test profile.
    $menu = @{ 'zrox-trainer' = 'mods\trainer'; 'zrox' = 'crates\zrox'; 'zrox-rt' = 'crates\zrox-rt'; 'zrox-layout' = 'crates\zrox-layout' }[$crate]
    if ($menu) { $how = @('--manifest-path', "$repo\Addons\zrox\game\$menu\Cargo.toml") + @(if ($Dev -and $crate -eq 'zrox-trainer') { '--features', 'live' }) }
    # (Four at once at most: a whole suite at once on the card has taken the PC down.)
    $told = & cargo test @how -p $crate --target-dir $TargetDir -- --test-threads 4 @(if ($filter) { $filter -split ' ' }) 2>&1 | ForEach-Object { "$_" }
    $code = $LASTEXITCODE
    $told | Select-String -Pattern '^test result|^error|FAILED|panicked at|^    .*::.*$' -Context 0, $(if ($code) { 6 } else { 0 }) | Select-Object -First $(if ($code) { 40 } else { 12 }) | ForEach-Object { Write-Host $_ }
    Write-Host "tests of $one exit $code"
  }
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
  Write-Host ("build exit {0} in {1:N0} s at {2}" -f $code, $(if ($built) { $built } else { $sw.Elapsed.TotalSeconds }), $head.Substring(0, [Math]::Min(8, $head.Length)))
} finally {
  Remove-Item $lock -ErrorAction SilentlyContinue
  Add-Content $locklog "$(Get-Date -Format s) released: $what"
}
exit $code
