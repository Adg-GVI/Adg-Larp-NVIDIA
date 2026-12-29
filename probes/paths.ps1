# Where things are, for the scripts beside this one: $Root, the main checkout, also from a worktree (Cache, Data, Logs, Work and
# target are there and nowhere else), $Deps, the tools' folder beside it (its name with "-deps"), and Find-Game, the game's folder:
# the one LARP_GAME_DIR names, else one beside the main checkout. A relative path given to these scripts is the main checkout's.
$Root = & git -C $PSScriptRoot rev-parse --path-format=absolute --git-common-dir 2>$null
if ($Root) { $Root = Split-Path $Root }
elseif (Test-Path (Join-Path (Split-Path $PSScriptRoot) '.git')) { throw 'git does not say where the main checkout is' }
else { $Root = Split-Path $PSScriptRoot } # The sources without git.
$Deps = "$Root-deps"
function Find-Game {
  if ($env:LARP_GAME_DIR) { return $env:LARP_GAME_DIR }
  $found = Get-ChildItem (Split-Path $Root) -Directory -ErrorAction SilentlyContinue | Where-Object { Test-Path (Join-Path $_.FullName 'game_scarlett_master.exe') } | Select-Object -First 1
  if (-not $found) { throw 'no game beside the main checkout: LARP_GAME_DIR names its folder' }
  $found.FullName
}
# Whether an exe is a dev build: one with the live line and its tools in it (docs/topics/live.md "The dev build").
function Test-DevExe([string]$Exe) {
  [Text.Encoding]::GetEncoding(28591).GetString([IO.File]::ReadAllBytes($Exe)).IndexOf('LARP_LIVE', [StringComparison]::Ordinal) -ge 0
}
function Resolve-Ours([string]$Path) { if (-not $Path -or [IO.Path]::IsPathRooted($Path)) { $Path } else { Join-Path $Root $Path } }
