# What larp-more-better has that core 3 took (frame time and picture)

git.gtahub.st/larp-more-better/larp-more-better v0.8.1, read against our main ed50d2a. A sibling fork of larp,
GPL-3.0-or-later as ours; each port names it in its module. Most of its frame-time modules (texture heaps, copy slabs, view
stages, heap pass ahead, fed heap, table fills, streamed finals) are in our tree already, from the same upstream or through
[dropit-ports.md](dropit-ports.md). What was new and is ported:

| Port | What it does | Switch | Judged |
|---|---|---|---|
| Inline TLS loads | The title's thread-block reads without the call the loader put there | `LARP_TLS_ELIDE`, `LARP_TLS_KEEP_INDEX` | not judged alone |
| mimalloc | The layer's own allocator (`apps/larp/src/heap.rs`) | `LARP_HEAP=system` for the old one | page faults halved, no frame time shown (below) |
| The cut `lmb` | Its parts, below | `LARP_LMB`, the cut `lmb` | each part below |
| Points and slants of the samplers | below | `LARP_LMB` parts `point`, `aniso` | below |
| No darker edges while aiming or at speed | The title's two tests patched out (`larp_hle::lmb`) | `LARP_AIM_VIGNETTE=1` keeps them | patched; not seen in a picture yet |
| No vignette | The title's parameter row (`postfx_vignette_intensity`) renamed and set to 0 | `vignette = off` in settings.ini, `LARP_VIGNETTE` | no difference in daylight; not seen at dusk yet |
| D16 depth bias | Bias in units of the format the title made the pipeline for | `LARP_D16_BIAS=0` | card tests; not reproduced in the game |
| Shader rules | Cube arrays, rounded points, bounded scalar reads | `LARP_CUBE_ARRAYS`, `LARP_ROUNDED_POINTS`, `LARP_BOUNDED_SCALAR_READS` `=0` | card tests; not reproduced in the game |
| Hair in the sun's tiled shadows | Two instructions of the title's (`apps/larp/src/hair.rs`) | `LARP_HAIR_TILE_SHADOWS=off` | card tests; not reproduced in the game |
| Water disturbers' order | `larp_hle::water_order` | `LARP_WATER_DISTURBER_ORDER=0` or `probe` | card tests; not reproduced in the game |

## The cut `lmb`

Bit 31 of the cuts (`LARP_SIXTY_CUTS`), its parts by `LARP_LMB=keep+mips+...`, `all` or `none`; every five seconds the line
`c3lmb:` (`larp_hle::lmb`) says what each did. All are on where neither names any.

- **`keep`** (ours): decompressed blocks that cost only zlib are kept in memory, up to 2 GB with 47 GB of RAM or more, 512 MB with
  23 GB, else none (`LARP_INFLATE_CACHE_MB`); the title reads the same blocks again as it streams back and forth (`kept_hits`,
  `kept_hit_mb`). `crates/larp-hle/src/modules/dstorage/again.rs`.
- **`mips`, `aniso`, `point`, `hold`, `wide`**: textures, the sections below.
- **`awake`** (ours): the title's reading threads at normal priority, below.
- **`occl`**: the occluders' depth picture, below.
- **`fed`, `look`, `meter`** (ours): a draw's look at its tables; not judged alone.
- **`group`, `direct`, `table`** (ours): recording and the ray-tracing structures' builds, below.

## The samplers' second bias

The title gives its samplers a level bias of log2(render / output) - 1 for its FidelityFX upscaler, the Series S's path, which
larp has it take so that DLSS can answer; its Series X path (TAA2) asks for none. The part `mips` takes over the
log2(render / output) and leaves the 1 out (C3LIGHT, `larp_gpu::sampler` `level_bias`): textures are read at the level a
picture drawn at the output's own lines reads, 0 at the output's own size. With the title's own upscaler the number is the player's
`manual_mip_bias` alone and is taken as it is.

With the 1 (from C3LMB to C3LIGHT, -1.538 at 2288x960 for 3440x1440) a road's cross grooves stood at two to a line of the picture, and
curved rings lay on the ground around the player. Proven by turns in one view (run c3light2, highway at night): the rings are there with
the 1 and gone without it. So are the sparks in the light of the player's headlights on that road (c3light4, full beam, two pairs): grain of the
settled picture 4.93 and 4.97 with the 1, 3.57 and 3.67 without, of the first picture after a move 4.27 and 4.56 against 3.33 and 3.40. A part `whole`, which took the 1 at the output's own size too, went with it. What the 1 gave: c3lmb16, near
ground's mean gradient 8.1 without any bias, 13.8 to 14.6 with all of it; a part of that gain was the grooves' own noise.

`LARP_MIP_FINER=<levels>` reads so many levels finer (0.95: as before C3LIGHT); in a trial `mipfiner=0.95`
([live.md](live.md) "A change beside the picture without it").

## Slants and points

`larp_gpu::sampler` `biased`, as the title makes a sampler of the heap (`c3lmb:` line: `slants_1_2_4_8_16`, `slants_16`, `points`).
The title makes all of them (128 at most) again when its upscaler's bias changes (FUN_142475f80); the parts ask it to, so they
turn within a flight.

- **`aniso`**: the title's plain anisotropic samplers read 2 to 8 times along a surface seen at a slant, what the console's card
  could spare; here 16 (larp-more-better's `aniso_16`). 12 of its samplers are such. Comparing, least and greatest ones keep
  theirs, and so do the static ones in shader code. At half the lines nothing changed (c3lmb33); at the output's own size
  (c3lmb39, six passes by turns) the road ahead 10.7 to 11.7, no pass of one kind within the other's range, far, middle and
  near up within them, the frame the same.
- **`point`**: the title writes a point as an anisotropic point with a count of one (FUN_1412b96b0), of which the console reads
  one texel; D3D's anisotropic filter with a count of one mixes the four around it. Such a one is a point now (their
  `point_1x`). 8 of the title's samplers are such; a card test shows both reads.

## Textures keep their levels

The title's streamer gives each texture the level its askers of this frame vote for, and takes levels away the frame the vote
falls, without a look at the room left. In the city the same textures went up and down every 0.3 to 0.6 s with 4.8 of the
pool's 6.5 GB used. The part `hold` (`larp_hle::texkeep`, FUN_144f9a3d0) leaves the list of textures to lower alone while more
than 15 % of the pool's budget is free, does it one frame in eight down to 5 %, and every frame below that. Measured (run c3lmb13, held in both arms, against c3lmb10 and c3lmb12): textures back
at a level left seconds before, 3350 to 3670 per 5 s before, 1430 with it; the frame time does not change. What is left of the
coming and going is textures nobody asks for (`tex_gone`, `tex_new`), which go as ever.

## The streaming budgets

The part `wide`. The title sets its limits for the console (FUN_142479690): 6,236 MiB for all it streams, 1,855 of them for
textures, whatever the card has. `larp_gpu::poolroom` sets the pool's budget every frame from what is held, what the card has
free beyond 4 GB and what the PC has free beyond 8 GB of memory and 4 GB of commit; at most 16 GB, never under the title's own,
and down again as either runs short (`--stream-budget` leaves it as asked). Texture levels lie on the card alone, so they count
only against the card. The ten categories share what is added. When the budget falls the title thins by its own rule: the
pool's figure is never set under what is held, where the title retried refused loads tens of thousands of times a frame.

A frame's texture job may also take four times the textures (128, 512 and 1,024 of FUN_143bdd9b0), and driving at 28 m/s or
more no longer keeps textures at their second or lowest level (FUN_144fcab50; not met in the bench, `fast_cut=0`). A job's room
is held under 2 GB, its pages being counted in 32 bits (larp-more-better's clamp).

Measured (run c3lmb27, suburbs-south, six passes by turns, the user's settings): the budget went from 6,539 to 9,328 MB
(`pool_of_mb`), the textures held from 5.4 to 6.2 GB, textures lowered from 500 to 2,560 per 5 s to none (`tex_lowered`), new
textures left waiting a frame after a landing from 440 to 1,475 to 5 to 100 (`new_left`); 17.5 GB of the card stayed free.
Frame -0.94 ms, 99th percentile -4.6 ms, both inside the noise. With only the job limits (c3lmb25, c3lmb26: the budget did not
rise) the picture after a landing turned sharp no sooner, and with the budget neither: that wait is the next section's.

## The reading threads

The part `awake` (`larp_hle::loads`). Three of the title's threads carry a load: the one that hands reads to DirectStorage
and sees them end (FUN_142a8b060, its loop FUN_142a8b840), the one that finishes them (FUN_142a8b700) and the loader
(0x142592c40). The title's thread table gives the first two the idle priority and the loader below normal; on the console
they have their own processors. Here every processor is full with threads above them. The part runs the three at normal, never
above, and gives the title's own priority back where it is off (`docs/decisions.md` "Safety of the PC").

Measured (run c3lmb29, suburbs-south, six passes by turns, the user's settings, per 5 s, off and on):
- `read_late_ms`, the time the reading thread came round over 5 ms late: 3,297 and 425; the longest wait 268 and 34 ms. Windows'
  own thread states, sampled ten times a second, say the same: it stood ready without a processor 60 % of the time and 10 %.
- A load waits for its read (state 4) 119 and 60 ms, for its memory (state 2) 41 and 21 ms.
- After a landing the road and the kerb are sharp at 1.1 s in pass 6 and 2.6 s in pass 5, the shop's front at 3.2 s and after
  4.1 s. The frame does not change (-0.04 ms, [-0.71..+0.61]). Shots clean.

What does not hold the loads back, each tried or measured here:
- **How many are open.** 1,024 at once in place of the title's 512 (c3lmb28): as many made per 5 s, each only waited longer.
- **The title's eight read batches.** All eight were on their way for 3 to 5 ms of every 5 s; the mean is 0.3 to 0.4.
- **The storage workers.** They are busy 5 to 15 % of their time and wait for a processor 1 to 5 %.

## Structure builds and recording

- **`group`**: the title gives several recording items one counter to wait for; the heaviest is taken first
  (`larp_gpu::itemorder`), so that the last to end is a light one. The earliest item not begun always keeps a thread
  (dropit-ports.md "From LarpCeption").
- **`direct`**: a call that builds ray-tracing structures names some 300 of them; they are read in place, under one guard,
  not copied out first (`safecopy::named`), and the pieces' table is a reader's lock.
- **`table`**: the table of the bottom levels alive is kept by parts of 1 MB and only the parts that changed are read again
  (`rt::live`; `parts_read` 150,000 to 15,000 per 5 s, `check=ok` against the whole map).

Measured in the city by turns: `group+direct` -9.88 +-1.43 ms (c3lmb20, before `table`), +0.20 +-1.26 with `table` and the
other parts held on (c3freeze1); `table` -0.78 +-1.64 ms (c3lmb24), so no gain
shown, kept because it does the same with a tenth of the reads.

## The render's size

Where the settings name no size (`upscaler_mode = default`), `larp_gpu::dlss::default_scale` gives DLSS its Quality, two thirds
of each side (2288x960 at 3440x1440), on a card with 20 GB or more, and half on another; FSR gets the whole there. A size named
in the settings stays. The owner, 2026-12-22: a lower render is fine if the picture enlarged to 3440x1440 is good.

Measured at 3440x1440, suburbs-south, each setting in two passes or more (runs c3dlss2, c3dlss3; `LARP_DLSS_TURNS`):

| Render, model | Still: fine detail against native K of more pixels | Moving: detail near | Card busy, ms |
|---|---|---|---|
| native, K | 0.912 | 11.4 | 30.6 |
| native, M | 0.906 | 18.9 | 32.0 |
| 0.75, M | 0.900, 0.899 | 15.5, 15.8 | 28.7, 29.6 |
| **0.667, M** | 0.892, 0.888 | 14.0, 14.3 | 28.2, 30.0 |
| 0.667, K | 0.884 | 10.6 | 28.1 |
| 0.58, M | 0.873 | 13.0 | 28.2 |
| 0.5, M | 0.852 | 11.8 | 27.9 |

- **No size changes the frame there**: 18.6 to 20.3 fps for all, in no order; the processor holds it. Where the processor is lighter
  (Key Lento, c3lmb38) native costs 0.7 fps against half, the card busy 79 % against 70 %.
- **0.75 or 0.667**: 0.75 is a little sharper, but more of the road's grain switches on ahead of the camera: tiles that turn sharp
  at once, of 1,000 a metre, 8.0 against 4.8 (c3dlss3; with L 8.6 against 4.7; c3dlss2 has the same order). It is so on the whole
  road and in four of six parts of the way. Why 0.75 is worse than both its neighbours is open.
- 4296x1800 brought down to the screen (c3dlss1) keeps more, from more pixels: 0.667 M 0.929 against 0.892, or 0.906 against 0.892
  beside the native picture of 3440x1440.

### The model

`PRESETS` names M for each mode but Ultra Performance (L). K, NVIDIA's default for DLAA, Quality and Balanced, smears the road's
grain into blotches while the camera moves, at native too; M keeps it. The part of the grain that lasts from picture to picture is
3.5 against K's 2.7 at native; at 0.667 3.0 against 2.7, within the spread of the passes. The price: with K nothing turns sharp along the way, for it is soft all along; with
M the grain comes in ahead of the camera, faint at full size on the screen. L gives M's picture at M's card time at 0.667 and
0.75 (c3dlss3), and is dearer at native (33.4 ms against K's 30.8, c3dlss1). `LARP_DLSS_PRESET=<letter>` sets one model for all.

Changed while the world runs, the reset leaves draws that name buffers the title let go: ERROR `memory the GPU owns: an ask
answered by a window` within a second of each change, 19 in that run and 17 in the user's play of 2026-12-15. Fixed by C3OPEN:
they were the title's own tables, not draws ([card-memory.md](card-memory.md) "Views of released buffers"); three changes in c3open11 gave none.

## Built from a profile

`probes\Build.ps1 -Collect` builds an exe that counts what runs; one flight of it (now c4pgo2: suburbs-south and Key Lento, two
passes each), `-Merge`, and `-Fast` builds by `<deps>\pgo\larp.profdata`, with link-time optimisation over everything, one
codegen unit and x86-64-v3. Functions changed after the flight are built as without it: collect again after big changes.

A function is known by its crate's id, which cargo makes from the crate's version, features, dependencies and `--target`. Both
builds therefore take `--target` and the same features (the collecting one is told by `--cfg larp_pgo`), and `-Fast` ends with a
line a crate (`probes\pgo_ids.py`): `known`, or `OTHER ID`, which gets nothing of the profile. Until 2026-12-22 no crate of ours was
known, so the play build and v2026.12.22 have none of it ([v9-ports.md](v9-ports.md)). A new dependency changes the id too.

The counts are written every 20 s, since the title's end skips LLVM's own write, and a write adds the file to the counters first. Until
2026-12-27 they were not set back to 0 after it, so every write doubled all that was counted before: what ran as the game started weighed 2^20
times and more what ran in play, and the builds from such profiles were laid out for the start. In the profile of c3spotpgo the loader and the
shader translation had 68 % of all counts and larp-gpu 11 %, with 14 of its functions for draws counted as hot; in that of c4pgo2 8 %, 57 % and 91.
`-Merge` prints the greatest counts and refuses a profile with more than 10^13 in one place, leaving the one before as it was.

## Against main

Run c3lmb37: main ed50d2a (with the benchmark that follows its camera) and this branch, in mirrored order, three passes each, the
user's settings, suburbs-south; the branch also at main's object distance and render size. Moving (each segment's first 2 s
left out, the camera's jump):

| | main | the branch | the branch, lod 1 and half the lines |
|---|---|---|---|
| fps, 1% low, 0.1% low | 17.5, 10.7, 10.2 | 17.9, 10.3, 9.4 | 22.5, 12.8, 11.7 |
| draws a frame | 11,000 | 16,300 | 11,100 |
| detail far, middle, road ahead, near | 15.2, 10.9, 7.0, 6.5 | 22.8, 15.8, 11.4, 11.3 | 16.0, 12.6, 10.8, 12.0 |
| tiles that turn sharp at once, a metre | 10.6 | -0.8 | 3.8 |

The branch's code takes 12.4 ms off main's frame; the doubled distance and the native render spend it. After the camera's jump
the first 2 s hold frames up to 138 ms (main 89).

## Steps along the way

The user (2026-12-21): in the benchmark's flight everything is of low quality, then jumps to a better one every so many metres.
Read with `pops.py` and `steps.py` ([picture-meters.md](picture-meters.md) "Quality that pops in along the way"):

- **The benchmark's own steps.** The world streamed around the parked player, then in hops of up to 133 m; now around the camera
  at every step ([benchmark-flight.md](benchmark-flight.md) "The world follows the camera"). In play the title does so itself.
- **The render's size.** With the focus following, surfaces far off, in the middle and near keep their sharpness from metre to
  metre; only the road ahead gains, 0.16 to 0.18 doublings of its detail every 2.7 m, evenly. A made road without fault, drawn
  at half the lines and enlarged, reads 0.16 in the same meter, and 0.09 drawn at all of them: it is the upscaler's input,
  not something that comes late.
- **Not the textures' levels.** Asked for at twice and four times the title's size (parts `tex`, `fit`, taken out): the road's
  gain 0.178 [0.172, 0.187] without and 0.167 [0.158, 0.183] with (c3lmb32). Nor the samplers' slants at half the lines: 0.165
  and 0.162 (c3lmb33).
- Read in the code and not the cause: the pool's pressure scale of the texture sizes (FUN_145497190, 0x14712932C) stays 1, its
  switch 0x147129388 is only ever written 0; an object's own levels fade over by a dither.

## Object distance

`lod_scale` is 2 by default (the user, 2026-12-21). A session's start and end write the world's own scale (title+0xA15E200) again, so `larp_hle::lmb` puts the
option's value back every frame (`lod_again`). By turns, 1 against 2: in the city 41.3 and 47.4 ms (c3lmb8, `LARP_LMB=none`), at suburbs-south by day in a dev
build 42.7 and 58.3 (c3hunt25), some 5 of it there by [the order of recording](enginehook-ports.md), which also says where the rest goes. Compare them with every
part held, `LARP_LMB_HELD=all` beside `LARP_SET_TURNS=lod_scale=1` and the cuts `now,now+-lmb`, or by `g.setting("lod_scale", 1)` in a live run. `LARP_SET_TURNS`
alone takes the cut `lmb` out of the arm at 2: c3hunt28's 39.0 and 56.3 ms (release) are the distance and the cut together.

## Far windows at night

The near and first far models use `standard_2lyr_interior`. None of downtown south's 14 second far models has rooms.
In c3hunt9, the bank's glass used plain `standard` (`43e24028d4a1faef`) at scale 1 and rooms (`7bdefdfde461f6e3`) at 2.
`FUN_144fc23a0` updates 24 bytes of power state. Both models' places stay on (`d67c630d`, white, 1.0).
The separate `VS_DistantWindowEmissives` quads fade in over the last 100 m of the first far model and follow the clock.
`FUN_144dd7720` advances `powergrids.zmt` (92,262 places, 3,597 sets, 2,295 day plans). At 23:50, strength times count gives
154 of 2,111 bank windows (none at full), 936 of 4,442 on the stepped tower and 1,303 of 7,173 on the green tower.

Below scale factor s = 1, `FUN_144f2e350` returns R + (L − R) × s metres. On Series X, s is `lod_scale` × 0.5 × `lod_mult`.
At the 660 m camera, two `general_optimizations/stream_focus_*.zmt` areas lower the multiplier (`AIWE_Global_LOD_.8`).
c3hunt70 measured R 337.86, L 1098, 0.5 × 0.8 and 641.92 m. Without the area limit the estimate is 718 m.
At `lod_scale` 2 it is 946 m there. See “Object distance” for cost. [Live](live.md) `g.lights(x,y,metres)` reports loaded
states. The first far models may still receive updates when the second model is on screen.

### Checking lit rooms in a dev build

Set `LARP_LOD_WATCH`, `LARP_LOD_SCRATCH`, `LARP_LOD_MATERIAL` and `LARP_LOD_CENSUS` to 1. Every 150 frames the census
groups children by input table and parent instance, checks resident materials and counts powered rooms lost on the parent.
In c3hunt84 the south view at 23:50 had 9, 6, 9 eligible dictionaries at scales 1, 0.75, 1. The three returning items changed.
For one comparison add `LARP_LOD_PLAN=1`, wait for a checked survey at 1, then `g.trial("lodrooms=8393530")` for the bank.
Check `C3HUNT LOD plan` for complete groups and private night radius edits. Restore with `g.trial("none")`. In 80, bank pixels above 90 rose from 3.14% to 16.13% at scale 1.
Run 87 verified groups of 6, 14 and 9. With `LARP_LOD_AUTO=1`, opt in via `g.trial("lodrooms=1")`. Check complete groups in each window. Run 102 retained only the tower after full detail.
`LARP_LOD_AUDIT=1` also compares live slots with registration in bounded batches. Check wraps, drops and stage sums.
The automatic trial reconciles moved slots with live owners. In c3hunt111 after returning to 0.75 the tower,
cluster and bank kept all 6, 14 and 9 members. A first approach at 0.75 still lacks the child models.

## Local shadows above Low

larp-more-better holds `rt_local_shadows` at Low (their issue #4: the lamps' shadows in squares above it), and so did C3SHAD
here. Fixed since C3LAMP, all levels offered: [lamp-shadows.md](lamp-shadows.md).

## The occluders' depth picture

The title draws its occluders into a small depth picture on the job threads; `larp_hle::occlusion` (part `occl`) does the same
work with AVX2, bit for bit (its test compares the two). Measured in the title (c3lmb10), ns a triangle, title's against ours:
meshes 25.9 and 22.5, large ones 117 and 101, small ones 24.1 and 25.5. No shorter frame shows.

## Freed pages kept

mimalloc gives a free block's pages back to Windows after a second and takes them again, each a fault and 4 KB of zeros. With
47 GB of RAM or more it keeps them (`apps/larp/src/heap.rs`; `LARP_HEAP_KEEP=0` leaves it out, `1` does it anywhere): page
faults 110,000 a second to 51,000 (c3lmb6, c3lmb7), for 1.4 GB more held.

## The driver's background work

NVIDIA's compiler makes shaders again in the background from what it saw of them (`d3dbg` in the sixty line), 30 to 60 ms of
processor time a frame with a fresh exe. `LARP_D3D_BACKGROUND=0` turns it off (`larp_gpu::background`); larp-more-better does
by default. Off gives no shorter frame here ([core3-sixty.md](core3-sixty.md), lever 2), so it stays on.

## Comparing the parts

`LARP_LMB=<parts>` are the parts the cut `lmb` turns on (`Run-Bench -Windows -Cuts "a,a+lmb"`), `LARP_LMB_HELD=<parts>` those on in both arms (`all` for
every one; the line's `held=`, while its `on=` stays the cut's), `LARP_LMB_EVERY=<s>` turns by time for a still view, `LARP_SET_TURNS=<option>=<value>,...`
settings that go with the cut or those turns (each turn is a log line). Two launches compare only in processes of their own: `Run.ps1` sets a run's
variables in the shell it runs in, and the next run from the same shell has them too (c3lmb15 did).

## What is left out

- **Textures asked for by the output's lines or by the samplers' bias (`tex`, `fit`, ours)**: no sharper picture at any distance
  (c3lmb6, c3lmb32), 0.1 GB more held. Taken out.
- **Its rain and weather port**: taken once and reverted (5c28dda), see [core 3's history](../history/core3.md).
- **Fewer unpacking threads (`few`), waking at the descriptors' wait (`desc`), the reverb's silent partitions (`quiet`)**: the
  three together +0.28 ms (c3lmb22). Taken out.
- **Long items first (`long`, ours)**: -0.29 ms (c3lmb21); **structures' instances under one lock (`under`, ours)**: +8.20 ms
  (c3lmb23). Taken out.
- **The spin floor**: ported, run c3lmb1 +0.35 ±0.51 ms, taken out again.
- **Its vignette removal in the composite's constants** (it also flattens the bilateral grid): the title's parameter does it.
- **`LARP_DOF`**: a list of programs and no switch; the trainer's "No blur" stays.
- **Videos nobody sees** (ours): a looping video without sound stood still while no list read its planes. -0.41 +-1.00 ms
  (c3lmb13), and its line read a player the title had let go: run c3lmb15 crashed there. Taken out; the dear video is a broadcast
  with sound, about 0.7 ms of a frame.
- **Unpacking at a lower priority** (`gentle`, ours): -0.76 +-0.82 ms, 1% low 11.0 and 11.1 (c3lmb17). Taken out.
- **Heap fetches ahead** (`ahead`): -0.21 +-0.77 ms (c3lmb12), taken out again.
- **Frame pacing modes `smooth` and `static`**: they even frames out by making each as long as the longer ones.
- **Card-memory trims, the shader-cache trim**: for cards and PCs with less memory than this one's.
