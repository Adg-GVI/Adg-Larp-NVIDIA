# What LMB-Smoove has that core 3 took, and what not

LMB-Smoove 1.0.0 (GPL-3.0-or-later as ours) is a sibling fork built on larp-more-better 0.8.1, whose own changes are in
[lmb-ports.md](lmb-ports.md). Its changelog numbers its fixes, "steps" here, and marks many as not judged. C3LIGHT held each against
our tree and the title's code (2026-12-28), took what is a fault here too, and tried it by turns inside a run where it could
be (c3light8 to c3light19). A step's code often comes from others by way of LMB-Smoove; each file's head names them.

**Read "Shown" as follows:** "acts" is a counter of ours that moves in the game; only a figure with a run's name is an effect. "Not seen" means
that no run showed the fault or its cure.

## The structures' room

The title gives its ray-tracing structures a fixed memory and a fixed number of builds a frame by `bvh_quality`: 524 MB and 384 at the
console's level, 734 MB and 1,024 at the finest. A thing that finds no room gets no structure and leaves the scene for that frame, near things
too, and its traced shadow with it: whole pieces of a fence's shadow come and go. Our smaller angle for far things
([lamp-shadows.md](lamp-shadows.md) "Far shadows, and programs with far jumps") puts more into the scene and met the limit more often.

- **The change:** `bvh_quality` is at its finest by default while ray tracing is on (`larp-hle` `settings.rs` `ours`; step 51 of LMB-Smoove goes further, with a
  level and a pool of its own). `settings.ini` or a preset can say otherwise.
- **Shown** (the line `c3light rtscene:`, windows of 5 s): `no_structure` above 0 in 55 of 275 windows in c3light7 (865 things at most) and 43 of
  233 in c3light8 (168 at most), with the memory at 95 % or more of its 524 MB in 91. In c3light9 to 12 in none of 235, 299, 285 and 269, the memory
  never at 95 % of its 734 MB, the angle at our 0.5 degrees in nearly all.
- **Cost:** up to 210 MB of the card's memory; no frame time that shows (downtown 40.3 ms at `high`, 41.2 at ultra, c3fpsturn1).

## The speed of a thing just made

The title makes a thing's drawable anew at each change of its level of detail and stores the thing's whole place on the map as its speed of that frame
(title+0x8fbd8). A thing that stands still is not taken over again, so the word stays, and the traced sun gives up its smoothing where what casts
the shadow moves. While Ray Reconstruction takes the frame that smoothing is left out anyway, and the shadow does not change ("Does not apply here", 32).

## Taken

| Step | What | Switch | Shown |
|---|---|---|---|
| 4 | Leaves and fences by their texture in the sun's rays; the sun's tiles at the full rate | `LARP_SUN_FULL_RATE=0` | no difference on an edge (c3light10); leaves not measured apart |
| 6 | The sun by four rays a pixel, unsmoothed for Ray Reconstruction | `LARP_SUN_RAYS`, `LARP_SUN_RR=0` | an edge 0.21 to 0.17 in c3light9, no gain in c3light12: [lamp-shadows.md](lamp-shadows.md) "The sun by rays" |
| 7 | Hair in the lamps' rays, above Low, our default since | `LARP_HAIR_LAMP_SHADOWS=off` | three heads' shadows (c3light47, 49; [lamp-shadows.md](lamp-shadows.md) "The option") |
| 11 | Hair in the sun's rays | `LARP_HAIR_SUN_SHADOWS=off` | people's hair alone changes (c3light12) |
| 8, the phone | The picture's brightness jumped as the phone comes and goes: the title drops the exposure's history for 3 frames (PengVIn, by way of Fidelity) | `LARP_PHONE_EYE=0`, trial `phoneeye` | the largest step of the picture's light 3.69, 3.70 to 3.03, 2.94 (c3light18) |
| 26, 62 | The frames in which Ray Reconstruction lost its guides: a dispatch's own G-buffer pass may be up to 2 frames old, 8 if it was bound since the upscaling before (Beer 0.15.5) | `LARP_RR_LATE_GUIDES=0` | dispatches run on the last guides 42 and 140 a run (c3light11, 12) to 1 a run (c3light13, 15 to 18); taken late mostly 0 or 1 in 10 s, 5 at most (c3light15, 16): [ray-reconstruction.md](ray-reconstruction.md) "When it cannot run" |
| 33a | Explosions that could hang the card: the particles' culling (`369cbe906ea72764`) with an end to its loops, 64 groups and 32 views | none | not met: the program ran in none of c3light9, 12, 16, 17 and 18, and no explosion was tried. A test holds the rules to the program's code |
| 33c | A save whose folder another program holds is tried again for up to 1 s (`xgamesave.rs`) | none | not met: its line "game save: waited for another program" in no run |
| 33d, two of three | Crashes over a thing without a model (Kelvaroq, VODKA): it is "not loaded", and it matches no search | `LARP_NO_MODEL=0` | patched, not met: its line `c3light no model:` in no run. The third (title+0x3DE5030) is not taken: what the script needs after it is not known |
| 50 | Small static things (objects, dummies, trees) stay in the ray-tracing scene down to 0.5 degrees, where the title ends at 1.5 | `LARP_RT_ANGLE`, trial `rtangle`; F10 | 14,101 pixels darker (c3light3); 1,600 things for 987 and 1.6 ms (c3light4). Cars too: tried, the same 39 in the scene (c3light17), out: [lamp-shadows.md](lamp-shadows.md) "Far shadows, and programs with far jumps" |
| 51 | The structures' room, by the title's own finest level | `bvh_quality` | things without a structure to 0 (above) |
| 53 | Ray Reconstruction is told of the layer a ray left, water or lacquer, and not of the material below (Suspect) | `LARP_RR_ROUGHGUIDE=0`, trial `roughguide` | no visible difference: another surface for 0.2 % of the rays on a wet road at night, flicker 0.572, 0.555 without and 0.571, 0.566 with it (c3light15). Bumps smaller than a pixel (`=2`): 0.579, off |
| 61 | The bounced light's longer memory (Beer): its floor and fill; its hold until ours took its place | `LARP_GI_STEADY=0` | the strip beside the window 15.2 to 3.1 % in one weather, 15.1 to 13.6 in another (c3light12): [bounced-light.md](bounced-light.md) "The light's memory" |
| 61, from Tequila | In that memory: a thing's motion told at its own place while the view moves (Fidelity). Three more rules of the same file left out | none | small: the light just after a step of the camera 6 to 7 % nearer the settled one (c3light18), the same topic |
| 65 | The scene behind glass seen from under water (Coroq, by way of Fidelity) | `LARP_GLASS_UNDER_WATER=0` | patched; not seen in a picture yet |
| 68 | A texture is kept 10 s after its last request | taken out again | it acted (records ended per 5 s 15 to 35, then 0 to 2) and changed nothing by turns: textures lost and asked for again, medians 1,432 and 1,441 per 5 s (c3light10). It keeps requests in the title's fixed pools, which stop the title when they are empty (step 70) |

**We had already:**

- 5 (the lamps' and the sun's levels run as set), 9 (settings that change in play), 31 (frame generation's queue), 60 (the title's own memory of the light),
  63 (views in use stay), 69 (`poolroom`: [lmb-ports.md](lmb-ports.md) "The streaming budgets") and the lamps' part of 4 (C3LAMP).
- **8, small things blinking:** `nearcorners`, the same find of PengVIn's ([fidelity-ports.md](fidelity-ports.md) "Near things that blink out").
- **30, the picture without the HUD for frame generation:** DLSS's and XeSS's take the title's picture from before its interface is laid over it, with HDR too
  (`hudless=true` in c3hdr5f). FSR's gets none. Theirs does not work yet by its own changelog; nothing of it was tried.
- **34, dark edges with the vignette off:** `vignette = off` sets the title's own parameter to 0 ([lmb-ports.md](lmb-ports.md)). No difference by day; not
  looked at by dusk, and their way, by the composite's constants, was not tried.
- **73, `tree_quality`:** the title's own setting, in F10 and in the presets ([presets.md](presets.md)). Theirs moves the detail of all 801 kinds of trees and plants
  farther out where the title has 403: not ported, not tried.

## Does not apply here

By our own runs:

| Step | Their fault | Why not here |
|---|---|---|
| 3, 52 | Single reflection pixels far too bright; rough surfaces too sharp | On a wet road at night 0.0 sparks of 10,000 pixels with a guard and without (c3light17). A ceiling of 2 leaves 73 % of the light. The guards stay, off: `LARP_RR_FIREFLY`, `LARP_RR_STRAY`, `LARP_RR_RAWROUGH` ([ray-reconstruction.md](ray-reconstruction.md)) |
| 4, the probes of `ultra` | Probes read their depth maps by the wrong number (Legend, by way of Fidelity) | Ported, no gain by turns in c3light10, taken out: [bounced-light.md](bounced-light.md) "The light's memory" |
| 2, the lamps' half | A lamp loses its largest shadow map as the player walks away | By turns in c3light12 each lamp's map has the same size from 6 to 70 m away with their patch and without. In the title's code the step down is only for a lamp that has a close-up map of its own round the player |
| 18 | A near lamp dropped as the title's list of 384 lights is full | 196 and 181 in the list (c3light9, c3light10). The number beside it, taken for those waiting, reads 384 also with none listed, so it proves nothing |
| 28 | Hair in another's colour for a frame: its colour tables' copy reads the buffer at the submission | 0 of 1,068 tables had other rows in their buffer by then (c3light18). Ported and measured, 0.6 ms a frame; taken out |
| 29, its picture | What is no number, below 0 or past the format's end goes into Ray Reconstruction's history | Ported; 0 pixels to put right in every evaluation (c3light21). Taken out |
| 32, first part | A fence's shadow is grain while the camera moves (above; manupa14's pull request 578 of larp-more-better) | Ported; it acted on 10,335 things, and the shadow's grain stayed: 4.373, 4.317, 4.324 of 255 with the title's word, 4.326, 4.324, 4.328 with ours (c3light19). Taken out |
| 32, second part | Far plants missing for a frame, as the halves of a culling group do not wait for each other (manupa14's pull request 571) | Ported; 138.7 million groups ran with the wait. Tiles that blink for a picture or two, per 1,000: 0.013, 0.009 with it, 0.009, 0.008 without (c3light17). Taken out |
| 33b | The compute queue reads constants of an earlier lifetime | Ported; its counter stayed at 0 pages in c3light9 and 10; taken out |
| 54 | Dispatches of more than 65,535 groups lose the rest | The title does ask for up to 131,072 (c3light9). The card runs them all: 131,072 of 131,072 in a card test. D3D12 promises nothing above the limit; another maker's card may differ |
| 55 | Car paint too bright for a frame: a read past a table of one row gives what lies behind it, on the console 0 (Beer) | Ported; up to 1.2 million tables in 5 s. In traffic at noon the fault was never seen: largest jumps 0.513, 0.705 with it, 0.789, 0.636 without, for about 0.6 ms of the card (c3light19). Taken out |
| 56 | The lamps' checkerboard writes both values of a pair to one place | True of the program (`559d9f0184e15fe3`), but only in its branch for one byte a pixel. That branch is for `rt_local_shadows` above Low, and there the title runs six other programs in its place (from the code, `FUN_140cd0da0` and `FUN_141429220`; at Low it ran in 252 of 293 lines of c3light11, always packed) |
| 64 | Volume textures from a later level keep the depth of the first | None begins at a later level: 0 in c3light15 to 18. The depth goes down with the level all the same (`resource.rs` `placed_desc_from`); the counter is out |
| 78 | The light's memory between a short and a long one | Step 61 has the long one without the trails |
| 79 | The store of material constants, 18 MiB, runs full in crowded places | 5.5 to 5.9 MiB in use (c3light9 to 12), on streets; the strip club, where they met it, was not visited |

From the code alone:

- **The title has no such fault, or theirs was made by another of their steps:** 12, 57, 59, 71.
- **Lamps:** 1 (they invent lights where we read the title's own far lamps), 20, 25, 35 and the "2.5 m reach" (shadows for lamps the title gives none), 66 (only above our
  default Low), 36 (a tile's lamps past the sixteenth: 25 of 8,580 tiles, not visible, [fidelity-ports.md](fidelity-ports.md)).
- **Textures and trees:** 58 (tried in c3lmb6 and c3lmb32 without gain), 17 (their descriptor pool), 75 (did not help them either), 76 (the title's own limit; our
  `lod_scale` is 2 by default), 77 (made for the sharper sampling of their tree).
- **Not in larp:** 27, 80 and 82 (the RenoDX mod), 45 and 47 (belong to 43), the Graphics tab of 26.

## Left open

- **29, first part:** samples brighter than their format holds become black patches in glass and reflections. Not looked for in a run.
- **43:** sixteen speakers for headphones with DTS Headphone:X, Dolby Atmos or Windows Sonic.
- **70:** more room in the title's pools of texture requests, which stops the game when one is empty. It is a precondition of keeping requests longer; step 68, which did
  that here, is out again. Read in a busy street (c3light46): 14,635 of 56,000 requests, 28,215 of 40,000 textures, 39,681 of 104,000 levels. Not needed.
- **74 (67, 72):** textures of buildings and roads asked for from farther out. Tried live without a build (c3light46), every thing from any distance and levels four times as far:
  900 more requests, 1,000 more levels, and fine detail as beside it (a street 4.71, 4.46 for the title's 4.50 to 4.76; towers 3.28, 3.15 for 3.03 to 3.17). Not written.
- **Not tried in the game:** 33a, 33c, 33d and 65.
