# Grain, shimmer and boiling

What made the picture noisy in our layer, by cause, and how each is measured (C3LIGHT, 2026-12-29). The console shows none of it. The user's own list
was grainy lit walls at night, sparks on the road, flickering light on water and boiling shadows.

## Measuring it

- **Hold the world** (`g.hold()`): cars, people and wind stand, and every change left between pictures is noise. With the world running, palms and
  traffic cover it: tiles changed by 4.2 to 5.5 % with every version of the light's memory alike.
- Two figures: the change of single pixels from picture to picture (grain), and the change of tiles of 8 x 8 over seconds against their light (boiling).
- **Grain that stands still is another thing.** It hides from both figures: nothing changes from picture to picture. Take the mean of 16 pictures and measure each pixel
  against its four neighbours; then turn the camera half a degree: what stays at its place on the screen is no surface (c3light25 to 27).
- Always by turns, twice, and look at the picture enlarged: a fix of ours for the water lowered the count of jumps and made the water itself grainy.

## The causes

| Cause | Where it showed | State |
|---|---|---|
| The title's dither laid twice | a net over sky, dark walls and shadows | fixed, below |
| Bounced light at `ultra`, our default from C3NIGHT on | speckle and hot spots on lit balconies, smears on shaded posts | the title's `medium` again ([bounced-light.md](bounced-light.md)) |
| The light's memory held a pixel until its light had doubled | hard-edged patches after a change of light | gradual now ([bounced-light.md](bounced-light.md) "The light's memory") |
| Nets and fences are kept or cut by lot for each pixel where their holes are smaller than one | dots in far netting, with DLSS and more with Ray Reconstruction | fixed, below |
| Leaves stand within their fade by lot at any distance | leaves that shimmer against the sky | less by a fifth, below |
| The bounced light's last step draws lots for each pixel, eight draws for ever | grain that stands still on lit walls and ceilings at night, over their own cracks and stains | fixed ([bounced-light.md](bounced-light.md) "The gather's draws") |

**Palms and bushes:** with the world held, palms change from picture to picture by 0.78 of 255, the dither alone. Their shimmer needs movement, so
measure it with the world running and a camera that stands still.

**Leaves and their motion** (C3LIGHT, 2026-12-29).
The upscaler looks a pixel up in the last picture by its motion vector, the difference of two places the mesh program works out.

- **The title leaves the wind out of some of them.** 49 mesh programs move this frame's swayed place by the last frame's matrices, so with the camera
  still a leaf in the wind has a vector of zero: 21 of the 33 for plants without bones (`MS_VS_PropFoliageDeferred` and its kin), 28 of other things
  the wind moves (`...TransformD`, `...TransformSkinD`). Its plants with bones, its middle distances and 12 more of the 33 do have the last wind.
- It is an omission, not a rule: the time before (0x60c, beside 0x608 of the frame's constants) and the wind before (the second element, 0x2a8 bytes on,
  of the wind's buffer) are in the very buffers these programs read, and its compute program for the ray tracing's trees (`aff8936db59182b7`) reads both.
- **Fix:** `emit/by_hash/sway.rs` in larp-shader runs the stretch that works the places out a second time, with the time and the wind before, and takes its
  previous place alone. The host's word switches it: a trial's `leafsway=0`; `LARP_LEAF_SWAY=0` leaves the title's programs as they are. Line `leaf sway:`.
- **In the picture** (c3light22, by turns twice, the camera still, the world running): a bush in the wind, its worst tenth of pixels 3.67, 3.86 of 255 without and
  3.09, 3.24 with it, its detail 2.49, 2.21 and 2.45, 2.41. Palms are the same either way: 1.417, 1.437 and 1.435, 1.405. 1 to 11 draws a frame have it.
- **Not among them:** the far trees' pictures (`OctaSLODWind`, `VS_Octa...Wind`), and two things the title has no last frame of: the wind's texture and what
  brushes past a plant; both are this frame's in either place.

**Far netting** (C3LIGHT, 2026-12-29; a tennis court's fence at 100 m, its holes one pixel wide).

- **Cause.** Where a net's holes are smaller than a pixel the title keeps a pixel of it if its cover is above a number drawn by lot, another for every pixel and
  each of 64 frames (`fract(52.98 * fract(0.0671 x + 0.00584 y))`, x and y moved by 5.588 a frame). The console's upscaling averages the dots into a veil. DLSS takes
  what differs from pixel to pixel for detail; Ray Reconstruction does so more. Pinned to the net's own program, `cedd7b38d3be97a1`, by leaving programs out
  (c3light31), and in it to the lot, by putting other draws there (c3light32).
- **The true picture:** the same view at four times the size, averaged down: speckle 2.81 of 255, light 45. The title's own upscaling has 2.98, DLSS 5.87, Ray
  Reconstruction 9.5 to 11.
- **Fix:** the same formula with four other factors is a wave, `fract((0.6 x + y) / 48 + 0.618 n)`: neighbours get nearly the same number, and each pixel all of them
  over the frames. `emit/by_hash/farcut.rs` in larp-shader has where the factors stand in 422 programs, and the lowering takes the wave's if the host's word says
  so (`larp-gpu` `farcut.rs`): with `dlss` and `dlss rr`. A trial's `farcut=<pixels>`, 0 the title's; `LARP_FAR_CUT=0` leaves the programs as they are. Line `far cut:`.
- **Shown** (c3light34, by turns, the world held; of 255): speckle 10.34, 10.33 to 3.23, 3.30; light 57 to 48; a pixel's flicker 1.93, 1.99 to 1.14, 1.15; the whole
  net beats by 0.14 and 0.28 to 0.33. With the camera gliding 6.4 to 4.9 over the strip, under `dlss` 5.7 to 3.5 (c3light33). The rest of that view and of the
  port: flicker up in 0.01 % of the tiles, down in 0.07 %.
- **Only while the camera stands** (C3GLIDE, 2026-12-30). The 422 programs draw more than nets. A lit advert screen on a tower 800 m off, 14 pixels high in the render,
  is cut by the same lot (`ea0f729747a28d27`): smaller than a wave, it was all there or all gone. Held still nothing shows; with the camera rising at 40 m/s and more it
  blinked every third frame. Its jumps from picture to picture, of 255, by the camera's speed: 0.4, 0.8, 2.4, 32.5, 31.9 at 0.5, 6, 20, 40, 80 m/s with waves, 0.3, 0.5,
  0.8, 2.0, 5.3 with the title's lot (blink4). So the waves stay while the picture moves by up to half a pixel a frame, reckoned from the camera for points 100 m off
  (`farcut.rs` `moved`), and are back after 8 still frames; the line says in how many frames the camera moved. A trial's `farcutmoves=<pixels>`.
  - Shown on the same climb by turns (blink5): 27.0, 27.1 as before, 4.1, 2.1 with it. The net held still: speckle 4.46 as before (4.47, 4.44; the title's 13.9, 12.2), and
    its strip's light has no step as the camera stops.
  - The cost: a net keeps the title's dots while one moves, speckle 6.9 to 7.3 for 6.2 at 1 m/s.
  - Turning the camera did not make it blink, at up to 4 degrees a second; why DLSS shows it only on the way is not known.
  - Left on that climb: white lamps on roofs, a few pixels wide, that come and go as they rise from behind a nearer roof, with waves or without.
- **The width:** waves of 24 pixels leave 4.0 to 5.6, of 96 give 2.1 to 3.1 but the net beats by 0.9 to 1.3; one number for all pixels beats by 4.8.
- **Plants keep the lot**, but for less of their fade (below): with waves the palms at the shore flickered by 6.4 for 2.3 (c3light33). So do people, cables, hair, glass, particles, mirrors and shadow maps,
  which were not tried one by one. FSR was not tried and has the title's lot.
- **Ray Reconstruction's models D and E** show the waves as dark bands that move, 20 to 35 of 255 in the worst tiles (c3light37), so with those asked for the title's lot stays.
  A driver too old for model F takes E without saying so; that was not seen.
- **HDR** (c3light38, by turns): speckle 2.45, 2.42 to 2.01, 2.01, no tile worse.
- **No gain** (c3light31, 32): finer or coarser texture levels, the jitter's order, a longer row of draws, Ray Reconstruction's guides averaged over the net, NVIDIA's
  models D and E.

**Leaves that fade** (C3LIGHT, 2026-12-29; the trees round the tennis court at 11:00, the world held).

- **Cause.** Each program of the title's plants keeps a pixel if cover times fade is above the same number by lot. The fade is not only for the moment a plant comes or
  goes: at 30 m 80 % of the leaves' pixels stand somewhere within it, each leaf by its own share, for as long as one stays there. So they come and go every frame.
  Pinned in the five programs at work there, by putting other tests in the lot's place (c3light35): a fixed threshold of a half takes the flicker from 1.37 to 1.09.
- **Fix:** the lot rules only the middle eighth of the fade; above it a leaf is there where its cover is a half or more, below it is gone. It is one instruction, the product
  the lot is held against, in 63 programs (`emit/by_hash/leafcut.rs` in larp-shader; mirrors left out). On with every upscaler. A trial's `leafcut=<times steeper>`, 0 the
  title's; `LARP_LEAF_CUT=0` leaves the programs as they are. Line `leaf cut:`, 42 programs and 194 binds a frame there.
- **Shown** (c3light36, three turns): a leaf's pixel flickers by 1.59, 1.55, 1.56 and with it 1.31, 1.28, 1.21 of 255, its worst twentieth 5.1 to 4.0, its detail 8.2 to 8.3; with the
  title's own upscaling 1.24, 1.22 to 1.11, 1.09 (c3light37). With the camera gliding there is no difference: 5.2 either way, all of it the movement.
- **The rest** is the edge of what is thinner than a pixel. Exposure told to Ray Reconstruction changes nothing, the jitter is told right (turned round: 1.2 to 8.8), models D and
  E have 0.8 for 1.1 but 8 % less detail and the bands above (c3light37). The whole view changes by 0.77 with `dlss rr`, 0.88 with `dlss`, 0.95 with the title's own
  upscaling, whose detail is half (c3light36).

**With HDR, DLSS 5 and indoors** (c3light36 to 38): the night sky changes by 0.67 and has 0.49 standing with `dlss`, with DLSS 5 0.47 and 0.39, in HDR 0.24 and 0.32, in HDR with
DLSS 5 0.30 and 0.28. Adding the title's dither behind DLSS 5 in place of ahead of it gave 0.68 for 0.47 and is out. Six views of Jason's house, noon and night: at most 0.7, no grain
to be seen. FSR was not seen: AMD's upscaler was not on the machine.

**What is left** (c3light22, 23; the world held, so all of it is the renderer's own): ground, walls, shadows and lit surfaces are still. The edges of what is thinner
than a pixel move, palm leaves against a bright sky, railings, far lamps: 3 to 8 of 255 in their worst tiles, 27 of 525 tiles over 5. It is the upscaler's:
0.509, 0.566 with `dlss` and 0.536, 0.629 with `dlss rr`.

**Relief close by** (c3light28, 37; a wall half a metre from the camera, in the sun): 0.6 to 1.0 of 255 at a light of 48 stands still in its shaded bands, seen only when
magnified eight times. The wall's own program (`0c5d534f839c43c2`) stores how deep the relief lies in 8 bits (target 3, x) after a number by lot; without that lot the bands of
the 8 bits show, so it stays as the title has it. Of 1,351 programs none but the wall's own takes the grain away. The title's dust and wet read that depth as well, but without them
the grain is the same to the third digit.

**Frame generation** (c3light23, the screen itself filmed at 2x): the generated pictures are as sharp as the drawn ones, 5.507 to 5.502, and do not
alternate with them, with the camera still and moving.

**Tried, no gain:**

- Ray Reconstruction's responsivity mask on foliage (`DLSSD.ResponsivityMask`, negative where the stencil's low three bits are 3; c3light17). It acted:
  16 to 20 % of the picture was leaves and 18.8 to 23.7 % was steadied. Flicker by turns, palms: 1.658, 1.634 without and 1.768, 1.659 with it; a bush:
  0.982, 0.854 without and 0.851, 0.838 with it, inside its own drift. The smear behind a gliding camera was not better either. Taken out.
- Ray Reconstruction told how each reflection moves (`GBuffer.SpecularMvec`, after Tequila; c3light21). Our reckoning agreed with the title's vectors on 90.3 %
  of the plain surfaces on a wet street and 81.5 % at glass. The first picture off the settled one: 1.33, 1.31 with it and 1.09, 1.19 without (street),
  2.91, 3.08 and 4.21, 2.82 (glass). Taken out: it works that out itself, from the hit distance and the camera.
- What is no number, below 0 or past the format's end taken out of the picture before Ray Reconstruction (after LMB-Smoove; c3light21): 0 pixels to put
  right in every evaluation. Taken out.

## Grain over the whole picture

A net of fine noise over the sky, dark walls and shadows, with DLSS and with Ray Reconstruction alike (C3LIGHT, 2026-12-29).

- **Cause** (one frame recorded whole, c3light15): two passes add the same noise. The tone mapping (`7c649c422f6208e4`) dithers with the title's
  blue noise, a tile of 64 x 64, into a picture of 10 bits; the last copy to the display's 8 bits (`b30b0ce52e51bc0c`) adds the same texels of the same
  tile again. Both strengths stand in one row of the title's constants (384: x, y, z for the first, w for the second), and all four read
  1/255 in the running game, so the noise lies on itself and is twice as strong.
- **Fix:** `shaders/replace/b30b0ce52e51bc0c.pixel.hlsl` adds what the tone mapping has not given yet, here nothing.
- **Shown** (c3light15, an empty piece of night sky, on and off twice; of 255, against each pixel's four neighbours):

  | | changes from picture to picture | stands still |
  |---|---|---|
  | both dithers | 1.37, 1.37 | 0.54, 0.54 |
  | one | 0.72, 0.72 | 0.28, 0.28 |

  With the title's own upscaling it is 0.79 and 0.22, so that is the title's own amount.
- **Open:** with HDR and with DLSS 5 the same rule stands and has not been looked at.

## Without an upscaler of ours

Dots that stand still in the reflections of water and glass with `upscaler=off`, where the title's own upscaling answers (C3LIGHT, 2026-12-29).

- **Cause** (from the code): it draws at two thirds of the output, cut off: 2560 of 3840 on the console, 2293 of 3440 here. The rays for water and glass
  have half of that, 1146, and the programs that lay them over the picture (`441c0b3940ddfa2d`, `1069ceb574bc92ca`) round 2293 / 1146 up: 3 pixels to a
  ray in place of 2, so a pixel looks its ray up in another's place and leaves it out.
- **The change:** `apps/larp/src/own_size.rs` puts the title's size on a grid of 16, as with DLSS and FSR. `LARP_OWN_SIZE=0` leaves it.
- **It acts** (c3light15, c3light18, the line `c3light own size:`): 2288x960 for 2293x960, 2 pixels to a ray for 3.
- **No clear gain:** the dots 1.94, 1.83 with the title's size and 1.78, 1.85 with ours (c3light18).

## Coloured rain drops, violet blotches (C3HUNT, fixed)

- **The fault:** in heavy rain by day the rims of the drops on a car's dark paint saturated green and blue at native settings, 5,700 to 10,700 such
  pixels a still; with Ray Reconstruction and raw reflections violet and blue blotches on dark metal, from the 3rd picture after a cut on.
- **Cause:** our own resolve of the bounced light, [bounced-light.md](bounced-light.md) "The light's memory" (the translucent light at a neighbour).
- **Why it came and went:** what was read by mistake is what the memory held before. With memory of its own that is an older frame's light and shows
  nothing; where the alias pool ([card-memory.md](card-memory.md)) lays the ray hits over it, their numbers are read as colours. How the pool is packed
  changes at a frame reset (a changed setting), so a fresh start showed 5 to 47 such pixels and the same scene after one reset 7,345 to 10,646 (c3hunt32).
- **Fixed** (c3hunt36, by turns in one run, a reset before each count, the pool shared throughout): the drops 7,368, 7,958, 5,740, 8,681 with the old
  resolve, 0, 0, 0 with the new one; the violet 1,261 and 1,292 against 38 and 38.
