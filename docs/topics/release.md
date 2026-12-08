# The release package (C3RELEASE)

What a player gets, how it is made, and what `larp.exe` does when started with no arguments.

## The package

`probes\Package.ps1` builds larp.exe into `Work\target-release` (with `Build.ps1`, under the
lock) and lays out `Work\release\Adg-Larp-NVIDIA-<date>-<commit>\` and its zip:

| Path | What | Why it is a file of its own |
|---|---|---|
| `larp.exe` | the layer, the Z-ROX trainer, the replacement shaders (`build.rs` `carried`) | ours (GPL) |
| `D3D12\D3D12Core.dll` | Microsoft's Agility SDK runtime 1.620.2 (nuget `Microsoft.Direct3D.D3D12`, in `E:\CGBJ-deps\agility-1.620.2`) | the D3D12 loader reads it from `.\D3D12\` beside the program (`agility.rs`); its licence allows the file as distributed, not as part of a program under a source-disclosing licence |
| `streamline\` | Streamline 2.14.16's `sl.interposer`, `sl.common`, `sl.dlss_g`, `sl.reflex`, `sl.pcl`, `nvngx_dlssg.dll`, `nvngx_dlss.dll` | signed by NVIDIA and checked as files; NVIDIA's licences allow them distributed with an application |
| `licenses\`, `LICENSE.txt`, `README.txt` | each third party's licence, the GPL, `apps\larp\package\README.txt` | |

Not shipped, linked in the README: DLSS 5's `nvngx_dlssnr.dll` (266 MB, from NVIDIA's RTX Remix
package, [core3-additions.md](core3-additions.md) "DLSS 5") into `dlss5\`, and AMD's FidelityFX
runtime into `fsr\`. The Visual C++ 2015-2022 runtime (larp.exe imports `MSVCP140.dll` and
`VCRUNTIME140.dll`) is linked too.

## No arguments: the play (`apps/larp` `play.rs`)

- `larp-folders.ini` beside the program names the game, data and cache folders. At the first
  start, or when it is missing or wrong, the program asks: Windows' folder picker for each
  (Cancel keeps the folder shown: the earlier choice, else `%LOCALAPPDATA%\larp\data|cache`),
  the game folder checked for `game_scarlett_master.exe`, data and cache apart from each other
  and from the game, then Enter to keep. `larp setup` asks again and plays.
- Each variable already set wins: `LARP_GAME_DIR`, `LARP_DATA_DIR`, `LARP_CACHE_DIR`; then
  `LARP_STREAMLINE_DIR` and `LARP_DLSS_PATH` = `streamline\`, `LARP_DLSS5_PATH` = `dlss5\` and
  `LARP_FSR_PATH` = `fsr\` where those folders exist beside the program.
- The carried replacement shaders are written once per set to
  `<cache>\shader-replace\<16 hex of their hash>` and named by `LARP_SHADER_REPLACE`.
- NVIDIA's driver profile (`larp nvprofile`): when writing it needs administrator rights, the
  program asks, then Windows asks once (`Start-Process -Verb RunAs`).
- Then `run <game>\game_scarlett_master.exe --execute`. Apply and restart starts the program again
  with no arguments: the same folders. An error before the game waits for Enter, so a double
  click's window can be read.

## Tests

`play::tests`: the folders file reads back what it wrote; data and cache apart, not in the game
folder; the replacements carried (at least 80 compiled).
