# (C3RELEASE) Makes the release package (docs/topics/release.md): builds larp.exe into
# Work\target-release with probes\Build.ps1 -Fast (under the build lock), then lays out
# Work\release\Adg-Larp-NVIDIA-<date>-<commit>\ and its .zip:
#   larp.exe                 ours (GPL-3.0-or-later): the layer, the Z-ROX trainer and the
#                            replacement shaders carried inside it
#   D3D12\D3D12Core.dll      Microsoft's Agility SDK runtime 1.620.2 (nuget Microsoft.Direct3D.D3D12,
#                            its "distributable files"), unmodified
#   streamline\              NVIDIA Streamline 2.14.16's interposer and the plugins larp asks for,
#                            DLSS and DLSS frame generation's models, unmodified and signed
#   xess\                    Intel's XeSS frame generation and XeLL (SDK 3.0.2), unmodified and signed
#   licenses\                each of those files' licence
#   README.txt, LICENSE.txt  apps\larp\package\README.txt, the GPL
# Third parties' DLLs stay files of their own beside larp.exe: their licences let them be
# distributed with an application, not made part of a GPL program.
#
#   powershell -NoProfile -File probes\Package.ps1 [-NoBuild]
# Paths are the repository's (Work\) and the tools' folder's (paths.ps1) unless named.
# -Commit names the package by another commit of the same tree (a published one).
param([switch]$NoBuild, [string]$Commit = '',
      [string]$Agility = '', [string]$Streamline = '', [string]$Xess = '')
. (Join-Path $PSScriptRoot 'paths.ps1')
$Agility = Resolve-Ours $Agility; $Streamline = Resolve-Ours $Streamline; $Xess = Resolve-Ours $Xess
if (-not $Agility) { $Agility = "$Deps\agility-1.620.2\pkg" }
if (-not $Streamline) { $Streamline = "$Deps\streamline-v2.14.16" }
if (-not $Xess) { $Xess = "$Deps\xess-sdk-3.0.2" }
$ErrorActionPreference = 'Stop'
$repo = Split-Path $PSScriptRoot
$target = Join-Path $repo 'Work\target-release'
# The libraries' panic messages name their source files under %USERPROFILE%\.cargo, which would
# put the builder's Windows account name into a published program.
$cargoHome = if ($env:CARGO_HOME) { $env:CARGO_HOME } else { Join-Path $env:USERPROFILE '.cargo' }
if (-not $NoBuild) {
  $env:RUSTFLAGS = "--remap-path-prefix=$cargoHome=cargo"
  powershell -NoProfile -File (Join-Path $PSScriptRoot 'Build.ps1') -TargetDir $target -Fast -Who 'Package.ps1 release package'
  if ($LASTEXITCODE -ne 0) { Write-Host "build failed ($LASTEXITCODE): no package"; exit 1 }
}
$exe = Join-Path $target 'release\larp.exe'
if (-not (Test-Path $exe)) { Write-Host "no $exe"; exit 1 }
$text = [Text.Encoding]::GetEncoding(28591).GetString([IO.File]::ReadAllBytes($exe))
foreach ($private in $cargoHome, $env:USERPROFILE, $env:USERPROFILE.Replace('\', '/')) {
  if ($text.IndexOf($private, [StringComparison]::OrdinalIgnoreCase) -ge 0) {
    Write-Host "larp.exe names this account's folder: no package (build it without -NoBuild)"; exit 1
  }
}
if (Test-DevExe $exe) { Write-Host 'larp.exe is a dev build, with the live line in it: no package (docs/topics/live.md "The dev build")'; exit 1 }
$commit = if ($Commit) { $Commit } else { (git -C $repo rev-parse --short HEAD).Trim() }
$dirty = if (git -C $repo status --porcelain -- apps crates shaders Addons Cargo.toml Cargo.lock) { '-dirty' } else { '' }
$name = "Adg-Larp-NVIDIA-$(Get-Date -Format yyyyMMdd)-$commit$dirty"
$out = Join-Path $repo 'Work\release'
$dir = Join-Path $out $name
if (Test-Path $dir) { Remove-Item -Recurse -Force $dir }
New-Item -ItemType Directory -Force $dir, "$dir\D3D12", "$dir\streamline", "$dir\xess", "$dir\licenses" | Out-Null

Copy-Item $exe $dir
Copy-Item (Join-Path $Agility 'build\native\bin\x64\D3D12Core.dll') "$dir\D3D12"
Copy-Item (Join-Path $Agility 'LICENSE.txt') "$dir\licenses\Microsoft-DirectX-Agility-SDK-LICENSE.txt"
$bin = Join-Path $Streamline 'bin\x64'
foreach ($f in 'sl.interposer.dll', 'sl.common.dll', 'sl.dlss_g.dll', 'sl.reflex.dll', 'sl.pcl.dll',
                'nvngx_dlssg.dll', 'nvngx_dlss.dll', 'nvngx_dlssd.dll') {
  Copy-Item (Join-Path $bin $f) "$dir\streamline"
}
Copy-Item (Join-Path $Streamline 'license.txt') "$dir\licenses\NVIDIA-Streamline-LICENSE.txt"
Copy-Item (Join-Path $Streamline '3rd-party-licenses.md') "$dir\licenses\NVIDIA-Streamline-3rd-party-licenses.md"
Copy-Item (Join-Path $bin 'nvngx_dlss.license.txt') "$dir\licenses\NVIDIA-DLSS-LICENSE.txt"
Copy-Item (Join-Path $bin 'reflex.license.txt') "$dir\licenses\NVIDIA-Reflex-LICENSE.txt"
foreach ($f in 'libxess_fg.dll', 'libxell.dll') { Copy-Item (Join-Path $Xess "bin\$f") "$dir\xess" }
Copy-Item (Join-Path $Xess 'LICENSE.txt') "$dir\licenses\Intel-XeSS-SDK-LICENSE.txt"
Copy-Item (Join-Path $Xess 'third-party-programs.txt') "$dir\licenses\Intel-XeSS-SDK-third-party-programs.txt"
# AMD's RCAS is part of larp.exe (crates\larp-gpu\src\sharpen); its MIT licence asks for its notice.
Copy-Item (Join-Path $repo 'crates\larp-gpu\src\sharpen\LICENSE.txt') "$dir\licenses\AMD-FidelityFX-RCAS-LICENSE.txt"
# So is AMD's D3D12 Memory Allocator (crates\larp-gpu\d3d12ma, MIT).
Copy-Item (Join-Path $repo 'crates\larp-gpu\d3d12ma\LICENSE.txt') "$dir\licenses\AMD-D3D12MemoryAllocator-LICENSE.txt"
# truekeys' code is part of larp.exe (crates\larp-controls); its MIT licence asks for its notice.
Copy-Item (Join-Path $repo 'crates\larp-controls\LICENSE-MIT') "$dir\licenses\truekeys-LICENSE-MIT.txt"
Copy-Item (Join-Path $repo 'crates\larp-controls\THIRD-PARTY.md') "$dir\licenses\truekeys-THIRD-PARTY.md"
# So is Villain-FPV's (Addons\first-person, GPL), which holds fp-drivecam (MIT).
Copy-Item (Join-Path $repo 'Addons\first-person\CREDITS.md') "$dir\licenses\Villain-FPV-CREDITS.md"
Copy-Item (Join-Path $repo 'Addons\first-person\src\drivecam\LICENSE-fp-drivecam.md') "$dir\licenses\fp-drivecam-LICENSE-MIT.md"
Copy-Item (Join-Path $repo 'LICENSE') "$dir\LICENSE.txt"
(Get-Content (Join-Path $repo 'apps\larp\package\README.txt') -Raw).Replace('{VERSION}', $name) |
  Set-Content "$dir\README.txt" -Encoding utf8

$zip = "$dir.zip"
if (Test-Path $zip) { Remove-Item -Force $zip }
Compress-Archive -Path "$dir\*" -DestinationPath $zip
$mb = { param($p) [math]::Round((Get-ChildItem $p -Recurse -File | Measure-Object Length -Sum).Sum / 1MB, 1) }
Write-Host "package $dir ($(& $mb $dir) MB), zip $zip ($([math]::Round((Get-Item $zip).Length / 1MB, 1)) MB)"
Get-ChildItem $dir -Recurse -File | ForEach-Object { '{0,10:N0}  {1}' -f $_.Length, $_.FullName.Substring($dir.Length + 1) }
