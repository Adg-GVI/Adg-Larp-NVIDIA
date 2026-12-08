# Ray tracing: the title's BVH builder, its walks, the RT cores and the stand-in

How the title's ray tracing runs here, under core 1 and core 2 ("Core 2" below). History:
[history/ray-tracing.md](../history/ray-tracing.md). Runs: [runs.md](../runs.md).

## What the title does

- Its indirect light (screen probes, irradiance cache, reflections) and lamp and sun shadows are
  ray traced. Without them unlit things are black, or (stale memory) blocky. (run rt-off)
- No ray-tracing API: traversal is ordinary compute code (an LDS short stack, a parent-table
  fallback, the instance transition, a 0xffff iteration cap) reading structures by raw 40-bit
  address. The trace programs are compiled inline ray queries (`RayQuery` lowered by the
  console's compiler into a few fixed templates: family A and family B); inferred from the code's
  shape. (unverified)
- Only the per-node test is hardware: `image_bvh64_intersect_ray` / `image_bvh_intersect_ray`
  (a box node's four children nearest first, or a triangle node's hit). (test intersect_tests)
- The static world's structures ship packed ("dehydrated") and are unpacked in place once when
  streamed in (DecompressHeader, Box32/Box16Rehydration, LeafRehydration; ~3,000 in the opening).
  Dynamic ones are built and refit every frame by 52 builder programs from `XboxBvhBuilder.dll`;
  their compacted size is read back by the title, then the structure is copied to a place of
  that size (build wrapper image+0xfe4e50 / +0x2490110, copy wrapper image+0xbd96a0). (test rehydrate_tests)

## Structure format (checked against the GDK's own builder)

- Header, 64 bytes: dword 0 version 6 low, marks high (0x8000 bottom level; GDK flags `>> 16`:
  0x2 offline, 0x4 updateable, 0x100 dehydrated; packed 0x8102, unpacked 0x8002); 1 the 64-byte
  nodes after it (size `(n + 1) * 64`, `memory.rs` `packed_len`); 2 a hash; 3 leaves; 4-9 bounds;
  10 box nodes' offset; 12 the root pointer; 13 elements'; 14 the parent table's; 15 the GDK's
  compression params, a frame (`(x - offset) * 2^(e - 127)` per axis; bit 31 scaled, 30
  translated, 24-29 a rotation, 0 in every sampled header, not decoded; `0x007f7f7f` = scale 1;
  `bvh::Header::to_frame`). (test bvh_gdk_tests; GDK headers)
- Box nodes 64 bytes (four children, FP16 bounds) or 128 (FP32); written leaves first, root last.
  Leaves hold pairs of triangles sharing an edge (triangles 0 and 1; dwords 13/14 the input
  triangles, `0xffff_ffff` none, then vertex 3 is NaN, or in built levels a FLT_MAX fill, never
  in a named triangle: run bvh2's dump, 12,353 leaves in 63 of 297 built levels); long triangles
  get split leaves; zero-area triangles are kept. (test bvh_gdk_tests; dump bvh2-run)
- Instance node 128 bytes: a `D3D12_RAYTRACING_INSTANCE_DESC` (but the bottom level in 256-byte
  units; dword 14 bit 31 identity rotation, bit 30 scaled local space = our "static"), the
  world-to-nodes matrix; dwords 28-30 instance index, parent node, the bottom level's compression
  params. (test bvh_gdk_tests; GDK headers)
- Reference: `crates/victory-shader/src/bvh.rs`; tests `bvh_gdk_tests.rs` (`VICTORY_BVH_GDK=<folder>`,
  `E:\VictoryRecord\bvh`: six meshes the gdk MCP's `bvh` tool built), `emit/intersect_tests.rs`
  (5,553 node tests bit for bit), `bvh_dump_tests.rs` (`VICTORY_BVH_DUMP=<dump>`). Assumed, not
  documented: the instruction's rounding, ties between boxes, a ray exactly through an edge.

## How core 1 runs it (`VICTORY_BVH_BUILDER=1`, set by the launcher since 2026-12-01; the code default is off)

- The builder programs translate (spilled user-data table, root UAVs, byte and 16-bit accesses);
  the node test is emulated in DXIL (slab tests and a sorting network; watertight triangles).
  The builder runs only while every builder pipeline the title made has a host pipeline (a
  partly working builder wrote garbage bounds and crashed the title). (run rtdrops3)
- Counted dispatches: a console wave64 program dispatched by a thread count starts with lanes
  past the count cleared (`spill::counted_prologue`, `USER_DISPATCH_THREADS_X`; translator v9 for
  the box programs, v10 for every builder program with a barrier: 14 of 52). (code spill.rs)
- **Title memory by address** (`crates/victory-gpu/src/memory.rs`): a directory with one entry per
  64 KiB of title address space leads shaders to host copies (arenas of 64 KiB pages on the card,
  whole title buffers, windows over pages with small buffers). Before a dispatch its root views
  and constants' memory is made ready (`memory_ready`); pages shaders fault on are taken next
  frame within caps. Line "title memory by address" every 10 s. (code memory.rs)
- A copy whose source shaders write is made on the card even when its destination had no host
  copy yet (`HostList::place_copy`, `HostList::shaders_own`): this fixed the compacted-size
  read-back that broke half the dynamic structures. (unverified)

| Switch | Does |
|---|---|
| `VICTORY_BVH_BUILDER` | the builder's stages run (`1` in `Play-VIctory.cmd`; unset or `0`: RT passes and shadow rays dropped) (code) |
| `VICTORY_BVH_QUARANTINE=1` | nothing the builder stores comes back to title memory (a test, not a way to run) (code) |
| `VICTORY_BVH_FENCES=0` | no fences around the builder's buffer atomics (code) |
| `VICTORY_BVH_SIZES_WAIT=1`/`2` | wait for size-asking submissions / hold the title's present (slow; not needed since the copy fix) (code) |
| `VICTORY_BVH_BOUNDS=0` | builder accesses unbounded (code) |
| `VICTORY_BVH_TRACE=1` | sizes asked and copies logged (diagnostics) (code) |
| `VICTORY_BVH_GEOMETRY=1` | index/vertex buffers named by triangle descriptions made ready before builder dispatches (off: 1.2-5 fps in rel-rt3) (run rel-rt3) |
| `VICTORY_BVH_DEAD=1` | pages turned down get a zero page for 64 frames (off: not neutral) (code) |
| `VICTORY_BVH_SKINNED=1` | card copies of shader-written buffers into their pages (off: brought blocks back) (code) |
| `VICTORY_BVH_GEOMETRY_PLACE=1` | late placement of small buffers' pages (off) (code) |
| `VICTORY_MEMORY_CARD_MB` | most of it on the card (4096) (code) |
| `VICTORY_FAULTS` / `VICTORY_FAULTS_ALL` | pages taken from faults a frame (128) / per window (2,048) (code) |
| `VICTORY_FAULTS_WINDOW=<frames>` | the window (128 by default since 2026-12-01; `0` once a run: refused pages for good after ~30 s, blocky light) (code) |
| `VICTORY_MEMORY_DUMP=<folder>` | a file `go` there dumps the arenas (diagnostics; delete after) (code) |
| `VICTORY_UPLOAD_LOW=0`, `VICTORY_LENT_HEAP=0` | old upload memory placement / no lent view heap (code) |

## Core 2 (`VICTORY_CORE=2`; RT on since 2026-12-02, `probes\Run-Core2.ps1`)

- The same translation of the builder and the walks (builder windows globally coherent,
  `core2_lower.rs`; bounds; fences around the builder's atomics in the shared lowering). All or
  none as under core 1: `core2/list.rs` `bind_as` leaves a stage out while `pipeline::builder_runs`
  is false (`core2::rtreach::runs`), and a stage dropped while it runs (no host pipeline, view
  heap or list, an indirect execution not run) rests the builder for this frame and the next
  (`core2::list::BuilderCall` -> `pipeline::builder_rests`; counted, the first 16 told). (code
  core2/list.rs; test core2::tests::rt_on)
- No memory by address: the title's addresses are the arena's (committed resources and heaps
  too, [core2-sync.md](core2-sync.md) "Placement"); what ray-tracing dispatches name joins the
  card-read set ([core2-read-set.md](core2-read-set.md) "Ray tracing with the builder on"). The
  compacted-size read-back is a `CopyBufferRegion` into a resource of the structure's (title
  0x140fe4e50); the CPU sees it once the read-back set lands it
  ([core2-readback.md](core2-readback.md) "The readback set"), which needs CPU-cached
  memory there (unverified; test core2::tests::rt_on lands such a copy).
- **On the RT cores under core 2** (C2RT, `core2/rtcores.rs`): stages 1 and 2 run in core 2's
  recordings, on by default with the builder (`rt::on`: builder and `VICTORY_RT_QUERY` not `0`;
  `VICTORY_RT_STRUCTURES=0/1` forces; `rt_query::default_value` gives `all` under either core).
  `Run-Core2.ps1` / `Warm-Core2.ps1` still pass `VICTORY_RT_QUERY=0` (the user, 2026-12-02)
  unless `-RtQuery all`. (code rt.rs, rt_query.rs; test rt_query::tests::the_switch_lists_names)
  - Stage 1 records on `rt::RtList` / `rt::RtHeap`: core 1's `HostList` / `HostHeap`, or core 2's
    `Core2List` (a token per recording; marks kept 16 frames; `Keep` holds what the passes keep;
    upload memory in 1 MiB chunks reused once `views::quiet`) and `Core2Heap` (128 slots
    `views::rt_slots` keeps before the pool). The passes read title memory through the arena's
    window pieces with the arena base in `c3.w` (`rt/gpu.rs` `load16`; 0 is core 1's directory).
    Core 1's page wants and builder-view reads are not made under core 2 (`land`).
  - Plan words: `Source::Tlas(slot, dword)` (`rtcheck::top_at`), `Source::TlasTable`; `Plan::rt_tlas`.
  - Hooks (`core2/list.rs`, call sites only): in `bind_as`, after the heaps and before the
    pipeline is set, `rtcores::before_query` runs the frame's pass (or `run_extra`) in this
    recording when the dispatch's top levels have no TLAS in it yet, then the pipeline and roots
    are set again; `flush_roots` gives the words (`rt::tlas_word` / `tlas_table_word`); every walk
    is counted after the roots (`rtcores::walked`). The walks' found top levels feed the census
    (`rtcheck::walk` -> `rt::candidates`). Only a TLAS built earlier in the same recording is
    given, as core 1.
  - The pass is `d_rt` (`gputime::RT`) and list-call part "rt cores". Line "core 2 rt cores"
    every 5 s: passes, hooks (adds up), TLASes bound, extras, BLAS builds and refits a frame;
    card ms by phase; the hooks' and passes' CPU ms; levels known; walks by how they ran against
    the rt check's count, by program; upload chunks (runlog `rt_*`). The probe
    (`VICTORY_RT_RAYS`) is off by default under core 2. (code core2/rtcores.rs)
  - Stay emulated: `191ecaed66eea3b1`, CollisionRaytraced, the three DeferredGather. Replaced
    programs keep their walks for dispatches without a TLAS. All 56 table programs translate
    replaced under core 2 and make pipelines on the card. (test
    emit::core2_tests::core2_trace_programs_translate_replaced_and_make_pipelines)
- **Far vertices**: the extraction takes a present triangle with a finite coordinate at or past
  2^100 as inactive (`usable3`, `bvh_dxr::usable`); the instance pass masks out a zero
  object-to-world 3x3. "a frame" line `far_triangles_inactive`. (code rt/gpu.rs; run core2rq3)
- **Structure checks** (`VICTORY_RT_CHECK=1`, off; `rt/gpu.rs` `CHECK_LEAVES`, `CHECK_INSTANCES`):
  up to 32 jobs a pass, every extracted vertex against its header bounds (empty, not finite,
  outside, inside; header bounds that are no box, by kind) and the leaves as read (far
  triangles, the first such leaf's dwords, the header's 16 dwords); up to 32 instances a top
  level placed by our desc against the walk's world-to-nodes (alike, placed apart, zero 3x3, not
  read, masked, no BLAS, no bottom level, not finite). Line "rt structures: check"; runlog `ck_*`.
  (test core2::tests::rt_on::structures_placed_as_the_games_are_traced_on_the_rt_cores)
- **The check** (`core2/rtcheck.rs`, line "core 2 rt check" every 5 s with the builder allowed):
  stages dropped while the builder ran; walks recorded while it rested or stayed off; where what
  RT dispatches name lies (a card page, in the arena with no page, outside); once a second, the
  structures the walks' views name, read from the card's pages (4 top levels, 512 instances
  each, their bottom levels), each instance in one class (fine, masked, zero 3x3, absurd matrix
  or world-to-nodes, or by its bottom level), the first 8 bad of each told. (code
  core2/rtcheck.rs; test core2::tests::rt_on; core2rt1-2: no drops in the world)
- **Where the walks' top levels are**: the title makes a top level's view with
  `CreateShaderResourceView(null, dimension 11)`, as D3D12 asks. Core 1 takes the address from
  the description whatever the resource (`descriptor::host::view_address`). The walks read the
  entry's dwords 0 and 1 as the top level (`rt_query` roles "dword 0 & 0xffffff00, dword 1 &
  0xff"; core 2's `c2_view_address` reads record words 0-1). Core 2's `views::record` gives every
  shader view of dimension 11 the structure record (`buffer_words_unread(location, 0, u32::MAX,
  RAW_SRV)`) whatever its resource (C2V5, after core2rt3). (code core2/views.rs; test
  core2::tests::rt_on::the_check_reads_the_structures_on_the_card_as_the_walks_read_them)
  - Before, such views took `texture_record` (core2rt3 found 0 of 1,066 top levels); with the
    fix core2sp2 found 1,247 of 1,724, card 26.6 -> 35.4 ms. The check counts each walk by what
    its top-level table entries hold (`rtcheck::walk`, adds up). (code core2/rtcheck.rs; runs)

## Core 2's structures against the walk (C2RT, open)

- Rehydration programs (run bvh2): header `4ddd6f9702fab2a7`, leaves `5e68767498c57eb6`, boxes
  `caa78b8ca62bc3d6` (16-bit) / `28918b7150a7aad5` (32-bit). Under core 2 a static level is built
  when the census sees it unpacked, again when its header's hash changes. (code `plan`)

### Quantized vertices

Format 16, stride 8, is not DXGI's R32G32_FLOAT: LeafRehydration takes `x = d0 >> 8`,
`y = d0 & 0xFF | (d1 & 0xFFFF) << 8`, `z = d1 >> 16`, each `q * scale + offset`, offset and axis
order 32 bytes before the buffer (order 0: z, y, x; 1: y, z, x), scale 16 before. (bvh3) Blocks
and indices on the card are the title's (core2rq8-9 `rb_*`, `ri_*`); the branch runs bit for bit
(test `core2_runs_leaf_rehydrations_quantized_vertex_branch_as_the_console`).

### Static leaves

LeafRehydration `5e68767` (code): constants 0-2 origin, 3 base, 4-6 scale, 7 transform on,
8-10/12-14/16-18 rows, 11 count; leaf `i` of group `g` at u1 + base + `g << 17` + 64`i`, its packed
streams at u0 + the same + 3`i` (geometry), 3n + `i` (flags), 4n/7n + 3`i` (primitives), 10n + `i`;
t0 the descriptions. Dword 12 = geometry << 8 | flags. In place (u0 = u1). Readers take the card's.
- The title (FUN_142490a20) rehydrates a level while header dword 0 bit 24 reads set through its
  CPU window (`[0x149e1dac0]`); rehydration changes no other header word (GDK bvh tool). Round 14:
  `land_headers` writes the card's dword 0 there after the recording ran. core2rq14: repeats 2
  (rq13 1,276), both after title memory's window changed (the level loaded again); zero leaves 24
  of 211, 22 of them rehydrated once. (runs; test `a_level_is_rehydrated_once_when_its_rehydrated_header_lands`)
- `li_*` ("static leaves from their inputs"): a card leaf made again from `v`, `R v`, `T v`, `R T v`; t0 held (`li_held_*`). (test `a_static_leaf_*`)
- The oracle: the GDK's `bvh` tool rehydrates a `.dehydrated` BLAS on the CPU (`probes\bvh-oracle-mesh.py`);
  core 2's `5e68767` matches it byte for byte (test `core2_leaf_rehydration_matches_*`).

### The probe's aim

Each probe ray aims at a triangle's point (`rt/probe.rs`, counters 19-45, `pr_*`): DXR and the walk
short of it, the walk's first why; other nearer; candidates outside their header box; the static
piece that disagrees; 8 samples. The console's instance box comes from its level's boxes (inside
ours). 39: the title's box past ours; 44: inside, smaller; 45: the aimed triangle outside it. (test `the_probe_tells_*`)

### Stray triangles

The walk enters a level only through its boxes; a DXR BLAS triangle is hit by any ray crossing it.
`EXTRACT` marks present triangles outside the header box (past 1/1000 of its size), by more than its
size, past 2^20; stray = outside or past 2^20. `WALK` (round 22) walks from the root a level with one
whose words (after `MADE`) are not of its tree: once a BLAS build; each box node once, 64 layers,
0xffff box nodes; a word a leaf: reached, each triangle in the box reaching it. `STRAYS` makes a
stray triangle a point at the box corner unless the root reaches it through a box holding it (`reach`:
at all; `0`: kept). Line "stray triangles" (`st_held`, `_unreached*`; `st_lv_*`, cut walks `st_cut_*`).

### Churn

`rt/churn.rs` (`VICTORY_RT_CHURN`, diagnostics): the next extraction of a level tells each leaf as
against `EXTRACT`'s last: same, inactive or active again, moved under the same header, changed (`ch_*`).

### Flicker: our instances against the pass before

`ic_*`: `CHANGES` matches each instance to its top level's pass before by ID and place (found:
same, lost, gained, moved, bottom level another, static rebuilt, dynamic refit, none; or new).
`tl_*` (`rt/tlases.rs`): each TLAS (pass, extra, refresh) against the title's top level: masked, as
made (`MADE`: header hash at extraction), changed since, not known; flips, spikes over 64. Extras
tell changed instances (first 8 by level, `gpu::EXTRA_TOLD_AT`), `rt::note_traced` the programs
bound to each TLAS (`tl_*_p_*`, `tl_p_<prog>_chg`); blind to leaves moved under a steady header.
`rl_*`: lists by where their BLASes stand. **The beat** (`rt/beat.rs`, `runlog.py beat`): fields by frame.

**Rebuilds for `REFITS`** (C2RTFX 2): refreshes refit BLASes the pass rebuilt in place (core2water4:
13 changed a frame with 50+ such, 0.8 with none); `VICTORY_RT_REFRESH_REBUILT=0` off. (test a_refresh_refits_*)

**Lists left behind, late refreshes** (C2RTFX 3-5): a refresh is decided at recording, the card runs
lists as sent (core2water4: one `6d7fe774` list on 86 of 562 frames). `VICTORY_RT_LATE_REFRESH` (on
unless 0; `_REFRESH_REFIT=1`; A/B in diagnostics builds): a list of ours refitting the dynamic BLASes
(`rt::late_refits`; not those last built in a pass not yet sent, unless in place; 8 lists by fence)
goes right ahead of each ray-query list that would go behind stages unrefreshed (`rs_late_*`;
rtlate1, check2: wanted = sent, `rs_query_stale` 0). Split `tl_*_chg_static`/`_dynamic`.

**Changed static levels** (C2RTFX 6-8): the census tells static records changed since made (`MADE`;
256 at `CENSUS_CHANGED_AT`, each with its hash and MADE's), read at every landing (before: every
fourth, and a level replaced in place hid behind its packed census); the title's rehydrations
(`rt::rehydrated`) mark held BLASes changed. check2: spans 2-3 frames (rtlate1 5-6), a few 50-200.
Told levels list census tells, rebuilds since first told, hash and MADE's, distinct hashes, longest
run; `tl_long_runs` = `_one_hash` (MADE never matches) + `_several`. (tests a_changed_static_*, a_static_level_told_*)

### The pass's place

Stage 1's pass runs at the frame's first ray query, on whichever recording thread gets there
first. A builder stage recorded after it in the same recording runs after it on the card, so the
pass extracted what that stage was about to write. Line "core 2 rt cores": builder stages a frame,
before the pass, after it in its recording (and in how many frames), after it in other recordings;
runlog `rb_*`. The card runs lists in the order they are sent (one host queue by default), so the
same line counts them as sent (`rtcores::sent`, at `ExecuteCommandLists`): stages sent after the
pass's list, ray-query lists without the pass sent behind such stages (their TLASes and BLASes
are the pass's, older than what those stages wrote), those stages; runlog `rs_*`.

A later ray-query recording builds its TLASes again (`rt::run_extra`); after builder stages since
the pass or the last refresh it is a **refresh** (`VICTORY_RT_REFRESH` a frame, 4; 0 off; `_REFIT=1`
refits the dynamic BLASes the pass did not build; `rs_refresh_*`, `rs_query_stale`). A TLAS's room
is an eighth over the census (extras' at least the pass's); the pass grows once the census comes
within a sixteenth; at most 16,384 (8,192 cut 0xd5d20ac00's 9,612 in core2move1: `tl_*_over_most`).

## The picture with the walks tracing (open, 2026-12-02)

- A halo (a whitened rim 4-6 px on the sky side of silhouettes) in core2rt4 and c1rt1, none where
  the walks traced nothing (which part: unknown; not the stand-in; not the pipeline cache). (runs; history 2026-12-02)

## On the RT cores (stages 1 and 2; on with the builder; core 2: "Core 2")

- **Stage 1** `VICTORY_RT_STRUCTURES` (`crates/victory-gpu/src/rt.rs`, `rt/gpu.rs`, `rt/probe.rs`):
  the host builds DXR structures from the console ones every frame: bottom levels from the
  leaves (no box walk needed), top levels from instance nodes. Hooks in `draw.rs`
  (`memory_ready` -> `rt::named` for builder dispatches, `rt::walked` for reading ones;
  `rt::after_walk`). A census finds top levels (most instances first). Line "rt structures:
  status" every 10 s. `VICTORY_RT_MB` (1024), `VICTORY_RT_RAYS` (agreement probe, 256),
  `VICTORY_RT_REFIT=named`, `VICTORY_RT_PAGES` (128) / `_ALL` (16,384), `VICTORY_RT_THROUGH=0`. (code rt.rs)
  Its 8 programs (FXC: 19.1 s idle, 48.5-50 s in runs) are kept in `rt-programs` beside the shader
  cache, keyed by text; a broken entry compiles again; "are made" says `kept`. (code rt/programs.rs)
- **Stage 2** `VICTORY_RT_QUERY=all` (or hashes; `0` off): walks replaced by `RayQuery`: family A
  (`rt_query::table()`, 20 programs: loops by one query, or steps where DXR picks the nodes and the
  title's candidate code tests them; CollisionRaytraced and three DeferredGather stay emulated),
  family B (`rt_query_wave::table()`, the wave walks the top level, a query a lane; its reader
  `rt_query_wave_read.rs` reads 30). `replace_fitting` ~30x faster (rt-fit-fast). (code rt_query_wave.rs)
- Proof: walks against the reference executor (290 walks, 278,314 rays on the card, 0 unexplained). Test variables `VICTORY_RT_*`:
  PROGRAMS, QUERY_RAYS, NO_CULL, LOOPS, CENSUS, USERS, ROLES, LIST/_OUT, WALKS, FOURTH, READ, READ_TRANSLATE, HELD; dump tests (`rt::query_tests`) ≤ 2 threads. (test rt::query_wave_read_tests)
- 11 trace programs dispatch in the user's save; distant-shadow walks (`afeea48b`, `e8c96235`) find an empty top level. (unverified)

## Without rays: the stand-in (`crates/victory-gpu/src/ambient.rs`)

- `VICTORY_AMBIENT=<share>` raises `CS_ScreenProbes_TemporalResolve_*`'s result to an estimate
  from the light visible surfaces sent out the frame before (`CS_CacheScreenSpaceRadiance`,
  64x36 cells gathered at 160x90 points, by depth and normal, a crease shade); `constant:<level>`
  is Belobug's constant. Placement and crease shade from VIctory-Belobug-AMD. (code ambient.rs)
- Stale reflection targets are cleared before their first writer (`clear_stale_reflections`);
  `VICTORY_REFLECTION_CLEAR=mean[:<level>]` fills rays that hit with the stand-in's mean
  (history/picture.md 2026-11-28/29). (test reflection_targets_are_cleared_before_their_first_writer)

## Cost and how to measure

- Core 1: RT costs ~28 ms a frame of CPU (copies, copy-back, bookkeeping); 8-11 fps, 17.9-19.1 without (rel-rt2).
- Warm the caches with RT on (decisions.md); `VICTORY_SHADER_SAVE` saves programs for tests (`VICTORY_RT_PROGRAMS` / `VICTORY_REHYDRATE`).

## Known gaps

- Core 2's walks make every window of a spilled program coherent (`c2_window_at`). (code)
- Geometry and skinned copies stay off; 2026-11-25's builder captures hang the card in replay. (unverified)

## Unconfirmed

- C2RT in the game: trace programs at or below the walk's card time, the speckle gone, `rs_query_stale` 0, `st_reached` 0.
- Under core 2: stages dropped while the builder ran 0 ("core 2 rt check"); still_rt_missed 0; top-level
  bounds the title's own; `c2_land_left_kb`. C2RTFX 2/4: `refresh_rebuilt` > 0; `tl_p_*_dyn` ~0; 8: `tl_long_*` names the long told levels.
- The halo's cause: the program that writes the rim's pixels, against the title's code for it.
