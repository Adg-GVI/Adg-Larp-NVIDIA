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
  is below our own default (2), so ours stays in force there. With `ray_tracing` off its shadows are the
  Series X's, those by rays too: without rays the title would march the screen for them.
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
