# Lamp shadows above Low

The ray-traced shadows of the local lights (`rt_local_shadows`: Low, Medium, High, Ultra). Until 2026-12-23 every level above
Low drew them in squares of 8 render pixels and the option was held at Low; all four levels are offered now (C3LAMP).

## The option

- `rt_local_shadows` in `settings.ini` and the F10 menu, for the next start: at its start the title sets three bytes from
  it (+0x8d59c28, +0x8d59c29, +0x8d7aae0, by +0x5b28110) and reads them until it ends. **Our default is High** while ray tracing is on (C3LIGHT, 2026-12-29); `low` in
  `settings.ini` or the presets Potato, Series S and Series X give the title's own back, at the next start.
- **Why:** at Low the lamps' shadows are drawn maps, and people's hair is not in them: the shadow of a bushy head ends in a small bald one (c3light46: the
  scene's hair byte on and off changes nothing). By rays the hair is there: with it and without, rings round the heads' shadows of three people, 18 to 39 of 10,000
  pixels (c3light47, and c3light49 with nothing set).
- **And calmer:** five places at 23:30, world held, tiles that change by more than 1.5 of 255: 0.4 to 3.2 % against 1.4 to 5.2 % at Low, less in each of the five in both runs
  (c3light47, 49 against c3light48).
- **What it costs:** the card 2.6 and 2.7 ms more in the mean of the five, 1.5 to 3.9 (16.4 to 21.8 ms for 13.6 to 19.8; between runs, not by turns: the level is read once).
- **Seen with it:** the player's own headlights on a highway (2048 maps, a clean edge), traffic's, fences, a club, a terrace. Not seen: rain, a room with lamps lit.
- `LARP_SET=rt_local_shadows=<level>` puts a level in for one run.
- Jason's house at midnight, four views, no frame generation: 32.3 fps at Medium (c3lamp1), 31.1 at Ultra (c3lamp7), the
  whole run's median. Low was not flown beside them, so what a level costs is not measured.

## The path (read in the title's code)

- A classifier (26206188, then 47608b6c and 888af37a) sorts the screen's 8 x 8-pixel tiles of each lamp; the traces shoot the
  rays: 96ccb14ef981fd85 (Eighth), 0e64f14fae060d04 (Quarter), 002e93a6cc2aa355 (Half), dbdbf36298727135 (FullAdaptive),
  07c93bfb77fecebb (Full), and eb9a057a81d18c42 and e6ac855a4cddb16d (screen space only); 03546d9c50d82518 dilates; b1eb5db361c10621
  or c07823591d4c66c0 denoises (a Poisson filter over the wave's lanes).
- A tile that is all lit or all dark is one value in the tile table. A mixed one takes a place in the **shadow atlas** (8 x 8
  bytes, 512 tiles a row). 240 programs of the tiled lighting (`TL_PS_*`) read either as byte / 255.
- A lamp's tiles are a rectangle in the tile table, packed anew each frame: a place there is no fixed place on the screen.

## The atlas's byte

- The title's: `min(history, 3) << 6 | round(63 sqrt(v))`. The lighting reads that as byte / 255, so a settled shadow (0xc0)
  is lit at 75 % and a newly lit pixel (0x3f) at 25 %, beside flat tiles that are 0 and 1: the squares.
- Ours, in `shaders/replace/lamp_atlas.hlsli`: `round(63 v) << 2 | 3 - min(history, 3)`: the visibility linear and on top, the
  history below and counted down, so a settled shadow is 0. Counted up it was 3/255, and the tiles still showed faintly: a
  lamp's lit floor 2.03 % brighter in the tiles (c3lamp1), 0.76 % counted down (c3lamp3).
- Every writer and reader must take the same layout: the five traces and two denoisers here and the five traces of
  `replace-nort` through the header, eb9a and e6ac by their rules in `emit/by_hash/code.rs`. Test: `larp-gpu` `lamp_atlas.rs`.

## The other three faults

- **Places in the list:** four traces asked `WaveActiveBallot` of one condition twice; dxc moved the second into the branch, where
  a lane sees itself alone, and two tiles took one entry of the denoiser's list. The reservation's ballot serves both now.
- **The denoisers' mean:** nine values were stored as a square root of their sum; now their mean.
- **eb9a decides for its tile by the whole console wave** (64 lanes): `Rule::WaveWide` in `whole.rs`, else the lower four rows are not seen.

Left as it is: a tile's lamps past the sixteenth are in no list of 26206188. Common on the highway at night, seen in no picture:
[fidelity-ports.md](fidelity-ports.md) "tried, not visible". Pinned as a set, not one by one.

## What a lamp's shadow remembers
While the camera moves, a lamp's slanted shadow edge gets steps and lit patches stay beside what casts it (C3HUNT). Both come of how a pixel finds what it had.

- **The title's rule** (Eighth traces one pixel in 8 a frame, Quarter 4, Half 2; a traced one mixes its ray in by 1 / min(3, frames + 1), the others keep what they had; in Half compared with the console's program: the same): back along the motion vector, then ONE of the four pixels there, by a lot weighted as a bilinear
  read is, kept if the way from there to here passes within 36 pixels' width of the line to the lamp (6 on what the title marks as able to move by itself: the stencil's bit 6, which its code sets for people (with 1), vehicles (with 2) and objects such as furniture; the map's leaves are 3 without it).
  - **Steps:** each frame shifts each row of a slanted edge by a lot of its own, from the slowest movement on. On a level edge a sideways camera's lots move along it.
  - **Lit patches:** a chair's leg stands between the floor behind it and the lamp, so floor that comes out from behind it passes and takes its light.
- **Ours, `shaders/replace/lamp_history.hlsli`:** all four by their weights, each held to the title's test; and where the pixel stands still in the world (its motion vector is what the
  camera's own way gives) none more than 2 to 3 pixels' width off its plane. A pixel that finds nothing is filled from its neighbours' rays, as with the title.
  - **Who walks straight at a held camera** stands still by that test and forgets on the card's test (3 cm a frame at 8 m), but **not in the game** (c3hunt24: held 6 to 13 m from him, DLSS Performance, 22:30, 12 walks to and fro under two tubes): 1.5 to 2.2 % of what is marked refused, the same grain and flicker by 1, 2 and 3. From 30 m on 8 to 10 % is refused with the camera still, and nothing there flickers more than by 1. So it stays 2; 3 leaves the marked out.
- **A whole tile forgets** at a cut, and where what a ray struck, or the lamp, moves by more than so many pixels' width a frame; the camera's own movement is no part of it. No other limit was found.
- **Told by user data 0** (`lamphistory.rs`): 0 the title's rule, 1 the four, 2 that and the surface, which it is, 3 that but on the marked, 4 as 2 and no tile forgets for movement, to look with.
  `LARP_LAMP_HISTORY=0..4`, a trial's `lamphistory=`; the line `lamps' shadow memory:` says the rule in force and counts the dispatches by rule every 10 s. Dev builds sum the pixels that kept
  their memory, were refused by the surface or found nothing, by rule (`r1_` to `r3_`) and mark (`mover`, `world`, from 30 m on `far`), with ray tracing on: `run_counters <tag> 0x9b828` for rule 2, about 0.02 ms of the card a million pixels asked, none by `lampsums=0`.
- **On the card** (`lamp_tests.rs`: an edge 4 pixels soft, a ray in eight, steps from row to row): standing 0.29 by every rule; at 0.4 and 2.4 pixels a frame 0.85 and 1.07 by the title's, 0.27 and 0.29 by ours. An edge in motion is up to about 2 pixels softer than one that stands; leaves whose normals turn from pixel to pixel lose their memory sooner.
- **In the game** (c3hunt16, a table's shadow, the camera arriving at 4 m/s against the same place at rest; the title's rule, then ours): pixels over 12 of 255 off 4.5 and 3.8 % (lower in each of 8
  pairs), the front edge's wobble 0.19 and 0.13 pixels, the five traces 0.50 and 0.62 ms of the card. Leaves under lamps flicker no more than before.

## Measured

The view: `VICTORY_PROBE_VIEW=-2351.5,-5525.2,7.9,180,-10`, the clock at 00:00. The share of the lamp's shadow outline on the 12-pixel
grid (8 render pixels at DLSS Quality), 25 % by chance:

| Run | Level | Wall | Floor |
|---|---|---|---|
| c3shad6 | Low, before | 29 % | 31 % |
| c3shad5 | Medium, before | 56 % | 43 % |
| c3lamp1 | Medium | 27 % | 34 % |
| c3lamp3 | Medium, history counted down | 28 % | 29 % |
| c3lamp7 | Ultra | 27 % | 29 % |

High was not flown: it uses the same programs.

## The sun by rays

`rt_directional_shadows` (C3LIGHT): Low is the console's, four drawn maps near the camera and rays beyond them; Medium, High and
Ultra are alike, rays from the camera on (`FUN_145d42ad0`: mode 6 for 2, at the render's full size with a history of its own), as the PS5
Pro has them. **Our default is High** while ray tracing is on; `low` in `settings.ini` or the presets Potato, Series S and Series X give the drawn ones back.

- **Why:** the title filters the drawn maps in one frame and leaves the rest to the console's anti-aliasing, which DLSS stands in
  for here, on 960 lines. A roof's edge across the ground 4 m away (c3light4, by turns, world held): bumps of 0.63 output pixels drawn, 0.27
  by rays (c3light5, a start with nothing set: 0.26 and 0.27, drawn 0.62); larger maps (4096) changed nothing (0.61, c3light3). The other options of the PS5 Pro's set add nothing to it.
- **What it costs** (one ray a pixel, as the title traces them): 0 to 3 ms of the frame. The same place 39.1 ms drawn, 37.9 to 39.6 by rays (c3light4), and 36.6 against 40.0 and 39.8
  (c3light5); three views of a busy street 43.3, 36.1, 38.9 and 37.0, 29.6, 34.0 drawn, 37.9, 33.5, 37.0 by rays between them; the highway
  25.2 and 24.8 to 27.1. Until C3LIGHT it took 65 ms of the processor more: "Far shadows, and programs with far jumps" below.
- **In a crowded street the processor pays more:** downtown by day 36.2 ms drawn, 41.2 by rays (c3fpsturn1, with the measuring on). The title keeps a
  scene of its own for the sun's rays, and in it every tree within 128 m bends in the wind (`FUN_143283a10`, settings +0x44 and +0x48), each with a
  structure of its own that is updated in every frame, beside people's: 330 to 410 updates a frame for 20 to 30, 3.3 to 5 ms of build calls for 0.8 to 1
  on the thread that records the title's instances (`c3bv rtread:`). Trees bending to 64 m only: 38.1 ms for 40.5, to 32 m 35.1 (c3fpsturn3, one
  pass each; a trial's `sunbend=`). Ours stays at the title's 128: nearer, the shadows of the trees beyond stand still while their leaves move.
- **The buffer for compacted sizes is used again** (`rt.rs` `post_build`, the cut `rtpool`): one was made, mapped and destroyed for every build call, 11
  to 16 us of it (`post=`).
- **It takes a frame reset.** The title reads the option, and `rt_lod_light_shadows`, in its reset's callback `FUN_143292f80` alone, but
  does not list either among those that ask for one, so a change did nothing until some other option reset the frame. The layer
  asks for the reset now, a frame after the change is committed (`larp_game::settings::READ_AT_RESET`,
  `larp_gpu::dlss::ask_reset`; the line "the title resets its frame for an option it reads only then").

**Four rays, and nothing smoothed ahead of Ray Reconstruction** (`larp-gpu` `sunrays.rs`, from LMB-Smoove 1.0.0). The title traces one ray a pixel toward a
point of the sun's disc, keeps the mean of the last four answers and blurs it. In the 20 programs of the sun's shadow:

- **Three more rays** a pixel, `LARP_SUN_RAYS=1` to `4` (4 if not named), a trial `sunrays=`.
- **While Ray Reconstruction takes the frame** the mean and the blur are left out and each pixel draws its own noise, so the denoiser gets each
  frame's own answer. `LARP_SUN_RR=0` keeps the title's; a trial `sunrr=0`. The rules are in `shaders/replace/sun_rr.hlsli`.
- **All tiles at the full rate:** the title gives a tile one ray for 2, 4 or 8 pixels where little changes, and the pixels between keep old
  answers, which stand still while leaves move. The two programs that sort the tiles always say all rays (`by_hash.rs` `SUN_TILES`).
  `LARP_SUN_FULL_RATE=0`: the title's rates.
- **Leaves and fences by their texture** (`sun_leaf_alpha.hlsli`): the title's sun rays take a leaf card's whole triangles for solid. Ours read the
  card's alpha against the record's threshold (0.1 for trees and fences), at the level the title's own rays choose: the one whose texel is as wide
  as the light's face seen from the leaf, with 32 texels of the texture kept for leaves and 64 for all else, as its rays do (C3HUNT). At level 0 every gap between two
  leaves stays open and a crown's edge lets too much sun through (c3hunt3: a shop wall behind a tree at 102 to 104, the drawn maps 76, whole
  cards 48). The drawn maps and the picture read an averaged level against a low threshold (a tree casts from 0.176 up), which closes those gaps.
  - Worked out from seven of the title's tree models with their own textures, sun 14 degrees high, 25 m behind: of the light that level 0 lets through
    a crown, level 3 leaves 0.64, 64 texels kept 0.48, 32 kept 0.30, the drawn maps' rule 0.51 to 0.59.
  - By turns in c3hunt10, each the mean of 57 readings over 25 s (in brackets the 10th to the 90th hundredth), brightness of 255 behind a palm's
    crown at 16:30: under the poster 53 (48 to 63) at level 0, 27 and 26 (23 to 30) now; the pavement 51 (49 to 54), 40 and 40 (37 to 42) now; the
    wall beside it 93 (89 to 96), 82 and 78 (67 to 93) now. The palm moves in the wind: one reading of that wall is anything from 63 to 96.
  - Single readings from c3hunt7, too unsteady behind the crown to tell 64 texels from 32; the road in a chain-link fence's shadow stands still
    (open road: 77):

    | Level | Wall | Under it | Pavement | Fence |
    |---|---|---|---|---|
    | 0, before | 88 to 95 | 51 to 56 | 46 to 50 | 60, 61 |
    | 64 texels for all | 91 | 32 | 40 | 60 |
    | 32 for all | 76 to 79 | 25 to 27 | 39, 40 | 52, 53 |
    | now | 79 | 26 | 39 | 60 |
    | the drawn maps | 60 | 28 | 38 | 74 |

    The program of the sun's rays (ffd9788ba9fec033) takes less of the card: 1.23 to 1.36 ms for 1.62 to 1.75 at the wall (32 for all), 2.00 and
    2.05 for 2.12 and 2.13 under the trees of suburbs-north (as now).
- **Hair is in it** (`apps/larp/src/hair.rs`): the title leaves people's hair out of the scene the sun's rays walk, and out of the lamps' above
  Low. `LARP_HAIR_SUN_SHADOWS=off`, `LARP_HAIR_LAMP_SHADOWS=off`. Hits nearer than 1 cm to the hair itself are not taken (`sun_hair.hlsli`).

Measured on a roof's edge 4 m away, world held, by turns inside each run (bumps, roughness and movement in output pixels, less is better):

| | Bumps | Roughness | Movement |
|---|---|---|---|
| c3light4: the drawn maps | 0.63 | - | - |
| c3light4: the title's rays | 0.27 | - | - |
| c3light9: the title's rays and rates | 0.21 | 0.15 | 0.016 |
| c3light9: four rays, the title's mean and blur | 0.20 | 0.12 | 0.013 to 0.017 |
| c3light9: one or two rays | 0.17 to 0.18 | 0.12 | 0.013 to 0.016 |
| **c3light9: four rays, ours** | 0.17 | 0.11 | 0.012 |

- Compare inside a run only: the title's rays gave 0.27 in one and 0.21 in the other. So what this section adds is 0.21 to 0.17; the step from the
  drawn maps to rays is the large one. The card took 25.9 and 25.7 ms with it, 27.2 and 25.8 with the title's.
- **In c3light12 there is no gain:** the same view, hour and measure gave 1.14, 0.89, 0.049 with four rays, 1.18 with two, 1.29 with one and
  1.19, 0.90, 0.047 with the title's one ray, mean and blur (three rounds). Why the edge itself measured six times as rough as in c3light9 is not known; until it
  is, the 0.21 to 0.17 rests on one run.
- The rates by themselves (c3light10): four rays 0.22 with every tile at the full rate and 0.22 at the title's: no difference on this edge. Leaves in the
  wind, which it is for, were not measured apart.
- **Hair** (c3light12): with it and without, people's hair alone changes in the picture; faces stay lit. Seen in close-ups of four people by day; under
  lamps: "The option" above. Each strand is a thin strip in the scene, no hull (`CSGenerateHairVB`): the sunny side's outer strands stay
  lit, what lies under them goes dark. A gap of 0, 1 or 3 cm made no difference on a head close up (c3light18: flicker 0.57 to 0.58).

## Far shadows, and programs with far jumps

- **Small things stay in the scene farther out.** The title leaves a static thing out of its ray-tracing scene where it is seen
  under less than 1.5 degrees (a barrier from 42 m on), while the sun's rays go on, so shadows ended on a circle around the
  player. `larp-hle` `rtscene.rs` takes 0.5 degrees, in steps that leave room in each of the title's four limits (the module's
  comment has them, and where the angles are; the console profile Series S keeps the title's). By turns at the user's own place in the morning (c3light3): 14,101 pixels of
  the picture darker, 155 lighter, the shade of trees and bushes on the far road and verge; 1,600 instances for 987, of 8,192.
  It costs 1.6 ms there (c3light4, two pairs, 25.2 and 25.2 against 23.7 and 23.5). `LARP_RT_ANGLE=<degrees>|off`; a trial: `rtangle=1.5`.
  (Both of these with all five types of static things at 0.5.)
- **Objects, dummies and trees alone take it; lists of plants and batches keep the title's.** With all five, downtown by day had 5,800 things and
  24,600 descriptors for the title's 2,700 and 5,200, some 1,300 dispatches more (one for every far list, `CS_ComputeImposterTransform`), and the
  recording item that fills the scene (title+0x93cd10) grew from 16-20 to 23-29 ms, longer than anything else in the frame. A list passes the cull by its
  own angle, then each of its plants by the trees', so the cost comes only with both. The frame in ms, by turns in one flight by day (c3fpsturn2):

  | At 0.5 degrees | downtown | suburbs-south |
  |---|---|---|
  | all five (first pass, last pass) | 44.6, 44.0 | 48.2, 48.6 |
  | objects and dummies | 38.6 | 44.4 |
  | trees | 35.4 | 42.8 |
  | lists and batches | 38.7 | 45.7 |
  | none: the title's | 38.3 | 44.5 |

  The three kept together: 40.5 for 45.0 downtown (c3fpsturn3, one pass each; 3,400 things, 10,800 descriptors). Which types: a trial's `rttypes=`, a bit
  each (7 is ours, 31 all). What the picture loses is the shade of small far lists of plants, not compared in a picture yet.
  The room for so many: [smoove-ports.md](smoove-ports.md) "The structures' room".
- **Tried, no gain: an angle of 0.5 for vehicles too** (c3light17, live, by turns): the same 39 stand in the scene with the title's angle and
  with ours, 25 of them past 115 m, the farthest at 397 m; no view changed by more than its noise. Taken out.
- **Programs with far jumps.** A program that writes title memory by address, or whose code is not all known, has every copy of
  title memory compared with the title's afterwards ([core3-cpu.md](core3-cpu.md)). A long program leaves a loop by `s_getpc_b64` and
  `s_setpc_b64`, whose aim the translator follows; it counted as unknown code all the same. The traced sun shadows are such: 65 ms of
  the processor's a frame. `larp_shader::gfx10::jumps_away` asks whether an aim is really unknown: of the title's 13 programs with
  far jumps none has one. Proven (c3light3, highway): the PS5 Pro's set 94 to 32 ms, "copying back" 0.0 ms.

## The lanes of one wave

- The lamps' traces work on a tile with one group of 32 lanes. On the console that is one wave in step, so the title's code has no barrier between what
  lanes write to group-shared memory and what they read of each other.
- A PC promises no such order. 559d9f0184e15fe3, 0e64f14fae060d04 and 96ccb14ef981fd85 meet at a barrier first; 002e93a6cc2aa355 and
  dbdbf36298727135 pass the tile's place as a wave's value (C3LIGHT; after LMB-Smoove 1.0.0, GPL-3.0-or-later).
- **No fix of a fault seen:** on our card no lane read too early without it (0 of 292,301 tiles, c3light17), and the picture is the same with and
  without (tiles that step 0.13 and 0.23 of 10,000 with, 0.33 and 0.18 without). The barrier stays because the language asks for it. The bounced light's
  seven translated programs of this kind (39f0e9ae, 66d8f8f6, 5053352a, cf766305, 3b4f6eb5, 5ed77e9e, 2696f331) are left as they are.

## The lamps' rays

- With the lamps' traced shadows at Low, our default, 559d9f0184e15fe3 sends one ray for every second pixel, to a point of the lamp's disc that
  is another each frame; the pixel beside takes its neighbours' yes or no. No earlier frame has a part in it, so Ray Reconstruction alone evens the
  noise out, and while things move it has little to do that with.
- **The change** (C3LIGHT): four rays a traced pixel, the title's point turned round the disc's centre by quarters, and the pixel beside takes the
  neighbours' shares. By count (a straight edge across the disc) a pixel then strays from its mean by 0.16 for 0.46, where a third of the disc is lit.
  About 160 tiles a dispatch take this way (c3light17), so some 20,000 rays for 5,000.
- `LAMP_RAYS` in the file, 1 to 4; 1 is the title's. **Not seen in the game yet:** `agents/shadows.py` of the line compares the two in motion.
- Above Low six other programs run in its place, by the title's own rates. LMB-Smoove 1.0.0 gives those four rays where neighbours disagree and
  leaves this one as the title has it.

## The checkerboard and the jitter

- The title's checkerboards (the lamps' rays, the masks, the bounced light's `_CB` programs) turn with the frame's number, and it draws a fading object
  on 1, 2 or 3 pixels of each 2 x 2, by four tables (0x146500dc0) it takes by the frame's number modulo 4 (0x144e58060; all ten masks within three
  frames, c3rain3; 1,700 to 10,000 such draws a second, c3light18). The object's depth, motion and guides are of the same pixels.
- **The title's jitter does not come from us.** A byte of its upscaler (image+0x7b98f51, 1 as it is made) has 0x1428ef560 work it out: phase `n` of
  the 32 lies at the rest of `0.7549 n + 0.5` across and `0.5698 n + 0.5` down. Four steps of the first make 3.0195: every fourth frame lies in one
  place across but for 0.02 of a pixel. A pixel thus sees a fading object only from there, up to 0.42 of a pixel from the middle on average, so by
  arithmetic the pattern stands. Read in c3light21: with the byte left at 1 our order of the phases was never asked for.
- With the byte at 0 the title asks FidelityFX, here us, and Halton's numbers have the same fault by twos and by fours: every second one lies in the
  left half of the pixel, every fourth in one quarter of its width (0.39 from the middle).
- **The change** (C3LIGHT, `larp-gpu` `jitter.rs`, the byte by `larp-hle` `rrtitle.rs` `own_jitter`): under Ray Reconstruction each four of phases begins at another of its own (`fours`), so every second and
  every fourth frame meets the whole pixel (means within 0.05 of the middle). Before it the two of a pair changed places (`pairs`: both halves, two
  quarters). All 32 phases still come once a round. An odd count would not do: the halves would change sides once a round, a pulse of its own.
- `LARP_RR_JITTER=title`: the title's own series; `pairs`; `alternate:<seconds>`: by turns, with a line at each; a trial's `jitter` = 0, 1, 2 for the three.
- **In the picture** (c3light22, by turns twice): the standing dots the arithmetic speaks of are not to be seen with either order; the worst tiles are paving
  joints and leaves. The dots' own figure on palms 2.399, 2.360 with the title's and 2.336, 2.291 with `fours`, on a street no gain. What it does move is
  slow boiling on a street at night: 0.252, 0.260 to 0.201, 0.203 of 255; by day the same. Kept for that.
- The noise does not repeat with the jitter: the lamps' rays and the sun's take a hash of the frame, the masks a round of 64 frames.

## The sun's drawn maps in motion

- The title moves each cascade in steps of four of its texels, by the map's size in that frame (0x140980150), so a moving camera does not make their
  edges crawl, and nothing of ours touches it. With the sun's rays at High the screen's own shadow does not come from them; fog, glass, particles
  and the light's probes still do.
- **Half maps.** Once a frame it decides whether they have half their side (0x143282450; the byte 0x1484dda01, 1: half), which moves the grid. By a
  level: 4 by day in the open, 3 or 2 around sunrise and sunset, at night and inside.
  - With ray tracing on every level below 4 has half maps: a change at a doorway or at sunset, not from frame to frame.
  - With it off, level 2 has them inside only while the openings to the outside cover less than 15 % of the picture (0x1432905b0), with no margin
    between on and off. So it can turn from frame to frame by day in a room with a window. Read in the code, not seen in a run.
  - Measured in the open at 17:30, ray tracing on (c3light20): half in 0 of 160 looks.
- `larp-hle` `sunmaps.rs` counts it in every frame: `c3light sun maps:` every 5 s, `changes=` the title's turns, `given_changes=` those the maps
  got. `LARP_SUN_MAPS=full` keeps them whole, `alternate:<s>` by turns, `title` (if not named) leaves them. Both sizes exist anyway, so whole
  maps cost no memory: at most 6.3 M more depth texels a frame. Not `full` by itself until a run shows `changes` above 0.

## The player's headlights

- A lamp's shadow map at `local_shadow_quality` high: 2048, 1024, 512 or 256 a side; of the maps drawn in a frame at most 2, 10
  and 8 of the first three, 16 lights in all. 86 of the 88 headlight records carry flag 0x200000, which keeps a light out of the
  two larger sizes: 14 cm a texel at 30 m.
- The title takes the flag off for the player's own car (0x14014b4ac) only while bytes +0x18d, +0x190 and +0x1cf of its light
  settings are 1; the last two need the traced shadows of the sun or the lamps above Low, so with our default the title does it by
  itself. `larp-hle` `headlights.rs` (C3LIGHT) does it with the drawn sun too (ray tracing off, or one of those three presets): a stub at
  the first of the three jumps (0x14014b48c). `LARP_HEADLIGHTS=off`: the title's rule; a trial: `headlights=0|1`.
- Proven by turns (c3light3, a hedge's shadow on a wall 25 m from the car): 512 texels a side by the title's rule, a smeared band
  with streaks; 2048 with ours, the leaves' outline. Three street lamps get 1024 for 2048 then (`lost_large`).
- `c3light headlights:` every 5 s: level and map of each headlight, both gates, who holds the largest maps, which lamp lost one.
- **Never a frame behind.** `FUN_141518430` makes a map's matrix from the light as the same frame lists it, and a light that casts by
  flag 0x4000000 (a headlight does) gives its kept map back every frame, so it is drawn anew or not at all. Only a lamp that stands still keeps one.
- What may turn from frame to frame is the size: `FUN_140117ab0` takes 2048 above a weight of 0.75 and 1024 above 0.5, with no margin. The
  line counts that in every frame: `level_turns`, a headlight's `head_turns`, one that had no map for up to 30 frames `head_blinks`, and
  `last_turn` with the levels and the weight. Not seen in a run yet.

## The masks' checkerboard

- With the traced lamp shadows off the title makes the masks of all lamps and headlights for every second pixel
  (`CS_GenerateShadowMasks_Checkerboard_NoHair` 5cf00dc39042edaf, and hair's in full, 0a5ecfee6b79e13b). The other pixel of a pair
  takes the neighbour of its 8x8 tile that is nearest in depth, and which of the two is worked out turns every frame. One 3x3
  filter follows (0ea6fac38d096770), with no earlier frame.
- **Tried without gain:** masks for every pixel (`CS_GenerateShadowMasks` bc76c37f9fa3672b by the two numbers at 0x141428b62). By turns in
  c3light3 and c3light4 neither the ground in a headlight's beam (grain 3.69 against 3.57 and 3.67), nor a hedge's shadow, nor a balcony's
  underside changed. Taken out again.

## The grain in narrow edges

- A soft edge a few pixels wide keeps some grain that stands still. Along the table lamp's edge over 29 frames (c3lamp6): 0.164 in one
  frame, 0.087 in their mean. The title's own scheme (its noise table, one ray in 8 or 16 frames, a history of 3),
  simulated for such an edge, leaves 0.151 and 0.073: most of it is the title's design.
- Not the cause: the noise table (each pixel meets 8 of 8 steps, c3lamp5), the tiles' motion flag (not set there).

## Where the fix comes from

Found by others first and read again here in the title's code (all GPL-3.0):

- that the byte needs another layout, and where eb9a and e6ac make it: larpcity/larp
  [PR #3096](https://github.com/larpcity/larp/pull/3096) (eipastel);
- the visibility itself instead of its root, the one ballot, the denoisers' mean: zeldapkmn/larp-RT, commit 60d5d4a16;
- eb9a's wave rule: also in DropItLikeItsHot 1.3.2.

Ours: the history counted down, one header for all twelve replacements, the test, the measurements.
