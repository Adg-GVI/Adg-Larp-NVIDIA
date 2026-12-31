# The benchmark: the same flight every run, timed segment by segment

A benchmark run flies a fixed path through chosen spots (the built-in module, the flight, what it holds
and the marks: [benchmark-flight.md](benchmark-flight.md); code `Addons/benchmark`), and the host times
every present between its marks (`crates/larp-gpu/src/benchrun.rs`). Two runs of the same plan have the same
inputs, so their segments can be compared one to one: frame times, hitches, memory, the card's
time. Status (runs benchab3-6, 2026-12-04): the flight is the same every run (every segment as
planned but Key Lento's route, whose line passes through the map 0.5 s in; the work per frame
within 1 % between runs). Two runs of the same exe came within a median 3.3 % of each other over
29 segments (benchab3-4) and 11.7 % (benchab5-6, the second slower in every segment: a 30 fps
floor on the host's presents in benchab6 and every run since, not in benchab5; see "The 33.3 ms
floor"). **No run of all ten spots has finished**: core 2 lost the card (benchab1, 2, 4) or
the title's own GPU watchdog ended it (benchab3, `FUN_1423cf620` writing address 0) 10-17 min
in, at different spots; three spots (about 6 min) finish. Core 3 (larp) runs it too, from
Run-Bench or larp's F10 menu: "Core 3" below (no core 3 run yet).

## Running one

- `powershell -NoProfile -File probes\Run-Bench.ps1 -Tag <t> [-Spots all] [-Phases ...]
  [-Passes N] [-Clock HH:MM] [-Weather <name>] [-Shots] [-FG] [-Extra 'A=1;B=2']`. Frame generation
  is off (the user, 2026-12-11) unless `-FG` leaves it to the settings. It builds the plan,
  builds larp (`probes\Build.ps1`, unless `-NoBuild`), and runs `probes\Run.ps1 -Bench` ("Core 3"
  below) with the switches
  `VICTORY_BENCH=<plan>;VICTORY_BENCH_EXIT=1;VICTORY_AUTOSTART=1;VICTORY_BENCH_OUT=Logs\bench-<t>`
  (plus `VICTORY_BENCH_CLOCK` / `VICTORY_BENCH_WEATHER` when given). The wait (a ceiling: the run
  ends itself): 300 s, then per stop the flight (settle 5, look 10, route up to 25, climb 12,
  circle 28, dash 10 s: 90 s at most) plus 30 s for the teleport and the landing's check, times
  stops and passes, plus 30 s. At the end it prints
  `python probes\runlog.py bench <t>`.
- Only the orchestrating session launches the game (CLAUDE.md); the script takes the lock
  through Run-Core2 / Run-Locked.
- The run needs neither the window in front nor OS input: the start screen is passed by
  `VICTORY_AUTOSTART`, and the input layer keeps the user's keys, mouse and pad from the game
  while `benchrun::blocking()` (from launch until the benchmark ends; [controls.md](controls.md)).
  Esc asks the flight to stop (`VICTORY_BENCH_ABORT`, set by `benchrun::request_abort`).
- `VICTORY_BENCH_EXIT=1` (a larger number: so many s): 3 s after `bench: done` or `bench: aborted` (the files written), the
  process ends the way a closed window ends it (victory-hle `lifecycle::end_title`: the title
  suspended, the pipeline cache saved). Probe-Save then reports "game exited", which Bench-AB
  counts as a failed run (exit 1): Run-Bench judges the run by the log's `summary run` line.
- The window is best left visible (not minimized): a minimized window's presents come back
  occluded and their pacing changes. Presents the swap chain did not show are counted per
  segment as `unshown=`.
- `-World real|clean` (`VICTORY_BENCH_WORLD`; real by default since 2026-12-06): "Real and
  clean" below. `-Core 3`: "Core 3" below.

## The plan

`all` or spots by slug or 1-based number, comma-separated, then optionally `/phases` and
`*passes`: `downtown,beach/circle*2`, `1,3/look,route`, `all*3`. No `;` (the run scripts split
switches there), no `=`. Spots (`spots.rs`): downtown, industrial, airport, suburbs-north,
suburbs-south, key-lento, hamlet, marsh, stone-hills, beach. Phases are flown in their own order
(settle, look, route, climb, circle, dash) whatever order they are named in. Each stop begins
with a `travel` segment (the teleport and the ground's load: 3-20 s, not part of comparisons).

## What is held fixed

The flight holds the clock (13:00 by default) and date (2026-06-15), the weather (clear), the
traffic and people as the world says ("Real and clean"), the player invincible and never wanted,
the camera's every pose a function of the spot and the time into the phase, the field of view 50°. The host holds the input (none reaches the game). Run-Core2
holds the build (the warm exe), the user's play switches (Run-Bench takes Play-VIctory.cmd's defaults but paths, logs and window: 1080p render, refresh refits, ...; `-NoPlay` leaves them out; runs before 2026-12-04 evening had none, not comparable), core 2's switches (ray tracing on, DLSS and frame generation
off, the settings file off), and the save's clock at load (`VICTORY_CLOCK`, set by Run-Bench to the
benchmark's own clock, so the host's hold after a load does not undo it). The start: the host gives the flight
its go (`VICTORY_BENCH_GO=1`, `bench: go ... s after the flight said it is in play`) once it
is in play and, for 2 s, no pipeline has been building and the world was drawn (at
least 1,000 draws a frame, `benchrun::WORLD_DRAWS`, averaged over the last second's presents,
`benchrun::DrawWindow`; `benchrun::go_when_quiet`), so the first segment does not begin while
the load's pipelines are being made or the loading screen is up (run benchshot1, main c9a9cb3:
the go came on the loading screen, 14-15 draws a frame; downtown settle and look timed it,
`as_planned`). A flight segment with over a tenth of its frames under 1,000 draws a frame over
their last second is `plan=loading` (not comparable). One present's own count is not its frame's:
the panel's total steps per core 2 pass while the title's frames pair up, so presents read 0 and
the next two frames' worth (run crash1: 7429, 7505, 7190, 0, 14378; the per-present rule marked
29 of 30 world segments `loading`; the second's mean is 1,867-9,270 in all of them). **Runs from
this change on are not compared with earlier benchmarks** (the start moved, and the files'
columns grew). Not held: what the
shader and pipeline caches hold (a cold cache builds pipelines during the flight:
`pipelines_building` shows it), background load on the PC (judge
by in-run pairs or two runs taken close together), and the streaming state left by the spot before.

## Outputs

One line per segment, target `bench`, logged at the first present after its end mark:

```
bench: result seq=3 pass=1 spot=downtown phase=look secs=12.0 frames=512 span_ms=12003.1
  sum_ms=12001.2 check=ok avg_ms=23.44 p50_ms=22.10 p90_ms=27.80 p99_ms=41.20 max_ms=63.00
  low1_fps=21.3 low01_fps=15.9 hitch50=1 hitch100=0 unshown=0 gpu_ms=17.20 draws=4321
  drops=12.0 vram_gb=9.81 vram_delta_gb=0.12 vram_budget_gb=29.50 ram_gb=14.20
  ram_delta_gb=0.01 pipelines_building=0/3 plan=as_planned
```

(one line in the log; figures here invented.)

- A present belongs to the segment open when it is made; its interval is the time since the
  present before (which may lie before the segment's start). `frames` intervals; `span_ms` the
  start mark to the end mark; `sum_ms` the intervals' sum.
- **Self-check** `check=`: `sum_ms - span_ms` must lie between minus the interval that spans the
  end mark and plus the first interval (marks and presents are timed under one lock).
  `FAILED`: a present went missing or was counted twice: do not use the segment. `no_frames`:
  none came.
- `avg_ms`, `p50/p90/p99_ms` (nearest rank), `max_ms`; `low1_fps` / `low01_fps`: 1000 over the
  mean of the slowest 1 % / 0.1 % of intervals (at least one); `hitch50` / `hitch100`: intervals
  over 50 / 100 ms; `unshown`: presents the swap chain did not show.
- The stats panel's figures, read at the first present after the start mark and after the end
  mark (`frames` presents apart): `gpu_ms` the card executing core 2's lists a frame (core 2's
  timestamps; `-` without them); `draws` and `drops` a frame (core 2's calls and calls dropped;
  core 1: draws only); `vram_gb` / `vram_budget_gb` the card's memory in use and its budget at
  the end, `vram_delta_gb` over the segment; `ram_gb` the process's committed memory (the
  panel's RAM GAME), `ram_delta_gb`; `pipelines_building` the pipelines queued and not made at
  start/end.
- `plan=`: `as_planned` / `differs` (the flight's end mark: a camera bump, frames drawn off the
  path or over 0.75 s behind on it, or the camera left standing between glides: benchmark-flight.md, the
  **Benchmark** item), `travel`, `cut` (no end mark: the run ended or another segment began),
  `unknown` (an end mark with no verdict), `loading` (over a tenth of the frames under 1,000
  draws a frame over their last second; `loading_frames=` counts them in every segment).
- **Pacing** (C2PACE; `benchrun::pacing`, `pace::evenness`): `flips_pct` (the share of changes
  between successive intervals that reverse the one before: random ~67 %, short/long pairs ~100 %)
  and `change_ms` (the median change) of the presents; the same of the card's finishes of the
  pictures (`card_p50_ms`, `card_flips_pct`, `card_change_ms`; `card_unknown` frames without one;
  core 2: a thread waits for each picture's fence, `core2::present::done_at`; with tearing that
  is when it is shown, behind a composing desktop at its next refresh); of the title's game step
  read at each present (`step_flips_pct`, `step_change_ms`); `step_card_ms` the median
  |card interval − game step| at the lag of 0-3 frames (`step_lag`) that makes it least: how far
  the world's step and the shown interval differ; `paced_pct` the frames with the even pacer on
  (display.md "Even pacing").
- With `VICTORY_PACE=turns` the summary adds `summary pace=off|on phase=...` lines: the judged
  frames of each state (changes within runs of one state), avg, p50, p99, the three evennesses,
  the card's p50 and `step_card_ms` (medians of the segments').
- At the end: `bench: summary run plan=... segments= as_planned= differs= cut= unknown= travel=
  checks_failed= ended=done N segments|aborted <why>`, then one `bench: summary phase=<p>`
  line per phase pooling the intervals of its segments that are as planned (travel: all) with a
  good check (`segments=` all, `used=` pooled, `secs=`, the same figures, `gpu_ms` weighted by
  frames), then `phase=all`: every phase but travel.
- `VICTORY_BENCH_OUT=<prefix>`: `<prefix>-segments.csv` (the result lines' fields as columns)
  and `<prefix>-frames.csv` (`seq,pass,spot,phase,frame,ms,interval_ms,card_ms,step_ms,pace,draws,draws_1s`:
  each present's ms since the segment's start mark and its interval, when the card finished its
  picture (ms since the start mark; empty: unknown), the title's game step, the pacer's state (0
  off, 1 on, 2 settling), the draws read at the present and their mean over the last second (the
  loading rule's)), written at the end (`bench: files ...`).
- Shots: target dumps and F7 are in the capture and diagnostics builds (`capture.rs`); bench runs
  set no `LARP_CAPTURE`, so the host saves no frames. `Run-Bench.ps1 -Shots` takes the window's own content
  (PrintWindow, no focus needed) at about the middle of each segment but travel, timed from the
  log as it is read (to ~1 s): `Logs\bench-<t>-shots\bench-<seq>-<spot>-<phase>.png`. The
  shot job follows the game's own process: a `victory.exe` started after it, with a window (rb3
  saved 0 shots: another session's windowless `victory translate` ran while the run waited for the
  build lock, the job took it for the game and stopped when it ended).

## The 33.3 ms floor

From benchab6 on, every benchmark's host presents stop at 33.3 ms: in the frames CSVs, the share
of intervals under 32.5 ms and at 33.3 ms is 55 % / 2 % in benchab5, then 1 % / 55 % (benchab6,
benchab5's exe minutes later), 1 / 50 (benchshot1), 1 / 42 (crash1, main d6764d5, no launcher
switches), 1 / 35 (pace2). Above the floor the spread is continuous (no vertical-blank steps),
and the card's finishes of the pictures still come 20 ms apart (crash1). The swap chain's
`Present` call takes 0.42 ms a frame in benchab5 against 4.1-8.6 ms in those runs (core 2's
timing line, window medians), and about 0.4-0.8 ms in runs too slow to reach the floor
(c2tex1, crash2). Putting a 33.3 ms floor under benchab5's own intervals gives the later runs'
averages: downtown look 45.4 ms (crash1 44.2, pace2 46.9), circle 39.0 (39.0, 39.0), Key Lento
look 53.7 (55.9, 55.9), circle 41.2 (41.8, 42.7). So the ~20 % between benchab5 and pace2 is the
floor, not the launcher's switches (crash1 had none and is as slow).

What sets it is not measured. Our code has no 30 fps limit on the host's `Present`
(`VICTORY_FPS_CAP` acts on the title's frame waits, and the pacer came after benchab6). The
benchmark window never has the focus (`WS_EX_NOACTIVATE`, [controls.md](controls.md)), so a
limit for programs in the background is the first suspect: the NVIDIA control panel's
"Background Application Max Frame Rate" or "Max Frame Rate", a frame limiter such as RTSS, or
the desktop composing a window that is not in front. Core 2's timing line says it for each run
(`core2::present::text`): `N Present calls, F % with our window in front; of N intervals U %
under 32.5 ms, A % at the 30 fps floor (32.8-34.0); presentation mode in N samples: composed,
overlay, independent flip, failed, unknown` (the mode from `IDXGISwapChainMedia`, every 16th
present). runlog: `present_ms`, `under_floor_pct`, `at_floor_pct`, `front_pct`, `composed_pct`,
`iflip_pct` in `series`. Compare runs only when both have the same floor figures.

The user saw it in the runs' window (2026-12-05: the start video and loading screens under 30
fps), and check4's loading windows sat at it (26 fps, `at_floor_pct` 60-70, `front_pct` 0;
benchab5's ran at 100-130). The test: `VICTORY_WINDOW_FRONT=1` (unattended runs) brings the
window to the front once; if the floor is the background's, `front_pct` goes to ~100. It asks for
the game's own window ([workflow.md](workflow.md) "The window watch").

## Real and clean

`VICTORY_BENCH_WORLD` (Run-Bench `-World`): `real` (the default since 2026-12-06: the game's own
traffic, parked vehicles and people) or `clean` (deterministic: none); how to compare
real runs, and the camera kept out of vehicles (C3BENCH round 2, `in_vehicle_*` in the results):
[benchmark-world.md](benchmark-world.md). Never compare runs of the two worlds.

## Comparing two runs

- `python probes\runlog.py bench <t>` (MCP `run_bench`): the start mark, a row per segment, the
  summary. `python probes\runlog.py bench-compare <A> <B>` (MCP `run_bench_compare`): segments
  paired by (pass, spot, phase), B against A: avg, p50, p99 with % differences, 1 % lows,
  hitches, VRAM, GPU ms; flags a segment that is not as planned in either run, fails its check,
  or whose frame counts differ by over 1.5x or lengths by over 5 % (250 ms at least); then the
  **similarity**: per phase and overall, the median absolute % difference of avg ms (and the
  median signed one) over segments comparable in both.
- **Comparable segment**: not travel, `plan=as_planned`, `check=ok` in both. Two runs of
  the same build and plan should come out within a few % (baseline drift between runs of the
  same exe is 5+ ms on release frames: memory "Baseline drift"); a change is judged by the same
  phase across all spots, not by one segment.
- **States inside one run** (`-Cuts a,b,c`): one a pass, or with `-Windows` one every 5 s, each pass beginning one
  further on, so each stretch of the path is flown under every state. `python probes\runlog.py windows <t>`
  compares them at the same places (by the frames CSV's `cuts`), each spot by itself too; its error is low by a third (c3ready1).
- Route lengths differ by spot (route length / 15 m/s), so segments are compared by name, never by
  their sequence number across different plans.

## Core 3

Core 3 (larp; C3BENCH, 2026-12-06) has the same flight, marks, result lines, files and report
tools; its input and F10 page: [core3-additions.md](core3-additions.md) "Benchmark".
- **Timing** (`crates/larp-gpu/src/benchrun.rs`): one present per title frame (`queue.rs`).
  With frame generation the swap chain shows more: `shown_per_frame` (result) and `shown`
  (frames CSV) count its presents per title frame (2 at 2x). `front_pct` / `front`: our window
  was in front. Larp has no card timestamps or pacer: `gpu_ms`, `drops`, `card_*`, `step_*` are `-`.
- **Run-Bench** builds with `probes\Build.ps1` (default
  `target`; `-NoBuild` skips) and runs `probes\Run.ps1 -Bench`:
  Play.ps1's runtime set-up, its own cache (`Work\cache-bench`, copied once from the play
  cache) and data (`Work\data-bench`, put back before each run from `Work\data-bench-base`),
  `VICTORY_NO_CRASH_DIALOG=1`, `VICTORY_WINDOW_FRONT=1`, the log `Logs\probe-<t>.log`. It
  refuses an exe path without the NVIDIA profile's setting (run `larp.exe nvprofile` once as
  administrator for it), stops a run that has no benchmark (`not available`), and waits 600 s more.
- **From the game:** F10, Addons, Benchmark (its switch: `addon_benchmark`): all of it, or the spots and phases
  picked, the passes, *Empty world* (`clean`, benchmark-world.md), the hour and the weather; a small panel with
  the run's, each spot's and each phase's frame rate and the CSV at the end. Any number of runs a session, one after another:
  each request has its own number (`VICTORY_BENCH_RUN`), its own files and its own result; the flight waits for the next
  number after each run, and larp clears `VICTORY_BENCH` at its end. With the mod menu linked too, a run asked for later in a session
  flies with its switches as they are (a run asked for at start restores none), so compare runs of one kind. No shots
  (Run-Bench `-Shots` takes them).
  - **Not before the game's first-time setup** (`larp-hle` `bench.rs` `setup_done`): the menu refuses until
    a story save (`SARC<slot>`) and the settings profile are on disk (`xgamesave::played`), or play has begun
    in this session (`bench: play has begun`). `VICTORY_BENCH` at launch is not checked.
- **The F3 stats show in full through every benchmark** ([ui.md](ui.md) "The stats"), then as before it; the input is held.
- **On the picture** (`larp-gpu` `benchhud.rs`, from the start mark's plan and the segments): in flight a
  strip at the bottom (spot n/m, phase, frame rate, time left, the run's bar), during `travel` a card
  naming the next spot, before it what the start waits for. `VICTORY_BENCH_HUD=0` (`-NoPanel`) shows none, nor the stats.
- **The end screen** (`benchend.rs`, 60 s): the settings flown with, the rate over the flight as a graph
  (the shares under 30, 30 to 60 and over 60 fps are its slices'), a row a spot (`bench: summary
  spot=<slug>`), each phase, the change against the last run as planned of the same world, spots, phases
  and passes (`bench-history.txt` beside the run's files; dim under 3 %: runs drift by that much).
- **Full rate without the focus:** a window behind others is presented at 33.3 ms ("The 33.3 ms
  floor"; not measured on core 3). Leave the game in front and work on the other screen or a
  window beside it: the game takes no input during the run. Leave out segments with a low `front_pct`.
- runlog reads larp's frame line (`fps`, `frame_ms`, `prep_ms`, `gpu_ms`, `draws`, `dropped`,
  `being_made`), presents line (`pr_*`), every ERROR, RAW and WARN kind and a removed device
  (`DEVICE REMOVED at`); the world starts 5 s after the first 1,000-draw window
  (`probes\test_runlog_larp.py`).

## Program census and turns

Which program draws a picture fault, in one run of every build (`core2/turns.rs`, C2TEX).

- `VICTORY_CORE2_CENSUS=1` (the plant words: Foliage, Tree, Leaf, Imposter, Billboard, Grass,
  Palm and more) or `=<text>,...`: host pipelines one of whose shaders' containers holds a text
  are counted by label (each stage's shader hash and first program name).
  - Each benchmark segment ends with "core 2 census of bench segment <seq> <spot> <phase>":
    frames, programs drawn, calls, and the check that the programs' calls add up to the
    census's.
  - Then one line a program, most calls first: calls a frame by kind, host pipelines, label.
  - A program drawn downtown and not at Key Lento shows as a line in one segment and not the
    other (`runlog.py grep <tag> "census of bench segment" --width 400`).
- `VICTORY_CORE2_TURNS=<text>,...` with `VICTORY_CORE2_TURN_SECONDS` (default 3): turn i of a
  round leaves out the calls of host pipelines holding text i (every text a pipeline holds, so a
  family's name can follow its variants), and turn 0 leaves out nothing.
  - A text `xx:hex` names a stage by its shader hash, as the census labels it (`pi:d3bf7d8d`:
    one pixel variant); any other text, a container holding it.
  - Each benchmark segment starts a round.
  - `VICTORY_CORE2_TURN_SECONDS=0`: a turn a segment that is not travel, the first leaving out
    nothing. The pose is a function of the phase's time alone, so `downtown/route*n` flies the
    same path n times, each pass without one text: the shots compare the same view. Its ended
    line comes at the segment's end.
  - Lines "core 2 turn n began" and "core 2 turn n ended". The ended line comes one turn later,
    once other threads' calls have landed. It gives the frames, calls a frame by text (all and
    left out), and the check that the text left out lost all its calls and the others none.
  - The panel's second line becomes "TURN n LEAVES OUT k/m TEXT".
  - `Run-Bench.ps1 -Shots` adds a shot in the middle of each turn of a segment that is not
    travel: `bench-<seq>-<spot>-<phase>-turn<n>-<k>of<m>.png`; with a turn a segment, the
    segment's own shot carries the turn in its name.
  - A left-out call is not a drop. The picture lacks that program for the turn, so judge the
    shots, not the frame times.
- `VICTORY_CORE2_VIEWS_OF=<text>,...` (texts as the turns'; `core2/viewsof.rs`, C2GEO round 11):
  what the named pipelines read through their tables, each distinct texture or buffer told once
  (128 at most a pipeline): "a texture read" (levels and copy, the title's layout field and flags, our
  swizzle and bytes, the view's format, dimension and levels, filled from title memory or on the
  card, whose memory) or "a buffer read" (address, stride, bytes, whose). Line "core 2 views of
  named programs" (5 s, runlog `vo_*`): calls, entries by class (adding up), and `vo_pick`, the
  textures our layout-0 pick lays out otherwise than `XGSuggestSwizzleMode` (gdk `xg`: only 2D
  textures with the unordered access flag alone, ours SW_4KB_S, Microsoft's SW_4KB_R_X or
  SW_64KB_R_X). (tests core2::viewsof)

## Code

- `benchrun.rs`: the marks (`mark_text`, `parse_mark`), the figures (`stats`), the run
  (`Run::note` on title threads through `larp-hle` `bench.rs` `benchmark_says`, `Run::present` on the
  render thread from `host.rs`'s present, cheap while no benchmark runs: one atomic load),
  `sample` (the panel's sources: `Host::video_memory`, `panel::process_memory`,
  `pipeline::making`, `core2::list::panel_totals`, `core2::gputime::busy_us`), the end thread
  (summary, files, exit). Tests `benchrun::tests`: marks from the flight's lines, the figures of
  known intervals, segments taking their presents and passing the check, a lost present failing
  it, the files.
- Core 3: `Addons/benchmark`, `larp-gpu/src/benchrun.rs`, `larp-hle/src/bench.rs` (each with
  its tests).
