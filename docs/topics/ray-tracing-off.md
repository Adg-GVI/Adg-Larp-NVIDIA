# Ray tracing off: the replacement set without rays (C3NORT)

The user, 2026-12-09: an F10 option turns the title's ray tracing off, and every program that traces
rays then runs as a replacement shader that traces none, with a picture close to the ray-traced one,
for cards without RT cores; parts of the lighting, shadow and reflection passes may be rewritten
where the stand-ins need it or it makes them faster. How the title's ray tracing runs with it on:
[ray-tracing.md](ray-tracing.md) and `crates/larp-gpu/src/rt.rs`'s module notes.

## The switch

- F10 menu, Picture page, **Ray tracing** (`ray_tracing` in `settings.ini`, `LARP_RAY_TRACING=0|1`
  wins over the file). On by default. Read once before the title starts (`apps/larp` `run` prints
  `ray tracing on|off`), so a change asks for Apply and restart.
- Off (`crates/larp-gpu/src/nort.rs`): `rt::make_ready` answers none, as on a card below DXR tier
  1.1. The title's structure builds through XboxBvhBuilder then make nothing, and a dispatch that
  would bind a host structure (`rt::structure`, `rt::heap_structures`) is dropped unless the set
  below has a file for its program. Each program dropped for that reason is named once:
  `ray tracing off: a program that traces rays has no replacement without ray tracing`.
- Because off takes the same path as a card without tier 1.1, a run on the RTX 5090 with it off
  shows what a card without RT cores gets: on and off are compared on one card, in one build.
- **The card's tier at launch** (`apps/larp` `run.rs` `card_tier`): before the title starts the run
  asks `larp rt-tier` (hidden command, a process of its own: a device made in the run's process
  before the host's would precede the NVIDIA profile, PIX, Aftermath, the debug layer and DRED) for
  the default adapter's ray-tracing tier (`nort::probe_tier`; log `card rt tier`). Below 1.1 the
  file's `ray_tracing` is written `off` (`settings::ray_tracing_off_for_card`) and the run is off;
  `LARP_RAY_TRACING=1` still wins, with a WARN. No answer in 20 s: left as it is. c3nort14: 1.2, 525 ms.
- The menu's status line says what the run has: on the RT cores, off with N programs from the set
  (with the card's tier where the card is why). On such a card, choosing On is refused with an
  amber warning (`menu.rs` `card_refuses`, `nort::card_warning`): it stays off.

## The set: `shaders/replace-nort`

- Its own folder of replacement shaders, compiled by `apps/larp/build.rs` into
  `target/shader-replace-nort`, carried in larp.exe and unpacked by the release play into
  `<cache>\shader-replace-nort\<hash>` (`LARP_SHADER_REPLACE_NORT`). Rules: its README, and the
  first set's README for the binding contract.
- Read only with ray tracing off, and then before the first set (`crates/larp-gpu/src/shader_replace.rs`
  "the set without ray tracing"). Its files declare no structure views: the layer takes the views a
  substituted walk's translation adds (root SRVs t248..t251, their user-data dwords, the instance,
  pool and counter UAVs) out of the program's interface before checking the file (`without_views`),
  so draw.rs binds no structure for it. A `.views` file beside a file of the set is refused.
- Any of the title's programs may have a file in it, not only those that trace: a denoiser, temporal
  pass or hit shading pass made to fit (or cheaper for) the stand-ins' output.
- Counted in the replacement line: `shader replaced ... without_ray_tracing=true`.

## The programs and their stand-ins

The title's trace programs are the first set's files with structure views (`shaders/replace/*.views`,
64 programs); each has a file in the set (2026-12-09). Each file's header says, per site, what stands
in and how it differs. Read from the code, not yet seen in a run:

| Effect | Programs | Stand-in |
|---|---|---|
| Laser shadows | LaserLightShadowRaytracing | a miss |
| Sun shadows (near) | RTShadowTrace32* (20), RaytraceShadows_Shared/Mixed | a screen-space march of the ray against the depth the program reads (`sunshadows.hlsli`: 28 steps, jittered); far sites already walked by a near site miss |
| Sun shadows (distant) | CS_RTDistantShadowTrace* (4) | the march on the near scene; LOD scene and leak plug miss |
| Light shadows | CS_TraceShadowRays_Half/Full/Quarter/Eighth, TraceShadowRays_FullAdaptive, TraceShadowRays_Fullres/Checkerboard | a march toward the light (`lightshadows.hlsli`, 16 steps) |
| LOD light shadows | RTDistantLODLightShadow (off in the user's settings) | a miss |
| Probe sun visibility | IrradianceCache_ShadowTrace(_WithFar) | a miss (no depth bound): every probe sunlit |
| Indirect light | ScreenProbes_TraceRays_* (8), Primary/IrradianceCache/GatherAlpha_GatherVBuffer(_WithFar) (6), DeferredGather_* (4), ComputeClosestDepth | a miss: the title's miss path (sky light outdoors, dark indoors, as core 1's empty structures showed) |
| Reflections | RaytraceVBuffer_* (6) | a miss: the title's miss path (probes, sky) |
| Reflections, screen first | PPR_Raytrace | its own screen march, 15 steps instead of 3; the traces miss |
| Particle collision | CollisionRaytraced | a miss: particles pass through the world |

A march's hit is handed to the code after the site as an opaque occluder whose record index lies past
the record buffer's view: larp's raw views end where the console's view ends (`descriptor/host.rs`
`raw_window`) and D3D12 reads 0 past a raw view, so every record word reads 0.

## What the stand-ins lose, and the next steps

- **Off-screen casters** cast no shadow (the march sees only the screen). Next: the title's sun
  cascade atlas in the near traces and the probe sun visibility (`CS_ShadowRenderTiledCascades`
  191ecaed66eea3b1 reads it at table 0 +0x360, constants at table 1 +0xe0; whether the trace
  programs' table 0 holds it is open), and a distant shadow map for the distant tiles.
- **Indirect light and reflections hit nothing.** Their records name a triangle (a V-buffer) that the
  shading passes read, so a screen-space hit cannot go into them. Next: the miss passes
  (CS_ScreenProbe_RayMiss b48d48f8304e5bd3, CS_RayMiss 06bb6e728c7c99bf, and the first reflection
  denoise pass) march the missed ray against the depth pyramid and take the light from the title's
  screen radiance cache (CS_CacheScreenSpaceRadiance e6d8226a6870f577, the lit picture at half size).
  Needs the layer to pass the depth pyramid and that image in.
- **The title's own GI without rays**: it creates ScreenProbes_TraceRays_Voxels, Primary_Gather_Voxels,
  DeferredGather_Voxels and their _Fallback programs and CS_EntityCoarseVoxelization; the screen
  probes' dispatcher (FUN_14356f2b0) picks among the ray-traced passes of `indirect_diffuse_lighting`
  by DAT_14876a178 (written by settings, FUN_141ee7bc0). Whether a setting selects the voxel
  technique is open: the best lead for a title-made picture without rays.
- No reader of `rt_local_shadows` (+0x58c) was found: no raster path for local lights' shadows known.

## The title's own paths without ray tracing

The title asks `rt_scene_ready(index)` (image 0x144fd8550) per dispatch, every frame: whether its
ray-tracing scene manager (0x148527dc8) has the scene and something to trace. Where it answers false
the title takes its own passes without ray tracing (read in its code, 2026-12-09):
- the deferred gather: pass 0x2a over the whole screen (by the created programs' order
  DeferredGather_Fallback 62543c14e97e7ed7) in place of the binned traces;
- the irradiance cache gather: pass 73 over its grid; the probe effect: pass 17 in place of 10;
- the shadow mask clear: pass 7 in place of 8; other ray-traced effects (behind 0x14876e10c) skip.
The screen probes' traces (ScreenProbes_TraceRays_*) do not ask it and keep running from the set.
The `_Voxels` programs the title creates are chosen by no branch of this build.
Reflections (sr_tracing, read in the title's code): with the check false the trace (pass 26/27,
41d9434155880e8a / 6d7fe7745ab9c6d8), CS_RayMiss 06bb6e728c7c99bf and the per-material hit shading
(CS_RaytracingResolve_*) are skipped, and nothing shades the rays the screen-space prepass missed.
PPR runs only when the GI preset's byte +0x12 is 1, which no shipped preset has (so neither
PPR_Raytrace nor CS_PPR_RaytraceFallback e3c276b53a7fdd18 runs). The voxel reflection traces
(526c84818961beb6, 697f2629f7dc5be0) are picked by two flags set once at start, and no dispatcher of
their resolve was found. So reflections without rays come from the set: the trace misses, and
CS_RayMiss (which still runs) marches the screen for what it can reach.

Larp builds no structure with ray tracing off, but the title's manager keeps its scene, so the
title keeps choosing the traced passes (which then run from the set). `LARP_TITLE_NO_RT=1` makes the
function answer false from the start (`crates/larp-hle/src/rtscene.rs`). Run c3nort3 (with it,
suburbs-south): the title ran ScreenProbes_TraceRays_Fallback a953d5b93efe8424 and 81560230fcde2b0a,
not DeferredGather_Fallback; of the set only 559d9f0184e15fe3 still ran; the sun's shadows came from
its cascades; but everything out of the sun's light was nearly black (dark pixels 13.8 % against
c3nort2's 0.9 %, luma p5 8.4 against 31.8). So it is not the default: the set's stand-ins are.

## Inputs from other programs

A stand-in may need a texture its program does not bind: the miss passes (CS_ScreenProbe_RayMiss
b48d48f8304e5bd3, CS_RayMiss 06bb6e728c7c99bf) march the screen and bind neither the lit picture nor
the depth. `<hash>.<stage>.inputs` beside a replacement (either set) names, per register
`t240..t243 space1`, a source program and the place of the view in its table (the user-data dword
of the table and the byte, as the translation addresses it): the contract is
`shaders/replace/README.md` "Inputs from other programs"; the code `crates/larp-gpu/src/shader_replace.rs`
(`Input`, the file's grammar and the kept records) and `crates/larp-gpu/src/draw.rs`
(`replacement_input`).

- **What is kept.** Each bind of a source keeps the record (index and generation) of the view at
  each declared place, not the view: at the reader's dispatch the record is looked up again, and a
  view whose resource the title released since is found ended (the null view), never another
  resource made at its address.
- **Slots and lifetime.** At each dispatch of the reader the layer takes a single slot of the
  reader's own list (the slots a list makes table views in), makes it the view and holds the host
  texture with the list. Both stay the list's until its submission has run (`HostHeap::dynamic`,
  the list's reset), so nothing reuses the slot while the card may read it: no ring is needed, and
  a slot per dispatch costs one descriptor write.
- **Unordered views.** A source view that is an unordered view of a texture (the radiance cache,
  CS_CacheScreenSpaceRadiance's output at its table 5 byte 0x40) becomes a shader view of the same
  texture, format, mip, slices and plane (`descriptor::host::srv_of_unordered`); its format is
  then fitted to the texture as any table view's is.
- **Layouts.** The read goes through `readable` as a table's shader view does (`HostList::uses`:
  the list names the texture as read). The layer records no layout change for it: the title's
  barriers move a texture for its own uses only (`crate::barriers`). Where the reader's list has a
  title barrier of the texture before the dispatch, its layout is known: one that holds no shader
  read (render target, unordered access, depth write, copy destination) gives the null view.
  Where it has none, the layout is what the lists before left, unknown at record time: the view is
  bound and counted (`layout_unstated`). Whether those reads are valid is what that counter and the
  diagnostics build's barrier sites can show; the debug layer does not check a table's layouts
  without GPU-based validation.
- **Order in the frame.** A source that runs after the reader (or on another recording thread
  ahead of it) gives the view of its dispatch in an earlier frame (`earlier_frame`). The texture
  then holds what the title left in it: the last frame's picture where it persists; a member of
  the title's alias pool (`crate::poolheap`: render targets and pass textures share pages) may by
  then hold another pass's texels. Run c3nort3's first-dispatch lines name b48d48f8304e5bd3 before
  e6d8226a6870f577 in frame 3323 (a hint only: two threads), and name no dispatch of
  3102e95d21de2555.
- **The switch (round 3).** `LARP_REPLACE_INPUTS=0` turns the whole path off for a run;
  `alternate:<seconds>` turns it off in every odd window of that many seconds counted from the
  world's first frame (the first present with 1000 draws or more since the one before, as
  `probes/runlog.py` finds the world) and on in the even ones; unset or `1`: on. Off, no source's
  bind keeps its records and every input register gets the null view without a look-up or a
  `readable`/`uses` note (`null_switched_off`). Each switch is logged with its frame and window
  (`replacement inputs: switched on|off`), and the 30 s inputs line names the mode, the current
  window and its parity. Run c3nort6 (`alternate:20`) showed no part of the dark by parity.

## Counters

A replacement may count for a run's log (`shaders/replace/README.md` "Counters"): a `counts` line in
its `.inputs` file names 64-bit sums from a byte of the layer's counters' buffer, `check` lines state
self-checks among them. The build compiles such a source with `LARP_COUNTS` defined (`gi.hlsli`
turns it into its `GI_COUNTS`); the layer adds `u252 space1` to the interface
(`shader_replace::with_counts`), and the stage binds it (`pipeline::host` `Stage::counts`,
`draw.rs`) to its buffer (`shader_replace::counts_address`), not to host ray tracing's, which is
not made with it off.

- **The buffer.** 4096 bytes in memory the CPU maps (`Host::shared_buffer`, write-back, as
  `crate::rt`'s counts), zeroed when made at the first bind of a counting replacement, kept for the
  process. One for every counting replacement: their blocks may not overlap (refused at the folder's
  read). Buffers in that memory are promoted to unordered access at their first use in a list; the
  adds are atomics, so no barrier orders them.
- **The read.** Every 30 s (`crate::hostmem`'s cadence) through the mapping, while shaders keep
  adding: each check's left side is read before its right, so a check that holds for the adds holds
  for the reads (sums only grow; one add in flight between the two reads aside). A failed check is a
  WARN with its two sides, never dropped.
- **The miss passes.** b48d48f8304e5bd3 at byte 0, 06bb6e728c7c99bf at 0x80: `marched hits
  refused_facing refused_off hit_luma_x1024 title_luma_hits_x1024 title_luma_marched_x1024
  not_marched` (gi.hlsli `gi_count`, at the pass's store), then `threads threads_with_ray`
  (`gi_count_entry`, round 3: at the top of the pass before any branch, every thread and those that
  pass the title's first ray-count test); `check hits + refused_facing + refused_off <= marched`,
  `check threads_with_ray <= threads`. Runs c3nort5-10 had every sum but `threads` at 0 (the heap
  places, "The dark shade"). The entry counters say whether threads run and how many have a ray; the line's
  `binds` (dispatches bound with the buffer, per pass) says whether the pass was dispatched.
- **Cost.** Eight 64-bit atomics a wave a dispatch go to memory across the bus; not measured.

## The dark shade: the miss passes' heap places (runs c3nort7-10)

Since c3nort4 the shade was about 13 % dark (c3nort1/2: about 1 %), blotches on walls and windows
(c3nort3's dark: the title's no-RT path, `rtscene`, on in that run only). c3nort7, the set without
b48d48f8304e5bd3 and 06bb6e728c7c99bf: 0.1-4.7 %. c3nort8 (plain restored, `GI_PLAIN`), c3nort9 (the
offline translation's container) and c3nort10 (`views as the translation`): about 13 %. Cause: both
were restored from `larp translate`'s offline output, made without a host heap, so with the heap view
(a constant read by its place, the top bit) at slot 1 and no clamps. The run's own translation (its
cache entry, found by its PSV0) has the heap view at 606783 (52 sites in b48d) and clamps to the null
slot 999999 and the title's end 606782 (12). Every constant read by place went to slot 1's view
(c3nort6/10: `threads_with_ray 0`). Both files and `gi.hlsli` now carry the run's places. Run
c3nort11 confirms: dark 0-4.9 % per window, shade lit, no blotches; b48d 216.7 M of 216.7 M threads
with a ray, 207 M marched, 9.3 M hits; 06bb 18.0 M of 18.0 M, 3.6 M hits; checks passed.

## The window watch (`crates/larp-gpu/src/windowwatch.rs`, CGBJ C3NORT round 3)

Run c3nort6 (the watch on): the process had two visible top-level windows when the swap chain was
made, the title's (`sgaWindowClass`) and a `PseudoConsoleWindow` (the console of the shell that
started larp), and `title_window` took the first visible one in the enumeration's order. In
c3nort6 that was the title's (borderless, pictures in the shots; two short episodes of 3-5 s
without an answer during loading). In c3nort5, by that reading (no watch then, inferred), it was
the console window: the picture went there, the title's window stayed white and was never made
borderless. `title_window` now takes the window `larp-hle`'s window hook marked (the
`larp.wndproc` property), else the first visible window whose class is no console's.

Run c3nort5's picture window handled no message the whole run while the game ran: the window mode
posted at the swap chain's making was never applied, the caption kept its first text, the bench
needed 25 tries to bring it in front (c3nort4: 6). Nothing named the window or its thread.

- At the swap chain's making: `window: the swap chain presents to this window` with the handle,
  its thread, the thread that made the swap chain (`same_thread`), its class, whose it is (the
  title's first visible top-level window, `title_window`, or ours, `window`), and the process's
  visible top-level windows then (each handle, thread, class). The title's main thread is not
  known to `larp-gpu`.
- `larp-window-watch` (below normal priority; never raised) sends the window `WM_NULL` every 2 s
  (`SendMessageTimeoutW`, `SMTO_ABORTIFHUNG | SMTO_BLOCK`, 1 s). The first ask not answered in an
  episode is a WARN `window: its thread has not answered for N s` with the thread, whether it made
  the swap chain, `IsHungAppWindow`, and its stack: 16 frames `module+0xrva` (`title`, `larp`, a
  system DLL), from `crate::sixty::stack_text`, which stops the thread only to read its registers
  and copy its stack (no allocation or lock while it is stopped) and unwinds the copy after it runs
  again. The first answer after: `window: its thread answers again after N s`. Eight episodes are
  said; later ones are counted.
- Every 30 s: `window watch since the start` with `asks`, `unanswered`, `episodes`, `out_s`,
  `longest_s`, `out_now_s` and `answers_now`.

## What a run must show

- With `LARP_RAY_TRACING=0`: `ray tracing off` at start; `ray tracing off: a program of the set without
  ray tracing dispatched` names each of the set's programs the title runs, once;
  `ray tracing off: a compute program's first dispatch` names every compute program it runs, once; no `has no replacement without ray tracing`
  line (each one names a program still dropped); every set file's hash in a `shader replaced ...
  without_ray_tracing=true` line; no WARN, ERROR or RAW.
- Inputs: `shader replaced` lines of b48d48f8304e5bd3 and 06bb6e728c7c99bf with `inputs=t240=...` and
  `; inputs t space1 [240,241,242]` (no `shader replacement refused: it binds typed SRV t240`); a
  `replacement input: ... t240 from e6d8226a6870f577...` line with a format and size for each; the
  `replacement inputs since the start` line every 30 s with `bound` most of `total` and its null
  kinds saying why the rest are.
- Counters: both `shader replaced` lines with `counts=u252 space1 bytes 0x0..0x50: marched hits ...
  threads threads_with_ray` and `0x80..0xd0`, `u252` among the raw UAVs; `replacement counters: their
  buffer is made` once; every 30 s a `replacement counters since the start` line for each with
  `binds` (dispatches), `sums` and `checks` (`... <= marched: passed`, `threads_with_ray <= threads:
  passed`); no `a self-check FAILED` WARN. Read: `binds` > 0 and `threads` 0: the pass's threads add
  nothing (the buffer or the code); `threads` > 0 and `threads_with_ray` 0: no ray reaches the miss
  pass (the title's ray count for it is 0); `threads_with_ray` > 0 and `marched + not_marched` 0:
  the rays leave before the store.
- Inputs A/B: with `LARP_REPLACE_INPUTS=alternate:<s>` (20 s suits a 2 min run), the `replacement
  inputs: switched on|off` lines with frames and windows; the 30 s inputs line with `mode`, `window`
  and its parity, and `null_switched_off` growing in odd windows only. Read the picture's dark share
  per 5 s window (`python E:\CGBJ\probes\runlog.py series <tag>`) against the windows' parity: a
  difference that follows the parity is the inputs' part.
- Window: `window: the swap chain presents to this window` with its handle, thread, class and whose
  (above, "The window watch"); no `window: its thread has not answered` WARN, and
  the 30 s `window watch since the start` line with `unanswered` 0.
- Picture against the same spot with it on: the picture meters and FLIP. Frame time against it on.

## State

- 2026-12-09: the switch, the set's loading, its build and carriage, and a file for each of the 64
  trace programs (each compiles with dxc 1.10, binds no structure).
- Run c3nort1 (`LARP_RAY_TRACING=0`, bench suburbs-south): all 64 files loaded from the set, no
  `has no replacement` line, no device loss; 13 trace programs dispatched (c3nort2 names them).
- Its sun march took the depth texture's allocated size (4296x1800) for the picture in it (the
  title renders 2144x896 at most, `upscaler: ... max_render`): the march now takes the size the
  programs themselves use (camera words 76 and 80).
- Run c3nort2 (the same, with that fix and the dispatch line): the 13 programs above are the set's
  only ones the title ran there (`ray tracing off: a program of the set ... dispatched`, 13 lines);
  none of the 20 RTShadowTrace32 programs. The near sun shadow there is RaytraceShadows_Mixed's
  (0873f80dd84a3c5c), and with the fix its march finds casters on screen: the tree's shadow on the
  road, the trailer's, poles and trunks (shots against c3beat2); the 16-pixel sun tiles on walls
  are gone from the shots. Contrast 18.1 to 19.1. Warnings: Streamline's frame-rate notice (31) and
  long frames (3), both also in ray-traced runs (c3conx2: 3 and 1), more here; no ERROR, no RAW.
- Run c3nort4 (the default, with the screen-space march in the two miss passes, b48d48f8304e5bd3 and
  06bb6e728c7c99bf, through `.inputs`): both ran from the set; inputs total 8799 = bound 5863 + null
  2936 (all null_no_source: t242, 3102e95d21de2555, never runs; 2088 of the bound from an earlier
  frame's source); t240 the radiance cache (R11G11B10_FLOAT 1072x448), t241 the depth (2144x896).
  No ERROR, no RAW. Out of the sun nearly black (dark 14.0 % against c3nort2's 0.9 %), blotches on
  shop windows: the heap places ("The dark shade"), fixed in c3nort11.
- Frame cost on the 5090 (c3nort13a/b, `LARP_CARD_TIMES`, on then off): the card's graphics queue
  25.84 against 26.02 ms a frame. Off adds CS_ScreenProbe_RayMiss's march (2.18 ms), CS_RayMiss's
  (0.05) and the title's own f8425d3c03df62a0 (0.21) and 940c2635dc1312f4 (0.05); it drops the
  structures' builds (0.90) and the trace programs (6d7fe7745ab9c6d8 0.38, 5a51983c7d66607b 0.20,
  a53a7977fe762268 0.10, 2fe078146e7045ff 0.08). The frame (about 50 ms) is the title's world step
  on the processor, 42.4 and 51.3 ms in two on runs (c3nort12a/c): the fps gaps of c3nort12 and 13
  are that drift, not ray tracing's cost. Where the card bounds the frame, b48d's march is the cost.
- Its picture against c3beat2 (ray tracing on, the same spot): the sun's shadows from casters on
  screen are missing (a tree's on the road), and walls show blocky dark tiles.
