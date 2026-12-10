# Tools and workflow: where things live, build, the lock, runs, tests, logs, debugging

The rules themselves are in `CLAUDE.md`; this file says how. Core 3 (larp) is the only system
in the tree since 2026-12-06; how cores 1 and 2 were worked on is archived in
[archive/workflow-cores-1-2.md](../archive/workflow-cores-1-2.md).

## Where things live

Everything of the project is under `E:\CGBJ` (the user, 2026-12-06). The four output folders and
`target\` are in `.gitignore`; nothing else in the tree is written by a build, a run or an agent.

| Folder | Holds | Who writes it |
|---|---|---|
| `Cache\` | the play cache (`LARP_CACHE_DIR`): `pipelines\blobs` (compiled pipelines, one file each), the lists of the title's creations queued at each start, `shaders`, `images`, `dstorage`, `streamline-plugins` | the user's play (`GTA6_Larp.bat`, `probes\Play.ps1`); never a test run |
| `Data\` | the play data (`LARP_DATA_DIR`): `7952987A\` (saves, `settings.ini`, storage, `crashes.log`); `save-backups\` (earlier saves, kept); `key-icons\` (`key-icons` pictures, made from the game's font) | the user's play |
| `Logs\` | every run's log (`probe-<tag>.log`, `probe-play.log`, `play-<time>.log`), bench CSVs and shot folders (`bench-<tag>-*`), `stalls.log`, `build-lock.log` | the scripts in `probes\`, the launcher |
| `Work\` | `build.lock` and `device-lost.txt`; build folders per line of work (`target-<line>`); the bench's copies of the cache and data (`cache-bench`, `data-bench`, `data-bench-base`); agents' scratch (`tmp\`) | agents and the scripts |
| `target\` | the play build (`target\release\larp.exe`, the exe the NVIDIA profile and the user's launcher name) and `target\shader-replace` (the replacement shaders `apps/larp/build.rs` compiles) | `probes\Build.ps1 -TargetDir E:\CGBJ\target` |

- larp refuses game-derived output inside a source tree (`larp-core` `policy.rs`) except in
  these four output folders (`OUTPUT_FOLDERS`).
- Outside the tree, and not ours to move: `E:\GTA 6` (the game), `E:\CGBJ-deps` (dxc 1.10,
  Streamline, NGX for DLSS 5, the author's zip records and their `shader-replace`, the Ghidra
  project and its MCP server, vicerpf; the user, 2026-12-06: it stays), `E:\SDKs` (the GDK and its
  MCP server), NVIDIA's own shader cache (`%LOCALAPPDATA%\NVIDIA\DXCache`) and the system's D3D
  shader cache (`E:\ShaderCache`).
- Agents' scratch files go to `Work\tmp\`, never to `C:` (see `CLAUDE.md` "Clean up after
  yourself").

## Building and the lock

- From the repository root: `powershell -NoProfile -File probes\Build.ps1 -TargetDir <dir>
  [-Diag] [-Who <who>]`. It waits for the lock, refuses under 20 GB free on E:, sets `DXC` to
  `E:\CGBJ-deps\dxc-1.10.2611\bin\x64\dxc.exe` (the Windows Kits' dxc 1.6 refuses two replacement
  shaders) and runs `cargo build --release -p larp` (`--profile diag --features diagnostics` with
  `-Diag`). (code Build.ps1)
- `<dir>`: `E:\CGBJ\target` for the play build; `E:\CGBJ\Work\target-<line>` for an agent's line
  of work, kept between rounds of that line. Two lines never share one folder.
- The lock: `Work\build.lock`, made with `New-Item -ErrorAction Stop`, who and why written in it,
  taken/released lines appended to `Logs\build-lock.log`, removed in a `finally`. Wait while it
  exists or any `larp.exe` runs, inside one command (a loop, as `Build.ps1` does). A waiter
  stopped after it took the lock leaves it behind: check its time, remove only your own.
- One round = one lock: build, then every test you will need. `cargo xtask policy` (the asset
  policy) runs in the pre-commit hook; `python probes\doccheck.py` checks the docs (a warning).

## Game runs and A/B judging

- Only the orchestrating session launches the game; runs are short (~2 min); never build while a
  game runs. Background apps move release frames 5+ ms run to run: judge only A/B pairs of one
  sitting (`Run-Bench -Cuts`, A B B A).
- **One run:** `probes\Run.ps1 -Tag <t> -Exe <larp.exe> [-Wait s] [-Extra 'A=1;B=2']`. Its own
  cache (`Work\cache-bench`, copied once from `Cache\`) and data (`Work\data-bench`, put back
  from `Work\data-bench-base` before every run: the same save and settings each time), crash
  dialog off, window in front, the NVIDIA profile checked (`larp.exe nvprofile` exit 0), the
  lock held. The log is `Logs\probe-<t>.log`. It stops at the end of larp, `-Wait`, a log that
  stood `-Stall` s, or a removed device. (code Run.ps1)
- **The benchmark:** `probes\Run-Bench.ps1 -Tag <t> [-TargetDir dir] [-NoBuild] [-Spots ..]
  [-Shots] [-Cuts ..]` ([benchmark.md](benchmark.md)): builds (unless `-NoBuild`), then `Run.ps1`
  with the benchmark's flight; `Logs\bench-<t>-segments.csv`, `-frames.csv`, `-shots\`.
- **Play:** the user starts `E:\CGBJ\GTA6_Larp.bat` (gitignored, like every root `.bat`): the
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
- `Run-Bench.ps1` sets it to the bench's clock (`-Clock`, default 13:00). A run's autosave
  stores about the set time plus the minutes played, which the next run of that data loads.

## Tests on the card

- The rule (the user, 2026-12-01; in `CLAUDE.md`): tests run on the RTX 5090 by default, no
  variable. WARP only with `LARP_WARP=1` (`larp-shader` `emit/host.rs`), for quick tests that
  behave the same on both. Filtered, `--test-threads 4` or fewer, under the lock (a full parallel
  suite bluescreened the PC, 0x10E, 2026-11-27).
- WARP differs (4-lane waves, no `WaveSize(32)`, no depth bounds, descriptors are pointers): a
  test that fails on WARP and passes on the card is WARP's problem.
- `LARP_D3D12_DEBUG=1`: the debug layer for tests and runs. (code emit/host.rs)
- From the root: `cargo test -p <crate> --release <filter> -- --test-threads 4`, with
  `--target-dir E:\CGBJ\Work\target-<line>`. `cargo test -p xtask` checks the asset policy.

## Reading code: the MCP servers and their CLI forms

The `ghidra`, `runlog`, `gdk`, `rea`, `x64dbg` and `vicerpf` servers are in `.mcp.json` (local,
gitignored). Their tools are deferred: load them with ToolSearch (`select:mcp__ghidra__decompile,...`)
before calling. (code .mcp.json)

- **ghidra** (the title's executable only; [title.md](title.md)): `decompile`, `disassemble`,
  `xrefs_to`, `function_info`, `search_functions`, `read_bytes`, `symbol`, `scan_operands` (`disp`
  a structure field's users, `call` calls through a table slot, `imm` an immediate), `find_strings`.
  - CLI: `python E:\CGBJ-deps\ghidra-mcp\gq.py decompile|disasm|xrefs|function|search|bytes|symbol|strings <arg>`
    and `gq.py scan disp|call|imm <value> [limit]`; `gq.py stop` ends the service.
  - The service (pyghidra, a private read-only copy of the project) answers on 127.0.0.1:9095,
    starts hidden on first use (~10 s), ~1 s an answer; no lock, writes nothing. Leave it running.
  - Addresses as `0x1423cf683`, `1423cf683` or `title+<offset>`.
- **runlog** (game-run logs, [runs.md](../runs.md)): `run_summary`, `run_series`, `run_compare`,
  `run_grep`, `run_list`, `run_bench`, `run_bench_compare`, `run_sixty`, `run_sixty_passes`,
  `run_named`, `run_beat`. (code runlog.py)
  - CLI: `python E:\CGBJ\probes\runlog.py summary|series|compare|grep|runs|bench|sixty ...`. It
    reads `Logs\probe-<tag>.log`; never read or grep such a log (3-4 MB of long lines) whole.
    Extend `runlog.py` when a new line matters (tests: `python probes\test_runlog_larp.py`).
- **rea**: other binaries only, i.e. the console runtime DLLs (`XboxBvhBuilder.dll` in the game
  folder; `d3d12_xs.dll`, `xgs12*.dll`, `xg_xs.dll`, `xgameruntime.dll` from the GDK). (unverified)
- **gdk** (local, read-only): GDK docs and headers, console D3D12 method slots by byte offset
  (`table_slot`, `function_table`), samples, texture layouts (`xg`), BVH tools (`bvh`), PIX
  captures (`pixtool`); runtime binaries for REA via `list_tools('gameKit/symbols',
  exe_only=False)`. GDK text never goes into the repository (NDA).
- **x64dbg** (`C:\Tools\x64dbg` + plugin; a bridge starts headless x64dbg on 127.0.0.1:9094): live
  questions about processes you started yourself.
- **vicerpf**: the game's RPF9 archives (list, find, read, extract, convert).

## Upstream's debugging switches

larp's own settings are `settings.ini` in the data folder, the F10 menu and the `LARP_*`
variables ([core3.md](core3.md) "What larp does differently"); ours on core 3 keep their
`VICTORY_*` names ([core3-additions.md](core3-additions.md)). Cores 1-2's debugging switches:
[archive/workflow-cores-1-2.md](../archive/workflow-cores-1-2.md).

## Debugging a removed device or a hang

- **A run that removes the host device stops every launch after it.** A removed device can leave
  the card unrecoverable (all4, 2026-12-04: the driver reset the card every ~7 s for 23 minutes,
  black screens until a restart). `Run.ps1` writes `Work\device-lost.txt` when the run's log
  reports a removed device, and `Run.ps1`, `Play.ps1` and `GTA6_Larp.bat` refuse to launch while
  it exists. It goes only in the commit that fixes the cause, found from the code and the log,
  never by launching again to look. (code Run.ps1)
- larp's removal report: the submissions in flight and their lists' pipelines; with
  `LARP_D3D12_DRED=1` (set by the scripts and the launcher) the device-removed data. Every run
  appends crashes and host GPU failures to `crashes.log` in its data folder.
- The title's watchdog (title+0x2215a60) ends a run whose frame heartbeat stood 30 s: its
  handler writes 0x4d8bd421 to address 0 (title+0x23cf683, "GPU Loc Sig"). An access violation
  writing 0x0 there is a hang of 30 s, not a title bug. (title code)
- Long frames and stalls: `stall.rs` appends what the title's threads waited on to
  `stalls.log` in the data folder ([core3-additions.md](core3-additions.md) "Long frames").
