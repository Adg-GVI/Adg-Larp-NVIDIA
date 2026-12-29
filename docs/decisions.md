# Decisions in force

Each: date, decision, why, evidence. Superseded decisions move to the area's history file.
Rules for agents' conduct (lock, cleanup, tests on the card) are in `CLAUDE.md`.

## Direction

### 2026-12-21 Detail is not traded for speed, nor speed for detail (the owner)
- `lod_scale` is 2 by default (+6 ms in the city, c3lmb8); the frame time is won back elsewhere. The console's streaming
  limits go by this PC's memory, with a floor of card memory and commit left free (c3lmb27). Goal: 30 fps and up without
  stutter (1% and 0.1% lows), then 40 to 50. Evidence: topics/lmb-ports.md "Object distance", "The streaming budgets".

### 2026-12-29 Noise is taken out where it is made, not filtered after (the user: "no hacks, I want a fix")
- An upscaler with a memory keeps what stands still, so a pixel that draws lots from a short table keeps its grain for ever, whatever filters it later. The program that
  draws is changed to take the mean of what it chose between. Evidence: topics/bounced-light.md "The gather's draws" (c3light26, 27).
- Where the lot is the title's way to show what is half there (a far net), it is drawn so that neighbours agree, and only where that was seen to be better: nets, not
  leaves. Evidence: topics/grain.md "Far netting" (c3light32 to 34).
- Bounced light is the title's `medium` by default again: `ultra` (C3NIGHT) speckles lit walls. Path tracing is an option, off by default.

### 2026-12-27 The title's own faults are fixed in its scripts, from the notes of its later updates (the user)
- The newer files cannot be dumped, so each fault is read in 1.0.2.1's own code. Each change has a switch and a counter, touches only a
  program whose checksum is the one read, and leaves what may be meant as it is. Evidence: topics/title-update.md.

### 2026-12-27 One look for every menu, one place for every add-on (the user)
- The F10 menu, the F3 stats, the Z-ROX and the first-person menu are drawn by one interface (`larp-ui`); a new one follows
  topics/design.md. An add-on lives in `Addons/<name>/`, and F10's Addons tab is the only place that switches it, opens its page or
  its menu (the key that opens it is changed there or under Controls). What the player owns and Spotify's set-up are there too: the launcher asks nothing.
- Spotify has a station of its own beside the game's, which stay as they are. F10 and F3 are fixed keys.

### 2026-12-22 DLSS Quality with model M by default where the card has 20 GB (the owner: a lower render is fine if it looks good)
- At 3440x1440 the model counts more than the size: K smears the road in motion, M keeps it (c3dlss2). 0.75 is a little sharper
  but pops more (c3dlss3). No size changes the frame there. Evidence: topics/lmb-ports.md "The render's size", "The model".

### 2026-12-21 The benchmark streams the world around its camera, every frame (the owner)
- As in play, where the title's focus is the player's; quality is judged while moving, not after a landing.
  Evidence: topics/benchmark-flight.md "The flight". (run c3lmb31)

### 2026-12-15 Ray tracing off: the default fixes are 0xeba9; C3NORT's rounds end here (the user)
- Only bits a run showed acting on their fault are on. Bits 10 + 12 (the bathroom's daylight) stay off: with 5, 7, 8 and 15 on the
  doorway's trail comes back (3.2 %, RT 1.2; c3nort98walkc, walke). The target: big differences, not RT to the percent.

### 2026-12-06 Core 3: larp is the base; core 2 is paused (the user)
- Core 3 = larp (a VIctory fork, upstream branch `larp-upstream`, one commit per zip): semantic
  memory feeds, native DXR, pipelines loaded before the game starts, its settings.
- Why: the user's drive (larpplay3, 17 min, no loss): "3x smoother than ours", picture "1:1 on xbox".
- Kept as larp has it: the pre-launch pipeline load, settings.ini and the F10 menu. Ours brought
  in: the bench, the mod menu and the other additions, the lessons of cores 1-2, each confirmed in
  core 3's data first. Cleanup (the user, same day): core 3 only, all in one folder.

### 2026-12-06 Core 3 defaults (the orchestrator, from the C3 lines' reports)
- Ours on by default: our input (`VICTORY_INPUT=larp` for larp's), key glyphs, `VICTORY_WIDE=screen`,
  the game time ceiling, frame generation only after steady frames. larp's `frame_rate` and
  `upscaler_mode` stand in for `VICTORY_UNLOCKED`/`VICTORY_RENDER`. Off: DLSS 5, XOR addressing,
  the tile floor, `LARP_SIXTY`, `LARP_MESH_ROWS` (c3bench2-3: no `(X,0,0)` record in 19.1M; its clamp path cost the card ~80 ms a frame)
  The trainer links with its switch in F10's Addons tab (default off) or `VICTORY_ZROX=1`; the benchmark does not need it.

### 2026-12-06 Core 3's bench (the user: real world; C3BENCH, C3SIXTY)
- The bench world is real by default; real runs never compare with clean ones or any run before
  2026-12-06; bench runs use `larp-cache-bench`/`larp-data-bench`, never the play folders.
- The array move skips the trainer's `.zrox` section: benches run play's 8 recording threads (c3bench4).
- Only vehicles whose body holds the camera's planned point are removed (C3BENCH r2); runs before
  c3bench8 are not compared with later ones on in-vehicle segments.
- Cuts are compared A B B A per bench pass (`-Passes 4 -Cuts none,X,X,none`), warm against warm:
  pass 1 is cold (c3bench9: pass 4 - pass 1, both none, -5.2 ms). No verdicts from time turns.
- Marker and feed cuts on (c3bench9: -1.4 to -2.5 ms warm); a DLSS-G present with no dispatch: reset.

### 2026-12-06 Core 3's frame line (C3SIXTY r2-r3)
- `LARP_SIXTY_BG` unset (c3bench4: 80 ms CPU freed, frame not shorter); a `sixty` part under 0.85
  of the frame is a chain. Streamline's "over 100ms" WARN is fixed by fixing those frames (c3bench7).
- No `stage_lists`/`bind` cut (c3bench7 <= 0.8 ms a block); the ring's wait (0x1443c433c) and
  object-lock barrier (0x140527bd2) are the title's order: kept.

### 2026-12-11 Core 3's recording ports on by default: C3DROPIT's set and job workers at normal (the user)
- `CUTS_DEFAULT` adds `pass quick slabs ahead order side wake denorm join bind locks stream audio tex`
  (c3dropit4, no frame generation: 54.0 -> 46.0 ms, over 100 ms 18.4 -> 5.0 a minute) and `level`
  (c3ready1: -1.75 ms a frame, faster in all 6 passes, +-1.5). Off: `ready` (+0.12 on top) and the rest.
- The crash recorder (`LARP_D3D12_DRED`) is off in play and runs; `-Extra 'LARP_D3D12_DRED=1'` for a
  removed device. Cuts compared inside one run: `Run-Bench -Cuts a,b,c -Windows`, `runlog.py windows`.
- 2026-12-22, C3BV: `CUTS_DEFAULT` adds `bv`, bandaid's and vodka's ports (c3bv5: 52.4 -> 49.3 ms, p99 85 -> 75);
  `boost` and `still` off ([bv-ports](topics/bv-ports.md)).

### 2026-12-06 Core 3's mod menu and F10 benchmark (the user)
- Z-ROX's release wins (plus5); ours: the money rows, the benchmark. Owned add-ons: none by default (C3OWNED).
  Its hotkeys ship off (F4 only), are set in its page (F4's key in F10 too), and its clash check knows our keys.
- F10 > Addons > Benchmark: parts or all, any number of runs. The heap echo cut stays (c3bench13: half the slots).

### 2026-11-29 Judge by the frame's critical path, with measurements that can show the gain
- Costs summed across threads mislead (S1 removed ~150 ms of lock waits, the frame moved a few ms). (run stripes1)
- A measurement must match the target build kind, the same moment of the save, ≥ 8 A/B pairs, a
  same-day baseline; frame differences within ±0.4 ms are noise; baseline drift 5+ ms run to run.
- Before demanding zero failures, run the test bar on the old code.
- Evidence: history/core1.md 2026-11-29; topics/workflow.md "Game runs and A/B judging".

### 2026-12-02 Code first, then confirm (the user)
- Find causes and fixes from the code (ours, the title's in Ghidra, the GDK, core 1's handling),
  then confirm with card tests and at most one game run. Never launch to look around.
- Why: each round costs lock time for everyone and the user's tokens. Evidence: `CLAUDE.md`.

### 2026-12-02 No chained launches, no reference runs (the user)
- Each launch follows a finished analysis, names the counter that must move and by how much, and
  comes after the previous run's shots and counters were read. Never queue a launch behind a
  merge in one chain; read the merged code for picture risk first.
- Core 1 with RT on is no reference for RT's picture: c1rt1 shows the same halo as core2rt4.
- Why: the user on core2mm3 -> core2sp1, core2rt4 -> c1rt1 -> core2sp2 (back to back, no work
  between; "each launch currently more shit than last"). Evidence: runs.md c1rt1, core2sp2.

### 2026-12-06 Agents: no fixed count; the lock must not become a queue (the user)
- More than three may run (the cap was the lock queue): each analyses fully before a build, takes one lock a
  round (build and every test), keeps to its own files; if agents wait on the lock (build-lock.log), run fewer.

### 2026-12-05 Picture faults are measured over the whole run and attributed in the run (the user)
- Shots are for the user's eyes, never evidence; a fault missing from a few shots is not fixed.
  No PIX/RenderDoc/Nsight captures (core 2's arena: 3 GB files, stalls, a blackout; replay.md).
  In the host instead: meters each second on a small present (dark area, clipped white, detail,
  contrast, streaks; runlog per 5 s); a pixel watch naming the draws that wrote chosen points;
  FLIP maps between A/B bench frames. A fault is fixed when its meter moves where it showed.
- Why: the user on p1fixa/b ("do not judge anything from few shots"; PIX "costs so much disk
  space and is slow"). Evidence: runs.md p1fixa, p1fixb; picture-faults.md (top).

## Safety of the PC

### 2026-12-21 A thread's priority may be raised, as long as the PC does not crash (the owner)
- In place of "never raise; lower only" (2026-11-28). What bluescreened the PC (0x10E
  VIDEO_MEMORY_MANAGEMENT_INTERNAL, 2026-11-28 06:07, core 1) was about 30 helper threads of ours above
  normal at once on a full processor, which starved the driver's: no whole pool of workers goes above
  normal. A few threads, or any thread up to normal, may. Each raise is a cut's part of its own, and its
  first run is read for a starved driver (`device-lost.txt`, WARN, ERROR and RAW kinds). Evidence:
  history/core1.md 2026-11-28; topics/lmb-ports.md "The reading threads".

### 2026-12-01 Tests run on the card, filtered, ≤ 4 threads (the owner)
- The RTX 5090 is the default adapter; WARP only with `VICTORY_WARP=1`. A full parallel suite on
  the card bluescreened the PC once (0x10E, 2026-11-27). Evidence: topics/workflow.md "Tests on the
  card"; `CLAUDE.md`. (unverified)

### 2026-12-01 One heavy job at a time under `probes\build.lock`
- Builds, `victory shaders`, `victory warm`, game launches and headless Ghidra share the lock;
  never build while a game runs; only the orchestrating session launches. Several sessions share
  this PC. Details: `CLAUDE.md`.

### 2026-11-30 E: keeps 20 GB free; big outputs on E: only, one at a time
- E: ran full (0 bytes) on 2026-11-30 from agents' leftovers. Delete your target dir and run
  outputs before finishing; D: is an HDD. Details: `CLAUDE.md`. (unverified)

## Caches

### 2026-11-30 Never feed `known-shaders.bin` to `victory shaders`; rpf only
- It wrote ~300 MB precompiled entries and filled E: (37 GB). Evidence: topics/shaders.md. (unverified)

### 2026-12-02 Experiments use their own `VICTORY_CACHE_DIR`
- A core 2 run once overwrote the user's core 1 shader cache. Evidence: topics/shaders.md. (unverified)

### 2026-12-01 Fill and warm the cache with ray tracing on (`VICTORY_BVH_BUILDER=1`)
- A refill with RT off left RT translations uncached; 0x218 then translated them on the title's
  loading thread and the start screen stayed black. Refill once at the end of translator work.
  Evidence: history/ray-tracing.md 2026-12-01. (unverified)

## Memory and copies

### 2026-11-29 Zero-copy title memory is not the road on this PC
- PC memory read in place over the bus: card +57 ms (inplace2), port #1 card ~28 -> 215 ms; BAR
  memory cannot be the title's (above 2^40, no guards); one copy per physical page saves ~5 %. (run inplace2)
- Core 2 uses BAR-style direct CPU writes into GPU-upload heaps for its arena instead (P0-1). (code arena.rs)
- Evidence: history/core1.md 2026-11-29, 2026-11-30.

## Core 2 defaults

### 2026-12-02 Core 2's thread lever defaults to `workers` (C2REC)
- The title's two priority-2 job workers move off the subrenders' processors (affinity only, no
  priority touched): R 33.8 against 38.4 as is (core2rec3), 35.6 against 38.9 (core2rec2), both
  in-run. `VICTORY_CORE2_LEVERS=none` turns it off.
- The subrenders' `Sleep(1)`s at title+0x4b06 are the title's back-pressure (core2rec3: 178.7 of
  181.7 segments wait for queue fences): they follow the chain. (More segments were never tested: 256
  asked for, the title's 216 made. C3BV gives 384, [bv-ports](topics/bv-ports.md).)

### 2026-12-02 Runs are compared at the same world clock (C2CLK)
- Each run autosaves into the user's save, so the next loads its end time (card 42 -> 72-107 ms at
  one spot from day to night). The probe scripts pass `-Clock 17:30`; the hook holds it after a
  load (8198eae). Compare runs only at the same world clock, or by in-run turns.
- Evidence: runs.md clk1, clk2, core2rq5; topics/workflow.md "A fixed game clock".
- Unattended runs pass `VICTORY_WINDOW_FRONT=1` (2026-12-05): behind others = a 33.3 ms floor (topics/benchmark.md).

### 2026-12-02 Ray tracing runs on the RT cores under core 2; no faults is part of the goal (the user)
- The goal: 30 fps minimum in heavy areas, no graphical faults, RT on the card's RT cores.
  `VICTORY_BVH_BUILDER=1` under core 2; faults seen only with RT off are not chased.
  Stages 1 and 2 are wired into core 2 (agent C2RT). This replaces "stages 1 and 2 stay off
  under core 2" (C2V5): stage 1's hooks were in core 1's lists only.
- Why now: the card itself is over budget (busy 34.5 ms in core2sp2; the emulated walks ~8.7).
- Evidence: runs.md core2sp1, core2sp2; topics/ray-tracing.md "Core 2".

### 2026-12-02 All memory the title's GPU work uses outside the arena is found and covered (the user)
- Every route by which the title's GPU work reads or writes memory outside core 2's arena (copy
  footprints' buffers, views, read-backs) is traced and covered, not worked around per fault.
- Why: the hair's texture copies come from a buffer outside the arena (core2v5c: ~5 copies a
  frame dropped). Evidence: topics/core2-textures.md "Picture faults"; topics/core2-sync.md
  "Views outside the arena". (run core2v5c)

### 2026-12-02 Ours apart: our threads off the processors the title pins (C2Q3)
- core2lev3 by turns: frame median 55.6 ms against 67.7 as is; `R` ~31 against ~37 (core2apart:
  a small gain, kept). Evidence: topics/core2.md "Title threads and placement", history/core2.md. (run core2lev3)

### 2026-12-03 Shared root signatures on by default (C2REC); its cache is `cache-core2-sr`
- core2rec7 by turns: frame 51.8 against 57.2 ms, root signature sets 357 against 1,958 a frame.
  Two runs with `1`, core2ch5 and core2sr2, had no device loss; the losses of core2rec5/rec6 came
  under `turns`, after a sharing->own switch (cause not named). `0` turns it off. The pipeline
  library's names change with it: Run-Core2/Warm-Core2 default to `cache-core2-sr`.
  Evidence: topics/core2-recording.md "Shared root signatures". (runs core2rec7, core2ch5, core2sr2)

### 2026-12-03 Core 2 holds a reset list's uploads until its submissions ran (C2RT round 17)
- `AllocateFromCommandAllocatorX` memory lives with the list's allocator on the console (GDK).
  Core 2 let it go at the title's `Reset` while a submission was in the air: core2rq17 (off) counted
  320-408 blocks a second handed out again before their list ran, all builder stages'.
- core2rq18 (on): `ul_again` 0, held ≈ let go (memory does not grow); the probe's agreement went
  from 94.1-98.4 % to 99.49-99.96 %, unexplained 727-3,022 -> 12-44 a window.
- `VICTORY_CORE2_UPLOAD_HOLD` is on by default, `0` off. (topics/core2-recording.md "Lists' uploads"; runs core2rq17, core2rq18)

### 2026-12-04 A run that removes the host device stops every launch (after all4)
- `probes\Probe-Save.ps1` writes `probes\device-lost.txt`, refusing launches until a code fix's commit deletes it; never rerun for chance (c2tex2, all4).

### 2026-12-04 On by default: read-backs land, textures' views ahead, root constants by span, C2PACE 9's levers
- `VICTORY_CORE2_READ_BACKS` (`0` counts only): check2 land 0.91 ms, stale 0 (c2tex2c: 70-83).
  `VICTORY_CORE2_TEX_AHEAD`: 18 ms a frame off the chain (check2). `VICTORY_CORE2_ROOT_SPAN`:
  0.21 against 0.33 us a call (check2/pace2, other spots); off if a same-spot pair shows no gain.
- `VICTORY_CORE2_TEX_EARLY`, `_KERNEL_FINAL` on (2026-12-05; check9 op_settling 0); `_TEX_HEAD_AHEAD` off again: it moved
  the head onto the textures' thread, already the longer side (tx_ahead_wait 4.6 -> 13.4, C2PACE 10).
- `_KEEP_SMALL` on (check11 turns: frame 80.1 -> 69.5 ms, refits 7287 -> 4940 a window, +2.5 GB, under budget);
  `_HEAP_HOLDS` on (check16 turns, downtown route: 66.7/85.1 ms against 100.3/92.6; walk ≤3.5 ms a 5 s window); `_WRITTEN_EXACT` off (check19 routes worse), `_AWAY_WAITS` off (check23: held ≤13 %, head per detile unchanged).

## Repository and sources

### 2026-11-27 Upstream is the merge base; upstream wins conflicts
- git remote `origin` (alienists); strip CR before merging. Whiplash (another team's fork) is
  reference only, never merged; its features tried (wl1, wl2) gave nothing and were deleted.
  Evidence: topics/upstream.md, history/upstream.md. (run wl2)

### 2026-12-06 Rule #1: none of the game dump's files; decompiled code is fine (the user)
- Never in the repository: the files in the game's folder or their bytes as they are (assets, compiled
  shaders, data). Allowed: decompiled and disassembled title code and rewritten title programs
  (core 3's replacement shaders). Tables are Markdown, not `.tsv`; no GDK text (NDA). Core 3's file
  types: `CORE3_*` in policy.rs. Evidence: topics/asset-policy.md. (code policy.rs)

### 2026-12-05 Order of work: the Xbox picture and native frames, then card memory (the user)
- First the big faults against the Xbox picture (the wedge, the water, blurry ground and leaves, the
  soft image) and native frames (P1, P3, P4, P2); frame generation is a supplement. Then card memory
  (p1off: 27.6 of 29.9 GB), later 12 GB cards. Every launch carries a fix, never a census alone.

### 2026-12-02 Documentation layout
- `docs/INDEX.md` first, then one topic; history before trying something (`probes/doccheck.py`):
  ~70 overlapping docs cost every agent its first hour (old docs: `<deps>\archive`).
- No full path in a tracked file (`cargo xtask policy` refuses it), nor a name of the user's folders (the user, 2026-12-27): `CLAUDE.md`.
- Agents write topic and history in their branch; status.md, runs.md, decisions.md are the orchestrator's.
