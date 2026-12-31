# Bounced light at night: rooms behind windows, flashes and grain

What the title's screen probes do with the light their rays bring, and what of ours is on that way (C3NIGHT, 2026-12-28).
With ray tracing off the stand-ins of [ray-tracing-off.md](ray-tracing-off.md) run instead of some of these programs.

## The way of the light (read in the title's programs, checked on captured frames)

1. A probe stands on each tile of 32 x 32 render pixels, up to four a tile (the row of the title's quality table, below); some 8,600
   at 2288 x 960, with 128 rays each at most. Its light is 8 x 8 directions in an atlas (shared exponent).
   `CS_ScreenProbes_Inject` (6bb493a39685ddcc) writes it, capped only at 65408.
2. `CS_ScreenProbes_RadianceSpatialFilter` (8cb27ccf2d50c606) blends each direction with last frame's and its neighbours'.
3. `CS_FinalGather_*` (16 programs; at night in the city 2dc364df5d3278b8 and 940c2635dc1312f4) gather each pixel's light from the
   probes round it, and write a byte beside it: how far it is to be trusted (bits 0-3) and how near its rays hit (bits 4-6, 7 = far). Ours has no draw of its own for each
   pixel: "The gather's draws" below.
4. `CS_ScreenProbes_TemporalResolve_ReflectiveCaustics` (34fb51b8a0312e82) blends that into the pixel's history with weight 1/N. N is at
   most 15 and the smaller the nearer the rays hit. Ours remembers longer: "The light's memory" below.

## Rooms behind windows

A lit window of a building across the street is one flat pane whose program looks a room up in a cube map (nine hit programs, the
material's bin 220). Two faults of that lookup, both ours to see and only the first ours to have made:

- **The least level was dropped.** A cube read with gradients and a least level (`image_sample_d_cl`) was translated with the gradients'
  level alone. `lower.rs` takes the greater of the two now. Without it the rooms' lamps are single texels many times too bright,
  and the bloom makes a glow of them.
  **That level is the glass's frost** (`7bdefdfde461f6e3`, at 0x2354): only a material whose switch (0x18c of its constants) is 1 takes this lookup,
  others a plain one. The amount is a constant or a mask; the level is at most ten times its square and grows with the room's depth behind the pane, and three
  rooms get 1, 2 and 3 levels less by hand. So lit panes are milky and evenly bright where bare lamps stood before: the largest change to see here.
  From the program; the amounts it reads are not measured, and no picture of the console was compared.
- **A ray is wider than the level it reads.** For its bounced light a ray is as wide as its spread times its length, metres across the
  street. The nine programs take each texture's level by one rule, `log2(2 * length * spread) + 7`: 128 texels a metre, stopped five
  levels short of the last. That fits a wall. A room is 512 texels over some 4 m, most have 128 loaded, and the stop leaves them
  at level 3, so one ray in a thousand reads a lamp's texel and brings a wall across the street half that room's light for one frame: the wall
  flashes. `room_cone.rs` gives the room's lookup the level the same rule asks for, by the width of the cube that is loaded and without the
  stop. The levels keep a room's light, so the mean stays; a narrow ray (a reflection's) reads what it read.


## The title's own levels

`global_illumination_quality` (0 low, 1 medium, 2 high, 3 ultra; the settings block's `0x4a8`) picks a row of the table at
`0x146b4d760` + level x `0x100` (`FUN_145451e10`). Every program that asks for the level asks for the row alone. Low, medium and high
differ little; ultra is another picture:

| Offset | What | low | medium, high | ultra |
|---|---|---|---|---|
| +0x00 | render pixels between two probes | 32 | 32 | 8 |
| +0x04 | probes a tile | 2 | 4 | 1 |
| +0x20, +0x24, +0x28 | the reflections' three textures are halved | 1, 1, 1 | 1, 1, 1 | 0, 0, 0 |
| +0x2c, +0x30 | not named | 2, 2 | 2, 2 | 16, 16 |
| +0x38 | not named | 4 | 4 | 16 |
| +0x40 | not named | 12 | 24 | 32 |

The console's level, `medium`, gathers a pixel's light from probes 32 pixels apart. A narrow opening with a lamp behind it lies between two
probes or on one, by the frame's jitter, and its light crawls in grains; the title's temporal filter (up to 16 frames, checked in its
constants: history on, nothing reset) cannot hold it.

**The default is the title's own level, `medium`, again** (C3LIGHT, 2026-12-29). From C3NIGHT until then it was `ultra`, against that crawl. Compared by turns
at the user's window, the world held (c3light15; the crawl is the change over 4 s, in per cent of the light):

| Level | Memory of the light | underside of the lit balcony | openings | largest step beside the window |
|---|---|---|---|---|
| `medium` | the title's | 1.41, 1.34 | 0.94, 1.06 | 4.9, 6.0 |
| `medium` | ours, as it was then | 0.36, 0.36 | 0.43, 0.40 | 5.8, 5.8 |
| `ultra` | ours | 0.68 | 0.48 | 14.6 |
| `ultra` | the title's | 0.38 | 0.34 | 57.7 |

(The memory that stands now gives 0.35 and 0.22 at `medium`: "The light's memory" below.) So the longer memory holds the openings at `medium`, and `ultra` has faults of its own, with the title's programs alone as with ours (c3light14): a hot spot
with speckle on a balcony's underside beside a lit window (light 96 of 255 against 59), and dark bands and blue smears down a lamp post in the shade
where `medium` and the title's own upscaling show an even surface.

**`ultra`, when it is picked, has the reflections at the size the console's level has** (`rrtitle.rs` `ROWS`): whole reflections cost rays
nobody asked for, leave Ray Reconstruction without its hit distance when the title filters them, and the title would read them as half ones
([ray-reconstruction.md](ray-reconstruction.md)). Raw reflections ask for whole ones themselves. `medium` in the menu is the console's picture.

## What it shows (the user's building at 00:00, a held view, 2288 x 960 to 3440 x 1440, DLSS Ray Reconstruction, raw reflections)

Measured on the frames' own light textures (13 frames a run), the walls of the balconies below and above:

| | c3night14, before | c3night16, `room_cone.rs` |
|---|---|---|
| the probes' spread from frame to frame | 2.45, 5.97 | 0.72, 0.68 |
| brightest frame over the mean | 5.92, 9.35 | 2.02, 1.43 |
| the brightest window a ray hit; hits over 5 | 25.96; 2 | 2.36; 0 |

The openings, `medium` against `ultra` (c3night16, c3night17): the moving noise in the bounced light 0.17, 0.22, 0.12 to 0.08, 0.10, 0.09;
in the finished picture 1.6 to 3.1 to 1.2 of 255. That 1.2 is everywhere, the sky included: it is the title's film grain, which has an option of its
own in the title's menu.

**Cost** (c3night20, in turns on the same street): the card 19.66 to 20.41 ms a frame, the frame's own time not measurably.
With filtered reflections 19.0 to 19.4 ms (c3night25). By day in Jason's house the same rooms, less light through closed blinds, and the
picture stiller: 2.85 to 0.70 in the living room, 0.67 to 0.59 in the bathroom (c3night19 at `medium`, c3night23).

## The gather's draws

Step 3 above made the grain that stands still on lit surfaces at night (C3LIGHT, pinned live in c3light26 by swapping the programs). The title gives
each pixel a draw from a table of 128 x 128 pixels and 8 frames, and uses it three times: to shift the place the pixel looks from, to keep four of
the probes round it (more stand there where depths differ), and to take one of those four for the shine. Eight draws a pixel for ever: no memory averages them.

`shaders/replace/final_gather.hlsli` stands in the place of both programs of the city at night (2dc364df5d3278b8, and 940c2635dc1312f4 with the light
that comes through thin things), after Tequila's readable versions (Ememas07). The title's cells, weights, cone, sky and outputs are in it as they were; four switches, set by `#define`:

| Switch | Ours | The title's |
|---|---|---|
| `GATHER_BLEND` | 1: the shine is the mean of the four probes by their weights | 0: one of the four, by dice |
| `GATHER_TENT` | 1: a weight falls to 0 where its cell leaves the four round the pixel | 0: cut there, at up to 0.6 of its height |
| `GATHER_KEEP` | 1: the four of the greatest weight are kept | 0: by dice |
| `GATHER_SHIFT` | 2: the same shift for all pixels, another each frame, `GATHER_REACH` 0.25 of the title's far (0: none) | 1: each pixel's own |

- **Measured** (the lit balcony at night, the world held, of 255, before this was written, by the same changes to the translations): the standing grain 1.34 to
  1.38 as the title has it, 0.78 with all four; a surface under an even light has 0.77. This text itself: 0.78, and with the title's switches 1.38 and the title's
  light (c3light27); the card 0.318 to 0.267 ms a frame for both programs. Without the tent the cells show as blocks of 32 pixels; with the
  whole shift a band of grain stays along edges.
- The tent goes by the cell's middle, not by the probe's own place: a probe stands anywhere in its cell, but comes and goes with the cell.
- **Still by the title's dice:** the one probe whose age and nearness are written beside the light, whose word goes to the half-size output, and which
  gives the light where none of the four has a weight.
- Guards of Tequila's: a light that is not finite is written as none. With ray tracing off the same two files stand in.
- To compare, a small file with other `#define`s and an `#include` of the program's file goes to `g.shader`; with the title's four values it must equal `off`.

## The light's memory

The title's step 4 above starts a pixel's memory over wherever it does not find the pixel's own last frame again, and on thin things that is
nearly always. `shaders/replace/34fb51b8a0312e82.compute.hlsl` (C3LIGHT) stands in its place:

- **A floor** (Beer 0.15.5's by way of LMB-Smoove 1.0.0): 8 frames of memory wherever the last frame can be found at all, 2 on a surface that
  itself moves (a car). Where there are 3 or fewer, like pixels round it fill in. A clip lets go of what the light no longer is.
- **The memory** (ours): the matte, the glossy and the translucent light of a surface that does not move by itself is blended over 96 frames, 32
  while the view moves. It grows as a true mean, so a few frames' grain is not kept for a hundred.
- **How it lets go:** over a disc of 36 pixels the new light's mean is held against the memory's. What exceeds the grain is summed with its
  sign over the last frames, shared with the pixels nearby, and the new light's share of a frame rises smoothly with that sum, from 1/96
  to 1/4. Nothing decides whether a memory is kept or thrown away. It counts in frames: no frame time was found in the program's constants.
- **While it still grows** (C3HUNT; the pixel was uncovered, or the view cut, a moment ago) nothing holds it short: its count goes up by one a
  frame, and it is whole after 26 to 59 frames by the turn it began at. The later a frame, the more it weighs: against the frames
  before it 4 times what the plain mean gives it up to the tenth, 2.5 times at the last, a share of the whole 1.6 to 3.1 times the mean's.
  So what the first frames brought (the shade from under a car) fades instead of staying.
  - **Switch:** the factor is user data 0 (`lightlater.rs`); a trial's `lightlater=1` is the plain mean, `lightlater=5` lets go sooner.
  - **Counters** (`runlog.py counters <tag> 34fb51b8a0312e82`): `resolve_growing`, the pixels a frame whose memory grows, and `resolve_leaning`, those
    of them whose newest frame weighed more than the mean gives it: as many, and none at `lightlater=1`.
- **Rounding:** 1/96 of a change is less than a step of the store. The threshold it is rounded by goes round evenly from frame to frame
  (`round_at`) by the frame's number, at +40 of the program's constants (checked in c3light16: a light made to pulse by it did, every 32 pictures).
- **The translucent light at a neighbour** (C3HUNT) is read only where the pixel's lobes (bit 8 of `giFlags`) say the gather wrote it. The gather
  clears the matte and the glossy picture where a pixel has no such light and leaves the translucent one as it is, and the title's resolve reads
  it at the pixel itself alone. The fill from like pixels and the disc read it at others: whatever the memory held before came in as light
  ([grain.md](grain.md) "Coloured rain drops, violet blotches").
- **Beside something that moves by itself** (within 2.4 m) a memory counts 4 frames at the most; one that still grows is worth 1.75 there, as its later
  frames weigh more. Behind a person walking off that shows in no figure (c3hunt24, below). While the view moves, a thing's motion is held against the view's
  step at its own place (Fidelity's, by way of Tequila): against the step at the pixel, what stands still nearer or farther off counted too.
- **A leaf** (class 3 in the low three bits of the stencil) has the floor by its sway and not the memory, and does not count as something moving.

`LARP_GI_STEADY=0` gives the title's rule back; the log says "bounced light: the longer memory (LARP_GI_STEADY)". The set without ray
tracing has a file of its own and is not changed.

**Against the hold that stood here before** (Beer's: a memory let go whole where the light differed twofold for 4 to 6 frames). By turns at
the user's window, `medium`, the world held, 4 s each (c3light16), in per cent of the light:

| Memory | Underside: crawl, worst 20th | Underside: standing mottling | Openings: crawl, worst 20th | Openings: largest step |
|---|---|---|---|---|
| Beer's hold | 0.38, 1.21 | 2.25 | 0.34, 2.40 | 27.7 |
| ours, 96 frames | 0.35, 0.63 | 1.89 | 0.22, 0.42 | 2.0 |
| ours, 32 frames | 0.92, 1.86 | 1.72 | 0.23, 0.44 | 1.7 |
| the floor alone | 1.95, 4.78 | 1.72 | 0.95, 4.65 | 20.7 |

- **The patches are gone:** 9 s after `ultra` to `medium` the shaded lamp post showed old and new light in patches with hard edges under Beer's
  hold, and none with the other three. Each pixel had decided by itself, and below twofold it followed at 1/96 a frame.
- **The leaf's mark:** the figures of c3light11 to 16 were taken with bit 8 in place of class 3, which is "inside a room" and which the title does not
  read in this program. So rooms had the floor alone, leaves had the memory, and a swaying leaf cut the memory of the wall beside it to
  4 frames. By class since c3light18; what that changes with the world running is not measured, nor is the card's time.

**While the view moves** (c3light18, the street at 23:00, the world held, the camera in steps; the first picture after a step against the settled
one, of 255, in the order taken): judging motion at each thing's own place is a small gain, 6 to 7 % against the mean of the takes beside it.

| | without it | with it | without it |
|---|---|---|---|
| palms | 1.315 | 1.227 | 1.311 |
| house | 1.064 | 1.038 | 1.137 |

- It is one take each, and the house's two takes without it lie as far apart. At rest the two are equal, by day and by night.
- **Three more rules of Tequila's were left out:** two frames beside a car and four beside a person, a lost history looked for on foliage alone,
  and the memory for leaves too. With all four: palms 0.997 between 1.089 and 1.137, house 0.832 after 0.915, asphalt 1.365 between
  1.350 and 1.359. What the three add to the first is a few per cent, less than the takes differ, and not worth their code.

**The fault it is for:** a lit window at night, the world held still. The thin edge of a pillar beside it pulsed in the rhythm of the upscaler's
32 jitter steps: a probe meets the edge in one step of the 32 and its light fades until the next time. Measured by turns in one view:

- Pixels with 3 frames of memory or fewer: 47 and 49 % of the picture by the title's rule, 12.9 % with the floor (c3light11).
- The strip's pulse in percent of its light, medians of three to four films each; "around it" is the 99th hundredth of the tiles there (these three rows with Beer's hold):

| Run, weather | Strip's mean | Strip's worst | Around it |
|---|---|---|---|
| c3light11, clear | 6.4 to 3.1 | 27.0 to 12.9 | 10.7 to 5.5 |
| c3light12, clear | 4.1 to 1.4 | 15.2 to 3.1 | 6.8 to 3.1 |
| c3light12, second weather | 4.1 to 2.7 | 15.1 to 13.6 | 7.3 to 4.8 |

- **In the second weather the worst tile stayed** in two of three films (13.6, 13.6, 3.1). What is left is not explained; the upscaler's own cycle
  on a line two pixels wide is a guess.
- **What is gone at once leaves no trail** (c3light11): of a person's shade 0.2 to 0.4 % is left after 11 pictures by either rule; of a car's,
  after 16 pictures, 0.6 % with ours and up to 1.0 % with the title's.
- **A car that drives away did, until C3HUNT.** The road from under it began its true mean in the car's shade and carried it on, in steps one
  picture's drive apart. By turns at 12 m/s on a shaded road (c3hunt6), how much darker than the empty road a patch is, in per cent, by the
  pictures since the car left it; what is left with the title's rule is the car's own shade and the probes' memory:

  | Rule | 3 | 5 | 8 | 12 | 17 | 22 |
  |---|---|---|---|---|---|---|
  | the plain mean | 46, 44 | 40, 38 | 33, 32 | 26, 25 | 18, 19 | 14, 15 |
  | cut short by a test | 39, 35 | 27, 26 | 21, 20 | 14, 14 | 9, 8 | 5, 5 |
  | the title's | 31 | 24 | 19 | 13 | 8 | 5 |
  | on the card's test: the plain mean | 45 | 39 | 33 | 26 | 20 | 17 |
  | cut short by a test | 45 | 39 | 28 | 18 | 12 | 8 |
  | **ours, later frames weigh more** | 40 | 31 | 23 | 14 | 9 | 6 |

  In the game, the rules side by side in stripes of one picture behind eight cars (c3hunt24; the mean of eight, give or take 3 at first and 0.5 to 1 at the last):

  | Rule | 3 | 5 | 8 | 12 | 17 | 22 |
  |---|---|---|---|---|---|---|
  | the plain mean | 46 | 40 | 33 | 25 | 18 | 13 |
  | cut short by a test | 31 | 23 | 17 | 10 | 5 | 2 |
  | **ours** | 36 | 28 | 20 | 12 | 6 | 3 |
  | ours, the plain mean within 2.4 m of what moves | 41 | 31 | 21 | 13 | 7 | 3 |

- **Why no test:** the first cure held a growing memory short where the disc around bore a change of the light out, and new ground never settled
  (c3hunt22). Not whole 8 s after a cut in a dim room: 83 and 70 % of the pixels, with the plain mean 0, 0; bands along a car's way over the road
  still 6 s after it. A whole memory stores no change as +0.5 or -0.5, all of one sign in a frame, and a probe's grain is common to the whole disc: both
  look like a change. Three milder tests left 7 to 19 % (c3hunt22), and what they left stayed: 4.5, 4.0, 3.8 % after 4, 8 and 14 s (c3hunt23, the best of them).
- **On the card** (`resolve_tests.rs`, the whole program over a wall of which a part is new): in constant light of 10 % grain all of it is whole after 60 frames by
  ours and by the plain mean, and 90 % still grows after 90 by the test's rule. Under a shade of 55 % that lifts: the table's last three rows. Spread over a
  disc the grain of ours is 14 to 37 % above the plain mean's while it grows, some 21 % after 89 frames. A 3840 x 2160 picture, all of it growing, takes 1.50 ms, 1.90 by
  the test's rule; all whole 1.97 by both. The counters' share does not show in either.
- **In the game** (c3hunt24): 8 s after a cut in the dim room 0.0 and 1.4 % of the pixels still grow, by the test 83 and 70. The first pictures after
  a cut change by 0.25 % from one to the next, by the plain mean 0.22 (three cuts each); from the 21st on 0.19 and 0.18. The ground 1 to 2 m behind a person who
  walks off: 0.42 %, 0.41 by the plain mean, 0.41 with the plain mean beside what moves, which is therefore not taken.
- **Not looked at:** the half-size copy for glossy light has the same weights, so a wet or polished floor just come into view. In a moving view a thin edge that begins
  anew every few frames has the grain of ours, not the plain mean's.
- **Leaves** (c3light12, flicker): palms 1.56 by the title's rule, 1.52 with the hold, 1.48 with the floor alone; a bush 1.60 and 1.64, far trees 1.18
  and 1.17: no difference.
- **Cost** (c3light11, five pairs, Beer's hold): -0.2 to +0.9 ms of the card's 23.4, the middle one +0.6, within the noise.

**Tried and taken out:** LMB-Smoove's depth maps for the probes of `ultra` (after Legend by way of Fidelity). By turns in c3light10 neither
the strip (largest step 6.9 and 7.0 % against 6.5 and 6.7) nor the openings (spread 3.04, 2.94 against 2.75, 2.89) gained.

## A level changed while the game runs

The title makes the probes' buffers for the shorter of two distances: the level's own, and the shortest it was ever asked for in this
run, which it stores back. No level of the console's goes below 32 pixels, so there the two are the same. `ultra` has 8. From it down
to `medium` the title ran a coarse grid of 72 x 30 with room for 137,280 finer probes, though it numbers them in 16 bits, and the
light blew out. In frames captured after such a change 351 and 372 of the 4,096 places of the probes' atlas held light, after a start on
`medium` 2,678 to 2,694.

`larp-hle` `probegrid.rs` has it take the level's own distance (one instruction at title+0x1ee805e). `LARP_PROBE_GRID=title` leaves the title's.
With it (c3light10, `ultra`, `high` and `medium` by turns): 286 x 120 probes of one a tile and 72 x 30 of four, the wall's light 43.1 and 51.8 at
`ultra`, 42.7 and 44.2 at `high`, 44.5 and 45.2 at `medium`: nothing blown out.

**Not known:** a card weaker than the 5090. With ray tracing off the default stays the console's level: our stand-ins make that light.
