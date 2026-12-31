# DLSS Ray Reconstruction (`rr.rs`, `gbuffer.rs`, `rrdecode.rs`, `rrhit.rs`, `rrraw.rs`)

F10 > Picture > Upscaler > `dlss rr` (`upscaler = dlss rr`, `LARP_UPSCALER=dlss rr` or `3`; C3RR). NVIDIA's
DLSS with Ray Reconstruction upscales and cleans the ray-traced light in one pass, in place of DLSS Super
Resolution. The default stays `dlss`. Where Ray Reconstruction is not there (no `nvngx_dlssd.dll`, an old
driver) the choice is answered by DLSS, and the menu says why.

## Which build it is from

Compared from their sources on 2026-12-25; none was run beside another.

| Build | Its Ray Reconstruction | Taken |
|---|---|---|
| larp-more-better | The fullest: takes the G-buffer pass that wrote the dispatch's own vectors and depth, specular albedo through the environment BRDF, sky values, filtered hit distance; raw reflections (Beer's) | The base: `gbuffer.rs`, `rrdecode.rs`, the snapshot of `rrhit.rs`; not its camera (below). Raw reflections: "Raw reflections" below |
| DropItLikeItsHot | The same line, older; rides out frames without guides instead of making features anew | The hold (`rr.rs` `Hold`), clearing at the title's frame reset |
| bandaid | The same line, older | Nothing of its own |
| LarpCeption | Named in its merge notes only; its published source (a521335) has none of the code | - |
| vodka | Its repository asks for a login: not compared | - |

## What it is given

- What Super Resolution is given (`dlss.rs` `set_frame`). It has no exposure of its own to find and no
  sharpness; the menu's sharpening (RCAS) runs behind it as behind DLSS.
- **Guides from the title's G-buffer** (`gbuffer.rs`): the pass is known by its targets (RGBA8 in 0 to 3 and
  5, RG16F in 4, depth). Slot 0 albedo, slot 1 smoothness and a 24-bit octahedral world normal, slot 2 the
  specular colour, encoded. `rrdecode.rs` makes of them linear albedo, normals with roughness in their alpha
  and specular albedo, in a compute pass right before the evaluation.
- **The reflections' hit distance** (`rrhit.rs`): copied when the title's temporal resolve of its reflections
  (`71883e40620a567a`) is about to run, the only moment it is there. The constants that name its size lie in a
  buffer the card owns (c3rr2: never readable), so it is taken as half the render's size. Only that resolve is known:
  where the reflections' textures are whole (`filtered` in a run that turns with `raw`) the title
  runs another (`4031c6c05fa7ec48`) and there is no hit distance. `LARP_RR_HIT_DISTANCE=0` leaves it out.
- **The camera** (`dlssfg.rs` `camera_matrices`): the title's record that frame generation reads, looking along
  +Z, without jitter. larp-more-better reads it from the resolve's constants instead (root table 1, 152 dwords in).
  That is not this frame's camera: c3rr2 and c3rr3 found every sign of its position turned, and
  what remains is the record of the dispatch before, to the digit, at jumps too (frame 2865 held 2864's).
  The shader says the same: it multiplies by that table's matrix to find the pixel in the last frame's textures.
- **What lies over the scene.** Glass, peds' hair, spatter and breakable glass write the nearest one's motion and depth per pixel into a texture of their
  own (a 64-bit atomic in the `PS_AlphaPrepass` programs), and `00ae3e9b98a0ae26` puts both into the scene's before the upscaler. Particles (`ptfx_PS*`,
  smoke, rain) are in the picture too and tell neither: their prepass writes a half-size depth and a shading rate. The title's own masks for its
  upscaler (`2a961927bdc8230d`) go by the stencil's classes, not by particles. Whether particles boil by it is not measured. NVIDIA's input for them
  (`DLSSD.ColorBeforeTransparency`, the picture before anything transparent, models E and F) is not given.
- At least 32 jitter phases, as NVIDIA asks (8 at native otherwise), in an order of ours: [lamp-shadows.md](lamp-shadows.md) "The checkerboard
  and the jitter". At native size (DLAA) it runs too (c3dlaa2): [dlaa.md](dlaa.md).

## Raw reflections (`rrraw.rs`, larp-hle's `rrtitle.rs`, larp-shader's `rr_raw.rs`; C3RAW)

F10 > Picture > Reflections (DLSS RR): `raw` (the default) or `filtered` (`rr_reflections`, `LARP_RR_REFLECTIONS`);
taken at the title's frame reset. With another upscaler it does nothing.

The title traces a ray to four pixels, spreads the rays with a spatial filter, blends the frames before in and blurs.
Ray Reconstruction is a denoiser of its own and is made for rays no other has smeared. With `raw`:

- **The title filters nothing.** Ahead of its frame function's own ask (`0x14022aef9`) the layer says each frame whether the
  reflections are raw. If so the title is told that their history is gone (byte `0x146b4e038`), so it runs its first-frame
  resolve, which takes none; that its spatial filter is number 0 (`0x146b4e030`); and that no ray tries the screen first (the
  compare at `0x143592869`). Each site is compared byte for byte with the retail build; if one differs the option says so and
  the reflections stay filtered.
- **A ray to each pixel the title gives one at all.** The rows of the title's quality table that halve its reflections' textures
  (`0x146b4d780`, `d880`, `d980`) are set to 0. `ultra`'s (`da80`) has 0 of its own; since C3NIGHT it halves them too while the reflections
  are not raw, as `ultra` was our default for the bounced light then ([bounced-light.md](bounced-light.md); c3night25: the hit distance with nearly every
  dispatch at both levels, no stripes). Its targets are made anew at a frame
  reset, so the size changes there and not between frames. While the textures are whole the title is told in every frame, raw or not, that they are not
  brought up from half (byte `0x146b4df58`): with the byte left at 1 it reads whole textures as half ones, and the picture has
  stripes and coloured dots (c3raw5; gone in c3raw6).
- **Back to half, its lists of tiles are two again** (C3LIGHT, 2026-12-29; `rrtitle.rs` `lists`). A layer (opaque, glass, water) has
  a list for its resolve (`0x14876e680`) and one for the pass that brings that to the render's size (`0x14876e640`). For whole
  textures the title makes the second the first one's buffer (`0x141eece61`), and at a later reset to half it makes both again in
  that one: each overwrites the other, and the tiles that fall out keep what was in the memory. After Ray Reconstruction window panes
  blazed green and balconies had no reflection, under `off` and `dlss`, until the game ended (c3light18, 19; not after a start
  without it). Ahead of the reset the second lists now get back what they were, or nothing, for which the title makes new ones.
  `LARP_RR_LISTS=0` leaves them, a trial's `lists` wins over it; line `rr lists:`, whose `one` is 3 while whole and 0 after.
- **Five of its programs run in a second translation** (`larp_shader::emit` `RR_RAW`): the opaque and the two water ray
  programs, the cull and the material masks. A ray's direction comes from 24 bits of a hash of the pixel, the attempt and the
  frame in place of 8 bits of a tiled table; the cull keeps every pixel's ray. If an instruction to change is not at its place the
  translation is refused.
- **The title's fade dims the reflection instead of dropping rays.** The material program (`f0c91b4d2578f5bf`) fades reflections
  out over roughness: at eight places it compares a pixel's fade with a dither and gives the pixel no ray if the fade is greater. Its
  copy keeps every pixel not wholly faded and hands the fade out in the empty upper byte of its class numbers; a pass right after it
  takes the fade away and puts the numbers right again; the weighting scales the pixel's reflection by what the fade leaves. The
  mean is the title's, with four times the rays (27 % of the pixels against 7 in the living room).
- **What the rays found is taken at the title's own dispatches** through the title's own views: the rays' words and
  distances, the camera they were made with, the water's surface, the glass layer.
- **The resolves' outputs are written again from the rays** right after the title wrote them. The opaque ones are weighted
  against their neighbours of like normal and roughness (a firefly is spread, not dropped). The glass' are
  the ray's own, scaled as the title scales them. The title's constants say which of two outputs, a packed word or a
  colour, it reads next: that one is written.
- **The water's lamps are held down by the title's own rule, and Ray Reconstruction is told of all of the water** (C3LIGHT, 2026-12-29; `LAYER`, `WATER_GUIDE`).
  - **Cause of the flickering lights on water:** the title's water resolve (`441c0b3940ddfa2d`) weighs each of nine rays by 1 / (1 + k y), y its light and k the frame's
    exposure, and bends the mean back: no lone ray shows more than about 1 / k. The bare rays went round that: the brightest hundredth of the water began at 150 of 255, with
    the title's own upscaling at 57, and each wave that turned a lamp into the camera for one frame flashed.
  - **Fix:** the same rule over the 7 by 7 rays round a pixel, always the same ones and less the farther they are, where that light spreads by over 0.02 among them (whole from
    0.06): lamps by night, glints by day. The rest keeps its bare ray. The two are mixed before the mean is bent back: mixed after it, a lamp of 400 left 1.8 where 0.03 belong.
  - **Shown** (c3light44, a harbour at 23:00, by turns twice; steps over 60 of 255 from picture to picture, of 10000): bare 266, 301; ours 111, 95; the title's resolve 86, 92. As it
    is built (c3light45) 98 to 117 for 260 to 306 and 90 to 98. By day its detail is 2.0, bare 2.7, the title's 1.3. With the world held it sparks a little more than the bare rays,
    7 to 23 of 10000 over 25 at six moments for 4 to 8: a fiftieth of what the waves change once they run. Line `rr water:`, `held=`.
  - **No good:** nine rays of one weight (each lamp a hard square, c3light41), the rule everywhere (by day the water is blurred, 0.82, c3light42), where the brightest ray is over a limit (it
    comes and goes: sparks 18 to 23, c3light43).
  - The guides left out water without roughness: told of 36 % of the water's pixels, the rest had the sea bed's material and no distance. The title takes all
    water that has a depth; so do ours now (`told=100.0%` in the line `rr water:`).
  - By turns at a harbour at night (c3light17), told of 36 % against all: steps over 60 of 255 from picture to picture 278, 260 to 201, 229 of 10000, sparks of one
    picture 223, 203 to 172, 190; the light the same. With the world held 0.0 sparks both ways: what is left are the waves.
  - Before that the title's own resolves stood in for the bare ray. They are made for rays of half size and at the render's size take neighbours' rays in a
    standing pattern: fewer steps, but the water blotchy, a quarter darker, and sparks even with the world held (1.8 of 10000).
  - `LARP_RR_WATER=old|title|ray|held`, trials `water=0|1|2|3`.
- **How far the weighting looks is the title's** (C3NIGHT, its spatial filter `63381c3250b287fa`): a circle that grows with the
  roughness, none on a mirror, and from roughness 0.125 on wider than our window of 9 by 9 pixels, which stays the most. Until then it was that window on any surface, so a lamp mirrored in
  car paint was weighed against the dark beside it. Downtown at night with a car in the picture 80 to 83 % of the light the rays found was left, now 91 to 93 %
  (c3night24, c3night22; mirrors 20 to 37 % of the pixels); in Jason's house, where nothing is that smooth, nothing changes (c3night19).
  A water or glass ray of 48 or more was written black; now only what is no number is.
- **The guides** get each pixel's own ray distance, or its surface's nearest; a trace of another frame, camera or jitter
  gives none. Where water or glass stands before the scene, normal, roughness, specular colour and distance are its.

All lists run on one queue in the title's order, so what one pass leaves for another lies in a buffer and a texture of the
layer's with stamps that the card itself writes. Nothing here follows a frame on the CPU.

It goes back to the title's own filters within a frame while Ray Reconstruction does not answer (8 dispatches in a row turn raw on, 4
frames without one turn it off), while programs are being made, without ray tracing, and for the rest of a run in which 240 passes
in a row could not be recorded (ERROR). Memory: about 36 bytes a pixel of the render, and the title's reflection textures at four times
their pixels.

**From larp-more-better 0.8.1 (Beer's; GPL-3.0-or-later): read whole, taken by what it does, not by its lines.** From it: which
bytes and programs to change, the weighting, the distance search, the water and glass guides. Each address and each program was read again
in this title's code. Different here:

- it follows frames on the CPU in lists handed from pass to pass; here the card's own stamps say what is fresh;
- it always writes both outputs; here only the one the title's constants pick;
- layers keep the title's scales;
- the title's fade is kept. Theirs gives each pixel that is not wholly faded its whole reflection: a wood floor indoors came out
  at 254 (linear light, thousandths) where the title's own picture has 87 (c3raw10).

Left out: its token mode (raw in single dispatches of a frame), hot-swapping programs from files, its motion of reflected things
(off there as well; one of our own was no gain: [grain.md](grain.md) "The causes"), its masks with fewer rays, its debug tint.

## What had to change around it

- The title lets its G-buffer go before it upscales: a barrier to the undefined layout keeps the guides'
  contents while Ray Reconstruction is on (`barriers.rs` `texture`), and targets of their kind get memory of
  their own instead of a place in the pool's shared heap (`poolheap.rs` `guide`).
- C3HUNT. A larger view can bind before the scene's final barrier. For up to two frames after a match by
  motion vectors and depth, the recently bound scene retains its three guide targets across unrelated views.
  A reset clears the match. The existing discard and undefined-layout checks still apply. In dev builds
  `rrown=0` restores the size-only choice and `LARP_RR_LAYOUT=1` tracks the pass, release and guide slots.
  In the bathroom in c3hunt83, at 120/150/180/200 s the four ten-second windows missed 296/0/299/0 guides.
  With the guard on by default in c3hunt85 all 8,135 dispatches in the 29 complete intervals at 172–452 s
  ran with fresh inputs across three indoor views and a wet street. The interval at 162 s failed to balance.
  The counter closes an interval after recording the last result. All 37 intervals balanced in c3hunt88,
  with 11,069 RR dispatches run, none held and 122 SR dispatches during the transition.
- Dev `rawparts` bits 16 and 32 bypass the fade at early exits and on weighted samples independently.
  They keep class restoration and the ray mask. The `C3HUNT RR fade` counts split the faded samples by
  exit and ownership. Only bit 32 removes the truck spots in c3hunt88, but also makes tile noise worse.
  Bit 64 tests a local average and bit 128 tests a bypass below roughness 0.25. For the material histogram,
  add `+rrroi=1` for the truck, `2` for the floor or `3` for the bathroom tiles at the fixed views.
  Discard mixed periods. Let exposure settle with the world advancing after a filter change.
- The render targets are watched only while a Ray Reconstruction context exists (`gbuffer::watching`): with
  any other upscaler the cost is one relaxed load a bind.

### Whole numbers past 2^24 (C3THIRDS; `thirds.rs`)

What a reflection ray hit lies in a buffer of three dwords a pixel (`FUN_141eea9e0` makes it, width x height x 3 whole numbers). The programs that shade
the hits find a pixel's three in whole numbers; the one that traces (`6d7fe7745ab9c6d8`, code `0xb3f8`) and 28 others make the place in
floats, `u32(3.0 * (x + width * y))`. A float has every whole number up to 2^24 only. At 3840 x 2160 with a ray for every pixel the place passes that in
row 1456, and from there every odd pixel's record lay a dword aside, over its neighbour's. The console never has that many rays, nor has any smaller
picture here: 2880 x 1620 ends at 14.0 million.

- **What it looked like:** car paint, chrome and bikes yellow-green and striped below a straight line, at native 3840 x 2160 with raw reflections alone.
- **Fix:** the place is made in whole numbers. The translator does it for every program that makes it so (`thirds.rs`: the number the product has before it is rounded;
  below 2^24 the title's own to the bit), and so do the replacements of the tracing and gathering programs, 12 in `shaders/replace` and 13 in
  `shaders/replace-nort`, each marked.
- **Pinned** (c3rec1, a parked car at 20:37, the world held, the trace program by turns with and without that one line changed): loud pixels (red or green over blue by more than 70 of 255) in rows 1460 to 1610 of
  the car's part of the picture 20.6, 10.1 and 10.6 % with the title's line, 0.0 and 0.0 % without; rows 1300 to 1450 0.03 % either way. The two pictures part at
  row 1456, and in the odd columns (23.4 % of their pixels against 2.5).
- **Shown in the build** (c3rec2, the same view and measure): 0.0 % in every band; with the title's line put back 13.0 % in rows 1460 to 1610 and 15.6 at the limit; taken out
  again 0.0. By day stripes one pixel wide: 2.4 below the row and 2.3 above it, 4.1 below it with the title's line; filtered reflections 2.3 and 2.0.
- 17 of the title's programs are met by the translator's rule, taken by Microsoft's validator and made by the card (`LARP_CENSUS_DIR`,
  `every_program_that_makes_the_place_in_floats_is_met`); six with three times a number held between 0 and 1 stay as they are. What the readers among them do for
  the picture was not measured apart from the trace.

## When it cannot run

- A dispatch without guides or camera (a menu, a load) runs on the last ones, up to 30 in a row; then Super
  Resolution takes over, with its history begun anew, until the guides are back.
- A cut (the title's own reset) is never held.
- The guides are the dispatch's own if their G-buffer pass is up to 2 frames old, or 8 where it was bound since the upscaling before (C3LIGHT, Beer 0.15.5's
  by way of LMB-Smoove; `LARP_RR_LATE_GUIDES=0`). Dispatches held, before: 42 of 33,204 (c3light11) and 140 of 38,228 (c3light12). Since: 1 in each of
  c3light13 and 15 to 18, of 14,858 to 61,819. With late guides ran 20 to 115 a run, mostly 0 or 1 in 10 s and 8 at most.
- Super Resolution took 5, 6 and 8 dispatches in c3light13, 15 and 16, none in c3light17 and 18; why is open.
- A call of NVIDIA's that fails ends it for the run (ERROR "a call failed"); Super Resolution answers the same
  dispatch.

## What it costs and shows (suburbs-south, 2144x896 to 4296x1800, passes in turn with DLSS)

- **The card** (c3rr2, c3rr4): 1.7 to 1.9 ms a frame against 0.8 to 1.0 ms for DLSS, and under 0.1 ms for its guides. The frame's
  own time did not move measurably (route 50.7, 48.1, 49.3, 49.3 ms by day; 43.8, 43.4, 43.2 ms at night; the odd ones with it).
- **The picture:** whole in all shots by day and at 22:00, no trails, dark areas or shifted colours, as bright as DLSS.
- **Softer in motion:** the detail meter reads 42 to 45 in the first 20 s of the route by day against 50 to 55 with DLSS (c3rr2, c3rr3), 24 to 26
  against 26 to 31 at night (c3rr4); with the camera nearly still 51 to 53 against 54 to 55. At full size: fences cleaner, the grain
  of paint and small lettering smoother. Not known: how much of that is the model's own way and how much comes of what it is handed.
- So DLSS stays the default. Not seen: wet roads (c3rr4 asked for rain, its roads looked dry; c3rawplay the same).

### Wet metal and the bathroom tiles

Dev trial `rrroi=1` measures the Phantom tank, `2` the wood and `3` the bathroom tiles.
Read `C3HUNT RR ROI` in settled windows with `stable=true`, checking that the roughness and fade
bins account for every valid sample. The fixed area is meaningful only with the corresponding camera.
In c3hunt104 at 336 s the smooth-surface fade bypass (`rawparts=128`) changed 1048620/1089972
valid tile samples. The count of dark deviations over 14 rose from 162 to 627 and returned to 162.
On the wet tank the same bypass reduced the count from 311 to 10. Filtered mode gave zero.
The three-by-three mean (`rawparts=64`) left 278. Neither trial is a default.

### Raw reflections (Jason's house at 17:30, four fixed views, raw, filtered and DLSS in turn every 8 s; c3raw14)

- **What shows:** window frames and clouds sharp in the glass table where the filtered ones are torn at their edges; lamps and window
  mirrored in the bathroom's tiles, where the filtered picture has one dull spot; real reflections in the chrome.
- **Brightness:** the wood floor 98, filtered 89, DLSS 83; the tiles 244, 249 and 251. What is left is the title's own as far as the
  code says: its filters hold bright samples back and its rays try the screen first (read, not measured apart).
- **Stillness**, camera still, deviation in time: bathroom tiles 3.1, filtered 2.0, DLSS 3.5; the whole bathroom 0.57, 0.57 and 0.73.
- **Dropping at random is no substitute** (c3raw12, c3raw13): the same light in the mean, but the tiles crawled (7.5) and Ray
  Reconstruction spread the few bright samples (the floor at 182).
- **The card:** 0.5 ms a frame over filtered and 1.4 ms over DLSS in the house (14.9, 14.4, 13.4 ms); 0.3 to 0.7 ms and 1.0 ms on
  suburbs-south (c3raw15). The frame's own time is the same by turns in the house (about 21 ms in all three). On suburbs-south the raw
  route took 44.3 ms against 42.1 and 42.1 (c3raw4 the same), always flown first; at night with frame generation at 3x (c3rawplay) it was
  39.3, 39.0 and 39.2.
  The filtered and the DLSS frames of these runs have whole reflection textures too; against the title's half ones (c3raw7) the
  difference is less than what runs differ by (1 ms).
- **C3NIGHT, looked for at the user's word that they could look far better:** in the house by day, on a car by day and downtown at night, standing and
  among traffic, raw is the sharpest of the three, without grain or trails (c3night19, 21 to 25). A window's sill mirrors the window with raw and
  is a dull, dotted patch without. With the bounced light at `ultra` the picture of the living room moves 0.70 instead of 2.85 (c3night23, c3night19).
  The title's `reflection_quality` (block `0x4c4`) is only the size of its surroundings' picture, 128 or 256 a side: no difference seen (c3night21).
- **On a dry street, by day or at night, there is next to nothing to see:** 1 to 3 % of the pixels have a reflection ray, glass 0.2 to 4 %.

## Lines and switches

Every 10 s: "DLSS Ray Reconstruction: N dispatches in 10.0 s: `ran`, `held`, `Super Resolution's`". Asked =
ran + held + Super Resolution's. In the world: ran is 98 to 100 % of asked (`held` at jumps), the hit distance with nearly all.

With raw reflections three more, from counts the card itself keeps:

- "the card's own count of N evaluations": `weighted` with 0 without fresh rays; `fades taken` as many as `weighted`, 0 weightings
  with none; `distances matched` nearly N; the light the rays found, what the weighting and the fade leave of it.
- "pixels of N evaluations": the share of the grid with a ray, of the scene with water and glass, and where the distances came from.
- "off in N title frames at the render's own size": the title's resolve for whole pictures N times, the one from half 0.

| Switch | Does |
|---|---|
| `LARP_RR_PRESET=default\|d\|e\|f` | NVIDIA's model; F, the newest, if not named. A trial: `rrmodel=0\|4\|5\|6`, and `srmodel=11\|12\|13` for Super Resolution's K, L, M |
| `LARP_RR=passes`, `alternate:<s>` | For a run that compares: Super Resolution in the benchmark's even passes, or every other `<s>` seconds |
| `LARP_RR=passes3`, `alternate3:<s>` | The same with three: raw reflections, filtered ones, Super Resolution. The filtered ones keep the whole textures there, as the size changes only at a frame reset, and so have no hit distance |
| `LARP_RR_REFLECTIONS=raw\|filtered` | The option, for a run |
| `LARP_RR_RAW_TITLE=off` | Leaves the title's code alone: no raw reflections in the run |
| `LARP_RR_HIT_FILTER=nearest\|legacy` | How the hit distance is read; `bilateral3` if not named |
| `LARP_RR_WATER=old\|title\|ray\|held` | The water's rays ("The water's lamps are held down", above); `held` if not named |
| `LARP_RR_LATE_GUIDES=0` | Only guides at most one frame old, as before ("When it cannot run") |
| `LARP_RR_ROUGHGUIDE=0\|1\|2` | The surface it is told of: the material alone, the layer the ray left (if not named), that widened by the bumps a pixel averages |
| `LARP_RR_FIREFLY=<1..99>` | A soft ceiling for one bare sample, in the frame's own light; none if not named |
| `LARP_RR_STRAY=<n>` | A lone sample may have at most `n` times the mean of its neighbours; any if not named |
| `LARP_RR_RAWROUGH=<0..1>` | From this roughness on the title's own filtered reflection, wholly from twice that on; never if not named |
| `LARP_CARD_TIMES=1` | The card's time by zone: "DLSS Ray Reconstruction", its "guides decoded", "DLSS Super Resolution" |
