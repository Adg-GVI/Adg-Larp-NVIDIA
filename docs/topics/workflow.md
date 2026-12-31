# Tools and workflow: where things live, build, the lock, runs, tests, logs, debugging

The rules themselves are in `CLAUDE.md`; this file says how. Core 3 (larp) is the only system
in the tree since 2026-12-06; how cores 1 and 2 were worked on is archived in
[archive/workflow-cores-1-2.md](../archive/workflow-cores-1-2.md).

## Where things live

Everything of the project is in the main checkout's folder (the user, 2026-12-06). The four output folders and
`target\` are in `.gitignore`; nothing else in the tree is written by a build, a run or an agent.

No tracked file holds a full path or the name of one of the user's folders (the user, 2026-12-27). Paths in the documents are the main
checkout's; `<deps>` is the tools' folder beside it, its name with `-deps`. The scripts in `probes\` ask git, from a worktree too:
`paths.ps1` (`$Root`, `$Deps`, `Find-Game`; a relative `-TargetDir` or `-Exe` is the main checkout's) and `roots.py`; the Rust tests
`larp-testkit`. The game's folder is the one `LARP_GAME_DIR` names, else the one beside the main checkout that holds its executable.

| Folder | Holds | Who writes it |
|---|---|---|
| `Cache\` | the play cache (`LARP_CACHE_DIR`): `pipelines\blobs` (compiled pipelines, one file each), the lists of the title's creations queued at each start, `shaders`, `images`, `dstorage`, `streamline-plugins` | the user's play (`GTA6_Larp.bat`, `probes\Play.ps1`); never a test run |
| `Data\` | the play data (`LARP_DATA_DIR`): `7952987A\` (saves, `settings.ini`, storage, `crashes.log`); `save-backups\` (earlier saves, kept); `key-icons\` (`key-icons` pictures, made from the game's font) | the user's play |
| `Logs\` | every run's log (`probe-<tag>.log`, `probe-play.log`, `play-<time>.log`), bench CSVs and shot folders (`bench-<tag>-*`), `stalls.log`, `build-lock.log` | the scripts in `probes\`, the launcher |
| `Work\` | `build.lock` and `device-lost.txt`; build folders per line of work (`target-<line>`); the bench's copies of the cache and data (`cache-bench`, `data-bench`, `data-bench-base`); `title-scripts` (the reader of the title's scripts, kept: "The title's scripts" below); agents' scratch (`tmp\`) | agents and the scripts |
| `target\` | the play build (`target\release\larp.exe`, the exe the NVIDIA profile and the user's launcher name) and `target\shader-replace` (the replacement shaders `apps/larp/build.rs` compiles) | `probes\Build.ps1 -TargetDir target` |

- larp refuses game-derived output inside a source tree (`larp-core` `policy.rs`) except in
  these four output folders (`OUTPUT_FOLDERS`).
- Outside the tree, and not ours to move: the game's folder, `<deps>` (dxc 1.10,
  Streamline, NGX for DLSS 5, the author's zip records and their `shader-replace`, the Ghidra
  project and its MCP server, vicerpf; the user, 2026-12-06: it stays), the SDKs' folder (the GDK and its
  MCP server), NVIDIA's own shader cache (`%LOCALAPPDATA%\NVIDIA\DXCache`) and the system's D3D
  shader cache.
- Agents' scratch files go to `Work\tmp\`, never to `C:` (see `CLAUDE.md` "Clean up after
  yourself").

## Building and the lock

- From the repository root: `powershell -NoProfile -File probes\Build.ps1 -TargetDir <dir>
  [-Diag | -Capture] [-Who <who>]`. It waits for the lock, refuses under 20 GB free on E:, sets `DXC` to
  `<deps>\dxc-1.10.2611\bin\x64\dxc.exe` (the Windows Kits' dxc 1.6 refuses two replacement
  shaders) and runs `cargo build --release -p larp` (`--profile diag --features diagnostics` with
  `-Diag`; `--profile capture --features capture` with `-Capture`, replay.md "The capture build").
  (code Build.ps1)
- `<dir>`: `target` for the play build; `Work\target-<line>` for an agent's line of work, kept between rounds of that line. Two lines never share
  one folder, and only the main checkout builds into `target\`: cargo keeps a worktree's build scripts there, and runs them again.
- **`-Dev`** for all but the play and frame times: 10 s after a change instead of 95, with the live line, which no other build has ([live.md](live.md) "The dev build").
- The lock: `Work\build.lock`, made with `New-Item -ErrorAction Stop`, who and why written in it,
  taken/released lines appended to `Logs\build-lock.log`, removed in a `finally`. Wait while it
  exists or any `larp.exe` runs, inside one command (a loop, as `Build.ps1` does). A waiter
  stopped after it took the lock leaves it behind: check its time, remove only your own.
- One round = one lock: build, then every test you will need. `cargo xtask policy` (the asset
  policy) runs in the pre-commit hook; `python probes\doccheck.py` checks the docs (a warning).

## Game runs and A/B judging

- **To find, pin, look at or prove a fault: `python probes\live.py`** ([live.md](live.md)), the game played and watched as it runs; `-Live` lets a scripted run or a benchmark be joined. Only the
  orchestrating session launches the game; runs are short (~2 min); never build while a game runs. Background apps move release frames 5+ ms run to run: judge only A/B pairs of one
  sitting (`Run-Bench -Cuts`, A B B A).
- **One run:** `probes\Run.ps1 -Tag <t> -Exe <larp.exe> [-Wait s] [-Extra 'A=1;B=2']`. Its own
  cache (`Work\cache-bench`, copied once from `Cache\`) and data (`Work\data-bench`, put back
  from `Work\data-bench-base` before every run: the same save and settings each time), crash
  dialog off, window in front, the NVIDIA profile checked (`larp.exe nvprofile` exit 0), the
  lock held. The log is `Logs\probe-<t>.log`. It stops at the end of larp, `-Wait`, a log that
  stood `-Stall` s, or a removed device. (code Run.ps1)
  The set without ray tracing is the main checkout's (`target\shader-replace-nort`) whatever
  `-Exe` is: a worktree's build needs `-Extra 'LARP_SHADER_REPLACE_NORT=<worktree>\target\shader-replace-nort'`
  (the log's `shader replaced ... file=` names the folder; C3NORT round 77 ran four "after" runs
  on the old shaders before this was seen). Unattended runs need `VICTORY_AUTOSTART=1` (else the
  start menu waits) and, for the trainer's switches, `VICTORY_ZROX=1`.
- **The benchmark:** `probes\Run-Bench.ps1 -Tag <t> [-TargetDir dir] [-NoBuild] [-Spots ..]
  [-Shots] [-Cuts ..]` ([benchmark.md](benchmark.md)): builds (unless `-NoBuild`), then `Run.ps1`
  with the benchmark's flight; `Logs\bench-<t>-segments.csv`, `-frames.csv`, `-shots\`.
- **Play:** the user starts `GTA6_Larp.bat` (gitignored, like every root `.bat`): the
  play build with `Cache\` and `Data\`, in its own console, holding the lock until no larp runs;
  its log is `Logs\probe-play.log` (the one before, `probe-play-prev.log`). `probes\Play.ps1`
  is the same for a session we start.
- The play cache's blobs are named by a hash of each pipeline's description, translation
  included ([core3.md](core3.md) "Kept as larp has it"): a build whose translation is unchanged
  starts warm from `Cache\` wherever the exe lies.

## A fixed game clock

- The world's time of day is the save's, and every run autosaves (slot `SARC0015`, about a
  minute after the load), so each run starts where the last one left the world. Night costs far
  more card time at the same spot than day. The PC's clock does not set it.
- `VICTORY_CLOCK=HH:MM` (`larp-hle` `gameclock.rs`): the save clock record's apply
  (FUN_142880d50, slot 2 of the vtable at image+0x62fb0c0) is ours; it writes the set hour and
  minute, second 0, into the record and calls the title's, which applies it with the save's date,
  weather and minute length. For 30 s after a load the clock's setter (FUN_141ab9b20) and move
  (FUN_143013930), both hooked, may not move it 10 game minutes or more: something put the save's
  time back within 5 s otherwise. After that the title's changes stand. Unset: nothing patched.
- Lines: at each load `clock: the save's world clock HH:MM:SS applied as 17:30:00 (VICTORY_CLOCK,
  load n)`; for 60 s after it every setter and move call (`passed`, `held`, `the save's record`).
- `VICTORY_CLOCK_STEPS=60=19:00,105=00:00` (diagnostics, only with `VICTORY_CLOCK`): changes of the
  clock during a hands-off run, as from the mod menu's Time of day rows. So many seconds after the
  load's clock was applied, the title's setter gets that hour and minute (second 0), called from the
  title's own clock update (FUN_1415120b0, hooked only then). `,` or `;` between steps; in
  `Run.ps1 -Extra` only `,`, which keeps `;` for itself. Another load starts them again.
- With steps set, far moves (10 game minutes or more) are held for the whole run, not 30 s, and a
  held call does not reach the title: the mod menu's freeze ([zrox-mods.md](zrox-mods.md)) puts the
  time it holds back twice a second, and each setter call tells the title of a time change. So the
  menu's time rows and the title's own far changes do nothing in such a run.
- Its lines: `clock: step 1 of 2 (VICTORY_CLOCK_STEPS) to 19:00 at 60.0 s after the load: clock
  12:04:00 before, 19:00:00 after; N far call(s) held before it`, and the first held call after the
  load and after each step.
- `LARP_NORT_OPENINGS_AFTER=<s>` (diagnostics, with ray tracing off and `VICTORY_CLOCK`): the rooms' openings
  ([ray-tracing-off.md](ray-tracing-off.md) "Indoors") are not used before so many seconds after the load, so one run
  shows a room without and with them. Its line: `ray tracing off: the rooms' openings are used from now on ... at 40.0 s
  after the load`. Without `VICTORY_CLOCK`: a WARN, and they are used from the start.
- `Run-Bench.ps1` sets it to the bench's clock (`-Clock`, default 13:00). A run's autosave
  stores about the set time plus the minutes played, which the next run of that data loads.

## The exposure's log

On unless `VICTORY_EXPOSURE_LOG=0` (phone59; `larp-hle` `exposure.rs`; ray tracing on or off): once a second the
title's exposure, only read, one copy of its block a second: `exposure: 40.2 s after the load, world clock 12:04, EV
3.000 (higher is brighter), multiplier ... (times 2^EV ...), scene light ..., EV the same bits for 0 s, checks passed`.
The seconds the EV's two slots held their bits name a copy that stopped: the CPU reads the EV only through larp's copy
of the exposure targets (`larp-gpu` copyback.rs `mapped`; 0 before the first); outdoors at noon a clamped EV holds
too. The multiplier is 2^-EV times the tonemapping's white point (FUN_1428f8850, FUN_1428ebe20;
`Tonemapping.bright|dark.filmic.W`, both 11.2 in visualsettings.dat), so the figure in brackets must be 11.2 within 2 %.
A slot is written in two frames (errors76): the read-back EV, then after the index's turn (FUN_140428180) the
update's multiplier; in between the other slot's pair, the frame before's, is judged and shown ("the frame
before's pair"). Another white point that holds counts only under the title's override (its two weights,
image+0xab49a50/+0xab49a74, end every line); one that does not is `checks FAILED`, the first as a WARN. An address that holds no exposure gives one WARN and ends the lines. The seconds need `VICTORY_CLOCK`.
Until a measured frame was read (errors77: EV and scene light 0 in both slots), the multiplier is the white point the
title has before its visual settings (1.0 in c3nort76play 8-51 s): `checks not made: no frame measured yet ...`; once
the settings' 11.2 was seen, or from 10 s after the load (`VICTORY_CLOCK`), such a pair is judged again.
What each of the three scene-light words is has not been shown. Read them with `runlog.py light <tag>`: the exposure
(`ev_held`: the most seconds of 5 its bits held), the light on the screen, the room's mean, the camera's cuts (`far`:
those over 4 m) and the openings, by seconds after the load.

## The window watch (`crates/larp-gpu/src/windowwatch.rs`, C3NORT round 3)

The process may have two visible top-level windows when the swap chain is made: the title's (`sgaWindowClass`) and
the shell's `PseudoConsoleWindow` (c3nort6). `title_window` takes the window `larp-hle`'s hook marked
(`larp.wndproc`), else the first visible window whose class is no console's. `larp_hle::bench::to_front` asks that same
one to the front, once a second until it is there (120 s at most): `window: in front` with its handle, or a WARN that names
the window in front. The console's, asked, hands the front to the terminal and takes the focus from the game (C3FRONT2).
The input goes by the same mark: [controls.md](controls.md) "The game's window".
- At the swap chain's making: `window: the swap chain presents to this window` (handle, thread, `same_thread`, class,
  whose, and the process's visible top-level windows then).
- **The window answers while its thread waits** (`windowwait.rs`, C3LOOSE). The title's Render thread owns the window and looks
  for its messages once a frame (FUN_1424846d0). Where it waited longer, for another thread's lock while the game loads, Windows
  and every other program found a window that did not respond. On that thread alone its `WaitForSingleObject` and `Sleep`
  (`larp-hle` `waits.rs`) now have the messages *sent* to the window handled every 250 ms; keys and a close stay queued for the
  title, whose window procedure is `DefWindowProcA`. (test windowwait::tests; c3loose2: 335 asks in 10 min of loading, all answered)
- `larp-window-watch` (below normal priority) sends it `WM_NULL` every 2 s (`SendMessageTimeoutW`, abort if hung, 1 s), and every
  0.1 s while the title does not come to it. An answer from a wait is not the title's (`answered_in_waits`): the title came if its
  own look answered, or if it looked between two asks (`PeekMessageA`, counted in `lifecycle.rs`).
- An episode is an ask nobody answered, or a title away from its messages for 1 s: a WARN `window: its thread has not answered an
  ask for N s` or `... has not come to its messages for N s (its waits answer them)` with the thread, `IsHungAppWindow` and 16
  frames `module+0xrva` (`crate::sixty::stack_text`); where it waits for one of two known locks of the title's, also who holds it,
  with that thread's stack. At its end `... answers again after N s` and the modules loaded meanwhile. Eight said, later
  counted. N counts from the first ask the title did not come to, up to 2 s after its last look.
- Where the innermost title frame is FUN_140126820 (errors77) the line is an INFO: the title parks its window thread
  there on purpose (`Sleep(1)` on DAT_14745563c while FUN_143239250's init step runs; c3nort76play 15 s, 5.0 s),
  unless `IsHungAppWindow` already says hung; a park that turns hung later is one WARN `Windows counts it hung`.
- So it is where the thread waits in FUN_14525f3c0 for the title's lock at 0x14999a0f8 and the holder is in the title's
  blocking load (C3LOOSE; FUN_14059dd40 takes the lock, runs FUN_141c82b20 and FUN_141e10090, `Sleep` until nothing is left to
  load, and only then lets go), as long as the thread's waits answer: `the title's own load`. It was fidlast2's WARN;
  in c3loose3 and 5 the same wait, 1.1 and 1.4 s, had every ask answered. Any other lock, holder or an ask not answered stays
  a WARN, also later in the same episode: the stacks of a park or a load are read again every 0.5 s, and a thread that has been
  elsewhere for 1 s, still not at its messages, is said with `it was in the title's own wait before`.
  (c3loose6 has a WARN, 1.5 s: the thread waited in FUN_140cd7320 for the present, which the diagnostics build's own report held
  up for 1.4 s.)
- The WARN ends in `during the title's frame reset, asked for by a changed setting` while such a reset is on (its frame
  and the next, `reset_on`): it runs on the title's Render thread, which owns the window. It stays a WARN. Where the time
  goes: [hle.md](hle.md) "What a frame reset costs".
- A stack in `LoadLibraryExW` below `KiUserCallbackDispatcher` (most runs' WARN 1-14 s after the window came, C4MESH) is Windows loading
  the library of another program's window hook on the window's thread, which waits for that file or for other libraries being loaded.
- Every 30 s: `window watch since the start` (asks, unanswered, answered in waits, episodes with their seconds).

## The console's window apart (`apps/larp/src/console.rs`, C3OPEN)

Windows counts a classic console's window (`ConsoleWindowClass`) as a window of the first program in it. A double-clicked
`larp.exe` is that program where conhost is the default (Windows 10); from `GTA6_Larp.bat` it is cmd.exe.

- With such a window of larp's own in front, NVIDIA's driver holds each `Present` for 300 ms and more: 27 long frames in 3
  rounds of 4 s, up to 5 s after the game had the front back, and the mouse held in the console (c3open2). Another
  program's window beside or over the game: no long frame. Apart, the same rounds had none (c3open3); with
  `LARP_CONSOLE_APART=0` in the same program they were back, 48 of 302 to 611 ms, all of them there (c3open10).
- So a double click, `larp run ... --execute` and `larp setup` start the game in a process of its own there
  (`console: the game runs in a process of its own`), with the same arguments, and wait until no other program is left in
  the console.
  `LARP_CONSOLE_APART=0`: it stays in the console's process.
- To reproduce: `Run.ps1 -ClassicConsole` with `probes/focusflip.py <tag>` beside it, which puts the console, a window
  beside the picture and windows over it in front by turns, and samples who has the front and the mouse.

## Pictures held at Present (`windowwatch::present_took`, C3CPU)

- c3rr1 and c3cpu1 showed 3.6 pictures a second from the menu on, whatever the card and the processor did: every other `Present`
  returned after 300 to 540 ms. 2 of 420 kept runs; the next run of the same exe was normal (c3rr2). Neither ever had independent
  flip, but four runs without it were quick (c3ch3run4-6, c3front3). Not a console's window in front: c3rr1 had the game's in front in
  1293 of 1293 frames. Not the first run of a new exe's path: 33 others were quick. The cause is not known. c3cpu5, c3cpu6 and c3cpu8 had it for
  one span on the loading screen (5 or 6 calls of about 0.3 s), the focus ours, nothing over the window, the screen at its 144 Hz; then it went by itself.
- So the log says it now: a span of 5 s with five calls of 200 ms and more is a WARN `window: the picture is held at Present` (how many,
  the longest, the focus, the windows over ours, how often the screen itself refreshed since); after 20 s in a row
  `... has been held at Present for 20 s`, at which `Run.ps1` ends the run (exit 10); an INFO when it is free again.

## A remote session under a running game (C3CPU)

- Connecting with Parsec switches the display's mode. The card then stands within 10 to 20 s and Windows resets it: 4 of 4 runs (c3bv6,
  c3raw1, c3raw3, c3cpu1), none of the other 142 kept ones since 2026-12-22. Why is not known; the user counts it as no fault of ours.
- `Run.ps1` waits for the end of an open session into this PC (one from here to another PC does not count); at `window: the display is now WxH` it ends the run (exit 9) while the card answers.
- Nothing guards the user's own play: a session opened under a running game loses the card there too.

## Tests on the card

- The rule (the user, 2026-12-01; in `CLAUDE.md`): tests run on the RTX 5090 by default, no
  variable. WARP only with `LARP_WARP=1` (`larp-shader` `emit/host.rs`), for quick tests that
  behave the same on both. Filtered, `--test-threads 4` or fewer, under the lock (a full parallel
  suite bluescreened the PC, 0x10E, 2026-11-27).
- WARP differs (4-lane waves, no `WaveSize(32)`, no depth bounds, descriptors are pointers): a
  test that fails on WARP and passes on the card is WARP's problem.
- `LARP_D3D12_DEBUG=1`: the debug layer for tests and runs. (code emit/host.rs)
- From the root: `cargo test -p <crate> --release <filter> -- --test-threads 4`, with
  `--target-dir <main checkout>\Work\target-<line>`: cargo takes a relative folder from where you stand, not as `Build.ps1` does.
  `cargo test -p xtask` checks the asset policy. The mod menu's crates are a workspace of their own: `Build.ps1 -Dev -Test zrox-trainer` (`zrox`, `zrox-rt`, `zrox-layout`).

## Reading code: the MCP servers and their CLI forms

The `ghidra`, `runlog`, `live`, `gdk`, `rea`, `x64dbg` and `vicerpf` servers are in `.mcp.json` (local,
gitignored). Their tools are deferred: load them with ToolSearch (`select:mcp__ghidra__decompile,...`)
before calling. (code .mcp.json)

- **ghidra** (the title's executable only; [title.md](title.md)): `decompile`, `disassemble`,
  `xrefs_to`, `function_info`, `search_functions`, `read_bytes`, `symbol`, `scan_operands` (`disp`
  a structure field's users, `call` calls through a table slot, `imm` an immediate), `find_strings`.
  - CLI: `python <deps>\ghidra-mcp\gq.py decompile|disasm|xrefs|function|search|bytes|symbol|strings <arg>`
    and `gq.py scan disp|call|imm <value> [limit]`; `gq.py stop` ends the service.
  - Codex here has a read-only batch client. Send the parent the queries to serialize in `Work/tmp/ghidra-read.json`,
    e.g. `[["decompile","14247fd30"]]`. Run `python -I -B Work/ghidra-read.py` from main. Leave the local service running.
  - Addresses as `0x1423cf683`, `1423cf683` or `title+<offset>`.
- **runlog** (game-run logs, [runs.md](../runs.md)): `run_summary`, `run_series`, `run_compare`,
  `run_grep`, `run_list`, `run_bench`, `run_bench_compare`, `run_sixty`, `run_sixty_passes`,
  `run_named`, `run_beat`, `run_light`. (code runlog.py)
  - CLI: `python probes\runlog.py summary|series|compare|grep|runs|bench|sixty|light ...`. It
    reads `Logs\probe-<tag>.log`; never read or grep such a log (3-4 MB of long lines) whole.
    Extend `runlog.py` when a new line matters (tests: `python probes\test_runlog_larp.py`).
- **rea**: other binaries only, i.e. the console runtime DLLs (`XboxBvhBuilder.dll` in the game
  folder; `d3d12_xs.dll`, `xgs12*.dll`, `xg_xs.dll`, `xgameruntime.dll` from the GDK). (unverified)
- **gdk** (local, read-only): GDK docs and headers, console D3D12 method slots by byte offset
  (`table_slot`, `function_table`), samples, texture layouts (`xg`), BVH tools (`bvh`), PIX
  captures (`pixtool`); runtime binaries for REA via `list_tools('gameKit/symbols',
  exe_only=False)`. GDK text never goes into the repository (NDA).
- **x64dbg** (with a plugin; a bridge starts headless x64dbg on 127.0.0.1:9094): live questions about processes you started yourself.
- **vicerpf**: the game's RPF9 archives (list, find, read, extract, convert).

## The title's scripts: `Work\title-scripts`

Missions, stores, hubs, the weather a mission sets and the like are not in the executable but in 745 script programs
(compiled C#, run by the title's own script machine), which Ghidra does not show. `Work\title-scripts` reads them:
disassembler, decompiler, index, patch assembler and emulator, made for C3TU ([title-update.md](title-update.md)) from the
script machine's code in 1.0.2.1. About 1 GB. **Keep it, and never commit any of it**: it holds the title's code.

- `python Work\title-scripts\scr.py <command>`, with the main checkout's folder before it from elsewhere; no lock, no game, seconds an answer. A module is named by its
  name or a part of it (`storyhubs`, `highcashier`) or its hash; places are hex offsets.
  - Find: `list [text]`, `grep <regex> [module]` (over all the decompiled code), `strings <module>`, `funcs <module>`.
  - Read: `dec <module> <offset>` (decompiled), `dis <module> <offset>` (exact instructions; a patch needs these).
  - Follow: `callers <module>:<offset>`, `static <module> <offset>` (who reads and writes a global), `impl`, `class`,
    `native <name|hash>` (where a native is called, and the title's function behind it: open that in Ghidra).
  - Try: `asm` (bytes for a patch), `emu <module> <offset> [args]` (runs one function; natives answer what you tell them).
- `README.txt` there has every option, how to read the decompiled code, and the limits; `MAP.md` how missions, hubs, autosave and the
  claims on stores and prompts work; `CHANGELOG.md` the notes of Rockstar's later updates in our words.
- For the fixes in `titleupdate.rs`: `programs.py` writes the programs they change to `programs\` for the ignored Rust test
  (title-update.md "Checks"), whose output `check_new.py` and `emu_new.py`, `emu_more.py`, `emu_hubs.py` then check, old against new.
- What to trust: the flow of the decompiled code was checked against the bytecode, its expressions were not. Few natives have names (219 of
  6,800), and those are ours. The emulator runs no threads, no waits and no time: a hang there means only "does not return with these
  answers". A finding from it is a reading of the code until a run shows it.
- To make it again, or for other game files: `scr\` is `pack\story000\story000_script.rpf` and `anim_x\` is `script.rpf` of the game folder,
  unpacked with `vicerpf`; `mk_natives.py`, then `scr.py build` (3-7 min) and `scrcheck.py` (its own checks). `native` and `mk_natives.py` read
  the executable through `exedis.py` (capstone in `<deps>\pylibs`). Another version's script machine may number its instructions otherwise.

## Upstream's debugging switches

larp's own settings are `settings.ini` in the data folder, the F10 menu and the `LARP_*`
variables ([core3.md](core3.md) "What larp does differently"); ours on core 3 keep their
`VICTORY_*` names ([core3-additions.md](core3-additions.md)). Cores 1-2's debugging switches:
[archive/workflow-cores-1-2.md](../archive/workflow-cores-1-2.md).

## Debugging a removed device or a hang

- **A run that removes the host device stops every launch after it.** A removed device can leave
  the card unrecoverable (all4, 2026-12-04: the driver reset the card every ~7 s for 23 minutes,
  black screens until a restart). `Run.ps1` checks during play and after merging the final streams,
  even on exit between polls. It writes `Work\device-lost.txt` on removal. `Run.ps1`, `Play.ps1` and `GTA6_Larp.bat` refuse to start while
  it exists. It goes only in the commit that fixes the cause, found from the code and the log,
  never by launching again to look. (code Run.ps1)
- DRED and the Sixty sampler are opt-in through `-Extra` on probe runs, including live sessions and benchmarks. For crash diagnosis use
  `-Extra 'LARP_D3D12_DRED=1;LARP_DRED_REQUIRED=1'`. Check `C3HUNT DRED` for forced and ready.
  Required monitoring refuses startup if either probe fails. Markers and breadcrumbs cost time per list.
- `python probes/runlog.py gpu-loss <tag>` shows pending work and the first incomplete command when retained.
  The marker locates nearby work. Establish causality separately. Run and Play keep new `crashes.log` bytes,
  binary digest and any interlock under `Logs/crash-<tag>`. Monitor the run confirming a removal fix.
- The title's watchdog (title+0x2215a60) ends a run whose frame heartbeat stood 30 s: its
  handler writes 0x4d8bd421 to address 0 (title+0x23cf683, "GPU Loc Sig"). An access violation
  writing 0x0 there is a hang of 30 s, not a title bug. (title code)
- Which driver holds a processor (interrupts and put-off work; what stops the sound or lengthens frames with the threads idle): `probes\drivertrace.ps1 -Start`, `-Stop` (Windows asks for an administrator's consent), then `python probes\drivertrace.py <tag>` for the stops of a run's log, or `--windows 17:43:20-17:43:29=pictures ...` (UTC) for each window's calls by driver, how many over 1 and 5 ms and the longest. Tests: `probes\test_drivertrace.py`.
- Long frames ([core3-sixty-line.md](core3-sixty-line.md) "Long frames") and stalls: `stall.rs` appends what the title's
  threads waited on to `stalls.log` in the data folder ([core3-additions.md](core3-additions.md) "Errors (C3ERRORS)").
