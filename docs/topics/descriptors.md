# Descriptors: views, records, tables and heaps

How the title's descriptors (views, samplers, tables, root arguments) reach host shaders, in
core 1 and in core 2. Translation itself: [shaders.md](shaders.md).

## Core 2: records and windows (the W2/W3 contract)

`VICTORY_CORE=2` keys the shader cache with the contract's version (`core2-v1`, then
`core2-v2`, then `core2-v3` with each program's reach, then `core2-v4` with typed nulls,
`translation_fingerprint`);
`VICTORY_SHADER_VIEWS` and `VICTORY_RAW_CONSTANTS` are off under it. Code: `crates/victory-shader/src/emit/core2.rs` (the contract, shared with
`victory-gpu` as `victory_shader::emit::core2`), `emit/core2_lower.rs` (the lowering),
`crates/victory-gpu/src/core2/views.rs` (records written at `Create*View`). (code emit/core2.rs)

- **Root constants only.** `HostShader::user_data` lists every dword (`index`, `slot`, `root`,
  `dword`). The host puts there the title's root arguments as the title set them: `Table` = the
  table's 32-bit title address (low dword of the GPU handle; view heaps live in 32-bit memory);
  `ResourceHeap`/`SamplerHeap` = the bound heap's 32-bit title address; `Constants` = the value;
  `Descriptor` (root CBV/SRV/UAV) = 2 dwords of address. Then our words: `USER_ARENA_BASE`
  (`Other(0x10b)`), `USER_GROUP_BASE_X`, the TLAS words, `USER_DISPATCH_THREADS_X`.
  Over the corpus, title arguments start at dword 4 (compute) or 8 (vertex, pixel, mesh,
  geometry), in root-signature order; heap addresses after, our words last. A core 2 program has
  no root views and no `SLOT_*`/`USER_MEMORY_BASE`/`USER_VIEW_*`/`USER_ROOT_ADDRESS` words. (code emit/core2.rs; code resource.rs)
- **User words no parameter record lists** (compute): [shader-census.md](shader-census.md).
- **Windows:** view heap slots `[0, 16)`; slot 15 a null raw UAV. Each window is a raw UAV over a
  whole 4 GiB buffer; programs use `RWByteAddressBuffer` loads, stores, atomics. Window 0 = title
  addresses `[0, 4 GiB)` (every record and table). In `core2-v1` window `k ≥ 1` was
  `[(base + k − 1) << 32, ...)` with slot = `hi == 0 ? 0 : min(hi − base, 14) + 1`, and a
  multi-dword access crossing a 4 GiB line went dword by dword. `core2-v2` replaced this with one
  window per base ("lighter lowering", below). Host side: `core2::window_of`, `window_start`. (code emit/core2.rs)
- **Records** (`core2::BufferRecord`, `TypedBufferRecord`, `ViewRecord`, `SamplerRecord`). Entry
  `i` of a table at title address `t` is read at `t + 32 i` (views) or `t + 16 i` (samplers):

  | Record | Bytes | Words |
  |---|---|---|
  | buffer (raw, structured SRV/UAV, CBV) | 16 | 0: address bits 0-31; 1: bits 0-15 address bits 32-47, bits 16-29 stride; 2: size in bytes; 3: `BUFFER_TAG` (`"\0v2B"`, bits 8-31) and kind (bits 0-7) (code emit/core2.rs) |
  | typed buffer (SRV/UAV) | 32 | 0-3: buffer record (kinds 6, 7); 4: host view index; 5: format bits (`FORMAT_INTEGER` bit 31, `FORMAT_SIGNED` bit 30); 6-7: identity (code emit/core2.rs) |
  | texture (SRV/UAV) | 32 | 0: `VIEW_TAG` (`"v2VW"`); 1: kind; 2: host view index; 3-4: identity; 5-7: 0 (code emit/core2.rs) |
  | sampler | 16 | 0: `SAMPLER_TAG` (`"v2SM"`); 1: host sampler index; 2-3: identity (code emit/core2.rs) |

  Kinds: raw SRV 1, structured SRV 2, raw UAV 3, structured UAV 4, CBV 5, typed SRV 6, typed UAV
  7, texture SRV 8, texture UAV 9, ray-tracing structure SRV 10 (programs do not read the kind; the host does). A buffer record's first three words sit where the console's
  descriptor has address, stride and count. An untagged record reads as null: a size-0 buffer,
  the heap's null view, sampler 2047. (code emit/core2.rs)
- **Structure records** (`views::structure_words`, C2WARN): D3D12's structure view has a location and no size; the record (kind 10) runs from it to the end of its title allocation (`list::allocation_at`), or to the 4 GiB line when none is known or the allocation crosses it. Fields `c2_structure_views`, `_in_allocation`, `_in_unit`, `_allocation_across`. Before, raw with 4 GiB less a byte: rb1a's 5 `c2_views_straddling` lines. The walks read nodes inside the structure (`emit/intersect.rs`). (test structure_records_end_at_their_allocation_or_the_line)
- **Null views by type** (CRASH6, `core2-v4`): the heap's last `NULL_VIEWS` (19) slots hold a null
  view of each handle type (`core2::NULL_TYPES`: texture SRVs by dimension, typed, raw and
  acceleration-structure SRVs, texture/typed/raw UAVs). A handle's index is clamped (UMin) to its
  own type's null, `null - null_code(props)`; records without a view name `null` (the last slot,
  the 2D texture SRV), as untagged ones (`u32::MAX`) come there: each handle gets its type's null
  (before, all read that 2D SRV, undefined in D3D12 for typed buffer, UAV, 3D or RT handles).
  Slots from the clears' ring to the nulls hold a null 2D SRV from the heap's creation. Counted:
  records naming a null their type mismatched before (`gd_null_typed`, `gd_null_uav`, `gd_null_dim`;
  first 16 told). Test `emit::core2_tests::typed_buffer_handles_of_null_records_read_the_null_of_their_own_type`. (code shader.rs, views.rs)
- **What reads what:** textures, typed loads/stores, samplers use `ResourceDescriptorHeap` /
  `SamplerDescriptorHeap` at the record's host index. Everything else reads title memory through
  the windows: raw and structured buffers (checked per dword against size), constant buffers,
  byte/16-bit accesses, atomics, root views, `global_*` and `s_load_*`, BVH nodes. (code core2_lower.rs)
- **Host views** (`core2/views.rs`): made once per key (core 1's `make` for textures; typed buffers
  as views over the arena) in the one view heap: windows `[0, 16)`, piece views, the pool, the
  typed nulls last (`descriptor::host::probe_view_limit`). Samplers deduplicated into `[0, 2047)`. The
  pool (983,333 slots) gives a key a fresh slot, then (C2CH) a slot whose key went; a live key's
  slot is never taken again; (C2POOL) a key no title slot names gives its slot back (below). (code views.rs)
- Proposal, not built: a 32-bit check word per view record against a card copy of each slot's key, so a slot re-taken reads null instead of another view (stage 2 met 6,000-7,000 stale records a frame under the clock). (unverified)

### Core 2's view pool over a long play (C2CH)

- Both long runs broke when the pool's fresh slots ran out and the clock began taking slots of
  live keys (quiet 4 frames, card past): core2explore1 at 893 s (979,219 keys, no let-go; its
  last panel, ~900 s, washed out and noisy); core2drive1 at 452 s (07:44:06; ~243,000 keys, the
  let-go had freed the rest), HUD icons noise and the ground black 8-9 minutes in. (runs core2explore1, core2drive1)
- In core2drive1 sampled view records naming a slot whose view is not made were 0 in every checks
  line to 07:44:12, while the let-go had emptied most slots, and 2-22 in every line from
  07:44:18 on: records the title keeps naming slots the clock gave to other keys. A record the
  title writes once into a heap it draws from for minutes is never "used" again (no `Create*View`,
  no API copy), so 4 quiet frames say nothing about it. (run core2drive1)
- Now: a slot is taken again only once its key went (`let_go_texture`, a released object's
  `forget`, the census's sweep below), oldest first, quiet (`Pool::freed`); past the pool, a new
  view gets the null slot ("refused"). `VICTORY_CORE2_POOL_EVICT=1`: the clock as before (live keys too).
  `VICTORY_CORE2_POOL_SLOTS=<n>`: a smaller pool, to reach its end in a short run. (code views.rs)
- Measured from now: the checks line's "view records whose slot holds another view (C2CH)" by
  how the slot was taken (its key went, taken again after that, taken from a live key; runlog
  `stale_*`), the first 32 told with entry, slot, both keys and the texture shown; the views line's
  "C2CH pool" (fresh slots left, slots whose key went waiting, taken again a frame; runlog `vp_*`). (code checks.rs)
- **Live keys grow without bound in real play** (C2POOL). The user's 86-minute release play
  (growth-20261203-213938.log, e44d4cb): `c2_view_slots` (live keys, `pool.map.len()`) 132,118 at
  278 s, 330,521 at 1265 s, 811,692 at 4470 s, 983,351 (the pool's end) at 4962 s; the title's
  30 s GPU watchdog ended it at 5176 s. Flat meanwhile: textures pool slots show
  (`c2_view_textures` ~35,000), title slots holding a placed texture's view (`c2_held_slots`
  ~33,400), the view table of resource objects (`views` ~4,700). So nearly every live key is an
  inline key (a placed view: its shape and address) that no texture's let-go reaches. (growth-20261203-213938)
- Why `used` says nothing of draws: the title writes a view's record once, where its
  `Create*View` puts it, and per draw its builders copy the 32 bytes into the shader-visible ring
  as plain bytes ([title.md](title.md) "Descriptor heaps and their writers"). Keys that never
  go: typed buffer views (no texture, so no let-go; placed ones have no object to release), keys
  whose view was not made (core2lake2: 0.6-0.8 new a frame, all typed views off their element's
  alignment at a new address each), and keys of a texture still shown whose title slot was
  written with another view.
- Measured (core2lake3, f271e6b, standing hands-off; census at 211 s): 114,427 live keys
  (placed textures 70,859, placed typed buffers 38,948, textures 2,634, texture UAVs 1,404,
  typed 582; not made 1,606); named by no title slot 74,538 (placed textures 36,927, placed
  typed buffers 37,611), of them 56,567 unused 640 frames or more; 61,825 at 200 s. Sampled
  draws: 7,055 records of live keys, 5 of a key no title slot named, 0 of those quiet 64 frames
  or more (200 s: 6,845 / 3 / 0). Keys a texture: most 1-3; the most, 37, all named (a resource
  object's per-level views). Census 20.5-24.7 ms, all under the pool's lock then. (run core2lake3)
- **The census** (`core2/views/census.rs`, line "core 2 view pool census (C2POOL" every 10 s,
  runlog `pc_*`): every title slot a keyed record was written to (`Create*View`, API copies) is
  remembered and read again at each census; a slot whose 32 bytes no longer name its key is let
  go. Live keys split by kind (textures, texture UAVs, placed textures, placed UAVs, typed buffers,
  placed typed buffers), not made, by title slots naming them now (none, one, more), the keys no
  title slot names by kind and by frames since their last use, all keys by frames since use,
  texture keys by the texture's state (a title slot shows it now, away, not followed), keys a
  texture with the three textures holding most and the view/resource words that differ among
  their keys; the checks' sampled draws: records naming a live key, of them a key no title slot
  named at the last census, of those quiet 64 frames or more (records copied as bytes somewhere
  the census does not read). Every split checks itself ("adds up"; runlog `pc_not_adding`). It
  walks the pool 4,096 slots a hold of its lock (`pc_lock_ms`: the longest hold; `pc_ms` the
  whole census). (code census.rs)
- **The sweep** (`VICTORY_CORE2_POOL_SWEEP`, on unless `0`): at each census a key no title slot
  named at two censuses in a row (10 s apart), unused for 640 frames (`RECLAIM_QUIET`) and with
  the card past its last use (`quiet`) gives its slot back: the slot takes the null view, shows
  no texture (so the texture's let-go may take its copy), drops what its view kept, and joins the
  slots whose key went. A record of it the title still drew with would read nothing, never
  another view; the checks' `stale_*` and `pc_drawn_nosrc_quiet` say whether any does. A key
  whose view was not made holds no slot: its records name the null view, the slot goes back at
  once, and the key is answered null from a set (`Pool::unmade`; `forget` clears it). Line:
  given back at this census (of them showing a texture), since the start, keys not made holding
  no slot, keys after the census (runlog `pc_reclaimed`, `pc_reclaimed_tex`,
  `pc_reclaimed_total`, `pc_unmade`, `pc_after`). Tests
  `census::tests::keys_no_title_slot_names_give_their_slots_back`,
  `core2::tests::records_are_written_and_read_back`. Not confirmed in a run yet. (code census.rs)
- **Every long run that ended had run out of fresh slots first** (C2CRASH, views lines'
  "C2POOL" fresh-slots count): out, then lost: benchab4 13:59:46-14:02:41 UTC, benchab1 13:01:43-13:09:16,
  benchab2 13:19:11-~13:27:54; out, then the title's watchdog: benchab3 13:49:03-~13:51:30, play1203a 4962-5176 s. From then on 16-500 slots a
  frame were taken again from the free queue. Runs that never ran out finished (benchab5-6,
  benchs3-6, core2long1: 187,000-418,000 fresh left). Sampled checks in benchab4 to the end
  saw no record naming a reused slot (`stale_*` 0). A correlation, not a cause: fg2 (out at 461 s,
  lost at 610 s) named no view call and held only tile mappings ([display.md](display.md) "The fg2
  loss"). Slots are taken again or nulled only when `quiet`; a remake on a new copy (`remakes_due`)
  races a card read of the slot (worst case a torn view: a fault with an Xid, not this). (runs, code views.rs)
- Corpus check: `victory translate "E:\GTA 6\shaders.rpf" --validate --list` (release,
  `VICTORY_HOST_WAVE=32`, ~2.5 min) fails a core 2 program binding a root view ("core 2: binds
  ..."): 0 of 26,084. 25,377 of 25,889 modules differ from core 1's. (unverified)
- Not applied in core 2: the BVH builder's root-view clamp (`VICTORY_BVH_BOUNDS`, `root_memory`);
  the header-size clamp is. (code)

### The lighter lowering (`core2-v2`, `emit::core2::VERSION`)

- **One window per base**: every access has a base (a buffer record's address, a root view's
  address, the SGPR pair of `s_load_*`, the VGPR pair of `global_*`); the window's slot and handle
  come from the base alone (`Lower::c2_win`); the access is the base's low dword plus its own
  32-bit offset in that window. No crossing path; handles per lane only where the base is per
  lane; a record's loads are pure (`Module::pure_call`, `c2_low_dwords`) so each record is read
  once where a block dominates; range checks by bytes left (`c2_inside`). (test core2_one_base_many_offsets_up_to_a_window_end)
- **The line rule that makes it safe:** `core2::place::Window::alloc` (`fit`) never lets an
  allocation of ≤ 4 GiB straddle a 4 GiB line; larger ones (the title's 24 GiB GPU window, the
  6.1 GiB streaming pool) start on a line, and the title's power-of-two sub-allocations are
  inferred (not checked) not to straddle. Every buffer record whose bytes straddle a line adds to
  `c2_views_straddling` (first 8 logged, `core2::views::straddles`); a run should show 0. A
  broken rule reads past-line bytes at the start of the base's unit and drops writes (`c2_kept`). (run core2j)
- Result: family B compute programs 917 → 453 KiB DXIL, compile 41-45 → 7.3-7.6 s (core 1:
  5.7-6.1 s); 19 random pipelines 1.25x core 1 (v1: 2.11x). Core 1's translation byte for byte
  unchanged. Tests: `emit::core2_tests` (`core2_by_address_bases_reach_their_windows_ends`,
  `core2_lanes_reach_different_windows`, `core2_one_base_many_offsets_up_to_a_window_end`),
  `place::tests::allocations_keep_off_the_4_gib_lines`, `views::tests::views_across_a_4_gib_line_are_told`. (unverified)
- After a contract bump, core 2's cache needs `victory shaders` with `VICTORY_CORE=2`, then
  `victory warm`.

## Core 1: the host view heap and its cap

- The card's shader-visible view heap holds at most 1,000,000 slots
  (`D3D12_FEATURE_DATA_D3D12_OPTIONS19.MaxViewDescriptorHeapSize`, confirmed by binary search on
  the 5090). The title's heap has 1,245,184. A capped heap reserves 2^19 = 524,288 dynamic slots
  (`descriptor/host.rs` `CAPPED_DYNAMIC`), so title slots from 475,711 on have no host slot
  (startup line "host view heap capped at 1000000 ... count=1245184 host_slots=475711
  dynamic=524288"). 2^17 dynamic slots ran out in the opening cutscene, 2^18 at world start (up
  to 330 "no free dynamic slots" a frame for ~10 s); `VICTORY_DYNAMIC_SLOTS=262144` restores the
  2^18 split (cut at 737,855) for an A/B. The "past the host heap" lines are info: the per-draw
  table ring, made afresh in dynamic slots. (run c1nobvh)
- The title's heap layout (`VICTORY_CENSUS=1`, diagnostics): 0-160K long-lived views; 160K-320K
  never written; 320K-1,245K the per-draw descriptor-table ring (~15,500 slots per 32K bucket a
  frame, wraps about every 2 frames). (unverified)
- Why the cap is harmless: a table past the host heap (`needs_snapshot(heap, host.count(),
  table)` in `draw.rs`) is made afresh per draw: records at `table + 32 k`
  (`descriptor::record_at`) resolve to views written into dynamic slots (`host.dynamic(n)`,
  `make_listed`, `make_at`). Counters: `title_slot_past_host_heap` (device-created views past the
  cut) 0 in play; `view_written_past_host_heap` (records the write watch sees past the cut)
  ~54,800 in play (both with the 2^18 split). A remap cannot fit the ring (~1.09M slots needed). (code draw.rs)
- Open risk, never measured: a shader picking a view by computed index into 475,711..1,245,183.
  Translated shaders clamp every view index to `view_heap_limit` = 999,999, the null slot
  (`probe_view_limit`, `heap_handle_at`): 475,711..999,998 reads another draw's view; ≥ 999,999
  reads null. Measuring needs a GPU counter in the DXIL (unverified whether any program does it).
- Dynamic slots must be released when the card finishes (`Detached::release_tables`,
  `settle_for_fence` retry in `draw.rs`); pinning them over `bury_lag()` exhausted the pool and
  dropped draws ("no free dynamic descriptor slots"). (code draw.rs)

## Core 1: views kept across a list's recordings (`VICTORY_VIEWS_ACROSS`, off)

- A list thread makes each table view's host descriptor once per recording (`make_listed`, a
  thread-local `ListViews`: a heap the card does not see, 65,536 slots) and copies it into the
  table's dynamic slots. Without the switch the map clears at each recording (~115,000 views
  remade per 50,000 tables, ~2 µs each). With it, a view from an earlier recording is copied
  after a few lookups. `readable` and `keep` still run as before. Code: `descriptor/host.rs`
  (`ListViews::made_for`, `made_on`, `views_across`, `list_views_line`), `resource.rs`
  `host_generation`. (code host.rs)
- **Generations per thing** (`MadeOn`), not one global counter (streaming would void every view):
  record words / `Views` entry generation (bumped in `descriptor.rs` `forget`); textures
  `Texture(serial, first level shown)` (`HostTexture::serial` at every host copy made;
  `tiles::Tiled::first_shown`, changed in `uploaded`/`card_wrote`); buffers `Buffer(copy number)`
  (`Shadow::id`, new at every `Shadow`). `made_on` is computed before and after making; kept only
  if both agree. Constant buffer views are never kept. (code host.rs)
- Every invalidation case (release, entry reuse, idle let-go, `want_level` replace, levels on
  demand, `held_only`, placed textures, `remapped`, shadow re-registration, `LOOSE` sweep,
  in-place let-go, `view_home`) maps to one of those counters; tests
  `a_view_of_a_released_resource_is_not_shown`,
  `a_view_whose_texture_copy_is_replaced_is_made_again`,
  `a_view_whose_buffer_copy_is_replaced_is_made_again`, `the_views_kept_stay_bounded`. (test the_views_kept_stay_bounded)
- Bounds: 32,768 views per thread (8,192 first; raised after run ab2 kept ~23 %); full: let go
  all not copied in this recording; unused 4 frames: let go. Frame line (diagnostics) "views of
  list tables per frame (VICTORY_VIEWS_ACROSS on|off): N made afresh, N reused ..., N made again
  ..., N copied again ..., N let go". (run ab2)

## Core 1: the heaps' sync (records mirrored from title memory)

- The title copies descriptor records into its shader-visible heaps as raw bytes, without an API
  call (`descriptor.rs`, `Heap::written`); its per-draw tables are built by its own builders into
  the ring ([title.md](title.md) "Descriptor heaps and their writers"). Header-inlined
  `CreateConstantBufferView`/`CopyDescriptorsSimple` already reach us (`create_cbv`,
  `copy_simple`). At view creation `descriptor::record` writes `[VIEW_TAG, index, generation]`
  into the title's slot, so the ring holds copies of our keys. (code descriptor.rs)
- `descriptor::sync_heaps` (thread `victory-heap-sync` + 6 `victory-records`) asks the heaps'
  write watch, compares and mirrors each round; the submitting thread waits for it (cp1: 8.4 ms
  a frame; asking 7.2, comparing 3.3, making host views 7.3). (run cp1)
- **Renderer port #2** (`VICTORY_PORT_DESCRIPTORS=1`, off): patches the builders' six record
  stores to mark slots; the sync takes marked slots instead of changed pages, with a fallback
  over a few watched pages that counts records no mark told of. `VICTORY_PORT_DESCRIPTORS_USE`
  (on unless `0`; an AB switch) switches the use in-run. Run port2ab: asking 5-7 -> 0.2-0.4 ms,
  wait 0.5-4.7 ms, frame +2.17 ± 0.62 ms (inconclusive), 8-192 records a frame missed (written
  from outside the title's image): no gain and a correctness gap, stays off. (run port2ab)

## Core 1: constant buffers as raw buffers (`VICTORY_RAW_CONSTANTS`, off)

- Why tables are made afresh: a group with a CBV entry is always rebuilt (`draw.rs` `tables`,
  `needs_snapshot = group.has_cbv || ...`), its constants copied per draw (`scratch_held`,
  `defer_constants`, `constant_at`, `camera::tabled`), because a host CBV needs a 256-aligned
  address (`descriptor/host.rs` `make_twinned`) and the console's are 16-aligned. With
  `VICTORY_CARD_STEPS=2` fills under flights run on the card (`card_steps.rs`, `constant_slot`). (code draw.rs)
- The switch (translator `victory_shader::emit::raw_constants()`, cache key only when on): table
  CBV reads become `rawBufferLoad` through a raw SRV (props 11) instead of `cbufferLoadLegacy`
  (props 13); the host makes a mirrored CBV slot a raw SRV of its copy (offset 16-aligned,
  ≤ 64 KiB), `constant_copy` refreshes it, and `VICTORY_CONSTANTS_IN_PLACE` (host side, an AB
  switch) reads such groups in place. Every maker of a Constant descriptor (`null_for`,
  `constant_at`, ListViews) must make the same type. Reads past the console's size give 0 (closer
  to the console than the 256-rounded CBV). Reading at execution is what the console does. (code)
- The 5090 has no raw twins (they need 2 x 2^21 views), so the slot's own descriptor becomes the
  raw SRV. Root CBVs stay CBVs (an optional stage 3: root SRVs). (unverified)
- Measured 2026-11-30 (history/core1.md): cen3 found 53 % of the 15,549 constant groups a frame
  need a snapshot anyway (tables past slot 737,855); abRaw: submitting thread −10.8 ms but frame
  +0.68 (in place 4.7 µs a group, `mirror` twice an entry); abRaw2 with a per-list memo
  (`VICTORY_IN_PLACE_ONCE`) the same; raw runs cost ~20 ms of list CPU in both arms (a real raw
  view for each of 12,000-24,000 constant records written a frame). Parked; core 2's records
  replace it. (run abRaw2)

## Core 1: shaders pick their own descriptors (`VICTORY_SHADER_VIEWS`, parked)

- **The idea:** instead of host tables made per draw, shaders read the title's 16-byte record at
  `index * 32` (a sampler's at `RECORD_VIEWS * 32 + index * 16`) from a card copy of the heaps
  (root SRV t250, `SLOT_RECORDS`); records gain a fourth word, the host descriptor index; constant
  and raw buffers are found by address. Translator `emit/shader_views.rs` (loads in a branch on
  bit 0 of `USER_SHADER_VIEWS`, `RootType::Other(0x107)`, block split by `Module::split_front`);
  host `records.rs` (65 MiB: 2^21 view and 2^16 sampler slots, fed by `descriptor::sync_heaps`
  through `records::written`). Not done: spilled user-data tables, computed-index heap picks. (code shader_views.rs)
- **Stage 0 (svc1, census):** ~12,700 placed views written a frame (all copied from the title's
  own heaps into the ring), >500,000 distinct a minute (eviction from the start); CPU-path entries
  10-19 % of 110,000-170,000 table entries a frame: go. (run svc1)
- **Stage 1** (`=1`, records loaded, nothing used; A/B `VICTORY_SHADER_VIEWS_TAX`): abSV1b card
  +1.57 ms a frame (19 MB of record copies included), frame −0.24 ± 0.44: go. (run abSV1b)
- **Stage 2** (`=2`, cache key `shader-views-2` with raw constants; `VICTORY_SHADER_VIEWS_RING` A/B,
  `VICTORY_SHADER_VIEWS_POOL` 2^18): views read at the host index in word 3. Seven rounds:
  - abSV2b −2.50 ms but blue noise and VRAM 23.4 GB (long-lived views evicted); (run abSV2b)
  - round 3 (abSV2c/d, defD): picture right, −0.97 ms on − off, about even with default (the
    line's renewals and record copies take back ~45 ms of list recording); (run defD)
  - round 4 (card-side key table, abSV2f): −2.47 ms but the on arm renders black (entry order); (run abSV2f)
  - round 5 (abSV2g): 14,594 bucket copies a frame, 55.75 ms to record: stalls; (run abSV2g)
  - round 6 (table written in place in a ReBAR upload heap; abSV2h, defH): picture right, −1.40 ±
    0.29 on − off, about even with default (on 53.78, default 54.05-54.18 ms): the scan visits
    ~140,000 entries a frame and costs nearly what fresh tables did (timelines tlsv2, tldef2); (run defH)
  - round 7 (per-frame memo, `E:\VictoryRecord\sv2i.patch`, not committed): abSV2j −0.73 ±
    0.32, but the user saw black boxes and bright/dark flashes the captures missed. (run abSV2j)
- **Parked 2026-11-30;** off, the default path uses none of it. Lesson: on this title the per-draw
  table work (~90 ms a frame) is replaced by a per-entry scan of nearly the same cost; core 2's
  records went further (shaders read the title's records directly, no host index). (run abSV2j)

## Unconfirmed

- The title's sub-allocations in its large reservations never straddle a 4 GiB line (inferred;
  `c2_views_straddling` 0 in core2j counts buffer records only): root views and programs'
  by-address reaches (C2RS's per-program reach) checked against the lines.
- The corpus's title arguments start at dword 4 (compute) or 8 in root-signature order: the
  `victory translate --validate --list` census printing each program's first title dword.
