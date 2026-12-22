# Core 3: the lessons of cores 1-2 checked against larp's code (C3LESSONS)

An audit of `core3/` (larp) against the fixes and lessons in our docs, read from the code and from
one core 3 log (play-20261206-033728, 195 KB; its WARN/ERROR kinds were grepped, nothing launched).
Larp follows "A cause is confirmed only by the game's own data" (`CLAUDE.md`): a *missing* row
names the core 3 data that would confirm it; none is a confirmed cause yet. Core 3's overview and
the starting list: [core3.md](core3.md) "Lessons of cores 1-2 to check against larp".

Verdicts: **handled** (larp does the same), **different** (another way to the same end, or the
fault cannot arise there), **missing**, **n/a** (belongs to core 1 or 2's own design).
Paths are under `crates/` unless stated.

## Ranking of the missing (the user's priorities)

| # | Item | Priority | Why it ranks here |
|---|---|---|---|
| 1 | Indirect mesh records `(X, 0, 0)` run no group (`larp-gpu/src/indirect.rs`) | 1 picture | Cause confirmed in core 1 on the user's capture; terrain G-buffer 54 % empty; a few lines to fix. **Not under larp: 0 of 19.1M records (c3bench2); `LARP_MESH_ROWS` off by default (its clamp path cost ~80 ms of card a frame)** ("Ported" below) |
| 2 | Frame generation switches on at the first present, not after steady frames | 1 loss | fgon's loss (Xid 13) came 21 presents after a switch on at the world's start; larp switches on 1 s into the run |
| 3 | Tile mappings go to NULL, page tables grow at run time (`larp-gpu/src/sparse.rs`) | 1 loss | fg2 and benchab1/2/4 lost the device with the queue holding only mappings, no fault, no breadcrumbs. **C3PORT: counts, journal, floor `LARP_TILE_FLOOR` off** |
| 4 | Unordered buffer views and some typed views off their element are left null (`descriptor/host.rs`) | 1 picture, 3 errors | core 2 measured zeros read there (stretched cables, wedges); larp's log has the WARN |
| 5 | XOR-mode textures cannot be addressed (`larp-formats/src/texture.rs` `addressable`) | 1 picture | boats jump in the loading scene (R_X ocean map read-back); streamed `_T`/`_X` levels never land. **C3PORT: built, counted, `LARP_XOR_TEXTURES` off** |
| 6 | No window-in-front / crash-dialog-off / world-clock pin for unattended runs | 2, 3 | A/B and unattended runs read a 33.3 ms floor, a held zombie process, a drifting time of day |
| 7 | Mesh programs past 32 KiB: larp cuts the maxima, no packed-halves form | 3 errors | 71 mesh programs; if any still exceeds the cap the pipeline is refused or the driver is trusted. **C3PORT: measured, none refused; not ported** |
| 8 | No CPU reference executor, no in-game checker | 1 picture (indirect) | the twin/pairs forms of ~60 programs were never checked in game; water and light tiles are the class that broke |
| 9 | LDS `ds_sub_u32` and negated adds emit `atomicrmw sub`/`add` except one named program | 3 errors | NVIDIA's compiler asserts; larp patches by hash (`by_hash/exchanged_adds.rs`) only `7f61193d2c0e5f22`. **C3PORT: measured, no other program hit; not generalized** |
| 10 | Streamline "frame over 100 ms" (50 in the last run) and "Couldn't lock the mutex on sync present" | 3 errors, 2 | same cause class as 2 (the generator sees long frames); the last two lines skip a present |

## Device losses and hangs

| Lesson (doc, section) | Larp's handling | Verdict |
|---|---|---|
| Tile mappings: never NULL, page tables made once (display.md "The fg2 loss"; core2-sync.md "The floor") | `larp-gpu/src/sparse.rs`: reserved buffers for ray-tracing structure memory, the positions' pool and streamed geometry pieces. Chunks are mapped when first used (`UpdateTileMappings`, in `send` from `Host::submit`) and mapped to NULL after `IDLE_US` (2 s) with no user, or when the buffer ends. Nothing maps a floor page, so page tables grow and shrink at run time | **missing** |
| Frame generation switched on only after 2 s of steady presents under 100 ms and no pipeline being made (display.md "First switch on held for steady frames"; history/core2.md C2FG2) | `dlssfg.rs`: a count asked for is taken at the next present; the log shows "frame generation: on, 1 generated ... (2x)" 1 s after start, with 39,000 pipelines being made and frames up to 1,982 ms. Larp's own guard was the reverse case (`SL_STUCK_AFTER` 90 presents showing one frame: switch off and on again; told and kept on since errors76) | **missing** |
| A queue journal and a follower name what each queue held at a removal (workflow.md "Debugging a removed device or a hang") | `host.rs` removal report: submissions in flight with their lists' pipelines; DRED only with `LARP_D3D12_DRED` (breadcrumbs, page-fault address). No per-queue journal of operations (mappings, detiling, picture), no "held N operations when the device went" | **different**: enough for lists, not for queue operations such as mappings (needed to settle row 3 of the ranking) |
| A removed device stops every launch (decisions.md 2026-12-04) | `probes\Play.ps1` stops at `device-lost.txt` | **handled** (orchestrator's) |
| Frees and holds follow the card: ray-tracing frees wait for earlier recordings (CRASH3), detiling scratch held until the card ran it (CRASH7), views kept to their buffer (CRASH5/6) | Structures: a buffer is released only when the title frees it and no list that used it is in the air (`rt.rs` `Holds`, `Lease`, `freed`); a slab range is free again when no top level can name it. Detiling is on the CPU (`texture.rs` `detile_into`, `mips.rs`), so no card scratch. Vertex/index views come from host copies | **different** (fewer hazards by design) |
| Upload memory of `AllocateFromCommandAllocatorX` lives until the list's submissions ran (C2RT 17) | `list.rs` `allocate_upload`: a CPU `Vec` per list, freed at the title's reset; the root view takes the block's bytes at record time (`draw.rs` `upload_block`) and `rt.rs` reads the descriptions at the call | **different**: the card never reads the block after the call |
| Never `NULL` descriptors for the wrong type; typed null views (CRASH6) | `nullviews.rs`: null views per type; counts of records that met one | **handled** |
| PIX under cold pipelines blacked out the PC (history/core2-recording.md) | Pipelines load before the game starts (`pipeline/blobs.rs`); `LARP_PIX` exists | **handled** (do not run PIX without it) |
| The driver profile's shader heap setting (larp's own lesson, core3.md) | `nvprofile.rs`; two losses (play-20261206-023701, -031331) without it | **handled**; absent from our docs: add to workflow.md as a loss cause to check first |
| The title's 30 s watchdog (title.md "The title's watchdog") | Draws wait for pipelines while the watchdog is fed (core3.md "What larp does differently") | **handled** |

## The translator

| Lesson (doc, section) | Larp's handling | Verdict |
|---|---|---|
| Wave64 programs on 32-lane hosts: exact forms first, then the twin form (shaders.md "Wave64 programs") | `larp-shader/src/emit/bitcode/pairs.rs` ("lane pairs": host lane n holds console lanes n and n+32, a console wave is one host wave), `emit/alike.rs` (when two host waves are exact), `emit/by_hash.rs` and `by_hash/*` (named programs: `whole.rs`, `half_wave_lds.rs`, `code.rs`) | **different**: the same idea built independently; larp states its own limits in those files |
| Skips over loops must stay (the water black tiles, v8: `ir::without_skips`, history/picture.md 2026-11-29) | `lower.rs` carries `without_skips` (comments at "Self::settle_left") and the stripped forms in `by_hash/stripped_gone.rs` | **handled** (check by data, ranking 8) |
| Dispatches over 65,535 groups run in pieces (shaders.md) | `USER_GROUP_BASE` word in `emit`; `draw.rs` `dispatch` loops in parts of `indirect::PART`; indirect records split by `indirect.rs` (`bound_split`) into as many parts as the render size can need (`parts_for`: 8 groups a 16x16 tile; always two until 2026-12-10, which cut the final gather past 16,383 tiles) | **handled** |
| Mesh dispatches are one-dimensional: `(X, 0, 0)` runs X groups (history/picture.md 2026-12-01 "Black beach sand") | Larp executed the title's mesh records as made (`draw.rs` `execute_indirect`: only dispatches in parts went through the clamp, whose mesh branch `min(g.y, 1u)` was never reached): a record `(X, 0, 0)` runs nothing. Direct `DispatchMeshX` (`list.rs`) runs X groups correctly | **ported** (C3PORT, "Ported" below) |
| NVIDIA's compiler asserts on a group-shared atomic that subtracts (shaders.md "Group-shared atomics that subtract") | `lower.rs` `ds`: `ds_sub_u32` -> `Rmw::Sub`; `ds_add` as `lds_exchanged_add` (compare-exchange loop) only for hashes in `by_hash/exchanged_adds.rs` (one: `7f61193d2c0e5f22`, `CS_BeginUpdate`; its comment names the same driver refusal) | **handled** for the known program, **missing** as a rule |
| Mesh outputs past 32 KiB (shaders.md "Mesh outputs past 32 KiB") | `lower.rs` `mesh_prologue`: maxima cut to the lane count when the outputs do not fit `MESH_OUTPUT_LIMIT`; no packed-halves outputs; its comment says outputs still past the cap are emitted "drivers take them" | **different**; unverified for the 71 programs |
| Graphics programs the validator refused: `PSV0` names, geometry (v11) | The title makes no geometry pipeline; `container.rs` writes `PSV0`; D3D12 never compared the names | **n/a** |
| Pipeline state from the console's register block (CB_TARGET_MASK 0xcc, mesh registers +0x54, derived pipelines refused) | `device.rs`: slots 0x1c8 and 0x218 return `E_NOTIMPL` ("`unknown_pipeline`"); the title falls back to its stream creation (`pipeline::create_stream`, `pipeline/host.rs` `GraphicsState`) and the state is the title's own | **different**: the whole register-block class cannot arise; 0x1b8 is not set (a missing-slot log would show it) |
| Root constants, views and descriptors (descriptors.md; root constants on by default) | Per-stage root constants for user data, root views, static samplers, directly indexed heaps (`pipeline/host.rs` header); `rootsize.rs`, `constcheck.rs`, `descriptor/` | **handled** |
| Shader cache keyed by translator version; refill once at the end | Per-pipeline blob named by a hash of its description, translation included (`pipeline/blobs.rs`) | **handled** (better: a change compiles only what it touches) |
| CPU reference executor and in-game checker (shaders.md "Exactness") | No `exec` crate, no `VICTORY_CHECK` in `larp-shader` / `larp-gpu` | **missing** |
| Replacement shaders for title programs | 85 in `shaders/replace`; refused=0 in the last log | **handled** (larp's own) |

## Picture faults that cores 1-2 traced

| Lesson (doc, section) | Larp's handling | Verdict |
|---|---|---|
| Typed buffer views off their element: R32G32B32_FLOAT views at 4 or 8 bytes past a multiple of 12 read zeros (picture-faults.md "Stretched draws"; history/core2-textures.md C2GEO 23) | `descriptor/host.rs`: a typed SRV not on an element gets a buffer of its own bytes (`nullviews.rs` counts "made on a buffer on its own grid"); a case still "left null" (the last log, 01:39:24: offset 95600, element 12). Unordered views off an element are left null ("unordered buffer view: not on an element of its host copy") | **missing** for UAVs and the leftover SRV case |
| Textures through XOR modes: `R_X` ocean map read back (boats jump), `Z_X`/`S_X`/`D_X` refused (history/picture.md 2026-12-01; core2-textures.md C2TEX 5) | `larp-formats/src/texture.rs`: `addressable()` is false for XOR modes; `texevents.rs` (`make_shape`, the fed-layout path) skips them ("left"); `copyback/buffers.rs` handles only linear read-back layouts | **missing** (render targets and depth need none; CPU-read and loaded ones do) |
| Read-back of shader output the CPU reads (boats, water targets, exposure) | `copyback.rs`, `copyback/buffers.rs`, `copyback/readbacks.rs`: buffers the title reads directly, filled by a copy behind each writing submission | **handled** (larp's own design) |
| Water masks reset in place through aliased textures (picture-faults.md "The water-edge mosaic"; card twins) | Placed textures are cut from heaps (`texheap.rs`); the alias pool's host copies share memory where the title's share pages (on by default since C3VRAM; `LARP_ALIAS_SHARE=0` off); the title's aliasing is a host aliasing | **different** (core 2's twins need no equivalent; watch the mosaic in a core 3 shot first) |
| Stale reflection targets when ray tracing is off (history/picture.md 2026-11-28) | Ray tracing is native and on; no stand-in | **n/a** while RT is on; **missing** if a RT-off option is offered |
| Weather particles' `CS_BeginUpdate` refused by the driver | Handled by hash (see the translator table) | **handled** |
| Black boxes on characters: derived pipelines, register block | Avoided (the title's own state, see above) | **different** |
| Streamed texture levels, the streamer's screen terms (C2TEX 31, "blurry ground") | Larp feeds the title's own memory events (`mips.rs`, `pieces.rs`, `heapfeed.rs`); texture detail ask (`cardmem.rs` `ask_texture_drop`) | **different**; the Xbox-parity check is by data: [picture-meters.md](picture-meters.md) tools are not in core 3 yet (C3MENU) |
| Boats and water read the pool pages the card wrote (C2GEO) | Card-owned buffers are marked (`finals.rs`, `wcheap.rs`); the last log's 2 `regions` ERRORs say a window is made partly over card-owned memory and shows title bytes there | **missing** (the same fault class; listed in core3.md "To fix") |

## Ray tracing

| Lesson (doc, section) | Larp's handling | Verdict |
|---|---|---|
| Format 16 quantized vertices (ray-tracing.md "Quantized vertices") | `rt.rs` `POSITIONS` decodes the header's offset, scale and axis order into R32G32B32_FLOAT; same equations | **handled** |
| Console builder's leaf data and walks are not DXR: stray triangles, FLT_MAX leaf vertices, static leaves, flicker (ray-tracing.md "Core 2's structures against the walk") | Larp builds native DXR from the call's geometry descriptions and does not read the dehydrated or walked bytes (`rt.rs` module comment: build, rehydrate, copy, prebuild) | **different**: that class cannot arise; a title vertex buffer holding far values would build as given (no `usable` test) |
| The title rehydrates a level while header dword 0 bit 24 reads set; the card's header must land (C2RT 14) | Larp's `rehydrated` builds at the call and counts rehydrates at an address where a structure stands (`C_REHYDRATE_OVER`); it does not write the header | **different**; watch `C_REHYDRATE_OVER` ("rehydrates in the range of the structure they replace") in a diagnostics line |
| Instances with a zero 3x3 are masked out; an instance naming no host structure gets mask 0 (core 2 rq3) | `INSTANCES` pass in `rt.rs`: unknown bottom levels get mask 0 and are counted; no zero-matrix mask | **different**; DXR treats a zero matrix as a miss |
| Structure views take the structure record, bounded by their allocation (C2WARN) | `rt.rs` blocks are layer buffers with the title given their card address; `range_at` bounds a build | **handled** |
| Mapping into or out of an acceleration structure buffer invalidates it | `sparse.rs` maps a chunk before the first build and unmaps with no user | **handled** (and constrains fixing the floor, ranking 3) |
| RT caches filled with RT on (decisions.md 2026-12-01) | Pipelines load before the game starts with RT translations included | **handled** |
| RT frame cost: the walks were 28 ms of CPU on core 1 | Native builds; the cost is C3SIXTY's to measure | **n/a** |

## Memory (VRAM toward 12 GB)

| Lesson (doc, section) | Larp's handling | Verdict |
|---|---|---|
| The card's use must stay under the system's budget: past it the driver moves memory to the PC and frames take seconds, then the device goes (core2-card-memory.md) | `cardmem.rs`: the system's budget less a margin is the target; classes (cache dropped first, placeable placed in PC memory, title demand left to the title, required never refused); `larp run --card-budget` runs a large card as a small one; the module comment records two release runs lost on a 7.1 GB budget | **handled** |
| Host copies of streamed textures grew 17 GB on a long drive (core2-card-memory.md "What holds the card's memory") | Mip textures are a kept cache (`mips.rs` `Store::trim`); heaps give back free space (`heaps.rs`); `hostmem.rs` accounts each pool | **different**; confirm by a 15-40 min drive with the account's line |
| Levels on demand cost 13.7 -> 6.2 GB (history/picture.md 2026-11-27) | Larp has no levels-on-demand switch; texture detail by `ask_texture_drop` | **different** |
| 12 GB cards (user, 2026-12-05) | The budget path above; no run on a 12 GB budget has been taken | **unsettled** (run with `--card-budget 12`, read the account's line and the dropped kinds) |

## Frame pacing

| Lesson (doc, section) | Larp's handling | Verdict |
|---|---|---|
| Presents come in short/long pairs; an even beat at the picture (display.md "Even pacing") | `pace.rs` (C3BEAT, cut `pace`, on by default): core 2's flip pacer, the title's flip wait held on the pairs' mean; Streamline places generated frames from those presents, Reflex is on (`streamline.rs`, `reflex.rs`) | **handled** at the flip, not the picture (core3-sixty.md "Translation off the title's threads"): c3beat1 with `long` evened the presents (change 3.9-8.9 ms against `long` alone's 7.7-16.1); larp times no pictures |
| A window behind others presents at 33.3 ms (benchmark.md "The 33.3 ms floor") | No window-front switch; the user plays in front | **missing** for unattended runs (ranking 6) |
| Frame generation stutter: hold through presents without a new G-buffer (one-frame offs 19-24 -> 4) | `dlssfg.rs` `SL_STUCK_AFTER` tells a stretch of 90 one-frame presents and keeps DLSS-G on (errors76); no hold of the last inputs | **different** |
| The frame throttle and queue waits are the title's back-pressure (history/core2.md C2REC) | `framewaits.rs`, `frame.rs`, `queues.rs` keep the title's own order | **handled** |
| 30 fps floor on presents with `Present` 0.4 ms (controls.md) | Not measured on core 3 | **unsettled** (the `front_pct` / `at_floor_pct` series of runlog once C3TOOLS reads larp) |

## Threads and placement

| Lesson (doc, section) | Larp's handling | Verdict |
|---|---|---|
| No whole pool of workers above normal priority (decisions.md "Safety of the PC", 0x10E) | Only `THREAD_PRIORITY_BELOW_NORMAL` is set (`pipeline/blobs.rs`, `pipeline/make.rs`); no raise anywhere in `core3/` (grep `SetThreadPriority`, `SetPriorityClass`) | **handled** |
| Ours apart: our threads off the processors the title pins; the title's two priority-2 workers off the subrenders' processors (decisions.md C2Q3, C2REC) | `larp-hle/src/modules/placement.rs`: `title` mode translates the title's masks to host cores in order, binds each thread, ignores `SetThreadAffinityMask` of image threads; `LARP_CORES` | **different** (affinity only, as core 2's lever) |
| The sampler crashed long drives in `RtlVirtualUnwind` (history/core2.md C2CH) | `larp-loader/src/stacks.rs` samples stacks only with `LARP_STACKS` | **handled** (do not set it in long drives) |
| `timeBeginPeriod(1)` | `larp-hle/src/runtime.rs` | **handled** |

## Caches

| Lesson (doc, section) | Larp's handling | Verdict |
|---|---|---|
| An experiment uses its own cache (decisions.md 2026-12-02) | `LARP_CACHE_DIR`; the play cache's creation list (83,513) is rewritten by every run | **missing** as a procedure: `Play.ps1` and experiments must pass a copy (core3.md says so; nothing enforces it) |
| Never feed `known-shaders.bin` to a warm; disk (decisions.md 2026-11-30) | Blobs are per pipeline under `pipelines/blobs`; `dstorage` cache sized by `LARP_DSTORAGE_CACHE_GB` | **different**; keep the 40 GB floor (`CLAUDE.md`) |
| A cold cache drops hundreds of passes at world start; trust pictures at "pipelines being made 0" | Draws wait for pipelines loaded before the start; the log's "dropped per frame: 0 without a host pipeline (N being made)" | **handled** (read the N) |
| NVIDIA's driver cache is keyed by the exe name; the library does not depend on it | Blobs are larp's own files; the exe path matters for the driver profile (`nvprofile.rs`) | **handled** |

## Run hygiene

| Lesson | Larp's handling | Verdict |
|---|---|---|
| The world clock pinned for A/B (decisions.md 2026-12-02 C2CLK; workflow.md "A fixed game clock") | No clock hook in `core3/`; `larp-hle` passes the host clock | **missing** (C3MENU brings `clock.rs`, `gametime.rs`; C3TOOLS must read the world's clock line) |
| The window in front for unattended runs (`VICTORY_WINDOW_FRONT=1`) | `larp_hle::bench::to_front`, every run (C3FRONT; `=0` off) | **handled** |
| The crash dialog off (driver-crash-zombie memory) | `larp-loader/src/crash.rs`: the filter returns `EXCEPTION_CONTINUE_SEARCH`, so Windows' dialog holds the process; no `SetErrorMode` / `WerSetFlags` | **missing** (the harness can set it before launch) |
| Read every run's errors; error free (CLAUDE.md "Reading a run") | The last log: 2 `regions` ERRORs, 50 Streamline "frame over 100 ms" WARNs, 2 "Couldn't lock the mutex" WARNs, the stride-12 view WARN, `rpcrt4.dll` refused, SDL3 not found | **missing**: each is a fault to fix from its cause |
| A removed device stops launches | `Play.ps1` | **handled** |
| Short runs, `--test-threads 4`, the card for tests, one heavy job under the lock | `core3/` has its own workspace; its tests are not in our filters | **unsettled** (C3TOOLS: `Build-Core3` / `Run-Core3` under the lock) |

## Evidence and fix outlines for the missing

1. **Mesh `(X, 0, 0)` (picture, confirmed in core 1).**
   - Data: a counter in `indirect.rs` of mesh records with `y == 0` or `z == 0` and `x > 0`
     (today `budget[5]` counts changed records only, and a `(X,0,0)` record stays unchanged, so it
     never shows); the card census or a pixel watch on the terrain G-buffer's empty share on the
     beach; the log line "indirect mesh dispatches: ... groups asked" (diagnostics builds).
   - Fix: the mesh branch emits `(min(x, 65535), 1, 1)` for `x > 0`, as core 1's `indirect.rs`.
     Counter that must move: records with `y*z == 0` and `x > 0` go to 0 as run groups, and the
     empty share of the terrain's G-buffer on the beach drops from ~54 %.
2. **Frame generation settle (loss).**
   - Data: the log's order: "frame generation: on" at 1 s, "N being made" 39,000 and a
     1,982 ms present interval in the same run; the Streamline "over 100 ms" warnings by time
     against the world's start (the first at 162 s in the last run, after the world began, so
     some are real long frames: read them against `presents` lines before assuming settle fixes
     them).
   - Fix: in `dlssfg.rs`, take a count asked for at the first present only after 2 s of presents
     under 100 ms apart with `pipeline::making() == 0`, then stay on (core 2's `Settle`). Counter:
     "frame generation: on" moves from 1 s to after the loading screens; no loss in a run that
     generates from the world's start.
3. **Tile mappings (loss).**
   - Data: a counter per 5 s of mapping operations (`sparse::send`: maps, NULL maps, tiles) and
     the regions' count; a removal report that names a queue holding only mappings (the journal
     part of the first row of the device table). Without a loss in 15+ minutes the cause stays
     inferred; the 17-minute larpplay3 run lost nothing.
   - Fix outline: keep a chunk mapped once mapped (no `IDLE_US` unmap) for `Geometry` and
     `Positions` buffers; map the whole range of a reserved buffer to a zeroed floor page at
     creation (core 2's floor, `core2-sync.md`) where tier 2 allows; leave structure buffers'
     mapping rules (the ASB restriction) alone and only keep them mapped.
4. **Views off their element.** Data: the WARN kinds "buffer view: not on an element" and
   "unordered buffer view: not on an element" with counts per program (`nullviews.rs` already
   groups by program: read its line). Fix: the slot ring of core 2 (`core2/twins.rs`: a slot on a
   multiple of the element, bytes copied at creation and each pass for the newest 512); for UAVs a
   copy cannot carry card writes: refuse by program and replace the program's view with a byte
   view (`byteviews.rs` style).
5. **XOR textures.** Data: the "texture of a title event not detiled" and `counts.left` lines
   by swizzle; the boats' loading-scene shot; `mcp__gdk__xg` for each mode's offsets as the oracle.
   Fix: port `XorPattern` and its equations from `crates/victory-formats/src/texture.rs`
   (`R_X`, `Z_X`, `S_X`, `D_X` 64 KiB first), tested against `xg` hashes.
6. **Unattended-run hygiene.** Data: runlog's `front_pct`, `at_floor_pct` once it reads larp's
   lines; the dialog is seen as a live process after a crash. Fix: the harness (not the layer)
   sets `WerSetFlags`/`SEM_NOGPFAULTERRORBOX` for the child, brings the window to the front once,
   and the clock hook comes with C3MENU.
7. **Mesh past 32 KiB.** Data: offline, `larp-shader` over the 71 programs (`MS*_VS_PedTransform*`,
   `*Spatter*`, `MS*_VS_Transform[Skin][D]`): does each make a pipeline, with the maxima cut? A
   refused one logs a pipeline error. Fix: port `mesh_fit` (packed-halves outputs) if any is
   refused.
8. **Exactness tools.** No data without them: port `victory-shader/src/exec` and
   `check.rs`, or rely on larp's `by_hash` rules plus pixel meters. Use the CPU executor for the
   water (`CS_TransmissionVolumetrics_*`) and light-tile programs first.
9. **Generic LDS subtract.** Data: any `E_OUTOFMEMORY` or `nvgpucomp64.dll` first-chance line
   at pipeline creation. Fix: in `Lower::ds`, turn `ds_sub[_rtn]_u32 x` and `ds_add` of a negation
   into `add (readfirstlane(0) - x)`, as core 2's `Module::negated`.
10. **Streamline warnings.** Data: each WARN with its time against `presents` lines and the
    pipeline count; "Couldn't lock the mutex on sync present - will skip the present" twice at
    1015 s (a skipped present is a visible hitch).

## Ported (C3PORT): switches, counters, what the next run reads

Code: `larp-gpu/src/ported.rs` (switches, counters, one info line each every 5 s, so a release
build logs them), marked `C3PORT` where it touches larp's files.

| # | Built | Switch | What confirms it in a run |
|---|---|---|---|
| 1 | Mesh records go through the argument clamp (`indirect.rs` `bound_mesh`), which writes `(x, 1, 1)` (x past 65,535: a slot the title left unfilled, empty) and counts records with x > 0 and y or z 0, by program. The console's rule: `DispatchMesh`'s Y and Z "must be 1 on Xbox"; mesh-only pipelines execute indirect as `D3D12XBOX_DISPATCH_MESH_X_ARGUMENTS` (count, reserved, payload); the title makes a type-10, 12-byte signature (title+0x2479466) | `LARP_MESH_ROWS`: default `0` (larp's path; c3bench2/c3bench3: 0 such records, clamp path +80 ms card a frame); `count` counts, `1` fixes | Line `indirect mesh records: in 5 s N read by the clamp, F with x > 0 and y or z 0 (now run as (x, 1, 1); G groups) ... by program <hash>=n`: F > 0 names the cause; G is what now runs. Picture: the beach and near terrain no longer black (core 1: G-buffer 54.5 % empty to 0.5 %) |
| 3 | Every tile-mapping send counted and journalled (`sparse.rs` `send`); the journal ends the removal report (`host.rs` `removal_context`, `removal_data`); a floor: two zeroed 512-tile heaps (acceleration structures apart, the DXR rule), each reserved buffer's whole range mapped onto one in 512-tile ranges at its first send, chunks let go mapped back, never to NULL | `LARP_TILE_FLOOR=1`, default off (no core 3 run has lost the device so) | Line `tile mappings: in 5 s, by class ... maps, let go, floor at making, chunks mapped`; at a loss, the removal report's `tile mappings: the last N sends`, with ms before the removal. A loss whose last sends are mappings and whose lists all finished is fg2's pattern; then a run with the floor on |
| 5 | The 64 KiB XOR modes `R_X`, `Z_X`, `S_X`, `D_X` (Series X, 2D, one sample) addressed: `larp-formats/src/texture/xor.rs`, from `victory-formats`' `XorPattern`; tests hold XG's hashes and spot offsets (`mcp__gdk__xg`) | `LARP_XOR_TEXTURES=1`, default off | Line `XOR textures: in 5 s ... mode M left (known, off) n` and a first-met line per mode with its size: a count > 0 names XOR textures the title's events left; then a run with the switch on shows them `addressed` |
| 7 | Nothing (measured: larp refuses none). Larp's shader cache holds 6,685 mesh programs, all at maxima 128/128; 255 are past 32 KiB by element width, 50 by components (an offline census of the cache's `PSV0`/`OSG1`); the 3 larp logs (151,195 pipelines made) have no `host mesh pipeline: refused` | none | A `host mesh pipeline: refused` line would reopen it |
| C3FPS | Nothing to share: the runtime already gives identical root signature bytes one object (card test `pipeline::host::c3fps_tests`), and `draw.rs` `bind` sets a root signature only when the object changes. Counted instead: root signature sets against pipeline sets at binds, and the layouts made (`ported.rs` `root_signature`, `bind_set`) | none (a line, every build) | Line `root signatures (C3FPS): in 5 s, a frame P pipeline sets and R root signature sets at binds (roots/pipelines x); ... N made for host pipelines, L layouts among them`. x near 1 (a root signature set at most pipeline changes, as core 2 before its sharing: 1,958 sets a frame) says layouts made alike could pay (core2rec7: -5.4 ms) and may be worth a rebuild of every blob; R near core 2's after (357 a frame) says no |
| 9 | Nothing (measured: no other program asserts). The 3 larp logs have no pipeline refusal, no `E_OUTOFMEMORY`, no `nvgpucomp64.dll` line; larp's crash handler prints first-chance faults and breakpoints | none | A refused pipeline naming a group-shared subtract would reopen it |

## Frame time (C3FPS): the validated gains of cores 1-2 against larp

Each gain a run of core 1 or 2 measured (A/B or turns), judged from larp's code and c3bench13's
sixty line (warm cuts on, medians a frame: frame 46.3, `bound=chain`, throttle 0.0, recording
span 38.0 with the longest item 22.9, heap pass 11.6 in item 65, submit busy 16.6 and waiting
28.5, card busy 26.7, presents' change median 3.7-5.2 ms). **Applies**: ported or owned by a line.

| Gain (run, measured) | Verdict in core 3 (why) |
|---|---|
| Shared root signatures (core2rec7 turns: frame 57.2 -> 51.8 ms, root sets 1,958 -> 357) | **Already in part, the rest measured first**: identical layouts are one object by the runtime (card test, measured), so binds skip them. Core 2's layouts made alike (constants padded, static samplers as heap samplers) would rename every pipeline blob (all made again) and lives in pipeline creation (`make.rs`, `pipeline/host.rs`): the `root signatures (C3FPS)` line decides |
| Heap records mirrored early on a helper (core 1 `HEAP_SYNC_EARLY`, rel-before2/after2: -2.3 ms) | **Applies** to larp's heap pass (11.6 ms on the chain in item 65): the C3SIXTY line's lever (`core3-sixty.md` "`bind`, `stage_lists` and the heap pass"); not ported here |
| The title's workers off the recording processors, ours apart (core2rec2/3: R -3.3/-4.6; core2lev3 frame 67.7 -> 55.6) | **Already**: `LARP_CORES=fast` drops the title's masks and binds nothing on this PC (`placement.rs`); core2lev3's "title unpinned" gained about as much |
| Two-stage submission, joined parts, copy compare, card pending (core 1 abD4 -0.81, joinab1 -2.85 and compare1 -1.08 on the submitting thread) | **Does not apply**: larp's submit thread is not on the chain (throttle 0.0, `card_waits` 0, render waits on items at 0x1443c3d5d) |
| Guard stripes (core 1 stripes1: lock waits 154-198 -> 13-41 ms) | **Different**: larp guards only physical-page views (`watch.rs`); its lock parks inside items are ≤ 5.6 ms a frame over 8 threads |
| Even pacing (core 2 pace2: pictures' change 32.0 -> 4.2 ms, frame +1.7 %) | **Does not apply**: no short/long pairs (throttle 0.0; presents' change median 3.7-5.2 ms) |
| DLSS-G memory kept while off and inputs held (core 1 all1: one-frame offs 19-24 -> 4) | **Already**: `streamline.rs` `RETAIN_RESOURCES_WHEN_OFF`; `dlssfg.rs` held-over inputs (C3ERRORS r5) |
| Frame generation after steady frames (C2FG2); pipelines drawn before kept (core 1-2 pipeline book) | **Already**: `fgsettle.rs`; C3HITCH |
| Ray queries on RT cores (core2rqr1: 57.65 -> 46.9 ms); host compute queue (core2cq ~1 ms) | **Already**: native DXR; title compute on host queue 1 |
| 5 list threads (core 1 -1.6 ms) | **Superseded**: 8 recording threads (c3bench4) |
| Defrag program as twin lanes (core 1: card 21 -> 1.6 ms) | **Does not apply now**: the card is not the bound (busy 26.7 of 46.3); larp's own lane pairs |
| Late work, textures ahead, small copies kept, heap holds, kernel finals, texture head lists, reach pool, read-backs by copy (core 2 C2K/C2PACE/C2CH) | **n/a**: core 2's arena, page sync and card detiling |
| Two frames in flight (core 2 p1on/p1off road 22-38 / 44-117 ms; unconfirmed) | **Does not apply now**: throttle 0.0 (lever 3 of `core3-sixty.md`) |
| Root constants by span (core 2 ROOT_SPAN; no bench gain) | Not validated; larp's `Sent` already sends only changed arguments |

Losses or no gain, not to port: `HOT_PAGES` (+10.57 ms), push refresh (+45), raised priorities
(0x10E), list threads lowered (+3.05), two frames' presents (+0.69), raw constants (+0.68), fan-out
join (+1.46), views across (p95 +8.8), pulls and card landing (no frame gain at card cost), early
sends and mid-frame passes (core2ch2), command segments, `ASK_EARLY` (cutscenes +15-20 %), the
pass's fixed-cost cuts (core2ch5), D3D12 background work off (c3bench4). None is in larp.

## Not settled

- Whether the title's indirect mesh records are `(X, 0, 0)` on this build: confirmed by core 1's
  capture, not yet by a core 3 run (the next run's `indirect mesh records` line settles it).
- Whether the two early larp losses (no driver profile) were the profile alone or also the
  mappings: no removal report names a queue.
- Whether NVIDIA draws the 50-255 over-cap mesh programs correctly: their pipelines are made
  (above); no data names a fault in them.
- Which XOR modes the title's CPU-read and loaded textures use on this build (core 2 found `Z_X`
  depth refused at load; larp's refused/"left" counts are in its counters, not in the release log).
- Memory on a 12 GB budget and over a 15-40 minute drive.
- The title's code was not consulted: no lesson here hinged on it that its docs did not already
  record (the mesh records come from core 1's capture, history/picture.md).
