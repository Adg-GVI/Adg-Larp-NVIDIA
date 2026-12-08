# Core 2: overview, arena and frame model

Core 2 (`VICTORY_CORE=2`) emulates the console's memory model on the card instead of the GPU's
view of every resource on the CPU. Core 1 stays the default and the oracle until core 2 passes
in game. Sub-areas: [core2-sync.md](core2-sync.md) (CPU→card pages),
[core2-recording.md](core2-recording.md) (lists, barriers, indirect, submit),
[core2-textures.md](core2-textures.md) (textures, read-back, picture faults).

## Why core 2

- Core 1 spent ~400 ms of CPU a frame of ~645 for the process (no RT, `whatif` run), 25-45 µs
  for each of ~8,000 pieces of GPU work. It does per draw what the console does per page:
  re-resolve descriptors, refresh copies, check textures and states, declare and land writes. (run cp1)
- Every incremental change on that model since 2026-11-28 moved the frame 0-3 ms. The CPU is
  full (10.5 of 16 threads), so moving work between threads does not help. See
  [history/core1.md](../history/core1.md) and the "Lessons" table below. (run prof1)

## The five rules

- **R1.** Nothing per draw on the CPU depends on memory contents.
- **R2.** Coherence is per page and per visibility point, never per resource and per draw.
- **R3.** The card's copy is the truth for graphics memory. The CPU's copy is brought up to date
  only where the title's CPU will look (P0-2: the title read 0 bytes of landed memory). (run landc2)
- **R4.** Everything is bounded: no structure grows with play time; VRAM has a fixed plan.
- **R5.** Every piece has a diagnostics check against core 1 or a reference (`xg`, the GDK's
  builder, captures).

## The arena

- Every 64 KiB page the GPU can see (physical pages of the title's pool, committed graphics
  memory) has one home in VRAM. CPU-only memory is not in it. Bounded by the console's ~13.5 GB. (code arena.rs)
- Arena pages are keyed by **physical page**, not address: GPU-only remaps
  (`CopyPageMappings*`, `ClearPageMappingsX`) change the GPU's mapping, not the CPU's. A CPU
  write at *a* goes to the page the CPU mapping of *a* names (`xmem` tables); a GPU access goes
  through the tiles. Aliases share one arena page, so the "undeclared writer" class is gone. (code arena.rs)
- **Layout (P0-1):** 4 GiB reserved buffers made one after another at device creation, so the
  card puts them back to back (five tries of five): buffer 0 covers title addresses `[0, 4 GiB)`,
  buffers 1-14 the window `place` keeps (56 GiB from 28 GiB, else elsewhere or shorter:
  [core2-memory-map.md](core2-memory-map.md) "The window"), into which `xmem` packs the
  GPU-visible reservations. host = base + (title address − window start), no lookup. Every API
  offset is (buffer `offset >> 32`, `offset & 0xffffffff`); a mapping across a 4 GiB line takes
  two calls. Not back to back: each buffer keeps its own base (`Arena::contiguous`) and a span
  across two takes two pieces. (code arena.rs, place.rs)
- **Tile pool:** GPU_UPLOAD heaps (≤ 4 GiB − 64 KiB each; CPU writes the page itself at
  ~21 GB/s; the card reads them at ~1.4 TB/s, as DEFAULT). Pool pages keyed by physical page
  number, the title's runs kept contiguous, one mapping call per heap per batch. (code arena.rs)
- Shaders read title memory through raw **UAV** windows, one `RWByteAddressBuffer` per 4 GiB
  buffer at heap slots `[0, 16)` (`window_of`): 0 title addresses below 4 GiB, 1-14 the window,
  15 null (`WINDOWS`, `NULL_WINDOW`). Root CBV/SRV/UAV, vertex/index views and DXR inputs take
  arena GPU addresses anywhere. (code emit/core2.rs)
- Replaces: buffer copies and placement (`shadow.rs`), their CPU sides (12.5 GB SHARED),
  compares, landing merges, pulls, land card, per-view duplicates, root-view resolution. (unverified)

## Driver limits on the card (P0-1, `tools/arena-probe`, driver 621.24)

- Every API **offset ≥ 4 GiB** into a buffer is wrong: `CopyBufferRegion` and `ExecuteIndirect`
  offsets wrap mod 4 GiB; buffer SRVs are refused (device removed) unless they end by
  4 GiB − 64 KiB; buffer UAVs with FirstElement ≥ 2^32 are silently wrong. GPU addresses (root
  views, VB/IB, DXR) are right anywhere. Never use the copy engine at offsets ≥ 4 GiB. (test tools/arena-probe)
- A process gets ~1 TiB of reserved GPU address space, not 16 TiB; going over **removes the
  device**. Core 1's reservations count while both cores exist. (test tools/arena-probe)
- Tile mapping costs: ~110-125 µs CPU a call whatever its size (batch); 0.08-0.1 µs a tile in
  runs; 4-7 µs a scattered pool page. At the title's churn (~65 mapped, ~55 unmapped pages a
  frame, ~2 calls) ≈ 0.85 ms a frame. (test tools/arena-probe)
- Shader-visible heaps: CBV/SRV/UAV 1,000,000 (2,000,000 refused), samplers 2,048. (test tools/arena-probe)
- Quirk: a raw UAV of exactly 2^30 dwords bound through a **table**, in a program that never
  stores through it, reads 0 (FXC 5.1 and dxc 6.0). Title programs index the heap (SM 6.6);
  our read-only programs use root views or the 512 MiB piece views
  (`core2::at::write_window_pieces`, 120 slots after the windows). Test
  `core2::tests::whole_4_gib_raw_views_through_a_table` asserts the quirk. (test whole_4_gib_raw_views_through_a_table)
- A raw **SRV** of a whole 4 GiB buffer (2^30 dwords) removes the device at
  `CreateShaderResourceView` (DXGI_ERROR_INVALID_CALL; the UAV of the same size is fine); 512 MiB
  pieces (2^27 dwords) work. Probe `core2::tests::window_loads::a_whole_4_gib_raw_srv` (ignored).
  (test a_whole_4_gib_raw_srv, window_loads_against_read_only_views)
- **Window loads cost the same through a raw SRV as through the raw UAV** (C2C phase 3, bench
  `core2::tests::window_loads::window_loads_against_read_only_views`, `--ignored`, 2026-12-02):
  SRV piece / whole UAV 0.985-1.047 over one address a wave, a chain of those, coalesced, hashed
  and dependent per-lane loads at 64 KiB-128 MiB; a UAV piece alike. **Globally coherent** UAV
  loads are 1.5-31x slower (1.5-6.3x for one address a wave, 13-31x per lane in the L1). The
  census of 1,136 core 2 programs: 91.5 % of window loads are in programs with no window write,
  none of them coherent. So a read-only (SRV) path buys nothing on this card (not built), and a
  load must never be coherent unless it needs to be. (test window_loads_against_read_only_views;
  census 2026-12-02; what it means for the title's frame is inferred, no run)
- Title RAM cannot be an arena page (C2Z): tiles on heaps opened from CPU memory remove the
  device; placed on title RAM the card reads 26.3 GB/s (46x slower than VRAM). (test tools/arena-probe)

## Frame model (C2Q3, 2026-12-02)

- **The title's throttle keeps one frame in flight**: at present N the render thread waits
  (FUN_142474740 → FUN_144fb0ad0: `mwaitx` on the fence value's address, `Sleep(0)`) for the
  direct queue's fence value the submission thread signalled right after present N-1. It reads the
  value from memory (`fence::gpu_address`, slot 0x60): no `GetCompletedValue`, no event, so no hook
  of ours sees the wait. See [title.md](title.md) "The frame throttle". (title 0x142474740)
- **`C` (the chain)**: from a present's token put to its set = waiting for its pass to begin +
  the pass + the sends before it + the card's run of what came before (until the finisher's look
  that sets it begins) + the finisher's work before the set (C2CH). Where it goes and early
  sends: [core2-chain.md](core2-chain.md).
- **`R`**: the render thread's own part of a frame without the spin: the main thread (~4 ms),
  the subrenders' burst (~20 ms, of which ~11 ours), a little of its own. (run core2take)
- **`F = (C + R) / 2` while `C > R`**, and the spin `s = (C − R) / 2`. Every ms off the chain is
  half a ms off the frame until `C ≤ R`; then `R` bounds the frame. For 30 fps both must reach
  ~33 ms. (run core2take)
- "core 2 the title's frame split" line (`core2/threads/frame.rs`): `R`, `s`, `C` and `C`'s five
  parts (the card's and the finisher's also together, as before C2CH), medians and means; "chains
  whose parts do not add up to C" (must be 0); tokens matched to their presents. "One frame laid
  out": the median frame's waits with sites and wakers. (code core2/threads/frame.rs)
- `VICTORY_CORE2_TAKE_ALONG` (on): signals, waits and releases put while a pass syncs go with it,
  so the present's signal is never left for the next present (that race cost a whole pass in
  core2lev). (run core2take)

## Title threads and placement (C2Q, `core2/threads.rs`)

- `VICTORY_CORE2_THREADS` (on under core 2): per-thread slots of ours by kind, the title's waits
  (wrapped `WaitForSingleObject(Ex)`, `WaitForMultipleObjects`, `Sleep`, `EnterCriticalSection`,
  `AcquireSRWLockExclusive`, `SetEvent`, `ReleaseSemaphore`, `CreateThread`), wakers, a 5 s
  thread snapshot (`QueryThreadCycleTime`). Lines "core 2 threads per frame ... verdict" (one
  title thread ≥ 85 % busy, or the chain from the presenting thread) and per-thread lines. (code core2/threads.rs)
- `VICTORY_CORE2_SAMPLE` (on): `core 2 sampler` suspends the busiest threads every 2 ms, copies
  registers and up to 16 KiB of stack and unwinds with `RtlVirtualUnwind` ("running in ...") only frames inside the copy (`Stack::frame_in_copy`, line "core 2 sampler (C2CH)"; history/core2.md 2026-12-03). (code core2/threads.rs)
- **Levers** (`VICTORY_CORE2_LEVERS`; affinities only, never priorities): `turns` (cycles every two
  5 s windows), `turns:apart`, a list, `none`/`0`. Levers: as is, background work off
  (`SetBackgroundProcessingMode`; `VICTORY_D3D12_BACKGROUND=0` for a run), **ours apart** (our
  and the runtime's threads off the processors the title pins narrowly, masks of 1-6 processors,
  and their SMT siblings), title unpinned (`VICTORY_TITLE_AFFINITY=0`), subrenders unpinned,
  `workers` (C2REC: ours apart, and the title's non-subrender threads pinned only beside a
  subrender go to the rest: two job workers, title+0x221c1f0, priority 2, mask 0x1f00).
  **Default: `workers`** (C2REC; `apart` ours apart alone, `none` none): `R` medians as is /
  apart / workers 38.9 / 39.5 / 35.6 (core2rec2) and 38.4 / 39.9 / 33.8 (core2rec3). Before it,
  ours apart (core2lev3: frames 55.6 vs 67.7 as is). (test the_title_s_workers_on_the_subrenders_processors; run core2rec2, core2rec3)
- Found: no title thread is busy for the frame (a chain through waiting threads); the "D3D
  Background Thread"s burn ~90 ms a frame at idle priority. (run core2take)
- **The subrenders' burst** (C2REC): core2sp2 at 145 s, R 37; each subrender busy ~17 ms (ours
  12.4-14.2), ready without a processor 6.2-6.8, **asleep ~3.7 ms in 2.4 `Sleep(1)`s at
  title+0x4b06** (FUN_1400049b0: FUN_14005c280 found no usable command-memory segment; the frame's
  budget, `count - 4`, is waited for on an event instead). `VICTORY_TITLE_CMD_SEGMENTS=<n>` (off;
  hle `modules/cmdsegments.rs`, 8-256 × 256 KiB) writes the count (image+0xa943914, 32 when 0)
  before the title runs; its line says what was written, not what the pool was made with. The
  walk hands out the first entry whose word is −1 or whose fence passed once it reaches one at
  place ≥ 2; top bytes 5-10 are virtual timelines (FUN_142474880). **"core 2 the title's command
  memory at its sleeps"** (core2/cmdpool.rs) reads the pool at each sleep. **The cause (core2rec3,
  ~146 s): back-pressure.** Asked 216, made 216; listed 181.7 = free 0 + queue fence passed 2 +
  queue fence not passed 178.7 + virtual 0 + taken 0; out of the list 34.35; usable at place ≥ 2
  0 at all 65.5 sleeps a window; budget left 32.95. The segments wait for queue fences that pass
  when the card finishes their lists, ~1.5 frames behind: more segments do not help; the sleeps
  go when the chain shortens. (test the_walk_classes_the_list_as_the_title_does; run core2rec3;
  title 0x145c5ff00, 0x14005c280, 0x144dad000)
- **Ready without a processor** (core2ch2): on 0x1f00 the two job workers (priority 2) and the
  render thread (1); 12's sibling 13 a priority-15 thread busy 20 ms a frame. (run core2ch2)

## Measuring core 2

- **"core 2 time per frame"** (`core2::timing`, every build, every 5 s): the title's threads'
  `ours` (calls put in the line, list calls by kind, views, record copies), the sync thread
  (passes a frame, a synced pass split: write watch over MB in chunks, guards, diffs, exact
  ranges, textures), the submit thread (calls a pass, sends, presents), the present thread, the
  finisher, the title's stage. Time-stamp counter, striped by thread. (test spans_count_their_time)
- **"core 2 list-call parts per frame"** (`core2/callparts.rs`, every build, with the line above
  and over its window): draws, dispatches, mesh dispatches, indirect executions and (C2REC)
  barrier calls, split into lookup, binding, root constants, read-set reach, ray-tracing names,
  gives and check, texture watch, writes noted, the call's gives, indirect, D3D12 in five parts
  (ExecuteIndirect, pipelines, root constants, patch passes, other calls; their sum), checks
  (C2REC: "checks: builder", `BuilderCall`; `rtcheck::walk` as its own code, program look-up,
  memory queries, candidates; their sum), barrier layouts and batch, our passes, the rest.
  `VICTORY_CORE2_CALLPARTS_EVERY=n` splits one call in n a thread (16 unset, 0 none; parts scaled
  to every call's time). (test one_call_in_every_is_split)
  - "checks" in the indirect executions: 1.71 (core2ch2), 1.66 (core2rec2), 1.50 ms (core2rec3)
    after the builder's question went to calls not recorded: that question was not the cost.
    core2rec3 recorded 42 walks a frame (rt check line). Split since, not yet in a run. (run core2rec3)
  - Ray tracing's three parts must stay under 1 ms a frame together since C2V5's caches
    ([core2-read-set.md](core2-read-set.md) "Ray tracing with the builder on"). (code; no run)
  - Each part is its own time (a part inside another stops the outer one's clock); the parts add
    up to the call's two clock readings. Beside each kind: the list-call line's figure for the
    same window (cut together, `timing::list_calls`). (test a_calls_parts_add_up_to_its_time)
- **GPU time** (`core2/gputime.rs`, `VICTORY_CORE2_GPU_TIME`, on, every build): one query heap of
  524,288 timestamps (chunks of 64), a READBACK buffer mapped once. Every title list stamps its
  first and last command and resolves in the list itself (`HostPair::stamps`); ours (detile
  heads, read-back lists, the picture via `gputime::Bracket`, the lander) too; the finisher reads
  them (`gputime::poll`). Nothing waits for the card. (code gputime.rs)
  - `VICTORY_CORE2_GPU_DETAIL` (one frame in 32): stamps at every pipeline or call-kind change
    (`HostPipeline::name`), around our passes (indirect patch, alias copies, depth twins and
    planes, the ambient stand-in, the textures' rest at a list's end) and the title's barriers;
    the 5 s line "core 2 on the card" lists top lists and pipelines. (code gputime.rs)
  - Core 2 puts no `Wait` on any card queue but between its own two (direct and compute, with
    `VICTORY_CORE2_COMPUTE_QUEUE=1`, off by default), so card idle = waiting for work to be sent. (code queue.rs)
  - Under core 2 the panel's GPU BUSY and the "card's clock per frame" line are the union of
    stamped stretches (`gputime::busy_us`). Before C2G they counted core 1's sends only, so core
    2's "GPU BUSY 96 ms" in core2k was the frame, not the card. (run core2k)
- **The card's time split** (C2C phase 1, merged 1dfb4f2; `gputime.rs` "The split"): line "core 2
  card split" every 5 s as `key=value`; read it with `python probes\runlog.py card <tag> [<tagB>]`
  or MCP `run_card`; `cs_*` fields in `summary` and `compare`. (code gputime.rs)
  - Every frame: `busy`, `idle`, `gaps` (between the lists of one submission), `waiting` (idle
    less the gaps: the card waiting for work to be sent), the title's lists by the kind of title
    queue they were sent for (`title_direct`, `title_compute`, `title_copy`, `title_other`; kinds
    from the title's CreateCommandQueue, 0 direct, 2 compute, 3 copy, registered in
    `queue::create`; `other` = a queue not known), and ours (`detile`, `readback`, `picture`,
    `lander`). By host queue (C2C phase 2): `busy_direct`, `busy_compute` (core 2's compute queue
    with the lander's) and `overlap` (both busy at once). (code gputime.rs)
  - **Self-check** (C2C phase 3): each title list is tagged at the title's `ExecuteCommandLists`
    with the queue it was given to (`gputime::given`). Per window `given_<kind>` (lists the title
    gave queues of that kind, a frame) against `lists_<kind>` (lists the split counted under it);
    `misfiled` (counted under another queue than given), `not_given`, `no_host` (named lists with
    no host list), `check_failed`, `check=ok|FAILED`. A failure (more than 2 % of a kind's lists
    plus a frame's lists off, or any list misfiled or not given) logs the warning `core 2 card
    split: SELF-CHECK FAILED` naming the kinds: the window's split figures are then not to be
    reported. `runlog.py card` prints the check and in how many windows it failed. Test
    `core2::gputime::tests::the_split_checks_its_lists_against_the_titles`. (test
    the_split_checks_its_lists_against_the_titles; run core2c3, queue on: FAILED in 0 of 18
    windows, direct given 219.0 counted 219.0, compute given 9.0 counted 9.0, misfiled 0)
  - Frame places (C2CH, `put_*`, `sent_early`, `put_check`): the title lists' card time by how
    long before their present they were given, and sent before it ([core2-chain.md](core2-chain.md)).
  - Detail frames (`d_` ms, `n_` counts): the title lists split whole into our passes (`d_patch`,
    `d_alias`, `d_planes`, `d_ambient`, `d_rest`), barriers, list heads, calls by kind (`d_draw`
    ... `d_xdispatch`, `d_xarray`), pipelines with no call (`d_uncalled`), and calls by µs a call
    (`d_pc_*`); `d_sum` = `d_title`. Timestamps are bottom-of-pipe and detail frames run ~2 ms
    slower: read the `d_` figures as shares. (code gputime.rs)
  - core2card (read set, mid pass 50, RT off): chain 49.1 = waiting 0 + pass 9.3 + sends 2.5 +
    card and finisher 27.3, `R` 28: the card's time is on the chain. Card busy 22.9, idle 17.5
    (waiting 16.6). Title lists 22.2 (direct 13.9, compute 0, other 8.24); ours 2.7 (patch 0.59,
    alias 0.72, planes 0.22, ambient 0.30, read-back lists 0.62). Calls: xdispatch 6.2 ms (543,
    12.3 µs), dispatch 5.5 (1,955), xmesh 4.3 (4,897, 1.0 µs); 20 calls of ≥ 100 µs take 4.8 ms;
    heaviest xdispatch `be6ce5d849d51127` at 764 µs a call. (run core2card)
  - **core2card's `other` 8.24 was not async compute.** It was held lists (behind memory-value
    waits) that `queue::release_now` sent without their queue: lists of both kinds, 83.5 a frame,
    ~6 ms of them direct-queue lists. C2C phase 2 keeps each released list's queue. core2cq (as
    core2card plus the host compute queue): busy 21.65, title direct 19.57 ms in 212.8 lists,
    compute 2.17 ms in 8.8 lists on 4 queues (one 1.2 ms, three 0.24-0.40), other 0; both host
    queues busy at once 0.83. The title's async compute is ~2.2 ms a frame; the direct queue's
    19.6 ms is the card lever. Heaviest pipelines (ms a detail frame): compute
    `be6ce5d849d51127` 0.66-0.71 (one call), mesh `89a622617919c92a` 0.38-0.47, compute
    `fc5e66f8f873d3bb` 0.37-0.44 (19 calls), mesh `df4b2c7798c14c90` 0.29-0.33. (run core2cq; the
    "~6 ms direct" is core2card's 8.24 less core2cq's compute 2.17, two runs)
- **Card census** (`crate::cardcensus`, `VICTORY_CARD_CENSUS=1`, every build, both cores): one
  frame in 5 s, every draw, mesh dispatch, dispatch and indirect execution in a pipeline
  statistics query of its own (`PIPELINE_STATISTICS1`); for patched executions the pass's counts
  beside it. Line `card census (core N, frame F)` by kind and the eight busiest target sets. At
  `VICTORY_CARD_CENSUS_TABLE` seconds (60), or when `card-census-go` appears in
  `VICTORY_DATA_DIR`, a table `card-census-c<core>-<frame>.tsv` keyed alike in both cores: run
  each core once and compare. Off, a call costs a relaxed load and makes nothing (until C2PIC its
  objects were made, and "card census: on" logged, in every run). (test the_card_census_counts_what_each_call_ran)
- **Page check** (`core2/pagecheck.rs`, `VICTORY_CORE2_PAGE_CHECK=1`, every build): every 5 s
  ~64 random 64 KiB tiles the card reads (GPU-only window, physical-page views, committed,
  CPU-window views) compared in title memory and in the arena; a differing 4 KiB page is read
  again after the next pass: written meanwhile, put since, or **STILL DIFFERING**, then named by
  place, discovery path and class (MISSED = the CPU wrote it and no pass put it; the card's; title
  zeros; no snapshot). Line "core 2 page check". Pages the card writes differ by design.
  Its reads (~4 MB of the arena, uncached) once made the longest frames (185-250 ms in core2mid,
  70-105 without it); since C2RS they are spread at ~0.5 ms a pass, and it samples the card-read
  set's long ranges apart ([core2-read-set.md](core2-read-set.md) "The guard and the census"). (run core2mid)
- **Growth log** fields `c2_*` (see [core2-sync.md](core2-sync.md)); `c2_views_straddling` must
  be 0. (run core2j)
- Read a run's log with `python probes\runlog.py summary|series|compare|grep|runs` (never the
  whole log).

## Memory plan (R4) and the card's budget

- VRAM plan: arena ~11-13.5 GB, host textures ~4-6, targets ~1-2, DXR ~1-2, views/records/
  staging < 1: ~20-24 GB against the 29.2 GB budget. No CPU sides of copies. (run core2idred)
- Bounded: pools evict, per-frame structures are rings, a diagnostics line every 5 s prints
  each pool's size. (unverified: sizes flat after warm-up)
- The card: the title's own work ~21-25 ms, RT ~3-8, ours ~2-4 (estimate). Levers (measure one
  by one): the title's direct queue's work (19.6 ms in core2cq); the title's compute queues on
  a host compute queue is built (C2C, `VICTORY_CORE2_COMPUTE_QUEUE=1`, off by default: on by
  default it broke Jason's head in core2c3, an ordering between the host queues not found yet;
  both busy at once 0.83 ms a frame in core2cq; its chain 46.55 against core2card's 49.1, two
  runs, not an in-run A/B; parked: in core2c3 (RT on, queue on) the frame is 59.2 ms and the
  card busy 22.53, idle 36.89, of it waiting for work 35.86, so the CPU is the wall; the title has 1 direct, 4 compute, 1 copy queue;
  [core2-recording.md](core2-recording.md) "The host compute queue"); remaining trace walks to
  ray queries; the 23 wave64 programs' twins; frame generation off when measuring. Sizes in core 2 runs:
  output native 3440x1440, render 1080p (2580x1080), the title's own upscale (DLSS SR is
  core 1's only). (run core2card; core2sp2's log "the title's render scale")

## Lessons from core 1 (do not try again in the old form)

| Tried | Result | Lesson |
|---|---|---|
| Title memory in PC RAM opened in place (inplace2, port1run2, `VICTORY_CARD_BUFFERS_ONE_MB`) | card 28 → 85-215 ms | Memory the GPU reads must be in VRAM (run inplace2) |
| ReBAR memory given to the title (bar1) | driver maps it above 2^40, refuses `VirtualProtect` and write watch | ReBAR is for our uploads (16-21 GB/s) (run bar1) |
| Arena for de-duplication (dedup1) | ~5 % of refresh work | an arena pays only as the addressing model (run dedup1) |
| Guard or refresh by memory kind | ~0 | every copy lies in GPU read-write memory (run cp1) |
| Compare instead of guard (physcen1) | 3.9 GB a frame to compare | a write signal is needed, never scans (run physcen1) |
| `VICTORY_HOT_PAGES` | +10.6 ms | exact ranges need the title's allocators (run perfab2) |
| Spreading work (fan-out join, spin, low-priority list threads, two frames in the line, parallel preparers) | 0 to +3 ms | the CPU is full; only removing work helps; never raise priorities (run abLow) |
| Heap records at the title's call (C1) | +1.07 ms | moving work to a visibility point helps nothing (run c1ab1) |
| Raw constants + tables in place, old model (abRaw, abRaw2) | submit −10, list threads +20, frame ±0 | partial bindless only moves cost (run abRaw) |
| Shader-picked descriptors, 7 rounds (abSV1b…abSV2j) | card +1.6 ms, frame −0.7 to −1.4 ms, flashes | decoding on the card is cheap; pays only when per-draw obligations go too (run abSV2j) |
| Pulls, land card | ±1 ms | copying is not on the chain; finding writes and landing are (run pullab1) |
| Two-stage submission | −0.8 ms, kept | (run abD4) |
| Copy compare level 1/2 | inconclusive; blocked by the undeclared writer | addresses, not per-copy declarations (run upcheck2) |

## Unconfirmed

- The arena stays within ~13.5 GB: the growth log's c2 pool MB at its maximum over a run of 20
  min or more.
- Every GPU-visible page has an arena home with ray tracing on: drops "an address outside the
  arena" 0 and the page check clean in a core 2 run with `VICTORY_BVH_BUILDER=1`.
- The card split's lists by title queue are the lists the title gave each queue: `check=ok`
  (`check_failed` 0) in every window of a core 2 run with C2C phase 3 (`runlog.py card`), with
  `lists_compute` ≈ `given_compute` ≈ 8.8 and `lists_other` 0 as in core2cq.
- SRV window loads would not be faster in the title's programs either: the bench's 0.985-1.047
  is for its own programs (no SRV path exists to run the title with).
