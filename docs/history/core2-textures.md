# History: core 2 textures, detilers and picture faults

Newest first. One entry per item. Grep before trying something.

## 2026-12-05 C2PIC 2: census bursts on the meters' dark area, the far wider call's inputs
- rb8a/rb8b (typed twins on) still show the dark wedges (rb8a Key Lento, rb8b beach). The dark
  area flickers per 1 s sample (rb8a up to 22.3 %, rb8b 39.3 %) and the watches armed after it
  find no dark point: a wedge lasts a frame or a few, and a census every 5 s missed it (no census
  ran in rb8). check39's other lines (no terrain page, no RT_FAR level at the beach) named nothing.
- Added: a dark area of 5 % or more starts 8 censuses back to back (at most one burst in 10 s),
  and a far wider call is told with its root arguments and, per root view and table, the title's
  4 KiB against the arena's copy. No fix: no data yet names the call on a wedge frame.

## 2026-12-05 C2WARN 6: a texture that cannot show a target ends the target's claim on the memory
- rb8a 194 s "is not like it": a 1024x1024 BC7 texture of 9 levels (1,441,792 bytes) at the
  address of a live 1920x1088 sRGB target (fg2 594 s: 512x512 R8G8B8A8 over the same kind).
- Title: `FUN_14260c730` places that target in a streaming allocation; `FUN_1408764b0` frees it
  while the texture object releases the resource only when its count reaches zero.
- Now `resource::may_show` tells such a texture apart: counted `c2_placed_over_target_reused`,
  the target leaves `TARGETS_AT` until the card writes it again (`c2_target_back_after_reuse`).
  The memory map's placement in the line was the view's own (same size), not the title's.

## 2026-12-05 C2PIC 1: colour meter, pixel watch trace and series (rb6's road and sea)
- rb6 gave no cause for its two biggest faults. The black road patch (key-lento route) is a smooth
  dark surface at about 24/255 with its specular, and the meters' box at 187 s was watched once
  (watch 37) and read bright. The lime and pale-blue blocks on the sea (beach climb) had no meter.
- Added the colour meter (`mt_colour_*`: chroma outliers on an even ring, HUD left out) and its
  alarm (0.12 %). A meters' watch now has 12 points in its box and 4 outside, and a trace naming
  the working textures that are zero, dark or written by another pass at the fault points. A
  series repeats the watch, up to six times, until the picture shows the fault.
- Also: the views read list each texture's first level and its copy's base. The card census made
  its objects and logged "on" in every run; it no longer does without the census. No picture fix:
  nothing in rb6's data names a pass or texture.
## 2026-12-05 C2WARN 5: a view of another texture ends a copied texture's record
- rb5's one HERO LEAD (86 s): a 512x512 one-level BC7 view (256 KiB) at the address of a
  256x256 nine-level BC7 texture of 90,112 bytes a copy wrote. The view runs 166 KiB past that
  texture's memory, so it cannot show it: another texture the title placed there before
  releasing the copied texture's resource object, which alone ended the record (`forget`).
- Now such a view (`texture::may_show_copied`: span, level sizes, layers, elements) is counted
  `c2_placed_over_written_reused` (INFO, `copied_live`) and ends the record; a view of the copied
  shape stays a lead. The title's streaming code that reuses the memory is not traced.

## 2026-12-05 C2METER 3: the pixel watch judges the picture; bench shots follow the game
- rb3 (pixel watch on): every point changed in ~200 working textures, "made dark/white" named
  their clears, 47 follow-ups narrowed them. Dark and white are now the shown picture's only
  (the host's presented texture); follow-ups only for its dark or white points.
- rb3 saved 0 bench shots: the shot job took another session's windowless `victory translate`
  for the game and stopped when it ended; it now follows a victory.exe started after it, with a
  window. Not the pixel watch's keys or files.
- Cost in rb3: 15.6 ms host a watched frame; frames 2 s from watches have the same p50.

## 2026-12-05 C2METER 2: pixel watch by pass with follow-ups; meters on by default
- Pixel watch by pass: points copied at each bind and recording close (one layout change a pass),
  none per call; a follow-up frame copies the changing pass's calls every n-th (~256 a frame), a
  third names one call. Card test, 14,000 draws (test build): by pass +4.3-5.6 ms recording, +0.0
  card; follow-up +17.4-18.1 / +2.2; every call (round 1, now `=all`) +522-541 / +128.
- Test: by pass names pass 1 ("one of calls 1-5"), its follow-up names call 3, the dark pipeline.
- Meters on by default (`VICTORY_METERS=0` off): 0.004 ms recording + 0.01 ms copy on the
  present's thread and 0.1 ms card a second; objects made on their own thread. No run yet.

## 2026-12-05 C2WARN round 2: the unlike-placed warning names its producers
- fg2 594 s warned "a placed texture lies where a texture the host writes does, and is not like
  it": 512x512 R8G8B8A8, 8 levels, over a 1920x1088 sRGB target still alive (`TARGETS_AT`).
- Not proven from the title's code: the line carried no title address, so the placing code could
  not be traced (the review refused dropping it on D3D12's rules). The warning stays and now
  says both title addresses, both resources' flags, the memory map's region there, the title's
  frames that made the target and those at the view. Counted `c2_placed_fill_over_target`.

## 2026-12-05 C2WARN: HERO LEAD only for views no alias copy serves
- rb1a: 34 HERO LEAD lines a run (9-21 s), all R9G9B9E5 (67) views over R32_UINT (42) textures of
  the same shape. The aliases info lines name the same pairs as copied at the title's barriers.
- The warning was core 1's check at creation, and it ignored the alias copies. Now
  `resource::serves_alias` counts these views as served (`c2_placed_over_written_served`). Only
  unserved views warn (`_unserved`). Expected: HERO LEAD 0, served about 34. Unconfirmed in a run.
- fg2's 594 s "is not like it" (512x512 f28 with 8 levels over a 1920x1088 f29 target) is not
  explained (transient memory reuse inferred). The warning stays.

## 2026-12-05 C2METER 1: picture meters, pixel watch, FLIP A/B (tools, no run yet)
- `VICTORY_METERS=1`: picture meters every second on a 344-wide copy made on the card (0.10 ms of
  card a sample in the card test). Each 5 s window gives dark and white shares and areas with
  boxes, luma percentiles, contrast, detail by ninth, streaks and NaN/Inf (runlog `mt_*`).
- `VICTORY_PIXEL_WATCH=1` (core 2): names the call, pipeline and target that changed a point. Card
  tests: draw 3 of 5 named, and a dispatch into a UAV texture named. A frame of 14,000 calls costs
  +481 ms recording and +128 ms card (test build), over the 30 ms aimed at: per-pass first is
  next.
- `probes\flip-ab.py`: p1fixa against p1fixb (the same build) gives FLIP means of 0.04-0.52 between
  as-planned shots. Shots timed to ~1 s compare camera places as much as pictures.

## 2026-12-05 C2DETAIL 1: missing fine detail; card-kind textures follow their memory (unverified)
- Read from logs (measured): p1off/fg2/check42 render 2580x1080; terrain page requests appear
  only at the beach (40-53 a read for ~25 s, drawn ~ given a slot), then 0; static samplers and
  title samplers set no minimum level or bias that limits detail.
- Built: `c2_card_kind_changed` (every build) counts changes to the memory of target/UA
  textures before the card wrote them, naming kinds and source; `VICTORY_CORE2_CARD_KIND_FOLLOW=1`
  (off) detiles such colour textures from the arena until the card writes them. A UAV view made
  no longer counts as a card write for followed textures; a call writing through one does.
- Not a cause yet: needs a run with the counter. Card test in core2::textures::tests.

## 2026-12-05 C2GEO round 23: typed views off their element get their own bytes (fix candidate)
- check42 (measured): 0.7-0.8 typed views a frame not made, "off its element's alignment":
  624-byte `R32G32B32_FLOAT` views (52 float3) at ring positions 4 or 8 bytes past a multiple of 12;
  their records named the null view, so the card read zeros. Core 1 copies such views' bytes
  (`shadow::exact`); core 2 had parked it since core2v5d. The leaf mesh adc5c689 reads its stream
  with records 0xffffffff, its matrices and instance words through ordinary records (code).
- Built: `core2/twins.rs` (`VICTORY_CORE2_TYPED_TWINS`, on): such SRVs get a slot of a CPU-visible
  ring, copied from title memory when made and at every pass. Line "core 2 typed views".
- Ruled out in code: DirectStorage's writes reach the arena (`core2_written` with the kept window).
- Cause not confirmed: needs the beach and Key Lento shots clean with it on (test
  typed_views_off_their_element_read_the_titles_bytes).

## 2026-12-05 C2TEX round 33: the texture-set ticket path read end to end; no fault in it (no fix)
- Code: a set's tier is FUN_144f4fbd0's nearest geometry box (type 12 batches: the instance nearest
  the camera, no culls). Its ticket goes into the set map `[0x147129088]` and is released when its
  age (frame ms) reaches the record's +0x74. Nothing in it reads card output or our viewport.
- fg2 (measured): "-> none" moves are FUN_1451abf10's stack copies after the map copy, not lost
  users. Set requests reach the picked entries: targets 2-3 show levels 0-1. "d 0.0" is a batch box.
- Open: target-0 picked leaves (~half of fg2's samples) have only tier-0 users. Built: per picked
  entry, set tickets against users (NONE: no set names it), and the leaf sets' own distances.

## 2026-12-05 C2TEX round 32: the leaf requests are archetype tickets; the leaf entities' routes measured
- tree2: the hook took (0xc30 x1.778), but the picked leaves still get only tier-0 users. Their
  3 requests are archetype tickets (FUN_14528f2e0, tier 0), re-made and released. Their copies via
  FUN_14054bd00 are reads. No entity-map or texture-set user reaches them ("asks" 0).
- From the code, only an entity vote of 1-3 or a texture set naming the asset raises them. A
  set FUN_14005bce0 rejects once is dead for good (0xff).
- The code does not say which input fails in our runs, so no fix yet. The votes line now tells,
  for the leaf entities, the route of each gathered call and its sets' outcome.

## 2026-12-05 C2WATER round 6: waterx2 names the gates' texture; the volumetrics read a never-written R8
- waterx2 (measured, 51 s views lines): PS_ResolveWaterSurface 0xa0 = CS_Transmission 0xe0 = one
  2580x1080 R32 depth (0x133a4d0000, view R32_FLOAT); ages: card-written this frame, not the fault.
- CS_Transmission (dumpbin): a bilateral upsample of CS_TransmissionVolumetrics_Tiled's 1290x540
  output (0x60, weight = its alpha) and history (0xa0); 0 where that pass left 0.
- ages, every window of the world: the volumetrics (5dc3b259, 6f225b64) read a 2580x1080 R8 the card
  never writes; its 272 reads are all the run's "never" reads. Who should write it is not known.
- Built: views told 128 a pipeline (the run's 384 was spent at the beach); `READS_OF` in every
  build; ages tell a never-written input's title memory and the textures from its first byte.

## 2026-12-05 C2WATER round 5: the seabed's path through the water passes (code, no fix yet)
- Optical depth (a929109552ce1e84): one 0/1 byte a 16x16 tile, 1 = the water there is opaque.
  core2lake4's zeros mean "see through"; it cannot make the water opaque. Ruled out.
- 947b28df is CS_CopyTile2D (streaming tile copies), not an ocean pass. Ruled out.
- PS_ResolveWaterSurface (87e1b24c) shades only where its table 0xa0 texel is 0 (others killed).
  CS_Transmission (cad2edef) stores 0 where its 0xe0 texel is 0, else the seabed seen through.
- core2lake4 (frame 4400): the surface resolve left f28 unchanged on both strips, and the
  transmission is 0 on most of them. Which textures 0xa0 and 0xe0 are is not in any log yet.
- (Removed from the topic for room: core2s ruled out unaliased views, redetiles, the page check.)

## 2026-12-05 C2TEX round 31: the streamer's screen terms at the console's 1440 rows (fix, on)
- tree1's leaf asks follow the title's own thresholds exactly (t0 = f x 0xc30, "same"). Their
  only input that depends on us is the viewer's 0xc30 (and the entity votes' 0xc2c), and it
  scales with the render rows squared: 1.3410e6 = (540 / tan 25 deg)^2 at 2580x1080. The
  console's render size is 2560x1440, so its thresholds are 1.78x ours. K 1.0, the pool's room,
  s 1.0, scale 1.0 and the bias factor (1: 0xc30 = 0xc28) are ruled out.
- Fix: `VICTORY_STREAM_ROWS` (default 1440) hooks FUN_140770b10 and recomputes 0xc2c and 0xc30
  from FUN_140770d80 at 1440 rows. Predicted from tree1's 56 shown leaf asks (inferred): tier 0
  goes from 31 to 19, and under 20 m from 12 to 3.

## 2026-12-05 C2WATER round 3: the water's tile records; ages and water tiles measure in release
- water1: ALIAS_AT_READ moved 43-87 stale reads per 5 s, no shot changed; TLAS words all same frame.
- Its ages line saw 0 reads: release host pipeline names hold stages and hashes only, and
  `program_names` was diagnostics-only. Now matched against both, in every build.
- check31's water tiles line counted no resolve record ("indirect 0" of 24 resolves): the hook read
  the bound name before the execution's bind. Now after it.
- check42's table c2-3171 (beach travel): water drawn 626 px; the tiled resolve, TemporalResolve2,
  RayPrePass ran nothing. gate4c1c (5384 px, one tile) and 12-02 core 2 ran them.
- waterx1 (measured): at the Key Lento circle every resolve ran with work (table c2-5242: 1.5M, 2.1M
  px); the card's record (1134, 1, 0, 0); title zero / differ are title memory's untouched copy. The
  tile path is not the fault; ages show only once-written lookup tables 8+ frames old.

## 2026-12-05 C2TEX round 30: no texture-level gap in the census; the shots differ elsewhere (no fix)
- check42 levels census at t=159: of 34,087 copies, those a slot shows finer than the copy and
  no refit takes ("to_grow") 5, held back 63, as mapped 74; the mapping cuts 4,299 (412 MB):
  pages the card's mapping does not show, zeros on the console too. check41's card line: arena
  pool 12,288 MB, host textures 7,085 (title-filled 3,422, host-written 3,632), free room in
  texture blocks 2,980, at 88% of the budget; the let-go takes only textures no slot shows and
  no record copy used for 60 frames.
- gate4c1c against check41 shots: Key Lento's shallow water shows no seabed in core 2, the
  beach's wet-sand band is foam-white, and two of four spots hold 3-4x less energy above half the
  output's Nyquist (image-wide: umbrellas and treetops too), not a texture-level pattern.

## 2026-12-05 C2TEX round 29: texture detail, core 1 against core 2 (measurement)
- gate4c1c (core 1) and check41 (core 2), growth lines at t=158: core 1 holds 95,345 filled
  copies (9,632 MB), none let go, 15,532 replaced by copies with more levels so far; core 2 holds
  34,914 (3,859 MB) after 31,519 let go (4,116 MB), 4,698 cut by the mapping. Neither run has
  streamer lines: whether the title's targets match is not measured.
- Built: the streamer and votes lines under core 1 too (each present samples; image base from
  the runner), named by core; line "title streamer: shown": the title's first level and target
  per entry against our copy of its texture (none, no copy now, from the title's level, coarser,
  by the mapping). No fix: no run names the cause yet.

## 2026-12-05 C2WATER: water at the bench circles, texture and TLAS ages (measurement)
- The user: shadows on the water trail their objects. Shots (core 1 gate4c1c vs core 2 check41):
  core 2 shows no seabed through the water and dark blobs beside the islands.
- Measured (gate2): the title's TLAS is camera-relative. No log named a stale or empty input.
- Built: `VICTORY_CORE2_AGES` (ages of the inputs of named programs, card textures detiled again,
  inputs holding only title bytes, TLAS ages, stale alias reads) and the fix candidate
  `VICTORY_CORE2_ALIAS_AT_READ=1`. Card test `texture_ages_and_stale_alias_reads_follow_the_cards_writes`.
- Cause not confirmed: needs a circles run with the ages line (core2-textures.md "Unconfirmed").

## 2026-12-05 C2GEO round 22: stretched draws over the picture; the card census weighs calls
- check40's Key Lento circle: a shaded dark surface over two thirds of the view, sky included, one
  straight edge: a raster triangle, not missing light. check39's beach circle: a navy quad, a grey
  parallelogram and triangles fanning to points where other runs show small mats.
- Not named by check39's lines: terrain virtual texture idle in the circle, RT_FAR none there.
  CABLES (cable streams only) and STRETCH (header or matrix only) cannot cover every program.
- Built: the card census weighs each colour call's pixel invocations against its target, tells
  the widest and those far wider than before, and censuses each bench segment's middle (the shot).
  Unconfirmed until a run shows a wedge with `VICTORY_CARD_CENSUS=1`.

## 2026-12-05 C2TEX round 28: the texture set's tier with its thresholds (measurement)
- check39 (0f5b359): near askers (type 12 batches, lod type 6) ask tier 0-1 at d 0-3 m with
  +0x38 printed "0.000" ({:.3}: a small positive f cannot be told from 0).
- Title code: "d" is our entity-box distance (0 inside a batch's box), not the tier function's.
  The tier is FUN_144f4fbd0's geometry-box distance against thresholds made from f = x / (n / 4)
  (drawable density, texture texel count) x s^2 x viewer +0xc30 x K, floor MIN; +0xc30 is the
  viewer's (H / 2 x cot(fov / 2))^2: 1.34e6 in check39 = H 1080 at fov 50 (render targets 2560x1440).
- Built: FUN_144f4fbd0 hooked; each ask with its call's distance, thresholds and tier, f to four
  digits and t0 again from f. No fix: no value from our side proven. Unconfirmed until a run.

## 2026-12-05 C2TEX round 27: every score move and texture-set ask for the leaf textures (measurement)
- check37 (d8f4484): the setter hook saw moves into the leaf requests at 133-153 s only (6-8 a
  window, mostly 0->0 and 0->1, from FUN_1451abf10 and FUN_1405e6010); driving throttle off.
- Title code: scores move only in FUN_144e3afd0 (set, copy, made, release); the leaf textures'
  users are texture-set votes (FUN_1421f9b10 -> FUN_144f4fbd0). Round 26's tree walk read the
  right child as a sibling and one asset per node of four: requests and leaf nodes were missed.
- Built: the walk fixed; hooks on FUN_144e3afd0 (moves by kind, holder, caller) and
  FUN_1421f9b10 (asks for leaf assets: entity, distance, tier). Unconfirmed until a run.

## 2026-12-05 C2TEX round 26: who votes into the leaf entries (measurement)
- check35 (fda8f99): the leaf textures join their entries (record 156, cap 3); target = current =
  their votes, tier 0 ([12,0,0,0]); view and our copy follow. The near calls vote 3 elsewhere.
- Title code: entry counters count requests; users hold tickets into requests whose asset trees
  reach entries; a request's tier is its users' highest, capped by its +0xe.
- Built: the join line names the requests reaching the leaf entries (users by tier, cap, root);
  `VICTORY_CORE2_VOTES` hooks the ticket setter and tells the votes into them by caller. Unconfirmed.

## 2026-12-05 C2GEO round 21: the black road patch is not the decals; far levels read (measurement)
- check36 (4b5aa99): at its shot (135.5 s) the projected decal resolves have no work, as in every
  XWATCH run with or without the patch (check30-36): the decals are not what differs.
- Shots of check2-37: the patch sits at one world place (check2, 4, 17, 19, 25, 35; check36's
  wedge starts there). Inside, albedo-scaled near-black on road and sand: no sun and no sky light.
- Kept RT triangles past 2^20 seen (check35 level 0xd78e71a00, x 5.4e26). Built:
  `VICTORY_CORE2_RT_FAR=1` names the far levels of top levels with absurd bounds and the nearest
  instances. Unconfirmed until a run with the patch.

## 2026-12-05 C2TEX round 25: the leaf texture joined with its streamer entry (measurement)
- check34 (74428a5): 20821 entries judged, every target the title's rule; voted above target all
  held by their records (caps 0-2); 6539386a shown from 2-3; its finer span holds another
  texture in 232-242 of 256 picks, our copy never coarser than the view.
- Title code: slot -> object +0x28 -> texture +8 -> resource +0x20 / address +0x18; the view's
  first level is `tiers + 1 - minus - loaded` (FUN_140121c70, FUN_144ecc510).
- Built: line "core 2 title streamer: picked leaf textures and their entries". Unconfirmed until a run.

## 2026-12-05 C2TEX round 24: why voted entries keep a lower target (measurement)
- check33 (20f0802): near entities vote tier 3 (parts agree); 754-828 entries voted above target,
  rising 0-6; 6539386a shown from level 2-3 in every pick.
- Title code: target = FUN_144de7e10(votes, the asset record's tier cap); no limit or completion
  gates it. "In flight" `[0x149c3e118]` counts asset slots, not requests.
- Built: line "core 2 title streamer: voted above target" (entries judged against the rule, by
  cap, record tiers; 10 examples with record, slot, texture). Unconfirmed until a run.

## 2026-12-05 C2TEX round 23: each entity's vote with its parts (measurement)
- check31 (367cc5b): settings [1, 0.25, 0.5, 1, 1, 1], adaptive off, 4 viewers at the player:
  the global inputs are console-like.
- Title code: groups 0-6 only are set (FUN_1422434a0); `lod` is the archetype's texel figure x 16
  x the viewer's 0xc30, which scales with the viewport (FUN_140770b10: 0xc2c 0.270 against
  3840x2160), else its radius squared.
- Built: `VICTORY_CORE2_VOTES=1` hooks FUN_144fd0520; line "core 2 title votes" (counts by tier,
  band, near by group; the nearest and nearest tier-0 entities with every part). Unconfirmed until a run.

## 2026-12-05 C2TEX round 22: what a vote is made from (measurement)
- check30 (2d3bb11): pool 1.7-2.5 of 6.2 GB, full 0, driving 0; 21,374 entries, targets mostly
  tier 0, highest votes [13932, 350, 351, 1080, 5661]. Pool and drive cap ruled out.
- Title code: a vote is `[3,2,1,0][i]` by `viewer scale x distance^2` against three thresholds
  `d_i^2 x max(s^2 x lod x K, MIN)` (FUN_144fd0520, FUN_144fd0680, FUN_144f50520); config
  distances and scales, an adaptive K (FUN_145497190, off by default), the viewer's 0x34 squared.
- Built: line "core 2 title streamer: the vote's inputs" (`VICTORY_CORE2_STREAMER=1`). Unconfirmed until a run.

## 2026-12-05 C2GEO round 20: card twins off by default; the masks reset in place
- check31: `wt_by_texture` 90 = `wt_by_texture_own` 90, `wt_landed` 0, card twins moved 0 and left
  0 of every kind. The title zeroes each mask through its own texture: the reset reaches what the
  resolve reads. Round 19's premise (a reset through another texture) was wrong.
- `VICTORY_CORE2_CARD_TWINS` is now off unless `1` or `all`. The mosaic's cause is open again.
## 2026-12-05 C2GEO round 19: card twins (fix for the water masks' reset, unconfirmed)
- check30: every write to a mask's memory besides the ORs is a texture view write, before the ORs, by
  `CS_Tiling_Clear` (co:3932709b) or `CS_TransmissionVolumetrics_ClearTiles` (co:bf111839): zeros.
- `VICTORY_CORE2_CARD_TWINS` (default on, up to 1 MiB; `all`, `0`): when the card writes a texture,
  each other title texture alike from the same first byte whose texels are the card's takes them, at
  the next barrier or the list's end (`core2/aliases.rs`).
- Water tiles now tell own against another texture (`wt_by_texture_own`) and twin moves into a mask
  (`wt_landed`). Unconfirmed until a run.
## 2026-12-05 C2GEO round 18: texture views over the water masks' memory (measurement)
- check27: no write of any round-17 kind reaches a mask's memory (`wt_mem_writes` 0;
  `wt_mem_none` = `wt_host_alone` = `wt_reads`).
- `VICTORY_CORE2_WATER_TILES` now also counts writes through texture views (unordered access,
  render target, depth) by every other program's call to a title texture over a mask's memory
  (`wt_by_texture`). It also counts clears of such textures' views (`wt_by_texture_clear`),
  ordered against the ORs. Unconfirmed until a run.

## 2026-12-05 C2TEX round 21: the title picks texture tiers on the CPU (measurement)
- check28: the sticks are level 3 (bones clean, 97 % of level-3 alpha blocks under 1/16). Title
  code: users vote tiers 0-3 per request, an asset takes the highest (capped by its top tier),
  views start `top - tier` levels down; rises go as far as the 6.1 GB pool's free bytes, capped
  at 28 m/s in a vehicle. No GPU-written buffer feeds it (one ring consumer, one subsystem).
- Earlier: LAND_SHADER 2 (c2tex1) cost 112-144 ms a frame; read-back rings land, STALE 0 (check28).
- Built `VICTORY_CORE2_STREAMER=1`: line "core 2 title streamer" (pool, full presents, drive cap,
  entries by target and current tier, votes, lists). Unconfirmed until a run.

## 2026-12-05 C2GEO round 17: other writes to the water masks' memory (measurement)
- check25: every resolve's mask was written this frame in the same list, and no clear of any mask was
  recorded. No program resets a mask through a texture.
- The tiling zeroes its buffer view at 0xc0, and `CS_ResetTilesMask` / `CS_ResetClassification`
  zero memory through buffer views. A card-written mask keeps its texels in its host texture:
  `shader_wrote` skips it, so such a reset would land only in the arena.
- `VICTORY_CORE2_WATER_TILES` now counts writes to a mask's memory by how, each read by that write's
  order (`wt_mem_before`, `wt_host_alone`), and names the writer. Unconfirmed until a run.

## 2026-12-05 C2TEX round 20: Key Lento's sticks are the skinned leaves (measurement)
- check26 turns: the sticks go with 6539386a (mesh 89a62261) left out. Its picks: N.V test 55-65 %,
  none 35-45 %; shown level 0-1 ~40 %, 2-3 ~60 %; fade switch 0, volumes empty. Levels flat over the
  six passes (`c2_lv_as_slots` 6.2-6.9 k, `_map_finer` 3.9-4.8 k, `_to_shrink` 10.1-11.3 k).
- dumpbin: 89a62261 is adc5c689 plus 4-bone skinning; only extra op `v_cmpx_lg_f32` (ours olt|ogt);
  8_8_8_8_UINT decodes right. Thresholds picked (0.25-0.5) cannot reach 1 through N.V.
- Built: picks class 89a62261's bones (title, card, writer, sync) and its fade bytes (entry 0x120);
  `VICTORY_CORE2_PICKS_READS` aims the read-backs at one variant. Unconfirmed until a run.

## 2026-12-05 C2TEX round 18: the alpha texture as the card holds it (measurement)
- check23: matrices, lists and mesh inputs clean ("missed" puts 0-5 of 256); title memory has
  transparent blocks at the shown level of every pick. The texels the draw samples were unchecked.
- +0 is BC7_UNORM_SRGB (f99), host format the same, the title's component mapping passed through.
  `xg suggest` gives 4 KB_S for layout 0, as we do; `xg layout`/`texel` of the 1024x1024 9-level
  texture match our layout (test leaf_card_bc7_layout_matches_xg); the card's detiler matches it.
- Picks now read the host texture's shown level back just before the draw (4 a window) and compare
  it with title memory block by block, alpha floors on both sides. Unconfirmed until a run.

## 2026-12-05 C2GEO round 16: the water-edge mosaic's tile masks (measurement)
- check22: the mosaic looks like turn 34 (the tiled resolve ve:dea09b0b left out). dumpbin: the
  resolve draws every 128-pixel tile of a grid and hides those whose bit is clear in a mask the
  tiling (co:5e7cd6d3) and the classification (co:0e366d15) OR from LDS flags; no tile list.
- Ruled out by a card test: our wave-32 form of the tiling losing groups whose water only lanes
  32-63 see (768 of 768 counted, masks exact).
- Built: `VICTORY_CORE2_WATER_TILES` (benchmark.md "The water-edge mosaic"). Unconfirmed until a run.

## 2026-12-05 C2TEX round 17: the matrices the card holds otherwise (measurement)
- check20: every differing 0xe0 list is written by the title's culling passes (CS_Prop_BatchCull
  17af15c4, 54bcc847): card right, title memory stale. Card fade bytes mostly 255. Not the cause.
- One 480-byte 0x140 (adc5c689's matrices' size) at 0x1880fab0: a matrix in title memory, other
  words on the card; 17af15c4's unordered view meets it. That view is the title's own description
  (`views::buffer_window`); the pass writes at offsets its constants give (dumpbin: atomics then
  `offen` stores into t[0x1720]), so a view meeting it does not say the pass wrote there.
- Picks now ask the page sync about a dword the card lacks under non-zero title words (ring
  region, path, snapshot: missed, as last put, none) and tell the writer's view range and the mesh.

## 2026-12-05 C2TEX round 16: who writes the leaf mesh's instance lists (measurement)
- check18: t9 entry 0xe0 of adc5c689's draws is either one 32 KiB identity list (0xffff0000 | i,
  card same) or a small per-draw list at 0x354... (1-4 dwords): title memory zero, the card's copy
  other. Title zero words would be instance 0 with fade 0 for every instance.
- Round 15's fade/hide classes read title memory and counted d9b6b034/89a62261 picks too, whose
  tables are laid out otherwise (their 0xe0 is a constant buffer or the hide bits).
- Picks now class adc5c689 only, from title and card, and name a differing entry's writer: the
  newest pipeline of ours whose unordered buffer view meets it, or none. Unconfirmed until a run.

## 2026-12-05 C2TEX round 15: the leaf mesh program's exports (measurement)
- check17: nothing on the clip's input side separates downtown from Key Lento (switch follows camera
  height, volume lists empty, s0 1, clip copies the same; UVs 16_16 snorm in 238-256 of 256).
- dumpbin of adc5c689 against our DXIL, export by export: UV (header dword 3, snorm clamped, x scale,
  zw 1), COLOR3 (instance word byte 2 / 255), TEXCOORD5 (low 16 bits | byte), the hide test (bit
  `word & 31` of t9 0x100's dword `(word & 0xffff) >> 5`: position (0, 0, 0, 1)) all match. Wind and
  d9b6b034/89a62261 not compared. No fix.
- Picks read the mesh's table (its user SGPR 9) entries 0x40-0x140 against the card's copy, the
  fade bytes and hide bits. Unconfirmed until a run.

## 2026-12-05 C2TEX round 14: the fade's inputs (measurement)
- check15's "fade switch" differs downtown/Key Lento, but picks read table 9 entry 0; 64ea0f34 loads
  the switch from entry 0x20 (`s_load_dwordx4 s[4:7], s[6:7], 0x20`, s6 = user SGPR 9). Not the input.
- The fade (dumpbin): switch ? s0(1-v13) : 1-s0(1-v13); s0 = t8[0x640][0x260]; v13 = v19 x attr1.w
  (x distance fade); attr1.w = byte 2 of the instance word (mesh adc5c689, table entry 0xe0) / 255;
  v19 = 1 - weighted share of set cells of a fade volume's 3x3x3 grid (t8 0x120/0x320/0x8e0/0xb20).
  Fade lies in [0, 1]; our DXIL's volume loops, ranges, bit test and sums match. No fix.
- Picks read the switch at entry 0x20 and class the fade volumes (off, flagged, empty, some) and the
  distance fade. Unconfirmed until a run.

## 2026-12-05 C2TEX round 13: the zero "alpha scale" is the alpha test's reference (measurement)
- check12: the cards are `PropFoliageDeferred` small-build draws; 64ea0f34's picks read b4 0x9c = 0 in
  79-126 of 137-156 (title memory, card's copy the same). dumpbin of 64ea0f34: 0x9c is the alpha test's
  reference; with 0x9c and 0xa0 both 0 the program skips that test by design. The dither's scale is
  b4 0x8c (1.0 there). Round 9 read the wrong dword.
- Our DXIL of 64ea0f34 does the same two kills (same branches, operand order, legacy multiplies,
  noise in [0, 1), NaN keeps in both). No difference in the translation at threshold 0; no fix.
- Picks now class the alpha test, the dither scale (0x8c), the fade switch, copies past the view's
  first level, and the shown level's blocks on the card's arena against title memory. Unconfirmed.

## 2026-12-05 C2GEO round 11: the beach water-edge mosaic (measurement)
- check13 shot 8 (beach route): white and dark rectangles in rows in the shallow water's reflection
  under the groyne. No census of water programs in any run yet (check10's census was the plant words).
- Code: our layout-0 pick matches `XGSuggestSwizzleMode` (gdk `xg`) except 2D textures with the
  unordered access flag alone (ours SW_4KB_S, Microsoft's SW_4KB_R_X / SW_64KB_R_X). The water's tiled
  resolve draws 128-pixel tiles from a bit mask (dumpbin), larger than the rectangles.
- Built: `VICTORY_CORE2_VIEWS_OF` (what named programs read, line "core 2 views of named programs",
  runlog `vo_*`). The cause is unconfirmed until a turns run over the water's programs.

## 2026-12-05 C2TEX round 12: the tree cards by pixel variant (measurement)
- check10: only the two foliage programs draw, in five pixel variants, every one at Key Lento too (route,
  calls a frame downtown / Key Lento: 64ea0f34 83 / 223, d3bf7d8d 20 / 22, 19e772d8 5 / 15, 6539386a 26 /
  69, 488b335d 0.6 / 0.8). dumpbin: the same kill, textures, samplers, exports and DB_SHADER_CONTROL in
  all five; d3bf7d8d and 488b335d add a divergent loop (vector buffer loads, table 0x8e0). Book: the
  same host state for all (no alpha to coverage, no cull, depth GE, stencil).
- Built: turn texts by shader hash (`pi:<hash>`), every matching text a turn, a turn a segment
  (`VICTORY_CORE2_TURN_SECONDS=0`), and the picks' classes by pixel variant. Unconfirmed until a run.

## 2026-12-05 C2TEX round 11: which program draws the downtown tree cards (measurement)
- check8: the picked `PS_PropFoliageDeferred` GBuffer draws are clean, with transparent texels at a fine
  level, yet downtown's broadleaf trees are still opaque cards. check9: Key Lento's trees and the palms
  are right. Inferred: another program, or another state, draws the cards.
- Built `VICTORY_CORE2_CENSUS` (calls by program per benchmark segment, every build) and
  `VICTORY_CORE2_TURNS` (one text's calls left out a turn; per-turn line with its check; the panel
  and `Run-Bench -Shots` name the turn). docs/topics/benchmark.md "Program census and turns".
  Unconfirmed until a run.

## 2026-12-05 C2TEX round 10: leaf cards: the alpha texture's levels (measurement)
- check6: the clip's inputs and coordinates clean (coordinates vary 256 of 256). check6's picks at 58 s:
  title views start at the mip tail's first level (1024² from 3, 512² from 2, 256² from 1); 725 of 768
  picked textures past level 0 downtown. `xg layout`: levels lie smallest first, so the pages of
  "finer levels mapped" (round 8) may be the next texture's. Console views sample no finer than their
  first level (descriptor BASE_LEVEL); ours show the same (`from_base`). No fix from the code.
- Added the picks line "the alpha texture's levels" (level shown by class, side, view format, another
  texture in the finer span, shown blocks with alpha under 1/16) and told coarse picks. Tests pass.

## 2026-12-05 C2TEX round 9: leaf cards: no depth-only pass, the kill translates; coordinates next
- Pipeline book (cache-core2-sr): every foliage mesh program is paired with a pixel program
  (GBuffer, AlphaClip_Fire), depth GREATER_EQUAL with writes, 3 targets; check4 translated only
  those (container names). A depth prepass of the quads is ruled out by the book.
- `dxc -dumpbin` of our translation of 19e772d8, 64ea0f34, 6539386a (ignored test
  `a_title_pixel_program_translates_for_core2_to_a_file`): the console's dithered kill is a
  `discard`; an alpha-0 texel always goes. A full quad then needs alpha above 0 everywhere: one
  texel a card (coordinates) or a huge alpha scale. Added the picks line "the clip's inputs and
  texture coordinates" to tell which.

## 2026-12-04 C2TEX round 8: copies past level 0 follow the title's views; budgets ruled out
- The title's streamer reads no platform budget: XMemGetWorkingSetStatistics only in the tools
  check and crash handler, GlobalMemoryStatusEx only in the crash report (ghidra); we report
  Series X (ConsoleMode 0x64 → devtype 7, 13.5 GiB title memory; GDK: up to 13 GB).
- check3 picks: copies past level 0 are as_slots (the title's views start there); 37 of 50 picked
  textures had finer levels mapped. Not held back, not a waiting refit, not the card budget.
- Added: `c2_lv_as_slots_map_finer*` (census) and the 5 s line "dstorage: the last seconds' reads"
  (info, waits from submit to done) to tell a late read from the title's choice. No fix yet.

## 2026-12-04 C2TEX round 7: leaf textures clean; the draw constants, sampler and stream next
- check3 (9911024, picks on): 37 windows, 768 textures each: views made, card copies equal, title
  bytes not zero, copies 1 level down. Foliage card pipelines made: only MS_VS_PropFoliageDeferred
  + PS_..To_GBuffer_490a951c (by name scan of the log's hashes), so the downtown trees are those.
- ISA (dxc_xs): the To_GBuffer clip is by the +0 alpha (not the +4 red) against the draw constants
  b4 space 2 (table at SGPR 10); the mesh reads b4 too and loads coordinates raw or 16_16 snorm
  by its stream header. No cross-lane ops, LDS or wave64 masks in the mesh beyond `v_mbcnt`.
- Added to `VICTORY_CORE2_PICKS`: line "core 2 picks: draw constants, sampler, vertex stream".
  No fix until a run names the cause.

## 2026-12-04 C2TEX round 6: the leaf programs' bindless textures, measured
- check2 (d5d98d6): trees opaque dark quads (shots 2, 5); `gr_tex_refused_plain` 0, so not refused
  textures. The leaf programs (`PS_PropFoliageDeferred_AlphaClip_FireNC`, `..To_GBuffer`, dxc_xs
  ISA) take no table texture: the material buffer (table entry 0xac0) gives view heap indices at
  +0/+4/+8; the clip discards where 1 - red > a per-instance threshold fails, so a texture reading 0
  or a tiny level's average keeps the whole card. No run data names the textures they read.
- Added `VICTORY_CORE2_PICKS` (`core2/picks.rs`): the named programs' three picks per draw read at
  submission (records, card copies, levels, detiling, title bytes). No fix until a run names it.

## 2026-12-04 C2TEX round 5: refused textures, the 64 KiB XOR modes addressed
- c2tex2b/c2tex2c: `c2_tex_refused` 1721 by 36 s (1455 tracked), 1722 to the end while tracked
  textures rose to 30-45k: refusals are at load, not the streamed world. Logged ones: f53
  (`R16_TYPELESS`, depth `Z_X`) 768x768, 2048x2048, 1024x4096, 2048x8192; f19 planes; f28 1x1.
- `Z_X`, `S_X`, `D_X` (64 KiB, Series X) addressed: equations and slice XOR read from XG by
  index patterns (all 1024x1024 elements linear in them), XG hashes in the formats test; the card
  program takes the slice XOR as constants. New census: `c2_tex_refused_n`/`_plain`, line "core 2
  refused textures". Whether a refused texture is behind the leaves or ground: the census decides.
## 2026-12-04 C2TEX round 4: leaf cards, terrain pages, readable without VirtualQuery
- Leaves (opaque flat cards, c2tex2b downtown shot): no run. Not alpha-to-coverage: 0 of 93,794
  booked graphics states set it and the precompiled probe matched A2C on all 11,714 pipelines.
  No texture copies dropped in c2tex2b. Open: the leaf texture shown at a tiny level, or constant
  UVs; decided by a levels-census + strip run at the tree (core2-textures.md "Unconfirmed").
- Sand: the title's page path traced (FUN_140fc0330 → FUN_140fbeba0 → FUN_14328c090/cdc0);
  the line gains `rb_terrain_waiting`/`_drawn`. No core 2 drop found in the code.
- `rtcheck::readable` answers from `place` for noted arena memory (no system call).
## 2026-12-04 C2TEX round 3: the read-back landing's cost
- c2tex2b/c2tex2c: the landing took 50-85 ms a frame (frames twice pace2's). Thread samples of
  c2tex2c's finisher: busy 70.3 ms a frame, kernel 68.6; 44 % of samples in ZwQueryVirtualMemory
  (`rtcheck::readable` per slot over the title's 1-2 GiB pools), 52 % waiting.
- Fixed: readable = noted by `place` (no system call). Copies only of pages mapped on the card
  ("not backed on the card"). Card test: 32 slots of 20 KB land within 2 ms of the byte work.
- Added `rb_terrain_pages` (title's DAT_1487b09a8: pages given a slot per request pass) for the
  beach sand question. Other per-frame `rtcheck::readable` callers remain (rtcores, texwatch).

## 2026-12-04 C2RTFX round 3: the water edge while moving, who wrote what the water reads
- The water's programs in a frame (core2lake4 strips, frame 4400, in order): CullWaterPatches,
  RasterizeWater, ResolveWaterSurface, RayPrePass_Water_SSR, WaterTransmittanceOpticalDepth,
  Disocclusion, TemporalResolve2_Water (9a33a94e), ResolveDeferred_0/2 (2de553a0, 49adec10),
  Classification_Water. `dxc_xs -dumpbin` of the title's containers (`E:\VictoryRecord\containers`)
  gives ISA only (DXIL stripped): which input is depth or history is not named there.
- Ruled out in core2water4: screen targets detiled again from the arena (`c2_card_redetiled`
  named 256x256 BC kinds only). Added `VICTORY_CORE2_READS_OF` to name each read's last writer.

## 2026-12-04 C2TEX round 2: the title's read-back rings landed from card copies at the present
- c2tex1 (`VICTORY_CORE2_LAND_SHADER=2`): the downtown road got markings and tyre tracks, the beach
  sand stayed blocky; the generic landing of every shader write cost 112-144 ms a frame (frames
  96-155 ms against benchab5's 33-77). Unusable.
- Title: rings read by FUN_14524dab0 (gate: stamp 2-3 frames old), stamped by FUN_1453f1950; the
  terrain feedback's last dword is its page request count (FUN_140fbeb10).
- Built: `core2/readbufs.rs` + `victory-hle` hooks: only the slots the title reads, copied at the
  present into a READBACK ring, landed by memcpy (`VICTORY_CORE2_READ_BACKS`, on); line "core 2
  title read-backs" (`rb_*`). Compares only with `VICTORY_CORE2_READ_BACK_CHECK=1`. Card tests
  pass; not run in the game yet (core2-readback.md).
## 2026-12-04 C2TEX: blurry ground and blocky sand; shader output the CPU reads (measurement, fix off)
- benchshot1 (release c9a9cb3): downtown road a smooth beige blur (shot 4), beach sand in ~30 px
  blocks (16-17), a tree's leaves as dark cards. cm_over 0, VRAM 27 of 30 GB, title-filled copies 2.7 GB.
- Title: the terrain is a virtual texture (`terrain_virtual_texture`, `terrain_indirection_texture`)
  steered by a 0x800-byte feedback buffer that compute writes and the CPU `memcpy`s two frames
  later (FUN_140fbf540); it is one of 22 `CpuReadBackShaderResourceBuffer`s, which have no resource
  object or a DEFAULT one: core 2 landed none of them (core 1 lands every shader write).
- Built: lines "core 2 shader writes the CPU may read" (`sw_*`) and "core 2 maps outside a READBACK
  heap" (`mo_*`), `c2_land_changed_kb`; `VICTORY_CORE2_LAND_SHADER` (0; 1 cacheable, 2 also small
  ranges in any memory). Tests pass on the card; not run in the game yet (core2-readback.md).

## 2026-12-04 C2PROBE: a fixed view, frozen waves, every frame recorded (measurement)
- Built: `VICTORY_CORE2_SKIP_PROGRAMS` (+`_AFTER=<file>`; `@readback` = compute programs writing
  the ocean maps, each named once in the log), `VICTORY_CAPTURE_GO_FRAMES`, trigger files older
  than the process ignored, `probes\probeview.py` (per-pixel change against the median: patch
  mask, on/off stretches, strip lines, patch/clean lists for strips.py). With the trainer's
  `VICTORY_PROBE_VIEW`. Title: `OceanWaveSim` = spectrum pass (FUN_14081c8b0), two FFT passes
  (FUN_140294f80), a last pass into the maps (FUN_140294db0), run by FUN_142e66900; no wave
  scaler found. Host tests pass; not seen in a run yet (core2-textures.md "Recording a probe view").

## 2026-12-04 C2WATER: patches on the water, strips filtered by program (measurement)
- core2lake4: pier-shaped dark teal bands and teal blobs on the water in frames 4407-4418 and
  4443-4461, clean 4400-4406 and 4420-4441; the strip copies (65,536) ran out after 3 frames
  (~9,500 a frame, ~90 % of the lines G-buffer draws), all clean. core2lake5 (more strips): 7.
- Built: `VICTORY_SNAP_STRIP_PROGRAMS` (kept / `!` left out by label), `_STEP`, `_MOST`; "same"
  lines; strip lines name the host textures their pass read (`from`); `probes\strips.py` (final
  picture's dark share by frame, each pass's correlation with it). No fix yet. (test; run open)

## 2026-12-03 C2PIC: core2move1's stretched cables and blocky billboard (measurement)
- core2move1 shots 20-21: power-line cables drawn as wide mesh-textured ribbons into the sky
  (`VS_Cable_*` programs exist in shaders.rpf); the user also saw a gray wall and a mosaic
  billboard. The release log names neither (no page check, no levels census).
- Built: the page check's geometry (fresh vertex/index buffers and graphics root views compared
  at the end of the pass that sent them, line "geometry bound fresh"); the census' held back by
  when a slot last showed them (`c2_lv_held_back_seen_*`); fix candidate `VICTORY_CORE2_HELD_SEEN`.
  Tests the_page_check_looks_at_geometry_bound_fresh, held_levels_follow_the_mapping. Not run.

## 2026-12-03 C2PIC: copies shown again grow (the shirt's `to_grow`)
- core2shirt (t=68): `c2_lv_to_grow` 3,665, e.g. 1024x1024 f71/f72 "copy from 4 now 0 slots 0":
  slots show level 0, the copy holds 4+; the print blocky in the capture, leaves too.
- Cause (code, test): `held::note` told no change when a slot showed a texture after none did.
- Built: the held levels keep each registered copy's base (`held::copy_base`); shown again from
  below it is a change, the refit grows it through `rebase` (not `want_level`, C2CH). Let-go
  copies have no base (not brought back); held-back copies are not grown. Fields
  `c2_held_shown_again`, `c2_lv_to_grow_stuck`. Tests held_levels_follow_the_mapping,
  `shown_again_below_the_copy_is_a_change`. Not yet run in the game.

## 2026-12-03 C2CH: the card's memory grew on a drive; copies are let go
- core2explore1: VRAM 26.0 → 44.5 GB (158-891 s, budget 30.0); host textures +17.0 GB: copies no
  slot shows 2.6 → 11.9 GB, and ~127,500 copies `want_level` replaced into `REPLACED`, which only
  core 1's sweep empties (it never ran: "0 looks for textures to let go").
- Built: `want_level` does nothing under core 2; `Textures::let_go_away` lets go of copies no slot
  has shown for 10 s (2 s at 85 % of the budget) and quarantines `REPLACED`'s; the line "core 2
  card memory" every 5 s; tiles by kind in the cuts line. Test `a_copy_no_slot_shows_is_let_go`.
- Not yet run in the game. Topic: core2-card-memory.md.

## 2026-12-03 C2PIC: Jason's shirt print blocky; a census of the levels copies hold
- The user (core2explore1): the print on his tank top is a ~20x20-texel mosaic, all else sharp.
- From the code: a copy grows only for a texture some slot shows; one no slot shows keeps the
  levels the mapping showed when it was made (held back); shown by a slot again it is still not
  made again (`held::note` tells no change from "no slot"; the test shows it). Not yet measured
  on a drawn texture.
- Built `VICTORY_CORE2_LEVELS=1` (`core2/levels.rs`): census `c2_lv_*` adding up to the copies,
  the largest held back named, pass strips' reads with each view's levels, followed textures'
  slot writes and refits; samplers that limit detail logged. No fix until a run names the cause.

## 2026-12-02 C2PIC: pass strips; the head's card is a box; the watch narrowed
- Shots read closer: core2rt3's card is a box round the head whose faces show scene-like stripes
  and triangles, not strand ribbons; core2c3's a flat rectangle before the face.
- Built `VICTORY_SNAP_STRIP` (capture.rs, list.rs): after every pass of listed frames, the texels
  under screen-fraction strips of every screen-shaped texture it wrote, to `strips.txt` with the
  program names. Tests `strips_are_boxes_of_the_screens_fractions`, `a_strip_holds_the_texels_under_its_box`.
- `VICTORY_CORE2_WATCH_PROGRAMS`: the watch's view census only for the named pipelines (it cost
  ~700 ms a frame looking at every draw). Test `the_watch_looks_at_the_programs_named`.
- Not yet run in the game: no cause confirmed.

## 2026-12-02 Jason's head right since core2rt4; the watch too dear to catch it
- Shots: right in core2mm3, core2sp1, core2rt4 (every shot), core2sp2 (shots 0-2; 3-9 caught the
  desktop). Broken runs so far: core2c3 (4 of 11), core2rt3 (9 of 9): 2 of 10 runs.
- core2rt4 ran with `VICTORY_CORE2_WATCH=1`: the watch costs ~700 ms a frame (2.4 fps), and the
  head was right there, so its census learned nothing about the fault. It needs to be cheap
  (sampled, or only the programs that read the strand texture) before it can catch a fault that
  comes and goes. Cause still unknown.

## 2026-12-02 C2V5: a card over Jason's head; the watched textures' census
- Shots: a card over his head in core2rt3 (9 of 9, queue off) and core2c3 (4 of 11, queue on);
  right in core2rt1/rt2, core2c3off, core2mm1/mm2. `readset_applied` 0 in all: not the set.
- Inferred, unconfirmed: the strand widths (64x320 f41) hold other bytes than the title's.
- Built `core2/texwatch.rs` (line "core 2 watched textures", with `VICTORY_CORE2_WATCH`): copies
  into watched kinds judged at recording, sending and once run; detiles; draws reading their
  views by what the slot shows. Its counters must read 0 if the strand path is not the cause.
  Card test `the_watch_judges_copies_into_watched_textures_and_the_views_draws_read`.

## 2026-12-02 Docs audit: hair fixed by C2V5d
- topics/core2-textures.md still listed Jason's hair as open and C2V5d as unverified in game.
  core2v5d: the strand texture is written by the card from 53 s and Jason has hair.

## 2026-12-02 C2V5c: copies through scratch memory, title-written kinds at zero (no change)
- 0e9b4d0, merged 84d2e72. Claimed causes: the hair's copies (the title's CPU texture updates,
  0x1404f4210, cut their ring at 0x100) dropped for footprints off the host's 512-byte placement;
  the caustics (table 1 dwords 24, 104 of the reflective-caustics resolve), written only by the
  ray tracing left out, held other textures' bytes (magenta). Built `Scratch::copy_space`,
  `texture::title_written`, `c2_card_kind`.
- core2v5c: magenta and hair unchanged; scratch-staged copies 0. ~5 copies a frame dropped
  because the footprint's buffer lies outside the arena. Neither cause confirmed by the game.
  Next: memory outside the arena (C2V5), then RT on under core 2.

## 2026-12-02 C2V5b: views over shader-written textures without a barrier (no change)
- 60786ae, merged ce0446e. Claimed cause: the resolve's light images stay in a writing layout, so
  no barrier copied them into SHEEN's R9G9B9E5 views. Built: such views take the texels at the
  next barrier or the list's end; `aliases_of` against the written texture; checks line "after
  shader writes no barrier moved"; `VICTORY_CORE2_WATCH`.
- core2mag: magenta unchanged although copies ran for the 2580x1080 f42 LIGHT image and 8 other
  f42 textures; copies into the hair's strand texture dropped ("no place on the host") from 57 s.

## 2026-12-02 C2V5a: shader writes through buffer UAVs, card textures kept (no change)
- 63876ee, merged 3de0330 (run core2snap5 found the strand widths all zero). Claimed causes: a
  texture filled through buffer UAVs never detiled again (hair); a card-written texture detiled
  whole from stale title memory for a partial change (magenta, the dword-160 image). Built
  `Bound::uavs`, `HostPair::shader_written`, `Textures::shader_wrote`; full-cover rule for card
  textures; counters `c2_card_kept`, `c2_tex_shader_marked`, `c2_shader_wide_runs`.
- core2hair: hair still missing, curtain magenta.

## 2026-12-02 C2V5: black surfaces, magenta, no hair
- Branch `worktree-agent-a5074ebb57c76a0cf` (WIP 432d544, paused). First theory (the BVH
  builder's structures hit and nothing shades them) disproved by core2s: builder left out, black and
  magenta stayed. Fixed builder stages and reflection clears (glass noise gone).
- core2snap: albedo right; magenta enters at the lighting. core2snap2: picture flips during a run
  (probe memory). Fix: core 1's indirect-light stand-in hooked (`Recorder::ambient_after`);
  core2snap3: wood, floor, walls lit (`c2_ambient=4426`, missed 0).
- core2snap3: hair still empty with its depth test off, so the shader discards. core2snap4: the
  instance word is right; SHEEN paints the magenta. Causes (resume note, unverified by test): hair =
  strand-width texture (table 0 dword 232) never refreshed after buffer-UAV writes; magenta =
  dword-160 resolve image reloaded whole from stale title memory. Next: two failing card tests, fix.

## 2026-12-02 C2B: the startup video did not play
- Branch `worktree-agent-a74c8288a78d70d28`. core2q replayed the video's first frames. Cause:
  re-guarding a run of faulted pages over two mapped views was refused whole by `VirtualProtect`
  (result unchecked), so later Bink writes never faulted. Fixed: region-by-region guarding
  (`Policy::regions`). core2vid: the video plays.

## 2026-12-02 C2V4: meshes stretched (claims, evening, page check)
- Branch `worktree-agent-a5c8d54a20ace38e2`. core2o/core2p: geometry stretched, textures noise;
  indirect mesh 646M pixels vs core 1's 5.3M. Cause: diff bases that were not the card's bytes (a
  view going during a pass; a pool page the card wrote reused). Fixed: claims and
  `VICTORY_CORE2_ALIAS_EVEN`; built the page check. core2q: the world draws as in core 1.

## 2026-12-02 C2V3: meshes made no pixels (streaming CPU window outside the arena)
- Branch `worktree-agent-a56360cba64080aab`. Census core2n vs c1census: core 2's mesh groups
  clipped whole (multiples of 128: every primitive (0,0,0)), plain world draws collapsed on a
  point. Cause: writes through the title's streaming CPU window never reached the arena.
- Fixed: `VICTORY_CORE2_ALIASES` (views outside the arena noted and guarded). core2o then drew
  the geometry, but stretched (C2V4).

## 2026-12-02 C2V2: the world had no meshes (patch pass unordered)
- Branch `worktree-agent-aaad299cb93813cbb`. core2l vs c1nobvh: core 2 drew sky, sea, flat ground,
  no mesh. Cause: the indirect patch pass read records and counts before the title's culling wrote
  them (no barrier of its own). Fixed: `VICTORY_CORE2_PATCH_WAIT` (global barrier before each
  pass). Built the card census (`VICTORY_CARD_CENSUS`). Meshes still missing in core2n (C2V3).

## 2026-12-02 C2V: why core 2's picture was black
- Depth-stencil planes and views placed in another format: core 1 handled both per draw; core 2
  now by barrier (`Recorder::planes`, `core2/aliases.rs`). Check line `core2/checks.rs` built.
  core2g: the world lit.
- The host recorder (`replay/record.rs`) does not capture core 2 (reserved resources, tile
  mappings, enhanced barriers not recorded).

## 2026-12-02 C2U: texture memory second pass (held levels follow the mapping)
- Branch `worktree-agent-a9e573f457bbef1db`. core2g: 7.3 GB of copies held levels the title has no
  memory for; a third of copies are of textures no slot shows. Built `VICTORY_CORE2_MAPPED`.
  core2idred: VRAM 25.1 of 29.3 GB.

## 2026-12-02 C2M: core 2's card memory (held levels follow the slots)
- Branch `worktree-agent-a1f2d6e4870347540`. core2f: VRAM 33.1-33.4 of 30 GB; title-filled
  copies 14.2 GB vs core 1's 4.8 (every view ever made widened copies; nothing let go). Built
  `VICTORY_CORE2_HELD` with refits.

## 2026-12-01 W1's textures as built: detiled on the card from the arena
- `core2/textures.rs`: page→texture map fed at each visibility point; detiles in one list
  ahead of the title's; render targets stay the card's truth; read-back retiled on the card.
- Tests on the card (`core2::textures`, 4). Depth twins and the card's writes into texture
  memory through buffer views (defrag) not built.

## 2026-12-01 W4 / P0-4: card detilers passed
- Branch `worktree-agent-a19f5305e0acc9d94`. Equal to the CPU and to XG in every mode in use;
  404-956 GB/s (bar 50). Core 1 switch `VICTORY_CARD_DETILE=1` built; expected gain little
  (`Layout::detile` already ~copy speed for 2D; volumes gain ~0.15 ms/MB). Run w4ab planned,
  no result recorded.
