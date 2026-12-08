# Core 2: recording, barriers, indirect and submission

How core 2 records the title's list calls inline into host lists and submits them. The
translator side of the contract (records, windows, user data) is in
[descriptors.md](descriptors.md) "Core 2". Overview: [core2.md](core2.md).

## Rules

- **Inline.** The title's list calls record on its own recording threads into a host
  `ID3D12GraphicsCommandList7` the core 2 list owns: no thin stream, no list threads, no line
  of recordings at `Close`. (code list.rs)
- Per call the CPU only forwards words (R1): root tables become their 32-bit title addresses,
  root constants are copied, root views become title addresses (2 dwords), the pipeline is a
  cached host PSO; draws and dispatches go through as they are. (code list.rs)
- Budget: ≤ 2 µs per GPU work item, ≤ 0.3 µs per setter. Benchmark
  `core2::tests::recording_cost::recording_costs_under_load` (`--ignored`, release+diagnostics; a
  game-shaped load, 1 or 5 title threads, caches warm or cold) after C2R, µs a call, 5 threads
  cold: indirect execution 1.55 (D3D12 1.11; floor 0.77-0.87), dispatch 1.50 (1.16), barrier call
  3.29 (2.07), close+reset 10.2. D3D12's own time is 60-77 % of a call; `ExecuteIndirect` is the
  driver's dear call (~0.4 µs warm, ~1.1 cold); `Close` 5-14 µs on the title's thread. (test recording_costs_under_load)
- Cost rules (C2R): no reference counts per call (`list::Binding`); pipelines kept per recorder
  (`list::Pipes`, up to 1,024, indexed by title pipeline and targets exactly (compute ones under
  no targets), forgotten when any title pipeline goes: `crate::pipeline::gone`; a full recorder
  replaces in turn an entry not bound in the recording now, 16 tried; 256 replaced 1,927.9 a
  frame in core2sp2, see Unconfirmed); what a binding derives from a host pipeline (plan,
  reach, writes, name) made once, at its first binding (`list::Derived`, `HostPipeline::core2`); command
  signatures per recorder (`indirect::Signatures`); root constants rebuilt only when a source
  changed (`Recorder::roots_dirty`, `roots_from`), and the card-read set given the root views'
  reach only when the title's arguments or the pipeline changed (`reads_dirty`, `reads_from`,
  C2REC: not when only the host list's words were lost to a pass of ours); counters striped by thread
  (`list::Striped`) or handed on at close; a texture's resting UAV state kept on it
  (`HostTexture::resting_uav`); jobs tables and 4 MiB scratch buffers from a shared pool
  (`indirect::Scratch`, `Pool`; tables cut from 64 KiB chunks, 7 a chunk); pairs reset on our
  thread `core 2 pair resets` (`list::recycle_later`). Diagnostics split each kind's time into
  ours and D3D12's ("indirect executions N (x us each, y in D3D12)"). (code list.rs)

## Lists (`core2/list.rs`)

- A core 2 list has its own function table (every recording method of core 1's table; test
  `every_recording_method_is_core_2s`). A submission takes the pair (`detach`); a pair that ran is
  reused (`recycle`). (test every_recording_method_is_core_2s)
- Root tables, constants and views are kept by root parameter as the title sets them. When the
  pipeline changes, a **plan** is made from each stage's `HostShader::user_data`; a draw or
  dispatch fills each stage's user data from it and sets root constants only when they differ. (code list.rs)
- Pipelines from `pipeline::host_pipeline_for` (root signatures: user data only, no root views). (code list.rs)
- The cache check (C2PIC, `VICTORY_CORE2_PIPE_CHECK=<n>`, off): every nth pipeline a recorder
  serves from its cache is compared with a fresh `host_pipeline_for` for the bound
  targets (host pipeline and root signature). The recording line adds "found ones checked against
  a fresh look-up: ... the same + ... ANOTHER + ... none now"; the first 8 ANOTHER are warned
  ("core 2 pipeline check"). ANOTHER above 0 means the cache hands out a wrong pipeline. (test a_pipeline_found_again_is_checked_against_a_fresh_look_up)
- Vertex and index buffers are arena addresses (outside the arena: empty views). Render targets
  and depth are host textures with views in a per-thread CPU heap. Bottom-of-pipe value writes are
  `WriteBufferImmediate` into the arena. Buffer copies and `CopyMemory` go arena to arena, split
  at 4 GiB lines. (code list.rs)
- Clears, copies, resolves: `ClearUnorderedAccessView*` through the record at the title's handle
  (`views::clear_target`); `CopyTextureRegion` with arena footprints (host alignment 512-byte
  offsets, 256-byte rows, else refused and counted); `CopyResource`; `ResolveSubresource`.
  `Recorder::around` moves textures to the op's layout and back. Destinations are the card's:
  textures marked card-written, memory landed after the flight and marked for detiling. (code list.rs)
- Lists submitted again without reset (the first submission of each frame; five prebuilt sync
  lists): a closed list's host pair is shared (`list::Closed`) and recycled when the last share
  goes. Test `a_list_recorded_once_runs_every_time_it_is_submitted`. (test a_list_recorded_once_runs_every_time_it_is_submitted)
- Every call core 2 refuses is dropped, counted and logged once (`list::drop_for`): system-clock
  timestamps, dispatch arrays over 65,535 groups, copies off footprint alignment, topologies
  without a host form (quads, fans, rectangles; core 1 expands on the CPU, which R1 forbids),
  depth twins of depth+stencil. Drops at the bind are also named by program on the 5 s line "draws and dispatches
  dropped per frame" (`Recorder::drop_named`). (test builder_stages_run_only_where_core_1_runs_them)
- Core 2's draws and dispatches count in core 1's counters (`list::count_core2`,
  `draw::count_host`), so the frame line, panel and probe see them. (code list.rs)
- Heaps are set before the first indirect pass or clear (`Recorder::heaps`; run core2b died in
  the driver without it; test `an_indirect_dispatch_first_in_a_list`). (run core2b)

## Barriers and layouts (`core2/barriers.rs`)

- The title's barrier stream is complete for the console. Legacy barriers, barrier groups and
  pipeline syncs become one `Barrier` call per title call: buffer, UAV, aliasing barriers and raw
  flushes (`FlushPipelineX`, `Sync*OfPipeX`) merge into one global barrier; texture transitions
  become layout changes (`layout_of`); decompression calls are dropped. (unverified)
- **Host textures rest in `COMMON` between lists** (`barriers::rest`, `Layouts::rest_all`), are
  created in `COMMON` (`resource::creation_state`); RT/depth binds fix the layout and set it back.
  Exception: a texture left for unordered access stays so (`barriers::resting`), since shader
  writes through records are not seen as binds. Resting is known by close order, not run order. (test textures_rest_in_common_between_lists)
- **Every barrier's sync comes from its accesses** (`barriers::sync_for`, `fitting`), using a
  table of the debug layer's own verdicts (`ACCESS_SYNC`, test
  `barrier_syncs_agree_with_the_debug_layer`, run with the debug layer and `--include-ignored`).
  The hand-written table was wrong three times (core2a, core2d, core2dbg device failures).
  Before recording every barrier is checked (`compatible`); outside tests mended and counted. (test barrier_syncs_agree_with_the_debug_layer)
- Layouts and accesses fit the host texture's flags (`barriers::allowed`, `for_texture`,
  `accesses`): a barrier into UAV on a texture without `ALLOW_UNORDERED_ACCESS` takes `COMMON`
  (run core2c died on that). (run core2c)
- **Depth twins** (driven by barriers): at a title barrier into UAV on a depth texture the colour
  twin (`resource::Twin`) takes the depth's texels; out of it the depth takes the twin's
  (`barriers::TwinMove`, `Recorder::twin`, `Recorder::settle`). Test
  `depth_twins_follow_the_titles_barriers`. (test depth_twins_follow_the_titles_barriers)
- `VICTORY_CORE2_LAYOUTS=1` (diagnostics) follows every texture's layout by the title's stream and
  logs disagreements. (code barriers.rs)

### What the barriers wait for (C2CH, `barriers::waits`)

- Every title pipeline sync (`Sync*OfPipeX`, slots 129/130) is a full flush (`ALL` to `ALL`)
  whatever its flags; legacy UAV barriers and buffer transitions are global `ALL` barriers;
  fix-ups and rests take wide syncs from their layouts. On the console, flags of cache work only
  (no partial flush, idle or DMA sync) do not stop the command processor; core 1's log (bandfix3)
  shows such syncs (0xc3c0, 0xc380, 0xc280) beside 0x100000 (compute) and 0x700000 (CS+VS+PS).
  Whether a bottom-of-pipe cache sync waits there is not known. (code list.rs, barriers.rs)
- Line "core 2 barrier waits per frame (C2CH)": host barrier calls, those waiting for all; by
  origin (ours, title legacy, groups, pipeline syncs, fix-ups, rests, patch passes) and widest sync
  before; pipeline syncs by flag class; legacy kinds. Self-check: origins less patch passes = the
  barriers line's calls. runlog `bw_*`. (code barriers.rs)
- Bench `core2::tests::barrier_cost::barriers_between_small_calls` (`--ignored`), RTX 5090: a
  barrier adds 1.0-1.8 µs after tiny dispatches, 2.7-5.9 after small and medium ones, 8.7-10.2
  before an empty indirect dispatch; a flush costs what a compute-only barrier costs.
- Inferred: core2ch5's 1,447 barriers plus 322 patch-pass ones cost the card about 4-9 ms of ~29.5;
  removable: cache-only syncs, fix-ups, rests (`bw_*_cache`, `bw_bind`, `bw_rest`).

## Indirect (`core2/indirect.rs`)

- Host command signatures per kind and stride; draws' and dispatch arrays' arguments and counts
  read in place from the arena, unchecked (offsets below 4 GiB of each buffer). (code indirect.rs)
- One patch pass per stretch (opened at the stretch's first patched execution, reading a jobs
  table the CPU fills while recording; stretches end at barriers, dispatches and list end; reads
  title memory through the 512 MiB piece views `at::write_window_pieces`):
  - mesh records (X, Reserved0, payload) → (X, 1, 1). The console's record
    (D3D12XBOX_DISPATCH_MESH_X_ARGUMENTS) runs X groups along X alone; the title writes its
    terrain chunks as (X, 0, 0). See history 2026-12-02 beach sand. (test console_mesh_records_run_their_groups_along_x_alone)
  - dispatches over 65,535 groups into pieces, a signature setting `USER_GROUP_BASE_X`. (test dispatches_past_65535_groups_run_in_pieces)
- **A global barrier before each patch pass** (`indirect.rs` `job`; `VICTORY_CORE2_PATCH_WAIT`, on):
  the title culls on the card (a compute dispatch writes records and counts, then a barrier for
  indirect argument reads, then `ExecuteIndirect`); our pass in between reads them as unordered
  access, which the title's barrier does not order. Without it the pass read zeros: core 2's
  world had no meshes (C2V2). (test records_the_title_wrote_just_before_run)
- The pass walks an execution's records, 64 threads a job, always within D3D12's group limits
  (mesh X past 65,535 runs none; dispatch Y, Z at most 65,535; as core 1); `VICTORY_CORE2_CLAMP=1`
  clamps runaway counts besides. (test out_of_range_group_counts_never_reach_the_card)

### Joined executions, root signatures, builder checks (C2REC)

- **Joins** (`VICTORY_CORE2_JOIN`): patched executions of one pipeline, root and words as one
  `ExecuteIndirect`; core2ch2: none of 7,086 joinable. Root signatures (core2rec3): 2,095 set a
  frame, 77 % after one of the same shape. (test joined_executions_run_what_each_would)
- **Shared root signatures** (`VICTORY_CORE2_SHARED_ROOTS`: on, `0`, `turns`; cache `cache-core2-sr`;
  `pipeline::host::share`): one root per kind and stages: constants of 60 dwords (one stage) or 28
  (two) a stage, and 16 heap samplers at `s0`; static samplers become heap samplers (`heap_sampler`)
  in a block of core 2's sampler heap. More constants or samplers, root views, integer borders,
  filter 0x11 (`heap_reads_otherwise`): own root (counted). Root constants are kept by plan place
  with the parameter set from it (`Recorder::host_param`): under a shared root a place is not
  always one parameter. `turns`: each pipeline both ways, 15 s turns, `sr=`. core2rec6: root sets
  343 sharing, 1,974 not. (tests a_shared_root_parameter_set_from_another_place_is_set_again,
  every_decoded_sampler_state_samples_alike_static_and_from_the_heap)
- **Builder checks**: entries in the list's view heap skip the walks' VirtualQuery. (test rt_on)

### Root constants by their changed span (C2PACE round 5, `VICTORY_CORE2_ROOT_SPAN`, on)

- `flush_roots` sets a place's constants from the first to the last dword differing from what it
  holds (with an offset) when it holds the parameter and its words are known; else whole (`0`:
  always whole). After a dispatch in pieces the words are forgotten only when its signature sets
  `USER_GROUP_BASE_X`. Recording line: dwords set, span-only sets, sets with nothing known (runlog
  `host_constant_dwords`, `host_constants_span`, `host_constants_forgotten`). Test
  `core2::tests::root_constants_set_by_their_changed_span_run_alike` (card: same sums, 30 dwords
  against 60). Bench `recording_costs_under_load` (release): 2.42 µs an execution on, 2.35 off: no gain seen.

## Threads: sync, submit, present (`core2/fifo.rs`, `core2/present.rs`)

- **The line** (`VICTORY_CORE2_SYNC_THREAD`, on): every core 2 call whose order matters to
  submissions (`ExecuteCommandLists` with the lists' host sides taken at the call by
  `list::detach`, queue `Signal`/`Wait`, the present's part) goes into one line in call order and
  returns. Putting a submission costs the title's thread ~3.3 µs. (code fifo.rs)
- **`core 2 sync`** (normal priority) takes all calls since its last pass, runs one page sync,
  then hands the pass to **`core 2 submit`** (`VICTORY_CORE2_SUBMIT_THREAD`, on), which does the
  calls in order (`queue::execute_pairs`, `signal_now`, `wait_now`, `release_now`, `present`)
  while the sync thread syncs the next pass, at most one pass ahead (`AHEAD`). (code fifo.rs)
- **The promise holds:** a pass syncs before any of its calls are sent, so what the CPU wrote
  before each submission is in the arena before it runs; later writes may go with it (the console
  allows it; the title reuses memory only after a fence, set only after the work ran). (code fifo.rs)
- Between two submissions of one pass, textures the first one's copies dirtied are detiled before
  the second (`Textures::between`). `views::remake_after`: views of a refitted copy are made again
  once the card ran the submission two after the last counted. (code textures.rs)
- The view pool's quarantine counts a submission by the frame of the title's call
  (`views::sent(frame, ..)`). (code views.rs)
- **No deadlock:** the threads never wait for a title thread. Title threads wait only at
  back-pressure, at the entry of their call: a third present not yet taken (`PRESENTS_MOST` 2) or
  512 submissions. A panic ends the thread; the title's threads then do the line's work (logged). (code fifo.rs)
- **`core 2 present`** (`VICTORY_CORE2_PRESENT_THREAD`, on): the picture's list goes to the host
  queue with its own fence (`present::execute`), never through core 1's `Host::execute_own`; the
  submit thread waits only until the picture's copy is queued (`present::copy_sent`); the swap
  chain's `Present` runs while the next frame is sent. (code present.rs)
- The finisher is never called on the sending path. The lander copies on a compute queue of its
  own (`Lander::own`): it lands only bytes whose writer has run, so it need not wait behind the
  host queue. (code readback.rs)
- The present's read-back textures land on up to `VICTORY_CORE2_LAND_THREADS` (4) threads before
  the fences behind them are set; early sends (`VICTORY_CORE2_EARLY`) time mid-frame passes by the
  latest start and the card running out of work: [core2-chain.md](core2-chain.md). (code queue.rs, fifo.rs)

## Submission (`core2/queue.rs`)

- `queue.rs` hands `ExecuteCommandLists`, queue `Signal`/`Wait` and `release_held` to core 2, after
  `sync::at_submission`. Host lists go to the host's direct queue in the title's call order, each
  submission followed by a signal of our fence. Nothing is waited, compared or landed at the call;
  core 1's flights, line (`queue/behind`), cuts and write-watch askings are off. (code queue.rs)
- A finisher thread (normal priority) follows our fence: per finished submission it lands what
  copies and bottom-of-pipe writes put in CPU-cacheable title memory (`readback::after_flight`),
  sets the title fences behind it, recycles host lists, tells the view pool's quarantine
  (`views::sent`/`reached`). Line "written into title memory a frame" (~12 MB a frame in core2e). (run core2e)
- **Memory-value waits** (`Wait32/64BitValueX`, ~25 frame-number waits a frame between direct and
  compute): met by ordering: on one host queue by submission order, across the two host queues
  by host fence waits ("The host compute queue", `send_on`). A wait is met by a write already
  sent, by memory, or by an earlier list of the same submission (which splits it there);
  otherwise its queue holds until such a write is sent or a present forces it (`forces`,
  `VICTORY_WAIT_FORCE`, on). Held lists released later (`release_now`) keep their title queue
  and frame (C2C phase 2). (test memory_value_waits_are_met_by_submission_order,
  held_lists_are_timed_under_the_queue_they_were_given_to)
- A blocking `SetEventOnCompletion` (no event) waits for the finisher (10 s at most). (code queue.rs)
- Queries (`core2/queries.rs`): the card's timestamps on the host queue's frequency. (test queries_resolve_into_memory)

### Lists' uploads (C2RT round 17, `core2/uploads.rs`)

`allocate_upload` (`AllocateFromCommandAllocatorX`: the BVH builder's descriptions) hands out
64 KiB blocks of core 2's window, lowest free first, zeroed; on the console they live with the
list's allocator (GDK). At a `Reset` with a submission still in the air, core 2 keeps them with
the `Closed` until every submission of it has run. Letting them go at the reset (`VICTORY_CORE2_UPLOAD_HOLD=0`) lets the
next hand-out write over them before that list runs. Line "core 2 lists' uploads at the title's
reset" (`ul_*`): resets in the air, blocks held / let go / handed out again in the air by who named
them last (each adds up). Off (core2rq17): 320-408 blocks a second handed out again, all builder
stages'; on (core2rq18): 0, held ≈ let go, agreement 94-98 -> 99.5-99.96 %. On by default. (test
`a_reset_lists_uploads_stay_while_a_submission_of_it_is_in_the_air`)

## The host compute queue (C2C, `core2/queue.rs`)

- `VICTORY_CORE2_COMPUTE_QUEUE=1` (off by default): the title's compute lists (list type 2, its
  four compute queues' asynchronous work) are recorded on host compute lists and sent on core
  2's own compute queue beside the host's direct queue. Unset or anything but `1`: every title
  list on the direct queue. (code queue.rs; test the_compute_queue_is_off_unless_switched_on)
- **Off: it gains ~1 ms while the CPU is the wall.** Switched off for Jason's head (a card over it
  in 4 of 11 shots of core2c3, queue on; 12 of 12 right in core2c3off; Unconfirmed). core2rt3
  (queue off) broke the head in 9 of 9 shots: the queue is not that fault's cause, or not alone.
  (run core2c3, core2c3off, core2rt2, core2cq)
- One count numbers both host queues' submissions; each signals its own fence with it. Ordering
  stays the title's, as host fence waits (`send_on`): a memory-value wait met by a write sent on
  the other host queue, a title fence wait whose signal is there, and a title queue's own next
  submission there each wait on the card for that submission; a wait released at a present waits
  for all that was sent. Our detiling's head list waits for compute submissions that wrote
  memory; the compute queue waits for our detiling and tile mappings. (test
  memory_value_waits_hold_the_other_host_queue, title_fences_hold_the_other_host_queue_and_the_cpu)
- Barriers are made compute-legal (`barriers.rs`). Passes only a direct list holds (a depth
  texture's copies and twins, the stencil plane's draw, graphics layouts) are left out of a
  compute list (`direct_needed`) and that title list is recorded on direct host lists from its
  next reset. (test compute_lists_hold_the_titles_graphics_barriers,
  compute_lists_leave_depth_twins_to_direct_lists)
- Counters: submissions `compute_submissions`, `compute_lists`, `cross_waits`, `joins`,
  `direct_needed`; card split `busy_direct`, `busy_compute`, `overlap`. core2cq: 9.0 compute
  submissions a frame, title compute 2.17 ms of 21.65, both busy 0.83 ms. (run core2cq)

## Ray tracing off (C2V5, `core2/list.rs`)

- **Builder stages run only where core 1 runs them** (`Bound::builder` from
  `crate::pipeline::is_builder`, in `Recorder::bind`): a dispatch of one is dropped while
  `crate::pipeline::builder_runs()` is false (`VICTORY_BVH_BUILDER` unset or `0`), counted "no host
  pipeline: left out by a setting". With `VICTORY_BVH_BUILDER=1` they run, and so does hit shading. (test builder_stages_run_only_where_core_1_runs_them)
- **Reflection images cleared before their first writer** (`Recorder::clear_stale_reflections`,
  `Bound::reflections`: the first stage's UAV table entries of a `reflection_first` program such
  as `CS_DummyResolve`, `CS_RayBudgeting_Fill`): before the first dispatch in a recording, each
  R11G11B10 2D texture its records name is cleared to zero (`views::clear_target`), then a global
  barrier. `VICTORY_REFLECTION_CLEAR=0` leaves them. Counter `REFLECTIONS_CLEARED`. Without it,
  glass and eyes mirrored stale memory (and the panel's text). (test reflection_targets_are_cleared_before_their_first_writer)

## Tests

`--features diagnostics,victory-shader/host`, filtered `core2::`, ≤ 4 threads; W3's tests also
with `VICTORY_D3D12_DEBUG=1` (not the whole `core2::` filter: the debug layer turned on after
other tests made the device removes it). The tests are named beside each rule above.

## Known gaps

- Calls dropped by design: see "Lists". (code list.rs)
- Ray tracing: [ray-tracing.md](ray-tracing.md). (code list.rs)
- The host compute queue is off by default: with it on, an ordering between the host queues is
  missed (a card over Jason's head; "The host compute queue", Unconfirmed). (run core2c3)

## Unconfirmed

- **The lost card under `turns`** (core2rec5 85 s, core2rec6 83 s): both a few seconds after the
  first in-world change from sharing to own roots (the first sharing turn is in the loading
  screen); `host_stale` 0, shots clean, DRED armed but no fault and no breadcrumbs, reason
  DEVICE_REMOVED. Not named. The loss report now gives the removal reason, the DRED device state
  and video memory. Until named, run `1`, not `turns`.
- The barrier stream is complete (`VICTORY_CORE2_LAYOUTS=1`: 0 in a world run); every indirect
  execution has a one-argument signature (P0-2); the host frame recorder captures nothing under core 2.
- Whether 1,024 pipelines a recorder hold what its lists bind (C2REC; 256 replaced 1,927.9 a
  frame in core2sp2): "of them bound in the same recording" says if one recording binds more than
  a recorder holds. Wanted: replaced under 100 a frame, "lookup" under 1 ms.
- **Which ordering the host compute queue misses (Jason's head, parked 2026-12-02).** Measured:
  a card over the head with the queue on (core2c3, 4 of 11 shots), never off (core2c3off 12/12,
  core2rt2 10/10); core2c3's split self-check passed (0 of 18 windows), cross waits 10.0 a frame,
  compute 2.97 ms in 9.0 lists on 4 title queues. Cleared in the code: completion and recycling
  oldest first across both fences (`finish`); the detiling head list and the arena's mappings
  join the compute queue both ways (`ours_on_direct`). Candidates, none checked: an ordering the
  console gives free that `send_on` never sees; our passes' shared scratch (indirect patch, alias
  copies) on both host queues at once; RT-on-only work between the queues; the 64x320 strand
  texture at 0xd66400000 (C2V5d). To resume: a detector in `send_on` of a submission's reach
  against unordered writes in flight on the other host queue. (runs core2c3, core2c3off)
