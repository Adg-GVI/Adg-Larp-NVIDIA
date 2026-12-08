# History: ray tracing (BVH builder, RT cores, ray queries)

Newest first. One entry per item. Grep before trying something.

## 2026-12-05 C2RTFX rounds 7-8: check2 read; why a static level stays told (card tests only)
- check2 (release): static told spans 2-3 frames in 10 of 13 windows (rtlate1 5-6), but static
  levels are still most changed instances (beach extras e.g. 900 of 969), and a few are told
  50-200 frames (0xc0c240100: 312 times over frames 2830-3027). Round 6's "toward 0" was too strong.
- Added: the census's told records carry its hash and MADE's; each named told level gives its
  census tells, rebuilds since first told, both hashes, distinct hashes, longest run; counter
  `tl_long_runs` = `_one_hash` (MADE never matches) + `_several` (the title changes it again).

## 2026-12-04 C2RTFX round 6: changed static levels rebuilt at the next pass (card tests only)
- Cause (code; rtlate1 told the static levels ~6 frames each): the CPU read the census's instance
  records only at every fourth read-back, and a level replaced in place took its new hash at its
  packed census (not ready), so the bottom census after saw the same hash and never marked it.
- Fix: the census looks each static record up in `MADE` and lists those changed since made (256),
  read at every landing; the title's rehydrations (`land_headers`, the `5e68767` destinations) mark
  held static BLASes changed. Within the 1M-leaf build budget. Unconfirmed in a run: counter
  `tl_*_chg_static` toward 0 against rtlate1; "headers changed (... card told ..., rehydrated ...)".
- Tests: bottoms are learnt at every fourth landing; `forget_tops_for_tests` now starts each test
  at a full one (stage_one_* missed once after a 15-frame test moved the count).

## 2026-12-04 C2RTFX round 5: late refreshes ran, the changed instances did not fall (rtlate1)
- rtlate1 (release, key-lento/beach): late refreshes wanted = sent every window (138 of 139 frames
  at most), not made 0, `rs_query_stale` 0; extras' changed instances per instance stayed at the
  rate of the pass's own TLAS (e.g. 488 against 456 a million), so the "~0" prediction was wrong:
  the floor is levels the pass did not extract; of the 8 most told levels a window, mostly static.
- `VICTORY_AB=VICTORY_RT_LATE_REFRESH` turned nothing: no seconds, a release build, a switch read once.
- Added: the extras' changed by the level's kind (card count), the late refreshes' left-out BLASes
  by why, the switch on `VICTORY_AB` (diagnostics); runlog's `rs_*` had stopped parsing in round 4.

## 2026-12-04 C2RTFX round 4: late refreshes for the lists left behind
- Cause (round 3, code): a refresh is decided when a ray-query list is recorded (stages recorded
  since the pass), but the card runs lists as sent; a list recorded before a stage and sent after it
  traced the pass's BLASes (0xd5d1d6b00's extra, 39-46 changed instances, 86 of 562 frames).
- Fix: at submission core 2 sends a list of ours refitting the dynamic BLASes right ahead of each
  such list (`VICTORY_RT_LATE_REFRESH`, on unless 0, with `VICTORY_RT_REFRESH_REFIT=1`).
  Card tests only; unconfirmed in a run (counter: changed instances under 6d7fe774/0873f80d in
  extras and refreshes ~0, "a late refresh sent ahead of" = "would have gone behind").

## 2026-12-04 C2RTFX round 3: the reflection lists left behind are not the water edge
- core2water4's `behind_refl` 1.7 a frame came from frames 3849-4909 (before the world, passes 0:
  with no pass every ray-query list counts as behind). In the world (4909-5470): 86 of 562 frames,
  one list each, an extra of top level 0xd5d1d6b00 traced by 6d7fe774, 3592426e, f22a76fc,
  32ed072b, with 39-46 instances changed since made (dynamic levels the title rebuilt after the
  pass); 2,910 of the world's 3,974 `chg_refl`; 29 of the 31 steady-play ones on frames whose
  stages were all recorded after the pass. Inferred: dynamic objects' reflections, not the shore.
- No fix built. Measurement added for the water: `VICTORY_CORE2_READS_OF` (core2-textures.md).

## 2026-12-04 C2RTFX round 2: refreshes skipped the BLASes rebuilt for REFITS
- core2water4 (beat): refresh refits = refreshes x the pass's refits in 652 of 652 frames (no
  BLAS rebuilt in the pass was ever refreshed); shadow-program changed instances 13 a frame on the
  111 frames with 50+ REFITS rebuilds (101 with any), 0.8 on the 1,096 with none.
- Read from code: a rebuild is used in its own frame (in place, same buffer); not late. The 2-in-17
  is the rebuild phases (259 and 58 on adjacent frames). The 16-refit limit is ours (GDK has none).
- Now: refreshes refit BLASes rebuilt in place (`VICTORY_RT_REFRESH_REBUILT`, on); beat field
  `refresh_rebuilt`. (tests; run open)

## 2026-12-03 C2RT round 25: the beat, stage 1 frame by frame (measurement only)
- core2user1 (the user's video at the lake): dark foliage-shaped patches flash on the water for 2
  game frames about every 10 (~0.52 s); the interior video's counter-top highlight shows on every
  other game frame, only while the camera moves (measured from the videos' frames).
- Inferred (code): `REFITS` 16 rebuilds each dynamic BLAS every 17 passes (~1 s at 16-19 fps), not
  10; no fixed 10-frame cadence found in stage 1's code. Nothing per frame was logged to tell.
- Now: `rt/beat.rs` logs rows by frame (line "the beat"); `runlog.py beat` gives each field's period
  and spikes. No fix. (test; run open)

## 2026-12-03 C2RT round 24: stale levels in extras, by the program that traced them
- core2water1 (rq21 flags + REFRESH_REFIT=1): blotches on the water through the railing in 3 of 8
  shots; extras 1,943 / refreshes 771 instances changed since made a window; 6d7fe774 (reflection)
  18 lists a window behind builder stages not refreshed, 0873f80 (shadows) 3 (run lines).
- Inferred (code): 0xd7ba70200's moves under a steady header are the title's refits (st_held),
  not torn reads; the alpha test cannot reach 0873f80 (no candidate code); a per-pixel filter in
  title programs is a card-fault risk and rays are binned, so not built.
- Now: extras tell their changed instances (first 8, by level) and the programs bound to each TLAS
  (`tl_*_p_*`, `tl_p_*_chg`, changed levels named). No fix. (test; run open)

## 2026-12-03 C2RT round 23: churn of the pass's leaves, frame to frame (measurement only)
- The user sees shadows come and go on reflective surfaces (water). core2rq21: stray triangles
  made inactive 0 / 2,682 / 6,090 / 3,153 a pass by window; refreshes' TLASes held ~16k instances
  a window of levels changed since extracted; instance flips 0.7 a pass (rq21 lines).
- Inferred (code, not a run): a triangle hit one frame and missed the next is a leaf of ours that
  changed between passes: the stray rule flipping, our read of a level unsteady (moved with its
  header as before) or the title moving it (header changed).
- Now: `STRAYS` tells each leaf against the level's pass before (`VICTORY_RT_CHURN`, line "churn",
  `ch_*`), the most changed levels named with instances and programs. No fix. (test; run open)

## 2026-12-03 C2RT round 22: walk only levels with strays, once a build; visited map
- core2rq20 (diag, round 21): census+extract 2.81 ms a frame (median of windows; rq19 0.22): `WALK`
  ran for every extracted level (~420 refits a frame); strays not reached in cut walks 1,490 a pass.
- A level of 3,840 leaves (0xd6e38c300, sample) was cut. Inferred from the code (the reason was
  not counted): with no visited set, nodes met twice filled 3,072 a layer or ran past 48 layers.
- Now: `EXTRACT` marks strays; `WALK` only for levels with one whose words are not of their tree
  (kept by level after `MADE`, fresh on a BLAS build), queue and visited map in the extraction's
  buffer (each box node once), 64 layers (fxc unrolls more); `STRAYS` decides. Counts `st_lv_*`,
  `st_cut_*` (why). (test; run open)

## 2026-12-03 C2RT round 21: the walk decides; top levels past 8,192
- core2move1 (strays on): 0-31 % of sampled stray leaves reached from the root; reached ones lie
  outside their header box, e.g. 0xd6e79f700 leaves 64-71 3.5 m past it; walks counted 200-41,749
  leaves in levels of 126-439 (no visited set: pointers revisit, trees loop).
- Its "past our room" spikes: top level 0xd5d20ac00 held 9,447-9,612 instances (frames 6565-6585)
  against MOST 8,192; every TLAS of it cut 1,255-1,420. MOST now 16,384; `tl_*_over_most` counts.
- Now `WALK` marks every extracted level's leaves from the root (and whether the reaching box holds
  each triangle); strays made inactive unless held (`reach`: unless reached). (test)

## 2026-12-03 C2RT round 20: strays are leaves the root does not reach; switch on; pass room
- core2drive3: stray 500-37,000 a pass (08:19:46-08:24:07), 0 after; extras/refreshes cut 0; the
  pass cut 13-393 in four windows (frame 5109: 7,610 in 7,424).
- Run bvh2's dump (game data, offline script): levels the root reaches whole hold every triangle
  in the header box (updateable 0 of 782,629 out; static 247 of 340,081, outside their parent box
  too); root boxes miss 54,365 (not the bound). Outside ones: 69 levels reaching 21k of 202k leaves.
- Now: stray = outside or past 2^20, inactive unless `VICTORY_RT_STRAY=0`; `REACH` walks sampled
  levels from the root (`st_walked/reached/cut`); the pass grows within 1/16 of its room. (tests)

## 2026-12-03 C2RT round 19: stray triangles (the big shadow at the van)
- core2shirt2 (shots frame-5979-5981): `far_triangles_inactive` 0 -> 932 a frame (312 triangle 1)
  in the window before them, pass masked 23 -> 1,354, `without_blas` 8, top level 0xd5d222900 cut 75.
- New: the extraction counts bottom-level triangles outside their header box, by more than its
  size, past 2^20 (stray); the pass's instances of such levels with place and mask; TLAS records
  `stray`. `VICTORY_RT_STRAY=1` makes stray triangles inactive. (test; runs open: diag, release on)
- Also seen: `ic` matching by place finds only ~12 % of instances (dropped ~7,200 of ~8,200 a pass).
- Reflection flicker (reflective only): `6d7fe774` reads the pass and an extra/refresh a frame; those
  cut 150/162 at the census's lagging count (pass 0). Extras' room now ≥ the pass's, +1/8. (test)

## 2026-12-03 C2RT round 18: flicker followed by identity, TLASes against the title's
- core2rq18: without_blas 0, census no header 0, `ic` now = the instance pass's count; found by
  content only ~12 % (transforms change every frame). Now matched by instance ID and place.
- New: kind "the title's bottom level another"; per TLAS (pass, extras read back by frame,
  refreshes) masked / as we made it / changed since / not known; flips a pass with spikes and the
  worst passes' frames; ray-query lists by program by where their BLASes stand, lists sent late.
- Candidate mechanism (inferred): lists traced behind builder stages read leaves our BLASes were
  not made from; fix to try `VICTORY_RT_REFRESH_REFIT=1`. (tests; runs open: diag, then release)

## 2026-12-03 C2RT round 17: lists' uploads let go while their list is in the air
- core2rq16: static leaves made from their held inputs 0 of 33-39; held t0 changed 33-34.
- Code: core 2's list `Reset` dropped the list's `allocate_upload` blocks at once; the console's
  memory lives with the allocator (GDK). Line "lists' uploads at the title's reset" counts
  resets in the air and blocks handed out again then; `VICTORY_CORE2_UPLOAD_HOLD=1` holds them
  with the list's `Closed`. (test; runs open: off, then on)

## 2026-12-03 C2RT round 16: instances matched by content; leaf inputs held at the dispatch
- core2rq15 `ic_*` by index: 910k-938k of ~1.2M comparisons a window "the title's other bottom
  level": the title reorders its top levels. Now matched by a hash of the node's dwords 0-15.
- core2rq15 `li_*`: description words at probe time no description (t0 is upload memory, handed
  out again). Now the leaf dispatch holds t0 and its transforms when recorded. (tests; run open)

## 2026-12-03 C2RT round 15: counter 39 is not misplacement; flicker and leaf-input lines
- core2rq14's 59 samples behind counter 39: 44 the title's box inside our placed header box
  (turned instances: the console's box comes from the level's own boxes); 11 of the other 15 one
  level (`0xcd5c6e500`) whose leaves lie outside its header box. Our desc is the node's dwords
  0-11. Counter 39 split: 39 past ours, 44 turned, 45 aimed triangle outside the title's box.
- New lines: "instances against the pass before" (`ic_*`, flicker by kind, checked against the
  instance pass's count); "static leaves from their inputs" (`li_*`). (tests; run open)

## 2026-12-03 C2RT round 14: rehydrated headers land where the title reads them
- core2rq13: 1,276 repeats, all with the title's header still packed; zero leaves only there.
- GDK bvh tool (build, rehydrate, before/after): rehydration changes header dword 0 bit 24 only.
- Fix: after a recording that rehydrated levels has run, their dword 0 is written into the
  title's CPU window (`land_headers`), so the title skips them as on the console. (test; run open)

## 2026-12-03 C2RT round 13: why a level is rehydrated twice
- core2rq12: the 66 zero leaves are all on levels rehydrated again frames later (once: 0).
- Title code: FUN_142490a20 rehydrates only while header dword 0 bit 24 is set, read on the CPU
  through its CPU window; on the console the header program's clear lands there, under core 2
  it stays on the card. (inferred) Line now reads both headers at each leaf dispatch (`ld_title_*`,
  `ld_again_*`).

## 2026-12-03 C2RT round 12: the rehydration oracle; repeated leaf dispatches measured
- The GDK's offline BVH tool rehydrates levels on the CPU (console code); core 2's `5e68767` on
  the card, in place, bound as XboxBvhBuilder binds it: every leaf the same, byte for byte (16,
  18, 8,575 leaves). Translation and in-place order ruled out. (test)
- core2rq11's zero leaves decode leaves as packed streams (flags 0x81 as a geometry byte); both
  printed levels had 2 leaf dispatches. Line now counts repeats (`rsl_once`, `rsl_again_*`,
  `rsl_zero_*`, `ld_*`). (inferred; open)

## 2026-12-03 C2RT round 11: the leaf program's dispatch of each static sample measured
- core2rq10: card leaves written by our translation (NaN `7fffffff` in the fourth vertex) but
  empty or one point three times; title memory zero; last namer the box program `caa78b8c`.
- Code: `5e68767` reads its constants and views from the spilled table (`spill` makes them root
  parameters), so the naming saw u1; it kept only the last namer, which hid the leaf program.
- `rsl_*` now: every namer; the leaf dispatch (destination = level, constants decoded, leaf
  against count 11); the source window (u0 + constant 3, 4 KiB) title against card, and title
  memory against its hash at the dispatch.

## 2026-12-03 C2RT round 10: which copy the structure readers take; static leaves measured
- core2rq9: gate passed (xdispatch 47.9 ms, agreement 62.9-63.7 %) without round 8's widening,
  which the run data names as rq8's slowdown (how: open). Indices ruled out (`ri_*` all alike).
- Code: every structure reader under core 2 (extraction, probe walk, samples, instance boxes)
  reads the card's arena copy, none title memory on the CPU.
- Line "core 2 rt static leaves" (`rsl_*`): each static sample's leaf, title against card, and
  the builder stage that last named its bottom level.

## 2026-12-03 C2RT round 9: the block's read-set widening dropped; the branch tested on the card
- core2rq8 (round 8): ray queries 2.4x slower, agreement 46 %; round 8 reverted on main. Its
  widening added no read-set memory (0.3 MB since the start in core2rq7 and core2rq8), and
  `triangle_buffers` feeds no DXR geometry (core 1's page bring-in, core 2's read set): not shown
  to be the cause. Kept: the `rb_*` line; dropped: the widening (the card had the blocks).
- The title's format 16 branch, its own words, runs through core 2 on the card as the console's
  (test `core2_runs_leaf_rehydrations_quantized_vertex_branch_as_the_console`).
- Line "core 2 rt index buffers" (`ri_*`): first and last triangles' indices, title and card.

## 2026-12-02 C2RT round 8: vertex format 16 is quantized; its block joins the read set
- core2rq7: refits cleared (agreement 57.8-58.9 % with, 58.2-58.5 without; card alike).
- Every triangle description core2rq7 measured is format 16, stride 8. LeafRehydration's branch
  for it decodes 24/24/16-bit positions with offset and scale read 32 and 16 bytes before the
  vertex buffer (topic "Quantized vertices"); not DXGI's R32G32_FLOAT.
- `memory::triangle_buffers` gives those 32 bytes with the buffer (core 1 and core 2's read set).
- Line "core 2 rt quantized blocks" (`rb_*`): the blocks in title memory against the card's.
- Moved from the topic: core2rq6 refits on: agreement 31.4 %, card 216 ms (C2REC round 5 in it).

## 2026-12-02 C2RT round 7: refresh refits off by default; boxes in every sample; rehydration
- core2rq6 (refits on): stale lists 0, but agreement 31.4 %, dynamic disagreements 3,757 (7),
  card 216 ms (114); the walk over title memory 208.8 tests a ray (4.56) as well: not shown to
  be the refits (C2REC round 5 in that build). `VICTORY_RT_REFRESH_REFIT` (off; 1; turns).
- The probe wrote the boxes for static aims only (dynamic samples zeros): now every sample.
- core2rq6's static samples: the title's instance boxes are the empty box (counter 39).
- Rehydration programs translated (host pipelines); vertex buffers measured ("core 2 rt vertex
  buffers"). Moved from the topic: dump query tests' wall time is 1.2-1.7x the walk's.

## 2026-12-02 C2RT round 6: refreshes behind late builder stages; static leaves unwritten
- core2rq5: 123 ray-query lists sent behind 13,651 builder stages that followed the pass; static
  aims' header box outside the title's instance box 5,587, agreement 55 %.
- Fix (pass order): a ray-query recording after such stages refits the dynamic BLASes, then its
  TLASes (`VICTORY_RT_REFRESH`); a run must show `rs_query_stale` 0 and `rs_refresh_behind` in its
  place. Static levels: no fix. The GDK's decode matches ours; 14 of 15 static samples' leaves
  hold zero or x-only vertices (rehydration output unwritten, cause not named). Samples now
  carry the instance dwords and both boxes.

## 2026-12-02 C2RT round 5: which static piece disagrees, builder stages in the card's order
- core2rq4: the walk falls short of static aims at the top level (the instance's own box misses
  the point by units); 31 % of query candidates outside their header box; 3,592 builder stages
  recorded after the pass in other recordings. Fixes held back: neither cause is named yet.
- Added: per static aim, the triangle against the header box and the root node's boxes, the
  root's boxes against the header, our placed header box against the title's instance box;
  header and leaf dwords in samples; builder stages and ray-query lists counted as sent.
- Under core 2 nothing tells stage 1 what a builder dispatch wrote (`rt::named` is core 1's).

## 2026-12-02 C2RT round 4: why the walk and DXR disagree, measured in the game (after core2rq3)
- Run bvh2's dump cannot settle the static disagreement: taken before v9's static unpacking; its
  static levels reach 154 of 157,909 leaves, 12,445 leaves garbage (dump scans).
- 1.337 (0x3fab22d1) in core2rq3's headers is no constant of the title, builder DLL or shaders.
- Added (no fix yet): the probe's aim (who falls short of the aimed point and why, samples),
  per-ray candidates of the non-opaque query against the walk's work, header dwords and no-box
  headers by kind, builder stages recorded after the frame's pass ("The pass's place").
- Torn refit leaves read as the pass running before the builder's last stage: inferred, the run
  with these counters decides.

## 2026-12-02 C2RT: FLT_MAX leaf vertices left inactive, zero instances masked (after core2rq2)
- core2rq2's checks: refit levels' extracted leaves' box +-FLT_MAX (176 jobs outside, 168 refits);
  probe agreement 55.9 %, DXR only 2,403; 108 instances with a zero object-to-world.
- Run bvh2's dump (core 1, finished): FLT_MAX sits in vertex 3 of one-triangle leaves (dword 14
  none) of built levels only, never in a named triangle; built levels' headers hold their leaves.
  So core 2's passes read such leaves as pairs (torn mid-build, or written otherwise): unconfirmed.
- Fix: a vertex at or past 2^100 makes its triangle inactive (GPU and `bvh_dxr`); zero 3x3 masked.
  Check tells the first such leaf's dwords. Card test with a leaf torn in a refit level passes.

## 2026-12-02 C2RT: core2rq1 failed (dark, 9 fps); structure checks added, cause not confirmed
- core2rq1: stage 1 sane by its own counts, but the card busy 105.7 ms (trace programs 24/18/11 ms)
  and the picture dark with streaked lights. Not yet known whether the structures or the programs.
- `VICTORY_RT_CHECK=1`: extracted leaves against their header bounds, instances placed by our descs
  against the walk's world-to-nodes (line "rt structures: check"; runlog `ck_*`, `pr_*`).
- Card test: structures in window 1 across 512 MiB pieces, a scaled offset frame, pair leaves, a
  NaN vertex 3, an instance without a transform: all four rays hit right, checks clean, probe
  1,280 of 1,280 agree. So high windows and pieces are ruled out in the test's terms; the
  game's own structures need the diag run.

## 2026-12-02 C2PIC: the halo and the gray sky measured on shots; strips to name the pass
- The halo on the shots: a whitened rim 4-6 px at 3440 (core2rt4 sky 233,125,86 to 233,158,118;
  c1rt1 to 248,198,164); none in core2sp1. The gray area (core2sp2) covers the far islands but
  lies behind the palm and Jason.
- C2RS's pipeline cache read for a wrong hand-out: none found in the code; `VICTORY_CORE2_PIPE_CHECK`
  counts it in a run. Absurd top-level bounds with sane instances: inferred the builder's header.
- Pass strips (`VICTORY_SNAP_STRIP`) to name the pass that first writes each fault. Not yet run.

## 2026-12-02 C2RT: stages 1 and 2 in core 2's recordings (built, not yet run)
- Stage 1 records on `rt::RtList`/`RtHeap` (core 2: `core2/rtcores.rs`), reads the arena through
  the window pieces (`c3.w` = arena base); the pass runs in `bind_as` before a ray query's
  dispatch; plan words `Source::Tlas`/`TlasTable`; `d_rt`, part "rt cores", line "core 2 rt cores".
- Default under core 2: on with the builder and the queries; the scripts keep `VICTORY_RT_QUERY=0`
  unless `-RtQuery all`.
- Card tests: a console triangle under a top level traced in a core 2 recording (walks first,
  then hits at t=1 once stage 1 built in the same recording); all 56 table programs of bvh2-run
  translate replaced under core 2 and make pipelines (six wave64 ones failed until the test set
  the device's wave width, in every form: a test fault). No game run yet.

## 2026-12-02 A halo round every silhouette once the walks trace (core2rt4, c1rt1, core2sp2)
- core2rt4 (ef7b07a): the walks trace the title's structures (found 195 of 225, a texture record
  0): the structure record fix confirmed. The shots show a bright rim ~10 px wide on the sky side
  of every silhouette against the sky; core2sp1 and core2rt1 (tracing nothing) have none.
- c1rt1 (core 1, ray queries given a TLAS): the same halo, and a dark vertical line in the sky.
  Core 1 with RT on is no reference (the user); c1rt1 was launched as one without analysis.
- core2sp2: card exec 26.6 -> 35.4 ms from the tracing; top levels with absurd bounds 12 of 24.
- Cause unknown; not the stand-in (`VICTORY_AMBIENT` unset in probe runs). Next: from code, the
  program that writes the rim, then one run naming it (topics/ray-tracing.md).

## 2026-12-02 Core 2: structure views take the structure record (cause confirmed by core2rt3)
- Run core2rt3: walks 1,066; their top-level entries held "a texture record" 924, programs not
  named 142, found 0. Two walks read `[57563276, 8, ...]` (top 0x8_5756_3200); four structure
  views of no resource named. So the walks traced nothing under core 2 until then.
- C2V5: `views::record` gives a shader view of dimension 11 the structure record whatever its
  resource, as core 1's `view_address`. Counters to move: "a texture record" 924 -> 0, "found"
  -> the named programs' walks. No core 1 RT-on shot of the balcony exists to compare against.

## 2026-12-02 Core 2: no structure view reached the check; walks' top levels counted
- Run core2rt2: structure views 0 and walk arguments 0 in every window, so nothing was sampled.
- From the code: a structure view has no resource, so `views::record` writes a texture record.
  The walks read its words 0-1 as their top level (0x8_5756_3200). Inferred, not yet in a run.
- `rtcheck`: views counted by resource in `record`, which now feeds the sample. Walks are
  counted by what their roles-table entries hold at the call (found + none by reason). The
  fix (a structure record whatever the resource) waits for the run.

## 2026-12-02 Core 2 with RT on: all or none, stages 1 and 2 off, the structure check
- Run core2rt1 (RT on under core 2 for the first time): the builder runs, dropped none in the
  world, the curtain and hair right; the card busy 24 ms of 60.
- C2V5: a builder stage dropped while the builder runs rests it, as core 1 (`core2::list::BuilderCall`;
  before, core 2 ran the next stages on what the dropped one never wrote). Stages 1 and 2 off by
  default under core 2 (stage 1's hooks are core 1's; stage 2's queries would find no TLAS).
- `core2/rtcheck.rs`, line "core 2 rt check": rests, idle walks, where named memory lies, and the
  walked top levels' instances and bottom levels read from the card. Card tests `core2::tests::rt_on`.

## 2026-12-02 Docs audit: core 2 runs with RT on
- topics/ray-tracing.md said core 2 runs RT off and `Run-Core2.ps1` sets the builder off. Main
  d81dab0: `Run-Core2.ps1` and `Warm-Core2.ps1` set `VICTORY_BVH_BUILDER=1` and
  `VICTORY_RT_QUERY=0`.

## 2026-12-01 Black start screen with RT on: uncached RT translations on the loading thread
- Runs final, rtdrops1: uncached `RTShadowTrace32*_Tiled` translations ran
  `rt_query_wave::replace_fitting` (structurizer 36 times, ~2 min a program) on the title's loading
  thread. Fixed by a cache refill with RT on and rt-fit-fast (127-135 s -> 4.2-4.6 s;
  `FullAdaptive` 13.0 -> 2.3 s).

## 2026-12-01 Ray tracing on the RT cores in main; on through the launcher
- Merges: rt-bvh `466e2db` (RT cores, every graphics program loads, band fix), rt-read-test 4g
  `2e00f3a` (26 of 30 role-reader programs proven), 4h `cf7a358` (the four
  `CS_TraceShadowRays_*`: all 30; translator v16), launcher `a700de2` (`VICTORY_BVH_BUILDER=1`
  in `Play-VIctory.cmd`), rt-fit-fast `a2130a6` (slow RT translations ~30x faster, same bytes).
- 4h's fix: `scalar_bitwise_word` had no word for `s88 & ~(vcc & s70 & exec)`, so every lane that
  had been through an instance left its walk (also `52ab310c43b9f99c`, `CS_RaytracingResolve`).
  Proof: 290 walks, 278,314 rays against the reference executor, 0 unexplained.
- Before the default, the user's launches had RT off (every builder stage and shadow-ray pass
  dropped: DROPPED 147-201 a frame). rtdrops3 with it on: ~7,000 draws a frame, 9-10 fps, 0
  dropped, 1,218 ray-query dispatches in a 5 s line, no device loss.

## 2026-11-30 RT cores, stages 1 and 2 built (rt4run ... rtabrun3; rounds 1-4h into 12-01)
- Design "go, in stages": geometry read from the leaves, instance nodes are DXR instance descs;
  the trace loops are compiled inline ray queries. Stage 1 (`VICTORY_RT_STRUCTURES`): round 1's
  hook saw only index-picking programs (rt2run: passes never ran); fixed to take
  `USER_VIEW_ADDRESS` and indirect dispatches. Stage 2 rounds 1-4h replaced family A loops and
  family B wave walks by `RayQuery`, each proven against the executor.
- Predicted traversal 24 ms -> 2-5 ms of card; the frame stayed the CPU's.

## 2026-11-30 Broken structures found from dumps and fixed (bvh1, bvh2, fixrun, confirmrun)
- bvh1 dump: all 1,218 unpacked static structures broken (zero box bounds, no parent table,
  79 % of leaves without vertices). bvh2: the box programs ran every lane of a partial group
  (wave64 on 32-lane hosts uncounted): v9 counted prologue; v10 for every builder program with a
  barrier. Leaves without vertices: triangle descriptions never made ready
  (`VICTORY_BVH_GEOMETRY`, later off).
- Dynamic overlap: the compacted-size `CopyBufferRegion` was done on the CPU at submission before
  the list ran (`host::place`): fixed by `HostList::place_copy`, then `shaders_own` for windows
  (fixrun still broke). confirmrun: 384 dynamic levels whole, 0.01 % own-leaf misses.
- `VICTORY_FAULTS_ALL` counted once a run (rel-rt: blocks after 30 s): window 128 (rel-rt2: blocks
  gone, 7.2-9.4 fps). geo1-geo3: skinned copies brought blocks back, the zero page not neutral: off.

## 2026-11-27 Ray tracing on the RTX 5090 measured (builder on vs off)
- Warm caches first (`victory shaders`; `victory warm` of 86,663 pipelines, 2,004 s): earlier
  "3 fps" was pipelines being made. Prison yard, release: off (rt-off) 13.7 fps, on (rt-on2) 9.9;
  preparing 66 -> 91 ms; drops ~273 direct / ~590 indirect -> 1 / 0; the card idle in both. RT
  ~28 ms a frame, all CPU (copies, copy-back, memory-by-address bookkeeping). RT on drew more
  (inmates outside) and removed most stair-stepped light blocks.
- Fixed: the by-address fault budget `FAULTS_ALL` (2,048) was a lifetime cap reached in the first
  minute (70-100 accesses a frame then read 0); now per `SWEEP` (128 frames) in `memory.rs`.
- `VICTORY_ASK_EARLY=2`: write watch 19.5 -> 15.6 ms, but the cutscene bench +15-20 % worse: off.

## 2026-11-27 DexNom's shadow-ray address table ported; no such program made in the tested scenes
- `lower.rs` `picked_address_words`, root SRV t251 `SLOT_VIEW_ADDRESSES`, `descriptor/host.rs`
  addresses buffer (`pipeline::walker_without_structures` drops them without the builder) and its
  packed wave64 mask words (`copied_mask_word`, `packed_mask_word`): all 5 `CS_TraceShadowRays_*`
  validated. Run rtshadow: the title created none in the tested scenes.

## 2026-11-25 The builder gives rooms their indirect light (light-10, light-11, n19)
- `VICTORY_BVH_BUILDER=1`: ~40 ms more card a frame in the dorm (75 of 90 ms busy vs 34 of 64)
  on the 7900 XTX; off by default then. `VICTORY_AMBIENT=1` a stand-in for nearly nothing.
- Dynamic structures overlapped (8 of 65 good in light-10); `VICTORY_BVH_SIZES_WAIT=1` did not
  help (+20 ms). Card time in the dorm (light-13): `CopyForBVHUpdate` 13.3 ms before the bound,
  traces 24 ms.
