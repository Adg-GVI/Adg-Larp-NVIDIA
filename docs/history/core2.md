# History: core 2 (overview, arena, frame, title threads)

Newest first. One entry per item. Grep before trying something.

## 2026-12-29 A decision of core 2 moved here from decisions.md

**2026-12-02 Late work on; the card-read set and mid-frame passes not defaults (C2K)**

- Late work (`VICTORY_CORE2_LATE`): the present's pass 42.3 -> 26.6 ms (benchmark); core2late page
  check clean. The read set (`VICTORY_CORE2_READ_SET=1`, `VICTORY_CORE2_MID_PASS=50`) gave 23.3 fps
  (core2rs) but drops to 10-16 fps and page-check differences: off until the translator reports
  shaders that address memory themselves and root views past 64 KiB. Evidence:
  topics/core2-sync.md "Late work, the card-read set, mid-frame passes". (run core2late, core2rs)

## 2026-12-27 From the status (core 2 removed): the card-read set, recorder pipelines
- **The card-read set with RT on**: applied, misses 0 (core2mm3, page check). But core2mm3 ran
  before the walks traced: whether the set holds with them tracing is unchecked.
- **Recorder pipelines** (C2RS f44c146): 256 a recorder found by index; core2sp2 still replaces
  ~1,928 a frame (all taken) against 2,506 found.

## 2026-12-27 Decision retired (core 2 removed): Ray-tracing addresses given in the last 64 frames are not given again: `VICTORY_CORE2_RT_RECENT` on (C2V5)
- An address a program of the same kind gave within 64 frames, the read set forgetting nothing
  since, is not given again; `0` turns it off.
- Its counter (the three ray-tracing parts under 1 ms a frame) is not met: core2sp2 names 0.24 +
  gives 2.69 + check 0.02 on dispatches. Its soundness with the walks tracing is not checked by a
  page-check run. Evidence: history/core2.md "C2V5: ray tracing's list-call part split and cached".

## 2026-12-27 Decision retired (core 2 removed): `VICTORY_CORE2_CACHED_EXACT` stays off
- The title's lock-free free lists (+0x4fb05b8, +0x5244e6d) write cached garlic and never write it
  back, so covers there miss writes. Evidence: history/core2-sync.md 2026-12-02 C2Y. (run core2xchk)

## 2026-12-11 Decision retired (core 2 removed): Core 2 runs trace on the RT cores (`-RtQuery all` is Run-Core2's default)
- The game's own default (`VICTORY_RT_QUERY=all` with the builder) now also holds for the run
  scripts. core2rqr1 (release) against core2sr2 (walks): card busy 40.6 against 51.0, the
  ray-query programs 17.1 against 30.8 ms, frame 46.9 against 57.65; agreement 99.49-99.96 %
  (core2rq18). `-RtQuery 0` gives the walks. (runs core2rq18, core2rqr1)

## 2026-12-11 Decision retired (core 2 removed): The pass's fixed-cost cuts stay off (C2CH round 4)
- core2ch5 by turns: frame 60.2 off against 60.6 on, though head recording halved and textures fell
  ~1 ms: the card sets the frame, not the pass. `VICTORY_CORE2_TEX_PARTIAL` fails its own check
  (27,239 units differing, must be 0): not to be turned on. Evidence: docs/runs.md. (run core2ch5)

## 2026-12-06 Core 2's queue and pass defaults (moved from decisions.md when core 2 paused)
- In force for `VICTORY_CORE=2`. Passes before the present off (core2ch4: ~0.3 a frame, each 17 ms,
  the present's pass waited behind it); `VICTORY_CORE2_LAND_THREADS` 4 (core2ch3: 8 no better);
  `VICTORY_CORE2_TOKEN_FIRST` on. Early sends and indirect joins off (core2ch2: ~80 % of the card's
  work comes < 5 ms before the present; 0 of ~7,000 executions joinable).
- `VICTORY_CORE2_REACH_POOL` on: the title's garlic pool blocks bound RT addresses and root views
  (core2mm3 misses 0; core2sp1 20.1 fps against core2rt3's 15.3).
- `VICTORY_CORE2_COMPUTE_QUEUE` off unless `1` (core2c3: a card over Jason's head with it on; but
  core2rt3 broke it off too, so not the cause); on again only once a cross-queue detector names a
  hazard. Topics: core2-chain.md, core2-read-set.md, core2-recording.md "The host compute queue".

## 2026-12-06 Core 2 paused: core 3 (larp) is the base (the user)
- Superseded decision (2026-12-01 "Core 2 replaces core 1's per-draw model"): the arena, page sync
  at visibility points, inline recording; why: core 1's ~645 ms of CPU a frame (run cp1).
- Where it stopped: rb9 clean of warnings but the HUD lost; bench p50 ~30 ms (rb8a/b); play1206a
  41 min, frames doubled after minute 21. Agents C2PIPE (3329ac6), C2FRAME (440621f), C2PIC
  (0fd46a5) paused with WIP committed on their branches, none merged.
- larp on the same PC (larpplay3): 17 min, no loss, the user's verdict "3x smoother", picture
  "1:1 on xbox". Topics core2*.md stay as the record and the source of lessons (topics/core3.md).

## 2026-12-05 C2FRAME round 3: the subrenders' read-back waits split; split after the stamping list (unconfirmed)
- rb8a/rb8b (early copies on/off): no frame gain (p50 30.72 / 30.23), card waiting 9.73 / 9.95.
  Frame = `R`; the slowest subrender's rest 10.75 / 9.3; the sampler puts subrender time in a wait
  under the callers of the title's read FUN_14524dab0.
- Added: each `readbufs::wait_fresh` wait on its thread's count (thread lines, bursts, hitches;
  runlog `sb_slow_rb`, `hz_sr_rb`).
- Candidate `VICTORY_CORE2_EARLY_SPLIT` (off; `turns`): a host submission ends after a list with
  early copies, so they land when it has run, not behind the title's whole submission. No run yet.

## 2026-12-05 C2FRAME round 2: the read-back ring's room (unconfirmed)
- rb7a (early copies on) against rb7b (off): p50 33.56 / 30.17, 232 / 37 frames over 100 ms. In
  rb7a's slow windows: no room 47 a frame, presents' copies 0, landed 0, STALE 16 (each read 100 ms).
- Cause: the ring freed room only from its oldest span on; an early copy's span is held until the
  title resets its list, so one held the whole 32 MiB.
- Fix: spans go into any free room; a read waits only for a copy of its stamp on its way (else
  stale at once, `rb_no_copy`); the line names the ring's use. Unit tests updated; no run yet.

## 2026-12-05 C2FRAME: early read-back copies with two flights (unconfirmed)
- rb5 (two flights): frame = `R` 30.8, card waiting for work 8.49; read-back reads waited 60.9 ms a frame
  (5.2 reads), the slowest subrender's rest 10.1 against 4.3 with one flight.
- Title: the read FUN_14524dab0 never waits (2 render frames after the stamp; the console's throttle has the
  slot written by then); the terrain and particle readers stamp and read on their recording thread.
- Built: the stamping context's list (+0x127c8) copies the slot at its close; landed once that list ran, fresh
  only on rings whose early copies matched 8 present copies with new bytes; one mismatch distrusts the ring.
  Read-backs land first in the finisher; waiting reads wake at the land. Card tests pass (read_backs 7/7,
  readbufs, stage, flights); no run yet: counters in [core2-flights](../topics/core2-flights.md) "Unconfirmed".

## 2026-12-05 C2WARN round 4: the floor's pages in order along each run of tiles
- rb4a (floor on) / rb4b (`VICTORY_CORE2_FLOOR=0`), same build: pm_utm_ms median 426 / 51, max
  1,533 / 176; pm_send_most_ms 38.7 / 2.75; pm_tiles_a_range ~1.4 both: the floor is the cost.
- Card test, alone, medians of 3, ms (8,192 consecutive maps / 4,096 scattered / let-go, after
  16,384 tiles in islands): no floor 5.3/19.3/8.5; every tile on one page 91/39/56; tile t on
  floor page t % 1,024 6.2/11.9/8.0 (t % 32 earlier: let-go 17-19). Inferred: the driver keeps one
  entry per run of the floor it maps, and changes over it pay for their number.
- Built: `VICTORY_CORE2_FLOOR_PAGES` (default 1,024 = 64 MiB; 1 = as before). Every tile still
  mapped from the start, never NULL. Unconfirmed until a run.

## 2026-12-05 C2WARN round 3: mapping sends measured; a Present waits for its beat
- Measured: the loading sends (102,736 and 45,401 one-page maps) took 20-38 ms in check30-p1on and
  1.2-2.4 s in p1fixa-rb3, the same tiles; the one arena change between is C2FG3's floor. rb3 18 s:
  a send of 45,804 changes, a call 753 ms, the sync thread in nvwgf2umx.
- Tried (card test, not kept): the floor alone is not slow: 8,192 one-page maps, 4,096 scattered
  and their let-go cost 63/35/47 ms with every tile on the floor, 6/121/13 without; the floor only
  at each 2 MiB region's first tile let go in 401 ms. So no floor change without the game's A/B.
- rb3 10 s dump: Present 27 in `NtDxgkSubmitPresentToHwQueue`, the watcher's beat Signal 24 in
  `NtGdiDdDDISignalSynchronizationObjectFromCpu`, both ~2 s; 11 s slow submissions = the queue at
  beat 24. Built: a Present waits until held pictures up to 2 before it have their beat (cause
  inferred); counters pm_ranges/pm_send_most_ms/pm_call_most_ms, beat waits; dumps at INFO.

## 2026-12-05 C2WARN round 2: stalls name what core 2's threads do; flush waits for a send
- rb2 11 s and 22 s: the throttle waited 1 s with 6 calls taken and not done, 6 not taken, nothing
  on the card. 13-14 s: the direct queue stood 2 s at picture 28's beat wait, the card idle
  (0.1 ms executing). The 23 s pagemaps line measured 20 UpdateTileMappings calls taking 2331 ms;
  that they held the threads is inferred, not shown.
- Built: `jobs=` in every stall line (sync thread, passes' calls, watcher, picture thread, the
  journal's operation in its call, the arena's send), dumps of every thread at the first 2
  stalls, the swap chain's Present kept in the journal. A flush now waits for another thread's
  send in progress (a race: a submission could go between that send's calls). Unconfirmed.

## 2026-12-05 C2WARN: slow submissions and the throttle's stall say what the queues held
- rb1b at 11-12 s: submissions 42-46 sat 2 s on the card. The GPU timer measured 0.1 ms of
  core 2's lists, and no detile ran. Pipeline-library loads were heavy (545 to 1480). The cause is
  unknown.
- rb1b at 19 s: the throttle waited 2.1 s for token 880, which was put but not issued, with
  everything sent landed. The cause is unknown.
- Now the slow-submission line carries the queue journal's operations not seen finished
  (`journal=`). The throttle's stall line carries the sync thread's line and the title queues
  core 2 holds. This is measurement, no fix.

## 2026-12-05 C2PACE rounds 29-30: the present's read-backs one by one again; `s` with two flights
- p1fixa/p1fixb (bb0e8c3, measured): "read-backs retiled" 23.35 / 23.31 ms a pass on the submit thread (check41 0.41),
  sends 26 ms a chain (3.2), finisher busy 18 ms a frame (3.3), backs made 0: C2P4 (6e94230) had turned
  `VICTORY_CORE2_BACK_COPY` off by default without a word. On again (`=0` for the A/B).
- With two flights the frame split's `s` came from the token's set, but the throttle lets the wait through at issue
  (4.9-5.6 ms a frame waited): `s` now ends at the let-through. The page sync (18-22 ms) is on the throttle's path only
  through token N-1's issue, behind the 23 ms retile (inferred).
- Round 29: the bookkeeping after the diffs timed by call (`hz_post_*`); not yet run.

## 2026-12-05 C2P4: the card's time (compute queue, programs, barrier scopes, read-back residency)
- Compute queue: no ordering gap in queue.rs; `rtcores` counted builder stages per host queue (a direct ray-query
  list behind compute-queue stages missed its late refresh), now one slot. Queue stays off until a run.
- Heaviest programs (check41): wave32 natives, no coherent loads, no twin halves; no translator waste found.
- `VICTORY_CORE2_TITLE_SCOPES=1`: title barrier syncs keep the title's stage plus the host accesses' own scopes
  instead of `ALL_SHADING|COPY` (741-773 of 874-989 calls a frame wide in check41). Counter in the barriers line.
- p1off (measured): its extra card time is our present read-back list, 0.65 -> 14-20 ms from ~200 s for the same
  textures and bytes; title lists flat. Inferred: buffer demoted near the memory budget.
  `VICTORY_CORE2_BACKS_PRIORITY=1` sets the highest residency priority; "kept resident first" in the finisher line.

## 2026-12-05 C2P1: run p1on's freeze was a lock cycle (growth log against a placed texture), not P1's
- p1on (287720e, two flights): game clock 0 from 192 s, the watchdog's Breakpad at 12:49:15. Its minidump: a title
  worker (`create_placed_srv` → `texture_at`, holding `PLACED_TEXTURES`) waiting for `TEXTURES` in
  `hand_out_resource`; "victory growth log" in `growth_census` holding `TEXTURES` (array temporary) waiting for
  `PLACED_TEXTURES`. The growth line due at ~192 s (every ~30 s, last at 161 s) never came. Core 2's threads idle.
- Latent since 6c11ee6 (2026-12-01), any core. Fixed: one table at a time; lock order documented at `TEXTURES`;
  test `the_growth_census_never_holds_the_textures_while_it_waits_for_the_placed_ones`.
- Added: core 2's stall report (waits of ours over 1 s; a thread dump after 5 s without a present, PIX or not).
- Road from Jason's house: p1on 22-38 ms frame medians against p1off's 44-117 (measured, runlog series).

## 2026-12-05 C2FG3: run fg2's loss (0x887A0005, no fault): the queue held only tile mappings
- fg2 (01d70bc): removed at 610 s, DRED 0, no Xid/TDR. Journal: the direct queue held only #330748-55, eight arena
  `UpdateTileMappings`, the last returned 0.66 ms before the device went; the next lists came after it. 28.8 of 29.8 GB.
- Not frame generation: benchab1/2/4 lost the device the same way without Streamline loaded. Streamline never removes
  the device (source). Views pool: overwrites are of quiet slots, or a same-texture remake (race, would fault).
- Inferred: a queued GPU-VA update failing in the video memory manager (page tables), per the D3D11.2 tile rule.
- Built: the arena's floor (`VICTORY_CORE2_FLOOR`, on): page tables laid at the start, unmapped tiles on a zeroed
  page, never NULL; growth `c2_floor`, `c2_regions_first`; the journal's follower names what each queue held when
  the device went. Card tests pass (arena, qlog, sync, textures, readback, maps, framegen); page tables do not
  show in `QueryVideoMemoryInfo` (+0.00 MB). No run yet; `cargo test -p xtask` (README switches) not run.

## 2026-12-05 C2FG2: run fgon's device loss after the switch on
- fgon (57f0094): switched on at 63 s (world start, presents 100-200 ms apart), removed at 67 s. nvlddmkm Xid 13
  "Illegal Instruction Encoding" on 11 SMs at one PC (all earlier core 2 losses here: MMU faults). Journal: the queue
  stopped at #10870, core 2's frame-2226 title list, after the generation of 2225 (default queue mode waits for it).
- Streamline (source read): depth and motion vectors are cloned in our list, no reference kept; the generation reads
  only its clones. No tagged core 2 object can go away under it. Cause of the invalid code not settled.
- Built: first switch on after 2 s of steady presents and no pipeline being made (`VICTORY_DLSSG_SETTLE`); the
  present's list holds the tagged textures; held presents re-tag only current G-buffer textures; measurement lines
  (tagged host copies, journal picture entry, removal report). Unit test `frame_generation_waits_for_steady_frames_once`.

## 2026-12-05 C2P1: two frames in flight behind `VICTORY_CORE2_FLIGHTS=2` (unconfirmed)
- Read in the title: every direct-queue flush signals the presents' fence (FUN_1450bb280), so an early
  token set would tell mid-frame values early. Built instead: the throttle's own wait call (image+0x24747aa)
  goes through core 2 and runs one frame ahead at most; the fences stay as they were.
- CPU writes into the arena go through a staging ring (4 KiB units, byte masks) copied on the queue at the
  end of each pass's page sync; freed pool pages held until that copy and the card passed; read-back reads
  wait for their land (the title reads 2-3 frames after the stamp, FUN_14524dab0).
- Card tests: staged copies against in-place writes byte for byte with the queue held; held pages. No run yet:
  counters in [core2-sixty](../topics/core2-sixty.md) "P1. Two frames in flight".

## 2026-12-05 C2FG: frame generation under core 2 (P5)
- Code: core 2 never called `dlssg::note_gbuffer`, so frame generation had no inputs (launcher had it off under
  core 2). The present path (Streamline's swap chain, tags in the present's list, Reflex markers) was shared already.
- Built: the G-buffer catch at core 2's target bind (`core2/list.rs` `note_gbuffer`); tags name core 2's resting
  states (`dlssg::tag_state`); line "frame generation every 5 s" (runlog `fg_*`); launcher on under core 2 too.
- Card tests `core2::tests::framegen`: the bind names the host copies, states COMMON / UAV as resting; through the
  line the present's copies read the frame's last list's values. Unconfirmed until a run (counters in
  docs/topics/core2-sixty.md "P5").

## 2026-12-05 C2PACE round 28: the hitches' diffs opened; the pass's whole on the parts' clock
- check40: steady hitches' diffs 15-40 ms against 2.7-5.3 over the same pages (111 s: 40.1 for 5,004 against 3.4 for
  4,933); the sync thread's lock waits 0-1.4. check40's window lines give the diff threads' busy and copy time per
  window only, so whether the threads stall in copies, wait, or are off their processors is not in the run: no cut.
- New per pass (`hz_d_*`): wall after the guards and the bookkeeping after; the diffing threads' summed time, their CPU
  time (`QueryThreadCycleTime`), copying, copies over 50 µs, faulted copies, shard lock waits; mapping calls ended.
- `hz_bad` 1-6 in check40's loading windows was "passes whose parts do not fit": the whole on the TSC against `Instant`
  parts. The whole is now `Instant`. Unconfirmed until a run.

## 2026-12-05 C2PACE round 27: the hitches' pass measured by part; lock waits counted
- check38 (hz line, `hz_bad` 0): steady circle hitches wait for chains whose pass is 25-42 ms against 8-16 for all
  frames; the card is the same; mapping calls in those frames 4-24 ms against 1-7, core 2's part 3.8-19.3.
- check38's pass parts are window means only, so no part of the pass was named and nothing was cut.
- New: each token keeps the parts of the pass that took it (page sync: write watch / GetWriteWatch, guards /
  VirtualProtect, diffs, exact, rest; textures; rest; pages, faults) and the sync thread's lock waits by kind
  (`sync::lock_as`: guards' map, workers' pool, other); all threads' waits per frame. runlog `hz_p_*`, `hz_wait_*`.
  Unconfirmed until a run.

## 2026-12-05 C2PACE round 26: frames over 50 ms measured by cause; resident making off
- check36: freeze frame 1,509.6 ms (check33 1,481.1); 514 host textures made in 236.6 ms, views 267.2 (253.7): making
  them resident paid the paging itself. `VICTORY_CORE2_RESIDENT_MADE` now off (`1` on); the freeze is parked.
- check36 world: 94-148 frames over 50 ms a segment, alternating long/short (frame ≈ (C + R) / 2, C ~46-49, R ~27-29).
  Its lines give means per window, not per frame, so no hitch was named: no cut this round.
- New line "core 2 frames over 50 ms by cause" (runlog `hz_*`): per hitch against all frames, R + s, the chain waited
  for and its parts, R's waits by whom, the slowest subrender's burst, mapping calls / outside evening / guard faults
  in the frame. Unconfirmed until a run.

## 2026-12-05 C2PACE round 25: host textures made resident; the freeze tail's rest is the title's; lazy evening not safe
- check33: START GAME frame 1,481 ms, 849 after the last call: core 2 making views 254; the rest is FUN_142473e20's
  pairwise page-list compare (~11 % of the thread's samples) and the views' list walks. 1,777 ms at 12 s: first presents.
- Per new host texture `MakeResident` ~226 µs + mapping wait ~100 µs. Now made resident (`VICTORY_CORE2_RESIDENT_MADE`, on),
  the wait kept (twins too); `mf_made`, `mf_resident_ms`, `mf_mapped_ms`. Unconfirmed until a run.
- `VICTORY_CORE2_ALIAS_EVEN=units` (each 4 KiB put whole at its first diff) lands off: core2geo3's watch saw card writes
  after evening, which it would overwrite. A call's new views are guarded together (one lock, one `VirtualProtect` each).
- `a_finished_kernel_write_is_guarded_again_at_the_next_pass` failed in filtered runs: a settle set back below the
  clock's start (`now_ms`, from its first call) stopped at 0; pages now keep their settle time.

## 2026-12-05 C2PACE round 24: new views guarded and views going in fewer steps; the long frame's tail counted
- check31: START GAME frame 1,498 ms; its mapping thread 699.7 ms in 45,401 calls (core 2 410.6: guards 271.7,
  arena 102.1; host views 287.2), 5.2 between, ~776 after the last, unnamed. World Scatter: guards 130-390 ms, taken
  120-370 a 5 s window. `mp_bad` 1 at 12 s: a call's parts counted before its whole.
- Now: `guards::mapped` finds regions by `meeting` (was a walk over every region below) and tries one `VirtualProtect`
  first; `Syncer::aliases_going` takes a call's views under one lock and one walk of the faulted pages; parts go in
  with the whole (`mp_bad`); arena parts `arena_physical`/`arena_tiles`; `mf_after_ms` and ours to the frame's end
  (`mf_faults`, `mf_views_ms`, `mf_spots_ms`, `mf_lists_ms`, `mf_waits_ms`). Unconfirmed until a run.

## 2026-12-05 C2PACE round 23: the mapping calls' parts and the longest frame measured
- check30 (round 22 joined): START GAME frame 1,541 ms (6,898); one-page calls 725 ms (core 2 418, host
  views 307), Scatter 549, `UpdateTileMappings` 20 calls 20 ms. In the world Scatter core 2 317-1,283
  ms per 5 s at 65-110 µs a page, of it `UpdateTileMappings` 38-70: the rest unnamed, so no fix yet.
- New: "core 2 mapping parts" (fresh lookup, views going: taken/diffed/snapshots, memory map, arena:
  lock/first bytes/zeroed/kept, guards, views outside: evened/guarded, rest; checks parts within
  wholes) and the longest frame's mapping calls by thread (span, in calls, between); "core 2 the
  longest frame laid out" (waits by thread, kind, site, waker). runlog `mp_*`, `mf_*`, `lf_*`.

## 2026-12-05 C2PACE round 22: the arena's tile mappings joined across the title's calls
- check29 (round 21's line): after START GAME 45,401 one-page `XMemMapPhysicalPages` took 6,028 ms;
  core 2's part 4,942, of it the arena's `UpdateTileMappings` 45,415 calls, 3,750 ms; host views 1,086.
- Now (`VICTORY_CORE2_JOIN_MAPS`, on in the game, off in tests unless asked): the arena keeps the
  GPU map's changes and sends them at `arena::flush`, called before each core 2 submission (title
  lists on both queues, the picture, detiling, the lander), one call per (buffer, heap); at 65,536
  kept it sends without waiting. Card test one_page_mappings_are_joined_until_the_flush.
- Host views not joined: the title's CPU touches each mapping as the call returns.
- To see in a run: the long frame 6,898 → < 1,000 ms; `pm_utm_calls` ~1/100; `pm_core2_ms` a few
  hundred; `pm_kept`/`pm_flushes` > 1. Unconfirmed until a run.

## 2026-12-05 C2PACE round 21: the loading screens' long frame placed
- check23-27: the 10-45 s windows run at 64-130 fps by presents except one frame of 6.67-7.11 s
  right after START GAME. In it the render thread sleeps at the title's render hand-off while
  FUN_142473850 maps its pools a 64 KiB page a call (`XMemMapPhysicalPages(at, 1, page)`); that
  thread is sampled in `NtGdiDdDDIUpdateGpuVirtualAddress` 20-39 % and its queue's sync-object
  submissions 13-19 % (the arena's `UpdateTileMappings`, one call a page). Not yet counted, so no fix.
- New: "core 2 the title's page mappings" line (calls, pages, ms, host views, core 2's part, the
  arena's UpdateTileMappings calls and ms; runlog `pm_*`) and frames over 33.3 ms on the frame split
  (`over33`). Next: if `pm_utm_ms` holds most of the 6.7 s, batch the arena's tile updates.

## 2026-12-05 C2PACE round 20: stage 1's programs kept compiled across runs
- No earlier caching of stage 1's programs was recorded; core 1 makes them by the same code.
- Stage 1's eight FXC programs are kept in `rt-programs` beside the shader cache (key: BLAKE3 of
  text, entry, target, flags; entry: hash + DXBC, tag and size checked; broken or missing ones
  compile and are rewritten by rename; a kept one the driver refuses compiles again). Card test
  the_passes_programs_are_kept_across_runs. The "are made" line says kept/compiled per program.
- check25: loading ended ~42 s (trainer in play), stage 1 started at 55 s (the first hook) and
  was made at 104 s, so the compile overlapped the beach travel and route, not the loading screens.
- To see in a run after the first: "are made" ms < 5,000 with kept=8. Not yet seen in a run.

## 2026-12-05 C2PACE round 19: the route's card backlog is the title's own calls
- check25 by bench segment: the Key Lento route's detail title lists 36.4 ms against its circle's
  23.8: xmesh +6.4 (6,153 calls against 2,663), xdispatch +4.9 (1,096 / 616, ~11 µs a call both),
  stage 1 +1.6 (builds 52 / 33, refits 654 / 478); the beach route equals its circle. The title's
  draws a frame (bench) 11,402 / 6,121: more of its calls, not slower ones; no pipelines built.
- The split check failed in a window of 55 frames (275 lists more read than given, room 267); it
  now takes the change of lists in flight out (`flight_*`). New: "core 2 card pipelines", `runlog
  card-phases`. Stage 1's programs took 48.5 s (check25), 50 s (check23) to make, all ray queries
  walked meanwhile; card test: FXC's `walk` compile 15.1 of 19.1 s. Per-program times now logged.

## 2026-12-05 C2PACE round 18: AWAY_WAITS judged off; the card's part taken apart
- check23 (AWAY_WAITS turns of 11 s): it held 25-161 a point of 568-1,298 detiles (3-13 %); the
  head cost 8.7-11.2 µs a detile on, 8.3-10.2 off, so it can save at most ~1.6 ms a point. The
  40 ms route gaps between turns follow place (check19's same positions flip the same way): off.
- check23 routes: the card part 40-60 ms a chain (circles ~21), the largest part that grows with
  movement, not named. The frame split now takes it apart (runlog `cp_*`): held in the title
  queues' holds, the card running or idle (stamps on our clock by `GetClockCalibration`), the
  finisher in its look before or waking. Unconfirmed until a run.

## 2026-12-05 C2GEO round 15: who writes the cable streams
- check21: index buffers, stream headers and vertices of every measured cable draw read only
  through the card (512 of 512), matrices from title memory; no odd draw at 1-in-48 sampling.
- Inferred: a GPU pass or a copy writes the cable geometry; check18's odd x/y bytes were the
  card's. Now each new stream's first draw and odd streams' draws are measured besides the
  sampling, and odd draws (and eight good streams) are told with their writers: our unordered
  access buffer view (C2TEX's registry), copy (with its source's title bytes), compute root view.

## 2026-12-05 C2GEO round 14: cable vertices with x and y no floats
- check18: every sampled cable draw decoded (a part read only through the card in each); 22 odd
  draws, two streams of `MSNC_VS_Cable_da99eb95`: vertex 2 (-2.49e29, 8.81e31, -1.09) and vertex 1
  (NaN, 0, -4.89), z among the cable's heights. The census addresses as the program does (dumpbin:
  its own stream descriptor, 0xffffffff records, no clamp); which bytes are title memory's is not
  known. Odd draws now told once a stream with the parts read through the card, field words, the
  vertex's page and raw bytes (title, card), neighbours; card span read once; 512 draws a window.

## 2026-12-05 C2PACE round 17: WRITTEN_EXACT off; away textures wait
- check19 (WRITTEN_EXACT turns): marks followed the turn's way (bytes ~45 % fewer than tiles), but
  on turns fell on heavier places and routes judged worse on: off. `we_outside` 1.5-2.5 came from
  the census's two looks at the registry; now one look, and any such texture is named.
- The heads' textures on routes: shown 370-760 + away 210-610 a point; again within 1 s 260-530,
  at least 158-231 of them shown at t=80-85 and 150: no settle lever (it would hold shown ones).
- Built: `VICTORY_CORE2_AWAY_WAITS` (off): away textures with idle host slots wait dirty until a
  slot shows or uses them; census `aw_*`, `dt_again_shown`. Unconfirmed until a run.

## 2026-12-05 C2GEO round 13: the cable census decoded nothing
- check16: every window 4096 cable draws measured, all "index buffer not decoded", one class for
  every refusal. The index buffer was asked for whole (its record's size, up to 1 MiB) in one
  readable range. Inferred, not measured: that range ran past what was mapped or readable.
- Now: header, the counted meshlets' descriptors and the list bytes they reach, as the program
  reads them; card's copy where title memory refuses; refusals by reason (told with the record's
  words); meshlets past 8192 cut, not refused; draws sampled over the window. Unconfirmed until a run.

## 2026-12-05 C2PACE round 16: the moving chain, and written tiles marked by their bytes
- check16 routes: `C` 120-180 = wait 9-24 + pass 36-50 + sends 8-16 + card 42-68 + fin 5-9 +
  held 9-35; circles 43-61. The pass's growth is the textures (13-24 against 1.4-2 ms): ~1,000
  textures a point marked by 1,250-1,820 tiles written, each detiled whole (14,000 a second).
- Code: a write marks every texture over its 64 KiB tile; written tiles also went to the refit.
- Built: `VICTORY_CORE2_WRITTEN_EXACT` (off; the bytes written mark, written tiles kept from the
  refit) and its census in both turns (`we_*`, `rf_*`, `dt_*`: detiled by slot, again within
  1 s). Unconfirmed until a run.

## 2026-12-05 C2PACE round 15: HEAP_HOLDS's cost was its walk's memory questions
- check15 (HEAP_HOLDS turns): set applied 100 %, whole_by_rt 0, but frame 46.7 → 138.7 ms; the
  dispatches' recording 6.6 → 124.3 ms a frame, all "ray-tracing gives"; write watch 2.5 → 22.4.
- Inferred: the walk asked `VirtualQuery` at each guard-split region (~10 ms an ask) and held the
  address space's lock. Now the window's committed allocation is read with no question and found
  blocks are used again while their tag holds. Census: the query's ms, walks, words, questions.
- Off by default; the lever saved only 0.1-0.4 whole passes a frame there; diffs did not shrink.

## 2026-12-05 C2GEO round 12: the cables' vertices (measurement)
- check15 (STRETCH off): a dark bar of one width from a roof to the screen's top in the Key Lento
  aerial; HUD minimap shown for the first time (land and water shapes, no roads seen).
- Code: `MSNC_VS_Cable` (dumpbin) widens a cable to a least pixel width at any depth, so one far
  vertex draws such a bar. Its positions are plain floats indexed through meshlets, not the
  family's header box.
- Built: `VICTORY_CORE2_CABLES` (line "core 2 cable census", runlog `cb_*`, odd draws told).
  Unconfirmed until a run.

## 2026-12-05 C2PACE round 14: core 2's window found robustly, its absence loud
- check14: "no room for the window" at 0 s (all 4 GiB starts of 28-72 GiB refused); the run drew
  next to nothing (5,800-8,600 draws dropped a frame), black, and looked fast.
- The window is now reserved at the loader's first step; else found whole in 4-128 GiB, then up
  to 1020 GiB (the 40-bit limit of W2 and the arena), else shorter down to 40 GiB (`found=`).
- Anywhere but 28 GiB a WARN names what holds the range (VirtualQuery walk: base, size, state,
  kind, file); none: an ERROR "NO WINDOW … RUN INVALID", a red panel line, scripts exit 5.
  What held check14's range is not known yet.

## 2026-12-05 C2PACE round 13: the heap's block that holds an address; a textures test fixed
- `VICTORY_CORE2_HEAP_HOLDS` (off, `turns`): the general heap's query walks its boundary tags
  (layout from the title's free and next-block code) for the block holding an address; capped at
  64 MiB and 1 MiB of walk, refusals counted by why. Census: heap answers and ray tracing's by
  answer; the read set's and census's lines carry `cut=`. No run yet.
- `a_copy_no_slot_shows_is_let_go` failed since round 9 (3ad5a66): `let_go_away` returns the old
  copies for the caller to quarantine, the test dropped them; it now quarantines them (passes at
  3ad5a66~1, fails at 3ad5a66 and c59ebca). `a_title_resource_is_tracked_and_detiled` passes there.

## 2026-12-05 C2GEO round 10: each family member's own matrix entry; odd draws told at once

- check10: 24-33 % of decoded headers' matrices "not decoded", 56 pipelines "not of the layout".
- `dxc_xs -dumpbin` of nine members: all read the header as `_0c91b99b` does but the matrix and
  view at their own table entries (0x20-0xe0 / 0x40-0x120), one by an instance's offset; no member
  reads a matrix row's fourth word, which round 9 required finite.
- `layout_of` finds both entries in each program's code; the matrix decodes from the 12 words read;
  not decoded counted by why and told; odd draws (card copies widen, wide though far, axis past
  16) told at once. Unconfirmed until a run: `sx_m_w_only`, `sx_m_nan`/`axis`/`far`, `sx_odd`.

## 2026-12-05 C2PACE round 12: small copies kept by default; why the read set drops out moving
`VICTORY_CORE2_KEEP_SMALL` on (`0` off) after check11's judged turns. Those turns (15 s) locked to
the bench's route-and-travel cycle: every travel window off, every route's first 5 s on; route
windows alone still gave frame 82.4/69.3 ms. `VICTORY_CORE2_CUT_TURN_S` sets the turn. Counted:
copies a slot shows levels of that the mapping dropped (zeros), of them kept. The read set is not
applied only for ray tracing naming the title's general heap (0xd00000000, 1,172 MiB, past the
1,024 MiB reach): all 2,195 unbounded addresses; such passes 0.07-0.66 a frame, 22-58 ms each,
the diffs' pages following them. Counted: those passes by why (adds up), pages outside the set in
that heap. Prepared: `VICTORY_CORE2_RT_REACH_WIDE` (off, `turns`).

## 2026-12-05 C2GEO round 9: the census counted old draws; the screen a draw reaches
check9's census counted 45-62 million draws a 5 s window (41-56M indirect) against about a
million drawn: a recycled recording never cleared its census draws, so each send counted its old
ones again (up to 2,048) and took no new ones; their headers and matrices were reused memory
(the "largest": scales of 10,000 and a matrix of 0, -1, 5). Cleared now. Each decoded draw also
tells the screen (or shadow map) its box can reach through the view at entry 0xa0 (0x160),
title memory against the card's copies; the window's widest are named with their targets.

## 2026-12-05 C2GEO round 8: the stretch census measures only what decodes
check7's census misread many draws: per window header unread 286-1,789, order word past 2
40-830, "largest" an order word of 1,094,067,022 with boxes of inf and a "matrix" ffff0000 to
ffff000f; "DOES NOT ADD UP" at 226 s and 231 s (a draw counted in one window, measured in the
next). Now only programs whose ISA reads as `_0c91b99b` are measured, undecodable headers and
matrices count apart, a draw's counts fall in one window, and decoded draws whose card copy
differs are named word by word (first 16). No bands in check7's shots.

## 2026-12-05 C2GEO round 7: the stretch census (check5's blue bands)
check5's downtown circle shot: two blue glass bands rise from the round towers' tops past the
camera; check4's shot at the same spot is clean. From `MS_VS_Transform`'s ISA a vertex cannot
leave its stream header's box, so only the header's scale or the object matrix can put it there.
`VICTORY_CORE2_STRETCH=1` measures both for every distinct draw of the family at submission,
title against card, and names draws past 4,096 / 8,192. No cause named yet.

## 2026-12-05 C2PACE round 11: the refits while moving by why; small copies kept by turns
- check9 moving: 6,600-12,600 copies made again a 5 s window (still ~1,500); shrunk by the slots
  1,300-3,200 and by the mapping 400-9,100; grown again within 10 s of a shrink 1,000-2,400; never
  over the budget. The grows had no cause split: added (`cm_grown_slots|map|both|seen|other`).
- `VICTORY_CORE2_KEEP_SMALL` keeps a small copy only while no slot shows a level it would drop;
  the time and card memory lines carry the cuts' turn, so `=turns` gives the refits, `textures_ms`
  and `tx_ahead_wait_ms` by turn. Diffs while moving: write-watched pages 4.5k → 11.6k, the read
  set applied at 37-82 % of passes against ~90 % still. No run yet
  ([core2-chain](../topics/core2-chain.md) "Refits while moving").

## 2026-12-05 C2PACE round 10: check9's moving pass split; the head ahead off again
- check9 moving (12 windows): pass 42.1 = watch 4.3 + guards 6.8 + diffs 11.2 + exact 1.8 +
  textures 18.0 (adds up in every window); still 10.9; textures grow most (+16.6), then diffs.
- `KERNEL_FINAL` worked (`op_settling` 0, diffs 14.9 → 11.2 ms against check8); the head ahead
  did not: the ahead wait 4.6 → 13.4, the sync thread's head 10.2 → 3.2, textures 16.8 → 18.0.
  The head (10.6 ms, one list) went onto the textures' thread, already the longer side.
- `VICTORY_CORE2_TEX_HEAD_AHEAD` default off; `_TEX_EARLY` stays on, its lead now measured
  (runlog `ar_*`) ([core2-chain](../topics/core2-chain.md) "Moving at check5 and check6").

## 2026-12-05 C2PACE round 9: the head recorded beside the page sync; kernel writes diffed once
- Sized on check5/check6's moving windows: textures 15.8-18.9 ms a synced pass (head 8.9-11.6,
  the ahead wait 4.6), settling kernel pages ~7,100 a pass diffed (of 28.8k-32.5k).
- Lever 2 (`VICTORY_CORE2_TEX_HEAD_AHEAD`, `_TEX_EARLY`, on): the textures' thread marks and
  records the head, begun at the present's put; the sync thread sends it, then a head for later
  tiles. Bench: the sync thread after the page sync 3.73 → 0.26 ms beside busy threads.
- Lever 3 (`VICTORY_CORE2_KERNEL_FINAL`, on): writes whole at the call's return diffed once at the
  next pass. Bench: a pass 29.5 → 23.1 ms beside busy threads. No run yet
  ([core2-chain](../topics/core2-chain.md) "Moving at check5 and check6").

## 2026-12-05 C2PACE round 8: check4's moving windows split; the pacer's hold its own part
- check4 moving (12.2 fps) against standing (23.8): `C` 117.7 against 58.1 ms; growth card part
  +22.7 (card busy only +6.6), pass +17.8 (textures +10.3, diffs +7.8 over +16k pages, guards
  +4.9), wait +16.0 (sync thread idle +7.6, behind the present's pass +6.7); `R` +22 the title's
  own list calls (+75 %) and views. `pc_ms` is the view census on the present thread, off `R`.
- Code: the pacer's held tokens were set on its watcher thread, so their whole hold counted as the
  card's. Added: the held part (`held_mean`), the pages open at the pass by why (`op_*`), the sync
  thread's looks at held queues (`wait_behind_look`). No run yet
  ([core2-chain](../topics/core2-chain.md) "Moving at check4").

## 2026-12-04 C2PACE round 6: check2 read; hot pages from the start ruled out by a bench
- check2: frame 45.5 = R 27.4 + token wait 17.7; `C` 61.3, of it the card 33.9 with the card busy
  26 of 47.5 ms: the chain is serial (74 % of the card's work given in the last 5 ms, all sent
  after the present's pass). The slowest subrender pulled the heaviest phase from the title's job
  ring (`FUN_1443c4140`), not the RT hooks; ROOT_SPAN 89 % span-only sets.
- Bench `hot_pages_from_the_start_cost`: a pass 24.5 ms beside busy threads against 6.6 alone;
  `HOT_EARLY` moves 3.7 ms from the diffs to the watch and guards (24.48 off, 24.59 on): no cut.
- Added: the chain's wait by size, the sync thread's lag behind a present. No run yet
  ([core2-chain](../topics/core2-chain.md) "Moving at check4").

## 2026-12-04 CRASH7: the detiling's buffers held until the card ran them; its jobs bounded
- check1 (settings menu, 13 s) lost the device with "detiling 12" (#520, 1 texture) the first list
  not finished and "detiling 13" (22 textures) recorded 58 ms after it was sent (journal, measured).
- Code: a head needing a larger scratch (or check buffers) dropped the old one at once, while head
  lists sent before could still write it through a root UAV (no bounds). Now held until the head
  fence passes them (`gd_held`). Jobs' rows cut to their host footprint (`gd_rows`), tiled reads
  kept to the arena buffer, no 32-bit wrap (`gd_source`), rows past the scratch not recorded
  (`gd_refused`); heads of the first 30 s log each texture ("core 2 detile job (CRASH7)").
  Card tests in `core2::textures::tests`. Unconfirmed: needs a run.

## 2026-12-04 CRASH6: card addresses audited; handles clamp to a null of their own type
- Audit (code): every title-memory access of a translated program (buffers, CBVs, root views,
  `s_load`/`s_buffer_load`, `global_*`, atomics, BVH walks) goes through a window (a raw UAV of a
  4 GiB reserved buffer, slot from `umin(hi - base, 14) + 1`, else the null window); pool heaps are
  never freed. Unbounded were only descriptor-heap reads: every handle type clamped to one 2D
  texture SRV null, and pool slots never written held no view.
- `core2-v4`: 19 typed null views at the heap's end, each handle clamped to its type's; the pool
  filled with null at creation; `gd_null_typed`/`_uav`/`_dim` count records that met a mismatched
  null. Card tests in `emit::core2_tests`, `core2::tests::records_are_written_and_read_back`.
  Unconfirmed: needs a run (shader cache rebuilt for `core2-v4`).

## 2026-12-04 CRASH5: pipeline lifetimes ruled out; vertex and index views kept to their buffer
- Code: every host pipeline and root signature a core 2 list binds is kept by its recording until
  the pair's last share goes (the finisher's, once the card ran it); title pipelines going, recorders
  emptied or replaced, library loads and `made` (set once) never release one early; steal is off in
  core 2. pix5/pix8 hold no breadcrumbs or debug-layer lines; under PIX no library pipeline loaded.
- Added `core2/guard.rs`: lists let go before their submission ran (must stay 0), releases the keep
  deferred, and vertex/index views cut at their arena buffer's end (the last unbounded card read).
  Card tests `core2::tests::lifetimes`, `core2::guard`. Unconfirmed: needs a run.

## 2026-12-04 C2PACE round 5: what an indirect execution costs, the subrenders' bursts
- pace2 291 s: 25.1 ms a frame in 5,008 indirect executions: rt cores 8.0, D3D12 9.2 (of it
  `ExecuteIndirect` 0.75-0.95 µs a call everywhere), our own about 1.5 µs a call. All per call:
  the CPU never reads arguments, signatures are kept, joins dead (core2ch2).
- Built: root constants set by their changed span (`VICTORY_CORE2_ROOT_SPAN`, on), no forgetting
  after pieces without a group base word, no crumb copy with crumbs off; the patched executions
  split by kind; a line splitting each frame's slowest subrender against the others (list calls by
  kind, rt hooks, the stage-1 pass, waits, the rest). Card tests; bench: span on 2.42 µs an
  execution, off 2.35 (no gain seen); no run yet
  ([core2-chain](../topics/core2-chain.md) "The subrenders' bursts").

## 2026-12-04 C2PACE round 4: the textures' views and refits beside the page sync
- pace2 at Key Lento and downtown: F 35-54 ms = (C 46-71 + R 24-38) / 2 with the card ~25 busy;
  the pass 13-19 ms on C, of it textures 3.7-8.5 (routes 20-29), views and refits 2.2-5.5
  (routes 13-17). Refits grow and shrink about as many copies every 5 s, standing or moving.
- Built: the point's prelude (views, card memory, let-go, changed tiles, refits) on its own thread
  during the page sync (`VICTORY_CORE2_TEX_AHEAD`, on); mapping changes after it are the next
  point's. The cardmem line splits shrinks by cause and counts copies grown again within 10 s.
  Card test; no run yet ([core2-chain](../topics/core2-chain.md) "The textures beside the page sync").

## 2026-12-04 CRASH4: the loading-screen fault predates the day's commits; the queue journal
- The same loss (9-11 s, 3 title draws a frame, card stopped at the oldest core 2 submission)
  is in core2pix5 and core2pix8 (2026-12-03) too: not the day's commits, not the read-back land
  (all4: no read, stamp or copy before it). Code reading: the loading screen's reads are bounded
  (windows, tagged records, clamped indices, NULL tiles, heaps never freed), so arena pages given
  again in flight give wrong bytes, not an MMU fault. Cause open.
- Added the queue journal (`host/qlog.rs`, `VICTORY_QUEUE_JOURNAL`): every operation of ours on a
  host queue, owner and contents, and which the card had not finished at a removal. Unconfirmed:
  needs the next loss ([workflow.md](../topics/workflow.md) "The queue journal").

## 2026-12-04 A lost device stops every launch
Run all4 (580adcb) removed the device on the loading screen (10.7 s, frame 104, SM MMU faults on
every GPC; no DRED address) and the card did not recover: driver resets every ~7 s for 23 min with
our process gone, PC restarted by the user. c2tex2 (f6570a5) had the same fault at 11.1 s and
recovered; a clean rerun was taken for chance and the next runs went on. Not the read-back land:
its rings are first read ~60 s in. Probe-Save.ps1 now writes probes\device-lost.txt at a removed
device and refuses every launch while it exists. Cause open (C2CRASH round 4).

## 2026-12-04 CRASH3: ray-tracing frees wait for earlier recordings; retire frees under core 2
- crash2 (pace1's flight, `marks`) did not fault, and its counter said 99 structure buffers were
  freed at 192 s (frame 2163) while recording 5005, numbered before the free (5017), had not run.
- Fix: the hold (`core2::list::RtHeld`) frees them once every recording numbered before them has
  run. `retire()` under core 2 is buried by core 2's finisher (before, never freed). The counter
  "ahead of ... had not run" must stay 0 in the next runs. Not confirmed in a run yet.

## 2026-12-04 CRASH2: pace1's MMU fault; DRED `marks` and the ray-tracing frees counted
- pace1 (148 s): 0x887A0006, DRED state 7, no address; nvlddmkm Xid 13 SM warp MMU fault. No
  run log of 413 ever had a DRED fault address. crash1 (150,000-slot pool, 562 s, 22-728 slots
  taken again a frame) ended clean: the pool alone does not end a run in ~8 min.
- Added `VICTORY_D3D12_DRED=marks` (markers-only breadcrumbs, core 2 crumbs at each pipeline
  change: card +0.6 ms a frame) and the count of ray-tracing structure buffers freed while a
  recording that named structures before had not run (pace1: BLASes 1,520 -> 540 at 128-138 s).
  Not confirmed: needs a run ([workflow.md](../topics/workflow.md) "Debugging a removed device or a hang").

## 2026-12-04 C2CRASH: long benchmarks end; the removal watch names the call
- benchab1/2/4 ended in a removed device (0x887A0005, DRED state 0, no page fault, no TDR or
  nvlddmkm event, submissions in the air sent 0.0 s before), benchab3 in the title's watchdog
  (all of our queues reached, 0 in the air). Each came 2.5-9 min after the views pool's fresh
  slots ran out; runs that never ran out finished. Not a named cause.
- Added: the removal watch (`host/removal.rs`, `VICTORY_REMOVAL_WATCH`), the views pool line
  and the fifo's state in the removal report and the title-crash entry. Fix waits for a run
  that names the call ([workflow.md](../topics/workflow.md) "Debugging a removed device or a hang").

## 2026-12-04 The player's core 2 sessions keep their crash data
- The user's core 2 play of 2026-12-03 ended three times: the title's watchdog after 1 h 26 min
  (a frame stood 30 s on cross-queue barrier 0x779747d8, a `depthonly_draw` phase), then two
  removed devices at 11 and 19 min, reason DXGI_ERROR_DEVICE_REMOVED, no Xid or TDR in the
  System log, card memory 26.4 of 30 GB. The launcher kept no log: nothing named a cause.
- Since: `VICTORY_LOG_DIR` (the launcher: `Data\logs`), DRED `faults` under core 2, removal
  notes and core 2's held waits in `crashes.log`. See topics/workflow.md "Debugging a removed
  device or a hang".

## 2026-12-03 C2CH: the moving chain: head lists on, small copies kept (turns)
- core2move1 driving: chain 112-153 ms against 46-74 standing, ~45 ms of the growth the pass and
  the waits behind it: textures 20-32 ms (850 a pass), diffs 12-18, guards 8-10, watch 6-8.
- TEX_LISTS judged turns: head 11.2 → 4.6 µs a texture driving, self-checks 0: on by default.
- Refits ~100 copies a point driving (~80 KB each, mostly shrinks), ~10 ms: `VICTORY_CORE2_KEEP_SMALL`
  (off, turns) keeps copies ≤ 1 MiB from being made smaller; the card memory line splits the
  refits' work. No run yet ([core2-chain](../topics/core2-chain.md) "Moving").

## 2026-12-03 C2CH: driving frames: the static-leaves probe's records on every leaf rehydration
- core2drive3 driving: dispatches' "ray-tracing names" 94-98 ms a frame (0.5 standing), fps
  1.6-8; leaf rehydrations 30-88 a second against 0-5 standing. `rtcores::leaf_dispatch` (memory
  queries, card reads, a lock) ran on each, for records only the probe reads (rays 0 under core 2).
- Now kept only while the probe casts rays (`VICTORY_RT_LEAF_RECORDS=1|0` overrides); the parts
  split "ray-tracing names" (runlog `lcp_*`). No run yet ([core2-chain](../topics/core2-chain.md)
  "Moving").

## 2026-12-03 C2CH: the sampler crashed long drives in RtlVirtualUnwind
- core2drive2 (2 min) and core2drive3 (6 min): unhandled 0xc0000005 on `core 2 sampler`
  (`sample::run` → `Stack::unwound` → `RtlVirtualUnwind`), in the prolog unwind's push read.
  Its registers name the unwind data: `views::record` (drive2) and `list::root_words` (drive3),
  both with frame register rbp; drive2's stack pointer 0x10000000000cf = rbp 0x0000ffff_ffffffff
  − 128 + 336. Not the pool or the let-go: the sampler since C2Q3 (d8d20cc).
- Now each frame's unwind data is read first; a frame outside the copy ends the unwind. The cursor
  clip is let go on crashes and exits (`victory_loader::release_cursor`). No run yet.

## 2026-12-03 C2CH: the pass's fixed cost: hot pages from the start, levels by what changed, head lists
- core2rec7: textures 6.7 ms = head 4.5-5.9 for 215-286 textures, each detiled whole for a 4 KiB
  page; diffs 4.6 ms, 5,367 of ~7,600 pages hot, handed only after the watch and the guards.
- Built (off; `turns` on one clock, `cut=`): `VICTORY_CORE2_HOT_EARLY`, `VICTORY_CORE2_TEX_PARTIAL`
  (jobs whose `Job::span` meets no changed range skipped), `VICTORY_CORE2_TEX_LISTS`; the check
  `VICTORY_CORE2_TEX_CHECK` compares skipped levels on the card. Card tests; no run yet
  ([core2-chain](../topics/core2-chain.md) "The pass's fixed cost").

## 2026-12-02 C2REC: the subrenders' sleeps are the title's back-pressure; workers the default
- core2rec3 (`VICTORY_TITLE_CMD_SEGMENTS=256`): made 216 of 216 asked; at the sleeps the list
  held 181.7 = queue fence passed 2 + not passed 178.7 (free, virtual, unsubmitted, taken 0),
  34.35 out of it, usable 0; 65.5 sleeps a window, all "none usable". Cause: segments wait for
  queue fences that pass when the card finishes their lists (~1.5 frames behind). More segments do
  not help; the sleeps go when the chain shortens. Nothing built.
- Lever `workers` again best (R 33.8; as is 38.4, apart 39.9): now the default
  (`VICTORY_CORE2_LEVERS=none` or `apart` to change it).

## 2026-12-02 C2REC: 256 segments did not move the sleeps; the pool read at each sleep
- core2rec2 (`VICTORY_TITLE_CMD_SEGMENTS=256`): 3.8 ms in 2.4 sleeps per subrender at
  title+0x4b06, as at 32. "Last frame's fences pass late" was an inference and wrong; the
  segments line reports the write, not the pool made.
- Lever `workers`: R median 35.6 (as is 38.9, apart 39.5); frames card-bound (75-78 ms).
- Built: "core 2 the title's command memory at its sleeps" (core2/cmdpool.rs): the count made
  against asked, the list's make-up by the title's own fence check (queue fences via the fence's
  `GetCompletedValue`, virtual timelines by their rings), segments out of the list. Card tests;
  no run yet ([core2](../topics/core2.md) "Title threads and placement").

## 2026-12-02 C2CH: passes before the present with a tail of guarded hot pages; the wait by what the sync thread did
- core2ch3: present pass 18.98 ms; of its sampled pages 97 % of what changed changed ≥ 10 ms
  before the next present, 73 % of hot pages not at all; wait_along 1.1, wait_behind 5.45 (the
  taken-along reading was wrong); token first and 8 land threads gave nothing measurable.
- Built: `VICTORY_CORE2_PRE_PASS` (off; ms or `turns`): a pass once a frame before the present,
  with or without submissions, that guards the hot pages after it found them (the tail), so the
  present's pass diffs only the tail pages that faulted; `VICTORY_CORE2_HOT_QUIET` (8) with
  hot made/ended/made again counted; the wait split by what the sync thread did at the token's
  put. Card tests; no run yet ([core2-chain](../topics/core2-chain.md)).

## 2026-12-02 C2CH: the part of the chain after the present measured; the token before the picture
- core2ch2: after the present ~12.8 ms median (~17 mean): waiting 0 (6.8), pass 7.3 (9.3), sends
  2.9 (4.6), finisher 2.6 (lands on 4 threads; 4.7 before). Early sends no gain (20.56 ms of card
  work given < 5 ms before its present; `put_unknown` 14.5 was 64 presents kept for a 94-frame
  window: now 2,048). Present passes 14.3-17.5 ms with mid passes, 15.5-23.5 without.
- Built: the wait split by kind (taken along by the present's own pass, or waiting for a pass);
  `VICTORY_CORE2_TOKEN_FIRST` (on: the frame token before the picture's copy);
  `VICTORY_CORE2_CHANGE_TIMES` (when sampled pages change before the present). Card tests; no run
  yet ([core2-chain](../topics/core2-chain.md)).

## 2026-12-02 C2REC: core2ch2's burst read; the title's workers apart
- core2ch2 (149 s): at 64 segments 1.3 ms in 0.8 sleeps per subrender (3.6 in 2.4 at 32). The
  rest wait for segment fences (FUN_14005c280); core 2 passes title fences late. Next 192-256.
- Ready 5.7-6.5 ms per subrender: two job workers (title+0x221c1f0, priority 2) pinned to the
  subrenders' 0x1f00, busy 7.7 and 6.9 ms a frame; the render thread (priority 1) on 0x3fff.
- Built: lever `workers` (ours apart, and those workers off 8-13); the census only with
  `VICTORY_CORE2_JOIN`; builder test cached per recorder pipeline; barrier calls split;
  `VICTORY_CORE2_CALLPARTS_EVERY`; root signature and rebind counts. Not yet run.

## 2026-12-02 C2REC: R's critical path, the subrenders' sleeps for command memory
- core2sp2 (145 s): R 37; the five subrenders' burst ~31 ms, balanced; each busy ~17 ms (ours
  12.4-14.2, indirect 5.5-6.9), ready without a processor 6.2-6.8, asleep 3.6-3.7 ms in 2.4
  `Sleep(1)`s at title+0x4b06: no command-memory segment free (pool of 32 at image+0xa943914,
  `count - 4` a frame). `VICTORY_TITLE_CMD_SEGMENTS=<n>` writes the count before the title runs
  (off). Not yet run. Job workers on the same processors: inferred, not measured.

## 2026-12-02 C2CH: the chain split in five, frame places, early sends, lands on threads
- Run core2sp2: C 60.5 = waiting 0 + pass 7.55 + sends 3.7 + card and finisher 40.6; every pass
  begun by the present (mid 0), a submission 39.26 ms in the line, the card waiting 17.6 ms a
  frame; the finisher landed 11.7 MB of read-back textures (4.72 ms) before the token's set.
  core2card (`MID_PASS=50`): mid passes begun 0.05, given up 0.82 (the shortest frame's deadline).
- Built: the chain's card and finisher parts apart (self-check "chains whose parts do not add up
  to C"); the card split places title lists by ms before their present (`put_*`, `sent_early`,
  `put_check`); `VICTORY_CORE2_EARLY` (off, `turns`) begins mid passes at the median frame's
  latest start or when the card runs dry; `VICTORY_CORE2_LAND_THREADS` 4 (test: 46 x 256 KiB
  5.93 ms on 1 thread, 3.65 on 2, 2.13 on 4). Card tests; no run yet ([core2-chain](../topics/core2-chain.md)).

## 2026-12-02 C2RS's pipeline cache measured (core2sp2): lookup down, the frame not
- core2sp2 (main 90ef58e) against core2sp1: "lookup" 13.3 -> ~4.5 ms a frame (indirect 8.46 ->
  2.82), list calls 72.2 -> 65.1; but 1,928 looked up and 1,927.9 replaced a frame (all taken)
  against 2,506 found: 256 a recorder still thrash.
- The frame got slower (median 49.25 -> 52.6, 20.1 -> 18.9 fps): the walks now trace (C2V5's
  ef7b07a), card exec 26.6 -> 35.4, chain 49.8 -> 60.5.
- Picture worse: a flat gray area over the dusk sky (shots 1-2), cause unknown (runs.md core2sp2).
- Launch discipline: core2sp2 was queued behind the merge with no picture review of the merged
  code (decisions.md "No chained launches, no reference runs").

## 2026-12-02 C2V5: ray tracing's list-call part split and cached
- core2rt3 (145 s): "ray-tracing names" 5.10 ms a frame of dispatches' 16.26 in 2,289 calls.
- Split into names (`note_rt`), gives (`rtreach::give`) and check (`rtcheck::named`,
  `geometry`); "texture watch" added for `core2/texwatch.rs`.
- `rtreach::recent`: an address given in the last 64 frames by the same kind of program, the set
  forgetting nothing since, is not given again (`VICTORY_CORE2_RT_RECENT=0` off); the rt check's
  tile lookups kept 16 frames. The census counts an address once in that time. Counter: the three
  ray-tracing parts under 1 ms a frame. Test `core2::rtreach::recent::tests`.

## 2026-12-02 C2RS: recorders keep 256 pipelines, found by index; derived parts made once
- Branch `worktree-agent-ad38c67bb9d68e726`. Run core2sp1: the list-call parts' "lookup" (the
  recorder's `resolve`) 13.3 ms a frame; the recording line: 2,571 pipelines looked up and as many
  replaced a frame against 1,921 found (32 a recorder, searched in turn), each look-up making the
  plan, reach, writes and name again (allocations shared by every title thread).
- Built: `list::Pipes` holds 256, indexed by title pipeline; `list::Derived` made once a host
  pipeline (`HostPipeline::core2`). Test a_recorder_keeps_256_pipelines_and_finds_them_by_title.
  No run yet.

## 2026-12-02 C2C: host compute queue back to off (Jason's head)
- Branch `worktree-agent-af3451adffc32769b`. On by default (a1c42c8, RT on), core2c3 drew a
  flat textured card over Jason's head in 4 of 11 shots; the same build with the queue off
  (core2c3off) was right in 12 of 12. The split's self-check passed (0 of 18 windows): the
  lists were counted right, an ordering between the host queues is missed.
- `VICTORY_CORE2_COMPUTE_QUEUE` is off unless `1`. The hazard hunt (a detector naming the pair
  of lists) is parked: core2c3's card waits 35.86 ms of a 59.2 ms frame, the CPU is the wall.
  Candidates and the detector's design: topics/core2-recording.md "Unconfirmed".

## 2026-12-02 C2V5: list calls split into parts ("core 2 list-call parts per frame")
- core2rt2 against core2v5d: dispatches 4.6 -> 6.3 µs a call, mesh 3.6 -> 5.3, indirect 3.0 -> 5.8.
  Draws, barriers and setters stayed the same. The kind totals could not say which part grew.
- `core2/callparts.rs` splits draws, dispatches, mesh dispatches and indirect executions into
  lookup, binding, root constants, read-set reach, ray-tracing names, writes noted, the call's
  gives, indirect, D3D12, checks and the rest. Each part is its own time, and the parts add up to
  the call's own two clock readings. Test `core2::callparts::tests`, the rt_on tests.

## 2026-12-02 C2C phases 2-3: host compute queue on, the split's self-check, window loads
- Branch `worktree-agent-af3451adffc32769b`. core2card's `other` 8.24 ms was held lists sent by
  `release_now` without their queue (~6 ms of them direct), not async compute; core2cq: title
  compute 2.17 ms in 8.8 lists, overlap 0.83. `VICTORY_CORE2_COMPUTE_QUEUE` on by default.
- The card split checks its lists by title queue against those the title gave each queue
  (`check=ok|FAILED`, warning `SELF-CHECK FAILED`).
- Bench: SRV window loads = UAV ones (0.985-1.047), coherent 1.5-31x slower; a whole 4 GiB raw
  SRV removes the device. No read-only path. Census: 91.5 % of window loads in read-only
  programs, 0 coherent; guard selects 2 % of instructions, 30 % only their own lanes read.

## 2026-12-02 Docs audit: arena layout, the "other" card time, the compute queue
- topics/core2.md said ten 4 GiB buffers over a ~40 GiB window, low32 a separate 185 MB buffer,
  windows at heap slots [0, 10), fallback `SLOT_MEMORY`. Code (arena.rs, place.rs,
  emit/core2.rs): buffer 0 = [0, 4 GiB), buffers 1-14 = 56 GiB window from 28 GiB; slots [0, 16)
  with 15 null; not back to back, each buffer keeps its base and spans take two pieces.
- core2card's "other 8.24 (async compute)" was ~6 ms direct lists released by `release_now` plus
  ~2.2 compute (core2cq). C2C phase 2 is merged (ba1b58d), off by default; overlap ~1 ms.
- "Core 2 puts no `Wait` on any card queue": but between its own two (queue.rs `send_on`).

## 2026-12-02 C2Q3: the render thread's spin and its own part; ours apart by default
- Branch `worktree-agent-aabcb8239786788ea`. core2lev: render thread yielding 48.6 ms a frame at
  title+0x4fb0c27 (the throttle FUN_144fb0ad0 waiting for frame N-1's token). Model
  `F = (C + R)/2`; core2lev's extra spin was the present's signal missing its pass (fixed:
  `VICTORY_CORE2_TAKE_ALONG`, on).
- The job worker's "55 % in title+0x4d9d9f0" was the queue pop's stale return: it waits for jobs.
  The sampler now unwinds.
- core2take: `R` ≈ 27: main thread ~4, subrenders' burst ~20 (ours ~11), own little; the
  throttle's `mwaitx` is ~20-25 ms of the render thread's "busy".
- core2lev3 levers by turns: ours apart median 55.6 ms / `R` ~31 vs as is 67.7 / ~37; made the
  default. Title or subrenders unpinned gain about as much but change the title's placement.

## 2026-12-02 C2Q: title threads: what bounds the frame
- Branch `worktree-agent-a492cb4c13d8deb19`. Thread accounting, wait wrappers, wakers, sampler,
  levers by turns. core2r: no title thread busy for the frame (a chain through waits); wrappers
  cost nothing measurable.

## 2026-12-02 C2Z: zero-copy title RAM for CPU-hot chunks: no
- Branch `worktree-agent-a60ad3d992a37b09c`; probe `tools/arena-probe` section `zerocopy`, log
  `tools/arena-probe/results-zerocopy-2026-12-02.txt`. Asked by core2m (sync thread 59.9 ms
  busy of 64.8 ms frames; busiest chunks in the general heap 0xd00000000).
- Result: the runtime refuses tiles on heaps opened from CPU memory (cross-adapter shared heaps:
  device removed). `OpenExistingHeapFromAddress1` opens any 4 KiB-aligned piece; a buffer placed
  on it works at another GPU address; the card snoops CPU caches. Card reads 26.3 GB/s (46-55x
  slower than VRAM), 0.65 µs a dependent load (5.5x), writes 0.2 GB/s; no `VirtualProtect` or
  decommit there.
- Dropped: nothing built, no switch. What removes the sync's work is on the CPU side (exact
  sources, a card-read set).

## 2026-12-02 C2G: GPU time from timestamps; read-backs by copy
- Branch `worktree-agent-a14064cb7478172bb`. core2k's "GPU BUSY 96 ms" was core 1's card clock,
  blind to core 2 (it was the frame). Built `VICTORY_CORE2_GPU_TIME` (on) and
  `VICTORY_CORE2_GPU_DETAIL`; panel GPU BUSY now from stamps.
- Read-backs: finisher 55.7 ms a frame landing 46 textures through BAR (~200 MB/s in game) and the
  lander → one copy list at the present, memcpy lands (12.6 → 0.84 ms offline).
- Fixed a title fence set before its read-backs landed.

## 2026-12-01 Outside suggestions weighed (alternatives to core 2)
- Four paths from another AI's summary: less hashing/smarter dirty pages (yes, as core 1 Track A2;
  core 2 hashes nothing); more threads for translation/submission (no: already 5 list threads, +0-3
  ms measured); reclaim memory (yes, Track A1/A3 and core 2's R4); caching and wave64 (done, or a
  later card lever). None removes the per-draw model; at best 164 -> ~95-100 ms.
- Another team's "single coherent pool": zero-copy title RAM a loss here (inplace2, port 1, gp-p1,
  C2Z); WC writes over ReBAR adopted (P0-1); two-sided shadows + relay is core 1's cost (a0, P0-2);
  spill to shared memory a decline suspect; CUDA DMA no gain (copies off the chain).
- r/decomps unified-memory thread, MediEvil PS4 port: nothing new; "uniform data in system RAM"
  measured a loss (gp-p1 +7-10 ms). Vulkan backend kept as fallback if D3D12 could not mirror the
  title's ranges (P0-1 showed it can). Arena as dedup alone ~5 % (dedup1).

## 2026-12-01 P0-2: census in core 1 (run p02b)
- Result: pass with constraints. Mixed pages (CPU-dirty and GPU-written within 8 frames): 64 KiB
  blocks 74 of 871 (8.5 %), 4 KiB pages 124 of 3,320 (3.7 %); so page sync works in 4 KiB units.
- Title reads of landed memory: 0 in ~87 episodes a frame (R3 confirmed). Page mappings ~65
  mapped, ~55 unmapped a frame. 6,995 indirect executions a frame, all one-argument signatures
  (no pipeline/table/topology argument: no splitting). Readback set small (1 occlusion resolve,
  0.13 MB copies, 130 bottom-of-pipe values).
- Guard-fault writers on low32: 293 a frame from 118 instructions (title+0x18849c 61/frame...).
- `VICTORY_CENSUS_VIEW_TRAP=1` killed p02 in loading; the landed trap ended p02b: volumes only.
- Evidence: `crates/victory-gpu/src/coherence.rs`, `watch/census.rs`; design-native-30fps 6.2.

## 2026-12-01 P0-1: the arena on the host (tools/arena-probe)
- Result: go, with ten 4 GiB reserved buffers in a row instead of one 40 GiB buffer (every API
  offset ≥ 4 GiB wraps or breaks). Tiles map onto GPU_UPLOAD heaps (CPU writes ~21 GB/s, card
  reads 1.43 TB/s). Process limit ~1 TiB reserved; over it the device is removed.
- Mapping: ~120 µs a call, 0.08 µs a tile in runs, 4-7 µs scattered; ~0.85 ms a frame at the
  title's churn.
- Evidence: `tools/arena-probe/results-2026-12-01.txt`; topics/core2.md "Driver limits".

## 2026-12-01 Core 2 decided (design-native-30fps)
- After the user's screenshot: 6.1 fps (164 ms) after ~20 min of play, RT on; CPU SUBMIT busy
  the whole frame, card idle 77 %. Fresh RT frames ~111-125 ms (run a0).
- Verdict: no tuning of core 1 reaches 30 fps; rewrite the memory model (core 2), fix the
  20-minute decline in core 1 first (Track A). Phases: 0 probes, 1 offline, 2 in game, 3 tuning.
- Predicted (estimate, not reached): CPU ~400 → 60-90 ms, frame ~30-35 ms with the card the wall.
