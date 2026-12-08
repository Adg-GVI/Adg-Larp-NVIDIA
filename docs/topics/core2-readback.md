# Core 2: read-back (card output into title memory)

Where GPU output reaches title memory under core 2, and when. The page sync, placement and the
arena: [core2-sync.md](core2-sync.md).

## The readback set (`core2/readback.rs`)

GPU output reaches title memory only where the title's CPU reads it: fences and bottom-of-pipe
values; query resolves and copies into CPU-cacheable memory (onion, cached garlic); textures the
title reads as memory (`crate::texback`, the ocean maps); the 8-byte compacted sizes of dynamic
BVHs; rehydrated levels' header dword 0, into the CPU window (`rtcores::land_headers`); the
title's read-back buffers (below). The title never calls `D3DFlushEntireCpuCache`; it reads
query results in READBACK buffers through `Map` 3-4 frames later, so `Map` is the exact landing
point. (title 0x140ba3770)

- `readback::mapped(at, len)` at `Map` of a READBACK resource; `readback::after_flight(&[...])`
  lands only CPU-cacheable memory; `readback::wanted(at)`; `readback::Lander` (card copy). (code readback.rs)
- Up to 256 KiB (`BAR_MOST`) lands through BAR (streaming loads, no queue wait); more through the
  card (copy to READBACK, wait, memcpy). The CPU reads VRAM through BAR at ~500 MB/s (4 KiB:
  11 µs BAR, 121 µs card; 1 MiB: 2.0 ms and 0.79 ms). (code readback.rs)
- Never land write-combined memory after a flight (the GDK advises against CPU reads of it; landc2
  saw the title read 0 bytes of landed garlic). The snapshots follow what lands. (run landc2)

## The title's read-back buffers (C2TEX, `core2/readbufs.rs`, `VICTORY_CORE2_READ_BACKS`, on: run check2 landed in 0.91 ms a frame)

- The title reads shader output back through `CpuReadBackShaderResourceBuffer` rings
  (FUN_141adc2c0 / FUN_141d40f90, 22 sites: the terrain's virtual texture feedback FUN_1432860d0,
  GPU particles' bounds and alive counts FUN_141af3ff0, imposters, puddle detection, shadow
  classes, weather particles, the visibility buffer, lightning, ..). A ring holds up to three
  slots: views at +0x00 + slot * 8, stamps at +0x40 + slot * 4, the slot in use at +0x50 & 0xf.
  A frame's compute pass writes one slot and stamps it (FUN_1453f1950: frame counter * 2 + 1);
  the CPU reads the oldest slot once its stamp is 2 or 3 frames old (FUN_14524dab0 → lock
  FUN_145121690: `Map` of its resource, or its pointer, through the CPU window for one in the
  GPU-only window). (title 0x14524dab0, 0x1453f1950)
- The terrain feedback (2 slots of 0x800 bytes, no resource object) is a list of page requests:
  FUN_140fbf540 copies the 0x800 bytes, FUN_140fbeb10 takes up to 0x1fe requests (x in bits
  20-31, y in 8-19, level in 0-7), the last dword is their count. No requests: no terrain page
  is made sharper. (title 0x140fbeb10)
- `victory-hle` hooks the read and the stamp (`modules/readbacks.rs`; build 1.0.2.1's bytes
  checked). `readbufs::read` learns each slot's view, CPU pointer and bytes; `readbufs::stamped`
  marks the slot a frame writes. At each present (`queue::present`, behind the frame's
  submissions and every compute submission sent) the slots stamped in that frame or the one
  before are copied by the card from the arena into a 32 MiB READBACK ring; the finisher lands
  them from there (a memcpy where the CPU reads them) before the title fences behind the present
  are set. Only the slots the title named, whatever view wrote them (table or root). A texture's
  slot (lock flags 0x980) is counted, not copied. `VICTORY_CORE2_READ_BACKS=0` counts only,
  `none` does not hook. (test title_read_back_slots_land_at_the_present_before_the_fence)
- Line "core 2 title read-backs" (runlog `rb_*`): reads and slots, at the read whether a land since
  the slot's stamp reached it (`rb_fresh`) or not (`rb_stale`), stamps, copies and lands (KB, ms a
  frame, `rb_changed_kb`: bytes title memory held otherwise), the terrain feedback's page requests
  as the CPU reads them (`rb_terrain_requests`), and the slots most STALE (the terrain's first).
- Costs: a read or stamp is a lock and a map entry; a frame copies what its slots hold (KB).
  Whether a slot's memory is still the title's is asked of `place` (memory the title noted as
  graphics memory, `readbufs::noted`), never of `rtcheck::readable`: its VirtualQuery over the
  title's pools of 1-2 GiB took ~3 ms a call, and run c2tex2c's finisher spent 70 ms a frame in
  the kernel landing ~29 slots (44 % of its samples in ZwQueryVirtualMemory; frames twice
  pace2's). (run c2tex2c; test title_read_back_slots_land_in_a_few_milliseconds)
- A copy is recorded only when every 64 KiB page it reads is mapped on the card at the present
  (`arena.gpu_page_cpu`); others are counted, "not backed on the card". (Reads of unmapped
  tiles of a reserved resource are defined on tier 2+, so this guards against reading pages the
  title let go during loading rather than a known fault; run c2tex2's device loss during loading
  had no address and is not proven to be the copies.)
- `rtcheck::readable` (rtcores' `title_bytes`, texwatch's reads) answers from `place` when every
  64 KiB page of the range is noted graphics memory in the arena: readable when the console
  protection has a CPU-read bit, no guard, and the arena holds a CPU page there. Memory no note
  names goes to VirtualQuery (counted, `rtcheck::SYSTEM_QUERIES`). (test
  readable_memory_core_two_knows_is_answered_without_a_system_call)

## The terrain's virtual texture pages (title, C2TEX round 4)

How a requested page reaches `terrain_virtual_texture`, from the title's code (Ghidra):
- FUN_140fbeae0 (each frame) reads the feedback (FUN_140fbeb10), then FUN_1454e1f00 calls
  FUN_140fc0330 for each requested page: it finds the node and a physical slot, takes the LRU
  entry `DAT_1487ae9a8[DAT_1487b09a8++]`, evicts its old page, and marks the entry to draw
  (+0x34 = 1). FUN_1454e1b40 moves marked entries into the waiting list (count DAT_1487b09b4).
- FUN_140fbeba0 takes up to 25 waiting pages a frame into the draw list (count DAT_1487b29bc),
  only those whose source tile is loaded (FUN_1405b67e0: flags and three data pointers set).
- FUN_14328c090 draws the taken pages as quads into three page targets (FUN_14328c650), and
  FUN_14328cdc0 compresses each layer (FUN_14174a930) and copies each page into the three
  physical cache textures (FUN_14174a7f0).
- The read-back line samples all three counts: runlog `rb_terrain_pages` (given a slot),
  `rb_terrain_waiting` / `_most` (waiting to be drawn) and `rb_terrain_drawn` (taken last frame).
  Requests with waiting growing and drawn 0: the source tiles never load (streaming). Drawn > 0
  and the sand still blocky: the draws, compression or cache copies are lost on the card.
  (title 0x140fc0330, 0x140fbeba0, 0x14328cdc0)

## Checks and the generic paths (C2TEX round 1)

- `VICTORY_CORE2_READ_BACK_CHECK=1` turns on the compares (off: counted, no BAR reads): reads
  against the card's bytes (`rb_differ`), shader-written ranges of at most 64 KB after their
  flight (`sw_*`), `Map`s outside READBACK heaps (`mo_*`, C2RTFX's `core2::maps`). Always on,
  c2tex1 spent 112-144 ms a frame on them. (run c2tex1)
- `VICTORY_CORE2_LAND_SHADER` (0; A/B only, 112-144 ms a frame in c2tex1) lands shader-written
  ranges after their flight: `1` CPU-cacheable memory and stale `Map`s, `2` any CPU-readable
  range of at most 64 KB; table UAVs alone. (test shader_writes_into_cacheable_memory_land_when_asked)

## The title's streamer: how a texture's level is picked (C2TEX round 21, `core2/streamer.rs`)

- **Votes, on the CPU.** Users of a streamed asset vote a tier 0-3 per request (FUN_1451ac2b0,
  FUN_144e3afd0 add 1, 1 << 16, 1 << 24 or 1 << 32 to the request's score; FUN_144dab720: its
  tier is the highest vote). Each asset entry (16 bytes, table `[0x1498cc2d0]`) counts its
  requests' tiers in dword 8 (bits 0, 15, 27, 39); its target tier (dword 4 bits 23-25) is the
  highest counted, capped by the asset's own top tier (FUN_144de7e10); 4 = no one asks. Current
  tier bits 26-28 (4 none), list bits 29-31 (0-4 queued, 5 settled). (title code)
- **Budget.** Once a frame FUN_1401b2bc0 takes lists 3, 2, 0, 1 (1 = to rise) as far as the
  pool's free bytes go (`[0x149c3e060]` 6.1 GB, 3.9 on Series S; used `[0x1498d26d8]`); an
  upgrade finding no room sets `[0x1498d26d0]` (cleared each frame) and stops that frame's
  rises. FUN_144fcab50 caps rises to tier 2 (0 for entities under 7.0) while the player drives at
  28 m/s or more (`[0x1498d781d]`, speed `[0x1498d7810]`). (title code)
- **Levels.** A texture's views start `top tier - tier` levels down (FUN_1443c50a0, FUN_144ecc510):
  tier 0 of three is the leaves' "map 3". Its pages come from the 64 KiB page pool by command
  lists (FUN_140f2c470, `XMemMapPhysicalPagesScatter`, free pages `[0x1471bfce0]`). No
  GPU-written buffer is read on this path; one read-back consumer (FUN_141073490) gives one
  subsystem's tier from a float. (title code)
- **The vote** (FUN_144fd0480 → FUN_144fd0520, for each entity a viewer gathers): `[3, 2, 1, 0][i]`,
  `i` the first of three thresholds with `viewer scale x distance^2 < threshold` (none: tier 0;
  every gathered entity votes at least 0), capped by the viewer's byte 0x4c (3). Distance: the
  viewer's camera (0xbe0) to the entity's box. Viewer scale: its 0x34 squared (FUN_1450992f0, 1.0
  made). `threshold[i] = d_i^2 x max(s^2 x lod x K, MIN)` (FUN_144fd0680): `d_i` the settings at
  `[0x147453e24]` + 4/8, `s` = type scale x group scale (`[0x147453e38]`, by the entity's byte 0x96
  & 0xf; FUN_1422434a0 sets groups 0-6 from the config, 7-15 reach other globals) x `[0x147453e20]`
  (settings FUN_1422434a0 copies from the game's config), `lod` the entity's LOD distance squared
  (FUN_144e9a210/FUN_144e9a000: types 2, 3 and LOD type 0x19 a fixed distance x the viewer's 0xc2c;
  else the archetype's texel figure +0x6c (FUN_14005b8c0 over its textures, cached) x 16 x the
  viewer's 0xc30 when above 0, else the archetype's radius +0x4c squared), `K` an adaptive scale
  squared that FUN_145497190 moves between 0.5 and 1.0 from the pool's room against a budget, 1
  while `[0x147129388]` is 0 (its default), `MIN` = 0.05^2. (title code)
- **The screen in the vote.** FUN_140770b10 sets the viewer's 0xc28 from its field of view and
  viewport size (FUN_140770d80), 0xc2c = 0xc28 over the same for 3840x2160 (FUN_145dc0f80), 0xc30 =
  0xc28 x a LOD bias squared (FUN_140b18f20). check31: 0xc2c 0.270, 0xc30 1368900: the thresholds
  of the texel path scale with the viewport the title draws to. (title code; values check31)
- **The console's pixel density** (round 31, `VICTORY_STREAM_ROWS`, on; `victory-hle`
  `modules/viewterms.rs`). The console renders 2560x1440 (its upscaler pins 2/3 of 3840x2160).
  At 1080 rows (`VICTORY_RENDER=1080p`) 0xc2c and 0xc30 are (1080/1440)^2 = 0.56 of the
  console's. Every texture-set and entity threshold is then that much smaller, so the title asks
  coarser tiers at the same distance. tree1 confirms the sizes: viewer 0's 0xc30 1.3410e6 is
  (540 / tan 25 degrees)^2 exactly, at viewport half 1290 x 540. FUN_140770b10 is hooked. After it,
  a live viewer with the render size's rows (fewer than the target) gets 0xc2c and 0xc30
  recomputed as the title does. The source is FUN_140770d80 at the target's rows (1440; columns
  scaled alike), then `/ [0x147128834]` and `x [0x147128840]`. 0xc28, the viewport and other
  sizes stay; never coarser than our own. Line "stream rows" (once per viewport size) gives the
  old and new 0xc30. (tests in viewterms.rs)
- **Target = the highest vote, capped by the asset's record** (check30: 609-797 voted above it;
  check33: 754-828, of 1008-1181 voting 3). FUN_144de7d20/FUN_144dabd20 set an entry's target to
  FUN_144de7e10(votes, cap); no request limit, queue or completion enters it. The cap
  (FUN_144de7da0): the entry's dword 4 names its asset (module bits 15-22, index 0-14 into the
  module's 8-byte handles at `[0x1498d4b40 + 8 x module]`); the handle's low 12 bits pick a
  0x38-byte layout record at `0x149c3e1d0`, built once per texture shape by FUN_1451fb680 from the
  asset's 64-bit layout word (+0: width-1 bits 0-13, height-1 14-27, levels past the tiers 28-31;
  +4 bits 0-2 the tier count); cap = tiers, less one when bits 28-31 are 0, 3 above 2 as a byte.
  The handle's u16 at +6 is the asset's slot (16 bytes at `[0x149c3e108]`; its object's +0x28 the
  texture whose views FUN_144ecc510 sets). (title code)
- **"In flight" is not I/O:** `[0x149c3e118]` counts asset slots taken (title code).
- `VICTORY_CORE2_STREAMER=1`: line "core 2 title streamer: the vote's inputs" (the settings, group
  scales, type distances, the adaptive scale's state, each live viewer's scale, cap, camera) and
  line "core 2 title streamer" with core 2's submission line (inputs at most every 5 s): the pool (used on average and
  at most, size, peak, free pages), presents with the pool full, driving, capped, asset slots; the
  entry table: settled by tier, rising by target, falling, targets, highest votes, voted above
  target, lists, rising by module; checks that each count adds up to the entries. (test
  the_census_sorts_entries_and_adds_up)
- Round 24, with the inputs: line "core 2 title streamer: voted above target": every entry judged
  against the title's rule (target as the rule gives it, or not: not recomputed), voted above
  target by cap, those voting 3 by cap, by the record's tier count and with bits 28-31 zero, and
  the first 10 voting 3 above target with their counters, record words, size, pages per tier,
  slot bytes and texture (format, levels). (test targets_follow_the_records_cap)
- **From a texture to its entry** (round 25): slot +0 object, its +0x28 the title's texture, whose
  +8 desc holds the ID3D12Resource at +0x20 (else its GPU address at +0x18, moved through the
  window `[0x149e1dac0]`/`+8` to `[0x149e1dad0]`; FUN_144ecc8f0). On landing FUN_140121c70 sets
  the view's MostDetailedMip (FUN_144ecc510) to `tiers + 1 - minus - loaded`, loaded = min(slot
  +0xc, +0xe), 0: the last level only. A 1024x1024 BC7 leaf texture has 3 levels to stream and 8
  in the tail (xg): cap 3, tier 0 = level 3. (title code, xg)
- With `VICTORY_CORE2_PICKS` (the `_READS` variant's picks): line "core 2 title streamer: picked
  leaf textures and their entries" (every 5 s, on its own thread): each picked texture (title
  address, object, the view's first level, our copy's, the view's 8 words for `gdk xg srd:`)
  with the entries whose slot texture is it (by object or address): target, current, list,
  votes, record tiers and cap, slot bytes, and the first level by the title's rule at current
  and from the slot; "NO ENTRY names it" otherwise. (test first_levels_follow_the_slot)
- **Requests and tickets** (round 26): an entry's four counters count requests, not users. A
  user holds a ticket (u32: request index + 1 in bits 0-28, its tier in 29-31). The request (16
  bytes at the pool `[0x1498cc208]`) keeps its users in a score (+0: 1/1<<16/1<<24/1<<32 per
  user); its tier is the score's highest (FUN_144dab720), capped by +0xe bits 1-3, applied in +0xd
  bits 4-6. Applying walks its asset tree in order (nodes 0x30 bytes, pool `[0x1498cc210]`, built
  by FUN_143e42c80: a binary tree, left +0x20, right +0x22, up to four assets per node, +0x25 =
  count - 1, values u64 at +0 + 8i, entry index + 1 at +0x26 + 2i) and moves one count in every
  asset's entry (FUN_144dabf60, FUN_144dac230, FUN_140007b30). (title code)
- **Who moves a score** (round 27, title code): only FUN_144e3afd0 (its weights table has no
  other reader), entered from the setter FUN_1451ac2b0 (a ticket set to a tier), FUN_144e9e0f0 (a
  user added at its ticket's tier: by FUN_144e9e0a0, a ticket copied, or FUN_143e42b70, a request
  made) and FUN_144e3af50 (a ticket released). Round 26's setter hook missed copies and releases.
- **The users of texture sets** (round 27, title code): FUN_14062b9e0 sends an entity with a
  drawable that has texture sets to FUN_1421f9b10. It votes each set's tier with FUN_144f4fbd0
  (the boxes of the geometry using it, against per-texture distances or the entity's thresholds),
  capped by the viewer's +0x4c, then FUN_144fcab50 (rises held while driving at 28 m/s or more).
  A new or changed tier goes into a 0x40-byte entry on the record's list (+0x1c, +0x20: +4/+8 the
  asset list, as in the request's nodes; +0x3c the tier). FUN_14062bcd0 and the job FUN_1451abf10
  turn the entries into map entries `[0x147129088]` (FUN_1451ac1f0: copy the ticket made by
  FUN_1402eaeb0, then set its tier; FUN_1405e6010 for entries already there). These are the
  users of the requests the leaf textures are in.
- **The texture set's tier** (round 28, title code): FUN_144f4fbd0 takes the squared distance
  from the camera to the boxes of the geometry using the set (inside one and below t0 / scale:
  tier 3 at once; it writes the distance out) times the viewer's +0xc3c against three
  thresholds; the first above it picks [3, 2, 1, 0] (FUN_144f50520), none 0. The thresholds come
  from the set entry's texel figure f (+0x38): f >= 0 gives `t0 = max(s^2 x f x viewer +0xc30 x
  K, MIN)`, 4 t0, 16 t0 (FUN_144dab5e0, FUN_144dab670; s = FUN_144fcacd0, the entity's scale);
  f < 0 the per-texture distances or the entity's own thresholds. f = x / (n / 4)
  (FUN_144e9a3f0; -1 when none): x the largest positive density of the geometry using the
  texture (FUN_1421fb450, from the drawable's own table, times a per-texture factor squared), n
  the largest texture's texel count (asset record +8 x +0xa, FUN_14005bce0). Viewer +0xc30 is
  (H / 2 x cot(fov / 2))^2 of the viewer's viewport (FUN_140770b10, FUN_140770d80; +0xc2c the same
  against 3840x2160 at 51.3 degrees). The asks line's "d" is the entity's box distance
  (FUN_144fd05e0), not this function's: 0 when the camera is inside a type-12 batch's box.
- The join line adds the requests reaching the joined entries (users by tier, score tier, cap,
  applied, asset count, root node with its assets, tree size) and publishes their indices and the
  leaf entries' asset values. `VICTORY_CORE2_VOTES=1` also hooks FUN_144e3afd0 (its `cmp dl, r8b;
  jz` head rebuilt in our trampoline) and FUN_1421f9b10, and tells every 5 s: the score moves into
  those requests by kind (set, copy, made, release), old x new tier, where copied or released
  tickets live (texture-set map, entity map, archetype map, a stack local, elsewhere) and caller;
  and the texture-set entries asking for a leaf asset (entity, viewer, distance, tier, entity
  vote, type, LOD type, group, record +0x76/+0x77) by distance band x tier, the nearest 12.
  Round 28 hooks FUN_144f4fbd0 too: each ask carries the call that made it (its distance, scale,
  thresholds, tier, flag), f to four digits, s, viewer +0xc30 and t0 again from f ("same"); the
  window counts asks with their call, f below 0, thresholds[0] at MIN and zero.
  (tests a_request_reaches_its_tree, tickets_are_counted, asks_are_counted)
- **Who raises the leaf requests** (round 32, title code). The picked leaves' requests (users at
  tier 0, 10-16 assets each) are archetype tickets. FUN_14528f2e0 makes one per archetype at
  tier 0 for all of the archetype's assets, in the map `[0x14abce0f8]` keyed by FUN_144fd0d70
  (archetype +0x58, +0x84). FUN_1450c00c0 releases them. Only two things raise one: an entity
  vote of 1-3, or a texture set that names the asset. For an entity vote, FUN_144fd0730 copies
  the ticket into the entity map through FUN_144fd0870, at the record's +0x7a; a vote of 0 adds
  no user. A texture set names the asset through FUN_1421f9b10 → FUN_14005bce0, which lists the
  shader's streamed references (bit 63). FUN_14062b9e0 picks one route per gathered entity:
  - it does nothing while the record still holds an earlier vote's entries (+0x1c);
  - entities with texture sets (drawable +0xb0) go only to the sets;
  - the others go to the entity vote.
  A set whose FUN_14005bce0 is false once is marked dead for good (FUN_1421fb2f0: its +0xb0
  entry's +0xc = 0xff) and skipped after (FUN_1455a9bb0). FUN_14054bd00's copies (callers
  FUN_142593560, FUN_14054bb90, FUN_1407945c0) are reads, released at once.
- `VICTORY_CORE2_VOTES=1`, round 32: FUN_14062b9e0 and FUN_14005bce0 are hooked. For the
  entities whose archetype ticket reaches a picked leaf entry, the votes line adds:
  - calls and distinct entities;
  - by route (entries pending, texture sets, entity vote, another path) and distance band;
  - the entity votes' tiers, and the other paths by type and LOD type;
  - in their texture-set calls, FUN_14005bce0 named a leaf asset / true without one / false
    with a leaf reference / false without;
  - set tier calls, dead sets of their drawables, and the nearest 8.
  (tests the_archetype_map_is_probed_as_the_title_does, leaf_routes_add_up)
- **A texture set's ticket, end to end** (round 33, title code). FUN_1421f9b10 keys each set in
  the map `[0x147129088]` by a hash of record +0x68, entity, drawable, viewer +0xc18, model and
  shader. A new key runs FUN_14005bce0: the shader's texture parameters with bit 63, as assets
  (FUN_1450e2130, the entity's remaps, less 11 excluded at `[0x147129158]`, at most 64).
  - Tier: FUN_144f4fbd0, the nearest box of the set's geometry. Type 12 batches use their instance
    nearest viewer +0xbe0 and no culls. Others with the cull flag skip geometry outside the frustum
    (+0xa30.., +0xc00), the cone (+0xba0, FUN_1421fb350) or under the angle +0xc38 (fov x
    +0x20, no screen size). None passed: FLT_MAX, tier 0.
  - The same tier again zeroes the ticket's age. A new or changed tier: FUN_1452f42a0 adds the key.
    The job FUN_1451abf10 makes a ticket over the set's assets (FUN_1402eaeb0; a new request by
    FUN_143e42b70) and copies it into the map (FUN_1451ac1f0). Its stack copy is then released:
    the votes line's "-> none" moves via +0x51ac177, 49 of fg2's last 57 tier 1-3 releases. A
    changed key goes through FUN_14532af60 -> FUN_1405e6010.
  - Release: FUN_14003a170 -> FUN_144e463f0 each frame adds the frame's ms (up to 33,
    `[0x14ab5d020]`) to the age and releases at age >= lifetime (record +0x74).
  - fg2: set requests land on the entries the renderer reads. Targets 2-3 there give view first
    levels 0-1 (target 3: level 0 in 44 of 58 samples). Target-0 entries (~160 of 310) hold only
    tier-0 users. The asks' "d 0.0" is a type-12 batch's box. The set's own distance is d2: 487 m^2
    = 22 m, tier 0 under t0 29.5 (tier 1 within 21.7 m).
- `VICTORY_CORE2_VOTES=1`, round 33: the leaf routes add their set tier calls by the set's own
  distance (bands, then "none passed the culls") x tier and by viewer x tier, with the cull flag.
  The join line adds the set map's tickets on the leaf requests by tier, and per picked entry its
  requests' users against its set tickets (NONE: no set names it), f, lifetime, age. (tests
  leaf_routes_add_up, set_tickets_are_told_per_picked_entry)
- `VICTORY_CORE2_VOTES=1` (any core; `victory-hle` `modules/tiervotes.rs`): FUN_144fd0520 hooked;
  line "core 2 title votes" every 5 s: calls by tier, by viewer, by distance band x tier, near
  (< 20 m) by LOD group x tier (adds up), and the nearest 10 entities and nearest 16 voting tier 0
  with every part: distance, type, group, LOD type, the archetype's word 0x18, radius, flags and
  texel figure, `s`'s factors, `lod` (FUN_144e9a210), K, MIN, the title's thresholds
  (FUN_144fd0590) as metres at the viewer's scale, the tier, and the tier and thresholds again
  from the parts ("again same", "parts agree"). (tests the_tier_is_the_first_threshold_passed,
  the_census_adds_up, the_nearest_are_kept, the_layout_is_1_0_2_1s)
- **Both cores** (round 29): the streamer and votes lines name their core ("core 1 title
  streamer", "core 1 title votes"). Under core 1 each present samples (`host.rs`, no core 2
  submission line) and the lines come at most every 5 s; the image base comes from the runner
  (`hold::image_base`: core 1 does not hook the ring). Each viewer adds its viewport half size
  (+0x670, -+0x684). The leaf joins, tickets and asks need core 2's picks.
- Line "core N title streamer: shown" (every 5 s, on the join thread): every entry with a slot
  texture, the title's side (the first level from the slot [0, 1, 2, 3, 4+]; current at target,
  below, above) and ours: the host copy of the texture at the slot's address
  (`resource::copies_at`, read without counting as a use): no texture of ours, no copy now, a copy
  from the title's level (its share of the copies), 1, 2, 3+ levels coarser, of those held there
  by the card's mapping alone; the first 6 coarser by title address. The title's side is the
  title's own streaming and must match between the cores at the same spots; our side is where
  they differ. (test the_shown_census_adds_up)

## Unconfirmed

- The read-back slots land before the title reads them (`rb_stale` ~0, with the check
  `rb_differ` ~0) for < 1 ms a frame (`rb_record_ms` + `rb_land_ms`), and the ground is sharp:
  the downtown road's markings (seen in c2tex1 with the generic landing) and the beach sand.
- Whether the beach sand's blocks are the terrain feedback (`rb_terrain_requests`) or the page
  making after it (`rb_terrain_pages`, `_waiting`, `_drawn`; see the terrain section). c2tex1's
  levels census rules out held levels (473 held back, 2 seen in the last 2 s). (run c2tex1)
