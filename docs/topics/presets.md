# The quality presets (C3LIGHT)

The row **Preset** at the top of the F10 menu's Quality tab picks the picture's quality levels together: Default, Potato,
Series S, Series X, PS5 Pro. The user asked for them on 2026-12-28, "from Potato to PS5 Pro and something in the middle".

## Whose levels they are

The game ships its levels for each console in `data.rpf/data/settings/presets.zmt`: five presets, `Xbox Series S`,
`Xbox Series X`, `PlayStation5`, `PlayStation5 Pro` and `SafeMode`, the last the lowest it has. The table
`larp_game::presets::LEVELS` holds, for the picture's quality options, the value of four of them; Potato is `SafeMode`.

- **On this PC the title takes `Xbox Series X`,** as larp reports that console. Its levels in a play are that preset's,
  number for number. With the console profile at Series S (`console`) it takes `Xbox Series S`, and Default starts from that
  one's levels.
- **PS5 Pro** is Series X with the shadows of the sun, the lamps and the distant lights by rays, finer ray-tracing
  structures, see-through shadows at high, bounced light at high, and the drawn shadow maps at low, since the rays replace them. Its object distance (1)
  is below our own default (2), so ours stays in force there. With `ray_tracing` off its shadows and BVH level are the
  Series X's. The 500 MiB structure pool then stays the same on returning to Default on Series X. Replacing a 700 MiB pool
  exhausted the heap in [c3hunt42](visual-debugging.md#native-presets-with-ray-tracing-off).
- **Default** is Series X with four levels of our own: objects twice as far, the sun's shadows and the lamps' by rays
  ([lamp-shadows.md](lamp-shadows.md) "The sun by rays") and room for all the ray-tracing structures (`bvh_quality` ultra). Picking Series X gives the
  console's own four, the lamps' at the next start.
- **Potato's bounced light** (low) is ours: `SafeMode` names none.
- **What no preset touches:** resolution, upscaler, frame rate, motion blur, HDR: they are the player's and the display's. Nor path
  tracing ([path-tracing.md](path-tracing.md)), an option of our own that no console's preset names.
- **What the title's presets name and ours leave out:** the texture level bias (Series S: -1.5, which our option does not
  offer), damage models, asynchronous compute and the transfer queues (off in `SafeMode`), and temporal anti-aliasing (medium
  in `SafeMode`, high in the others). They stay as the player has them. And seven that are no option of ours: ambient lighting, hair, particle
  lighting, scattering volume, terrain, terrain shadow, ray-marched volumetrics; Potato and Series S leave them at the running console's.

**What they cost** (c3light5, by turns, 3440x1440 with DLSS Quality and Ray Reconstruction, no frame generation): a car port by day 40.0 and
39.8 ms at Default, 45.5 with PS5 Pro, 33.4 with Series X; two views at night 40.0, 35.9 and 36.6, 32.5 at Default, 41.1, 38.1 with PS5 Pro.
The night's pictures of the two look alike. Not seen with PS5 Pro: the light of the player's own headlights, rain, indoors. Potato and Series S
were not run.

## How the row works

`larp-hle` `settings/menu/preset.rs`. The row keeps nothing of its own and `settings.ini` has no key for it: a preset picked
is its options' values waiting for Apply, and the preset shown is the one the values make, `Custom` if they make none.

- **A level is written by its name** (`lighting_quality = medium`), also where it is what this run has by default: a default
  moves with the console profile and with `ray_tracing`, a level picked does not. Only a level the preset leaves at the
  default is written as `default`.
- **PS5 Pro follows the menu's `ray_tracing`,** waiting or applied: with the row standing there, changing that switch picks
  the preset again, so its shadows wait for Apply with it. A switch changed outside the menu (the file,
  `LARP_RAY_TRACING`) does not change the levels in the file.
- **Restart:** `rt_local_shadows` is read once, at the title's start ([lamp-shadows.md](lamp-shadows.md) "The option"). The
  row says that it needs a restart while that option's number, waiting or applied, is another than this run has. The rest
  changes at Apply, with the title's frame reset.
- **The levels are the options of the tab Quality** (until 2026-12-28 "Untested"), under the row (the user: "would it make
  more sense there?"). A preset picked shows in each of them at once, waiting for Apply; one of them changed by hand makes the row `Custom`.
- **An option fixed by a variable** is left alone, and counts in the row's name with what it is fixed to. Left and right go on through the
  presets all the same.

## For one run

`LARP_SET=preset=PS5 Pro`; an option named beside it wins over the preset's value. A level the preset leaves at the default
is put at it whatever `settings.ini` has, as `LARP_SET=<option>=default` does by itself; the start's `settings` line names
those, the file stays as it is, and the menu goes on showing the file's value for them. The drawn shadow maps go by the run's
ray tracing: `LARP_SET`'s own `ray_tracing`, else `LARP_RAY_TRACING`, else the file.

`LARP_SET_TURNS` takes presets too, and several sets parted by `|`: `LARP_SET_TURNS=preset=Series X|preset=PS5 Pro`. In a
trial ([live.md](live.md) "A change beside the picture without it") `set=1` puts in the first, `set=2` the second, `set=0` none; `LARP_LMB_EVERY` and the
benchmark's cuts turn the first on and off (in a run with a trial only `LARP_LMB_EVERY` does, while the trial names no `set`). From one set to another all goes in one change, with one frame reset: what the
last set changed and the next does not name goes back to what the run had. The line `LARP_SET_TURNS' values take their turn`
says which set is in force. What only a start sets stays as the run began. The sun's shadow pipelines are made ahead for one
level besides the run's own: that of the first set that names another.

## Live checks after a preset change

In c3hunt60 use the house copy with the game upscaler, rays on and 3440×1440 output. Wait six seconds after
the change. Patrol the table at (−2348.5, −5530.3, 7) at noon in sun, then Suburbs South at 22:30 in heavy rain.
Use one view facing north for 2.2 s, adding a 2.4 s glide outside. Check the rain meter as well as the weather
hash. The camera and the commands matched across runs through the presets. The rain amount and traffic varied.
The times are medians of separate 1.7 s dev samples after each patrol. The world was held indoors and moving outside.

| Preset | Table ms | Street ms | Rain after glide | Sample presents inside + outside |
|---|---:|---:|---:|---:|
| Potato | 25.3 | 34.3 | 0.1676 | 68 + 50 |
| Series S | 27.6 | 37.5 | 0 | 63 + 47 |
| Series X | 32.0 | 32.0 | 0 | 56 + 55 |
| PS5 Pro | 33.9 | 40.9 | 0.6824 | 51 + 44 |
| Default | 32.9 | 41.6 | 1 | 56 + 43 |

Across 533 sample presents there were no broken frames or pipelines being made. The sole repeat alert,
`pop-001` at 3273, overlaps minimap icons in the bottom 6.2% of the picture. The film had 62 complete triples
and no one-frame flash reaching 1% at 32 grey levels. This check covers the source before presentation.

### Holding the rain

At 22:30, camera (−1067.6, 144.8, 4.46), yaw 20°, pitch −4°, field of view 60°, c3hunt61 gave five still films.
After waiting up to 32 s for rain at 0.95, the meter read 0, 0.7804, 1, 1 and 1. In c3hunt62 apply
`rain 1 1; wet 1` separately. The three meters stayed at 1 on every frame. Wait six seconds after a switch,
hold the world, then film 2.4 s at 640 wide. Examine the full height between 21% and 94% of the width.
The table gives the median of the per-frame mean flicker after two initial frames and the maximum fraction
of pixels at least 32 grey levels above or below both neighbours. These are separate samples with different traffic.

| Preset or extra | Presents | Flicker | Peak excursion % |
|---|---:|---:|---:|
| Potato | 54 | 0.277 | 0 |
| Series S | 67 | 0.276 | 0 |
| Series X | 66 | 0.283 | 0 |
| PS5 Pro | 56 | 0.292 | 0 |
| Default | 55 | 0.290 | 0 |
| DLSS Quality | 55 | 0.208 | 0.0048 |
| Ray Reconstruction | 54 | 0.176 | 0.0016 |
| RR with contact | 56 | 0.172 | 0.0008 |
| RR with full path tracing | 55 | 0.169 | 0.0008 |
| Back to RR | 54 | 0.173 | 0.0008 |

Across 572 presents, all 552 interior triples were consecutive. No sampled frame reported a broken draw or
compilation. At 128 s DLSS reported Quality M, 2288×960 to 3440×1440. RR used F at 139 s and ran 225 of
225 dispatches at 159 s. At 154 s contact ran 113 of 113 resolves. At 164 s full ran 109, with one already
done, accounting for all 110. These films exclude the switch itself and generated frames.
