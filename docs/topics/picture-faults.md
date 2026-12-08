# Open picture faults of core 2: how each is measured

The faults the benchmark's shots show that are not yet fixed, what the title's programs do there
(dumpbins), and the measurements that name the cause in a run. The tools that find the program
first: `benchmark.md` "Program census and turns".

## Against the Xbox picture: the big faults, ranked

Target: the Series X picture, not core 1. Reference frames (4K source of a Series X video, paused,
with 2x crops: swamp water and debris, dirt yard, trailer park, suburb street) are in
`E:\CGBJ-deps\xbox-ref` (outside the repo). Ranked by screen share (by eye, 2026-12-05, p1off and
fg2; the user saw them in p1fixa/b too). Shots are not evidence: each fault gets a meter and a
pixel watch naming its draws (decisions.md 2026-12-05 "Picture faults are measured").

1. **The dark wall**: a black-brown area from a vertical edge (p1off beach-look ~60 %). "Stretched
   draws" below.
2. **Missing fine detail, bleached ground**: no pebbles, cracks, leaf litter, wet patches, contact
   shadows or floating debris; asphalt and sand near white. 30-50 % of street and beach views.
   C2DETAIL: low mips, detail/decal layers, ground cover density, the upscale, exposure.
3. **Stretched road textures**: streaks along the road (fg2 suburbs-south, ~25 %).
4. **Flat, hazy light**: low contrast, a milky haze; no deep shade or sun shafts. Whole frame.
5. **Floating black shards** in the sky (fg2 suburbs-north). "Stretched draws" below.
6. **Sparse ground cover, thin tree crowns**, and 7. **flat clouds**: medium.

## Meters, pixel watch and FLIP

Meters, pixel watch (`VICTORY_METERS`, `VICTORY_PIXEL_WATCH`), FLIP A/B: [picture-meters.md](picture-meters.md).

## The water-edge mosaic

- Seen in check13 (beach route, moving) and check18 (Key Lento circle, ~200 ms frames); intermittent.
  check22's turns: the look of turn 34 (`ve:dea09b0b` left out: blue square tiles along the water
  edge) is the mosaic's; turns 12 and 30 (nothing left out) showed none.
- How the tiles are made (dumpbin of the title's containers):
  - `VS_WaterResolveTiled_a0e5e558` (ve:dea09b0b, one indirect draw a frame) has no tile list: vertex
    v belongs to tile v / 6 of a grid of 128-pixel tiles (ceil(width / 128) a row, the width from its
    constant buffer at 0x44). It loads the R32_UINT mask at table entry 0x880, texel (tx / 8, ty / 4),
    bit (ty % 4) * 8 + tx % 8, and moves the tile's vertices to (-1, -1) where the bit is clear.
  - `CS_Tiling_Generate_Water_4daa67a3` (co:5e7cd6d3, one dispatch a frame; groups of 8x8 threads,
    16x16 pixels, one console wave64): thread 0 clears an LDS flag, a lane whose gather of the water
    texture (table 0x0) sees red > 0 raises it, and thread 0 of a flagged group adds 4, 8, 1, 2 to the
    indirect counters at 0, 32, 64, 96 (table 0x80), writes the tile lists (0x100, 0x160) and ORs the
    group's bit into the 16-pixel mask (0x180) and its tile's bit into the 128-pixel mask (0x1a0, the
    resolve's layout).
  - `CS_Classification_Water_6fdb6e78` (co:0e366d15, last of the water's passes) ORs two more masks
    of that layout (0x100, 0x120) from LDS flags, from groups the mask at its 0x40 marks.
  - Neither program clears a mask or the counters through a texture. The tiling's lanes below its
    constant at 0x338 zero the buffer at its table 0xc0 (an unordered access buffer view).
  - Title programs that zero memory through buffer views, the resets' candidates:
    - `CS_ResetTilesMask_5d3001ad` (co:a7eeed06) stores zero into three typed buffers at index
      group * 64 + lane.
    - `CS_ResetClassification_b7fbcc93` (co:a13866a1) stores (0, 1, 1, 0) at offsets 0-160, 32
      apart: six indirect dispatch records, the counters' layout.
- check25 (measured): every resolve's mask was written this frame in the same list, and no
  unordered access clear of any mask was recorded (`wt_not_cleared` = `wt_reads`).
- A mask the card writes (an unordered access texture) keeps its texels in its host texture alone.
  A write to its memory through a buffer view lands in the arena, and
  `Textures::shader_wrote` leaves such a texture as it is (`core2/textures.rs`). A reset of the
  title's through a buffer view would therefore never reach what the resolve reads, and the OR would
  only grow (inferred from the code; round 17's counters measure it).
- Our translation of the tiling counts every group with water, also groups whose water only lanes
  32-63 see (core 2's local-waves form, waves of 32, on the card: 768 of 768, both masks exact). The
  classification takes an exact single-wave form. (test water_tiling_counts_every_group_with_water_through_core2)
- `VICTORY_CORE2_WATER_TILES=1` (`core2/watertiles.rs`, release builds): per resolve call, each mask
  its tables show that the tiling or the classification wrote: when (this frame, the frame before,
  earlier), where (the same title list, another direct list, a compute list), whether an unordered
  access clear of it was recorded after that write (before the resolve), before it, or none; whether
  the resolve reads it through another title texture than the writer's (placed aliases); and the
  resolve's indirect record in title memory and on the card, with how the page sync finds CPU writes
  on its page. Line "core 2 water tiles" (with the frame-rate lines, runlog `wt_*`; each split adds
  up), the first odd reads told. (test mask_reads_tell_when_where_and_whether_cleared_after)
  - Round 17 adds the other writes to a mask's memory, by how: a shader's buffer view
    (`wt_by_shader`), a buffer copy, a buffer view's clear, a value write, the page sync's put of a
    CPU write (`wt_by_page_sync`).
  - Each read is counted by the last such write this frame: before the program's last write (the
    title's reset, then the OR: `wt_mem_before`), after it, or none.
  - Reads whose host texture holds its texels alone are counted as `wt_host_alone`.
  - The first such writes are told with their program and range.
  - (test writes_to_a_masks_memory_by_other_means_are_told_with_their_order)
- check27 (measured, every window): `wt_mem_writes` 0 of every kind; `wt_mem_none` = `wt_host_alone`
  = `wt_reads`. No buffer view, copy, clear, value write or page sync put touches a mask's memory.
- Round 18 adds writes through texture views by every other program's call to a title texture over
  a mask's memory (`wt_by_texture`, with the program). It also adds clears of such a texture's
  views (render target, depth, unordered access; `wt_by_texture_clear`). Both are counted with the
  hows and ordered against the programs' writes. Core 2 has no slot for the title's discard; check27
  logged no list method missing. (test other_textures_over_a_masks_memory_are_told_with_their_order)
- check30 (measured, 178 s): `wt_by_texture` 108 of `wt_mem_writes` 108, `wt_mem_before` =
  `wt_host_alone` = `wt_reads` = 12. Each write starts at a mask's first byte and covers its span
  (0x900 or 0x100 bytes). The writers, from their dumpbins:
  - co:3932709b is `CS_Tiling_Clear_0fd13247` (8x8 threads). It stores zeros into the image at its
    table 0xa0 over the 128-pixel mask's layout (x < ceil(ceil(w / 128) / 8), y < ceil(ceil(h / 128)
    / 4)), and into the image at 0x80 when its constant asks. Lanes x < 4 of row 0 store (0, 1, 1)
    records at 0x40 and 0x60; it writes the draw record at 0x20.
  - co:bf111839 is `CS_TransmissionVolumetrics_ClearTiles_3020842c`. It stores zeros into the images
    at 0x40 and 0x60 over the same layout, and (0, 1, 1) records at 0x20.
- check31 (measured): `wt_by_texture` 90 = `wt_by_texture_own` 90, `wt_landed` 0. The title
  resets each mask in place, through the mask's own title texture, so the zeros reach the host
  texture the resolve reads. The reset is not lost on our side. The mosaic's cause is open again;
  check31's shots show no mosaic (it has been absent for several runs).
- Card twins (`core2/aliases.rs`, `VICTORY_CORE2_CARD_TWINS=1`, off by default since check31,
  which moved none and left none of any kind):
  - On the console two title textures over one memory are one memory. On the host each has a
    texture, so a card write through one never reaches the other.
  - A card twin is another tracked title texture whose memory starts at the same byte, of the same
    tiled bytes, alike both ways (`resource::twin_alike`: size, levels, layers, texel width, no
    depth), whose texels live in its host texture alone.
  - When the card writes a texture through an unordered access texture view, each card twin takes
    its texels at the title's next barrier or the list's end (`aliases::after_writes`). A barrier
    that takes it out of a writing layout does the same (`aliases::moves`).
  - The copy goes through a buffer, as for the views placed in another format.
  - A twin written since the same barrier is left as it is: the title raced on it too.
  - With `=1`, twins of more than 1 MiB are left (`=all`: any size).
  - Twins that follow title memory are counted, not moved.
  - Line "core 2 checks": `card twins (C2GEO round 19) moved` n (KB), and left by why (runlog
    `twin_moved`, `twin_kb`, `twin_unlike`, `twin_large`, `twin_race`, `twin_follows`).
  - (card test a_texture_written_through_another_title_texture_over_its_memory_takes_the_writes)
- Round 19's water tile counters: `wt_by_texture_own` counts the texture view writes made through
  the mask's own title texture (the rest go through another). The told lines name both textures'
  shapes. `wt_landed` counts the card twin moves recorded into a mask's texture.
- The water tiles and the executions watch stay as switches, for a run where the mosaic shows.

## Stretched draws over the picture

- check40's Key Lento circle shot (793d1d9, no measurement switches): one dark brown surface over
  the right two thirds of the view, sky included, bounded by one straight diagonal edge; the water
  and islands left of it. Its colour runs smoothly from (36, 32, 32) top left to (66, 55, 45) right,
  each 100x100 block within ±4: a drawn, shaded surface in front of everything, not missing light
  (the sky has none to miss). Only the HUD draws over it. One raster triangle with a vertex far
  from its mesh draws so.
- check39's beach circle shot (09:27:13, 105.5 s; build 0f5b359 line, RT_FAR on): sharp-edged dark
  shapes on the sand by the lifeguard tower, where check37, 38 and 40 show small grey mats: a navy
  quad of about 250x115 px, sRGB (63, 64, 78) ±6, a grey parallelogram (78, 75, 86) with straight
  slanted edges over its right side, and below them dark triangles and long sand-coloured
  triangles fanning toward the sea to points. A walker inside the quad and the umbrellas draw over
  them. The fans read as triangles reaching one far point (a vertex at its mesh's origin or past
  it), the quads as their dark faces (inferred).
- **Which census catches it.** `VICTORY_CORE2_CABLES` (cable streams; a stray vertex draws a bar
  one pixel wide) and `VICTORY_CORE2_STRETCH` (the `MS_VS_Transform` family, only via its header
  or matrix) cover no terrain, skinned or other programs. The card census
  (`VICTORY_CARD_CENSUS=1`, `cardcensus.rs`) weighs every censused graphics call into colour
  targets by its pixel invocations against its first target's pixels: line "card census: the
  widest calls" (classes adding up to the calls run, how many cover a quarter or more, the eight
  widest; runlog `cw_*`) and "card census: a call far wider than before" (1 % or more and four
  times the widest its kind, pipeline and targets reached in two or more earlier censuses). It
  also runs at each bench segment's middle (`Run-Bench.ps1`'s shot); period
  `VICTORY_CARD_CENSUS_EVERY_MS` (5000). A census is one frame; a small fault is told only if its
  pipeline's earlier calls stayed under a quarter. (tests a_call_far_wider_than_its_kind_before_is_told,
  a_targets_text_gives_its_first_colour_targets_pixels, the_card_census_counts_what_each_call_ran)
- **What the census found** (check42, measured): at 142 s, in the Key Lento route's middle, call
  #2137, an indirect mesh call of the leaf program adc5c689 (`MS_VS_PropFoliageDeferred`, pixel
  64ea0f34), covered 69.79 % of its target with 7936 primitives; its widest before was 13.33 % in 11
  censuses. The Key Lento circle's own census tells no call far wider than before.
- **What adc5c689 reads** (its console code, `dxc_xs -dumpbin`): the stream through a descriptor
  built around a root view (stride 1, records 0xffffffff: no range check zeroes it), its header at
  0x00 and 0x60-0x7c (offsets, scales, axis order; positions 24, 24 and 16 bits), the instance list
  through a typed buffer record of the bindless heap, matrices (3 rows of 16 bytes) and instance
  words through table records 0x40, 0x80 and 0xe0. A record that reads as null gives zeros: a
  matrix of zeros puts every vertex at the origin of camera-relative space, the camera, and the
  near plane cuts such triangles into wedges across the view (inferred).
- **Typed views off their element** (the fix candidate, `core2/twins.rs`,
  `VICTORY_CORE2_TYPED_TWINS`, on; `=0` off). A host typed view begins on a multiple of its
  element; a console view on any dword. The title makes `R32G32B32_FLOAT` views (624 bytes, 52
  float3) at ring positions 4 or 8 bytes past a multiple of 12: check42 logs 0.7-0.8 a frame "a
  typed buffer view not made (its records take the null view)", "off its element's alignment", so
  the card read zeros there. Core 1 gives such views a copy of their own bytes
  (`shadow::exact`). Now each such SRV gets a slot of one CPU-visible ring (16 MiB, made once, never
  let go), on a multiple of its element; its bytes are copied from title memory when it is made and
  again at every pass for the 512 made last. Not covered: unordered access views off their element
  (still null), views over 64 KiB, bytes the card writes there, a slot the ring comes round to while
  a pool slot still shows its old view. Line "core 2 typed views" (given their own bytes and left
  null a frame, KB copied, failed copies, kept). (test typed_views_off_their_element_read_the_titles_bytes)
- **Ruled out in code**: DirectStorage's writes reach the arena (`xmem::core2_written` reads them
  from the section's kept view, which fails only if a commit fails); pool pages given in flight
  (`gr_given_in_flight` 0 in p1off); 4 GiB straddles (buddy-aligned pool blocks; the 5 straddling
  views were sizeless structure records, bounded since C2WARN, [descriptors.md](descriptors.md)). The page check's "geometry bound fresh" pages that differ (p1off)
  are pages of the GPU-only window whose title side is mostly zeros where the card has data: a
  resource the card filled reads so too, so they name no cause.
- **The floor** (C2FG3, on in main) changes no value a draw reads: a NULL tile of a reserved
  buffer reads 0 (tiled resources tier 2 and up), as the floor's zeroed page does. The user saw the
  wall in p1fixa and p1fixb (floor on); their views line still has 0.6-0.9 typed views a frame not
  made (measured, p1fixa 257-263 s), which fits.
- **The wedges stay with the typed views on** (rb8a/rb8b, 366fb8a, measured): Key Lento shot of
  rb8a and beach shot of rb8b; the dark area flickers per sample (rb8a 180-225 s: 6.6, 22.3, 9.9,
  9.7, 10.8, 7.9 % in different boxes, window medians 0.6-3.4 %), and the pixel watches armed
  after an alarm find no dark point: a wedge lasts a frame or a few. So the twins are not its
  cause, and a census one frame in five seconds rarely meets it.
- **Bursts and inputs** (C2PIC 2, `cardcensus.rs`): a meters' sample with a dark area of 5 % or
  more starts a burst of 8 censuses back to back (one every ~9 presents), at most one burst in
  10 s; lines tell "in a burst after the meters' dark area". Each censused graphics call keeps the
  title's root arguments (core 2's recorder); a call far wider than before is told with them, line
  "card census: what the far wider call read": title pipeline, each root argument, and for each
  root view and table the title's 4 KiB against the arena's copy (dwords that DIFFER and the
  first, or "the same", or no card page). Read 8 presents after the frame: a ring the title has
  rewritten since differs without being the cause. (tests
  a_far_wider_calls_inputs_tell_title_against_card, a_burst_gives_its_censuses_then_stops)
  - Confirmed when a burst's far wider call names the program; then its inputs say whether the
    card read other bytes than the title wrote (a sync fault) or the same (the shader's math).

## The black road patch

- Where it shows (shots `bench-*-key-lento-route.png`, measured): check2, 4, 17, 19, 25, 35 a
  small dark quad on the far road just past the intersection, left of the centre line; check36 a
  wedge from that place to the screen's lower right over road, grass and sand. Always the same
  place in the world: an object or region there, not a random draw. check27 turn 1 (leaving out
  `ProjDecalResolve`) showed it too; with the base rate (about 1 run in 3) one turn proves nothing.
- What the pixels say (check36, 3440x1440 shot): inside, sRGB about (19-22, 17-18, 16-19), at most
  25, on road and sand alike but a little warmer on sand, as outside (about 1.15-1.18). So the
  surfaces are drawn with their own albedo and almost no light reaches them: not a sun shadow
  (tree shadows on the same road are about (119, 111, 103): the indirect light stays). The orange
  line and a road stud draw over it.
- The projected decals are not what differs (check30-36, `xw_*`): in every run the resolves have
  work only in the route's first window, then none (check36 at its shot, 135.5 s: 63 executions,
  64 no work), with or without the patch.
- Nor the rt check's absurd top-level bounds: every Key Lento route window of check30-36 has 3-6,
  most of them the builders' FLT_MAX fill scaled by a power of two (0x787fffff, 0x78ffffff,
  0x7a7fffff, 0xf7ffffff). The stray triangles kept a pass differ by run (check35 33,672, check36
  2,286) without following the patch. But kept triangles past 2^20 exist: check35 frame 5320, a
  4-leaf level 0xd78e71a00 with a vertex at (5.4e26, 3.4e7, 1.4e10), reached through a box holding
  it; check34 a level at z = -2.9e26. On the RT cores such a triangle spans the world.
- Leads (inferred): a raster triangle stretched over the road (as check40's wedge, "Stretched draws
  over the picture"; the card census names its call), or an occluder above it, a triangle the RT
  cores take that the console's walk never meets. `VICTORY_CORE2_RT_FAR=1`
  (`core2/rtcheck.rs`, every build) names it: a sampled top level whose bounds are absurd is read
  whole; each unmasked instance's bottom level whose box reaches past 2^20 is counted as holding a
  coordinate under 2^100 (one the RT cores take) or only at or past it (the fill, left inactive);
  the former's leaves are read for their triangles past 2^20. Line "core 2 rt check: far levels"
  (5 s, runlog `rf_*`, adds up) and the window's three such instances nearest the top level's
  origin, with their place and first far triangle in the top level's frame. (tests
  a_top_level_with_absurd_bounds_is_read_whole_for_its_far_levels,
  far_boxes_are_told_by_what_the_rt_cores_take)
  - Confirmed only if, in a run whose shot shows the patch, a told instance near the shot's second
    has its near vertices within tens of metres of the camera and the far triangle above the patch;
    and runs without it have none there. The title renders camera-relative and the top levels'
    bounds centre near 0 (±3,000), so the origin is taken as the camera's (unverified).
- **rb6 (C2PIC).** Measured: dark area max 16.13 % at 187 s, 9.24 % at 194 s; in the shot a smooth
  gradient at about 24/255 with specular, no texture; no sampled record names a let-go slot. Inferred:
  a cleared or black G-buffer. The trace names it ([picture-meters.md](picture-meters.md) "The trace").
- A thin orange line across the road shows in every run: a separate fault (below).
- How the projected decals run (dumpbin of the title's containers):
  - `CS_ProjDecalClassify_29b8afa1` (co:0e90505e) is one direct dispatch, one wave64 per 8x8 tile.
    - A lane's pixel counts if its visibility buffer `.y` (table 0x20) is not 0, the decal word
      it selects (table 0x560) is not 0, that word's entry at table 0x3c0 is not -1, and its
      material class (table 0xd80) is under 64.
    - Lane 0 adds 1 to the counters at tables 0x60 and 0x80 (offset 0 for a uniform tile, 32 for a
      mixed one) and stores the packed tile in the list at 0x40 (uniform at the old count, mixed
      from the end).
  - `CS_ProjDecalReduceClassification_*` (b9688048 vectorized, 1f1fbd86 scalarized) and
    `CS_ProjDecalResolve_*` (c4183d3c vectorized, e4a9f58e scalarized; 64 threads) are single
    indirect dispatches. Core 2 runs them through its patch pass.
    - They read the tile list at total - 1 - group (a -1 entry exits); the resolve stores three
      GBuffer targets.
  - `CS_ResetClassification` (co:a13866a1) writes (0, 1, 1, 0) at 0-160, 32 apart: the counters
    are indirect dispatch records, the classification's atomic adds the resolve's group counts.
- `VICTORY_CORE2_XWATCH=<text>,...` (texts as the turns'; `core2/xwatch.rs`, every build) watches
  every indirect execution of the named pipelines. It is cheap enough to leave on: 32 bytes copied
  after each execution, read eight presents later.
  - On the card it records what ran: core 2's patch pass's words (pieces, the count read in title
    memory, the record's X; mesh records: the records counted). For draws and dispatch arrays it
    records the title's first record and count.
  - Its classes: not run (`xw_not_run`); no work (`xw_no_work`: no piece, no record, a zero
    count or size); the record's X zero (`xw_x_zero`); the count zero.
  - It also gives title memory's first word as the CPU saw it at recording (`xw_title_zero`,
    `xw_differ`).
  - It gives the record's last write this frame by recording order: the same title list, another
    direct list, a compute list, an earlier frame, or none (`xw_w_*`). It also counts the page
    sync's puts over the record (`xw_cpu_put`).
  - It counts the named programs' direct dispatches and their groups (the classification's tiles).
  - Line "core 2 watched executions" (5 s, runlog `xw_*`): totals, then by program, then the first
    executions that ran nothing, did not run, or read another record than the CPU's.
  - (tests executions_tell_what_ran_and_who_wrote_the_record,
    watched_executions_read_what_the_card_ran)
- check30 (174 and 179 s): executions 615 and 470 a window, all ran, no work in 496 and 272;
  `xw_title_zero` = executions (the card writes the records), every record written in the same
  list, `xw_cpu_put` 0. The decals' counters and tile list are buffers written through buffer
  views; check31 counted no card twin anywhere (`twin_*` 0).

## Coloured blocks on the sea (rb6 beach climb)

- Measured: lime and pale-blue blocks on the waves in rb6's `bench-5-beach-climb.png`, none in rb5's;
  colour meter 0.14 % against 0.04 %. Inferred: a wrong texture, level or tint; the colour trace tells.

## The orange line across the Key Lento road

- Seen in every Key Lento route shot looked at, at the same place: check13, check24, check27 (all
  four turns), check31. It is not intermittent.
  - It lies about 0.51-0.53 of the height down, from the road's left edge (x about 0.40) to about
    0.60. Its colour is about (170, 140, 105), the poles' wood tone.
  - It is a straight band a few pixels high, shaded like the road, ending in the shadow on the
    right. It is drawn over the black patch (check27 turn 1), so it is not under the decals.
- Not drawn by the projected decals' resolve, `PS_Decal_Dynamic` or the terrain
  (`TransformTerrainNormalTint`): check27 left each out and the line stayed.
- The candidates that draw at this spot, from the census lines (check16, check18, check27):
  - `MSNC_VS_Cable` (me:38ad582f with `PS_Cable_Deferred`, about 153 calls a frame on the route)
    and its shadow programs;
  - the rope programs (`VS_RopeTransformD`, `MS_VS_Rope`);
  - `VS_Decal_79789b56` (ve:5d81780e, one indirect draw a frame);
  - `TiledWeathering` (about 60 programs, one indirect draw each);
  - `PuddleDetect` (mesh passes).
- Next is a turns run: one route pass a turn, each leaving out one text. The shot that loses the
  line names the program; then its inputs are measured.
