# Shader translation and pipelines

How the title's console shaders become host DXIL, and how host pipelines are made, cached,
warmed and loaded. Descriptor lowering: [descriptors.md](descriptors.md).

## Translation

- Shaders are translated when the title creates a pipeline, from the bytes it passes (executable,
  archive or memory); converting ahead of time from files (`victory shaders`) is only a warm-up. (code)
- `victory_shader::ir::build`: a native GFX10 program to SSA, one instruction per machine
  instruction. `victory_shader::structure` removes EXEC: lane masks become per-lane booleans,
  wave-wide mask tests per-lane branches; vector instructions keep a guard only where a lane can
  reach them with EXEC clear. `victory_shader::resource` traces each descriptor and scalar address
  to its root parameter (table, heap, root descriptor, constant); a descriptor a waterfall loop
  reads from the first lane (`v_readfirstlane_b32`) is traced to the per-lane load or choice and
  accessed with a non-uniform heap index in one pass. (code)
- `victory translate <rpf or folder> [--validate] [--pipelines] [--list]` runs every shader found
  (containers, SGD5 files) and lists what it cannot handle; `victory shader-info <container>
  --disasm` shows the ISA; `VICTORY_EMIT_DUMP=<dir>` dumps emitted modules. (code)
- The cache is keyed by `TRANSLATOR_VERSION` (and the core 2 contract version); bump it after any
  translator change and refill the shader and pipeline caches once at the end of translator work.
  `VICTORY_SHADER_FRESH=1` re-translates entries an earlier build made. (code)

### Dispatches over 65,535 groups (translator v14)

- D3D12 runs at most 65,535 groups along a dimension; the console and AMD cards run more. Every
  compute program that reads its group number along X adds a host word (`USER_GROUP_BASE_X`,
  `emit::lower` `group_x`, the counted-threads prologue included); 0 when a dispatch runs whole. (test wide_dispatches_run_in_pieces_of_every_group)
- Core 1: direct dispatches up to 2^20 groups run as several `Dispatch` calls (`draw.rs`
  `dispatch_pieces`); indirect records of such programs become jobs "in pieces" of the batched
  clamp (`indirect::batch`, `in_pieces`: one `ExecuteIndirect` of ≤ 17 commands). AMD cards run
  them whole. Core 2 does the same in its patch pass ([core2-recording.md](core2-recording.md) "Indirect"). (test warp_wide_dispatches_run_in_pieces)
- Core 3: indirect ones of the programs in `indirect.rs` `OVER` run in as many parts as the render
  size can need (`parts_for`: 8 groups a 16x16 tile; 3 at 3440x1440, 4 at 3840x2160); groups left
  out are a WARN. (test a_dispatch_in_parts_runs_every_group_once)
- Without it the screen probes' final gather (`CS_FinalGather_0_1_1_0` asks 86,152 groups) lost
  2,578 tiles: the blocky band near the ground. Tests `batch_tables_place_pieces`, `wave64_tests::a_piece_of_a_dispatch_numbers_its_groups_from_its_first`,
  `a_count_of_threads_holds_across_the_pieces_of_a_dispatch`. (unverified)

### Wave64 programs on 32-lane hosts: the forms and the twin form

The RTX 5090 runs waves of 32 and refuses `WaveSize(64)` (`VICTORY_HOST_WAVE=32` for offline
translation). A console wave64 compute program tries, in order: the exact forms (as it is, without
early-outs, without skips, the allocation idiom per host wave, without skips with scalars
followed, wave-wide branches for named programs), then the **twin form**, then approximate
local-wave forms (each host wave its own wave; logged with `VICTORY_WAVE_APPROX_LOG`). (code)

- **Twin form** (`emit::twin`, `lower::with_twin_lanes`, `emit/twin_exec.rs`, `emit/twin_wave.rs`):
  host lane l holds console lanes l and l + 32, so a console wave is one host wave. Every
  instruction is lowered once per console lane with its own registers and EXEC bit. Per-lane
  branches are taken by the whole console wave (`structure::structure_wide`,
  `WaveActiveAnyTrue`/`AllTrue`); EXEC stays a guard on every vector instruction; per-lane loops
  go round while any lane is in them; ballots, `v_mbcnt`, `v_readlane`, `v_readfirstlane`,
  reductions read the console wave; DPP, `v_permlane16` and `ds_swizzle` stay in their half. LDS
  is accessed in the console's order (an LDS fence before each access); barriers stay. (test every_kernels_twin_form_on_the_card_computes_what_the_console_does)
- Since 2026-12-01 every wave64 program no exact form takes tries it (`VICTORY_WAVE_TWIN_EXEC=0`
  off; the cache is keyed by it only when off). Named programs (`VICTORY_WAVE_TWIN`,
  `VICTORY_WAVE_WIDE_ONLY`, `VICTORY_WAVE_TWIN_FIRST`) keep their translation, among them
  `02384a60` `CS_DefragHeap_ComputeRelocations` (checker MATCHES, barriers fences only). (code)
- Loops closed by a plain jump (`s_branch`) leave by their own exits at the 4,096 limit
  (`twin_wave::with_jump_exits`, `jump_loops`), so their barriers stay real. Programs using all
  32 KB of LDS number their waves in the title's last dword (`twin_base`), behind a second barrier. (code twin_wave.rs)
- The 23 programs that had no form (particle emitters, decal trails, `CollectTriangles`,
  transmission volumetrics, hair shadow masks, liquid trails) and 39 of 41 approximate ones now
  take it, all validated; DXIL 1.4-3.4x larger. Two stay approximate: 0a5d4f9047b3dce4 (scalar
  address from a lane's value), e4a9f58e3acfcf7b (per-lane descriptor some lanes keep). (test translation_digests)
- Tests `emit/twin_exec_tests.rs` (kernels `branch_exchange`, `append`, `lane_loop`, `jump_loop`
  against `victory_shader::exec`; on the card `every_kernels_twin_form_on_the_card_computes_what_the_console_does`;
  `VICTORY_TWIN_PROGRAMS=<folder>` for saved programs); `tests/translation_digests.rs` compares
  builds (62 digests changed, exactly the 23 + 39).
- Known limits: a DPP read of a lane with EXEC clear reads its register; a buffer write by one
  console lane read back by another of the same wave with no barrier is not ordered on the host.
  None of the 62 has been checked in game with `VICTORY_CHECK` (unverified).

### Graphics programs the validator refused (translator v11, branch `gfx-load`)

Census of all 26,084 programs of `shaders.rpf` (`VICTORY_HOST_WAVE=32 victory translate ...
--validate --pipelines --list`): since v18 every one validates and makes its pipeline. (run C2PIPE 1)

- **`PSV0` string table:** DXC writes each element's semantic name once per element, repeats
  included (`\0TEXCOORD\0TEXCOORD\0`); we wrote each name once (17,597 refused). `container::psv`
  appends each element's name. D3D12 never compared `PSV0`, so they ran anyway. Test
  `emit::gfx_load_tests::psv_names_each_element_its_own`. (test psv_names_each_element_its_own)
- **`GS_VoxelizeGeneric` (195 geometry programs):** the GS half of a merged ES+GS stage; user
  data 0-1 are a runtime table (dword 0xb8: where on-chip GS vertices start in LDS), patched to
  `s_mov_b32 0` (`gs::patch_driver_table`); translated to `gs_6_6` (`crate::gs`, `emit::gs`,
  `Host::geometry_pipeline` for `--pipelines`). Never made at run time: the title creates no
  geometry pipeline (none in 99,009 recorded). (test the_titles_geometry_programs_make_pipelines)

### Mesh outputs past 32 KiB (translator v18)

- 71 mesh programs (`MS*_VS_PedTransform*` with `Fire`, `TransmissionFire`, `_Decals`;
  `MS*_VS_Transform*Spatter*`, `*_Fire_AlphaPrepass`; `MS*_VS_Transform[Skin][D]`,
  `MirrorReflection*`) wrote 65-69 components x 128 vertices x 4 bytes on the host, over the
  validator's 32,768 (the cap counts every element's components at the vertex maximum rounded
  up to 32; 16-bit elements count whole: checked with DXC's `half4` outputs). The console's own
  outputs fit: its parameters of packed halves (`pack2`: two rows of four halves in four
  dwords) were two 32-bit rows each on the host. (code mesh_fit.rs)
- `mesh_fit::pack`: a mesh program over the cap carries such parameters as the console's
  dwords, one constant `uint` element of four components named `H16_` + the semantic of the
  parameter's first row, the largest saving first, until it fits. Its rows leave the 16-bit
  bookkeeping (`packed_halves::at` in `half_outputs`, `half_input_partners`); the export path
  writes the dwords as they are. (test mesh_outputs_past_32_kib_carry_packed_halves_as_the_consoles_dwords)
- The pipeline's pixel program is translated once more (`emit::mesh_for_pixel`,
  `with_packed_inputs`; not cached) reading those parameters packed: each half per vertex
  (`attributeAtVertex`), to f32, weighed with `SV_Barycentrics` as the console's
  `v_interp_p1ll_f16`/`v_interp_p2_f16` weigh P0, P1 - P0, P2 - P0 (`lower::packed_halves`).
  The title's pixel programs already read such rows per vertex where they weigh them
  themselves (pixel db07933e: 8 constant rows and `SV_Barycentrics`). (test mesh_outputs_past_32_kib_carry_packed_halves_as_the_consoles_dwords)
- Still over the cap after that (none of the 71 in the v18 census): per pipeline, the outputs
  the pixel shader does not read are left out on both sides (`emit::mesh_outputs_read`,
  `emit::with_mesh_outputs`). `HostPipeline::new` falls back to the whole ones with a log line
  if bindings differ. Tests `mesh_outputs_past_32_kib_keep_what_the_pixel_shader_reads`,
  `the_titles_mesh_programs_past_32_kib_make_pipelines` (`VICTORY_MESH_DIR`: a folder of the
  title's containers, `pairs.txt` of mesh and pixel hash prefixes). (test the_titles_mesh_programs_past_32_kib_make_pipelines)

### Exactness: the CPU executor and the in-game checker

- **CPU reference executor** `victory_shader::exec` (`crates/victory-shader/src/exec/`): runs
  GFX10 compute code with the console's wave64 semantics; covers all 2,682 compute programs;
  independent of the translator (own format table and semantics); unknown instructions are named,
  never guessed. Tests `exec/tests.rs`. (test exec/tests.rs)
- **In-game checker** `crates/victory-gpu/src/check.rs` (diagnostics builds): reruns a dispatch's
  program on the CPU on the card's bytes from just before it and compares its writes with the
  card's bytes after. `VICTORY_CHECK=<hashes>`, `VICTORY_CHECK_FROM` (first frame, 600),
  `VICTORY_CHECK_GROUPS` (4); results in `<VICTORY_CAPTURE>\check.txt`, one line a program:
  verdict (`MATCHES`, `MATCHES (nothing the card changed)` = weak, `DIFFERS`, `INCONCLUSIVE`,
  `ERROR`), first run (groups, SGPRs, views, bound copies), controls (driver invocation count,
  whole written copies changed), read divergence, comparison classes (`card - console:`). (code check.rs)
- Hooked only in `State::dispatch` (`draw.rs`); indirect dispatches and images (`Live::image`
  returns zeros) are not covered. (code draw.rs)
- Checker traps (keep fixed): `shadow::find` creates a copy (look with `shadow::peek` or
  `check::bound`); a UAV barrier does not order a copy after a dispatch (use
  `crate::host::wait_for_all`); early returns in `State::dispatch` must not leak plans; title slots
  change between frames (descriptors made at record time, `Live::made`); `View::Placed` buffer views
  (`resource[0] == 1`; address desc[10..11], length resource[4..5]); D3D12 UAV buffer fields from
  dword 2, SRV from dword 4. (unverified)
- Verdicts (Chapter 1 cutscene): `02384a60` exact; `8dd8d739` `CS_GenerateShaderBinOffsets`
  equal but weak; `369cbe90` `CS_Visibility` (wide form) not exact (704 of 6,656 dwords: LDS
  atomics with return in a lane-branch region, `lower::lds_meetings`). (unverified)

### The census, and the forms the tracker follows

In [shader-census.md](shader-census.md): the census over the book (`probes\Census-Book.ps1`),
what a translation costs, and the descriptor and address forms `resource.rs` follows.

## Pipelines: making, waiting, workers

- Code: `crates/victory-gpu/src/pipeline/` (`make`, `host`, `known`, `library`), `apps/victory`
  `warm`.
- Core 1 policy: a draw whose pipeline is not made waits within a budget of 500 ms a frame (all
  threads; `VICTORY_PIPELINE_WAIT_ONCE` off), and with the launcher's `VICTORY_PIPELINE_STEAL=1` a
  waiting thread makes one no worker has taken. (code make.rs)
- **Core 2 policy** (default under `VICTORY_CORE=2`): a call whose pipeline a worker is still
  making waits for it, up to 10 s a frame for all threads (`CORE2_WAIT_MS`, as passes over the
  screen; below the title's 30 s watchdog; `VICTORY_PIPELINE_WAIT_MS` overrides, `0` drops at
  once as before 2026-12-05), each pipeline waited for in one frame at most, never a steal. The
  first 64 waits log "core 2: a call waited for its host pipeline" with shaders, ms, `made`
  (it has a host pipeline: the call uses it) and `refused`; a call still dropped logs its shaders
  (first 16). Before, warm runs dropped one call a run: a variant (new target formats) first
  drawn in play, made 12-54 ms later (rb1a, rb1b, p1fixa). (test core_2_leaves_pipelines_to_the_workers)
- **One budget, one end** (`make::FrameBudget`): threads that wait in the same frame wait up to
  the same end, and the frame is charged the time someone waited. Until C2PIPE 2 the first waiter
  took all that was left of the shared budget, and a second recording thread that began to wait
  meanwhile found 0 and dropped its call: rb3 at 179 s dropped mesh `5342c03d0bd42212` + pixel
  `803a16fca6541b3f` ("0 being made") while another thread waited 32 ms for `dd7a65a2d5c70fe4`'s,
  and a later call waited 6 ms and found it made (the line's `made=true` was that call's; the
  drop's "0 being made" came before it: read from the order of rb3's lines, run rb3).
  (test threads_that_wait_together_share_one_end)
- Workers: ten general workers; `slow_limit()` = a quarter of them for known-slow pipelines no
  draw asked for (`slow-pipelines.txt`: every pipeline whose cold compile took ≥ 1 s). Under core
  2, two `REQUEST_WORKERS` (below normal) take only what draws asked for and passes over the
  screen, and a free general worker takes a known-slow one whatever the cap
  (`make::idle_takes_slow`). Tests `request_workers_take_only_what_was_asked_for`,
  `free_workers_take_every_pending_pipeline_asked_for_first`. (test request_workers_take_only_what_was_asked_for)
- **Early variants**: the title's precompiled pipelines name no targets, so only 857 of 9,619
  earlier-used pipelines could start at creation. The targets each was drawn into are remembered
  (`Cache\pipelines\early-variants.txt`) and those host pipelines start when the title creates the
  pipeline (2,017 early). A pipeline is listed by its parent key (`Variants::parent_of`): its
  shaders and the state its blocks and override records decode to (`describe`, no targets), not
  the blocks' bytes. Lines under the old bytes key are still read and listed again under the new
  one (`bytes_parent_of`). (test a_precompiled_pipeline_is_the_same_parent_whatever_its_unread_words_hold)
- **Started by key**: the decoded parent is a function of the host pipeline's key (the key
  describes the same state plus the targets; only rectangles hide the culling), so it does not
  change run to run. What the parent lists lack are keys drawn while they were keyed by bytes:
  after check6, of the early list's 10,251 keys the book holds 8,702 (2,416 compute, 662
  rectangles, 0 whose key made again differs); 2,508 are listed under their parent, 16 under it
  with other targets, 3,100 under no parent (2,568 mesh). check5 and check6 drew 477 and 372 of
  them at the draw. So at creation every set of targets any pipeline was drawn into
  (`formats_seen`, 63) is tried by key (`variant_keys`: one description of the state, a short
  tail per set) and those an earlier run drew (`drawn_before`, the early list without
  `VICTORY_EARLY_ALL`) start too. The save line counts `variants_at_draw`,
  `variants_drawn_before` (made at a draw though an earlier run drew them), `variants_by_key`
  (= `by_key_parent_listed` + `by_key_parent_new`; `by_key_rects`; `by_key_other_key` must be 0)
  and `formats_seen`; the first 16 started by key are named. Census of a cache: ignored test
  `census_of_drawn_keys_against_the_parents_lists`. (test a_host_pipeline_drawn_before_is_started_by_its_key_whatever_the_parents_list_holds)
- A cold pipeline cache drops hundreds of passes at world start: blocks round the player's outline,
  speckled skin. Trust a picture only when the panel reads PIPELINES BEING BUILT 0
  (`pipeline::making`; red while any is built). Record with `VICTORY_DLSSG=0`. (unverified)
- Every build logs, every 5 s, each dropped draw and dispatch by reason and program. (code)
- Ray tracing on means the cache must be filled and warmed with `VICTORY_BVH_BUILDER=1`
  (`Precompile-Caches.bat` sets it): with RT translations uncached, 0x218 translated
  `RTShadowTrace32*_Tiled` on the title's loading thread (~2 min each before rt-fit-fast) and the
  start screen stayed black. (unverified)
- The recording line tells missing pipelines apart (`pipeline::missing_kind`): "no host pipeline
  yet (being made)", "left out by a setting" (e.g. `VICTORY_BVH_BUILDER=0` leaves out 517
  `CS_RaytracingResolve` and 1 `CS_ScreenProbes_ActivateRays`), "refused or not translated". (code)
- Core 2's translations compile slower: 1.9x on ordinary pipelines, 7.6-8.0x on the three largest
  compute programs (DXIL 2.25x core 1's under `core2-v1`); `core2-v2`'s lighter lowering was the
  answer (see [descriptors.md](descriptors.md)). (unverified)

## Precompiled pipelines (device methods 0x1c8, 0x218, 0x1b8; from upstream)

- `crates/victory-gpu/src/pipeline.rs`: `create_precompiled_graphics` (0x1c8),
  `create_precompiled_compute` (0x218), `create_derived` (0x1b8, derived pipelines with overridden
  state, `Variants::overrides`). Programs are looked up in an index of the title's containers
  (`crates/victory-gpu/src/precompiled.rs`, on disk `Cache\precompiled\`, `index.txt`), written only
  by `victory shaders`; without it every call misses ("code not in the precompiled index"). (code pipeline.rs)
- Index of shaders.rpf: 26,084 programs in 25,889 containers (Vs 2,191, Ms 8,765, Es 195, Ps
  12,056, Gs 195, Cs 2,682); the only multi-stage containers are 195 `Es+Vs`. (unverified)
- 0x1c8's mesh program is word 13 (size word 14); the vertex pair words 9-12; the pixel container
  word 5. `VICTORY_PRECOMPILED=0|graphics|compute` (both on by default),
  `VICTORY_PRECOMPILED_MESH=0` refuses mesh pipelines, `VICTORY_PRECOMPILED_DUMP=<file>` writes each
  handed-out register block (ignored test `pipeline::known::tests::probe_precompiled_state_against_book`
  compares state with the book). A refused host mesh pipeline logs its whole `state=`. (code)
- 0x218 refuses programs that do not translate (the title then draws another way; a pipeline whose
  dispatches are all dropped leaves its pass empty). Root-constant programs are handed out by default
  (`VICTORY_FSPX_CONSTANTS=0` refuses them). (run constdefault)
- The variants: `host_pipeline_for` books each 0x1c8/0x1b8 variant's resolved state; `warm`
  rebuilds them (needs `VICTORY_CACHE_DIR`, `VICTORY_DATA_DIR`, `VICTORY_GAME_DIR` as in
  `Precompile-Caches.bat`). (code)
- `7f61193d2c0e5f22` (`weatherParticle:CS_BeginUpdate`, shaders.rpf) was refused by the driver
  with E_OUTOFMEMORY in every run until translator v18 (below, "Group-shared atomics that
  subtract"). One group: thread 0 picks the emitter cell near the camera, writes the update
  pass's counters and indirect dispatch records (groups = ceil(count / 1024)), and each thread
  takes its spawn request from a group-shared budget by atomic subtract. Without it the weather
  particles' update runs on stale or zero records. (test group_shared_atomics_that_subtract_make_pipelines_on_the_card_and_compute_what_the_console_does)

### Group-shared atomics that subtract (translator v18)

- NVIDIA's shader compiler (`nvgpucomp64.dll`, RTX 5090) asserts (a first-chance `int3` in the
  run's log) on a group-shared atomic that subtracts: `atomicrmw sub`, or `atomicrmw add` of
  `0 - x` in any form it folds to that (`x * -1`, `~x + 1`, `0 - u[0].x`), with or without the
  old value used. `CreatePipelineState` then returns E_OUTOFMEMORY. DXC's own output of
  `InterlockedAdd(lds[0], 0 - v)` fails the same; UAV atomics and adds of a constant do not. (code lds_atomics.rs)
- `Lower::ds` turns `ds_sub[_rtn]_u32 x` and `ds_add[_rtn]_u32` of a negation
  (`Module::negated`) into an add of `waveReadLaneFirst(0) - x`: the same value in every lane,
  a zero the driver cannot see. (test group_shared_atomics_that_subtract_make_pipelines_on_the_card_and_compute_what_the_console_does)
- How it was bisected: docs/history/shaders.md (C2PIPE 1).

## Pipeline state from the console's register block

- `GraphicsState::precompiled` (`pipeline/host.rs`) reads host state from the precompiled
  pipeline's register block. Offsets (verified offline: each handed-out pipeline's block against
  the title's own state, 2,408 pipelines, then 9,306 mesh pipelines, all matching): (test probe_precompiled_state_against_book)
  - 0xcc `CB_TARGET_MASK` (0x78 was wrong: depth-only proxy draws wrote colour, the black boxes on
    characters); no `SPI_SHADER_COL_FORMAT` filter.
  - 0xa0 `PA_SU_SC_MODE_CNTL` (bit 0 cull front, 1 cull back, 2 clockwise front face).
  - 0x9c `PA_CL_CLIP_CNTL` (bit 26 depth clip off).
  - 0xac / 0xb0 / 0xb4 poly offset clamp / front scale (1/16 units) / front offset.
  - Mesh pipelines: every register 0x54 bytes further (21 mesh-stage dwords first).
- Derived pipelines (device method 0x1b8) from a 0x1c8 precompiled base keep the base's register
  and layout blocks plus the title's override records, applied after `precompiled`
  (`pipeline.rs` `create_derived`). Refusing them ("base is a precompiled pipeline", ~42,700 a run)
  dropped NPC skin. Both faults were in pure upstream too. (code pipeline.rs)

## The book, warm and the host library

- The book: `known-pipelines.bin` (pipeline keys and state as a run computed them, variants
  included via `Variants::variant`) and `known-shaders.bin` (the title's shader containers). A
  warm needs both; a pipeline without its container is `NoContainer` (not marked done). Never feed
  `known-shaders.bin` to `victory shaders` (it filled the disk: 37 GB of 300 MB entries); rpf only. (code known.rs)
- `victory warm`: `--used` (the early list), `--longest <s>` (default 180), `--retry-bad`
  (`warm-bad.txt`), `--again`, `--these`, `--limit n`, `--jobs n`. Each warm process stores what
  it makes in a library part (`warm-parts\<pid>-<n>.bin`/`.txt`); at the end `known::merge` loads
  each part's pipelines under the run's names into the cache's `host-pipelines.bin`
  (`library::load_only`, no compile). A key enters `warm-done.txt` only once the library holds
  it. A warm process reads the cache's library first (`library::use_source_file`). Refusals go to
  `warm-refused.txt` (key and reason); a driver's refusal is marked done, a shader that does not
  translate is not (`done_when_refused`): the next warm tries it again. (code; test
  pipelines_whose_shader_does_not_translate_are_tried_again)
- A pipeline's library name is a hash of its kind, root signature, each shader's DXIL bytes and
  its state (`library::name`): a changed translation is a new name, made again by the next warm or
  run, never loaded stale. (code library.rs, host.rs)
- `victory warm --check [--used] [--limit n]` makes nothing: it loads each pipeline as a run would
  and reports loaded / not in library (`warm-check-missing.txt`) / refused / left out, with ms. (code)
- "of the early list are not in the book": a run with `VICTORY_PIPELINE_BOOK=1` books every key
  it creates, so keys still missing after one were not created by it: earlier builds' keys (the
  early list only grows) or variants only runs without the book drew. 1,549 of 10,247 after
  book1, none in `slow-pipelines.txt`; book1 drew none (its early list grew by 0). (run book1)
- Why the library matters: NVIDIA's driver cache (`%LOCALAPPDATA%\NVIDIA\DXCache`, keyed by the
  executable's *name*; fixed-size files, a 4 GB one and nine of 512 MB for `victory.exe`) does not
  keep the largest pipelines a ten-process warm makes; a run then compiles them again (seconds to
  minutes each). The host library does not depend on the driver's cache. The library is ~1.3 GB;
  with `VICTORY_LIBRARY_MAP=0` (GTA6_PC_CGBJ.bat) a run reads it into memory. (unverified)
- Warm with the `victory.exe` the game starts with, at the same path. (unverified)
- Experiments use their own cache (`VICTORY_CACHE_DIR`, e.g. `E:\VictoryRecord\cache-core2`): a
  core 2 run once overwrote the user's core 1 shader cache. (unverified)
