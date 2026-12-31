# The release package (C3RELEASE)

What a player gets, how it is made, and what `larp.exe` does when started with no arguments.

## The package

`probes\Package.ps1` builds larp.exe into `Work\target-release` (with `Build.ps1 -Fast`, the play build's way, under the
lock) and lays out `Work\release\Adg-Larp-NVIDIA-<date>-<commit>\` and its zip:

| Path | What | Why it is a file of its own |
|---|---|---|
| `larp.exe` | the layer, the Z-ROX trainer, the replacement shaders (`build.rs` `carried`) | ours (GPL) |
| `D3D12\D3D12Core.dll` | Microsoft's Agility SDK runtime 1.620.2 (nuget `Microsoft.Direct3D.D3D12`, in `<deps>\agility-1.620.2`) | the D3D12 loader reads it from `.\D3D12\` beside the program (`agility.rs`); its licence allows the file as distributed, not as part of a program under a source-disclosing licence |
| `streamline\` | Streamline 2.14.16's `sl.interposer`, `sl.common`, `sl.dlss_g`, `sl.reflex`, `sl.pcl`, `nvngx_dlssg.dll`, `nvngx_dlss.dll`, `nvngx_dlssd.dll` (Ray Reconstruction, 46 MB) | signed by NVIDIA and checked as files; NVIDIA's licences allow them distributed with an application |
| `xess\` | Intel's `libxess_fg.dll` and `libxell.dll` (XeSS SDK 3.0.2) | signed by Intel; its licence allows them distributed unmodified |
| `licenses\`, `LICENSE.txt`, `README.txt` | each third party's licence, the GPL, `apps\larp\package\README.txt` | |

Not shipped, linked in the README: DLSS 5's `nvngx_dlssnr.dll` (266 MB, from NVIDIA's RTX Remix
package, [core3-additions.md](core3-additions.md) "DLSS 5") into `dlss5\`, and AMD's FidelityFX
runtime into `fsr\`. The Visual C++ 2015-2022 runtime (larp.exe imports `MSVCP140.dll` and
`VCRUNTIME140.dll`) is linked too.

The build rewrites the libraries' source paths (`--remap-path-prefix`, `%USERPROFILE%\.cargo` to
`cargo`), and the script refuses a larp.exe that names the builder's account folder: a published
program carries no personal path.

## No arguments: the play (`apps/larp` `play.rs`)

- `larp-folders.ini` beside the program names the game, data and cache folders. At the first
  start, or when it is missing or wrong, the program asks: Windows' folder picker for each
  (Cancel keeps the folder shown: the earlier choice, else `%LOCALAPPDATA%\larp\data|cache`),
  the game folder checked for `game_scarlett_master.exe`, data and cache apart from each other
  and from the game, then Enter to keep. `larp setup` asks again and plays.
- Nothing else is asked: what the player owns ([ultimate.md](ultimate.md)) and Spotify ([spotify.md](spotify.md)) are set up
  in the running game, in the F10 menu's Addons tab.
- Each variable already set wins: `LARP_GAME_DIR`, `LARP_DATA_DIR`, `LARP_CACHE_DIR`; then
  `LARP_STREAMLINE_DIR` and `LARP_DLSS_PATH` = `streamline\`, `LARP_DLSS5_PATH` = `dlss5\`,
  `LARP_FSR_PATH` = `fsr\` and `LARP_XESS_PATH` = `xess\` where those folders exist beside the program.
- The carried replacement shaders are written once per set to
  `<cache>\shader-replace\<16 hex of their hash>` and named by `LARP_SHADER_REPLACE`.
- NVIDIA's driver profile (`larp nvprofile`): when writing it needs administrator rights, the
  program asks, then Windows asks once (`Start-Process -Verb RunAs`).
- Then `run <game>\game_scarlett_master.exe --execute`. Apply and restart starts the program again
  with no arguments: the same folders. An error before the game waits for Enter, so a double
  click's window can be read.

## Publishing on GitHub (github.com/Adg-GVI/Adg-Larp-NVIDIA)

- **Identity (the user, 2026-12-08):** commits there are made as `Adg
  <366408438+Adg-GVI@users.noreply.github.com>` (author and committer, `GIT_AUTHOR_*` and
  `GIT_COMMITTER_*`), as this clone's local git config says: a new clone needs that setting first. Never on GitHub's own pages.
- The public branch's commits were made again on 2026-12-24 with the same trees, messages and dates: the ids here are the new ones,
  the zips' names keep the earlier ones. Its tags are moved, never deleted: a release whose tag goes becomes a draft.
- The user, 2026-12-08: a fresh commit, without this tree's history. Remote `github`; the local
  branch `github-release` holds what was pushed: commits made with `git commit-tree` from main's
  tree (a temporary index), each on the last one pushed, so main's history never goes there.
- Left out of that tree: `.github/workflows/ci.yml` (larp's CI: it would need dxc 1.10 on the
  runner, and the sign-in has no `workflow` scope). The user's choice, 2026-12-08.
- The release: `probes\Package.ps1 -Commit <the pushed commit>`, then
  `gh release create v<date> <zip> --repo Adg-GVI/Adg-Larp-NVIDIA --target <commit>`. The first,
  v2026.12.08 on 90f9431 (sign-in: `gh auth login` as Adg-GVI, done by the user).
- **Pushing:** git's own saved sign-in does not work there (403); push with gh's:
  `git -c credential.helper= -c "credential.helper=!gh auth git-credential" push github <commit>:refs/heads/main`.
  Pushed since: cb60476, 48f4e78 (2026-12-10), 2cb941a (2026-12-15), 1686d55 (main 2f2279f), 26f3cf8 (main 1a568ce),
  33394b7 (main 97b6c62), 730cc46, f54e685 (main 500f514), d1f13aa (Spotify's setup: four files, no release),
  cbc4bdb (main 6886b5b), 7dfb18b (main 6177318).
- **The second release, v2026.12.17 on 1686d55:** the zip unpacked, played with no arguments (run
  c3release2), then published; SHA-256 63dfd0d6...86f5. A new larp.exe knows none of the stored
  pipelines (`known=0`), so its first start checks them all: 3 min 8 s at the menu, none compiled.
- **The third release, v2026.12.22 on 26f3cf8:** first person, DLSS Quality with model M, bandaid's, vodka's and
  larp-more-better's frame time, XeSS, the exe built with `-Fast` (needs AVX2, as the title). SHA-256 067009f0...34ae. Published without a
  full start: run c3release3 was closed at the menu after half a minute, as the user asked (no warning or error until then), and the
  notes say so.
- **The fourth release, v2026.12.24 on 33394b7:** C3FREEZE, C3V9, C3LAMP, C3D5, C3FRONT2, C3XELL, C3OPEN. SHA-256 f34b6f7b...3363.
  The zip (the same larp.exe, an earlier readme) played from a new folder, a classic console, no arguments, to the end of a benchmark
  flight (c3release4): 233 s at the menu (`known=0`), no error. Uploaded with `gh release create --draft`, GitHub's own digest
  compared, then `gh release edit --draft=false --latest`. Open: unpacking over the release before, a long play of the zip.
- **The fifth release, v2026.12.25 on f54e685:** C3SPOTIFY, C3CH3, C3RR with C3RAW, C3XE2X; 89 MB with Ray Reconstruction's model.
  SHA-256 30baa687...08ad. The zip played from a new folder, in a classic console, its questions answered by keys, to the end of a
  benchmark flight (c3release5): 193 s at the menu (`known=0`), no warning, no error. Spotify's setup is in the README
  ("Spotify") and the zip's readme, as the user asked. Open: setting Spotify up with the zip from start to end; unpacking over the
  release before; a long play of the zip.
- **The sixth release, v2026.12.29 on cbc4bdb:** all since the fifth: C3CRASH's guard, C3LIGHT, C3NIGHT, the presets, C3PT as an option, C3DLAA,
  C3HDR5, C3MENU3, C3TU, C3GTAP, C3CPU and C4NATIVE. 92 MB, SHA-256 8fb1d372...62d8 (GitHub's own the same). The files played from a new
  folder with no arguments to the end of a benchmark flight (c3release6), one warning (`windowwatch`, 1.0 s at the start). The README asks that
  the build is not added to launchers: a request, as the GPL allows no such condition. Three readers checked the tree for private data, the
  facts and both readmes, a fourth the notes (nine sentences corrected). Open: unpacking over v2026.12.25, whose first start is estimated at
  20 to 25 minutes; its frame rate against v2026.12.25; a long play of the zip.
- **The seventh release, v2026.12.30 on 7dfb18b:** C3THIRDS alone. 92 MB, SHA-256 f3a20b66...74f0 (GitHub's own the same). The zip played from a new folder with no
  arguments to the end of a benchmark flight (c3release7), no warning, no error; all 172 compiled replacements are in its exe. The fix itself was seen in the dev build
  (c3rec2), not with the zip. Its F3 panel says 2026-12-29: the exe's link time in UTC. Open: unpacking over an older release, a long play of the zip.
- **Releases are not deleted on GitHub** (the user, 2026-12-30: "Dont delete old release"): v2026.12.29 stays beside v2026.12.30. On 2026-12-29 the four before it
  were deleted there at the user's word. Their zips and notes are in
  `Work\release\` and `Work\release\old-notes\`; their tags still stand. Release notes give no frame rates and do not compare speed (the user, the same day).

## Tests

`play::tests`: the folders file reads back what it wrote; data and cache apart, not in the game
folder; the replacements carried (at least 80 compiled).
