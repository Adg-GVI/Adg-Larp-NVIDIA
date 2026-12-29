# Path tracing for the bounced light (C3PT)

An option of ours, off without a choice: rays of our own besides the title's, in two levels. `contact` traces two rays a pixel up to 8 m
and corrects the title's light with them. `full` puts a light of its own in the title's place: long rays, with the colour, the sun and the
lamps of what they strike. From Tequila (GPL-3.0-or-later), whose path tracing is by thefrizzynero and recompdev, after larp-more-better
0.9.0 (GPL-3.0-or-later).

What stands here was read in the title's code, in its programs and their containers, and in ours; the numbers of the rays are Tequila's. A
level that raises the picture's flicker does not become a default. Measured in the game with the camera still, the world held (c3light25, 29):

| | Flicker, of the title's light | Light | Besides |
|---|---|---|---|
| `contact` | 0.970 to 1.020 | 1.001 | 96 to 98 % of the strikes have the cache's light; 0.24 ms of card |
| `full` by day | 0.994 (1.016 without the strikes kept, 1.032 without the radiance cache) | 1.004 | a colour for 60 % of the strikes, 92 % have the cache's light, 88 % of the blocks go on with their strike |
| `full` by night | 0.945, its worst hundredth 0.815 | 0.989 | a colour for 86 % (layers 54, the ground 8), 25 % within a lamp's reach, 12 % lit by one; its rays 0.61 ms of card |

In a street and by a car the picture hardly differs from the title's own (1.1 of 255 by day, 0.7 by night): only the bounced light is traced. **Open:** by
day by the car 15 % of the strikes name something out of its buffer (`bad`), and have the grey.

## The switches

| Switch | Does |
|---|---|
| F10 > Quality > Path tracing (`path_tracing`: `off`, `contact`, `full`) | The option; it holds from the next frame on. Needs ray tracing |
| `LARP_PATH_TRACING=off\|contact\|full` (`0`, `1`, `2`) | The option, for a run |
| `g.trial("pathtrace=1")`, `pathtrace=2`, `pathtrace=0` | The same in a running game (`LARP_TRIAL`); wins over the option |
| `pathsun=0` (with `pathtrace=...+`) | Without the sun in what the rays bring |
| `pathcolour=0`, `pathlamps=0`, `pathtime=0`, `pathspace=0`, `pathcache=0` | `full` without the struck colour (a grey of 0.3), the lamps, the strikes kept over the frames, those shared between neighbours, the radiance cache |

## Where they stand

- The passes are recorded into the title's own list right before the bounced light's **temporal resolve** is dispatched, and change the
  frame's fresh light in place (`crates/larp-gpu/src/pt.rs`, `pt/pass.rs`, `pt/full.rs`; the calls are in `draw.rs` `path_part`). The
  resolve gathers it over time as it does the rest: nothing of its insides is needed.
- Four resolves are served: 2bed88a03a2f5558, 2fc5d11ece80c884, 34fb51b8a0312e82, 5053352ac4370ca1. All six of the title's have what the
  passes read at the same places of their tables: camera, depth, normals, classes, exposure and the irradiance cache; for `full` the
  hit records, the instances' rows, the motion and the last frame's view too.
- Every program of that library has one table of the frame's, and it holds what any of them reads. So does each other library, in another
  order: a place read in one's listing is not the other's. The irradiance cache here: constants at dword 224, table 240, light 88, depths 696
  (75aa1158d1443760 looks it up there; `standard`'s hit programs have it at 392, 408, 160 and 1080). At 368, 264 and 416 stand the screen's
  own probes, of the same kinds.
- The structures are in none of these tables: they are the ones a tracing program last bound as its near and its far one (`NEAR_AT`,
  `FAR_AT`), of this frame or the one before. Rays are relative to the camera, so an older one would be off by the camera's way.
- The struck triangle's normal comes from the positions the layer keeps for the title's own rays (`crate::rt`).
- Nothing of the title's is patched. Where something is missing the light stays the title's, and the log says why.

## Contact

Each pixel within 90 m asks for itself (`shaders/replace/c397000000000001.compute.hlsl`). The title's probes stand several pixels apart (8 at our
level, 32 at the console's: [bounced-light.md](bounced-light.md)): what is closer to a surface than that, they miss.

- A strike takes its part of the probes' light away and brings the light of what it struck: the irradiance cache there, and the sun if a second
  ray sees it. The farther the strike, the smaller the part; at 8 m the probes know it already.
- The light never falls under 0.68 of the title's. A ray brings at most five times the pixel's own light.
- The rays of 8 x 8 pixels and 64 frames share one Owen-scrambled Sobol sequence, and a 2 x 2 shares its estimate where the surfaces are
  alike: rays drawn pixel by pixel leave clumps, which a filter over time keeps as light that boils.

## Full

Six passes (`c397000000000002` to `...07`, what they share in `path_tracing.hlsli`), named in the card's times `path tracing: points`, `rays`, `time`,
`space`, `write`, `cache`:

1. The first pixel of each 2 x 2 block, the same each frame, and its two rays over the hemisphere: through the near structure, and from 0.92 of its
   sphere on through the far one, to 10 km. What a ray may strike is the title's rule for its probes' rays; see-through leaves are asked for
   their texture's alpha.
2. A strike has its base colour (below), the sun if a ray sees it, and one of the title's lamps (below), drawn by its light there and asked with one
   ray. The rest of its light is the irradiance cache's. A ray that strikes nothing brings the cache's light from its direction: the sky's colour, soft
   and still.
3. **Against boiling**: one strike a block is kept by what it brings (ReSTIR GI), weighed against the one the block kept in the last frame (at most 20
   frames' worth; found by the title's motion and only on the same surface). To that come two neighbours', the same two each frame: all three
   are shaded, each by its share, a neighbour's only where a ray from here reaches it. What neighbours share does not go into the next
   frame. A strike brings at most eight times the pixel's own light.
   - A kept strike must stay with its point. With another pixel's turn each frame and a place beside the block tried first, the strikes
     wandered over the picture to points that do not see what they stand for: on the card 1.36 times the flicker of the rays alone at a wall's foot.
     A numeric model of the test gave the same two figures; with the pixel, the block and the neighbours standing still it gives 0.06.
4. The light on what is struck goes into a radiance cache by cells of the world (a 32nd of the distance wide, 12.5 cm to 4 m; 2^20 of them); a cell
   made of 16 strikes or more gives its mean in place of the single draw. **A lamp's light counts by that mean alone**, at most 16 in the exposed
   picture's unit for one strike: a strike in a hundred that finds a lamp would stand for its block for as long as it is kept, and
   that is what flickered by night. Without the cache (`pathcache=0`) it counts at once.
5. Every pixel takes its light from the 3 x 3 blocks about it by how close they lie to its surface. Leaves, the sky and what has no like block keep the
   title's light.

What is kept is given up when a frame is left out, the picture's size changes or a part is switched. Card memory: 32 MB and 35 bytes for
each pixel the light has, by the code 309 MB at 3840 x 2160, 71 MB at 1440 x 810; the log says it once.

### The base colour

`crates/larp-gpu/src/pt/classes.txt` has the title's 341 material classes, read out of each class's own hit programs. The first word of a material's data is
its base colour's texture in most; where its palette, its texture matrix and its layers are named differs by class.

- A class has up to four programs: one without the lamps (`CS_RaytracingResolve_f21e9178`, or `..._0db46314`, `c2566347`, `14a87528`,
  `dcbebc34`: vehicles, the ground, signs and far models, billboards) and those with them. Some have only the latter. The table had the 277
  of the first name alone. Bins with some 20 % of the strikes had `no program yet` then (c3light25), none now (c3light29).
- **231 are read**, 169 of them with one texture: `standard` and `prop_batch` in most forms, `normal`, `spec`, `cutout`, `emissive`,
  `trees`, `trunk`, `cloth`, far ground. Batches and trunks take their palette's first row: a batch's own row is not read.
- **38 of those have two to four layers** (`standard_2lyr...`, `standard_3lyr...`, `prop_batch_2lyr...`): the vertices' paint (the first
  byte of the stream at 48) says between which two neighbours a place lies, the upper one's mask, its weights and its curve how much of it
  shows, as in the title's programs. Each layer has its own coordinates, scale and part of the palette.
- **24 are the ground** (`standard_uber_...`): their layers are not mixed. The instance's row names (+56) a map of the ground's colours by
  its place in the world, one texture over 512 m or 4 x 4 of 128 m, which the title's own hit programs read too. Where a row names none it
  is `bad`.
- **110 are not read** and have a grey of 0.3: people (`ped_*`), weapons, vehicles (their paint is the instance's), signs, tinted far
  models, and what has no texture. The line counts them as `class`.
- The title dispatches its hit programs bin by bin and a hit record names its bin: which class a bin is, is learned from those dispatches.
- A record is gone by only where its third word is the set the frame's constants name (+1808 of the buffer at dword 416 of the hit programs' table).
  In the irradiance cache's constants the same word is a number of another kind: with it every record was `stale`.

### The lamps

As the title's hit programs with lamps ask them (d43289c11944a7a1, read word by word), who sum all of them where one is drawn here:

- **Those about the camera** (masks at dword 584 of the hit programs' table, records of 512 bytes at 456, colours at 488): six boxes about
  the camera, each twice as wide as the one in it, with as many cells a side as the irradiance cache's constants say (+1772; +1784 the size,
  +1792 its inverse); eight words a cell, a bit for each lamp. Spheres, cones, tubes and panels, with the planes that cut them off, their
  fades by distance and by room, and the beam of a cone. A lamp of another room counts only if it has a shadow of its own in the title.
- **The grid** (64 and 296): 30 x 30 x 15 cells of 16 m, up to eight lamps each. The title asks it only outside, and only while bit 4 of
  the frame constants' word +1804 is set.
- Both are times +1788 of the irradiance cache's constants. The square of the ray's half width stands beside the distance's, as the title
  has its hit's own there: a strike beside a lamp is no spark.
- Left out: the pictures before lamps, and which side of a doorway a strike in it is on.

The street's light by night comes from the first list: `near_lamp_cells` 58 %, `lamp_cells` 22 % (c3light29). With the grid alone 0.1 to 1 % of the strikes were lit.

## The sun

The title keeps the light it shades with in four globals (`crates/larp-hle/src/keylight.rs`): towards it (+0x8617f90), strength (+0x8617fa0),
colour (+0x8617fb0), and towards the sun in the sky (+0x8617e50). At night the first is the moon's. The rays get the sun only while both ways agree
and stand above the horizon. The three getters that name the places are compared byte for byte first. That strength times colour is
in the scene's unit, with no part of the clouds' shadow, is read from the code and not measured.

## The lines

Every 5 s while a level is on, `path tracing: contact in N of M resolves (K had it already), ...` or `path tracing: full in N of M ...`.

- N is M less K and less what was `left n times: <why>`. `its program is being made` is there in the first seconds only.
- `contact` counts one pixel in 256: `hits` of all rays; `lit`: strikes the cache had light for, `outside` of its boxes, `unlit` where no probe sees.
- `full` counts one block in 256. `near_structure`, `far_structure` and `sky` are all rays: the near structure reaches some hundred metres,
  so a strike in it need not be near. `within 8 m` is what `contact`'s `hits` are to be compared with, `within 10 cm` would show rays that
  strike their own surface.
- Of the strikes: `colour` read (`of layers` and `the ground's` are in it), `class` not known, `stale` (a record of another set), `bad` (it
  names something out of its buffer, or a texture that is empty); `lamp_cells` and `near_lamp_cells`: in whose cell of the grid, or about
  the camera, a lamp stands, `lamps_asked`: how many such a cell has, `lamps`: that one of them could light, `lamp_lit`, `withheld`: those
  whose cell has no mean yet; `means` taken from the radiance cache. `cached` (of it `dark`: a light of nothing), `outside` and `unlit` are
  all strikes; of `unlit`, `no_probe`: the table names none at the place, `past_end`: it names one past the light's end, so that the two
  buffers are not each other's; the rest is probes that do not see the place.
- History: `kept` and `new` blocks, the `count` of what is kept, `neighbours` a block and how many of them it does not see (`blocked`).
  `stock`: pixels left as they were. `classes not known`: the six material bins with most of the strikes of `class`, by name: what
  `classes.txt` is to learn next; `in all a of b` stands there only where the bins do not add up to `class`.
- The light's mean before and after is over the pixels asked, as the texture holds it.

## Limits

- `full`: no light of glowing surfaces, no lamps' picture masks, one bounce (more is the caches'), flat strikes (no vertex normals). Beyond
  the lamps' boxes and their grid a strike has lamps by the cache alone.
- `contact`: what a ray strikes has no colour of its own (0.3 for all), no lamps.
- Reflections are not touched. The two resolves of half the pixels (3b4f6eb5edb79848, cf76630573822d04) are left alone: the rest of their texture is
  older light. With ray tracing off there is nothing to trace.

## Tests

`larp-gpu` `pt::`: the resolves, the structures' views and age, one change a frame, the classes' table, the constants, the lines; and both levels on the
card over a floor with a wall on it: what sees only the sky has the probes' light, the wall's foot darkens, sun and lamps on the wall light it, leaves and
sky are left, and what `full` keeps takes from its flicker without changing its light. A lamp gives the same light from either
of the title's two lists. The reading of materials needs the title's heap: no test has it.
`larp-hle` `keylight::`: the getters and which light is the sun's.
