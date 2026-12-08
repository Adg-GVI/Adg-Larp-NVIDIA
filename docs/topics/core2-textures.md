# Core 2: textures and the picture

How core 2 makes host textures from arena bytes, keeps them current, writes back the ones the
title reads, and the picture faults found so far. Overview: [core2.md](core2.md).

## Host textures (`core2/textures.rs`)

- One host texture per (address, shape), owned by core 1's resource code
  (`resource::host_copy`), reached through `descriptor::host::make_view` when core 2's
  `core2::views` writes a texture record. Then `core2::textures::track(resource)`; a host copy
  replaced (new serial) is registered anew. (code textures.rs)
- Not taken: planes, levels on demand (off), layouts the detiler does not address (4 KiB and `_T`
  XOR modes, multisampled). `c2_tex_refused` counts refusals (asked at each new view),
  `c2_tex_refused_n` textures, `_plain` those with no target/depth/UA flag; line "core 2 refused
  textures" names the kinds (why, use, format, size, levels, swizzle). (code textures.rs)
- **Detiled on the card from the arena** with the detile program (`crate::detile::plan`,
  `record`): it reads the texture's bytes by arena GPU address, writes placed footprints into a
  scratch buffer (groups of 256 MiB), then copies into the host texture. Levels as core 1 reads
  them (`resource::read_from`, `Layout::bytes_from`). A larger scratch or check buffer's old one is
  held until the card ran the head lists sent before (CRASH7, `gd_held`). (tests detile::tests)
- **When:** at registration (unless the card already wrote the host texture: then it is the
  truth), and when bytes under it change. A page→texture map (64 KiB title pages) is fed at each
  visibility point by `Syncer::take_written` (exact ranges, diffed pages that changed) and
  `Arena::take_changed` (mapping changes, commits, DirectStorage writes by page number).
  `core2::sync::at_submission` runs the page sync, then one list on the arena's queue with every
  dirty texture's detiling, ahead of the title's lists. (code textures.rs)
- Host textures rest in `COMMON` between lists (detiling: `COPY_DEST`). (test textures_rest_in_common_between_lists)
- **Render targets and depth** (`textures::card_wrote(resource)` from binds): the host texture
  stays the truth; detiled again only when the CPU, DirectStorage, a mapping or a card copy
  (`textures::arena_written(at, len)`) changes its pages. (code textures.rs)
- **Read back** (`crate::texback` kinds, the ocean maps): `textures::read_back(list, resource,
  state)` records a copy of the subresources and the card's retiling into the arena at the title
  address; `Retiled::land()` lands them into title memory after the flight
  (`readback::land_now`, any memory kind). (test read_backs_land_the_same_bytes_before_the_fence)
- API: `track`, `forget`, `card_wrote`, `arena_written`, `read_back`, `Retiled::land`. (code textures.rs)
- The registry is an `RwLock` (title threads' `card_wrote` and `get` only look); a texture is
  pushed on a dirty list when its mark goes clean → dirty (`track`, `mark`, `mark_all`), so the
  head never scans all ~56,000 textures; `forget` and `track` clear a mark. (code textures.rs)

### Textures of the card's kind (C2V5c, C2DETAIL)

- Target, depth and unordered-access textures start at zero, never detiled from the arena (`c2_card_kind`, C2V5c).
- On the console they are plain memory until the card writes them (a target bind or clear, a copy,
  an alias move, a call through their unordered access view; a view made is no write).
  `c2_card_kind_changed` counts changes to their memory before that, a line names 24 kinds and the
  source. `VICTORY_CORE2_CARD_KIND_FOLLOW=1` (off) detiles colour ones on such changes until the
  card writes them (`c2_card_kind_followed`). (test a_followed_texture_of_the_cards_kind_takes_the_titles_bytes_until_the_card_writes_it)

## Texture memory: held levels (C2M, C2U, `core2/held.rs`)

- Core 2 makes a host view for every `Create*View`, so core 1's `resource::want_level` saw every
  view ever made and copies only grew (core2f: VRAM 33 of 30 GB, title-filled copies 14.2 GB vs
  core 1's 4.8). (run core2f)
- **Held levels follow the slots** (`VICTORY_CORE2_HELD`, on): each `Create*View` tells, for its
  title slot, the placed texture and first level it shows now (a bit per slot address keeps the
  ~26,000 buffer records a frame off the lock). A copy starts at the lowest first level the slots
  show now (`resource::held_base`). A change waits for the next visibility point: the **refit**
  makes the copy again (`resource::rebase`; larger at once, smaller after 1 s; 512 a point),
  registers it dirty, and after the card ran that list (`views::remake_after`,
  `views::remakes_due`) every pool slot that showed the old copy is remade; the old copy goes after
  a quarantine on core 2's fence. (test held_levels_follow_the_slots)
- **Held levels follow the mapping** (`VICTORY_CORE2_MAPPED`, on; `held::mapped_from`): the title
  streams levels by mapping and unmapping the pages of larger levels; a copy never starts below
  the first level whose pages (and all smaller levels') are mapped. Mapping changes
  (`Arena::take_changed` → `Textures::remapped` → `held::remapped`) trigger refits. Views from a
  level below the copy's first show its first (`descriptor::host::from_base`). (test held_levels_follow_the_mapping)
- The title's views have no min-LOD clamp: `CreatePlacedRawShaderResourceViewX` (device slot
  0x230) carries `MostDetailedMip`, `MipLevels`, `ResourceMinLODClamp` (always 0), resource
  location, format, memory type. Samplers (`CreateSamplerX`, 30 distinct) are shared, so cannot
  carry residency. The mapping is the title's own record of residency. (unverified)
- Streamed textures re-described in another size or place make a new resource each
  (`descriptor::host` `Kin::Sized`/`Moved`) that nothing releases (`placed_tex` 52,979 in core2g). (run core2g)
- Growth fields: `c2_tex_mb`, `c2_tex_card`, `c2_tex_held`, `c2_tex_whole_mb`, `c2_tex_unmapped`,
  `c2_tex_partly`, `c2_untracked_mb`, `c2_refit_grown`/`shrunk`, `c2_tex_mapcut`, `c2_remapped`,
  `c2_tex_unshown`, `c2_tex_beyond`, `c2_views_remade`, `c2_held_slots`, `c2_refit_waiting`. (code growth.rs)
- Result: core2idred VRAM 25.1 of 29.3 GB; core2j host textures 7.3 GB. (run core2idred) Copies no
  slot shows are let go after a while (C2CH): [core2-card-memory.md](core2-card-memory.md) "The let-go".
- Tests: `core2::tests::held_levels_follow_the_slots`, `held_levels_follow_the_mapping`.

### Levels the copies hold (C2PIC, `core2/levels.rs`, `VICTORY_CORE2_LEVELS=1`)

- A copy is made larger only for a texture some slot shows now (`Textures::refit`): a texture whose
  slots were all written with other views keeps a copy from the level the mapping showed when it
  was made, even once the mapping shows more. Such a copy is **held back**. The design chose this
  so that earlier states of streamed textures do not grow. But only `Create*View` writes count
  (`held::note`): a texture whose view was made in a slot since reused, and which is still drawn
  through byte copies of that record (the table builder copies records, [title.md](title.md)),
  counts as shown by no slot. (code held.rs; inferred)
- **Shown again**: a slot that shows a texture no slot showed, from a level below the first its
  registered copy holds (`held::copy_base`, kept by `Textures::track`/`forget`), tells it changed
  (`held::note`); the refit makes the copy again through `resource::rebase` from the slot's first
  level (and what the mapping shows), and its views are remade on it. Growth goes only through
  the refit, never `want_level` (nothing under core 2, [core2-card-memory.md](core2-card-memory.md)).
  A copy let go has no base: its view makes it anew, the refit never brings it back. Held-back
  copies (no slot) are not grown. Counted `c2_held_shown_again` (growth line). (test
  held_levels_follow_the_mapping, core2::held::tests::shown_again_below_the_copy_is_a_change)
- **Held back, seen** (C2PIC, core2move1's blocky billboard): census fields
  `c2_lv_held_back_seen_2s/_10s/_older/_never` (when a slot last showed the copy from below its
  levels, `held::seen_below`; in `c2_lv_adds`), line "copies held back that a slot showed below
  their levels in the last 2 s"; `describe` says it. `VICTORY_CORE2_HELD_SEEN` (on; `0` off): the
  refit grows a held-back copy a slot showed below its levels in the last 10 s
  (`c2_refit_seen_grown`). core2geo2: grown 42,349, seen within 10 s 302 → 16, VRAM 26.7-27.6 GB
  (core2geo1 25.9) of 29.9, never over; a billboard sharp. (test held_levels_follow_the_mapping; run core2geo2)
- **Census** (growth line): every copy the title fills in one class, `c2_lv_whole`, `_as_slots`,
  `_to_grow` (a slot shows more: the next refit), `_as_mapped` (no slot, as the mapping shows),
  `_held_back`, `_to_shrink`; `c2_lv_adds=yes` when they add up to the copies and those past
  level 0 to `c2_tex_held`. Line "core 2 levels: copies held back" names the six that lost the
  most levels (title address, size, format, levels, copy from, now, slots, map); line "core 2
  levels: copies a slot shows with more levels than they hold, not made again yet" the six
  `to_grow` (a refit takes those at the next point: the same ones census after census are
  stuck). `c2_lv_to_grow_stuck`: of `to_grow`, those no refit waits for (`held::pending`); 0
  unless the refit has a gap. (test held_levels_follow_the_mapping)
- **Shown coarser than mapped** (C2TEX): `c2_lv_as_slots_map_finer`/`_mb`/`_seen10s`. Mapped is no proof of
  finer levels: levels lie smallest first, the mip tail at the start (`xg layout`, 1024² BC7: levels 3-8 in
  64 KiB), so the next texture may lie there; round 10's picks check that. (tests)
- **Pass reads**: with `VICTORY_SNAP_STRIP`, each strip line adds the texture views the pass's
  calls read (`views::texture_view_levels`): the view's first level and count, and the texture as
  above; "SHOWS n LEVELS FEWER" where the copy begins past the view's first level. Those are
  followed. (test held_levels_follow_the_slots)
- **Followed textures** (up to 8; `VICTORY_CORE2_LEVELS_FOLLOW=<hex title address>,...` or from
  the pass reads): their slot writes, refits (held back, made again) and registrations, line
  "core 2 levels: a followed texture" (400 at most). (code levels.rs)
- Samplers with a minimum LOD above 0, a bias of a level or more, a secondary bias or the min-mip
  flag are logged once ("a title sampler that limits detail"; `D3D12XBOX_SAMPLER_DESC`). (code sampler.rs)

## Read-backs of textures (C2G, `VICTORY_CORE2_BACK_COPY`, on)

- The read-back set is by kind (`crate::texback`, `VICTORY_TEXTURE_BACK`): in core2k 46
  textures, 11.7 MB a frame (256x256 `R32_FLOAT`, 256x256 and 64x64 `R32G32_FLOAT`, 128x128
  kind 36); most are likely not the ocean maps the title reads. (run core2k)
- At the present the submit thread records one list (`Textures::retile_all`): subresources
  copied into one buffer, retiled into the arena at each title address, a global barrier, then a
  copy of each texture's tiled bytes into a READBACK buffer (`readback::Backs`, pooled). The
  finisher lands each by memcpy (`readback::land_copied`) after the flights' lands and before
  the title fences behind them. 11.5 MiB: 12.6 ms (BAR + lander) → 0.84 ms (memcpy) + 0.53 ms of
  card. `Map` lands (query results) still go through BAR ≤ 256 KiB or the lander. (code textures.rs)
- Fixed with it: a title fence could be set before its read-backs landed (`Line::landed` now
  decides, not `Line::done`). Test `read_backs_land_the_same_bytes_before_the_fence`. (test read_backs_land_the_same_bytes_before_the_fence)

## Detilers (W4, `crates/victory-gpu/src/detile.rs`)

- Layouts addressed: linear, 256 B / 4 KiB / 64 KiB `S` and `D` (2D, arrays, thick 3D), and the
  64 KiB XOR modes `R_X`, `Z_X` (1-8 bytes), `S_X`, `D_X` (2D, arrays; equations and slice XOR read
  from XG); every element size 1-16 bytes. 4 KiB and `_T` XOR modes and MSAA are not addressed.
  Our `XGSuggestSwizzleMode` gives 4 KiB `S` for plain textures, `R_X` for targets, `Z_X` for
  depth. (test depth_standard_and_display_xor_textures_land_where_the_consoles_library_puts_them)
- **One formula, no tables** (`victory_formats::texture::Layout::equations`): each address bit
  within a block is the parity of some x, y and depth bits; `Layout::slice_xor` adds the XOR
  modes' slice XOR (root constants 13-15). Test `equations_give_every_address`. (test equations_give_every_address)
- Kernels: HLSL compiled at run time (D3DCompile, SM 5.1). `detile` reads raw console bytes
  (root SRV) and writes a copy's placed footprint (root UAV); `retile` the reverse
  (`InterlockedAnd`/`Or` on dwords, so padding and neighbours' bytes stay). One dispatch per
  subresource, 32 root constants, 32×4 threads a group. Reads past the given bytes read zeros.
  CRASH7: those bytes end at the arena buffer's end (`gd_source`), a job's rows at its host
  footprint (`gd_rows`), a texture's rows within the scratch or it is not recorded (`gd_refused`).
  A buffer, not the texture: BC formats have no writable view, and UAV on sampled textures
  costs the card compression. (code detile.rs, tests a_job_past_its_host_footprint_is_cut_and_writes_nothing_past_it, a_texture_past_its_arena_buffer_reads_only_what_is_there)
- P0-4 passed (2026-12-01): equal to `Layout::detile`/`tile` and XG's texel offsets in every mode,
  404-956 GB/s on the 5090; a frame's ~60 MB ≈ 0.07 ms of card. Tests: `detile::tests` (`speed`
  with `--ignored`). (test texel_offsets_match_the_consoles_library)
- Core 1 use: `VICTORY_CARD_DETILE=1` (off; line "card detile: ..."), never measured in game. (unverified)

## Per-draw duties core 1 had that core 2 does by barrier

- **Depth-stencil planes** (C2V): the title's tiled lighting writes each pixel's material class
  into the depth plane and masks into stencil by compute, then draws each class with depth test
  "equal" (`host.rs` `plane_now`). Host depth has no UAV, so writes go to twins (R32 depth plane,
  R8 stencil plane). At a title barrier into UAV the stencil twin takes the plane; out of it the
  stencil plane takes the twin's and the depth twin is drawn into the plane by core 1's pass
  (`host::record_plane_pass`), then viewports, scissors, topology and targets are set again
  (`Recorder::planes`, `Recorder::after_pass`). Test `stencil_twins_follow_the_titles_barriers`. (test stencil_twins_follow_the_titles_barriers)
- **Views placed in another format** (`core2/aliases.rs`): the title packs light as R9G9B9E5 into R32_UINT textures by compute and samples it through R9G9B9E5 views at the same address (sky, probes, bounced light). A title barrier taking the written texture out of a writing layout copies its texels into every such view's texture through a buffer. (test views_placed_in_another_format_take_what_shaders_wrote)
- **Views over written memory** (C2WARN): a placed view made over a texture the host writes (`texture::placed_in_host_written`) counts as served when the alias copies fill it (`resource::serves_alias`: same address, shape and texel width; the written one a target or unordered texture): growth fields `c2_placed_over_written_served`, `_unserved`; only an unserved one logs "HERO LEAD" (rb1a's 34 a run were all copied R9G9B9E5-over-R32_UINT pairs). A copied texture's record lasts until the title releases its resource object (`texture::forget`); a view that cannot show it (`texture::may_show_copied`: its memory runs past the copied texture's, its size is none of its levels', more layers, or other elements) is another texture the title placed in that memory: filled from title memory, counted `c2_placed_over_written_reused`, logged at INFO (with `copied_live`), and the record there ends (rb5 at 86 s: a 512x512 one-level BC7 view, 256 KiB, at a 256x256 nine-level BC7 texture of 90,112 bytes a copy wrote; test a_view_of_another_texture_over_copied_memory_ends_the_copys_record). Castable formats are not used: a view bound to one texture would go stale when transient memory passes to another alike one (C2V5). (test views_placed_in_another_format_take_what_shaders_wrote; rb2: 34 served, 0 unserved) A texture the title fills placed over a live target that it cannot show (`resource::may_show`: no level of the target has its size, more levels or layers, other elements, or more bytes) is another texture in that memory (fg2 594 s: 512x512 R8G8B8A8 of 8 levels, rb8a 194 s: 1024x1024 BC7 of 9 levels, each over a 1920x1088 sRGB target): filled from title memory, counted `c2_placed_over_target_reused` (INFO), and the target leaves `TARGETS_AT` until the card writes it again (`resource::target_written` from core 2's `card_target`, `c2_target_back_after_reuse`). From the title's code: that target lives in a streaming allocation (`FUN_14260c730` takes it from `FUN_140f83c30` and makes the target through `FUN_14034beb0`/`FUN_14193de10`, device 0x428), and its release (`FUN_1408764b0`) frees the allocation while the texture object (`FUN_144fb0380`, a count) releases the resource only at zero, so the memory can hold a streamed texture while the target's resource lives. One that may show the target but is no alias (a view of a depth texture) still warns "is not like it" once per kind of pair, counted `c2_placed_fill_over_target`; the line says both title addresses, both flags, the memory map's region and the frames that made the target. (tests a_filled_texture_over_a_target_of_another_shape_is_counted_once, a_texture_that_cannot_show_a_target_ends_its_claim_until_it_is_written)
- **The check line** "core 2 checks" (`core2/checks.rs`, every build, every 5 s): one draw in 64
  keeps its tables' and root views' addresses; at submission the first four entries of each table
  are read in title memory and in the arena page the card reads: differences, null views
  (`views::why`: title's own null, placed UAV, no texture, copy refused, view refused, typed outside
  the arena, pool full, unknown), records outside the arena, null target binds, alias copies. (code checks.rs)

## Picture faults (state 2026-12-02, C2V5)

Reference: c1nobvh (core 1, balcony save). Core 2 runs with RT on from 2026-12-02
([decisions.md](../decisions.md) "Core 2 runs with ray tracing on"); RT-off faults are not chased.
(run core2v5d)

- **RT off only** (not chased): ([core2-recording.md](core2-recording.md) "Ray tracing off"); magenta, history. (run core2v5c)
- **Hair** (fixed, C2V5d): committed resources in the arena ([core2-sync.md](core2-sync.md) "Placement"). (run core2v5d)
- **A card over Jason's head** (cause unknown; core2rt3, core2c3; right in 8 other runs): watch with
  `VICTORY_CORE2_WATCH=64x320f41`, `_WATCH_PROGRAMS=2d0cace65bc05bb2` (~700 ms a frame); history.
- **Water patches** (open, C2WATER): pier-shaped teal bands and blobs in stretches (core2lake4),
  measured by filtered strips ("Pass strips") at a fixed view with the waves frozen ("Recording a
  probe view"); green specks under the dock (core2pool1 shot 12). **The edge while moving**
  (C2RTFX, open): not the screen targets detiled again (core2water4's `c2_card_redetiled` names
  256x256 BC textures only) nor the reflection lists left behind ([ray-tracing.md](ray-tracing.md)
  "Flicker"); next: "Who wrote what a pass reads" with `Water`. (run core2water4)
- **Water at the bench circles** (open): no seabed (core 1 gate4c1c has it), dark blobs by islands.
  TLAS, alias moves, tile records ruled out. Both gates (surface resolve 0xa0, CS_Transmission 0xe0)
  read one 2580x1080 R32 depth (waterx2), card-written this frame. CS_Transmission upsamples the half-res
  output of CS_TransmissionVolumetrics_Tiled (a 1290x540 R10G10B10A2, weight = its alpha). That pass
  and its LocalLights twin read a 2580x1080 R8 no card pass ever writes, every frame (waterx2's ages).
- **Jason's shirt print, billboards** (fixed): "Shown again" above. (runs core2shirt2, core2geo2)
- **Read-back buffers** ([core2-readback.md](core2-readback.md)): CPU sees zeros (crash1), `MAP_LAND` fixes it (rtfx2) at ~15 ms a frame.
- **Blurry ground, blocky sand** (C2TEX, open; benchshot1 shots 4, 9): a virtual texture from the
  title's feedback ([core2-readback.md](core2-readback.md) "The title's read-back buffers"); held
  levels ruled out (c2tex1). Views from level 1-2: "Shown coarser than mapped". Trees: "Leaf cards".

### Texture ages (C2WATER, `core2/ages.rs`, every build, off by default)

- `VICTORY_CORE2_AGES=<text>,...`: every card-written texture keeps its frame and writer; reads by
  programs whose label or own names hold a text count per (program, texture) by age (0-3, 4-7, 8+,
  never). Line "core 2 texture ages" (5 s, adds up): stale alias reads, TLAS word ages, textures
  detiled again, inputs read 1+ frames old, render-kind inputs holding only the title's bytes (with
  title memory, flags, and the textures from its first byte: shape, card's, alike for card twins).
- Stale alias read: the card wrote the view's texture after its last move; `_ALIAS_AT_READ=1` moves it at the read. (test texture_ages_and_stale_alias_reads_follow_the_cards_writes)

### Snapshots (diagnostics builds)

- `VICTORY_SNAP=<WxHfN>,...` works under core 2: at a pipeline change, a target change and list
  close the recorder copies bound targets of the listed kinds (and depth if listed) into
  read-back buffers; at most 3,000 copies and 4 GiB, kept for the run; 6 pictures saved a present.
  R32G32_UINT drawn as a mask, R9G9B9E5 in colour, R32_UINT also as packed light (`-packed`). (code snap)
- `VICTORY_SNAP_PIPES=<hash prefixes>`: only before and after the named pipelines' passes; adds
  depth/stencil planes' most common values and the pipelines' host state on lines. (code snap)
- `_NO_DEPTH=<hash prefixes>`: no depth test (`ALWAYS`); `_VIEWS=<root parameter>:<dword>,...`: the
  2D textures those entries name, before and after ("a view the pass's table names");
  `_BUFFERS=<root parameter>:<dword>:<field byte>,...`: the buffer, card vs CPU ("snapshot buffer
  field"). With `VICTORY_CAPTURE`/`_GO`; outputs in `E:\VictoryRecord\<tag>`, deleted once read. (code snap)

#### Pass strips (`VICTORY_SNAP_STRIP`, C2PIC)

- `VICTORY_SNAP_STRIP=<x0>,<y0>,<x1>,<y1>/...`: lines or boxes in fractions of the screen (`/`
  between strips). On listed frames (`VICTORY_CAPTURE_FRAMES` or `_GO`), after every pass
  (pipeline change, target change, list close), the texels under each strip of every texture of
  the screen's shape the pass wrote (render targets, textures its UAV entries name through
  `views::texture_view_at`): 2D, one sample, not depth, width over height within 3 % of
  `VICTORY_SNAP_STRIP_ASPECT` (3440/1440); each box scales to the texture. (test strips_are_boxes_of_the_screens_fractions)
- One `CopyTextureRegion` a strip into 32 MiB read-back buffers (`Recorder::around` moves the
  texture to COPY_SOURCE and back); at most `VICTORY_SNAP_STRIP_MOST` copies (65,536), 12 KiB
  each (1-4 GiB). Saved 3 presents later to `<VICTORY_CAPTURE>\strips.txt` in recording order:
  sequence, frame, list, texture, size, format, "target"/"unordered", strip, box (`step n`),
  hashes and program names, the reads (levels census; `from` the host keys and shapes of textures
  its tables read, 32 at most), the texels as numbers (`pixel::texel_values`; else hex), or `same`
  (unchanged since its texture's last line). (test a_strip_holds_the_texels_under_its_box)
- `_PROGRAMS=<text>,...` keeps passes whose label holds a text, `!text` drops them (`!DeferredTextured`, not `!Deferred`: water's `PS_ResolveDeferred`); `_STEP=n`: every n-th texel. (test strips_are_taken_after_the_passes_the_program_filter_keeps)
- Reading: the first line down a strip with the fault's values names the pass; `probes\strips.py <file> frames|passes`: the final's dark share by frame, each pass's correlation with it. (code strips.py)

#### Recording a probe view (C2PROBE)

- The view: the trainer's `VICTORY_PROBE_VIEW` ([trainer.md](trainer.md) "Probe views") writes
  `probe-view-<k>` into `VICTORY_RUN_DIR` when view k is shown. `VICTORY_CAPTURE_GO=<that file>`
  with `VICTORY_CAPTURE_GO_FRAMES=<n>` saves (and strips) n frames from the second after (3 unless
  set); a trigger file older than the process is an earlier run's, not taken. (test core2::skip::tests)
- **Skipped programs** (`core2/skip.rs`): `VICTORY_CORE2_SKIP_PROGRAMS=<text>,...` leaves out the
  calls whose label holds a text (`Recorder::bind_as`); `@readback` = compute programs seen writing
  a `crate::texback` kind (the ocean maps: `OceanWaveSim`'s passes, title FUN_14081c8b0,
  FUN_140294f80, FUN_140294db0), each named once ("a compute program writes a texture the title
  reads back"). `_AFTER=<file>` from that file on, so the waves freeze. Line "core 2 skipped
  passes" per frame-rate line. (code skip.rs)
- Reading: `python probes\probeview.py <capture folder>`: each pixel against its median over the
  frames gives the patch mask, the on/off stretches, strip lines across the mask, and `--patch`/
  `--clean` lists for `strips.py passes`. (code probeview.py)

#### Who wrote what a pass reads (`VICTORY_CORE2_READS_OF`, C2RTFX; every build)

- `=<text>,...` (labels as `_SKIP_PROGRAMS`, e.g. `Water`): every call notes what it writes (targets,
  written depth, UAV textures) by title memory; a named pass's calls look up what their shader views
  show: written this frame, the frame before, earlier, never by a pass; by itself; last writers. Line
  "core 2 reads of named passes" (recording order; adds up). A history reads "the frame before, by
  itself"; "earlier" for a texture written every frame is a frame late. (test reads_of_named_passes_tell_when_and_by_whom_what_they_read_was_written)

#### Leaf cards (`VICTORY_CORE2_PICKS`, C2TEX)

- Downtown near trees opaque dark cards, Key Lento's bare (check3-23). `PS_PropFoliageDeferredTo_GBuffer`: t8 0xac0, SGPR 14, 15. Kills (64ea0f34; DXIL the same): alpha test
  `min(b4[0xa4], b4[0x9c] + 1 - |N.V|^b4[0xa0]) > alpha`, skipped when 0x9c and 0xa0 are 0; dither
  `noise > saturate(alpha * b4[0x8c] * t8[0x640][0x26c]) * fade`, fade = switch (t9[0x20][0x20]) ?
  s0(1-v13) : 1-s0(1-v13), s0 = t8[0x640][0x260], v13 = volume fade x attr1.w. Mesh adc5c689 (DXIL
  the same at every export): UV = header dword 3's 16_16 snorm x scale; attr1.w = instance word (t9
  0xe0) byte 2 / 255; position (0, 0, 0, 1) when its hide bit (t9 0x100) is set.
- Key Lento's sticks: 6539386a with skinned mesh 89a62261 (check26): adc5c689's fetch plus 4 bones
  (t8 0xa0, 48 B, base mesh table 0x100; instances 0x120). N.V (N from attr2's quad differences)
  moves its picked thresholds within 0.25-0.5 only. Picks class its bones (round 20).
- `=<text>,...` (leaf layout only): 256 draws per 5 s. Lines "core 2 picks", "..: draw constants ..",
  "..: the clip's inputs ..", "..: the alpha texture's levels", "..: the mesh program's inputs", "..: a
  mesh input the card holds otherwise", "..: the alpha texture as the card holds it" (4 a window;
  `VICTORY_CORE2_PICKS_READS`: one variant's), "..: the skinned leaves' bones". +0 BC7 as xg (test).

## Unconfirmed

- Copies past level 0 are the title's residency (mip tail only): "another texture begins there".
- Volume detiling on the card gains in game: the planned A/B (w4ab) with its switch on and off.
- The ground's blur is the stale terrain feedback: [core2-readback.md](core2-readback.md) "Unconfirmed".
- The card over Jason's head comes from the strand widths' bytes (the watch line in frames of shots
  with the card), or from a pass the strips across his head name.
- The sticks are level 3 (check28); why tier 0: [core2-readback.md](core2-readback.md) "The title's streamer".
- The water at the circles: the volumetrics' never-written 2580x1080 R8 (waterx2) holds what the
  console writes through another texture over its memory (card twins would move it), a copy, a
  clear or a buffer view; `READS_OF` and the ages' title note name which.
