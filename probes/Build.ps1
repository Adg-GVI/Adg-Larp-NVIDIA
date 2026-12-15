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
param([Parameter(Mandatory = $true)][string]$TargetDir, [switch]$Diag, [switch]$Capture, [int]$LockWait = 7200,
      [string]$Dxc = 'E:\CGBJ-deps\dxc-1.10.2611\bin\x64\dxc.exe', [string]$Who = '')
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
  $sw = [Diagnostics.Stopwatch]::StartNew()
  # @(...) keeps one argument an array: a lone string would splat character by character.
  $kind = @(if ($Diag) { '--profile', 'diag', '--features', 'diagnostics' }
            elseif ($Capture) { '--profile', 'capture', '--features', 'capture' }
            else { '--release' })
  & cargo build @kind -p larp --target-dir $TargetDir 2>&1 |
    Select-String -Pattern '^error|Finished|could not compile|without the Z-ROX mod menu|the trainer''s build' | Select-Object -Last 12
  $code = $LASTEXITCODE
  $head = (git -C $repo log --oneline -1 | Out-String).Trim()
  Write-Host ("build exit {0} in {1:N0} s at {2}" -f $code, $sw.Elapsed.TotalSeconds, $head.Substring(0, [Math]::Min(8, $head.Length)))
} finally {
  Remove-Item $lock -ErrorAction SilentlyContinue
  Add-Content $locklog "$(Get-Date -Format s) released: $what"
}
exit $code
