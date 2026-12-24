# Lamp shadows above Low

The ray-traced shadows of the local lights (`rt_local_shadows`: Low, Medium, High, Ultra). Until 2026-12-23 every level above
Low drew them in squares of 8 render pixels and the option was held at Low; all four levels are offered now (C3LAMP).

## The option

- `rt_local_shadows` in `settings.ini` and the F10 menu, for the next start: at its start the title sets three bytes from
  it (+0x8d59c28, +0x8d59c29, +0x8d7aae0, by +0x5b28110) and reads them until it ends. The default is the title's own, Low.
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

Pinned as a set, not one by one: which of them made how much of the squares was not measured.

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
