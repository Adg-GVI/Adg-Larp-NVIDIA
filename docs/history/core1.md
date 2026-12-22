# History: core 1 (memory, guards, landing, submission, Track A)

Newest first. One entry per item. Grep before trying something.

## 2026-12-21 Moved from decisions.md: Guard stripes, copy compare level 1, game time and the 30 fps unlock on (decided 2026-11-29)
- `VICTORY_GUARD_STRIPES` (stripes1: guard-lock waits 154-198 -> 13-41 ms a frame),
  `VICTORY_COPY_COMPARE` level 1 (compare1 −1.08 ± 0.61), `VICTORY_GAME_TIME`, `VICTORY_UNLOCKED`.
  Evidence: history/core1.md 2026-11-29 "Session (b)"; topics/core1-memory.md. (run stripes1)

## 2026-12-21 Moved from decisions.md: Two-stage submission on (`VICTORY_SUBMIT_STAGES`) (decided 2026-11-30)
- Prepare k+1 while k is sent; nothing the title or card sees changes. abD4: submitting thread
  −2.74 ms, frame −0.81. Evidence: topics/core1-submit.md, history/core1.md 2026-11-30. (run abD4)

## 2026-12-21 Moved from decisions.md: Root constants on (`VICTORY_FSPX_CONSTANTS`, `0` off) (decided 2026-11-27)
- After the 0x1c8/0x1b8/mesh fixes the picture and frame time are the same as tables, with fewer
  tables. Evidence: history/picture.md, history/descriptors.md 2026-11-27. (run constdefault)

## 2026-12-21 Moved from decisions.md: Ray tracing on through the launcher (`VICTORY_BVH_BUILDER=1` in `Play-VIctory.cmd`; the code default is off) (decided 2026-12-01)
- 0 dropped passes, no device loss (rtdrops3, 9-10 fps); RT cores stages 1/2 on with it. Costs
  ~28 ms a frame of CPU on core 1. Evidence: topics/ray-tracing.md, history/ray-tracing.md. (run rtdrops3)

## 2026-12-05 Moved from decisions.md: `VICTORY_HOT_PAGES` stays off (decided 2026-11-29)
- Leaving hot blocks unguarded is a loss on Windows (+10.57 ± 0.40 ms, perfab2). Evidence:
  history/core1.md 2026-11-29. (run perfab2)

## 2026-12-05 Moved from decisions.md: renderer ports #1 and #2 stay off (decided 2026-11-30)
- Port #1 (title memory placed for the card to read in place): card 7x slower (port1run2,
  constants and skinned vertices over PCIe). Port #2 (descriptor use from the title's marks):
  port2ab +2.17 ± 0.62 ms and 8-192 records a frame missed. Evidence: history/core1.md 2026-11-30,
  history/descriptors.md 2026-11-30. (run port2ab)

## 2026-12-05 Moved from decisions.md: parked core 1 levers (decided 2026-12-01)
- `VICTORY_SHADER_VIEWS` (seven rounds, even with default), `VICTORY_RAW_CONSTANTS`,
  `VICTORY_VIEWS_ACROSS`, `VICTORY_PULL`, `VICTORY_LAND_CARD`, `VICTORY_FANOUT_JOIN`,
  `VICTORY_LIST_LOW`, `VICTORY_ASK_EARLY`. Evidence: the topics' sections of each name.

## 2026-12-01 Landing on the card (`VICTORY_LAND_CARD`): small gain, card cost, off
- landab1 measured nothing (the switch refused itself under two-stage submission; A/A −0.13 ±
  1.97). landab2: the 174 MB heap and two garlic placeholder buffers landed on the card; relay
  −3.2 ms, frame −0.78 ± 0.34 (4 pairs), our work queued on the card +10.4 ms.
- The card tests first stalled: HLSL `&&` read 4 GiB past the results (no short-circuit). Fixed.

## 2026-12-01 Pulls of title memory by the copy engine (`VICTORY_PULL`): work, no gain
- Runs pullab1 and pullhot1: 340 section heaps opened, ~17 MB a frame pulled into gpu-window
  windows, gpu-window refresh time 20.7 -> 13.3 ms of threads; send thread +1.3 ms; frame
  −0.38 ± 1.01 / +0.80 ± 0.43 ms. The copying was not on the chain. Off by default; led to
  card landing (`VICTORY_LAND_CARD`, below).

## 2026-12-01 Track A: the 20-minute decline, as built (A2, A3a, A3b, A4)
- Built on `worktree-agent-adcff3f2ec309dd0d`: `VICTORY_GROWTH_LOG` (growth.rs, 30 s lines),
  `VICTORY_VRAM_PLAN` (host.rs `vram_plan_keep`), `VICTORY_RT_PRUNE` (rt.rs `forget_top`),
  `VICTORY_TEXTURE_HASH_BACKOFF=32` (texture.rs `hash_every`). Not measured in game at build.
- Not built: A1 (`bring_up` by change: a copy cannot be skipped at recording, the test belongs
  at submission), giving copy numbers back (needs a quarantine like `views_pool`), arena page
  eviction (likeliest private/shared growth with RT: up to 3 GiB in 48 arenas),
  `PLACED_TEXTURES` pruning (no provable release point).
- Evidence: design-native-30fps 7.1; tests `growth::tests`, `texture::backoff_tests`, `rt::prune_tests`.

## 2026-12-01 Run a0: release as the user plays, RT on
- Frames 111-125 ms (8-9 fps); submitting thread busy 114 ms; title's stage 64 ms; 51,217 list
  calls translated in 485 ms of list threads (~2x no-RT); copies up 142-156 MB in 41-52 ms;
  relay landing 71.6 ms; 62.8 submissions a frame; card ~42 % busy.
- Most of RT's extra CPU is landing (which the title never reads) and the list threads.
  Core 1 cannot drop landing: copies refresh from title memory and would overwrite unlanded
  GPU writes (`VICTORY_BVH_QUARANTINE`: "not a way to run").
- 2 min show no growth; the decline needs long sessions (growth log).

## 2026-11-30 Night session: two-stage submission on; raw constants, frames, low lists not kept
- Kept: `VICTORY_SUBMIT_STAGES` (gate by order, `VICTORY_SUBMIT_STAGES_GATE=order`): abD4
  submitting thread −2.74 ± 0.35, frame −0.81 ± 0.38 (17 pairs); release rel-d4b 17.3-18.1 fps vs
  rel-d4off 17.1-17.9 (rel-d4 16.3 was drift).
- Not kept: raw constants (abRaw −10.8 ms on the submitting thread, frame +0.68: list threads pay
  more; see topics/descriptors.md), `VICTORY_SUBMIT_FRAMES=2` (+0.69), `VICTORY_LIST_LOW` (+3.05),
  `VICTORY_WINDOW_REFRESH`, `VICTORY_ASK_LEAN`, compare instead of guard (physcen1: 3.9 GB).
- Census landc1/landc2: the title never touched landed garlic committed memory; led to the lazy
  landing design (not built). Release with RT (rel-rt) 9.3-11.7 fps vs base 17.9-19.1, blocky light.
- Disk cleanup of E:\VictoryRecord: kept `capture-1` (boat recording), `exec226`
  (`VICTORY_EXEC_GROUP` input), `menu4`, `bvh`, `bvh2-run`; deleted the session's timelines.

## 2026-11-30 Renderer port #1 placed at last (port1run2): card 7x slower, stays off
- `VICTORY_PORT_CONSTANTS=1` (`port.rs`) opens the title's 174 MB 32-bit-heap buffer (constants
  ring and skinning output) in place. inplace2 placed nothing: `xmem` splits physical allocations
  into 16 MiB sections (`VICTORY_SECTION_PAGES`, 256 pages; one 6.1 GiB section cost 380 ms a
  second of lock, run ktrun-1). port1run: one section, still `Scattered`: the title
  (FUN_141e86440) maps its five pieces in order D, E, A, B, C and makes its buffer at C.
- One heap over two views is refused (`port::tests::warp_one_heap_over_two_views_side_by_side`).
  Built: pages placed by address when first mapped (`xmem.rs` `Deferred`, `Places`,
  `place_by_address`, `settle`; test `places_follow_the_titles_mapping_by_address`).
- port1run2: placed, picture right; preparing −20 to −27 ms but the card ~28 -> ~215 ms (frame
  218-222 vs 57-60): constants and skinned vertices read over PCIe. Port #1 stays off.

## 2026-11-30 Zero-copy buffer memory: go/no-go probes failed (gp-base, gp-p1, gp-p2)
- P1 FAIL: `VICTORY_CARD_BUFFERS_ONE_MB=100` (the 174 MB 32-bit heap's copy in PC memory, read over
  the bus): card +7 to +10 ms (kill line +3). The memory the CPU writes most is what the GPU reads
  most (shaders read 190-330 MB of it per list; VRAM copies took one list 50.5 -> 4.5 ms, run 75).
- P2 borderline: the title's lists serialized 42.4 ms (213 lists), with overlap ~21-25 ms.
- P3 FAIL: `OpenExistingHeapFromAddress1` over 8 scattered 64 KiB views refused (E_INVALIDARG);
  the first form opens only one allocation (WARP the same). P4 moot: every title pipeline sync
  covers all memory. Plan dropped; copies and write detection stay (for core 1).
- census1 then pointed at constant-buffer tables (95 % of fresh tables), see topics/core1-submit.md.

## 2026-11-30 Per-queue preparation (`VICTORY_PREPARE_QUEUES`): designed, no-go
- One preparing thread per queue kind (direct, compute) and one sender. The send order is easy
  (one host queue and fence; the Lane sends oldest free head first, `behind.rs` `step`; a ticket
  per entry keeps it). The hard part: declarations (`Shadow::writing`) assume no refresh is under
  way; two preparers need per-copy turns (rule T), and both kinds meet on the 174 MB heap.
- Predicted 1-5 ms after discount against a stop rule of 8; only stage 0 (footprints and a
  would-be schedule, run qkinds) was proposed. Overtaken by the what-if (below) and core 2.

## 2026-11-30 What-if: more submitting threads cannot reach 30 fps
- Offline on cp1's timelines: several preparers would shorten the submitting path to 26-39 ms,
  but the process burns ~645 ms CPU a frame (19.4 threads at 30 fps, the CPU has 16). Dropped
  parallel preparation and S3 stage B as roads to 30 fps; pointed at per-draw descriptor
  translation (~120 ms) and so at shaders reading the title's descriptors (core 2).

## 2026-11-30 prof1: where our CPU goes
- Sampled every `victory-*` thread (`VICTORY_TIMELINE_SAMPLE_OURS=1`): 325 ms sampled a frame,
  list translation 181.6, no single function over 11 ms. ~580 ms CPU a frame in release; 30 fps
  needs ~140 ms less. Conclusion: a flat tail of per-draw lookups; cross-frame reuse nil
  (census2). Fed the decision for core 2 (see history/core2.md).

## 2026-11-29 Zero-copy title memory measured (inplace1/2, bar1, dedup1): neither form works
- PC memory opened as a heap (`crate::inplace`, `VICTORY_INPLACE=2;VICTORY_PORT_CONSTANTS=1`): 87
  windows, 416 MB in place; prepare ~54 -> ~30 ms but card 84.7 ms, frame 128.8 ms: shaders read
  those bytes over the bus (26-27 GB/s) every pass. 35 buffers (667 MB) on scattered pages cannot
  be placed; page-pool sections are reserved, the host refuses to open them.
- BAR (bar1): card reads 427 GB/s, CPU writes 16.2 GB/s, CPU reads 902 ns each; mapped above 2^40,
  address not choosable, `VirtualProtect`/write watch refused: cannot be the title's memory (its
  BVH builder needs < 2^40). Good for our own uploads (core 2 uses this).
- Costs by kind (`crate::kinds`): the physical page pool ~30 of ~41 ms. dedup1
  (`kinds::copied_blocks`): a page copied for two views ~88 times a frame (~5 %; one copy per page
  saves 2-5 ms). The cost is how much the title writes (~60 MB of 64 KiB blocks a frame).

## 2026-11-29 Plan for 30 fps: S0-S6, then redrawn as C1-C4 from the critical path
- relsmoke1: frame 61.8 ms, submitting thread 58.1, title's stage 42.6 (waits 19.2 at Present),
  card ~30. Two CPU walls: the submitting thread by half, the title's stage by a quarter.
- S-list: S0 measure, S1 guards without the global lock (`watch::GUARDS` held across
  `VirtualProtect`; 34.8 ms of waits a frame), S2 fewer fan-outs, S3 two-stage submit, S4 copy
  less, S5 our part of the title's stage, S6 the card. Estimated 22-40 ms after all.
- Claimed then: "the processor is not saturated, ~460 ms CPU a frame, 5.8 of 16 threads" (the
  timeline's thread table over-counted 3.6x). Contradicted later: prof1 and the what-if found
  ~580-645 ms a frame in release (topics/core1-submit.md).
- Redrawn at night from cp1: C1 heap round at the title's call, C2 write watch at the call, C3
  S3 Stage B, C4 declare by address + S4 level 2; all four at best −23 ms, not enough alone.

## 2026-11-29 Session (b) toward 30 fps: S0-S5, game time, unlocked (rel-base2 61-64 ms)
- On by default: `VICTORY_GUARD_STRIPES` (S1, stripes1: guard-lock waits 154-198 -> 13-41 ms a
  frame over all threads; submitting thread ~80 -> ~63), `VICTORY_COPY_COMPARE` level 1
  (compare1 −1.08 ± 0.61, 66-69 % of whole pages alike), `VICTORY_GAME_TIME`, `VICTORY_UNLOCKED`.
- Off: `VICTORY_FANOUT_JOIN` (S2, ab1 +1.46 ± 1.92); `VICTORY_VIEWS_ACROSS` (S5, ab3 −0.80, p95
  +8.8); `VICTORY_COPY_COMPARE=2` (s4l2ab1 −2.5 ms submitting, unsafe: a 24 MB copy is card-written
  undeclared at a moving address, upcheck1). `VICTORY_ALIAS_LOG_SETS=1` opt-in (+17.6 ms p99).
- Fixed: a hole told "free" during `UnmapViewOfFile2` re-asked forever (`RECHECK`, `HOLES_TOLD`).
- Why so little moved: targets picked by cost summed over threads, not the critical path (flat:
  ~30 causes of 1-6 ms); 15 s phases with 1-2 pairs cannot show 2-5 ms.

## 2026-11-29 Push refresh (`VICTORY_PUSH_REFRESH`): a large loss, stopped
- Pages pushed into copies at fault/asking time instead of refreshed per submission. pushcheck1
  froze the game (a thread holding a copy's `copied` lock ran a nested `wide_each` that took a
  job for the same copy; fixed in `shadow::wide`: a caller runs only its own jobs, `Fan`).
- pushcheck2: +45 ms a frame, nearly all kernel time on the submitting thread (blocks re-guarded
  at every pass, ~40 MB a frame pushed into copies not read); lost writes (landings beside the
  guards, fixed; the fault handler's store into a guarded block, open). Not merged; patches
  `E:\VictoryRecord\pushA2.patch`, `pushB*.patch`.
- Lesson: copies cost by write detection (guards, faults, `VirtualProtect`); a design must
  re-guard less often than today, not more.

## 2026-11-29 C1: the heaps' records round asked at the title's call (`VICTORY_HEAP_SYNC_AT_CALL`)
- Off by default, in the code. c1ab1: submitting thread +1.07 ± 0.45 ms (32 rounds asked, 1
  used: almost every submission is a part behind a memory-value wait and asks anew). Level 2
  (c1ab2-4: waits met by our flights keep the round; landed values count as ours; gate at send)
  −0.31, −0.26, +0.15 ms. Needs a gate per queue and dependency, not global. Stop rule (≥ 3 ms)
  not met.
- Same day: joinab1 confirmed `VICTORY_JOIN_PARTS=8` (−2.85 ± 0.64 ms on the submitting thread);
  rel-c1 60.5 ms; `VICTORY_WATCH_KNOWN` not A/B-able (refused askings cheap).

## 2026-11-29 Unattended A/B session (perfab1, perfab2, relsmoke1)
- Kept: `VICTORY_CARD_PENDING` (on; `shadow.rs` `TOUCHED`, `card_dirty` takes only copies touched
  since the last submission; test `shadow::pending_tests`): card copies −1.82 ± 0.07 ms, 18/18
  pairs; frame −0.33 ± 0.37 (not shown).
- Removed (no gain): `VICTORY_WIDE_HELP`, `VICTORY_LONGEST_FIRST`, `VICTORY_AHEAD_FAST`,
  `VICTORY_KEEP_REF`. `VICTORY_HOT_PAGES=2` a loss: +10.57 ± 0.40 ms (refreshes +8.5, card copies
  +6.9); stays off.
- Found: the 174 MB geometry pool's copy refreshed ~13.6 times a frame; the longest refreshes
  wait for the guards' lock held across `VirtualProtect` (-> S1 guard stripes). relsmoke1 (release,
  defaults): 61.4 ms median.

## 2026-11-29 cp1: the submitting thread's critical path
- Refreshes 23.4 ms and the heaps' records wait 8.4 ms (new: 0.9 in an older run; S1 removed
  the waits in front of it) are half of the ~61 ms path. Title's stage ~36 ms, ~5 over budget.
  See topics/core1-submit.md.

## 2026-11-28 Frame time toward 30 fps: 56.5 -> 52 ms (release, rel-before2 / rel-after2)
- In-run A/B (gameplay phases only; cutscene draws swing). Kept: `VICTORY_THIN_FEWER_N=5` (5 list
  threads, −1.6 ms, default); `VICTORY_HEAP_SYNC_EARLY=1` (heap-record rounds every 1 ms, −2.3 ms
  with 5 list threads; the submitting thread's wait 6-11 -> 0.5 ms). Dropped: `VICTORY_CARD_AWAKE`
  (off better 9/9), `VICTORY_STREAM_LOW`, `VICTORY_WIDE_MORE` (no gain), list threads above normal
  (worse).
- Helper threads above normal gave −3 ms, then the PC bluescreened (0x10E) with list threads,
  relay and helpers raised on a saturated CPU: priorities are never raised again.
- Trap: Probe-Save stops only processes named `victory`; a runner under another name kept running
  behind the next run (two games on one card).

## 2026-11-28 The defrag program's card cost and the stutter's causes
- Card: `02384a60fda6f2d0` (`CS_DefragHeap_ComputeRelocations`) 21.1 ms a frame from wave64 pair
  meetings; v3 (first lane adds and polls) 17.3; v4 twin lanes 1.61-1.67 ms (see
  history/shaders.md). Release: ~4 ms a frame; the card no longer the wall (busy ~44 -> ~28.5 ms).
- Stutter (offline from dlssg2, wide6, bars1): frame generation's one-frame offs, pipelines at first
  use, new places streaming in (texture-by-index pass up to 250-750 ms). Added
  `VICTORY_FRAME_PACE`, `VICTORY_DLSSG_RETAIN` (on), `VICTORY_DLSSG_HOLD`,
  `VICTORY_PIPELINE_WAIT_PLAY_MS`, `VICTORY_PIPELINE_STEAL`.

## 2026-11-25 What the RX 7900 XTX line learned (280 -> 46-65 ms)
- i9-12900K, 7900 XTX, 1440p, Series X profile. Gains in order of size: draws' table records left
  to the draws (280 -> ~124 ms); hash passes over card copies 64 threads a piece (card 79 -> 66);
  preparing on its own thread with refreshes and records spread (103 -> 75); `VICTORY_THIN` (75 ->
  68); joined submissions, card steps, textures ahead (68 -> ~63); AVX2 compares of title bytes
  under shader writes (14 -> 4-7 ms); stores into guarded memory looked at first (69 -> ~6 ms of
  thread time).
- On the water (55 ms): preparing thread 48 ms (the wall), card ~41 ms busy; 36,000 list calls
  (230 ms over 8 threads; street chase 67,000 / 430 ms); 16 MB landed a frame.
- Every large cost is noticing title writes, noticing shader writes, moving them, or waiting.

## 2026-11-25 What the RX 7900 XTX line found not worth it
- Not worth it: unordered early pipelines for all (AMD compiler crashed); Series S profile,
  smaller textures, a second drawing queue, `ASYNC_SUBMIT` off; mapping pages on 16 threads;
  `VICTORY_SHADER_OPT=127`; wave sizes, FMAs, fast reciprocals (< 0.1 ms each);
  `VICTORY_RDNA_FLOAT` 0.8 ms; native console shader code (driver takes no raw code);
  `VICTORY_PANEL` costs (F3 shows it).
- Upstream compared (Marvisak, fxceless, DexNom, Belobug, ZJOU): see topics/upstream.md.

## 2026-11-25 Residency, staging and out-of-memory fixes (the `pareto-residency` build)
- From the pre-fork bug journal. Staging capped under pressure (16 MiB/frame, 32 on limited RAM);
  pools back off growth 500 ms after a failed block creation (it fixed E_OUTOFMEMORY then a Rust
  abort: 135 s, 0 OOM); texture sweep checks commit at most every 32 ms, prefetch deferred below
  4 GiB (bake 2 GiB). Median 64.2 -> 54.3 ms. Later: mild pressure vs `critical_commit()`
  (< 1536 MiB) split (`residency.rs`, `texture/ahead.rs`, `pool.rs`); bake uploads on a synchronous
  host list (`BAKE_UPLOAD`); `VICTORY_INDIRECT_REST=0` default.
- Reverted: propagating aliased view maps into `REMAPPED` with wider bake lookahead (2-4 GiB bake
  truncations, face-mask regression).
- Wave32: `resource::Tracer` dropped `lanes.guards` when pruning join edges, so
  `CS_AlphTransmissionPrefilterMip` was dropped (black squares in eyes/transmission); fixed.
