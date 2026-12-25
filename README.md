# Adg-Larp-NVIDIA

A compatibility layer that runs an Xbox Series title natively on Windows from files the user
supplies, tuned for NVIDIA RTX cards (made and tested on an RTX 5090). It is larp, a fork of
VIctory, with our additions on top. The program is still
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
  - native, from truekeys: keys drive the game's own actions
    and the mouse its cameras, menus and map directly, with no controller between;
  - keys and mouse settings on the F10 Keys page, kept in `controls.txt` in the data folder;
  - the controller takes over, prompts included, as soon as it is played with, and back.
- PlayStation pads over HID with no emulation (DualShock 4, DualSense), and controller rumble
  0-100 %.
- Button prompts: the game's own show the key that is bound, or with a controller the DualShock 4's
  or the Xbox buttons.
- The title's map:
  - its cursor driven by the mouse;
  - waypoints land under the cursor;
  - the white ring drawn on the cursor at 21:9;
  - hovering picks only near the mouse.

**First person and driving** ([fpv.md](docs/topics/fpv.md))
- Villain-FPV v1.4.0 (GPL-3.0-or-later) built in from its source: first person as
  the camera key's 4th step, a driving camera, mirrors and sun visors, gauges, manual gears, a field of view for each camera.
- F9 opens its menu. `VICTORY_FPV=0` leaves it out of a run.
- Ours: no black picture at a change into or out of first person (`VICTORY_FPV_FADE=1` leaves the title's in).

**Spotify** ([spotify.md](docs/topics/spotify.md))
- Your own Spotify in the game: the radio station WKTT plays it, with the song's cover, artist and title on the wheel, and the
  phone has a Spotify app: the song and its controls, search, your library (Liked Songs, Discover Weekly, playlists, albums) and
  the queue, with a controller or a keyboard. It needs Spotify Premium and a "Spotify Soloist API Key" of your own.
- How to set it up, step by step: [Setting up Spotify](#setting-up-spotify).
- `LARP_SPOTIFY=0` leaves it out of a run; `LARP_SPOTIFY_KEY` names another key file, `LARP_SPOTIFY_SOLOIST` another
  `soloist.exe`.

**Picture and display** ([display.md](docs/topics/display.md), [hdr.md](docs/topics/hdr.md))
- True widescreen: the output takes the screen's shape (4296x1800 on 3440x1440) instead of a
  16:9 picture stretched over it.
- F10 picture settings: display resolution, window mode (borderless by default), native render
  (DLAA), render resolution.
- HDR10 output (off by default).
- The lamps' ray-traced shadows work at every level (F10 > Untested > Ray-traced local shadows, with Apply and restart; Low, the game's
  own, is the default). Above Low they came in squares; Medium and Ultra are checked in the game
  ([lamp-shadows.md](docs/topics/lamp-shadows.md)).
- Console profile: Series X (default) or Series S. Each console's back-buffer budget is sized to
  the output.
- DLSS Ray Reconstruction (F10 > Picture > Upscaler > `dlss rr`; off by default; RTX cards): one NVIDIA model upscales the picture and
  cleans its ray-traced reflections and light. Where it cannot run, plain DLSS does. It gets the reflections, water and glass as their
  rays found them, at the picture's full render size (Reflections (DLSS RR) > `raw`, the default there), or after the game's own
  smoothing (`filtered`). It shows indoors, in glass, tiles and chrome; `raw` costs about 0.5 ms more of an RTX 5090's time. After
  larp-more-better, with Beer's raw reflections, and DropItLikeItsHot ([ray-reconstruction.md](docs/topics/ray-reconstruction.md)).
- DLSS 5 through NGX (off by default; needs an RTX 50 card, DLSS as the upscaler and NVIDIA's runtime, which you add). It works on the
  finished, tone-mapped picture before the game's interface, for 3.3 ms of the card's time at 3440x1440 on an RTX 5090. With HDR10 it
  is tested on the card only, not in the game.
- Frame generation switches on only once frames are steady.
- Frame generation by DLSS, FSR or Intel XeSS (F10 > Picture > Frame generator). XeSS makes 2x at most on cards not Intel's, and
  FSR 2x on any: with one of them chosen the menu offers only off and 2x.
- The picture is held to the card's even beat on a present queue of its own: frames change on
  screen at an even pace.
- Placed views' junk words zeroed, so view shapes stop growing.
- The window comes to the front at start, and its title bar names the program.

**Ray tracing on or off** ([ray-tracing-off.md](docs/topics/ray-tracing-off.md))
- F10 > Picture > Ray tracing (on by default; a change needs Apply and restart). `LARP_RAY_TRACING=0`
  or `1` overrides it for one run.
- Off is not software ray tracing. The game's 64 ray-tracing shaders run as replacements that trace
  no rays (`shaders/replace-nort`):
  - near and distant sun shadows and most light shadows search the depth picture on screen;
  - bounce light and reflections search the screen too and take the light found there, with the
    game's own sky and probe light where nothing is hit.
- At each start larp asks the card for its DirectX ray tracing tier. Below 1.1 (no RT cores, or a
  driver without it) it writes `ray_tracing = off` to the settings, and F10 refuses On with a
  warning.
- What off loses: only what is on screen can cast a shadow, bounce light or be reflected that way.
  Shadows from far-off (LOD) lights and lasers are missing, and particles pass through the world.
- Rooms are lit by what is on screen in them: daylight from a window behind the camera is missing.
- It does not raise the frame rate on an RTX 5090: in the one benchmark spot measured, the card's
  work stays within 0.2 ms a frame and the processor sets the pace. It is meant for cards without
  RT cores, and **has not been run on one yet**.

**Every pipeline on the first launch** ([pipelines.md](docs/topics/pipelines.md))
- The first launch finds all of the game's about 102,800 pipelines by itself and compiles them while
  the game stands at its menu. Before, it found about 50,000-60,000, and the others were compiled
  during play over several launches.
- The program carries a list of them as hashes and Direct3D state. The shaders themselves are read
  from your own copy of the game.
- Closed early, it goes on from there at the next start.
- Later starts wait at the menu only for what still has to be compiled. Stored pipelines load behind
  the loading screen; the bar says "Loading" instead of "Compiling".
- After an update of the graphics driver the menu compiles them again, instead of play stuttering.
- NVIDIA's driver keeps code of its own for each set of shaders, by the exe's folder, and a set it has none of could hold the picture at
  its first use. In play larp now makes one pipeline of each such set ahead, two at a time: about a minute at a later start, about an
  hour once after larp.exe came into a new folder with an old cache (25.3 ms a frame instead of 24.4 meanwhile). In a test start that
  loaded none of the pipelines earlier play had used, 320 of 691 first uses waited over 0.1 s, the longest 3.4 s; with most sets made
  (8,284 of 9,406) none of 168 did. It stops with under 25 GB free on the cache's or the driver's disk.
  `LARP_PIPELINES_AHEAD=0` leaves it out; `=12`, standing at the menu, does a new folder in about 5 minutes.
- Stored pipelines keep their texture samplers from start to start. Before, some starts loaded them with
  others, which broke the sun's shadows. The first start with this change compiles about 4,000 of them
  once more (10 minutes on the PC it was measured on).

**Less processor time a frame** ([bv-ports.md](docs/topics/bv-ports.md))
- From two sibling forks of larp, bandaid and vodka
  (GPL-3.0-or-later), and our own: 17 changes that leave the picture as it is. Measured in one spot of the city on the PC
  above, 4.2 +- 1.3 ms less of 52.5 ms a frame.
- Seven speedups of vodka 0.9 on top, on by default ([v9-ports.md](docs/topics/v9-ports.md)): in the same spot 1.1 +- 1.0 ms less of
  46.3 ms a frame, and the 99th percentile 66 ms instead of 72. A second run, with downtown too: 1.0 +- 2.4 ms less, 66 ms instead of 71.

**Smoothness and stability** ([core3-sixty.md](docs/topics/core3-sixty.md), [card-memory.md](docs/topics/card-memory.md))
- Game time: a frame over 66.7 ms no longer slows the world.
- The frame toward 60 fps:
  - long recording items deferred, and copy-queue runs sorted;
  - the title's job workers no longer above its recording threads;
  - the XMA decoder visits only enabled contexts.
- Card memory:
  - kept mip textures capped at 768 MiB;
  - the alias pool shared on every card;
  - retired objects dropped on a thread that never blocks the frame (VRAM about 10-13 GB on a 32 GB
    card).
- Hitches and hangs:
  - pipeline misses load their siblings, and drawn pipelines are kept;
  - the title's entity-map lookup no longer spins until its watchdog;
  - the trainer's memory checks no longer cause a hitch every 1.5 s;
  - a freeze for good, at the world's start or in play, is fixed: the game's recording threads could all wait for work none had begun;
  - larp's own console window no longer holds frames for 0.3-0.6 s or catches the mouse: where Windows counts it as larp's (a double click
    on Windows 10) the game runs in a process of its own beside it, and a start from a terminal no longer hands the front back to it;
  - with XeSS, making its swap chain no longer costs a long frame (about 0.7 s) as the world starts: it is made behind the loading picture.
- Crowded places and long play ([chapter3-play.md](docs/topics/chapter3-play.md)):
  - two crashes of the game's own are fixed: it wrote past the end of its pool of instance data (20,000 entries, now 40,000) and of its
    list of all that a frame draws (47,500, now 64,000), and both now have an end;
  - crackling sound: the game keeps 21 ms of sound ready, and one slow mix emptied it. Now it keeps 43 ms: no gap in seven test runs,
    where the game's own size would have had 51 in 2.5 minutes of one of them. The sound comes 21 ms later.
- Errors fixed from their causes (runs read for every WARN and ERROR):
  - presents wait for the title's CPU gate;
  - frame generation is kept fed;
  - buffers taken under a window of title memory are judged correctly;
  - a change of the picture's size in play leaves no more buffer errors;
  - with XeSS, Intel's XeLL no longer refuses frames after a death.
- Lessons of cores 1-2 ported behind switches, with counters: mesh records through the clamp,
  XOR texture layouts, tile-mapping journals.

**Sharper streaming, sized to the PC** ([lmb-ports.md](docs/topics/lmb-ports.md))
- Object distance is doubled by default (`lod_scale = 2` in `settings.ini`).
- On a card with 20 GB or more DLSS renders two thirds of each side by default (`upscaler_mode = default`; Quality, model M), the
  textures at the level the game asks for at that size, read 16 times along slanted surfaces. Elsewhere it stays at half. Model M
  keeps the road's grain while the camera moves, where K, NVIDIA's default for Quality and DLAA, smears it.
- `probes\Build.ps1 -Fast` builds the exe laid out by a profile of a real flight (`-Collect`, then `-Merge`). It ends by
  saying which of our crates the profile knows: after a new dependency or feature one may need a new flight.
- The game's limits for its streamed textures were the console's. They now follow the card and the PC's memory: up to 16 GB,
  with at least 4 GB of the card left free, and down again by itself when the card fills.
- Textures in use are no longer thrown out while there is room, and the samplers take the game's own sharper level bias.
- The game's three threads that read the world from the disk run at normal priority. On a full processor their idle one left
  them waiting for most of the time, and textures came in seconds late.
- From larp-more-better (GPL-3.0-or-later): the title's
  thread-block reads without a call, the mimalloc allocator, depth bias in the right units, cube arrays, rounded points and
  bounded reads in shaders, hair in tiled sun shadows, the water disturbers' order, no darker edges while aiming.
- Switches for one run, all with a default that needs no setting: `LARP_LMB` (the parts, `none` for the old behaviour),
  `LARP_INFLATE_CACHE_MB`, `LARP_HEAP=system`, `LARP_HEAP_KEEP=0`, `LARP_VIGNETTE`, `LARP_AIM_VIGNETTE=1`, `LARP_TLS_ELIDE=0`,
  `LARP_D16_BIAS=0`, `LARP_CUBE_ARRAYS=0`, `LARP_ROUNDED_POINTS=0`, `LARP_BOUNDED_SCALAR_READS=0`,
  `LARP_HAIR_TILE_SHADOWS=off`, `LARP_WATER_DISTURBER_ORDER=0`, `LARP_D3D_BACKGROUND=0`,
  `LARP_SET=<option>=<value>,...` (options of `settings.ini` for one run; a scale may go beyond the menu's values, up to four
  times the most), `LARP_INSTANCE_POOL=0`, `LARP_DRAWN_LIST=0`, `LARP_SOUND_RING=0`, `LARP_MIX_OWN=0`, `LARP_XMA_FIRST=0` (the
  title's own sizes and ways again: [chapter3-play.md](docs/topics/chapter3-play.md)).

**The F10 menu** ([core3-additions.md](docs/topics/core3-additions.md) "Mod menu")
- Changes wait for Apply, Apply and restart, or Discard. The menu opens at the start screen.
- Game page: Enter game, Run benchmark, Controller rumble, Restart the game, Exit game.
- Mods page: the Z-ROX trainer on or off, and opening it now.
- Keys page: every key and what it does, and the mouse.
- Benchmark page: pick spots, phases and passes.
- The add-ons you own on your console account (the Ultimate Edition, the Vintage Vice City Pack, GTA+): the
  first start asks, and the game gives what they hold. No is the default; `owned_addons` in
  `settings.ini` holds the answer ([ultimate.md](docs/topics/ultimate.md)).

**The Z-ROX trainer, linked into the game** ([trainer.md](docs/topics/trainer.md), [zrox.md](docs/topics/zrox.md))
- The trainer is linked at load (no injector, no patched game file). It opens with F4, the Xbox
  button or RB + D-pad left, beside the F3 panel and sized to the screen.
- Ours on top of Z-ROX plus5:
  - Set cash / Clear cash;
  - Never wanted only clears stars, so mission prompts stay;
  - the saves follow "Play as";
  - Teleport > Benchmark spots;
  - Freeze time gives way when the game sets an hour of its own (a scene, a mission) and is back 10-13 s after it; from the start it
    holds the hour you saved. Tried with set hours, not yet with a real scene.

**The benchmark** ([benchmark.md](docs/topics/benchmark.md), [benchmark-flight.md](docs/topics/benchmark-flight.md), [benchmark-world.md](docs/topics/benchmark-world.md))
- Built in (`mods/benchmark`): it needs no mod menu.
- The same flight every run: its camera visits fixed spots and flies fixed phases
  (settle, look, route, climb, circle, dash):
  - ten spots, from downtown to the beach;
  - the clock, date, weather and field of view held;
  - real traffic and people, or none (*Deterministic world*);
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
- `probes\Package.ps1` builds larp.exe, which carries our replacement shaders (both sets, with and
  without ray tracing) and the trainer. It ships beside it Microsoft's D3D12 runtime, NVIDIA's Streamline and DLSS and Intel's
  XeSS frame generation, each with its licence.
- Double-clicking larp.exe plays. At the first start it asks for the game, data and cache folders
  (`larp setup` asks again).

## Installing (the release package)

You need:
- Windows 10 or 11 (64-bit);
- an NVIDIA GeForce RTX card with a current driver;
- the [Visual C++ 2015-2022 Redistributable (x64)](https://aka.ms/vs/17/release/vc_redist.x64.exe),
  which most PCs already have;
- about 20 GB free for the cache, better 30: with under 25 GB free larp makes no pipelines ahead in play;
- your own copy of the game (`game_scarlett_master.exe` 1.0.2.1 and its folder).

1. Unpack `Adg-Larp-NVIDIA-<date>-<commit>.zip` into a folder you may write to (not under
   Program Files). Keep `D3D12\`, `streamline\` and `xess\` beside `larp.exe`.
2. Double-click `larp.exe`. At the first start a folder picker asks, in turn, for:
   - the game folder (the one holding `game_scarlett_master.exe`);
   - the data folder (saves and settings: keep it, back it up);
   - the cache folder (compiled pipelines, shaders and game data, about 17 GB after weeks of play).

   Cancel keeps the folder shown. The choice is saved in `larp-folders.ini` beside the exe;
   `larp.exe setup` asks again. Then it asks which of the game's add-ons you own, and about Spotify
   ([below](#setting-up-spotify); N and Enter for none).
3. Once, Windows asks for administrator rights to write one setting into NVIDIA's driver profile
   for `larp.exe` (its shader heap). Allow it.
4. The first start compiles every pipeline into the cache while the game waits at its menu, with a
   count at the top of the picture: 38 minutes on an RTX 5090 and a 16-thread processor, longer with
   fewer threads. It is one wait: nothing was left to compile in the play after it. Later starts do
   not wait there unless something new has to be compiled. The second start, or the first with a new
   larp.exe, can take a minute or two longer than the others.
   Keep the exe's name and folder, and unpack an update over the old files: NVIDIA's driver keeps its own shader cache by the
   program's path. An update put in a new folder stands 3 to 4 minutes at the menu at its first start, and things seen for the first
   time can stutter during about the first hour of play.

In game:
- F10: settings (ray tracing on or off among them), the benchmark and the keys;
- F3: the performance panel;
- F9: first person and driving;
- F4 (after turning it on in F10 > Mods): the trainer.

Optional, not in the package, with links in its `README.txt`:
- DLSS 5's runtime, in a `dlss5\` folder beside the exe;
- AMD's FSR runtime, in `fsr\` (for other cards).

## Setting up Spotify

Optional. It plays your own Spotify on the radio station WKTT and puts a Spotify app on the phone. You need Spotify Premium and a
Spotify app (phone or PC) on the same network. No key and no part of Spotify comes with larp: you make the keys yourself, free, and larp
fetches Spotify's own player from Spotify.

`larp.exe` asks in its console window at the first start. If you said no then, or to do it again, open a console in its folder and run
`.\larp.exe spotify`.

**1. The key: the music**
1. When it asks, type W and Enter. Spotify's page for developers opens (<https://developer.spotify.com/dashboard>). Sign in with your
   Spotify account, make a **Spotify Soloist API Key** there, and copy it.
   - You have a key already: Enter alone in place of W. You want no Spotify: N and Enter, and it does not ask again.
2. Back in the console paste the key straight away (it is not shown as you paste) and press Enter.
   - Or put the key, alone on one line, into a file `spotify.key` beside `larp.exe` or in the data folder: it is then used without a question.
3. larp fetches Soloist, Spotify's own player (10 MB), and gives it the key.
4. Open Spotify on your phone or PC, press the devices button and pick **GTA VI**. If Windows' firewall asks about Soloist, allow
   private networks. larp waits up to 3 minutes; Enter goes on without, and you can pick it later while the game runs.

**2. The Client ID: search and your own playlists** (optional, asked once after that)
1. On the same page choose **Create app**. Any name and description will do.
2. As **Redirect URI** enter exactly `http://127.0.0.1:43117/callback`, press Add, agree to the terms and save.
3. Copy the app's **Client ID** (32 letters and digits; not the secret), paste it into the console and press Enter.
4. Your browser shows Spotify's page: say yes there.

Without it the music, the radio and the app work, but the search finds only what is already in the game's library, and your playlists
are missing. `.\larp.exe spotify --search` asks for it again.

**In the game**
- Tune a car's radio to WKTT, shown as "Spotify": the music starts, and it pauses when you leave the station. How loud it is follows the
  game's music slider.
- On the phone, the Spotify icon at the end of the home screen opens the app: song, search, library and queue. The tabs change with Tab or
  Q (Y on a controller), R (X) opens the search, Esc (B) goes back.

| If | Then |
|---|---|
| The app says "Connect your Spotify", or the station plays the game's own music | pick **GTA VI** in your Spotify app's list of devices |
| Search finds only your library | `.\larp.exe spotify --search` |
| A key was wrong, or you want another account's | `.\larp.exe spotify` (a `spotify.key` file, if you made one, comes first: change it before) |
| You want no Spotify | N at the question, or `enabled = false` in `spotify\spotify.ini` in the data folder; `LARP_SPOTIFY=0` for one run |

Your key goes only to Spotify's player and never into a log. The access for search is encrypted by Windows for your account. Both stay in
your data folder: do not share that folder. More: [spotify.md](docs/topics/spotify.md).

## Building from source

You need:
- Windows 10/11 x64;
- Rust (the version pinned in `rust-toolchain.toml`; rustup installs it);
- Visual Studio 2022's C++ tools (a C++17 compiler);
- dxc 1.10 or newer (from Microsoft's DirectXShaderCompiler releases),
  named by the `DXC` variable. The Windows Kits' dxc 1.6 refuses two of the replacement shaders.

```powershell
$env:DXC = '<dxc folder>\bin\x64\dxc.exe'
cargo build --release -p larp
```

The build compiles `shaders\replace` into `target\shader-replace`, `shaders\replace-nort` (for ray
tracing off) into `target\shader-replace-nort`, and builds the Z-ROX trainer into larp.exe.
- To play from the build: `target\release\larp.exe` with no arguments works as the package does.
  It needs `D3D12\D3D12Core.dll` and `streamline\` beside it (from the package, or from
  [Microsoft.Direct3D.D3D12 1.620.2](https://www.nuget.org/packages/Microsoft.Direct3D.D3D12/1.620.2)
  and NVIDIA Streamline).
- Or name each folder with a variable:
  ```powershell
  target\release\larp.exe run <game folder>\game_scarlett_master.exe --execute
  ```
- To make the package: `probes\Package.ps1`. It expects the Agility SDK, Streamline and the XeSS SDK under
  `..\CGBJ-deps` (its `-Agility`, `-Streamline` and `-Xess` name other folders).

## Documentation

[docs/INDEX.md](docs/INDEX.md) is the way in:
- the release package and the first start: [docs/topics/release.md](docs/topics/release.md);
- building and running in this tree (the lock, the scripts, the variables): [docs/topics/core3.md](docs/topics/core3.md) "Building and running";
- where every file lives: [docs/topics/workflow.md](docs/topics/workflow.md);
- where things stand: [docs/status.md](docs/status.md).

## Credits

- **VIctory** by Marvisak and its contributors is the
  base of everything here. GPL-3.0-or-later; so is this fork.
- **larp**, by its author, is the fork of VIctory this tree is built on since 2026-12-06.
- **Darner** by TrustNo1 and its contributors
  (GPL-3.0): larp's own mouse and keyboard support was ported from its v2026.12.04.01 release.
- **truekeys** by FiveNine and its contributors (MIT): the
  keyboard and mouse (`crates/larp-controls`, its licence beside it).
- **Villain-FPV** by Villain-GH (GPL-3.0-or-later): first person and driving
  (`crates/larp-fpv`). It holds work of 0xAuro, MonolithBI, jackonick, Stygia, reqlay (MIT) and PengVIn, all named in
  [its CREDITS.md](crates/larp-fpv/CREDITS.md).
- **kyty-spotify-fm** by drkm9743: the idea of Spotify on the radio and the phone, and what to look for in the game
  (`crates/larp-spotify`). No code of it is here.
- **bandaid** by dasidk, **vodka** by skuza-oss and
  **larp-more-better**, with their contributors (GPL-3.0-or-later):
  sibling forks of larp whose frame time and picture work was ported here; each port names its source in the code.
- The lamps' ray-traced shadows above Low: found by eipastel (larpcity's larp, PR 3096) and
  zeldapkmn (larp-RT), both GPL-3.0 ([lamp-shadows.md](docs/topics/lamp-shadows.md)).
- **XCL** by ivall and its contributors (GPL-2.0-only) was read
  for how the same title behaves under another layer. No code of it is here.
- **Z-ROX** (GPL-3.0-or-later): the trainer, its runtime and its menu (`mods/zrox/`, its own
  README). Its plus5 release brings the free camera and the Key bindings page.
- Cores 1-2 carried the work of the cool_fox, fxceless, DexNom, Belobug, ZJOU and myokex forks
  and others; all are named in [docs/topics/upstream.md](docs/topics/upstream.md) "Credits".
- Changes were made with Claude Code.

## License

GPL-3.0-or-later. See [LICENSE](LICENSE).
