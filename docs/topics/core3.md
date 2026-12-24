# Core 3: larp as the base

Core 3 is larp, a VIctory fork whose author shares zips. The user chose it on 2026-12-06 after a
drive (larpplay3): "3x smoother than ours", picture "1:1 on xbox". The same day it became the
only system: its workspace is the repository's root (`apps/larp`, `crates/larp-*`, `shaders/`),
and cores 1 and 2 left the tree (their code is in git history before the cleanup commit; their
docs stay as records, [INDEX.md](../INDEX.md) "Cores 1-2"). Decision: [decisions.md](../decisions.md) "Core 3". Taking the author's next zip:
[upstream.md](upstream.md) "larp".

## What larp does differently (code, larp's module comments)

- **Memory:** it hooks the title's own memory events instead of comparing pages:
  - the fed graphics heap through the copy queue (`heapfeed`);
  - write-combined ranges, final from unlock to lock (`wcheap`, `finals`);
  - the title's stream pager, replaced by an arena (`pager`);
  - streamed buffers (`pieces`), streamed mip handles on the card (`mips`), reserved buffers
    (`sparse`);
  - budgets (`cardmem`, `hostmem`).
- **Ray tracing:** it hooks XboxBvhBuilder's prebuild, build, rehydrate and copy, and builds
  native DXR structures (`rt.rs`, `bvh.rs`).
- **Replacement shaders:** 85 rewritten title programs (`shaders/replace`), and patches of title
  programs by hash (`larp-shader` `emit/by_hash`).
- **Pipelines load before the game starts** ([pipelines.md](pipelines.md)). Every creation of
  earlier runs, and on a first launch every one the title is known to make, is queued at launch;
  draws wait for them while the title's watchdog is fed. Each compiled pipeline is its own blob
  file (`pipeline/blobs.rs`), named by a hash of its description.
- **Settings:** `settings.ini` in the data folder, the F10 menu, and `LARP_*` variables.
- **NVIDIA driver profile** (`nvprofile.rs`): it sets the shader heap setting 0x001abc0f, bit
  0x40000000 (needs administrator rights once). The driver matches the profile by file name,
  so every `larp.exe` on this PC has it once it is written (`larp.exe nvprofile` exit 0 for the
  c3bench and c3sixty builds, 2026-12-06).
- **Frame generation:** DLSS frame generation through Streamline (`streamline.rs`, `dlssfg.rs`),
  with Reflex.

## Kept as larp has it (the user)

- The pre-launch pipeline load, and all of larp's settings: the file, the menu, the variables.
- Its cache: `E:\CGBJ\Cache` (until 2026-12-06 `E:\VictoryRecord\larp-cache`), built during the
  user's larp runs, is core 3's play cache:
  - `pipelines/blobs`: 80,304 entries;
  - `shaders`, `images`, `dstorage`;
  - the list of 83,513 title creations, queued at each start.
  A blob is used again while its pipeline's description, translation included, is unchanged.
  A translator change compiles only the pipelines it touches.
- Experiments use a copy of the play cache, never the play cache itself
  ([decisions.md](../decisions.md) "Experiments use their own `VICTORY_CACHE_DIR`").

## Building and running

Where every file lives: [workflow.md](workflow.md) "Where things live".

- **Requirements:** Windows 10/11 x64, Rust (pinned in `rust-toolchain.toml`), a C++17 compiler,
  and `dxc` (the one `DXC` names, else the newest of the Windows Kits, else `dxc` on the path).
  Plainly: `cargo build --release -p larp`, then
  `target\release\larp.exe run <game dir>\<the title's exe> --execute`.

- **Build:** `probes\Build.ps1 -TargetDir <dir>` from the root (under the lock), which runs
  `cargo build --release -p larp --target-dir <dir>` with `DXC` pointing at
  `E:\CGBJ-deps\dxc-1.10.2611\bin\x64\dxc.exe`. The Windows Kits dxc 1.6 refuses two
  replacement shaders. `apps/larp/build.rs` compiles `shaders/replace` into `target/shader-replace`.
- **The play build** is `E:\CGBJ\target\release\larp.exe` (until 2026-12-06
  `E:\VictoryRecord\target-orch-core3`). Builds at other paths share its driver profile setting
  (matched by file name; check with `larp.exe nvprofile`, exit 0). Without the setting, larp lost
  the device twice (play-20261206-023701, play-20261206-031331).
- **Runtime:**
  - the Agility SDK 620's `D3D12Core.dll` in `D3D12\` beside the exe (from PIX 2611.19);
  - `LARP_SHADER_REPLACE` (the compiled replacements; the scripts use their own checkout's
    `target\shader-replace`, which the larp-gpu build writes: until C3LAMP, 2026-12-23, the
    author's compiled set of 2026-12-06, so one changed since did not run);
  - `LARP_DLSS_PATH` and `LARP_STREAMLINE_DIR` (`E:\CGBJ-deps\streamline-v2.14.16\bin\x64`);
  - `LARP_GAME_DIR` (`E:\GTA 6`), `LARP_CACHE_DIR` (`E:\CGBJ\Cache`), `LARP_DATA_DIR`
    (`E:\CGBJ\Data`, the user's saves and settings).
- **Launchers:** the user's `GTA6_Larp.bat`; `probes\Play.ps1` (a play session we start);
  `probes\Run.ps1` and `Run-Bench.ps1` (test runs on copies in `Work\`). All hold the lock and
  stop at `Work\device-lost.txt`.
- **Logs:** `E:\CGBJ\Logs` (`probe-play.log`, `probe-<tag>.log`, `play-<time>.log`). A device
  loss writes a report: the submissions in flight, their lists' pipelines, and DRED with
  `LARP_D3D12_DRED=1` (off unless asked for).

## Where it stands (larpplay3 = play-20261206-033728, measured)

- 17 min, no device loss (the earlier two runs lost it 1-2 min into the world).
- The title's frames ran at a median of 23 fps (18-29 by minute), 4,000-9,000 draws a frame.
  Frame generation 2x through Streamline doubles what is shown; that, and Streamline's pacing,
  is the smoothness the user saw (inferred).
- To fix (the error-free rule):
  - 2 `regions` errors at 01:48:47: a window of title memory made partly over a buffer the
    card owns;
  - frame generation switched off 3 times after long frames;
  - 50 Streamline "frame over 100 ms" warnings;
  - a refused unordered buffer view (format 39, count 0);
  - a buffer view not on an element (stride 12).

## Lines of work (agents)

| Line | Done means |
|---|---|
| C3TOOLS | Build-Core3, Run-Core3 and Play-Core3 under the lock; runlog reads larp's logs (frame lines, presents, every WARN/ERROR kind, the removal report); window front and crash dialog off for unattended runs; the world clock held for A/B |
| C3BENCH | the bench on core 3: Z-ROX mods load in larp's loader, present times between the trainer's marks (`benchrun`), Run-Bench and AB-Report; the default plan is real-world (the title's own traffic and people, a street-level route; clock and weather pinned), the clean plan an option; a "Run benchmark" entry in the F10 menu that does not capture the user's input (the user, 2026-12-06) |
| C3EXTRAS | the clock and game time, widescreen, picture meters and pixel watch, the frame recorder |
| C3ERRORS | larpplay3's errors and warnings fixed from their causes |
| C3INPUT | all our input on core 3 and on by default: keyboard and mouse, glyphs, DualShock, camera, map cursor, vehicle; larp's input off |
| C3MENU | the mod menu and the trainer's menu on core 3, after C3BENCH and C3INPUT |
| C3LESSONS | the audit of cores 1-2 lessons and fixes against larp's code (list below): each candidate named with the core 3 data that would confirm it |
| C3SIXTY | native 60 in real play (23 fps now): where a core 3 frame's time goes, then the levers |
| C3DLSS5 | DLSS 5 (NVIDIA's 3D-guided neural rendering) through Streamline, on in the F10 menu (below) |

### Our additions to bring over (code paths in the main tree)

| Addition | Where it lives now |
|---|---|
| Mod menu and trainer, through Z-ROX mods | on core 3 (C3MENU): the trainer's own menu, linked by `mod_menu`/`VICTORY_ZROX`; F10's Mods and Keys pages ([core3-additions.md](core3-additions.md) "Mod menu (C3MENU)") |
| Benchmark flight | brought over (C3BENCH): "Benchmark" below |
| Key glyphs (button prompts) | on core 3: `larp-controls` ([controls.md](controls.md) "Button prompts") |
| Game clock and game time | on core 3: `larp-hle` `gameclock.rs`, `gametime.rs` (below, "Our additions on core 3") |
| Widescreen | on core 3: `larp-hle` `widescreen.rs` (below) |
| Map cursor | on core 3: `larp-controls` `worldmap.rs`, `mapview.rs` |
| Picture meters | on core 3: `larp-gpu` `meters.rs` (below); pixel watch left |
| Frame recorder and replay | left: `victory-gpu/src/replay`, `tcap`, [replay.md](replay.md) (below) |

- **All our input comes over and is the default** (the user, 2026-12-06): below, "Our input on
  core 3".
- Not brought over: warm (`apps/victory/src/warm.rs`); larp's pre-launch load does that job.
- Why our parts go onto larp, not larp into our tree as a core: larp's gains span every crate
  (loader hooks, HLE memory feeds, app hooks, translator, GPU host): 137 shared files differ and
  ~3.3 MB is larp's alone, against ~0.8 MB of our largely separate modules (cratecmp, 2026-12-06).

### Our additions on core 3

What came over and how it runs on core 3 (input, clock, game time, widescreen, meters, the
benchmark, larpplay3's errors, DLSS 5, the frame generation gate):
[core3-additions.md](core3-additions.md).

**The F3 panel's first rows** (C3PCINFO; `larp-gpu` `overlay/pc.rs`, `perf.rs` `Sampler::pc`), from
the top, each asked of the PC it runs on:

- the build's name and the day larp.exe was linked (UTC, its PE header);
- GPU: the name of the adapter the device is on; its busy share (the frame line's), the game's
  memory on it;
- CPU: Windows' name of it; the whole PC's busy share over the last second (`GetSystemTimes`);
- RAM: the memory installed; the share and size in use by everything that runs (the `RAM` row
  further down is the game's own).

Names lose the maker and trademark signs (`pc::short`); one too long to stand beside its figures has
a row of its own. A panel higher than the output is drawn smaller (`overlay::corner_look`).

### Lessons of cores 1-2 to check against larp (candidates, not confirmed)

| Lesson | Where it is recorded |
|---|---|
| No whole pool of workers above normal priority (0x10E bluescreen) | decisions.md "Safety of the PC" |
| Tile mappings: never NULL, page tables made once (fg2's loss, no fault and no breadcrumbs; larp's `sparse` unmaps to NULL) | display.md "The fg2 loss", core2-sync.md "The floor" |
| Frame generation switched on only after steady frames (fgon's Xid 13) | history/core2.md C2FG2 |
| Wave64 programs on 32-lane waves (the twin form) | shaders.md "Wave64 programs" |
| Dispatches over 65,535 groups run in pieces | shaders.md "Dispatches over 65,535 groups" |
| NVIDIA's compiler assertion on a shared atomic add of `0 - x`; mesh programs past 32 KiB | history/shaders.md C2PIPE 1 |
| Picture faults fixed in core 1 (trees, water, decals) | history/picture.md |
| Runs at one world clock; the window in front; crash dialog off; each experiment on its own cache | decisions.md, memory notes |

A lesson moves to core 3 only once a core 3 run's data names the fault ("A cause is confirmed
only by the game's own data", `CLAUDE.md`).
