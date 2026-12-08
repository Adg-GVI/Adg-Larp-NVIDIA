# Core 2: placement, arena pages, page sync and read-back

How core 2 places title graphics memory, maps it onto arena pages, brings CPU writes up to the
card at the title's visibility points, and lands card output where the title's CPU reads.
Overview: [core2.md](core2.md).

## Placement (`core2/place.rs`, `core2/heap.rs`, `xmem.rs`)

- Every `XMemVirtualAlloc` of graphics memory (`XMEM_GRAPHICS`, not 32-bit) at an address of our
  choice goes into one window reserved whole as a host placeholder when `xmem` registers:
  **56 GiB from 28 GiB** (0x7_0000_0000..0x15_0000_0000; elsewhere 4 GiB-aligned below 128 GiB
  if taken): fourteen 4 GiB buffers (runs pullhot1 and bandfix3 asked for 37.2 GiB in their
  first seconds, so 40 was too few). (code place.rs)
- An allocation is cut out of the placeholder (first fit, aligned); private memory replaces its
  piece, write-watched where the host allows (`MEM_WRITE_WATCH` with
  `MEM_REPLACE_PLACEHOLDER`); a release goes back to the placeholder. CPU-only memory goes where
  the host puts it; 32-bit memory stays below 4 GiB. A full window places the rest outside the
  arena (logged). (code place.rs)
- **`XMemAlloc`'s graphics heap** (`core2/heap.rs`, C2V5d). The title hooks `XMemAlloc`
  (`__XMemAllocationHooks__`, 0x146844380), but its handler table for every allocator id ends at
  the import `XMemAllocDefault`; only around a few device calls does a thread put a handler of its
  own for id 128 in front (FUN_145c8f990: the 2 MiB-page resources cut from one block it asks the
  default for, descriptor heaps it places, fences). Committed resources' memory (the device asks
  the title's allocator, `resource::Memory::for_resource`) therefore comes from
  `XMemAllocDefault`. Under core 2 that gives the graphics memory types (`XALLOC_ATTRIBUTES` bits
  29-32: 1-6, 0xA-0xC) memory cut from the window, committed in the arena, followed by the page
  sync and noted with its type's console protection (`heap::protection`): read-back memory
  (type 3, onion) lands, upload memory (type 1) is write-combined. Blocks under 1 MiB are cut
  from 4 MiB chunks of one type and reused; larger ones get an allocation of their own, released
  when freed. Other types and 32-bit memory go where they went. (title 0x146844380; code heap.rs)
- Committed resources ask type 3 for READBACK (and write-back CUSTOM) heaps, type 1 for the rest
  (UPLOAD included). Under core 2 `CreateHeap` takes its memory from the title's allocator too,
  and a shader-visible descriptor heap the title does not place asks for 32-bit graphics memory
  (`Address32BitMapping`, as the console's runtime): its tables are 32-bit addresses. (code resource.rs)
- Before C2V5d all of these were host heap (history). Committed render targets now take arena
  pages (VRAM): growth fields `c2_xmem_out_mb`, `_held_mb`, `_chunks`, `_own`. In game: drops
  "an address outside the arena" 1.0 to 0. (run core2v5d)
- **What can still miss the arena**: a full window (logged); CPU-only memory (the streaming CPU
  window: "Views outside the arena" below); `XMemFreeDefault` of a window address no block begins
  at (warned, left). Every drop for an address outside the arena logs the call and `at::whose`
  (heap block, noted protection, arena or window or host heap, the host's allocation), as do
  typed views, texture copies and the checks' records and root views. (code heap.rs)
- What the title allocates, region by region, who made it and how it is followed:
  [core2-memory-map.md](core2-memory-map.md) (the census, the title's own pools, GPU touches
  outside the arena on the checks line).

## The arena (`core2/arena.rs`)

- Buffer 0 covers title addresses `[0, 4 GiB)`; buffers 1-14 the window. 4 GiB reserved buffers
  made in a row with `CreateReservedResource2`, layout `UNDEFINED` (enhanced barriers: UAV,
  vertex, index, indirect use without transitions); checked back to back, made again up to
  three times, else each keeps its base and `contiguous()` says so. (code arena.rs)
- Tiles map onto a pool of GPU-upload heaps (1 GiB each, up to 48). Pages keyed by physical page
  number, or by 64 KiB unit of committed memory. Two maps per tile: the CPU's and the GPU's
  (`CopyPageMappingsBatchX` changes the GPU's alone). A pool page goes back when its owner is
  gone and no tile shows it; reused pages are zeroed. A physical page's first arena page takes
  the bytes its CPU view shows, unless `xmem` found it never committed (the 6.1 GiB pool mapped
  at load is not read). (code arena.rs)
- **Pool pages given again while the card may read them** (C2GEO round 4): a page goes back at
  once, with no fence, while the tile's unmapping is queued behind lists already sent; given again
  (zeroed, or a physical page's bytes put in) before the card finishes them, counted in growth
  `c2_given_in_flight`/`_zeroed` (runlog `gr_*`). Not measured yet. (test pool_pages_given_again_while_the_card_may_read_them_are_counted)
- Each title mapping call is one batch: `UpdateTileMappings` once per (buffer, heap), runs
  joined. Hooks: `XMemVirtualAlloc` commits, `VirtualFree`, `XMemMapPhysicalPages`,
  `XMemMapPhysicalPagesScatter`, `XMemFreePhysicalPages`, `CopyPageMappingsBatchX`.
  `CopyPageMappingsX` and `ClearPageMappingsX` are not served (the title uses only the batch). (run core2v5d)
- **The floor** (C2FG3, `VICTORY_CORE2_FLOOR`, on): at creation every tile is mapped to a zeroed
  page and a tile let go shows it again, never NULL: page tables made once, at the start ([display.md](display.md) "The fg2 loss"). Unmapped tiles read 0; card writes there land in it. Tile t shows the floor's page t % 1,024 (`VICTORY_CORE2_FLOOR_PAGES`, 64 MiB; C2WARN round 4): each 1,024 tiles map the floor in order, one range. On one page for all (rb4a) the arena's calls took 426 ms a 5 s window against 51 without a floor (rb4b), ~190 against ~22 µs a range.
  Growth `c2_floor`, `c2_regions_first` (2 MiB regions first mapped: 30,720 at the start, then no more). (test the_floor_maps_every_region_once_and_reads_zero)
- API (`victory_gpu::core2`): `arena::get()`, `Arena::gpu_va`, `base()` (`USER_ARENA_BASE`, 7), `window`, `buffer`,
  `cpu`, `write_windows` (slots 0-15: buffer 0, buffers 1-14, null; the view pool from 16), `take_changed`. (code arena.rs)

## Page sync (`core2/sync.rs`, later `core2/sync/`)

The visibility point is the title's `ExecuteCommandLists`: everything the CPU wrote before it is
on the card before that submission runs (the console's promise). Write discovery, exact sources
first: (gdk)
1. **Exact ranges**: the title's ring and its clwb helper (W5's hook, `ring.rs`; see
   [title.md](title.md)), our own writes (HLE file/storage reads, decompression,
   DirectStorage through `sync::written_physical`).
   `sync::written(start, len)` = final, read at the next point; `sync::written_early` = told
   before written (put at the next point and the one after: the ring's bumps). (run core2ychk)
2. **Write watch** on committed private graphics memory: 4 KiB pages diffed against a snapshot
   of what was last put (zeros at first); only changed dwords written (whole lines where all 16
   changed). Snapshots cost 4 KiB of RAM per page ever diffed. (code sync.rs)
3. **Guards** (read-only views, a fault handler ahead of core 1's) on the physical-page views
   below 4 GiB, re-guarded before the copy at each point. (code sync.rs)

Residual hazard of the diff: a dword the CPU writes back with its last uploaded value after the
card changed it keeps the card's value (a test shows it). Aliases of one physical page at
several guarded addresses keep a snapshot each. (unverified)

One page sync runs per **pass** of the sync thread (`sync::pass`: one write-watch ask, the
guards, one diff, the exact ranges, the textures' refit and head list), not per submission; see
[core2-recording.md](core2-recording.md) "Threads". With `VICTORY_CORE2_SYNC_THREAD=0` each
`ExecuteCommandLists` syncs inline (`sync::at_submission`), as before. (code sync.rs)

### What it costs and the levers

- `GetWriteWatch` ~0.86 ms per GiB walked; **the reset costs beside busy threads**: it flushes
  the page's translation on every processor running the process (~0.4 µs a written page; 33,000
  pages: 2.8 ms alone, 14-17 ms beside 12 busy threads), by call and by 2 MiB block (4,096 pages
  in one call 0.35-0.6 ms, a call a page 17.5-20 ms). Asking on several threads is slower. (unverified)
- **The kernel's calls** (line "the kernel's calls", runlog `kc_*`): `GetWriteWatch`/`VirtualProtect`
  calls and µs by kind, the set's 2 MiB blocks against the chunks', the late work's. Bench
  `the_guards_and_the_watch_calls_cost` beside 12 busy threads: the watch's cost is the walk (48
  chunks, 1.5 GiB: 2.46 ms, 2.56 with nothing written; only 77 blocks of 2 MiB: 0.48 ms); joining
  600 scattered protections or 44 views' saves < 0.1 ms; resets a block 2.58 ms against 3.56. (test)
- **One pass a frame** (`VICTORY_CORE2_ONE_PASS`, on; `fifo.rs`): the sync thread holds the line
  until the title's present is in it, then syncs the frame once. A pass begins sooner
  (`fifo::ready`) when a title thread waits on the CPU for a fence the line holds
  (`SetEventOnCompletion`, `queue::block_until`, or `GetCompletedValue` polled four times within
  1 ms: `fifo::urge`, `fifo::looked`), at 256 submissions, or when the oldest call waited 1.5
  frames (≥ 4 ms, at most `VICTORY_CORE2_PASS_HOLD`, 100 ms). The title's frame pacing reads the
  present's fence value straight from memory (FUN_142474740 via FUN_144fb0ad0: the address the
  fence's slot 0x60 gives, a `Sleep(0)` loop no hook sees, title 0x144fb0aec); the signals behind
  a synced pass go with it (`VICTORY_CORE2_TAKE_ALONG`, C2Q3). The line counts "held 1.5 frames"
  (if near one a frame: `VICTORY_CORE2_ONE_PASS=0` or a lower hold). (code fifo.rs)
- **Diffs by hash** (`core2/sync/hash.rs`, `VICTORY_CORE2_DIFF_HASH`, on): a snapshot keeps a
  128-bit AES-NI hash (~107 ns a page); a page whose hash matches put nothing and its snapshot is
  not read. All-zero pages keep no snapshot bytes. A land, an exact range or a pass with the switch
  off forgets the hash. (code sync/hash.rs)
- **Pages kept written** (`VICTORY_CORE2_WATCH_PIN`, on): a page named at two passes in a row keeps
  its written bit (no reset, no flush) and is diffed every pass until 16 quiet passes; chunks with
  such pages are asked without the reset, then only 2 MiB blocks with other written pages are
  asked again with it (`Syncer::ask_watched`). (code sync.rs)
- **Found and diffed at once** (`VICTORY_CORE2_SYNC_OVERLAP`, on; never with the check): the sync
  thread asks chunk by chunk and the workers diff meanwhile (`Syncer::find_and_diff`). (code sync.rs)
- Benchmark `a_frame_at_core2m_load_costs` beside busy threads: a frame's sync 66.7-78.0 → 21.7-23.9
  ms (defaults), snapshots ~121 MB. Not built: the compare on the card. (test a_frame_at_core2m_load_costs)
- **Persistent workers** (`core2/workers.rs`): seven at normal priority; `VICTORY_CORE2_SYNC_PARTS` (6) diff. (code workers.rs)
- **Hot guard pages** (`VICTORY_CORE2_HOT_PAGES`, on): a guarded page that faulted two passes in a
  row is left writable and diffed every pass (~1 µs) instead of faulting (~4 µs plus a protect);
  quiet for 8 passes it is guarded again. (code sync.rs)
- **Cold ranges / chunks** (`VICTORY_CORE2_COLD`, on; `VICTORY_CORE2_WATCH_CHUNK`, MiB, 32; `0`
  whole ranges): a watched chunk with no written page for 10 s (asked 32 times, ≥ 256 KiB, no
  kernel write for 60 s) is guarded instead and no longer asked; the kernel keeps its written
  bits. Made hot again at more faulted pages in a pass than asking costs (`Policy::promote_at`,
  32 for 32 MiB), a commit (`arena::committed`) or a kernel write. Kernel writes fail on
  read-only pages instead of faulting, so `watch::kernel_writing` / `kernel_will_write` tell core 2
  first (`sync::kernel_writing`). Each cold chunk is asked anyway once every 64 passes, a few per
  pass; what that finds is `c2_missed_pages` (must be 0; else `VICTORY_CORE2_COLD=0`). (run core2j)
- **Diffs**: one SSE2 compare pass per line gives changed dwords as bits (whole lines copied,
  others dword by dword); snapshot shards handed out as threads finish; the next page prefetched.
  The diff copies the title's page under its snapshot's lock (a land in between once uploaded
  stale bytes). Diffs are bound by memory: ~36,000 pages ≈ 11 ms however many threads; a page
  0.15 µs unchanged, 0.61 µs whole. (code sync.rs)
- **Exact ranges**: looked up in a copy taken once a pass; 256 KiB pieces, 75 MB in ~4.1 ms. (unverified)
- Who re-dirties pages: every 32 passes, 16 write-watched pages diffed two passes in a row are
  guarded until the next; their faulting instructions are counted ("writers of ..."). (code sync.rs)

### Views outside the arena: the streaming CPU window (C2V3, `VICTORY_CORE2_ALIASES`, on)

- The title streams meshes and textures into its streaming pool's physical pages: per frame
  FUN_140f2c470 maps pages into a CPU-only window (`XMemMapPhysicalPagesScatter`, CPU memory) and
  a GPU-only window (`CopyPageMappingsBatchX`); views are made at GPU-window addresses; resource
  loads write through the CPU window (their write-back helper FUN_1450f75c0 acts only when the two
  windows are one reservation, which they are not). The CPU window is outside the arena. (title 0x1450f75c0)
- `Arena::note_outside`: a mapping call's views outside the arena are noted (64 KiB address →
  physical page); `Arena::cpu` finds a page's arena page through them, so diffs and exact ranges
  put into the right page; `Arena::outside_written` tells textures to detile again. (code arena.rs)
- `core2::arena::mapped_scatter` / `mapped_physical` guard each such view of a page with an arena
  page (`Syncer::alias_mapped`); `core2::arena::mapping` (before the host's mapping) puts what was
  written through a view about to go (`Syncer::alias_going`). (code arena.rs)
- Such views keep no snapshot while unwritten: the fault handler captures a page's bytes before the
  write (`guards::capture`) as the diff's base; after the pass the snapshot goes unless hot. (code sync.rs)
- Growth fields `c2_alias_views`, `c2_alias_going_pages`, `c2_alias_going_mb`. (code growth.rs)
- **The title's streaming protocol** (FUN_140f2c470, FUN_141e6c110, FUN_14221bad0): the pool is
  one cached-garlic placeholder (0x2004, 6.1 GiB) mapped once; CPU and GPU-only windows indexed
  alike (64 KiB page `i`); per frame page commands map pool pages from a free list into both
  windows (0), the CPU window (1) or the GPU-only window (2: resources the card fills), or unmap
  them (3, 4, 5). Every page mapped into the CPU window is fresh for a new resource: what it held
  is dead. The copy queue carries only these remaps (no `Wait`/`Signal`). (title 0x140f2cc7f)
- **Claims** (C2V4, `Policy::claim`, on): a pass records the CPU-window pages it takes
  (`alias_taken`); a view going takes its pages out and diffs them itself with their bases; a page
  diffed with no base is diffed against the card's bytes, not zeros. Counters `c2_alias_claimed`,
  `c2_alias_unbased`. Without it (core2o: 167,650 pages went with writes not put) streamed vertices were stretched. (run core2o)
- **Evening** (C2V4, `VICTORY_CORE2_ALIAS_EVEN`: `whole`, `units`, `0`): a reused page the card wrote before (case 2)
  takes the CPU's bytes before the CPU's writes are diffed. `whole` (default): the 64 KiB at the mapping
  (`Arena::even_outside`, ~30 µs a view in check33, `c2_alias_evened`). `units` (C2PACE round 25, not proven safe):
  each 4 KiB page's first diff puts it whole (`c2_alias_units_evened`), so card writes there before the CPU's first write are lost; core2geo3's watch saw card writes after evening. (test a_pool_page_taken_again_holds_what_the_cpu_writes_evened_by_units)
- **The evened-page watch** (C2GEO, `core2/evenwatch.rs`, `VICTORY_CORE2_EVEN_WATCH=1`, with `_ALIAS_EVEN=whole`): 32 evened
  pages keep their evened bytes and are looked at 1 ... 256 passes later: "CARD SIDE CHANGED AFTER
  EVENING" (card byte neither evened nor title's; "changed by the card between two looks") or "CPU
  WRITE NOT PUT" (MISSED: the card at the evened byte at both looks; or the card's write back).
  Line "core 2 evened-page watch", runlog `ew_*`. Run core2geo3: evening holds; the card writes
  CPU-window pool pages after it (the CPU never wrote 31.6k dwords of 246k a 5 s, median), CPU
  writes not put 86.5 dwords against 40.9k written. (test the_even_watch_tells_card_writes_from_cpu_writes_not_put) (run core2geo3)
- **Region-by-region guarding** (C2B, `Policy::regions`, on): `VirtualProtect` refuses a run of
  pages that crosses two mapped views (each `MapViewOfFile3` view is one allocation) with
  `ERROR_INVALID_ADDRESS`; such runs are guarded region by region (`guards::protect`). Without it
  the startup video replayed its first frames. Counters `c2_guard_regions`,
  `c2_guard_region_pages`. (code guards.rs)
- Before C2V3 core 2's meshes read zeros (groups of 128 primitives on one point). (run core2n)

### Late work, the card-read set, mid-frame passes (C2K)

- **Late work** (`VICTORY_CORE2_LATE`, on; never with `VICTORY_CORE2_EXACT_CHECK=1`): the pass at
  the present asks the write watch without the reset and diffs, and diffs guard-faulted pages
  without re-guarding; after its calls go to the submit thread (`fifo::run`), `Syncer::late`
  resets, re-guards and diffs once more: flushes and `VirtualProtect` leave the chain, nothing is
  lost. Benchmark: the pass 42.3 → 26.6 ms; core2late 17.6-19.1 ms. (run core2late)
- **Guards after the sends too** (`VICTORY_CORE2_LATE_GUARDS=1`, off): the pass leaves every page
  it would guard again open for `Syncer::late` (quiet hot pages, settled kernel pages, faulted
  pages of views outside the arena: `Guarded::deferred`). Off because its bench beside 12 busy
  threads gained 0.6 ms on the pass (30.42 → 29.80) and cost 6.9 ms on the late work (12.43 → 19.31).
  (test with_late_guards_every_page_guarded_after_the_sends_loses_no_write; bench guards_after_the_sends_cost)
- **The card-read set** (on): [core2-read-set.md](core2-read-set.md). Before C2RS: core2rs 23.3 fps,
  10-16 fps drops, STILL DIFFERING under the set; core2mid 24.5, page check 0; core2card 24.65.
- **Mid-frame passes** (`VICTORY_CORE2_MID_PASS=<percent>[,...]`, up to four; unset none): a pass
  at that share of the frame after a present syncs and sends what the title submitted by then;
  given up 0.82 a frame in core2card; early sends time them: [core2-chain.md](core2-chain.md).
- A demand-zero page first read by a diff comes up written at the next ask. (unverified)

### Kernel writes and loading (C2S2)

- DirectStorage by page number writes the streaming pool's pages through a view of ours; core 2
  puts those bytes into the arena pages at once (`written_physical`, `c2_ds_mb`). (code sync.rs)
- **Kernel writes have an end** (`VICTORY_CORE2_KERNEL_CLOSE`, on): `watch::kernel_writing` opens
  the guarded pages under the write (`Syncer::kernel_writing`), diffed every pass; when its
  `KernelWrite` goes (`kernel_done`) the first pass 250 ms later (`KERNEL_SETTLE_MS`) guards them
  again and diffs once more. `watch::kernel_wrote` is the notice once bytes are there
  (`xmem::pages_written` after DirectStorage by page number; `dstorage` after a read by address):
  core 2 opens nothing for it. `watch::kernel_will_write` opens and starts the settle at once.
  Growth fields `c2_kernel_open`, `c2_kernel_opened`, `c2_kernel_closed`. (code sync.rs)
- Hot, open and settling pages live in page-hashed maps; views going look up by range
  (`guards::take_range`, `guards::meeting`, `carve`); diff threads take claims, arena pages
  (`Arena::cpu_outside`) and bases (`guards::take_befores`) under one lock each. (code sync.rs)
- Before (core2q's loading screen): 1-2 fps, a pass up to 1,232 ms with 109,282 hot pages (a
  quadratic list walk in `drop_alias_snapshots`); benchmark 918 → 9.3 ms a pass. (run core2q)
- A `VirtualProtect` to re-guard a faulted page costs ~8 µs with the title running. (unverified)
- With `VICTORY_SECTION_WINDOW=0` core 2 does not put DirectStorage's bytes by page number
  (`xmem::core2_written` needs the section's kept view). (code xmem.rs)

### Exact sources: covers, self-drain, seal, check (C2X, C2Y)

- **Covers** (`core2::sync::cover(at, len, family)` / `uncover`): covered memory has no guards,
  its watched chunks are not asked, its pages not diffed; only told ranges are put. The ring's
  adoption is the cover `"ring"`. Our own stores into covered memory are told (`sync::ours`: view
  records, descriptor copies, the runtime's writes, kernel writes), put at the next pass and the
  one after. (code sync.rs)
- **Self-drain** (`VICTORY_RING_SELF_DRAIN`, on): a title thread whose lane is full (16,384
  ranges) drains every lane itself; before, the ring went back to the guards at ~60 s (core2j,
  core2k), ~700 faults a frame more. Our own stores still drop when full and end the use. (run core2k)
- **The seal** (`crate::ring::seal`, at the entry of every core 2 list method,
  `core2::list::timed`; `VICTORY_CORE2_SEAL`, on): a lane records its head; at a drain ring ranges
  before the seal are written (put once); later ones are **open** (`core2::sync::Open`) and put
  at every pass while their thread is not past them (at most 8, `Policy::open_passes`), once more
  when sealed. Assumption (read in the title's code): a ring range is written by the thread it
  was handed to, before its next list call. Cost ~a few ns a call. (run core2ychk)
- **The check** (`VICTORY_CORE2_EXACT_CHECK=1`): covered memory stays guarded and diffed; a pass
  puts exact ranges first, so the diff finds what no exact range put; lines left after the next
  submission's pass count as MISSED by family and writer. Line "core 2 exact sources per frame"
  (`core2::sync::exact_line`, every 5 s, every build). (run core2ychk)
- **Cached garlic** (`VICTORY_CORE2_CACHED_EXACT=1`, **off, keep off**): covers the 32-bit heap's
  CPU-cached GPU-visible parts (protection 0x1004 part 1, 0x2004 part 5; `place::note_part`) as
  `"clwb"` and patches the descriptor write-back FUN_144ecc830 (`victory_game::ring::CLWB_DESCRIPTOR`).
  Off because the title's lock-free free lists (FUN_144fb0580, FUN_145244d50) write cached garlic
  and never write it back. (run core2xchk)
- Hazard flagged, not seen: clwb ranges are put whole; FUN_142678250's whole pool fronts may hold
  card output from an earlier submission. (unverified)
- Guard writers outside the image (vcruntime `memcpy`/`memset`) are named by the return address on
  top of the stack. (code sync.rs)

## Read-back

What lands from the card into title memory, and when (the readback set, shader output the CPU
reads): [core2-readback.md](core2-readback.md).

### Read-back: Maps of buffers the card writes (C2RTFX, `core2/maps.rs`)

- `CpuReadBackShaderResourceBuffer`s (FUN_141adc2c0, 22 sites): placed at the title's addresses
  (device 0x428: DEFAULT here), written by shaders, `Map`ped 2-3 frames later (FUN_145121690). The
  GPU particles' hold each emitter's bounds and alive count (FUN_140264220: its box; a type-2
  emitter whose count reads 0 is hidden). They land from card copies at the present
  ([core2-readback.md](core2-readback.md) "The title's read-back buffers").
- Each `Map` of a non-UPLOAD, non-READBACK buffer: counted; with `VICTORY_CORE2_READ_BACK_CHECK=1`
  64 KiB compared with the card's (8 MiB a window); named (line "... outside READBACK heaps (C2RTFX)", `mp_*`); `VICTORY_CORE2_MAP_LAND=1`
  (off) lands those made for unordered access. (test core2::maps::tests; run open)

## Measured offline, switches, logs, tests

- Offline (opt-level 2, unverified): CPU writes arena pages at 20.6-21.4 GB/s; 3,320 dirty 4 KiB
  pages diff in 1.1-1.6 ms on 4 threads; a guard fault 3.7 µs; 256 guarded pages 0.24 ms a point.
- `VICTORY_CORE=2` turns all of it on; growth fields `c2_*` (`growth.rs`). Tests: `cargo test -p
  victory-gpu --features diagnostics,victory-shader/host --lib -- core2:: ring:: --test-threads 4`. Two flights stage every write above: [core2-sixty.md](core2-sixty.md) "Staged writes (two flights)".

## Unconfirmed

- The diff's residual hazard (a dword written back with its last uploaded value) never bites in
  the game: page check "STILL DIFFERING" of class "the card's" 0 in a run with the builder on.
- Aliases of one physical page at several guarded addresses keep a snapshot each: snapshot MB
  against distinct physical pages in the growth log.
- FUN_142678250's clwb'd pool fronts hold no card output from an earlier submission: the exact
  check (`VICTORY_CORE2_EXACT_CHECK=1`) with the page check: the card's class in clwb ranges 0.
- A diff's first read of a demand-zero page: count of pages asked written with no CPU fault behind.
- Offline costs (re-guards ~8 µs, 75 MB in ~4.1 ms): the timing line's sync split in a world run.
- The title's read-back buffers hold card bytes the CPU never gets (C2RTFX, [core2-readback.md](core2-readback.md)): `mp_differ_maps` > 0
  naming 0x3800/0x800-byte buffers with `VICTORY_CORE2_MAP_LAND` off, 0 with it on.
