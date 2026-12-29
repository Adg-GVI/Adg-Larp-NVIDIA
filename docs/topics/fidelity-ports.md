# Fidelity's own fixes (C3FIDELITY)

What core 3 took from Fidelity (808squigg, GPL-3.0-or-later; read at `Perftest`, `main` v1.7.2 and `Hustler` on
2026-12-26), what each fault measured here, and what was left out. Its native renderer is not in this line: C4NATIVE has it
from Darner. Every fault was first looked for in a run of ours; one that did not show got no fix.

| Fault | Here | State |
|---|---|---|
| Near things blink out with the camera still | shown (fidstill1) | fixed, on by default |
| Black bars in cutscenes and on the idle camera | the title's own | a setting, `black_bars`, the title's bars by default |
| Dark squares on sunlit roads | the rule was here already (`by_hash/rounded_point_samples.rs`, 52a86f2c41d1882b) | nothing taken; no run of ours shows the rule at work |
| Dark specks on sunlit roads | not visible (fidstill1 against fidquad2) | not taken, on the side branch |
| Black squares under ground decals | not visible (fid3, fidquad2) | not taken, on the side branch |
| Dark boxes where more than 16 lamps meet | the limit is real and met every frame on the highway at night; not visible (fidlamps2) | not taken, on the side branch |
| Thin bright lines break into beads with sharpening on | shown on one of three lines (fidnight1) | fixed: AMD's RCAS in the place of NVIDIA's filter |
| Layers of characters' decorations written to the wrong target or to none | shown (c3loose6) | fixed (C3LOOSE), on by default |

The side branch is `claude/c3fidelity-not-shown` (local, never merged): the ports with their card tests and counters, and the
switches that compare.

## Near things that blink out

`crates/larp-hle/src/nearcorners.rs`. The title draws small near things at their fullest inside an area built (title+0xA1C600)
from the far corners of the view. title+0x55CA220 inverts camera x projection x viewport in f32 for them; at depth 1 the
point's `w` is about 1e-4, so rounding moves the corners from frame to frame with the camera still, and things at the area's
edge drop out for single frames. The eight calls of the build go to ours: the title's function runs, then the far point is
worked out again in f64 from the same matrices. (code nearcorners.rs)

- Measured, in one run with windows in turn (fidstill1, a table in view): the napkin holder, the window's lattice and the
  stickers are missing in 29 to 31 of 44 pictures of the title's windows and in 0 of 47 of ours. Blinking tiles a picture: 54.8
  against 1.5. The title's far corners move by up to 97 to 357 units between two frames of a still camera, ours by at most 9.6
  (fid1, another view: 755 and 7.8).
- `LARP_NEAR_CORNERS=title` leaves the title's; `alternate:<s>` takes turns, ours in even windows.
- Line `near corners:` every 5 s: `still` (pairs of frames of a main view with camera and lens unmoved), `title_moved`, `ours_moved`
  (median and largest), `title_off` (the title's from ours), and a check that the parts are the whole.
- Found by PengVIn (ca1766e), after Fidelity's port of it (9785735).

## Black bars

`crates/larp-hle/src/bars.rs`, F10 > Picture > "Black bars in cutscenes" (`black_bars`; on, the title's bars, by default). The
title works out the bars' height and width in one function (its only call at title+0x1914664, the two sizes at
title+0x98C16D8), and what is drawn goes by the two: the black quads, the scissor of the scene's passes, the HUD's place. With
the setting off ours writes 0 over both after each call, one of the title's own values: no bars, the scene fills the screen,
nothing is stretched. (code bars.rs)

- How far the bars are out (title+0x98C16CC) stays the title's: its scripts read it, and so does one state of the interface
  (title+0xCAB720); what that changes on the screen is not known. Films keep their bars, they are in the picture. While the
  title is paused it keeps its numbers, so bars asked back in the pause menu come when the game goes on.
- Another build of the title is left alone (the code is compared first), and the mod menu's own "No black bars" works beside it.
- `LARP_BLACK_BARS=on|off` wins over the file; `LARP_BLACK_BARS_EVERY=<s>`, with the bars off, takes turns in one run. Line
  `black bars:` every 5 s in which the title wanted some: `asked` = `left_out` + `kept` + `zero_already`, the largest sizes the
  title asked for and the largest height given.
- In the game (fidbars1, the idle camera, 10 s in turn): 79 to 80 black rows of 1,440 at the top and at the bottom in each of the
  title's windows, 0 in each of ours; the title asked for 0.0556 of the height and was given 0.0000. The scene fills the screen and
  the HUD stands where it stood. A story cutscene was not played.
- The place was found by DriveLab (MIT) and checked by KLVS and Z-ROX; the setting is after Fidelity-Hustler's `no_letterbox`
  (6068919).

## Sharpening

`crates/larp-gpu/src/sharpen.rs`, F10 > Picture > "Upscaler sharpening" (off by default). Under DLSS it is AMD's RCAS
(`sharpen/rcas.hlsl`, MIT) since 2026-12-27; it was NVIDIA Image Scaling (NIS) before. FSR has its own.

- **The fault** (fidnight1: 22:00, strength 1, one still view, windows of 5 s in turn). `broken` is how much a painted line's
  brightest texel, and the dark rim beside it, change within the length of one bead; the paint's own grain is in it:

  | Line | not sharpened | NIS at 0.2 | NIS at 1 | RCAS at 1 |
  |---|---|---|---|---|
  | white, across the road | 23.0 | 28.5 | **50.0** | 27.1 |
  | white, the stop line | 19.7 | 19.4 | 23.7 | 21.2 |
  | yellow, faint | 3.8 | 3.8 | 4.0 | 5.5 |

  Only the first is broken, and there the picture shows it: bright pieces with black rims. RCAS leaves it whole while its edge is
  1.55 times as steep; a NIS as sharp as that would add 21.0, RCAS adds 4.0.
- **The cause**: NIS's limits are absolute. It does most below a light of 1.1, where a night's road stands (EV about 0), and draws
  rims round a thin line; where the line is not quite level they come and go from column to column. By day it does less: in the
  card test the line's brightest column is 1.11 to 1.63 times its darkest, at night 1.93 to 2.47 times, with RCAS at most 1.03.
- **Whose**: RCAS and its damping of noise are AMD's. The hold (what comes out stays near the darkest and brightest of the five
  texels), the even scale of the strength, the root of the light and that only brightness changes are Fidelity-Hustler's (accd9dc).
  Ours is what light is measured against, the brightest of its own five texels, so a strength does the same at any hour.
- The run's line: `sharpening: AMD's RCAS on DLSS's picture` with the size and the strength; the pass's time among the card's
  zones is `layer: RCAS sharpening of DLSS's picture`. (test sharpen::tests, on the card)

## Color exports

`color_output` in `crates/larp-shader/src/emit/mod.rs`. The console's compiler numbers a pixel program's color exports 0, 1, 2 ..
over the targets the program declares, without gaps; `CB_SHADER_MASK` says which targets those are. So export `n` belongs to the
`n`-th declared target. Taken as target `n`, a program that declares targets 0, 2 and 4 wrote its second value nowhere and its
third to target 2. 221 of the title's 8,530 pixel programs declare such a gap; those known by name are the blends and bakes of
characters' decorations (skin, makeup, prints on clothes).

- In the game, each pass's targets copied before and after it (`LARP_RECORD_TARGETS=1`; they draw into level 3, 256 x 256):

  | Program, targets declared | By number (c3loose6) | In order (c3loose5, 7) |
  |---|---|---|
  | 280967ad158cee0b: 0, 2, 4 | writes 0 and 2, never 4, in 5 of 5 passes | writes 0, 2 and 4 in 6 of 6 |
  | 22d21ee7c2852275: 0, 1, 2, 4 | writes 0, 1 and 2, never 4, in 1 of 1 | did not run |
  | 0d1575a396dfe513: 0, 2 | did not run | writes 0 and 2 in 2 of 2 |

  No pass wrote a target its program does not declare. By number a face's mask of eyelids and cheeks stood in target 2 and target 4
  stayed cleared; in order target 2 has the layer of the surface, with the eyes and the lips, and target 4 the mask.
- Not looked at: the same character in a picture with and without. Which characters come is the title's choice at each start.
- `LARP_TARGET_ORDER=0` goes by number again. Only the 221 have another cache key; a change of the translator translates all anew.
- Tests: `color_tests` (the numbers), and `color_exports_reach_every_declared_target` (ignored, by hand: all 221 leave a target
  unwritten by number and none in order; 104 programs without a gap come out the same bytes either way).
- Fidelity's translator pointed at it (cb003eb, 4495467); the code is ours.

## The specks, the decals and the lamps: tried, not visible

- **Specks.** D3D12 leaves the implicit mip level undefined where only part of a 2x2 block enters a branch around a sample. The
  card test shows it on an RTX 5090: with coordinates used only behind the branch about 84 % of the samples are at a wrong
  level. With each quad taking the branch together it is 0. In the game it changes no picture: pixels of a million darker by 12
  or more in three sunlit road views, without against with: 101,194 / 100,864, 289,577 / 287,810, 224,372 / 224,397, inside the
  difference between two halves of one form. Fidelity's own commit (f1c99bb) says nobody has seen it in the game. It would
  have up to 24,044 pipelines compiled anew at the next start.
- **Decals.** The tile classifier 0e90505eff274aa4 reads the first lane of 64 where the card's wave has 32, so a tile whose halves
  hold two keys counts as one. It sorts 421 of 35,063 tiles differently (fidquad2). Of 128,500 pixels the decals went
  over, the neighbour fault changed 4, none by a visible step.
- **Lamps.** With `rt_local_shadows` at Medium and up the classifier 2620618869072a85 keeps 16 lamps with a shadow for a tile of
  16 x 16 render pixels; a 17th is in no list and the lighting reads no light of it. At Low, the default, the program does not
  run. At the crossing (-2550, -2998) at 22:00 some 25 of 8,580 tiles have more, in each picture sorted (fidlamps2): in 281 s
  60,897 tiles and 419,234 lamps left out with the fix off, 421,097 lamps and all of them written with it on. The picture does not follow the
  switch: four places, 4 s in turn, dark cells in a picture 69.2 / 67.0, 90.2 / 87.4, 106.8 / 98.4, 153.3 / 152.3 (off / on), and with
  the grid moved half a tile, where a tile's box cannot count, 50.3 / 49.0, 76.1 / 70.8, 104.8 / 99.7, 145.0 / 142.6. In the longest
  view (27 pairs of windows) one cell of 8,580 is brighter by over 3 % with it on, four are darker. Enlarged pictures on both sides
  of eight switches show no box. Not tried: rain, and other places than the highway, downtown and Jason's house.
- If one of them is ever seen in a picture, start from the side branch: the ports, tests and counters are there.

## How to measure

- A still view in turns of a switch: `VICTORY_PROBE_VIEW`, and the switch's own `alternate:<s>` or `cycle:`; the medians of each
  form's pictures against each other, and against the halves of one form for the noise.
- With traffic in the view the pooled states drown in its drift: hold each window against the mean of the two beside it (they are
  in the other state), tile by tile, and swap the states at random for the noise (fidlamps2).
- A switch that changes the translator translates every program anew, and the menu holds the title until the changed pipelines
  are compiled. Two runs with one form each are the way, not a run in turns.
