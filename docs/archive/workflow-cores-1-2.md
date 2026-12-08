> **Archived 2026-12-06.** How cores 1 and 2 were built, run and debugged (`victory.exe`, the
> `probes\` harness of then, `E:\VictoryRecord`). Their code left the tree that day. Core 3's
> workflow: [topics/workflow.md](../topics/workflow.md).

# Tools and workflow: build, tests, the lock, runs, logs, debugging

The rules themselves are in `CLAUDE.md`; this file says how. Replay and captures:
[replay.md](../topics/replay.md).

## Building and the lock

- Release: `cargo build --release --locked -p victory`; diagnostics: `--features diagnostics` (or
  `--profile diag`). Agents build into `E:\VictoryRecord\target-agent-<name>` (`--target-dir`,
  xtask too) and delete it when done; never into a worktree's own `target`. Two worktrees in one
  target dir overwrite same-named test executables (cargo then runs a stale one as fresh). (code)
- The lock: create `probes\build.lock` with `New-Item -ErrorAction Stop`, write who and why in it
  (`Set-Content`), append taken/released with the time to `probes\build-lock.log`, remove it in a
  `finally` block. Wait while it exists or any `victory.exe` runs, inside one command (a loop, as
  `probes\Build-Core2.ps1` does: it also refuses under 20 GB free on E:). A waiter stopped after
  it took the lock leaves it behind: check its time, remove only your own. (code Build-Core2.ps1)
- One round = one lock: build, then every test you will need. Read failures with the lock
  released. `cargo xtask policy` (the asset policy, `xtask/src/policy.rs`) runs in the pre-commit
  hook; docs are checked by `python probes\doccheck.py` (a warning there, never blocking).
- Caches: `Precompile-Caches.bat` (`victory shaders`, then `victory warm`) after a translator or
  driver change; core 2 runs warm with `probes\Warm-Core2.ps1` into their own `VICTORY_CACHE_DIR`. (code)
- What a run logs: timing and frame-split lines ([core2.md](../topics/core2.md) "Measuring core 2",
  [core1-submit.md](../topics/core1-submit.md)), the growth log ([core1-memory.md](../topics/core1-memory.md)), the
  stats panel (F3, `VICTORY_PANEL`) and every other switch: `README.md` "Switches".

## Game runs and A/B judging

- Only the orchestrating session launches the game; runs are short (~2 min); never build while a
  game runs; one launch records everything (diagnostics once, analyse offline). Experiments use
  their own `VICTORY_CACHE_DIR`. Background apps move release frames 5+ ms run to run: judge only
  in-run A/B pairs.
- `probes\Run-Locked.ps1 -Tag <t> -Runner <exe> -Wait <s> -Set '<VAR=v;...>'` takes the lock
  and runs `probes\Probe-Save.ps1` (the user's save, Enter pressed, captures, stops on crash, device
  loss or 40 s without frames). Core 2 wrappers: `probes\Build-Core2.ps1`, `Run-Core2.ps1`,
  `Warm-Core2.ps1`. (code Run-Locked.ps1)
- **Guarded benchmark** `probes\Bench-AB.ps1 -Tag <t> -Runner <path>\victory.exe -AB
  '15,<SWITCH>,...' -Wait <s> -Set 'VICTORY_DLSSG=0;...'`: preflight refuses with a `victory`
  process or build running, free RAM < 16 GB, commit headroom < 24 GB, E: < 20 GB, card > 30 %
  busy or > 70 C. Watchdog `probes\Watchdog.ps1` (its own process) stops only our `victory.exe`
  at run + 90 s, commit < 4 GB, RAM < 3 GB or 87 C; both wait up to 30 s for a 30 GB process to
  exit. A runner must be named `victory.exe`. (code Bench-AB.ps1)
- `VICTORY_AB=<phase s>,<SWITCH>,...` (diagnostics) flips switches in phases; the phase line
  gives median, p95, p99 and longest frame. `probes\AB-Report.ps1 <log> -Costs`: per switch, pairs
  of neighbouring phases differing in it alone, for frames and the submitting thread's costs.
  Verdict only with ≥ 5 pairs, ≥ 80 % agreeing in sign, mean over twice its standard error; frame
  differences within ±0.4 ms are noise. Judge a switch on the cost it targets. (code AB-Report.ps1)
- Cutscene marker (every build): `crates/victory-gpu/src/letterbox.rs` copies back 8 pixel columns
  of the presented picture every 15 frames; equal black bars top and bottom 3 samples in a row
  log `cutscene starts (letterboxed picture)` / `cutscene ends`. `VICTORY_CUTSCENE_LOG=0` off. (code letterbox.rs)
- Before a default changes: a release smoke run with it. Release has no A/B; release runs side by
  side are not comparable.

## A fixed game clock

- The world's time of day is the save's, and every run autosaves (slot `SARC0015`, about a
  minute after the load: clk1's at 20:51:13 for a 20:49:19 start), so each run starts where the
  last one left the world: over a day of runs it went from day to sunset to night. Night costs far
  more card time at the same spot (core2ch2 sunset: card busy 42 ms; core2rec2 night: 72 ms).
  Run clk1: the PC's wall-clock imports shifted to 17:30 left the world clock at 20:05 after the
  load; the PC's clock does not set it.
- `VICTORY_CLOCK=HH:MM` (`victory-hle` `clock.rs`; core 3 `larp-hle` `gameclock.rs`): the save clock
  record's apply (FUN_142880d50, slot 2 of the vtable at image+0x62fb0c0) is ours; it writes the
  set hour and minute, second 0, into the record and calls the title's, which applies it with the
  save's date, weather and minute length. Something then put the save's time back within 5 s
  (clk2, core2rq4, core2rec4: 17:30, then 20:31 after 20:30:22), so for 30 s after a load the
  clock's setter (FUN_141ab9b20) and move (FUN_143013930), both hooked, may not move it 10 game
  minutes or more: the setter keeps the clock's own time, the move becomes 0. After that the
  title's changes stand. Unset or another build: nothing patched.
- Lines: at start `clock: VICTORY_CLOCK=17:30: a loaded save's world clock is applied as
  17:30:00 ...`; at each load `clock: the save's world clock HH:MM:SS applied as 17:30:00
  (VICTORY_CLOCK, load n)`; for 60 s after it, every setter and move call:
  `clock: setter HH:MM:SS at t s after the load (clock ...) from <3 callers>: passed|held|the
  save's record (ours)` and `clock: move by h:mm:ss ...`. The game-speed line every 5 s ends in `world clock HH:MM`, the
  title's own hour and minute ([title.md](../topics/title.md) "The wall clock"): 12:00 while loading, the
  set time on the first line after the load.
- The run scripts set it: `probes\Run-Core2.ps1`, `Run-Locked.ps1`, `Bench-AB.ps1` and
  `Probe-Save.ps1` take `-Clock`, default `17:30` (the sunset of core2sp1/sp2/ch2); `-Clock off`
  leaves the save's time; a `VICTORY_CLOCK` in `-Set` wins. `Warm-Core2.ps1 -Clock` sets the same
  variable for the warm. A run's autosave then stores about the set time plus the minutes played,
  which the user's own play loads next. (code Probe-Save.ps1)

## Tests on the card

- The rule (owner, 2026-12-01; in `CLAUDE.md`): tests run on the RTX 5090 by default, no variable.
  WARP only with `VICTORY_WARP=1` (one variable, both crates; `VICTORY_D3D12_WARP=1` also names it
  for `victory-gpu`); `VICTORY_TEST_CARD=1` keeps the card anyway. Filtered, `--test-threads 4` or
  fewer, under `probes\build.lock` (a full parallel suite bluescreened the PC, 0x10E, 2026-11-27).
- WARP differs (4-lane waves, no `WaveSize(32)`, no depth bounds, descriptors are pointers):
  tests that depend on it print `skipped on WARP: <why>`. (unverified)
- Helpers (one per crate holds the rule): `victory-shader` `emit::host::tests_on_warp()`,
  `Host::for_tests()`, `tests_device()`, `not_on_warp(why)`; `victory-gpu` `testdev::on_warp()`,
  `testdev::device()`, `testdev::not_on_warp(why)`, `testdev::keep()`; `host::host()` follows
  `testdev::on_warp()`. Never `EnumWarpAdapter` of your own, never an early return on a variable.
  Names saying WARP (`warp_*`, `WarpHarness`, `inplace::tests::warp`, `rt::tests::warp`) were kept
  for merges. (code testdev.rs)
- Speed: making a command queue costs the card's driver ~30 ms; the shader crate keeps one queue
  per device and each adapter's device for the process (`valu_tests` 297 -> 8.7 s). No filtered
  group takes a minute on either adapter (debug, 4 threads; slowest `safecopy::` 13 s,
  `emit::valu_tests` 8.7, `indirect::` 6.6). (unverified)
- `victory-gpu` tests need `--features diagnostics,victory-shader/host` (plain `-p victory-hle`
  tests don't compile without them). (unverified)
- Failing on both adapters on 2026-12-01 (not the adapter's): shader
  `emit::twin_exec_tests::every_kernels_twin_form_translates_and_validates` (user-data word
  `Other(266)` unknown); gpu `indirect::tests::host_list_budget_starts_empty_at_each_submission`,
  `indirect::tests::warp_batch_charges_every_execution`,
  `list::thin::tests::every_recording_method_is_written_down`,
  `pool::tests::a_placed_texture_holds_its_heap`. Check the base passes before demanding zero
  failures. (unverified)
- A test that times out on the card: look in the System event log (nvlddmkm event 153 and a
  reset 10 s later, `TdrDelay` 10 s). Example: `landcard::MERGE` read 4 GiB past its results
  (HLSL's `&&` does not short-circuit); now behind a branch, test
  `landcard::tests::the_merge_reads_the_compares_results_only_when_told_where`. (unverified)

## Reading code: the MCP servers and their CLI forms

The `ghidra`, `runlog`, `gdk`, `rea` and `x64dbg` servers are in `.mcp.json`. Their tools are
deferred: load them with ToolSearch (`select:mcp__ghidra__decompile,...`) before calling. (code .mcp.json)

- **ghidra** (the title's executable only; [title.md](../topics/title.md)): `decompile`, `disassemble`,
  `xrefs_to`, `function_info`, `search_functions`, `read_bytes`, `symbol`, `scan_operands` (`disp`
  a structure field's users, `call` calls through a table slot, `imm` an immediate; from an index of
  23.4M instructions in `E:\CGBJ-deps\ghidra-mcp\index\operands.sqlite`), `find_strings`. (unverified)
  - CLI: `python E:\CGBJ-deps\ghidra-mcp\gq.py decompile|disasm|xrefs|function|search|bytes|symbol|strings <arg>`
    and `gq.py scan disp|call|imm <value> [limit]`; `gq.py stop` ends the service.
  - The service (pyghidra, a private read-only copy of the project in `ghidra-mcp\proj`) answers
    on 127.0.0.1:9095, starts hidden on first use (~10 s), ~1 s an answer; no lock, writes nothing;
    log `E:\CGBJ-deps\ghidra-mcp\service.log`. Leave it running: sessions share it.
  - Addresses as `0x1423cf683`, `1423cf683` or `title+<offset>`.
  - The headless scripts in `E:\CGBJ-deps\ghidra-scripts` are no longer needed; a Java script of
    your own still runs headless (`-noanalysis -readOnly`, `-scriptPath`, through `cmd /c`), under
    the lock (16 GB heap).
- **runlog** (game-run logs, [runs.md](../runs.md)): `run_summary` (the world's medians, frame
  split, sync, card, read set, page check, warnings by kind), `run_series` (per 5 s windows),
  `run_compare` (two runs side by side), `run_grep` (matching lines cut short), `run_list`,
  `run_card` (core 2's card time split, one run or two; [core2.md](../topics/core2.md) "Measuring core 2"). (code runlog.py)
  - CLI: `python probes\runlog.py summary|series|compare|grep|runs|card ...`. Never read or grep a
    `probes\probe-<tag>.log` (3-4 MB of long lines) whole. Extend `runlog.py` when a new line
    matters.
- **rea**: other binaries only, i.e. the console runtime DLLs (`XboxBvhBuilder.dll` in the game
  folder; `d3d12_xs.dll`, `xgs12*.dll`, `xg_xs.dll`, `xgameruntime.dll` from the GDK). It cannot
  open the existing project on Windows, and a fresh analysis of the executable takes ~54 min. (unverified)
- **gdk** (local, read-only): GDK docs and headers, console D3D12 method slots by byte offset
  (`table_slot`, `function_table`), samples, texture layouts (`xg`), BVH tools (`bvh`), PIX
  captures (`pixtool`); runtime binaries for REA via `list_tools('gameKit/symbols',
  exe_only=False)`. GDK text never goes into the repository (NDA). (unverified)
- **x64dbg** (`C:\Tools\x64dbg` + plugin; a bridge starts headless x64dbg on 127.0.0.1:9094): live
  questions about processes you started yourself. (unverified)

## Diagnostics builds and their tools

- Build with `--features diagnostics` into your own target dir (`E:\VictoryRecord\target-agent-<name>`);
  run it with `VICTORY_RUNNER=<exe>` (the launcher and probe scripts honour it).
- **Problem journal** `VICTORY_PROBLEMS=1`: JSON lines (`kind`, `key`, `count`, `frame`, `detail`)
  in `problems.jsonl` in the working folder (`crates/victory-core/src/journal.rs`); move it aside
  before each run. The quickest summary of a run. (code journal.rs)
- **Frame op traces** `VICTORY_CAPTURE=<dir> VICTORY_CAPTURE_WORLD=1
  VICTORY_CAPTURE_WORLD_ALSO=80,900,...`: `frame-N-ops.txt`, every draw and dispatch with program
  hash, user data and described heap slots (records hold newlines; split on `\n(?=\d+ list 0x)`). (code capture.rs)
- **PIX**: `VICTORY_PIX=<WinPixGpuCapturer.dll>`, `VICTORY_PIX_FRAMES=80,1500` (with
  `VICTORY_CAPTURE_WORLD=1`), `VICTORY_PIX_OUT=<dir on E:>` (`capture.rs` `load_pix`, `pix_frame`).
  Long captures trip the title's watchdog (30 s without a frame; it writes to address 0); a
  1.85 GB capture of 2026-11-27 was corrupt. The C2PIX2 branch holds the watchdog under PIX. (code capture.rs)
- `VICTORY_LIVE_SKIP=<file of hashes>` drops dispatches of listed programs (re-read on change). A
  dropped dispatch leaves old output: not the title's refusal path; do not bisect with it. (code)
- Target dumps: `VICTORY_DUMP_TARGETS=1` with `VICTORY_CAPTURE` and `VICTORY_CAPTURE_FRAMES=<n>,<n+1>`
  saves every texture a listed frame renders to or writes, at the frame's end
  (`frame-<n>-<i>-<resource>-<w>x<h>-f<format>.png`). A frame's later passes are recorded after
  the previous present: list two consecutive frames. Ops traces are one file per frame and
  process (`frame-<n>-ops-<pid>.txt`). `VICTORY_CAPTURE_GO=<file>` lists three frames once a file
  appears (`Probe-Save.ps1 -GoFile <file> -GoAfterCut <s>`). `VICTORY_CARD_ACCOUNTING=1`: what
  fills the card. (code)
- Shader probes (diagnostics): `VICTORY_PROBE_STORE=<offsets>` (`VICTORY_PROBE_SLICE=1` for 3D),
  `VICTORY_PROBE_AT=<offset>` (values an instruction reads; `VICTORY_PROBE_SHIFT`,
  `VICTORY_PROBE_GUARD=1`), `VICTORY_STRUCT_EXEC=1` (EXEC and branch conditions),
  `VICTORY_SHADER_LOOP_LIMIT` (the loop guard); the CPU executor on a recorded group
  (`exec::tests::recorded_group`, `VICTORY_EXEC_GROUP`). (code)
- Pass snapshots `VICTORY_SNAP` ([core2-textures.md](../topics/core2-textures.md) "Snapshots"); the frame
  recorder and replay ([replay.md](../topics/replay.md)); the checker ([shaders.md](../topics/shaders.md)).
- One program offline: copy its `Cache\precompiled\<hash>.cdxil` aside; `VICTORY_HOST_WAVE=32
  VICTORY_WAVE_WHY=1 victory translate --validate --list <file>`; `VICTORY_EMIT_DUMP=<dir>` writes
  the DXIL and `<name>.user.txt` (the user-data words); `dxc -dumpbin` disassembles. (unverified)
- Pitfalls: `victory.exe` is locked while a game or translate runs; the shader cache serves an
  earlier build's entry unless `VICTORY_SHADER_FRESH=1` or `victory shaders` (remember when
  testing a translator fix); PowerShell `-replace` with `$_` corrupts scripts (use `.Replace()`). (unverified)

## Upstream's debugging switches (diagnostics builds unless noted)

`VICTORY_LOG=<target>=debug,...`; `VICTORY_STACKS=20,60` (every thread's stack at those seconds);
`VICTORY_WATCH=<rva>,...` (log a title u32 when it changes); `VICTORY_POKE=<rva>:<byte>,...`
(write a title byte twice a second); `VICTORY_KEYS=30:Enter,35:X` (press keys at those seconds);
`VICTORY_CRASH_SAVE=<rva>:<len>,...` (title memory saved on a crash); `VICTORY_D3D12_GBV=1`
(GPU-based validation with the debug layer); `VICTORY_SKIP_PIPELINES=<hash>,...` (omit work whose
pipeline holds a shader); `VICTORY_GPU_TIMING=1` (each list run and timed alone);
`VICTORY_D3D12_WARP=1` (host device on WARP); `VICTORY_AUDIO_CAPTURE=<file.wav>`;
`VICTORY_XMA_DUMP=<dir>`; `VICTORY_DXIL=<dxil.dll>` (the tests' validator; an old SDK one refuses
`ps_6_6`); `VICTORY_WINDOW_MAX=1920x1080` (every build). Every build appends crashes and host GPU
failures to `crashes.log` in the data folder. (code)

## Debugging a removed device or a hang

- **A run that removes the host device stops every launch after it.** A removed device can leave
  the card unrecoverable: run all4 (2026-12-04) faulted on the loading screen (SM MMU faults on
  every GPC) and the driver reset the card every ~7 s for 23 minutes after our process was gone,
  black screens until the user restarted the PC; the same fault in c2tex2 an hour before had
  recovered, and one clean rerun was wrongly taken to mean it was chance. `probes\Probe-Save.ps1`
  (every launch) writes `probes\device-lost.txt` when the run's log reports a removed device and
  refuses to launch while it exists. It goes only in the commit that fixes the cause, found from
  the code and the log, never by launching again to look. (code Probe-Save.ps1)
- **The loading-screen fault (open).** core2pix5, core2pix8, c2tex2, all4 (loading screen, 9-11 s)
  and check1 (settings menu, 13 s) lost the device: 3 title draws a frame, no dispatch, indirect
  execution or read-back; good runs pass the same window. check1's journal: the direct queue
  finished #519 (`UpdateTileMappings`); #520, "detiling 12" (1 texture, sent 608 ms before), was
  the first not finished; "detiling 13" (22 textures) was recorded 58 ms after it. From the code:
  pipelines cannot go early (CRASH5, `gd_early` 0), VBV/IBV are kept to their buffer
  (`gd_clamped`), handles clamp to a null of their own type (CRASH6), title memory is read only
  through bounded windows. CRASH7 (`core2/textures.rs`): a head needing a larger detiling scratch
  (or check buffers) dropped the old one at once, while head lists sent before it had not run; now
  held until the card is past them (`gd_held` counts replacements in flight). Jobs' rows are cut to
  their host footprint (`gd_rows`), tiled reads kept to their arena buffer (`gd_source`), and the
  first 30 s of heads log each texture ("core 2 detile job (CRASH7): detiling N ..."), to match
  the journal's "detiling N". Unconfirmed: needs a run. (runs, code)
- **The queue journal** (`VICTORY_QUEUE_JOURNAL`, on unless `0`; every build; CRASH4,
  `host/qlog.rs`). Every operation of ours on a host queue goes through `qlog::op`: core 2's
  submissions (title queue, frame, each list's passes of ours, pipeline changes and its first title
  pipelines by their shaders' names, stage 1's late refreshes counted, the views made so far), the
  picture (with the pacer's queue wait when held), the detiling (lists, textures, jobs), the
  lander's copies, each `UpdateTileMappings` (buffer, pool heap or NULL, runs as title addresses
  and tile counts) and, after it returns, the swap chain's Present (picture, ms, status; C2WARN).
  The operation inside its call is named apart (`qlog::in_call_text`, also when the lock is held). Under the journal's lock the queue then signals a progress fence of the
  journal's with the operation's number; every operation and the core 2 finisher's look (every
  100 ms at most) read those fences (a removed device's read `u64::MAX`, so the last values read
  stand). The removal report and `crashes.log` say "queue journal: N operations sent; the host's
  direct queue finished #n (read x ms before, moved y ms before); the last finished before them:
  ..; not seen finished, oldest first: ..", 256 entries kept apart from the trail, which pipeline-library loads fill (all4's held only those). A follower thread a queue (C2FG3) waits for each next value and the end: "<queue> held N operations of ours when
  the device went (by owner); the queue was at #n", later ones "[sent after the device went]". An operation kept costs 1.8 µs
  (`a_kept_operation_is_cheap_on_the_card`). (tests `qlog::tests::the_journal_names_the_operations_the_card_has_not_finished`, `the_follower_names_what_the_queue_held_when_the_device_went`)
- `VICTORY_D3D12_DRED` (off; every build): `light` (breadcrumbs and the faulting address),
  `faults`, `1` (in release as `light`: marker texts are diagnostics'). Core 2's finisher, at a
  removed device, lists the submissions in the air (title queue, frame, lists, age), the host's
  report, and for each unfinished list the command it stopped at. Cost (`device_removed_data_costs`):
  `light` +10-15 % recording, card +7 %; `1` card +13 %; `faults` nothing. (code)
- `VICTORY_D3D12_DRED=marks` (every build; CRASH2): page faults, and breadcrumbs of markers only
  (DRED settings 2). With any breadcrumbs on (`marks`, `light`, `1`) core 2 sets a marker at each
  pipeline change, around its own passes and at each list's head (`core2::list::Crumb`); its lists
  are named ("core 2 list", "core 2 detiling", "core 2 lander"). At a removal: "lists not finished
  N begun, M not begun", then for each unfinished list (begun first) "its markers: k passed of n;
  before: ..; at: title pipeline 0x.. (its shaders); next (may be running too): ..". Cost
  (`crumb_tests::crumbs_cost`, 3,200 pipeline changes and 9,600 dispatches as pace1's frame):
  off 2.19 ms recording, 0.43 ms card; `marks` 2.64 / 1.04 ms; `light` 3.28 / 2.44 ms. So `marks`
  adds ~0.45 ms recording (over the title threads) and ~0.6 ms card a frame. (test)
- DRED never gave a page fault address on this card (no log of 413, pace1's MMU fault included):
  our own data (crumbs, the journal) must name the work. (runs)
- Ray-tracing structure buffers freed (CRASH2; `rt::RtList::free`): stage 1 lets a BLAS go
  (rebuilt, forgotten, its header gone) and a TLAS or its instances (replaced) in the recording
  being made, on the word "lists of earlier frames name it: this one runs after them". Under core 2
  that is not so (run crash2, 192 s: 99 buffers freed while a recording numbered 12 before had not
  run). Core 2 numbers each recording when it first names structures (`before_query`) and each
  free; a recording that let buffers go hands them, once it has run, to the hold
  (`core2::list::RtHeld`), which frees them only once every recording numbered before the last of
  them has run (the finisher and each recycling look). Line "core 2 rt cores: ray-tracing structure
  buffers freed (CRASH2): N in R recordings; ahead of a recording that named structures before and
  had not run: N in R (must stay 0); held until those ran: N in R, freed from the hold N, held now
  N" (every 5 s, in the removal report and the title-crash entry). (code, test
  `crumb_tests::frees_wait_for_every_recording_numbered_before_them`)
- `crate::host::retire` under core 2 (CRASH2): core 1's submission numbers stay 0 there, so before
  nothing retired was ever freed (benchab1: 383 objects by 1043 s). Now a retired object waits for
  core 2's last sent submission and core 2's finisher buries it `VICTORY_BURY_LAG` (64)
  submissions behind, about 8 frames. (code)
- Every build, whatever the switch: a submission on the card for 2 s and again at 8 s is logged
  (title queue, frame, lists, what the card reached) before the driver's timeout. (code)
- `VICTORY_D3D12_DEBUG=1`: the debug layer (tests fail on any debug-layer error). (code)
- The player's own sessions: the launcher writes the log to `Data\logs` as well
  (`VICTORY_LOG_DIR`, `victory-<unix time>-<process>.log`, the newest 10) and turns on
  `VICTORY_D3D12_DRED=faults` under core 2. A crash's `crashes.log` entry names the same unix
  time and process. A removed device's entry also holds what the log said about it (the
  submissions in the air, the host's report with its trail, the device-removed data); a title
  crash's entry ends with core 2's state: the title queues it holds back, the fence wait at the
  front of each (the fence's value now, the value waited for, the greatest value issued to
  signal it) and the submissions on the card. (code)
- The title's watchdog (title+0x2215a60) ends a run whose frame heartbeat stood 30 s: its
  handler writes 0x4d8bd421 to address 0 (title+0x23cf683, "GPU Loc Sig"), and the title's
  own report (Data\7952987A\temp\victory-*.crash.log) names the unsignalled cross-queue
  barrier by its name hash (0x779747d8: the phase made at title+0x5c0c5f0, `depthonly_draw`).
  So an access violation writing 0x0 there is a hang of 30 s, not a title bug. (title code)
- The removal watch (`VICTORY_REMOVAL_WATCH`, on unless `0`; every build;
  `host/removal.rs`): a fence of its own waits on `u64::MAX`, which a removed device signals at
  once, so its thread logs the moment the device went, whoever notices it later. Our calls that
  can remove the device (Submit: `ExecuteCommandLists` and the signals and waits with it;
  TileMap: `UpdateTileMappings`; Close; View, ViewAgain (a slot taken again from the pool's
  free queue), ViewRewrite; Texture: resource creation and residency; Release: the last
  reference of a resource or view heap; Present) run inside `removal::call`, which reads the
  fence before and after. The first call that began with the device there and ended with it
  gone is named ("removal watch: the first call of ours that ended with the device gone: ..."),
  with every site's call count and the calls running when it went. The host's removal report
  and `crashes.log` carry the same text and the views pool's line (fresh slots left, live
  keys, waiting, taken again since the start). A kept call costs 166 ns on the card's host, a
  fence read 20 ns (`removal::tests::a_kept_call_is_cheap_on_the_card`). (code, test)
- A title crash's core 2 state also lists the fifo: calls put and done, items not taken by
  kind and the oldest one's age, the fences it signalled, the fences its waits stand on (value
  now against the value waited for), and whether its thread is dead. (code)
