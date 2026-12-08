# Adg-Larp-NVIDIA

A compatibility layer that runs an Xbox Series title natively on Windows from files the user
supplies, tuned for NVIDIA RTX cards (made and tested on an RTX 5090). It is larp, a fork of
[VIctory](https://github.com/Marvisak/VIctory), with our additions on top. The program is still
`larp.exe` (NVIDIA's driver profile and shader cache follow the file name and path).

**This repository contains no game files, code or assets.** You need your own copy of the game.
It is not affiliated with or endorsed by the game's developer or publisher.

## How it got here

1. **VIctory, the base (to 2026-11-27).** Marvisak's VIctory: the loader, the console's runtime
   services, a Direct3D 12 back end and the shader recompiler. This tree began as the team tree
   CGBJ, merged from codec-d's `cool_fox` (the 7900 XTX speed work and the forks it carries),
   and became the NVIDIA line.
2. **Our own cores on VIctory (2026-11-27 to 2026-12-06), as `victory.exe`.**
   - **Core 1** was VIctory's design made faster and right on NVIDIA. It fixed picture faults
     (the band of old light at the bottom, black boxes over characters, water, mirrored skies),
     made the title's ray tracing run on the RT cores, and added DLSS and frame generation,
     true widescreen, keyboard and mouse, PlayStation pads, the F3 stats panel and the Z-ROX
     mod menu.
   - **Core 2** was a rewrite that models the console's memory on the card rather than checking
     every resource on the CPU.
   - Core 1 reached 51-53 ms a frame (about 19 fps rendered) on Chapter 1's boat. Their code left the tree on
     2026-12-06 (git history keeps it); their README is
     [docs/archive/victory-readme.md](docs/archive/victory-readme.md).
3. **The switch to larp (2026-12-06).** larp, another VIctory fork whose author shares source
   zips, hooks the title's own memory events, builds native ray-tracing structures and loads
   every pipeline before the game starts. In the user's drive it ran about three times smoother
   than ours, with a picture 1:1 with the Xbox. It became the only system that day, at the
   repository's root. What we had built on cores 1-2 was carried over, or rewritten on larp.

## Our additions on larp

Each edit we made in larp's own files is marked in the code with its line of work (`CGBJ C3...`).
Details are in [docs/topics/core3-additions.md](docs/topics/core3-additions.md) and the topic
named on each line.

**Controls** ([controls.md](docs/topics/controls.md))
- Keyboard and mouse, ours by default (`VICTORY_INPUT=larp` takes larp's):
  - a key map laid out as on the series' PC releases, with a map per situation that follows the
    title's own reading of the player (on foot, vehicle, menus, the map);
  - rebinding on the F10 Keys page;
  - 1:1 mouse look with the vehicle camera's hold;
  - unarmed left click attacks.
- PlayStation pads over HID with no emulation (DualShock 4, DualSense), and controller rumble
  0-100 %.
- Key glyphs: the game's own button prompts show the key that is bound.
- The title's map:
  - its cursor driven by the mouse;
  - waypoints land under the cursor;
  - the white ring drawn on the cursor at 21:9;
  - hovering picks only near the mouse;
  - the on-foot keys in a car.

**Picture and display** ([display.md](docs/topics/display.md), [hdr.md](docs/topics/hdr.md))
- True widescreen: the output takes the screen's shape (4296x1800 on 3440x1440) instead of a
  16:9 picture stretched over it.
- F10 picture settings: display resolution, window mode (borderless by default), native render
  (DLAA), render resolution.
- HDR10 output (off by default).
- Console profile: Series X (default) or Series S. Each console's back-buffer budget is sized to
  the output.
- DLSS 5 through NGX (card tested). Frame generation switches on only once frames are steady.
- The picture is held to the card's even beat on a present queue of its own: frames change on
  screen at an even pace.
- Placed views' junk words zeroed, so view shapes stop growing.
- The window comes to the front at start, and its title bar names the program.

**Smoothness and stability** ([core3-sixty.md](docs/topics/core3-sixty.md), [card-memory.md](docs/topics/card-memory.md))
- Game time: a frame over 66.7 ms no longer slows the world.
- The frame toward 60 fps:
  - long recording items deferred, and copy-queue runs sorted;
  - the title's job workers kept below its recording threads;
  - the XMA decoder visits only enabled contexts.
- Card memory:
  - kept mip textures capped at 768 MiB;
  - the alias pool shared on every card;
  - retired objects dropped on a thread that never blocks the frame (VRAM about 9-10 GB, was
    11-17).
- Hitches and hangs:
  - pipeline misses load their siblings, and drawn pipelines are kept;
  - the title's entity-map lookup no longer spins until its watchdog;
  - the trainer's memory checks no longer cause a hitch every 1.5 s.
- Errors fixed from their causes (runs read for every WARN and ERROR):
  - presents wait for the title's CPU gate;
  - frame generation is kept fed;
  - buffers taken under a window of title memory are judged correctly.
- Lessons of cores 1-2 ported behind switches, with counters: mesh records through the clamp,
  XOR texture layouts, tile-mapping journals.

**The F10 menu** ([core3-additions.md](docs/topics/core3-additions.md) "Mod menu")
- Changes wait for Apply, Apply and restart, or Discard. The menu opens at the start screen.
- Game page: Enter game, Run benchmark, Controller rumble, Restart the game, Exit game.
- Mods page: the Z-ROX trainer on or off, and opening it now.
- Keys page: our key map.
- Benchmark page: pick spots, phases and passes.

**The Z-ROX trainer, linked into the game** ([trainer.md](docs/topics/trainer.md), [zrox.md](docs/topics/zrox.md))
- The trainer is linked at load (no injector, no patched game file). It opens with F4, the Xbox
  button or RB + D-pad left, beside the F3 panel and sized to the screen.
- Ours on top of Z-ROX plus5:
  - Set cash / Clear cash;
  - Never wanted only clears stars, so mission prompts stay;
  - the saves follow "Play as";
  - the Ultimate Edition benefits given at start;
  - a benchmark camera.

**The benchmark** ([benchmark.md](docs/topics/benchmark.md), [benchmark-world.md](docs/topics/benchmark-world.md))
- The same flight every run: the trainer's camera visits fixed spots and flies fixed phases
  (settle, look, route, climb, circle, dash):
  - ten spots, from downtown to the beach;
  - the clock, date, weather and field of view held;
  - real traffic and people;
  - the camera kept out of parked vehicles;
  - no input reaches the game while it flies.
- Every frame is timed per segment:
  - average, median, 1 % low and the 99th percentile;
  - frames over 50 and 100 ms;
  - draws, video memory and RAM;
  - frames shown with frame generation.
  Two runs of the same plan compare one to one.
- From the game: F10's Benchmark page picks all spots or some, the phases and the passes, and
  shows the result for 60 s (the Game page's Run benchmark leads there).
- Unattended: `probes\Run-Bench.ps1 -Tag <name> -Spots <spots>`. It runs on copies of the cache
  and data, writes CSVs of segments and frames, and `python probes\runlog.py bench <name>`
  prints the table.

**Measuring instead of guessing** ([picture-meters.md](docs/topics/picture-meters.md), [core3-sixty.md](docs/topics/core3-sixty.md))
- The `LARP_SIXTY` line: where each frame's time goes.
- Picture meters, a stall watch that names long frames, and mip level returns per texture.
- A fixed world clock (`VICTORY_CLOCK`).
- `probes\runlog.py` and its MCP server read a run's log in a few hundred bytes.

**The release package** ([release.md](docs/topics/release.md))
- `probes\Package.ps1` builds larp.exe, which carries our replacement shaders and the trainer. It
  ships beside it Microsoft's D3D12 runtime and NVIDIA's Streamline and DLSS, each with its
  licence.
- Double-clicking larp.exe plays. At the first start it asks for the game, data and cache folders
  (`larp setup` asks again).

## Installing (the release package)

You need:
- Windows 10 or 11 (64-bit);
- an NVIDIA GeForce RTX card with a current driver;
- the [Visual C++ 2015-2022 Redistributable (x64)](https://aka.ms/vs/17/release/vc_redist.x64.exe),
  which most PCs already have;
- about 15 GB free for the cache;
- your own copy of the game (`game_scarlett_master.exe` 1.0.2.1 and its folder).

1. Unpack `Adg-Larp-NVIDIA-<date>-<commit>.zip` into a folder you may write to (not under
   Program Files). Keep `D3D12\` and `streamline\` beside `larp.exe`.
2. Double-click `larp.exe`. At the first start a folder picker asks, in turn, for:
   - the game folder (the one holding `game_scarlett_master.exe`);
   - the data folder (saves and settings: keep it, back it up);
   - the cache folder (compiled pipelines, about 11 GB once filled).

   Cancel keeps the folder shown. The choice is saved in `larp-folders.ini` beside the exe;
   `larp.exe setup` asks again.
3. Once, Windows asks for administrator rights to write one setting into NVIDIA's driver profile
   for `larp.exe` (its shader heap). Allow it.
4. The first start compiles every pipeline into the cache: tens of minutes. Later starts are
   quick. Keep the exe's name and folder: NVIDIA's driver keeps its own shader cache by the
   program's path.

In game:
- F10: settings, the benchmark and the key map;
- F3: the performance panel;
- F4 (after turning it on in F10 > Mods): the trainer.

Optional, not in the package, with links in its `README.txt`:
- DLSS 5's runtime, in a `dlss5\` folder beside the exe;
- AMD's FSR runtime, in `fsr\` (for other cards).

## Building from source

You need:
- Windows 10/11 x64;
- Rust (the version pinned in `rust-toolchain.toml`; rustup installs it);
- Visual Studio 2022's C++ tools (a C++17 compiler);
- dxc 1.10 or newer (from [DirectXShaderCompiler releases](https://github.com/microsoft/DirectXShaderCompiler/releases)),
  named by the `DXC` variable. The Windows Kits' dxc 1.6 refuses two of the replacement shaders.

```powershell
$env:DXC = '<dxc folder>\bin\x64\dxc.exe'
cargo build --release -p larp
```

The build compiles `shaders\replace` into `target\shader-replace` and builds the Z-ROX trainer
into larp.exe.
- To play from the build: `target\release\larp.exe` with no arguments works as the package does.
  It needs `D3D12\D3D12Core.dll` and `streamline\` beside it (from the package, or from
  [Microsoft.Direct3D.D3D12 1.620.2](https://www.nuget.org/packages/Microsoft.Direct3D.D3D12/1.620.2)
  and [NVIDIA Streamline](https://github.com/NVIDIA-RTX/Streamline/releases)).
- Or name each folder with a variable:
  ```powershell
  target\release\larp.exe run <game folder>\game_scarlett_master.exe --execute
  ```
- To make the package: `probes\Package.ps1`. It expects the Agility SDK and Streamline under
  `..\CGBJ-deps` (its `-Agility` and `-Streamline` name other folders).

## Documentation

[docs/INDEX.md](docs/INDEX.md) is the way in:
- the release package and the first start: [docs/topics/release.md](docs/topics/release.md);
- building and running in this tree (the lock, the scripts, the variables): [docs/topics/core3.md](docs/topics/core3.md) "Building and running";
- where every file lives: [docs/topics/workflow.md](docs/topics/workflow.md);
- where things stand: [docs/status.md](docs/status.md).

## Credits

- **[VIctory](https://github.com/Marvisak/VIctory)** by Marvisak and its contributors is the
  base of everything here. GPL-3.0-or-later; so is this fork.
- **larp**, by its author, is the fork of VIctory this tree is built on since 2026-12-06.
- **[Darner](https://git.gtahub.st/TrustNo1/Darner)** by TrustNo1 and its contributors
  (GPL-3.0): larp's own mouse and keyboard support was ported from its v2026.12.04.01 release.
- **[XCL](https://github.com/ivall/xcl)** by ivall and its contributors (GPL-2.0-only) was read
  for how the same title behaves under another layer. No code of it is here.
- **Z-ROX** (GPL-3.0-or-later): the trainer, its runtime and its menu (`zrox/`, its own
  README). Its plus5 release brings the free camera and the Key bindings page.
- Cores 1-2 carried the work of the cool_fox, fxceless, DexNom, Belobug, ZJOU and myokex forks
  and others; all are named in [docs/topics/upstream.md](docs/topics/upstream.md) "Credits".
- Changes were made with Claude Code.

## License

GPL-3.0-or-later. See [LICENSE](LICENSE).
