# History: core 2 page sync, arena pages and read-back

Newest first. One entry per item. Grep before trying something.

## 2026-12-04 C2PACE round 7: every re-guard after the sends (LATE_GUARDS), off; the kernel's calls counted
- check3 (157-248 s): a pass ~692 settled kernel pages, ~602 guard faults; write watch 4.04 ms
  over 50 chunks, guards 3.94 ms. With the late work the pass's `VirtualProtect`s are those pages,
  faulted alias pages and quiet hot pages (code).
- `VICTORY_CORE2_LATE_GUARDS=1` leaves them to the late work. Bench beside 12 busy threads: the
  pass 30.42 → 29.80 ms (guards 8.79 → 6.61), the late work 12.43 → 19.31 ms (its protections
  11.24 → 15.66): left off. Joining protections saves < 0.1 ms (bench); the write watch's cost is
  its walk (2.46 ms for 48 chunks, 0.48 ms for the set's 77 blocks): next lever, asking only the
  set's blocks. Line "the kernel's calls" (runlog `kc_*`). (bench; run open)

## 2026-12-04 C2RTFX: the title's read-back buffers (smoke flicker lead), measured
- The user: shadows and smoke flicker, the water's edge wrong while moving (core 2, RT on).
- Ruled out by benchshot1's own counters: textures filled by card copies or shader buffer writes
  read stale within a frame (`mk_copy` 0, `mk_shader` 0-0.5 a point); views over card-written
  textures with no alias (`c2_unaliased_views` 0); frame generation (off under core 2).
- Read in the title: the GPU particles' emitter bounds and alive counts come back through a placed
  buffer the title `Map`s (DEFAULT here); core 2 lands shader writes nowhere, so the CPU culls
  emitters by bytes the card never gave it (inferred). Now: line "... outside READBACK heaps
  (C2RTFX)" compares, `VICTORY_CORE2_MAP_LAND=1` (off) lands. (test; run open)
## 2026-12-04 C2GEO round 4: cables read from code; pool pages given again under work in flight
- The title's cables are ordinary streamed drawables ("cable" draw technique, FUN_14570a160),
  drawn by `MSNC_VS_Cable_*_Wrapped`: positions (float3 or 2_10_10_10) and 8_8_8_8 weights pulled
  from a root vertex view, a world matrix from a per-draw constant buffer, wind from `v_sin`. No
  curve is built from end points, so a stale or zero position, weight or matrix would fling a cable.
- Found in the code: arena pool pages go back with no fence (`free_page`) and are zeroed or refilled at
  once (`give`), while the tile's unmapping is queued behind lists already sent. Added the count
  (`c2_given_in_flight`/`_zeroed`, runlog `gr_*`); no run yet, no fix built.

## 2026-12-04 C2GEO round 3: core2geo3, evening holds; the card writes the pool pages after it
- core2geo3 (key-lento route/circle, shots clean, no fault seen), medians a 5 s: of 246k dwords
  the card's side changed after evening, 31.6k the CPU never wrote (only the card can have);
  title zero 195k; CPU writes not put 86.5 dwords on 1.5 pages against 40.9k written. Pages: a
  CPU header (~0x140-0x1a8 bytes) then a body only the card holds (small ints, 0x0000_1xxx).
- Inferred: the geometry page check's "title zero" class is this card output, not a stale CPU write.
- The "not put" figure could be the card writing a byte back: round 3 splits it (MISSED vs the
  card's write back) and counts the card's changes between looks. No fix built.

## 2026-12-04 C2GEO: the evened-page watch (measurement for the stretched geometry and flung cables)
- probe1's geometry check: fresh mesh root views differ mostly as the title's zero where the card
  has data (184 s: 24,787 dwords against 84), CPU-window view read-only, NO CARD WRITE OF OURS
  KNOWN; every CPU-window view was evened (`c2_alias_evened` = `c2_alias_views` = 111,989). Inferred:
  a cable's per-vertex wind weight left non-zero where the title has 0 flings it up (z gets
  `(sin² + sin²) × weight`), matching benchshot1's shots; unconfirmed.
- Added `VICTORY_CORE2_EVEN_WATCH` (`core2/evenwatch.rs`): evened pages looked at again later,
  dwords split into the card's side changed after evening and CPU writes not put. No fix built.

## 2026-12-03 C2PIC: core2geo2, the stretched geometry is not a CPU write the card lacks
- core2geo2 (the faults on screen): every still-differing fresh geometry page had its CPU-window
  view read-only, MISSED 0; "lacking" pages are mostly title-zero pages (the card's, over the pool
  page's dead CPU bytes), put-later pages are mesh pipelines' streamed root views. No fix built.
- Added: the card's writes of sent lists (`card_writes`) split still-differing pages ("NO CARD
  WRITE OF OURS KNOWN"); runlog `named`. `VICTORY_CORE2_HELD_SEEN` on by default.

## 2026-12-03 C2PIC: core2geo1's fresh geometry still differing, not yet named (measurement round 2)
- core2geo1 (drive; cables stretching, walls across the screen): 24-128 fresh geometry pages a
  window still differ a pass later, MISSED 0; the class "no snapshot" says nothing for CPU-window
  pages (their snapshots go after each pass). The check looked at the pass after the bind, not
  the pass that sends it, read root views 64 KiB past their resource into placed textures, and
  took the random samples' time (0 tiles in the world).
- Now: looked at at the sync of the sending pass, cut to the placed resource, dwords by direction,
  the CPU view's state (read-only: every write diffed), half the budget at most; runlog `pg_*`
  (the geometry line used to be parsed as a page check sample). No fix: none is named yet.

## 2026-12-02 C2MM: the general heap bounds the last root view; REACH_POOL on; reach looked up less
- Runs core2mm1/core2mm2: with `VICTORY_CORE2_REACH_POOL` no miss, unbounded RT 7,902 → 0, roots
  past any bound 29,580 → 89, all from one draw ([vertex 8157a974717876a9]) in the title's general
  heap (0xd00000000, 1,172 MiB, object 0x1471c1560). Its reach has no translator bound (offsets
  from the view's own header words times the instance).
- Built: REACH_POOL on by default; `pool_block` asks the general heap's own size function (slot 9,
  0x144ffe1b0) for the block that begins at the address (census: "the title's heap asked ...").
  Recorders keep ranges found not write-watched until `Syncer::watch` (core2rt3: 96 % of 6,600
  look-ups a frame, "read-set reach" 9.63 ms on indirect executions). Card tests; no run yet.

## 2026-12-02 C2MM: the title's memory map, and the title's pool blocks
- Branch `worktree-agent-ad38c67bb9d68e726`. Run core2rt1 put every unbounded ray-tracing address
  and root view in one 2.1 GiB allocation (the garlic pool): the title cuts its pools itself.
- Built: `core2::memmap` (allocations, blocks, placements by address; always under core 2, logged
  and checked against the window, heap, notes, uploads and HLE counts with
  `VICTORY_CORE2_MEMORY_MAP=1`); the checks line's "GPU touches outside the arena"; the title's
  pool allocator hooked through its function table (`titlepools`) and `VICTORY_CORE2_REACH_POOL`
  bounding the read set by pool block; the reach census says where the unbounded lie.
- Card tests pass; no game run yet.

## 2026-12-02 Docs audit: the title reads a fence's value from memory
- topics/core2-sync.md "One pass a frame" said this was not seen. The frame pacing
  (FUN_142474740 via FUN_144fb0ad0, call at 0x144fb0aec) takes the fence value's address from
  the fence's slot 0x60 and polls it in a `Sleep(0)` loop; C2Q3's take-along
  (`VICTORY_CORE2_TAKE_ALONG`) is the answer, as fifo.rs says.
- C2V5d's placement was marked "unverified in game": core2v5d confirms it (drops "an address
  outside the arena" 1.0 to 0, `c2_xmem_held_mb` 72).

## 2026-12-02 C2RS: the card-read set safe by construction, on, and with the builder on
- Branch `worktree-agent-ad38c67bb9d68e726` (c4da7a0, 39be61f, 2b6ceca). The translator
  reports each program's reach (`core2-v3`); programs the set cannot hold make their pass put every
  write (counted); root views to their bound or allocation (`VICTORY_CORE2_ROOT_REACH_MB`, replaces
  `VICTORY_CORE2_ROOT_EXTENT`); the page check budgeted at 0.5 ms a pass and sampling the set's
  long ranges. With the builder on, dispatches' named addresses give their allocations, packed
  structures and triangle descriptions' buffers (`VICTORY_CORE2_RT_REACH_MB`). The line "core 2
  reach census" measures each claim in the run. Card tests pass; no game run yet.

## 2026-12-02 C2V5d: committed resources and heaps in the arena
- Branch `worktree-agent-a5074ebb57c76a0cf`. Cause of core2v5c's memory outside the arena: the
  title's `XMemAlloc` hook hands every allocator id to `XMemAllocDefault` (the old topic text said
  the hooks kept it away), so every committed resource, heap and unplaced descriptor heap was host
  heap: the hair's upload buffers (copies dropped, ~5 a frame), the exposure's read-back buffers
  (92 MB of `Map` lands with no arena page), views of committed buffers.
- Built: `core2::heap` (graphics memory types → window memory, noted protection), `CreateHeap`
  and shader-visible descriptor heaps through the allocator; logs name the address's allocation.
  Card test `committed_resources_and_heaps_lie_in_the_arena_and_their_copies_are_made`.

## 2026-12-02 Run core2rs: read set applied + mid pass 50 %
- Result: 23.3 fps in the world (frames 37-39 ms median), `C` 44-46 ms, but the user saw swings
  to 10-16 fps (longest 93 ms) and the page check found STILL DIFFERING pages under the set
  (committed window 16-96 pages a sample, the card's zero where the title has data).
- Not made default; handed back to C2K (drops; split the page check by the set).

## 2026-12-02 C2K: late work, the card-read set, mid-frame passes
- Branch `worktree-agent-ab865ad7e3c394399`, merged b8c073a. Late work on by default (pass at the
  present 42.3 → 26.6 ms in the benchmark; 6.6 ms with the set applied at ~15 %). Read set measured
  in every build, applied with `VICTORY_CORE2_READ_SET=1`; mid passes `VICTORY_CORE2_MID_PASS`.
- core2late (defaults): 18.7 fps, `C` 72.3 (waiting for its pass 12.1-12.6), page check clean.

## 2026-12-02 C2S2: the sync during loading
- Branch `worktree-agent-adee79cd541dacf5f`. core2q's loading screen at 1-2 fps: one pass up to
  1,232 ms, diffs 1,184.6 ms over 146,208 pages (109,282 hot). Cause: DirectStorage notices made
  the streaming window's pages hot for ~8 s each (a loop), plus quadratic list walks and four
  locks a page.
- Built: `VICTORY_CORE2_KERNEL_CLOSE` (on), lookups by page, one lock for many pages. Benchmark a
  pass 918 → 9.3 ms (beside busy threads 1,836 → 22.4).
- Also fixed by C2B: a run of faulted pages over two side-by-side views was refused whole by
  `VirtualProtect` (test `faulted_pages_of_side_by_side_views_are_guarded_again`).

## 2026-12-02 C2D: cheaper diffs (one pass a frame, hash, pinned pages, overlap)
- Branch `worktree-agent-ac3dc25b8153d49a1`. core2m: sync thread 59.9 ms busy of 64.8 ms in two
  passes; write watch 8.6 ms for 20,600 pages: the cost is the reset's TLB-flush IPIs beside busy
  threads (~0.4 µs a written page), not GB asked.
- Built (all on): `VICTORY_CORE2_ONE_PASS`, `VICTORY_CORE2_DIFF_HASH`, `VICTORY_CORE2_WATCH_PIN`,
  `VICTORY_CORE2_SYNC_OVERLAP`. Benchmark beside busy threads: 66.7-78.0 → 21.7-23.9 ms a frame.
- Two passes a frame with hash and pin gain little (pages written once a frame are not named
  twice in a row).

## 2026-12-02 C2Y: the seal (exact sources with an asynchronous sync thread)
- Branch `worktree-agent-a41103168ec9a0714`. core2xchk (check + cached exact): 688 covered pages
  found written a pass, 13.7 told by no exact range; mostly the check's own timing, but one real
  gap: a ring range drained before its thread wrote it was never put while covered.
- Built: `crate::ring::seal` at every core 2 list method (`VICTORY_CORE2_SEAL`, on); the check
  now counts MISSED lines after the next submission's pass. Each ring range now put ~once (was 3x).
- Found: +0x4fb05b8 and +0x5244e6d are free lists in cached garlic never written back, so
  `VICTORY_CORE2_CACHED_EXACT` stays off.

## 2026-12-02 C2X: more exact sources (self-drain, covers, check)
- Branch `worktree-agent-a5de03d129f2ab227`. core2k: a synced pass diffs ~16,900 pages (7,967
  put nothing), 12.7 ms; write watch 9.0 ms; 2,236 guard faults a frame. The ring went back to the
  guards at ~60 s (a lane over 16,384 ranges): ~700 faults a frame more.
- Built: `VICTORY_RING_SELF_DRAIN` (on), covers, `VICTORY_CORE2_EXACT_CHECK`,
  `VICTORY_CORE2_CACHED_EXACT` (off). The general heap's write-watched pages need the diff (no
  exact source); a card-read set is the way (became C2K).

## 2026-12-02 C2T: sync thread second pass (submit and present threads, chunks)
- Branch `worktree-agent-a1494606f3ce8f05e`. Cause (core2idred): one pass a frame, synced pass
  49.6-60.7 ms then its calls 38-53 ms on the same thread; the finisher's lock on the sending path
  (landing >256 KiB waited for the whole host queue: 55-66 ms a frame); the present through core
  1's `submit`; `Textures::head` scanning ~56,000 textures. core2i hung (`DXGI_ERROR_DEVICE_HUNG`,
  one submission 13 s, unnamed).
- Built: submit thread, present thread, `Lander::own`, the textures' dirty list and `RwLock`
  registry, write watch in 32 MiB chunks, SSE2 diffs, DRED in every build.
- Benchmark at core2idred's load: a pass 16.5 → ~15.2 ms; diffs bound by memory (~11 ms for
  ~36,000 pages whatever the threads). Next: exact sources for the rewritten pages.

## 2026-12-02 W1: the sync thread (hot pages, cold ranges, persistent workers)
- Branch `worktree-agent-a33c28ed979455a17`. Cause: page sync at every `ExecuteCommandLists`;
  core2f ~38 points a frame at 8.7-8.9 ms; core2g 72-82 points a frame, page sync 797-884 ms of
  884-1014 ms frames (write watch and guards ~6.6 ms a point; ~88,000 guard faults a frame).
- Built: one sync per pass of a thread (`core2/fifo.rs`), hot guard pages, cold ranges, seven
  persistent workers. Benchmark (4.5 GiB watched): a pass 5.63 → 0.50 ms with unwritten ranges
  cold; title threads pay 3.3 µs a submission.
- Kept (default on): `VICTORY_CORE2_SYNC_THREAD`, `VICTORY_CORE2_HOT_PAGES`, `VICTORY_CORE2_COLD`.

## 2026-12-02 Page sync per submission: ~8-9 ms each (run core2f)
- `GetWriteWatch` ~1 ms per GiB watched whatever is dirty (4.5 GiB: 4.2-5.2 ms; threads do not
  help). Core 2 watched 4,617 MB: ~4.5 ms of each point, ~170 ms a frame at 38 points.
- Led to the sync thread (one sync per pass) and cold ranges.

## 2026-12-01 W1 as built: placement, arena, page sync, readback
- Branch `worktree-agent-a6fe1d6f7b57010c0`; tests on the card (13 `core2::` + 6 `ring::`).
- Window 56 GiB from 28 GiB (fourteen 4 GiB buffers; 40 GiB was too few: pullhot1 and bandfix3
  asked 37.2 GiB in their first seconds). Pool of 1 GiB GPU-upload heaps.
- Offline: arena writes 20.6-21.4 GB/s; P0-2's write-watch volume diffed in 1.1-1.6 ms on 4
  threads; 75 MB exact ranges 4.4 ms; guard fault 3.7 µs. Against core 1's a0: copies up
  41-52 ms, merges 99 ms, landing 72 ms a frame.
- Left then: W3's visibility point and `after_flight` callers; core 1's guards still ran under
  core 2 (its handler took writes first, so core 1's copies went stale).
