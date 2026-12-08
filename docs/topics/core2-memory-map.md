# Core 2: the title's memory map (C2MM; `VICTORY_CORE2_MEMORY_MAP`, off)

What GPU-visible memory the title has, who made it, what each processor may do there, whether
core 2's card has it, and how the page sync follows it. Code: `core2/memmap.rs`; the makers tell
it from `victory-hle`'s `modules/xmem.rs` and `modules/titlepools.rs`, `core2/heap.rs`,
`core2/mod.rs` (`graphics_memory`), `resource.rs` and `descriptor.rs`. Placement and the page sync
themselves: [core2-sync.md](core2-sync.md); the card-read set: [core2-read-set.md](core2-read-set.md).

## The census

- Regions by address in three layers. **Allocations** (who reserved the bytes; never overlap):
  the title's `XMemVirtualAlloc`, `XMemAlloc`'s 32-bit memory, the title's own `VirtualAlloc`,
  the window memory core 2's `XMemAlloc` heap cuts its blocks from, core 2's memory for lists'
  uploads. **Blocks** (cut from an allocation or the host heap; never overlap): `XMemAlloc`'s
  graphics blocks (core 2's heap) and host-heap blocks, our own memory given to the title, blocks
  of the title's own pool allocator. **Placements** (may alias): `CreateCommittedResource`,
  `CreateHeap`, `CreatePlacedResource`, `CreatePlacedResourceX` at a title address,
  `CreateDescriptorHeap`. Memory made while the runtime makes a placement carries it as its
  purpose (`memmap::asking`). (code memmap.rs, xmem.rs, resource.rs, descriptor.rs; test
  regions_are_found_counted_and_classed)
- Each region carries its class (console protection; `XMemAlloc`'s memory type and allocator id;
  a resource's dimension and heap type; a descriptor heap's kind and visibility), where it lies for
  the card (core 2's window, below 4 GiB, no arena address) and how the page sync follows it as it
  is made (write-watched, guarded, covered by an exact source: `sync::follows`). (code memmap.rs,
  sync.rs)
- **Always under core 2**: the regions are kept (the pool's blocks aside, below), so that every
  GPU touch outside the arena is classed by where it lies (next section), and `at::whose` (every
  log that names an address outside the arena, the page check's named pages) names its maker.
  (code memmap.rs, at.rs, pagecheck.rs; test committed_resources_and_heaps_lie_in_the_arena_and_their_copies_are_made)
- **`VICTORY_CORE2_MEMORY_MAP=1`**: each region logged once as it is made, "core 2 memory map: +
  #seq kind [for purpose] start..end (bytes): detail; class; where; follow; by" with up to three
  title frames above the call as Ghidra addresses (20,000 lines at most; host-heap, our own and
  pool blocks 64 a class). Every 5 s "core 2 memory map": live regions and GiB, by kind (live,
  made, freed), regions replaced, releases and frees of nothing known, title parts of
  placeholders, physical pages and mapping calls (by where they map), and the checks; then
  "core 2 memory map classes": the 48 classes with the most live bytes, each with its first maker.
  (code memmap.rs; unverified in game)
- **Checks** (each line; taken again up to 4 times 2 ms apart while one fails, since a source and
  the census learn of a region one after the other): the window's allocations against the
  census's (rounded as the window rounds), core 2's heap (blocks and bytes out, chunks and own
  allocations; read under the heap's lock), the notes of graphics memory, the upload pool, the
  HLE's own counts of `XMemAlloc` host-heap blocks and of reservations made and released. A
  mismatch makes the line say MISMATCH and logs a warning naming what differs. (code memmap.rs;
  test the_checks_find_what_differs)

## Inside the title's pools

- Every ray-tracing address the card-read set could not bound (7,934 in a 90-frame window) and
  the root views past any bound lay in one allocation, 0xd49400000, 2,199 MiB, write-watched: the
  title cuts its pools itself, and core 2 saw only the pool. (run core2rt1)
- From the title's code (Ghidra, build 1.0.2.1): image+0x1e1cf60 reserves the pools; the garlic
  pool with console protection 0x2404 (CPU write-combined, GPU read-write), another with 0x22004
  (CPU cached, GPU read-write, coherent). Each is cut by an allocator object made in
  image+0x5b1a7d0 (pool base at +0x20, inner allocator at +0x38; the garlic pool's object at
  0x1471c2808). Its function table 0x1461883a0: slot 0 (0x14221a620) gives `(this, size,
  alignment)` an address or 0, slot 2 (0x1453ea000) frees `(this, address)`. Nothing but the
  table refers to either function. (title 0x141e1cf60, 0x145b1a7d0, 0x1461883a0)
- `victory-hle`'s `titlepools` points the two slots at hooks of ours (checked word for word first;
  with `VICTORY_CORE2_MEMORY_MAP=1` or `VICTORY_CORE2_REACH_POOL` on, the default): each block
  becomes a region of kind "the title's pool allocator block", classed by its allocator object.
  7,069 blocks live, 1,538 MiB; `mm_mismatch` 0. (code titlepools.rs; test
  pool_blocks_are_found_inside_their_pool; run core2mm1)
- `VICTORY_CORE2_REACH_POOL` (on unless `0`): the card-read set's allocation around an address
  (`list::allocation_at`: root views read at computed offsets, ray tracing's named addresses) is
  the title's block that holds it before the reservation. Unbounded ray-tracing addresses 7,902 →
  0, root views past any bound 29,580 → 89, the page check's misses 0 both ways, the picture right.
  (run core2mm1, core2mm2)
- **The general heap.** The 89 lay in neither a pool block nor a placement, all from one draw a
  frame ([vertex 8157a974717876a9, pixel 3ded230430ee2590], root 2), at addresses like 0xd20902080
  that change every frame. (run core2mm2) Their reservation: `XMemVirtualAlloc` at 0xd00000000,
  1,172 MiB, console protection 0x22004, type 0x20003000, flags 0x183, made at 0x141e1d186,
  write-watched, in core 2's window. (run core2mm1, memory map line) It is the title's general heap:
  object 0x1471c1560 (made in 0x14221a4f0 → 0x141f67770: base at +0x20, bytes at +0x1230), function
  table 0x1462fc060, its blocks given through the multi-allocator 0x144e68930 to the whole game, so
  not hooked. Slot 9 (0x144ffe1b0) gives `(this, address)` the bytes of the block that begins at the
  address, reading only: a slab element's size (8-128 bytes, between the words at +0x1290 and
  +0x1298), else the 16-byte boundary tag's (guard `*(p-0x10) == p-0x10`, allocated bit, size at
  p-0xc); 0 when none begins there. (title 0x1471c1560, 0x144ffe1b0, 0x14013e4d0, 0x141f67770)
- The program reads three streams at `((w >> 7) & 0x1fffffc) + ((w >> 3) & 60) * instance` from
  words of the view's own header (offsets to 32 MiB, strides to 60 bytes), on a buffer record of
  0xFFFFFFFF bytes: no bound the translator can give. (code: its ISA, `victory-shader`'s reach
  REACH_UNBOUNDED; the instance index as the multiplier unverified) So `pool_block` asks the heap
  (`memmap::use_block_query`, set by `titlepools`) for an address in it with no census block: the
  block that begins there. The census line counts it: "the title's heap asked for a block n times, a
  block found m" (runlog `rc_heap_asked`, `rc_heap_found`). (code memmap.rs, titlepools.rs; test
  the_title_s_heap_answers_for_blocks_the_census_lacks)
- **The block that holds an address** (`VICTORY_CORE2_HEAP_HOLDS`, C2PACE round 13). A block's
  16-byte tag lies just before its bytes: the tag's own address' low 32 bits, its bytes to the next
  tag (bit 0 a flag), the distance back to the tag before (0 for the first), in use at bit 26 of
  its last word. (title: free 0x1400187b0, next block 0x1455aa4a0, size 0x14013e4d0) With it on and
  no block beginning there, `memmap::heap_holding` looks down from the address in 16-byte steps (at
  most 1 MiB) for a word holding its own address whose neighbours name it back (the tag before's
  own word, the next tag's distance back; the heap's end for the last). Refused, counted by why:
  no tag, a free block, a block over 64 MiB, the slabs, memory not committed and readable, an
  address in a tag. Memory: the window's private allocation holding the address, committed whole
  (the heap's), is read with no question; elsewhere `VirtualQuery` a region at a time (C2PACE
  round 15: a question at every few pages cost ~10 ms an ask in check15). A block found is kept
  (4,096 at most) and used again while its tag still holds its address, bytes and in-use bit. The
  census's heap clause gives the answers (beginning there, holding it, none; adds up), the query's
  ms and walks (by a block found lately, walked, words, questions), refusals, and ray tracing's
  named addresses by answer (runlog `rc_heap_*`, `rc_rt_heap_*`). (code memmap.rs,
  titlepools.rs; tests the_heap_walk_finds_the_block_that_holds_an_address,
  a_block_found_lately_answers_again_while_its_tag_holds)
- The reach census (line "core 2 reach census", [core2-read-set.md](core2-read-set.md)) ends with
  "C2MM: where the unbounded lie": ray tracing's unbounded addresses and root views past any bound
  by a pool block, a placement, both or neither (adds up to their counts), the largest block and
  placement met, placements by kind, the first four in neither; then the heap's asks. (code
  rtreach.rs)

## GPU touches outside the arena (the checks line, every build)

- "core 2 checks" ends with "GPU touches outside the arena (C2MM) n (by call); in a region the
  memory map knows n (by kind), in core 2's window outside every allocation n, OUTSIDE EVERY
  KNOWN REGION n", counted since its last line. Calls: index and vertex buffers, value writes,
  query resolves, buffer copies (destination, source, across a buffer's end), texture copy
  footprints, indirect arguments, typed views, buffer records, root views, detiled textures.
  (code memmap.rs, checks.rs, list.rs, views.rs, indirect.rs, textures.rs)
- The first 16 touches outside every known region are logged with `at::whose` (the host's view of
  the address). Counted only: what the card does there is decided where it was before (dropped,
  null view, read through a root view). (code memmap.rs)

## Title memory map

Filled from the first run with `VICTORY_CORE2_MEMORY_MAP=1` (classes line and checks). Until then
only the garlic pool's row is measured (run core2rt1); the other rows say what the code does
(code xmem.rs, heap.rs, mod.rs, descriptor.rs; title 0x141e1cf60, 0x141e86440).

| Region | Size | Made by | Kind | Covered by core 2 | Sync method |
|---|---|---|---|---|---|
| Garlic pool | 2,199 MiB (core2rt1) | `XMemVirtualAlloc` in image+0x1e1cf60; blocks by allocator object 0x1471c2808 | 0x2404 | window (arena) | write watch |
| General heap (coherent pool) | 1,172 MiB at 0xd00000000 (core2mm1) | `XMemVirtualAlloc` at 0x141e1d186; blocks by heap object 0x1471c1560 | 0x22004 | window (arena) | write watch |
| Other title pools | run | image+0x1e1cf60 | others | run | run |
| `XMemAlloc` graphics blocks | run | `XMemAllocDefault` → `core2::heap` | the type's protection | window (arena) | write watch |
| 32-bit heap | run | image+0x1e86440 (5 protections) | physical-page views below 4 GiB | below 4 GiB (arena) | guards |
| Streaming CPU window | run | the title's mappings | CPU-only views of card pages | outside the arena | guards of views ([core2-sync.md](core2-sync.md)) |
| Lists' uploads (ours) | run | core 2 (`graphics_memory`) | 0x2404 | window (arena) | write watch, else guards |
| Descriptor heaps, shader-visible | run | runtime (`Memory::graphics_below_4_gib`) | 32-bit graphics | below 4 GiB (arena) | read in place |

## Reading a run

`python probes\runlog.py summary <tag>`: `mm_regions`, `mm_gib`, `mm_pool_live`, `mm_pool_mib`,
`mm_pool_made`, `mm_replaced`, `mm_unknown_release`, `mm_unknown_block`, `mm_unknown_placement`,
`mm_mismatch` (must be 0); `touch_outside`, `touch_known`, `touch_window_gap`, `touch_unknown`;
`rc_rt_in_pool`, `rc_rt_in_placement`, `rc_rt_in_neither`, `rc_rt_pool_largest_mib` and the same
for `rc_root_*`; `rc_heap_asked`, `rc_heap_found` (the general heap's answers).

## The window (`core2/place.rs`, C2PACE round 14)

- Core 2's window of graphics memory (56 GiB, fourteen 4 GiB units; [core2.md](core2.md) "The
  arena") is reserved at the loader's first step, before the title's file is read and its image
  and DLLs are mapped (`xmem::reserve_window_early`); before round 14 it was reserved when the
  HLE's modules were made, after those. (code run.rs, xmem.rs)
- Where: at 28 GiB (0x700000000); else its full length 4 GiB-aligned anywhere in 4-128 GiB, then
  in 128-1020 GiB (the system's choice); else shorter, down to 40 GiB, anywhere below 1020 GiB.
  1020 GiB is the true limit: W2's programs pick a window by an address' bits 32-39 and the arena
  takes no unit past 0xFF. Past 128 GiB and shorter windows are untried in game (inferred).
- The window line says how it was found: "goes into one window start=… gib=… found=at 28 GiB"
  (`elsewhere below 128 GiB`, `past 128 GiB`, `shorter than 56 GiB`). Anywhere but 28 GiB a WARN
  names what held [28, 128) GiB before: each allocation's base, bytes, reserved or committed, private,
  mapped or image, its file (a mapped view or image), a process heap or a stack, and the largest
  free run (`place::holders`).
- None found: an ERROR "core 2: NO WINDOW … RUN INVALID" naming what holds [28, 128) GiB, the
  panel's red line "CORE 2 HAS NO WINDOW: RUN INVALID", and `Run-Core2.ps1` / `Run-Bench.ps1`
  print RUN INVALID and exit 5. Without the window graphics memory lies outside the arena: the page
  sync never runs, most draws drop, the pictures are black and the frames look fast. (run check14,
  at 0 s: 5,800-8,600 of 8,000-11,300 draws dropped a frame)
- What held 28-128 GiB in check14 is not known: nothing of ours reserves there before the window
  (from the code: the image and title DLLs map near 0x7ffa…, the loader's buffers are small). A
  guess, not confirmed: the system's randomized start for our own allocations landed there.

## Tests

`core2::place::tests::a_held_place_sends_the_window_elsewhere_and_the_walk_names_the_holder`;
`core2::memmap` (`regions_are_found_counted_and_classed`, `the_checks_find_what_differs`,
`protections_are_named`, `pool_blocks_are_found_inside_their_pool`,
`the_title_s_heap_answers_for_blocks_the_census_lacks`,
`the_heap_walk_finds_the_block_that_holds_an_address`);
`core2::tests::outside` (the memory map names a committed buffer's and a heap's blocks and
placement, and forgets them when released).

## Unconfirmed

- The last root view past any bound (core2mm2's 89, one draw a frame) lies at the start of a
  general-heap block holding all three streams: the next run's census, `rc_heap_found` equal to
  `rc_heap_asked` and `rc_roots_whole` 0; the read set's "root views read at computed offsets past
  any allocation's bound" 1.0 → 0, `whole_passes` 0, `readset_applied` 1; the page check's MISSED 0.
  If found stays below asked, the address is inside a block, not its start: the bound then comes
  from the program's own reach (32 MiB + 60 bytes an instance), a translator change.
