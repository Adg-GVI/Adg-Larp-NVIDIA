# Frame recorder, replay, PIX and the title-side capture

One launch records a frame; every analysis after it is offline and repeatable. Three tools:
the host recorder (what this layer sends to D3D12; core 1), PIX (the host's D3D12 work; both
cores), and the title-side capture (what the title gives our D3D12.X; played through core 1).
All need a diagnostics build except PIX. Captures go to E: (never D:), outside the repository;
delete them once their findings are written down.

Core 3 has neither recorder: both work on core 1/2's lists and memory. PIX is larp's own there
(`LARP_PIX=1`, `larp-gpu` `pix.rs`), and so are `capture` (F7 dumps; the capture or diagnostics
build, below) and `passrec` (chosen programs, diagnostics) ([core3-additions.md](core3-additions.md)
"Our additions on core 3").

## The capture build (`--features capture`, `larp-gpu` `capture.rs`)

- Build: `probes\Build.ps1 -TargetDir <folder> -Capture` (`--profile capture --features capture`,
  release code; `<folder>\capture\larp.exe`). Diagnostics includes `capture`, so a diag build
  captures as before; larp-shader's diagnostics stay off in the capture build.
- `LARP_CAPTURE=<folder>` (an existing folder; `probes\Run.ps1 -Extra "LARP_CAPTURE=<folder>"`)
  arms it; F7, or a file `now` in the folder,
  captures a frame whole: `frame-<n>-ops.txt` (every draw and dispatch with its program, targets,
  user data and views; clears, copy-resource, resolves, submissions, runs of held submissions,
  fence waits), one PNG per target it writes (`LARP_CAPTURE_RAW` adds texels), `frame-<n>-cells.txt` (48 places of the
  picture before and after each draw; `LARP_DUMP_CELLS=<left>,<top>,<right>,<bottom>`, each 0 to 1, lays
  them over one part of it, which names the draw behind a small thing).
  `capture key: this frame is captured` names the frame at info. The title stands while files are
  written. `LARP_CAPTURE_FRAMES=<n>` is both a run of n frames after the key and frame n listed.
  F7 is blanked while a benchmark holds the input and, with `VICTORY_KEYS_FROM=load`, scripted keys start
  after the load; the file `now` works in both.
- The rays of the bounced light (C3NIGHT, `raysave.rs`): each captured frame also gets `frame-<n>-rays-<pass>-<name>.bin`, whole buffers of three
  programs of the screen probes (directions, light, distances, what was hit; where each lies is in the file's head). A change to those
  programs can be worked out on them before it is built.
- Cost outside a captured frame: each command asks `armed` (the folder, `LARP_CAPTURE_WORLD`, the
  listed frames, the key's window) and builds no text; a draw looks at no target.
- Left out without diagnostics (their lines are diagnostics-only): dropped draws, barriers, pipeline
  syncs and our waits, the title's buffer and region copies and read-backs, memory value waits and
  writes, stencil reference and depth bounds, our own passes; `LARP_DUMP_DRAW_BYTES`, the black-frame
  probe, the device-removed command notes (a capture build marks programs only, as release does);
  and the log's debug lines (the log stops at info): depth and stencil values of dumped targets,
  targets skipped for their format, `LARP_CAPTURE_WORLD`'s frame numbers (read them from the file
  names).
- Targets are read at the present, after it ran what the queues held and the dump's own list
  settled what was sent late: they hold what every submission before that present wrote. The
  SUBMIT and RUN lines say which lists ran in which submission, beside the recording order.

## The pass recorder (`LARP_RECORD`, diagnostics, `larp-gpu` `passrec.rs`)

- `LARP_RECORD=<hash>[:c],...` (8 or 16 hex digits of a program): the first `LARP_RECORD_FIRST`
  (4) executions of each a frame in full: the textures their tables name copied before, the
  unordered ones, targets and a written depth after; each constant view as the title had it at
  the bind and at the submission and as the card reads it (fed heap, 4096 bytes at most). `:c`:
  no textures. Caps a frame: `LARP_RECORD_COPIES` (64), `LARP_RECORD_CONSTANTS` (512).
- Kept in a ring on the card saved at a flash (`LARP_RECORD_FLASH=1`), or by the toggle: F8, or
  a file `record` in the record folder (`LARP_CAPTURE`'s; scripted runs write it,
  `Work\tmp\c3nort\burst.ps1`), into `record-toggle-<frame>\`: `index.txt` (frames, executions,
  one line per copy), `packs.txt` (`<name> <pack> <first byte> <bytes>` [five texture words]),
  `pack-<n>.bin` and `f<frame>-consts.bin`. Readers: `Work\tmp\c3nort\recan\recread.py`
  (textures), `term\bufread.py` (buffers).
- The toggle's read-back pool is the PC's memory, committed whole when a chunk is made: up to
  `LARP_RECORD_POOL_MB` (1024) in chunks of `LARP_RECORD_CHUNK_MB` (128). Two chunks are made
  when the toggle goes on (a frame's copies, some 163 MiB at the table view, fit in two), the
  others as the copies need them, and each only where the PC keeps `LARP_RECORD_COMMIT_KEEP_MB`
  (1024) to commit after it; else the frame is dropped and counted. The chunks are given back
  when the toggle is off and their copies are written. A list that copied into a chunk keeps
  its buffer until its reset. The report line ends with the pool's MiB, chunks made, given back
  and not made for the commit, and what the PC has left to commit.
- `LARP_RECORD_TARGETS=1` (default 0; C3LOOSE): the color targets as they were before the execution
  too, `role in place target <n> before`: against `role out place target <n>` they show what the
  execution itself changed. A target's copies are of the level and slice its view names, said behind
  the place where they are not the first (`target 0 before level 1`).
- `LARP_RECORD_BUFFERS=<most bytes a view>` (default 0: none, every record as before;
  C3NORT, for the light palette of 1cd9bc634417a981 and its writers): every shader resource and
  unordered access view of buffer memory the tables name, each title range once, is copied byte
  for byte before the execution, and the unordered ones again after it, from the host buffer
  the view's slot shows (the fed heap's card buffer, else the host copy of the title memory),
  behind a wait for all before. With or without `:c`; counted in `LARP_RECORD_COPIES`. A view
  over the most is refused, never cut (a part of a pool would read as the whole). Its line:
  `buffer (file <name>|refused <why>) role in|out place <stage> t<slot>+<entry> buf srv|uav
  address <title hex> bytes <n> from fed-heap|host-copy|-`; the name is a line of `packs.txt`.
  Refusals: no range in the view's description, no bytes, larger than the most, no host copy,
  not in or past the end of its host copy, the frame's copies at the cap, no room in the ring
  or pool. The report line counts copies, MiB and refusals a frame.

## Host recorder (`VICTORY_RECORD`, `crates/victory-gpu/src/replay`)

| Switch | Meaning |
|---|---|
| `VICTORY_RECORD=<folder>` | on; the capture goes to `<folder>\capture-<n>` (code replay) |
| `VICTORY_RECORD_AT=<s>` or `f<frame>` | when; unset: only the trigger (code replay) |
| file `<folder>\go`, or Ctrl+F9 | trigger (Ctrl+F9 polled at each present) (code replay) |
| `VICTORY_RECORD_FRAMES=<n>` | frames (1) (code replay) |
| `VICTORY_RECORD_ALWAYS=1` | record lists from the start (a title that resubmits old lists) (code replay) |

- Lists are recorded for a few frames until a frame's lists were all recorded; the next frame is
  captured (everything sent to the drawing queue between two presents). One capture a process.
  The card is drained and its memory copied at the first submission; before each later one what
  the CPU changed is written. `frame recorder: the frame is captured` / `frame.bin` = done;
  `failed.txt` = failed; read `notes.txt` (what could not be recorded). (code replay)
- The recorder holds the title's watchdog (pause byte, `crate::hold`, `hold.rs`; topics/title.md). (code hold.rs)
- With frame generation on, other queues are waited at most 2 s, the drawing queue 10 s, then
  the capture fails and the title goes on (runs recedge, recedge2 stood still before the fix).
  Record with `VICTORY_DLSSG=0`. (unverified)
- `Record-Frame.bat` runs the diagnostics build armed; the user presses Ctrl+F9 at the shot (bugs
  the probe save cannot reach). Ask before rebuilding runner exes. (unverified)
- Cost on a made-up frame of a title's size: +3-10 ms a frame, a 5.4 s stand-still, ~9 GB. (unverified)
- Kept recording: `capture-1` (the boat frame).

### Running it (`victory replay <folder>`)

- Default: loops the frame (`--loops 5`), timed on the card; `--timing detailed` per command and
  the costliest pipelines; `replay.png` compared with the presented picture. (code replay)
- Experiments (with `--compare` turn by turn): `--skip-clamps`, `--batch-clamps [2]`,
  `--skip-hash-passes`, `--no-barriers`, `--merge-barriers`, `--buffers vram|sysmem`
  (`--only-buffers name=,min=,max=,seen=,id=,!`), `--listing a..b`, `--one-submit`, `--only a..b`,
  `--no-merge`, `--skip-shader <text>`, `--shaders <folder>` (+ `--compare --shaders-b`),
  `--retranslate <folder>` (`--view-limit`, `--raw-views`), `--no-restore`, `--pace <ms>`,
  `--awake`, `--breadcrumbs`, `--debug-layer`. Use the median of loops; wild data can lose the
  device. (code replay)
- What draws a pixel: `--pixel x,y [--of WxH] [--lists a..b]` names every command that changed
  it with its pipeline and values; `--pixel <id>[.<sub>]:x,y`, `--depth`, `--targets-only`,
  `--split <list>:<command>`. (code replay)
- Runs differ (atomics give out places in another order): copies of CPU writes leave words the
  card wrote in this run alone (`merge.rs`). `--wait-all`, `--wait-lists`, `--diverge [runs]`,
  `--diverge-picture`, `--watch <id>:<offset>:<bytes>`, `--slots <list>:<command>`,
  `--check-written`, `--upcopies`, `--flow <lists>` (`--flow-draws`), `--images <folder>`
  (`--texture <id>`, `--raw`), `--until <list>:<command>`, `--dump <text>`. (code merge.rs)
- Limits: reserved resources, bundles, ray tracing, render passes, enhanced barriers,
  predication, `ClearUnorderedAccessView`, `CreateCommittedResource1`+ are reported, not
  recorded; multisampled contents, textures in CPU-visible memory, levels over 256 MB not kept;
  addresses inside memory (indirect arguments with addresses) not rewritten. **Core 2 is not
  captured usefully** (arena tiles, tile mappings, `Barrier`): use PIX or the core 2 checks. (code replay)
- Tests: `cargo test -p victory-gpu --features diagnostics` (`tests/replay.rs`;
  `tests/replay_big.rs` ignored; `VICTORY_TEST_D3D_DEBUG=1`).

## PIX captures (`VICTORY_PIX`, every build, `crates/victory-gpu/src/pix.rs`)

| Switch / trigger | Meaning |
|---|---|
| `VICTORY_PIX=1` or `<path>` | load PIX's `WinPixGpuCapturer.dll` (newest installed, PIX 2611.19) before the device (code pix.rs) |
| F7, or file `pix-go` in `VICTORY_DATA_DIR` | capture the next frames (its first line names the capture) (code pix.rs) |
| `VICTORY_PIX_COUNT=<n>` | frames (1, at most 16) (code pix.rs) |
| `VICTORY_PIX_OUT=<folder>` | output (runs: `pix`) (code pix.rs) |
| `VICTORY_PIX_FRAMES=<n>,..` | diagnostics: frames from the world's first (`VICTORY_CAPTURE_WORLD=1`) (code pix.rs) |
| `VICTORY_PIX_FIX` | on: patch PIX's 32-bit count of a reserved buffer's mapped tiles to 64 bits (code pix.rs) |
| `VICTORY_PIX_PLACE` | on (core 2): programmatic capture; the arena's CPU buffers let go before and placed again after (code pix.rs) |
| `VICTORY_PIX_HOLD` | on: under PIX's layer the title's watchdog is held for the whole run, and a stall of the title's presents over 10 s is dumped every minute while it lasts (`PIX: stall state`, `PIX: stall`, `PIX: stall dump`); `0`: held only while a capture is taken (code pix.rs) |
| `VICTORY_PIX_COMPLETE=<n>` | core 2: a capture asked for waits for `n` presents in a row (30) without a call dropped for a pipeline being made; `0`: at once (code pix.rs) |
| `VICTORY_PIX_COMPLETE_CALLS=<n>` | a present counts toward those only with at least `n` drawn calls (draws, dispatches, mesh dispatches, indirect executions) since the last (1,000; the world ~14,000): black and loading frames start the count again (code pix.rs) |
| `VICTORY_PIX_COMPLETE_MIN=<m>` | the most minutes it waits (12); then it captures anyway, warning that the frame is incomplete (code pix.rs) |
| `VICTORY_PIX_EARLY` | on: under PIX's layer pipelines start early as without it; `0` (only what draws ask for) dropped loading-screen calls in core2pix5 and the card faulted, taking the PC down: never use it (code make.rs) |
| `VICTORY_PIX_PIPELINE_WAIT` | on: under PIX's layer, core 2 has a call whose pipeline is still being made wait for it instead of dropping it; `0`: dropped (code core2/list.rs, pix.rs) |
| `VICTORY_POOL_GIVE_LATER` | on: a pooled texture's release never waits for the texture pool's lock; its piece is taken in when the pool is next held. `0`: the release takes the lock, as before (code pool.rs) |

- Core 1: `CaptureNextFrame` at the host swap chain's present. Core 2: programmatic capture
  (`BeginProgrammaticGpuCapture` at the asked title present); the title stands ~2 s; the watchdog
  is held until PIX has written the file (`PIX: capture written`, or `no capture written` after
  10 min). A capture is refused if it would leave the drive under 20 GB (`arena_mb` + `pool_mb`
  in `PIX: capture asked for`). (code pix.rs)
- In a core 2 run: `probes\Run-Core2.ps1 -Tag <t> -Pix 20` (pix-go 20 s after play, ends at
  `PIX: capture written`, at most 1800 s, and as long without frames). Streamline stays off. (code Run-Core2.ps1)
- Reading: the gdk MCP's `pixtool` (`open-capture <f> save-event-list`, `save-screenshot`,
  `--counters=...`, `save-resource --global-id=<draw>`, `perform-single-playback`; log in
  `%TEMP%\pixtool.log`). Playbacks run on the card: under `probes\build.lock`. `run-debug-layer`
  fails on this PC for every capture (device removed at once). Buffers, UAVs and pipeline state:
  open in `WinPix.exe`. (unverified)
- Found (run core2pix): PIX counted a 4 GiB reserved buffer's mapped tiles in 32 bits (`shl r12d,
  16` at WinPixGpuCapturer +0x75690) and ended the process (0xC0000409): fixed by
  `VICTORY_PIX_FIX`; tests `pix::tests::a_4_gib_reserved_buffer_mapped_whole_is_captured`,
  `the_tile_count_fix_writes_its_one_place_only`. (test a_4_gib_reserved_buffer_mapped_whole_is_captured)
- Under PIX's layer the host pipeline library is made empty and never read or saved (PIX wrapped
  it and saved 848 bytes over the warmed file); in every run a save that shrinks below half the
  loaded size keeps the file (`pipeline_library_shrank`). (run core2pix)
- Found (run core2pix2): with the library empty under the layer, play began, then the title made
  no frame for 30 s while 1,102 pipelines were made, and its watchdog ended the run on purpose
  ("write 0x0" at image+0x23cf683, the crash callback +0x23cf620 called by the watchdog thread
  +0x2215a60; title.md "The title's watchdog"); the capture was never asked. Hence `VICTORY_PIX_HOLD`:
  the pause bit (image+0x71b6330, read by the watchdog alone) is set once a second by a thread of
  ours (`crate::hold::hold`). `Run-Core2.ps1 -Pix` allows 1800 s without frames.
- Found (run core2pix4): play began with ~1,450 pipelines still being made, 17-55 at a time asked
  for by draws; the capture caught a frame with calls dropped. A capture asked for under core 2
  waits for a complete frame (`VICTORY_PIX_COMPLETE`): lines
  `PIX: capture asked: it waits for a complete frame` (asked_missing, queued, first named),
  `PIX: waiting for a complete frame` every 15 s, then `PIX: the frame is complete … capturing`
  or the warning `… still INCOMPLETE at the wait's limit`. (test
  a_complete_frame_is_presents_in_a_row_without_drops)
- Found (run core2pix5, no pipeline started early): the loading screen dropped one draw a frame
  from 41.147 s to 43.47 s (log clock), the pipeline [vertex 0602c238, pixel a78d088f], asked at
  41.149 and made in 2,320 ms (core2pix3/pix4: made early in 4-8 ms). The card faulted on
  submission 1127 (frame 564, one list, sent ~45.8 s), 2.3 s after the last drop; until 44.93 s
  the frames held 3 draws, no dispatch and no indirect execution. The run names no faulting work:
  the drop is not a confirmed cause (that draw writes render targets only; core 2's shaders reach
  memory through range-checked windows and tag-checked, clamped view records).
- Hence, under the layer, a call whose pipeline is still being made waits for it on the recording
  thread instead of being dropped (`VICTORY_PIX_PIPELINE_WAIT`, on; `Recorder::made_now`): lines
  `PIX: a call waited for its host pipeline instead of being dropped` (first 8, with shaders and
  ms), then every 64th with sums; `pipeline_waits` on the capture lines. Pipelines start early
  under the layer as without it (`VICTORY_PIX_EARLY`, on; never `0`).
- Found (run core2pix6): 922 calls waited for their pipeline (338 s in all), no card fault; the
  capture (12.4 GB, 123 s) held a black frame: as it was asked, the title went to a black screen
  of 1 draw a frame (probe shot 03; the world ~14,000 calls) and those frames met the 30 presents
  without drops. Its events: 1 draw, 24,209 dispatches and 24,210 texture copies (our texture
  preparation), no indirect execution. Hence a present counts toward a complete frame only with
  `VICTORY_PIX_COMPLETE_CALLS` drawn calls (`thin_presents` on the capture lines).
- PIX's own pipeline library keeps nothing: it serialises to 848 bytes, empty or holding six
  pipelines (a 16-byte header, then zeros), and a library made from those bytes is refused with
  0x887E0002 (made for another driver version); loading from it in memory works. So nothing is
  saved or warmed for PIX. (ignored card test pixs_pipeline_library_across_a_serialise, run alone
  with `VICTORY_PIX=1`)
- Found (run core2pix3, its one stall dump named by `probes\stallnames.py`): presents stopped 52 s
  in, for good. One thread waited for the texture pool's lock (`pool::TEXTURES`) with
  WinPixGpuCapturer +0x6eaa8 below it (a function that destroys PIX's wrapper of an object);
  another waited in PIX's recursive global lock (WinPixGpuCapturer +0x2e0fd0, taken at
  +0x1968ec). The pool holds its lock through `CreateHeap`, `MakeResident` and dropping heaps,
  and a pooled texture's release (an object of ours it holds, run when the texture goes) took the
  same lock, inside PIX's layer. Read: the pool's holder waits for PIX's lock inside a D3D12 call
  while PIX's holder waits for the pool in a release, or a release runs on the pool's own holder
  inside its `CreateHeap` (unconfirmed: the dump's 8 scanned words did not reach the holder). The
  ten threads seen "in the xmem hooks" are the idle page-mapping workers (`xmem::pool::serve`;
  the hooks' `__CALLSITE` words are statics' addresses in a scan).
- Hence: the release never waits for the pool (`VICTORY_POOL_GIVE_LATER`; pieces go through
  `pool::RETURNED`, test `a_texture_released_while_the_pool_is_held_gives_its_piece_back_later`),
  and the stall dump names holders: `PIX: stall state` (the pool's holder thread, ms held and what
  it does; `released_held_self` / `released_held_other`: releases that found the pool held, which
  waited before; the sync thread's work and since when; threads waiting for a pipeline, by key and
  shaders), `PIX: stall threads=N ids= names= at=` (16 frames unwound on a stack copy as the
  sampler does, `|` then scanned words where the unwind stopped), `PIX: stall dump` (`sum_ok`:
  places plus unread threads equal the snapshot), every minute while the stall lasts.
  (test a_stall_names_where_the_threads_are)
- Cost: PIX keeps a reserved buffer's mapped tiles when a captured list binds it; core 2 binds
  every arena buffer, so a game frame is expected at ~24 GB before compression (unverified: no
  whole game frame captured yet). Heaps filled through a CPU buffer before their tiles were
  mapped were written three times and ~25x slower; hence `VICTORY_PIX_PLACE`
  (`Arena::unplace`/`place`). 13 core 2 card tests capture and play back
  (`core2::tests::one` with `VICTORY_PIX_OUT`).

## Title-side capture (`VICTORY_TCAP`, `crates/victory-gpu/src/tcap`)

| Switch | Meaning |
|---|---|
| `VICTORY_TCAP=<folder>` | on; `<folder>\tcap-<n>` (needs `VICTORY_THIN=1`, the launcher's default) (code tcap) |
| `VICTORY_TCAP_AT=<s>` or `f<presents>` | armed by itself; unset: only the trigger (code tcap) |
| file `<folder>\go`, Ctrl+F9 | arm (do not set `VICTORY_RECORD` too) (code tcap) |

- Keeps how every live object was made from the start (`tcap/hooks.rs`); armed, holds the
  watchdog; three presents later drains the line and the card and writes objects, every heap
  slot (as views), graphics memory (`memory.bin`: every GPU-visible range by `crate::kinds` and
  our own memory, zlib), then every call to the next present with the CPU's changed pages a
  submission. `card.bin` (`tcap/card.rs`): textures shaders may write, read back and tiled, and
  declared-written buffer copies (`shadow::written_copies`); multisampled ones left out.
  `presented.png`/`.rgb` for comparison. (code tcap)
- Play: `victory tplay <folder> [--core 1|2] [--image f.png] [--trace] [--repeat n] [--poke
  addr=floats]`, or `probes\Tplay.ps1 -Runner <exe> -Capture <folder> [-Trace] [-Repeat n]
  [-More '...']` (holds the build lock, the launcher's environment). Regions are reserved at
  their captured addresses (ours elsewhere if taken), objects made again through the same
  methods, calls replayed in order (`tcap/stream.rs`). Report: objects, calls, our time by kind,
  CPU time, card busy, drops by program (`crate::drops`), PSNR against the game. (code tcap)
- Limits: objects made before set-up unknown; physical pages at several addresses are separate
  copies; CPU-only memory not captured (zeros, value writes there left out); the thin stream
  merges root view kinds; addresses inside memory not moved. `--core 2` not built. (unverified)
- Tests: `cargo test -p victory-gpu --features "diagnostics victory-shader/host" --lib tcap --
  --test-threads 1`.
- State (unverified why): tcap-1 (2026-12-01) plays in ~33 s through core 1, picture black;
  tcap5 (2026-12-02, with `card.bin`, `tcap-run2\tcap-1`) flat dark gray (PSNR
  6.6 dB): most draws run bound but write nothing; a list recorded once and resubmitted every
  frame ran empty (lists now keep calls from set-up; needs a new capture); 332 textures in
  swizzle mode 24 not tiled (`victory-formats` lacks it). Core 1 itself runs such a resubmitted
  list only the first time (a core 1 bug).

## Offline questions that came after replay

The CPU reference executor against a recorded dispatch (`exec::tests::recorded_group`,
`VICTORY_EXEC_GROUP`, input `exec226`); a lane-trace variant of a translated
program run through `--shaders`. Found this way: black beach sand, the blocky band, the water
boxes (history/picture.md). (unverified)
