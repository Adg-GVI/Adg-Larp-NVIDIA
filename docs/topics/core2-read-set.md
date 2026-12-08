# Core 2: the card-read set (C2K, C2RS; `VICTORY_CORE2_READ_SET`, on)

Which title pages the card may read, so the page sync can leave the rest of the write-watched
memory out ([core2-sync.md](core2-sync.md) "Page sync"). Code: `core2/sync/readset.rs`,
`core2/list.rs` (`note_reads`, `reach_around`), `core2/rtreach.rs`, `core2/pagecheck.rs`.

## What the set holds and how it is applied

- A bitmap of 4 KiB pages per 4 GiB, set by every source that hands the card an address
  (records, root views, vertex/index views, indirect arguments and counts, copy sources, detiled
  textures, our memory); the low 4 GiB always; pages leave with their memory. Measured in every
  build (timing line; line "core 2 card-read set" every 5 s). (code sync/readset.rs)
- Applied: write-watched pages outside it are owed, not diffed (`Syncer::left_out`); blocks with
  only such pages are not reset, chunks without set pages not asked. A page entering it is diffed
  at the next pass before it sends (no snapshot: against zeros). Unwatched memory is never left
  out. (code sync.rs `left_out`; run core2rs)

## Reach from the translator

- `core2::Reach` (`Lowered::reach`, kept in `Shader::reach` while lowering; cache `core2-v3`,
  trailer `RCH1`): each root view's bound or none, reads by computed or loaded address, structure
  walks. (code emit/core2.rs, list.rs)
- `Recorder::note_reads` (at each root flush): a bounded root view to its end; an unbounded one,
  its allocation up to `VICTORY_CORE2_ROOT_REACH_MB` (64; `reach_around`, clipped to its 4 GiB
  unit). Anything else is the recording's `Unread` kind (by address, root past its allocation, no
  known reach): its pass puts every CPU write (`at_submission_putting`), counted, timed and named
  in the line. (code list.rs)
- The allocation is the title's own block where it has one (`VICTORY_CORE2_REACH_POOL`, on: its
  pool allocator's blocks and its general heap's; [core2-memory-map.md](core2-memory-map.md)
  "Inside the title's pools").
- A recorder keeps the last four allocations it gave (until a forget) and the last four ranges it
  found not write-watched (until `Syncer::watch` watches memory anew, `sync::card_watches`): a
  root view there is not looked up again. Run core2rt3: "read-set reach" 9.63 ms a frame on 7,660
  indirect executions, 96 % of the look-ups (~6,600 a frame) in memory not watched, each through
  the window's, the page sync's and the census's locks. (run core2rt3; code list.rs `unwatched_seen`;
  test a_root_view_in_memory_not_watched_is_looked_up_again_once_memory_is_watched) The census's
  root views count look-ups only.

## Ray tracing with the builder on

- `core2/rtreach.rs`. Builder stages and walks read by loaded addresses. Inferred from the title's
  code and core 1's `memory.rs` (unverified in game): each such address is named by a dispatch's
  arguments or written by the card (structures, instance nodes, scratch); descriptions sit in
  upload memory (ours, in the set); the streaming pool is not write-watched. Title calls:
  Build...Batched2X 0x140fe4e50 / 0x142490110, Rehydrate...Batched2X 0x142490a20, Copy
  0x140bd96a0. (title 0x140fe4e50, 0x142490a20; the inference: unverified)
- So, once a recording, every title address in root views and root constants (pairs low ≥
  0x10000 / high 1..=0xFF; the builder's 256-byte-unit singles) gives: a packed structure's length
  (header version 6, 0x8102: rehydration's source), else its write-watched allocation up to
  `VICTORY_CORE2_RT_REACH_MB` (1024). Builder stages add the buffers the triangle descriptions
  there name, and the structure-looking words of the upload memory there that point outside the
  set (their allocation). Watched memory with no allocation or past the bound: the whole-write pass
  (kind "ray tracing naming write-watched memory with no bound"). (code rtreach.rs)
- Across recordings (C2V5, `rtreach::recent`, `VICTORY_CORE2_RT_RECENT`, on; `0` off): an address
  given in the last 64 frames by the same kind of program (builder or walk), with the set
  forgetting nothing since (`sync::read_set_forgets`), is not given again: its pages are in the
  set. Not upload memory (its blocks are handed out again), nor an address that held triangle
  descriptions. The reach census and the rt check then count an address once in that time, not
  once a recording. The rt check's tile lookups for one range are kept 16 frames
  (`rtcheck::coverage_recent`). Run core2rt3 spent 5.10 ms a frame on ray tracing's names. (code
  rtreach.rs, rtcheck.rs; test core2::rtreach::recent::tests; run core2rt3 "core 2 list-call
  parts per frame")
- Not read: pointers in instance or non-triangle geometry formats beyond those words; walks the
  ray-query stand-in replaced read by address (by-address passes). Builder off: walks are left to
  the set (`VICTORY_CORE2_WALKS_ALL=1`: the whole-write pass). (code rtreach.rs, list.rs)

## The guard and the census

- **Page check** (`VICTORY_CORE2_PAGE_CHECK=1`): ~0.5 ms of reads a pass; besides ~64 random
  tiles, 16 of the set's latest long ranges (root allocations, RT ranges), counted apart ("STILL
  DIFFERING IN ITS LONG RANGES n (MISSED ... m)", ray tracing's again apart). MISSED must stay 0. (code pagecheck.rs)
  Run core2rt1, every pass putting every write: 92-98 pages still differ "in the set",
  MISSED 0; by class, 53-65 hold zeros in title memory where the arena page has data ("title
  zeros (the card's)") and 31-37 have no snapshot; by place, the GPU-only window and
  physical-page views. (run core2rt1) Read as pages the card wrote (no CPU write to miss): the
  check counts them, not a sync fault. (unverified: core2mm1's named pages carry their
  protection and maker, [core2-memory-map.md](core2-memory-map.md))
- **Reach census** (line "core 2 reach census", every build; `rtreach::census_line`; runlog
  `rc_*`): ray tracing's named addresses by how given, program, route and place (allocation, MiB,
  watched); upload words that look like structure addresses by class (ours, unwatched, in the set,
  OUTSIDE); root views read at computed offsets by program. Each part is checked against its whole
  ("DOES NOT ADD UP"). (code rtreach.rs)

### The page check's geometry (C2PIC)

- With the page check on, every vertex buffer, index buffer and graphics root view at an address
  above 4 GiB not bound for 300 frames is **fresh** (`pagecheck::geometry`, from the list's
  setters and `Recorder::note_reads`), kept by the recording (`HostPair::geom`) and handed to the
  check by the pass that sends it (`pagecheck::sending`, `fifo::run`; 1,024 kept of each kind, the
  newest first; those not looked at by the next pass dropped, counted). At the end of that pass's
  sync, before its sends, up to six ranges (vertex and index buffers first, two places for root
  views; at most half the check's 0.5 ms) are compared page by page: their first 64 KiB and a
  random 64 KiB past that, cut to the placed resource the range starts in (a root view's 64 KiB
  is a guess; pages of another placed resource counted and skipped). A page that differs is looked
  at a pass later: written meanwhile, **put a pass later** (the card would have drawn other
  bytes), or **still differing**, with the samples' classes, the dwords by direction (the card's
  zero where the title has data, the title's zero, both non-zero), and the CPU's view of the page
  now: none outside the arena, a CPU-window view still read-only (every CPU write through it
  diffed), or open. Line "core 2 page check, geometry bound fresh", every 5 s, with up to 12 pages
  named (buffer, first frame, pipeline, place, how writes are found, the memory map's placement);
  self-checks: differing at first look = written + put + still + gone + waiting since the start,
  and still differing = the sum by view and the sum by the card's writes ("adds up"); runlog
  `pg_*`, `named <tag> "geometry bound fresh" <regex>` for the named pages. Still differing pages
  are split by whether a list sent lately wrote them on the card (`pagecheck::card_writes` from
  `fifo::run`: copies, value writes, unordered access buffer views of tables; not root views or
  raw windows a program writes through): "NO CARD WRITE OF OURS KNOWN". (test the_page_check_looks_at_geometry_bound_fresh)
- **No snapshot is normal for CPU-window pages**: their snapshots go after each pass (core2-sync.md
  "Views outside the arena"), so the class does not say "never put" there; the direction and the
  view do. A read-only view with the card's zero where the title has data is a put the sync lost;
  the title's zero where the card has data is the card's (or a resource's dead bytes).
- **core2geo1** (drive, user saw cables stretching and walls across the screen; line as of 84fe034):
  fresh ranges 1,661 a window (1,099 dropped), looked at 169, still differing 68 [24-128], put a
  pass later 2 [0-15], MISSED 0, adds up yes; most named pages are mesh pipelines' root views in
  the GPU-only window with a CPU-window view, several inside placed textures past the view's
  start. The random samples found no time left (0 tiles after the world began). (run core2geo1)
- **core2geo2** (drive, b05eeeb; cables still stretched, dark walls across the sky, stripes on the
  verge): still differing 41.5 a window, every one with its CPU-window view read-only (every CPU
  write diffed), MISSED 0; dwords title zero 16,260, both non-zero 3,277, card zero 32.5; pages
  lacking title data 4 [0-18], each a page mostly title zero (e.g. 12 of 916 dwords); put a pass
  later 0 [0-7], all mesh pipelines' root views in the GPU-only window; the vertex and index
  buffers named differ outside their bytes or are card-written. Read (inferred): the card fills
  the mesh pipelines' streamed pages, the CPU's side holds the pool page's dead bytes; no CPU
  write the card lacks is named. (run core2geo2)

## Stretched geometry (C2GEO, `core2/stretch.rs`, `VICTORY_CORE2_STRETCH`)

- `MS_VS_Transform` (`dxc_xs -dumpbin` of `_0c91b99b`) puts a vertex at an unsigned integer times
  a scale plus an offset per axis, both from its stream header (16 bits: 0x78/0x68; 24 bits:
  0x74/0x64 and 0x70/0x60; 0x6c orders the axes), then through the object matrix (table at user
  SGPR 9; `_0c91b99b`'s at entry 0x80: rows x, y, z, translation, three words read of each, the
  fourth never). Whatever a vertex's own bytes hold, it stays in the header's box: a draw far
  past its mesh (check5's blue bands up from the round downtown towers) needs the header's scale
  or the matrix past it. Skinned members (`TransformSkinD`) move vertices by bones as well, past
  the box. (code stretch.rs)
- The members read the header alike but keep the matrix and the view at entries of their own
  (`dxc_xs -dumpbin` of nine): `_PositionOnly` 0x40 / 0x60, `TransformLit` 0xc0 / 0x100,
  `Transform_eb34a03f` and `TransformTransmission` 0xa0 / 0xe0, `TransformD` and `TransformSkinD`
  0xe0 / 0x120 (`TransformD` in one 16-dword load), `TransformSilhouette` 0x20 / 0x40;
  `_deferred_instanced` reads 16 dwords at an instance's offset. `layout_of` finds both in a
  program's code: the record whose first 0x40 bytes it loads as whole rows (16-byte aligned,
  whole rows; `TransformSkinD`'s entry 0x20 is a constant buffer read at 0x24), the record whose
  16 dwords at 0x160 it loads at once. Before round 10 only entry 0x80 counted: check10 named 56
  pipelines "not of the layout", all of these. (test a_program_gives_its_own_layout)
- `VICTORY_CORE2_STRETCH=1` measures each distinct (stream, table) draw of the family at
  submission: the box, the matrix's columns, the world extent, and whether the card's copy of the
  header or matrix differs. Each family pipeline is named once ("a named mesh program's layout":
  program, matrix and view entries, skinned) or as "not of the layout" (what it lacks). Of the
  draws, headers (order word 0-2, finite scales and offsets) and matrices (the 12 words read
  finite, columns 1e-6 to 1e6 long, translation within 100,000) that do not decode count apart
  as "not decoded", by why, the first four a window told with their words: check7's "largest"
  (order word 1,094,067,022, boxes of inf, a "matrix" ffff0000-ffff000f) were such. Before round
  10 all 16 words had to be finite. Instanced members' matrices count apart, not measured.
  (test only_headers_and_matrices_of_the_kind_decode)
- The screen each decoded draw can reach: clip i = v[i] x + v[4+i] y + v[8+i] z + v[12+i] with v
  the 16 dwords at 0x160 of the buffer at the view entry (`dxc_xs -dumpbin`, exported as pos0),
  so the header's box through the matrix and that view bounds every pixel of the draw (`cover`;
  the eye's plane cuts boxes reaching behind the eye). Measured through title memory and through
  the card's copies; the census counts draws covering a quarter or more, those only the card's
  copies make that wide, views whose card copy differs; "core 2 stretch: the window's widest
  draws into colour targets" and "... depth only (the shadow maps')" name the four widest uncut
  (targets, world box, eye, rectangle). (test a_box_covers_the_screen_its_corners_give)
- A recycled recording clears its draws (before round 9 it sent its old ones again: check9 counted
  45-62 million a window, headers from reused memory).
- Line "core 2 stretch census" (5 s, the largest decoded draw; every count of a draw falls in one
  window, self-check "DOES NOT ADD UP"); the first 32 draws past 4,096 (object) or 8,192 (world)
  "core 2 stretch: a draw past its box"; the first 16 decoded draws whose card copy differs
  "core 2 stretch: a decoded draw whose card copy differs" with each word, title against card.
- Odd draws, a trigger for faults that come and go (a shot shows one, the log names it): the
  card's copies widen the draw by a tenth of the screen or more; into colour targets, a box
  covering a quarter while its nearest point is three times its largest side from the eye (a
  perspective view cannot do that); an axis column longer than 16 (a caster stretched past its
  mesh). Each told at once, at most four a window: "core 2 stretch: an odd draw" with reasons,
  program and the draw's text. Census fields `sx_odd`, `sx_odd_card`, `sx_odd_far`,
  `sx_odd_scale`; matrices `sx_m_other_entry`, `sx_m_instanced`, `sx_m_w_only`, `sx_m_nan`,
  `sx_m_axis`, `sx_m_far`. (test the_eye_is_as_far_from_a_box_as_its_nearest_point)
- **Cables** (`core2/cables.rs`, `VICTORY_CORE2_CABLES=1`: `MSNC_VS_Cable`; C2GEO round 12): outside
  the family. `dxc_xs -dumpbin` of `_da99eb95` and `_268cf7a5` (primitive shaders): positions are
  three floats at the stream's dword 0 offset and stride (no header box); the index buffer (the
  table's first record read at dword 0: deferred 0x20, forward 0x60) holds meshlets of up to 128
  vertices, u16 indices; matrix (0x60 / 0xa0) as the family's; views at 0x160 and 0x1a0 of the next
  record. The vertex moves sideways by its radius or a least width in pixels times its depth,
  whichever is larger, so a vertex far from its cable draws a bar of one width (check15's Key Lento
  aerial, roof to the screen's top). Each sampled distinct draw's vertices are read through title
  memory and the card's copies: height span (under 20 m, 20-100, 100 and more), vertices past
  16,384 or not finite, card copies differing (indices, header, vertices, matrix). The index
  buffer is read as the program reads it: header, the counted meshlets' descriptors (the first
  8192), and only the list bytes they reach; a part title memory will not give comes from the
  card's copy (counted). Every refusal has its class (table, records, index header, descriptors,
  list, stream header, stride, vertex span, matrix), the first four of each told as "core 2
  cables: a draw refused" with the record's words. At most 512 draws a 5 s window, every
  `ceil(last window's distinct / 512)`-th new one (4096 cost check18 ~200 ms frames). Line "core
  2 cable census" (runlog `cb_*`, adding up; the parts read only through the card by part,
  `cb_co_*`); odd draws (100 m of height or a far vertex) "core 2 cables: an odd draw", once a
  stream, with the furthest vertex, title and card, the stream's five field words, the vertex's
  address, page and raw bytes (as read, the card's, title memory's), its neighbours, the fields
  whose arrays reach it, and the descriptor and lanes naming it. The program builds the stream's
  buffer descriptor itself (0xffffffff records): no position read is clamped, so a vertex's bytes
  are drawn as they lie. Check18: vertices of `_da99eb95` with x and y no floats and z among the
  cable's heights (`cb_odd_xy`), cause not yet found. Check21: the index buffers, stream headers
  and vertices are read only through the card (`cb_co_*` 512 of 512), so a GPU pass or a copy
  writes them. Each stream's first draw and every draw of a stream once odd are measured besides
  the sampling (`cb_by_new_stream`, `cb_by_odd_stream`); odd draws and eight good streams are
  told with their writers (our newest unordered access buffer view, copy with its source's
  title bytes, compute root view over the vertex). (tests core2::cables)

## The set while moving (C2PACE round 12; run check11, builder on)

- **Why it is not applied** (measured, check11's 5 s windows): applied + "not applied to put every
  write" = 100 % in every window (median 69 / 31). Of the draws and dispatches that need it, ray
  tracing naming write-watched memory with no bound is the only kind above 0.0 a frame in every
  window; their programs `compute f6e47efa50226beb` (most), `compute 6f6a359d1166bb27`. The reach
  census puts every one of the run's 2,195 unbounded addresses in one allocation: the title's
  general heap at 0xd00000000 (1,172 MiB, write-watched; `VICTORY_CORE2_RT_REACH_MB` 1,024), named
  by builder stages' root-constant pairs. The heap's block query finds only blocks that begin at
  an address: 2 of 169 asked (the addresses are not block starts, inferred).
- **Moving** (measured): such passes 0.3-0.66 a frame on the Downtown and Key Lento routes, 0.07-0.18
  on the beach; 22-58 ms each. Pages found written outside the set 13k-27k a pass; the diffs' pages
  follow the share not applied (31-34k at 60-64 %, 5-6k at 4-9 %).
- **Counters** (round 12): the set's line splits those passes by why (runlog `whole_by_rt`,
  `whole_by_other`, `whole_by_both`, "adds up" to `whole_passes`); the time line counts, of the
  pages found written outside the set, those in allocations ray tracing named with no bound
  (`set_out_unbounded`, no more than `set_out`): what giving them to the set would add to every
  pass's diffs. Runlog `set_applied_pct`, `set_in`, `set_out`.
- **The lever** (`VICTORY_CORE2_RT_REACH_WIDE`, off; `1`, or `turns` on the cuts' clock,
  `core2/cuts.rs`): the reach is at least 2,048 MiB, so such an address gives the set the whole
  heap. Expected on its turns: `set_whole_pct` → ~0, `whole_by_rt` → ~0, `set_applied_pct` → ~100,
  and `set_in` up by about `set_out_unbounded`. It pays only if `set_out_unbounded` is well below
  `set_out`; the heap holds the game's allocations, so that is not known (run with the counter
  first). Given pages stay in the set: off turns after an on turn diff the heap's pages too, so
  the turns measure the passes saved, and `set_in` against the first turn measures the cost. The
  first on turn diffs the heap's write-watched pages once as they enter.
- **The precise lever** (`VICTORY_CORE2_HEAP_HOLDS`, off; `1`, or `turns`; C2PACE round 13): the
  heap's block query gives the block that holds an address, found by its boundary tags
  ([core2-memory-map.md](core2-memory-map.md) "Inside the title's pools"), so such an address
  gives the set its own block. A walk that finds no block refuses, counted by why; a block over
  64 MiB is refused. The set's and the census's lines carry `cut=` for the turns.
- **check15, its turns** (11 s; judged windows, off [6] / on [5]; measured): the lever works:
  `rc_heap_holds` 0 / 445 (none 547 / 0, refusals 0), `whole_by_rt` 14.5 / 0, `set_applied_pct`
  90 / 100, `set_in` 931 / 886. But `frame_med` 46.7 / 138.7 ms: the dispatches' recording
  (`dispatch_ms`) 6.6 / 124.3 ms a frame, all of it "ray-tracing gives" (the list-call parts
  line: 628 of 630 ms at the worst window); the page sync's write watch 2.5 / 22.4 ms, textures
  6.6 / 21.1. `diff_pages` did not move (11.5k / 11.7k). Inferred from the code: each walk asked
  `VirtualQuery` at every region it crossed, and core 2's per-page guards cut the heap into regions
  of a few pages: ~10 ms an ask, three asks an address, and the questions held the address space's
  lock the write watch and the textures wait on.
- **Round 15**: the walk reads the window's committed allocation holding the address with no
  question (`VirtualQuery` only outside it), and a block found is used again while its tag says so.
  The census's heap clause gives the query's ms and its walks: by a block found lately, walked,
  words read, memory questions (runlog `rc_heap_ms`, `rc_heap_lately`, `rc_heap_walked`,
  `rc_heap_words`, `rc_heap_queries`). Expected on its turns (inferred): `rc_heap_queries` ~0,
  `rc_heap_ms` well under 1 ms a window, `dispatch_ms` and `watch_ms` back to the off-turns'.
- **Worth** (inferred): check15's off-turns held only 14.5 whole passes a window (0.1-0.4 a frame)
  and the diffs did not shrink; the lever saves those passes' spikes (22-58 ms each) and no more.
  Off by default; one checking run with turns decides whether it stays.

## Tests

`core2::sync::tests::read_set::pages_outside_the_card_read_set_are_left_out_until_they_enter_it`
(`set_out_unbounded`), `core2::sync::readset::tests::whole_passes_are_split_by_why`,
`core2::tests::sync_thread::ray_tracing_reads_what_its_dispatches_name_with_the_builder_on`,
`the_page_check_spreads_its_work_and_samples_the_set_s_long_ranges`,
`a_root_view_in_memory_not_watched_is_looked_up_again_once_memory_is_watched`, `core2::rtreach`,
`core2::memmap::tests::the_heap_walk_finds_the_block_that_holds_an_address`.
(test names checked)

## Unconfirmed

- Ray tracing reads only what its dispatches name or the card wrote (inferred from code): a core 2
  run with `VICTORY_BVH_BUILDER=1` and page check, reach census "adds up", its OUTSIDE class 0 and
  "STILL DIFFERING IN ITS LONG RANGES" ray tracing's MISSED 0.
- The recorders' ranges found not watched make "read-set reach" cheap: the list-call parts line,
  indirect executions' "read-set reach" from 9.63 ms a frame (core2rt3) toward 2, mesh dispatches'
  from 1.38 toward 0.2, the page check's MISSED still 0.
