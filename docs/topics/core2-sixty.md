# Core 2 toward 60 fps: the design

What it takes to run the title at a steady 60 fps on this PC (RTX 5090, Ryzen 7 5800X3D: 8 cores,
16 threads), and the changes to core 2 that could get there. Figures name their run. "Inferred"
marks arithmetic or a reading of the code. The frame model is [core2.md](core2.md) "Frame model";
today's budget is [core2-speed.md](core2-speed.md).

## The goal in numbers

- 60 fps steady means every frame within 16.7 ms, with no hitches (no frame over ~25 ms).
- The title keeps one frame in flight: at present N it waits for frame N-1's token. While the
  chain `C` is longer than the render thread's own part `R`, a frame is `F = (C + R) / 2`.
  Native 60 therefore needs `C + R <= 33` today, or a pipeline in which `F` = the slowest stage
  and every stage stays under 16.7 ms (see "Two frames in flight" below).
- "60 on screen" and "60 simulated" are different goals. Frame generation (`dlssg.rs`, 2x-4x)
  doubles what is shown from a steady base. It does not remove hitches, and it adds latency.
- **Judged in real play (the user, 2026-12-06: "we are aiming for 60 in real world").** That
  means traffic and parked cars on, driving, and sessions of 15-40 min, read from the launcher's
  growth log (`E:\CGBJ\Data\growth-*.log`). The bench (`traffic=0 parked=0`, two spots, ~2 min)
  is for A/B within one run; it does not stand for play.

## Real play (play1206a: the user's 41-min drive, main 7bd3150, the launcher's settings, measured)

- One flight, `RT_QUERY=all`, builder on, frame generation on. Frame 35-45 ms (card idle 33-49 %)
  from 6 to 21 min, then 55-130 ms to the end (8-14 real fps, card idle 12-25 %): the card became
  the limit and stayed so (rb8b's bench p50: 30 ms). With it: `c2_tex_shader_marked` 46 → 5,285,
  detiles and map calls ×2, placed textures ×3.3, card memory 28-29.6 GB of 31.4. Reading
  (inferred): streaming work P3 bounds, unnamed until the growth line splits the card (C2FRAME 4).

## Where a frame goes today (check41: release, beach and Key Lento, world medians)

| Part | ms a frame | Note |
|---|---|---|
| Frame | 33.6 median, 37.4 mean | p99 103.6; 11-17 % of frames over 50 ms |
| `R` (render thread's own part) | 22.1 | slowest subrender 15.9: ours 12.2 (list calls), the title's ~4.6 (`sb_slow_*`) |
| Chain `C` | 47.7 | wait 2.4 mean + pass 9.2 (mean 12.7, up to 39.5) + sends 3.2 + card and finisher 34.4 |
| Card executing | 25.5 (busy 26.2) | the title's lists 24.9, ours ~5 est.; Key Lento route up to 48-56 |
| Card waiting for work | 13.4 | the card sits idle while the CPU syncs |
| Title's CPU spin (`s`) | 12.4 | the CPU sits idle while the card works |
| Process CPU | 202-222 ms a frame | the title's 148-161 in 58 threads, ours 54-60 (41 on the list-recording threads); 5.8-5.9 hardware threads busy (threads line, 166-171 s) |

## The four walls (in order of how hard they bind at 60)

1. **The card: 25.5 ms executing (measured), 36-56 on the Key Lento route.** That is over 16.7 on
   its own, before any overhead. Only ~30 % of it scales with the render size (G2), so the
   fixed part (~18 ms) must be cut, not just the pixels.
2. **The title's own CPU work (G1):** the title's threads use 139-166 ms a frame in steady
   windows, but 35-44 of that is ours (our hooks on its recording threads) and ~12 is the render
   thread's spin on the token. The game's own work is ~95 ms a frame (inferred), about 5.7
   threads at 60 fps: it fits beside a smaller share of ours in normal areas. On the Key Lento
   route it is ~150-260 ms a frame (inferred), 9-15 threads at 60: CPU-bound there.
3. **The serial chain (measured):** the card waits 13.4 ms for our sync while the title spins
   12.4 ms for the card. One frame in flight plus one sync pass per present puts the CPU and the
   card in turns. No tuning inside this structure gets `C + R` to 33.
4. **Unbounded per-frame work (measured):** the pass ranges 6-40 ms and follows the title's write
   and mapping churn, which spikes during streaming. Translation costs ~4.6 µs per indirect
   execution: 3,400 a frame normally (~17 ms), up to 11,100 on routes (~52 ms).

## The design: five changes to core 2

Each keeps core 2's arena, translator and memory map. Each names what must move in a run.

### P1. Two frames in flight, with ordered arena updates (the largest change)

- **The title's token is set when its frame's lists are sent**, not when the card finishes them.
  The render thread then starts frame N+1 while the card runs frame N.
- **The pass no longer writes arena pages the card may be reading.** Today the CPU writes into
  GPU-upload heaps in place ([core2-sync.md](core2-sync.md)). Instead, the pass writes changed
  bytes into a staging ring (three frames deep), and a copy recorded at the head of the next
  frame's first list moves them into the arena. Queue order then gives the card frame N's
  memory for frame N's lists, whatever the CPU writes meanwhile. The title reusing or freeing
  memory early becomes harmless, because the card only ever reads the arena.
- **Tile mapping changes go on the queue in order** (`UpdateTileMappings` is a queue operation),
  and pool pages the title frees are held until our fence passes them (as CRASH3/CRASH7 hold
  theirs).
- **Read-backs** (16 a frame, ~300 KB in check41) land when the card finishes, so the title reads
  them one frame later than now. Each ring (terrain feedback, particle counts, occlusion) must be
  checked for tolerating that (code first, from the title in Ghidra).
- **Effect (inferred):** `F` = the slowest of (`R`, the pass, the card) instead of `(C + R) / 2`.
  With today's stages that is ~26 ms (the card) instead of 33.6, a gain without cutting any work.
- **Counters:** card waiting under 2 ms; `s` under 2 ms; frame median at the card's busy time
  ±2 ms. Page check clean (`STILL DIFFERING` 0) with the builder on.
- **Risk:** a missed ordering is a device loss or stale data. Build it behind a switch, prove it
  on card tests (the staging copy against in-place writes, byte for byte), then one run.

**As built (C2P1, `VICTORY_CORE2_FLIGHTS=2`; default 1 = one flight, unchanged). Unconfirmed.**
First pair (p1off/p1on, 287720e, measured): on the road from Jason's house p1on's frame medians
were 22-38 ms against p1off's 44-117; p1on froze at 192 s on a lock cycle not of P1's ("Stall
report" below, fixed).

- **The token is not set early; the throttle's wait is let through.** Every flush of the direct
  queue signals the presents' fence with the next value (FUN_1450bb280), so an early set of the
  present's value would also tell every mid-frame value reached, ahead of the card and the lands.
  The fences stay as they were (set by the finisher after the card and the lands, `Line::landed`).
  `victory-hle` (`modules/throttle.rs`) points the throttle's one call of the token wait
  (FUN_142474740 at image+0x24747aa, `mov dl, 1; call FUN_144fb0a50`, result unused) at
  `core2::flights::throttle_wait`: present N's throttle (waiting for token N-1) goes on once token
  N-1 is issued and everything sent before token N-2 was issued has landed, or the fence reaches
  it. The presents' tokens are told apart from the flushes' values on the same fence by the
  signal right behind a present (`fifo::push`). At most one frame of the card's work more than one
  flight.
- **Staged writes** ("Staged writes (two flights)" below): every CPU
  write into the arena goes into 4 KiB units with a byte mask; one copy a pass, at the end of the
  pass's page sync, behind every pass before (`fifo::wait_sent`) and ahead of the pass's detiling
  and lists. Not "three frames deep" by count: an epoch's memory is reused once its copy ran.
- **Mapping changes** already go on the same queue in order (C2PACE round 22's joined flush before
  every submission). **Freed pool pages** are held until the epoch they were freed in has been
  copied and the card passed what was sent then (`c2_given_in_flight` stays 0).
- **Read-backs** still land at the card's finish. The title reads a slot 2 or 3 frames after its
  stamp (FUN_14524dab0: `2 * (counter - stamp) >= 6`, or `>= 4`); one frame more of lag may make a
  read come before its land, so the read hook waits for it (100 ms at most). A read still stale
  after it counts in `rb_stale`. C2FRAME's early copies cut that wait: [core2-flights](core2-flights.md).
- **Line** every 5 s "core 2 two frames in flight (C2P1, ...)" (runlog `p1_*`): throttle waits,
  staged units and MB, the close and its wait, pool pages held, read-back waits, late small copies.
- **Known gaps:** the close waits for the submit thread's earlier sends (counted). The compute
  queue is covered by the held pages' marks, not the epoch fence. A memory-value wait reads the
  staged bytes sent, not the open epoch's.
- **Counters for the confirming pair** (same build): both spots finished, no "core 2 stall" line,
  card waiting and `s` < 2 ms, `rb_stale` 0, no loss, throttle "ahead" ~1 a frame (page check: no gate).

### Staged writes (two flights)

C2P1, `core2/stage.rs` (tests `core2::stage::tests`), `VICTORY_CORE2_FLIGHTS=2` (off). With two
frames in flight the card may still run frame N's lists while the CPU writes for N+1, so no CPU
write goes into an arena page in place.

- **Units and epochs.** A write lands in a 4 KiB unit of the open epoch (GPU-upload chunks of 64 MB,
  14,336 units and their records), its bytes marked in a 4,096-bit mask; a later write of a byte
  wins, as in place. Writers: the diff (`diff_lines` into the unit, its changed dwords marked), the
  whole-unit put of uneven views, `Syncer::put`/`put_runs` (exact ranges, watched memory),
  DirectStorage by page number (`written_physical`), the views evened at their mapping
  (`Arena::even_outside`). All go through `stage::put_into`/`with_unit`; with one flight they go
  in place as before.
- **The copy.** At the end of each pass's page sync (`sync::pass_putting`, before the textures):
  wait until the submit thread has sent the passes before (`fifo::wait_sent`), flush the arena's
  kept mapping changes, then one list on the arena's queue: a compute program, a group a unit,
  writes each dword whole where all four bytes were marked, else byte by byte over what the card
  holds then (a card-written dword keeps its other bytes). It writes the pool heaps through buffers
  of ours placed over them with unordered access (the CPU's own has none), one table of 64. Our
  fence takes the epoch's number (also with nothing staged).
- **Pool pages.** A page freed with two flights is held out of the free list until the epoch it was
  freed in has run and the card passed what was sent then (`Arena::free_page`, `release_held`);
  given again later, its zeroing and first bytes go in place (nothing reads it).
- **Reads through the stage.** The base of an uneven view's page with none, the page check
  (`pagecheck::card`), memory-value waits (`queue`: the epochs sent only) and the lander
  (`readback::land_into`, `stage::read_through`) see the arena with the staged bytes not yet
  copied laid over (`stage::overlay`; epochs whose copy has run are in the arena already). With
  one flight a CPU write after the card's went into the arena, where the lander read it; staged,
  the lander would otherwise land the card's older bytes over the title's newer ones.
- **Cost (inferred):** the writes as in place, plus 520 bytes of record and the card's 4 KiB copy a
  unit. p1on staged 1.0-1.4 epochs and 30-73 MB a frame on the road (measured, 164-190 s).

### Stall report

`core2/stall.rs`, `pix.rs` (`stall_watch`), `VICTORY_STALL_WATCH` (on). p1on froze at 192 s on a lock cycle (`TEXTURES` / `PLACED_TEXTURES`, history 2026-12-05 C2P1), not on P1's waits. Lock order: `PLACED_TEXTURES` before `TEXTURES` (comment in `resource.rs` at `TEXTURES`).
- A wait of core 2's own past 1 s (the throttle's token wait, the stage's close) says once who waits for what, and when it ended ("core 2 stall: ..."). The throttle's line adds the sync thread's line (calls not taken, by kind) and the title queues core 2 holds.
- Every such line, "a submission has been on the card this long" (2 s, 8 s; with the queue journal's operations not seen finished, `journal=`, [workflow.md](workflow.md) "Debugging a removed device or a hang") and the stall dump's state carry `jobs=` (`stall::jobs`): the sync thread's step, the passes' calls (`fifo::calls_doing`: submission, signal, wait, release, a present's retile, token or picture), the pictures' watcher (waiting, holding for the beat, signalling it, waiting for the card, the token's landing, setting it), the picture's thread (the arena's mapping send, sending, inside the swap chain's Present), the journal's operation inside its call (`qlog::in_call_text`) and the arena's send of mapping changes in progress. The first 2 stalls of a run also dump every thread ("core 2 (a wait of ours past 1 s): stall", INFO, the evidence under the stall's WARN line, which names it by `dump=`). rb2 11 s and 22 s: 6 calls taken and not done 1 s, nothing on the card; 13-14 s: the direct queue stood 2 s at picture 28's beat wait, the card idle; neither line could say which thread held them (C2WARN round 2).
- rb3 (C2WARN round 3, measured): 18 s, the arena's send of 45,804 changes (a call 753 ms, the driver's CPU); such sends took 20-38 ms before C2FG3's floor (p1on) and 1.2-2.4 s since (p1fixa-rb3), but a card test of the floor alone shows no slowdown: the game's A/B (`VICTORY_CORE2_FLOOR=0`) decides; the pagemaps line now says ranges, the longest send and call (`pm_ranges`, `pm_send_most_ms`, `pm_call_most_ms`). 10-11 s, Present of picture 27 in `NtDxgkSubmitPresentToHwQueue` 1,993 ms (frame latency: pictures 24-26 behind beat 24) while the watcher's `Signal` of beat 24 sat in `NtGdiDdDDISignalSynchronizationObjectFromCpu` 1,971 ms; the 11 s slow submissions are the queue at that beat wait, the card idle. Now a Present waits first (`present::beat_before_present`) until every held picture up to 2 before it has its beat (inferred cause: the kernel held the signal behind the present). Counters on the presents line: Presents that waited, their longest wait, the watcher's longest signal.
- No present for 5 s (no PIX): every thread's place, each minute while it lasts ("core 2: stall state", "core 2: stall", "core 2: stall dump" with its sum; `probes\stallnames.py`).

### P2. Recording off the title's threads

- The title's list calls only append a compact record (target under 0.5 µs a call) to a per-list
  ring. Our worker threads translate closed lists into D3D12 lists in parallel. The ray-tracing
  hooks (2.9 ms in the slowest subrender) move with them.
- **Effect (inferred):** `R` from 22 to ~11 (the title's main ~4 plus its own subrender work
  ~4.6, plus the capture). The translation's CPU stays (~41 ms a frame) but leaves the critical
  path, which only pays once P1 has made room for it.
- **Also cut its total**, because the CPU is the first wall: the ~4.6 µs per indirect execution
  (D3D12 `ExecuteIndirect` ~0.8-0.95 µs is the floor). Cache a translated list when the title
  records the same list again (same pipelines, signatures, root words).
- **Counters:** `R` median ≤ 12; ours on the recording threads ≤ 3 ms; process CPU per frame down
  by what moved.

### P3. Bounded sync and streaming

- The write watch walks only the card-read set's blocks (check41: 178 of the 424 it walks,
  `kc_set_blocks` against `kc_asked_blocks`). Hot pages that did not change for N passes leave
  the diff (core2ch3: 73 % of the hot pages diffed put nothing).
- Streaming work (host texture creation ~240 ms at the freeze, detiles, refits, the title's
  mapping bursts) goes to background threads with a per-frame budget. Nothing streaming-related
  runs inside a present's pass.
- **Counters:** pass p99 under 10 ms; frames over 25 ms under 1 % in circles; no frame over
  50 ms in the beach and Key Lento circles.

### P4. The card's time

- **Render size:** `VICTORY_RENDER` already sets the title's render size (1080p = 2580x1080
  today). DLSS SR exists only in core 1 (`draw.rs` `dlss_upscale`); port its replacement of the
  title's spatial upscale to core 2's list path. Gain: ~4.4 ms at half size per side (G2).
- **Host compute queue (`VICTORY_CORE2_COMPUTE_QUEUE=1`, off):** queue.rs's cross-queue waits
  cover the title's ordering (its remaps run on its own copy queue). One gap, fixed: `rtcores`
  counted builder stages per host queue, so a direct ray-query list behind compute-queue stages
  got no late refresh; one slot now. Gain ~1 ms (core2cq 0.83, core2c3 1.39 ms "both at once").
- **Heaviest programs** (check41): `776d835d` 0.68 ms a frame, `f22a76fc` 0.44, `b58eb3ca` 0.29,
  `36f04a4e` 0.23: wave32 natives, no coherent loads; no translator waste found.
- **Barrier width (`VICTORY_CORE2_TITLE_SCOPES=1`, off):** no narrow title sync fits a texture
  at rest in `COMMON` (copy accesses) or a common-access global, so 741-773 of 874-989 title
  barrier calls a frame waited on `ALL_SHADING` (check41). The switch keeps the title's stage plus
  the scopes of the accesses it misses (`COMPUTE|COPY`). Gain unsure (bench: flush ≈ compute barrier).
- **Read-back list (p1off):** 0.65 ms a frame, from ~200 s 14-20 ms for the same work, card memory
  near budget, title lists flat. `VICTORY_CORE2_BACKS_PRIORITY=1` (off): highest residency priority.
- **Counters:** card executing ≤ 15 ms in circles, ≤ 20 on routes; picture unchanged (shots).

### P5. Frame generation under core 2

- **Built (C2FG, 2026-12-05; unconfirmed until a run):** core 2's recorder catches the G-buffer at
  its target bind (`core2/list.rs` `note_gbuffer`, the same rule as core 1's `set_targets`), so
  `dlssg::note_gbuffer` gets the title's depth and motion vectors, whose host copies core 2 binds.
  The rest was already shared by both cores: Streamline's swap chain (`dlssg::factory`), the tags
  in the present's own list (`host.rs` `present_planes` → `Frame::tag`), which core 2 sends to the
  host queue behind the frame's lists (`core2::present::execute`), and the Reflex markers around the
  present. Under core 2 the tags name the states core 2's lists leave textures in (`dlssg::tag_state`:
  `COMMON`, or `UNORDERED_ACCESS` when resting so). Details: [display.md](display.md) "Frame
  generation". Card tests `core2::tests::framegen`.
- **Device losses** (fgon, fg2) and their fixes (C2FG2 settle, C2FG3 floor) are in
  [display.md](display.md) "The fgon loss" and "The fg2 loss"; play1206a: 41 min, no loss.
- **On by default** where the Streamline SDK is (the launcher, both cores); `VICTORY_DLSSG=0` off.
- **Effect (inferred):** 2x what the native frame rate is, on screen. A steady native 30-35 gives
  60-70 shown. It costs card time (Streamline's copies and the generation, not measured under core 2).
- **Counters (core 2, on against off, same build):** `fg_ratio` 2.0 ± 0.1 (shown fps = 2x native ±5 %)
  with `fg_off` near 0 in play; native fps (`fg_native_fps`, the frame meter) within ~6 % of the off
  run; pictures shown evenly (`pic_change_ms` ≤ 5); `fg_uav` 0; no device loss; shots without a
  smeared HUD or ghosting at edges (the HUD is in the tagged picture: no HUD-less colour, as in core 1).
- **DLSS SR (P4) is not shared:** core 1's `draw.rs` `dlss_upscale` replaces the draw of
  `PS_TAA2_SpatialUpscale*` on the title's recording thread. Core 2 would need the same at its draw
  bind (`dlss::role` on the bound pixel program), the inputs' layouts from the recorder's
  `Layouts` (`current`), the evaluate in the host list with the frame's Streamline token
  (`dlssg::dlss_token`), then the recorder's state set again (`Recorder::after_pass`, as the depth
  planes' pass does). Not ported in C2FG.

## Considered and rejected (with the evidence)

- **The title's GPU memory in CPU-visible VRAM (ReBAR), no sync at all:** the driver maps it above
  2^40 and refuses `VirtualProtect` and write watch (run bar1); CPU reads of write-combined memory
  are uncached and the title reads its own GPU-visible memory.
- **The card reading title RAM in place:** card 28 → 85-215 ms (inplace2); tiles on heaps opened
  from CPU memory remove the device (C2Z).
- **More passes before the present / early sends:** the title gives ~75 % of its card work in its
  last 5 ms before the present (core2ch2, check41 `cs_put_lt5` 18.0 of 24.9). Early sends gave
  nothing (core2ch2). Only P1 overlaps the frames.
- **Moving our work between threads within one frame:** 0 to +3 ms (core 1 lessons table). It
  pays only together with P1's pipeline.

## Gates: measured before building (2026-12-05)

| Gate | Question | How | Decides |
|---|---|---|---|
| G1 | Of the title's CPU a frame, how much is the game's own work? | check41's thread lines | native 60 is CPU-possible in normal areas, not on the Key Lento route |
| G2 | How much of the card's time scales with render size? | run gate2 (`VICTORY_RENDER=performance`) against check41 | ~30 %: the fixed part decides P4 |
| G3 | Does each read-back ring tolerate one frame of extra latency? | the title's code (core2-readback.md) | yes, with at most one frame of card lag |
| G4 | Does core 1 show the wedge, the black patch and the sticks at the same spots? | run gate4c1 (core 1, `VICTORY_CARD_CENSUS=1`) | whether the picture faults are core 2's mirroring (fix before P1) or shared |

- **G1 (check41 threads lines, 151-171 s; arithmetic inferred):** the process 178-235 ms a frame;
  the title's threads 139-166, of it ours on its six recording threads 35-44 (`ours on them`);
  others 0 except while pipelines build (the "D3D Background Thread"s 70.5 at 156 s). The render
  thread's 18.5-19.5 includes its token spin (`s` 12.4). The game's own work ≈ 148 − 41 − 12 ≈ 95
  ms. In the Key Lento route windows (124-145 s, frames 61-105 ms) the title's threads 235-365 a
  frame, ours on them 59-106. The sampler prints no split by function, so spin inside the job
  workers is not separated.
- **G2 (gate2 against check41, measured):** 1720x720 against 2580x1080 (44 % of the pixels): the
  card busy 21.8 against 26.2 ms, the title's lists 20.8 against 24.9; calls of ≥ 100 µs 5.1
  against 7.5 ms; `f22a76fc` 581 against 2,040 µs a call (size-bound), `776d835d` 1,138 against
  1,300 (not). Circle frame medians 29.0 / 29.9 against 32.1 / 32.5 (two runs, drift possible).
  So ~4.4 of the card's ~25 ms scales with the pixels. The fixed ~18 ms: dispatches 5.0 ms in
  1,286 calls, `xdispatch` 7.3 in 705, `xmesh` 2.4, our ray tracing 2.4, all on one queue (the
  host compute queue is off).
- **G3 (the title's code, already in [core2-readback.md](core2-readback.md)):** the read-back
  rings' CPU side reads a slot only once its stamp is 2-3 frames old (FUN_14524dab0); query
  results are `Map`ped 3-4 frames later: one frame of card lag at most; `rb_stale` must stay 0.
  The compacted BVH sizes (FUN_140fe4e50; reader not found) are counted in P1's line, not handled.
- **G4 (runs gate4c1b/gate4c1c, core 1 with its own warmed cache, against check41; shots
  measured, reading inferred):** core 1 draws visibly more than core 2 at the same spots, with
  similar call counts (Key Lento circle census: 6,725 calls against 6,918). The water shows the
  seabed in core 1 (turquoise shallows, seagrass, depth that follows the bottom) and flat blue
  water in core 2, with dark blobs trailing beside the islands. Ground and sand show texture
  detail in core 1 and look smooth in core 2. Core 1 gains detail the longer an object stays in
  view (the user, watching). Core 1 has faults of its own (white sea in a beach route shot).
  So the picture faults are core 2's, not the title's: **fix them before P1**.

## What to expect (inferred from the table above)

| After | Circles | Key Lento route | Shown with P5 2x |
|---|---|---|---|
| Today | 33.6 ms (30 fps) | 80-110 ms | 60 in circles, hitchy |
| P1 | ~26 ms (38 fps), bound by the card | ~50 | ~76 |
| P1 + P3 + P4 | ~16-20 ms (50-60 fps) if G1 and G2 allow | ~25-30 | 100+ / 60-80 |
| + P2 | the CPU limit G1 measures | | |

Native 60 everywhere depends on G1 (the title's own CPU) and G2 (the card's size scaling). A steady
60 on screen (native 30+ with P5) needs P1, P3 and P5 at least.

## How to work this plan

- One piece at a time, in order: the gates, then P5 and P4's render size (small, visible), then
  P1, then P3, then P2, then P4's programs. At most two agents. Since play1206a, P3 and the
  card's time in play come before more bench gains; every piece is confirmed in a play session.
- Every piece ships with a fix, not only a measurement, and names its counter. A piece that misses
  its counter in two runs is stopped and re-planned with the user, not measured further.
- Measurement switches stay off in judging runs (they cost ~4 ms a frame).
