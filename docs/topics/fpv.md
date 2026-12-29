# First person and driving (C3FPV)

`Addons/first-person` is Villain-FPV v1.4.0 (<https://github.com/Villain-GH/Villain-FPV>,
GPL-3.0-or-later; credits in the crate's `CREDITS.md`) built into larp from its source. The mod itself
is a DLL dropped into a `mods\` folder; it is not used, downloaded or loaded.

## What it does

| Part | Where |
|---|---|
| First person as the camera key's 4th step, and as a 4th entry of the title's camera menu | `first_person.rs` |
| Driving camera in first person (leaning, braking, bumps, wheelies), seat offsets by vehicle and class, looking ahead on entering | `drivecam/` |
| A field of view for each of four cameras; far detail kept at a wide view; traffic and parked density; repair | `fov.rs`, `drivecam/game.rs` |
| First person exposure by speed; phone calls without the blur | `exposure.rs`, `phone_focus.rs` |
| Mirrors aimed and kept per vehicle; sun visors | `mirrors.rs` |
| Manual gears: P, R, 1 to N, clutch, creep, engine wear, stalling | `manual_gearbox.rs` |
| Gauges (dial, forza, nfs, man6, gear, off) | `speedometer.rs`, `dial/` |
| Its menu ([ui.md](ui.md) "The first-person menu") | `overlay_menu.rs`, `overlay_menu/` |

## Keys

The menu opens with **F9** (`menu_key`; another one in F10 > Addons, or in the menu itself) or the pad's D-pad down + RB. In a
vehicle: `0` or D-pad down + B the next gauge; `=` or B + X manual gears on and off; `[` `]` or B / X
up and down (down held at a stand: park); `-` or LB the clutch. V or View held half a second turns
the driving camera on and off, in first person in a vehicle. The sun visor's and the repair's keys are
set in the menu. While a mirror is aimed the left stick or WASD moves it and the mouse or right stick
still looks.

Settings: `fpv.ini`, `fp-drivecam.ini` and `mirrors.ini` in the title's data folder, made at the first start,
read again when changed. It is an add-on ([addons.md](addons.md)): F10's Addons tab switches it for the next
start (`addon_first_person`), `VICTORY_FPV=0` or `1` for one run. Its page there has the main switches (first
person, driving camera, phone, gauge, units, manual gears), changed at once and written to `fpv.ini` as its own
menu does, and opens that menu. With `VICTORY_INPUT=larp` it is not put in.

## How it is joined to larp

- **Title hooks** (`addon.rs`, put in with the other add-ons before the title runs): every one compares the
  title's bytes first; `hooks.rs` has the thunk with all registers, before and after a call
  (`larp_loader::callhook` saves only the volatile ones). Functions are hooked in the row the add-ons share
  (`larp_loader::chain`), call sites alone. Only build 1.0.2.1.
- **Pads and keys** (`vinput/gameinput.rs` `through_fpv`): after larp's F10 menu and the Z-ROX menu,
  which close it. Its menu open: the title gets nothing, and the Windows cursor is out
  (`larp_controls::set_pointer`).
- **The keyboard's pedals** (`larp-controls` `pedals.rs`): a pad's triggers are changed before the title
  gets them. A key's press becomes the action's value in the title, so `hooks.rs` `row` changes what the
  title reads for `VEH_BRAKE`, `VEH_CAR_BRAKE`, `VEH_ACCELERATE`, `VEH_CAR_ACCELERATE`. The mod leaves
  the keyboard's as they are.
- **The camera key**: the title's camera step in play is its event `0xb36375c2`, which reads the action
  `0x744aedd7` (id 0x16B, no known name); `NEXT_CAMERA`'s event `0xbd4a4d8d` is in only one of its action
  lists (`data/ai/playeractiondata/playeractions.zmt`). The title has two control schemes
  (`data/control/common.rpf/3557263f88ce0394.zmt`): 0x16B is on the pad's View in one; in the other View is
  the map, 0x16B is on nothing, and a pad changes the camera through the D-pad menu. Neither a key nor a
  value on 0x16B makes the event there (runs c3fpv5, c3fpv6), so V answers the title's two questions in its
  camera update instead (`first_person.rs` `KEY_AT`; `+0x42242de` first person, `+0x42242f0` the next
  distance), behind the title's own guards. V is fixed there: F10's Controls tab does not move it.
- A benchmark: no gauges, no menu, no input through it.

## Drawing

The gauges are drawn on the CPU (`raster.rs`), at most every 12 ms, into a canvas of their part of the
picture; only what was drawn into goes into an upload buffer. The menu is a scene of the interface's on a layer of its
own ([ui.md](ui.md)), over the gauges. `larp_gpu::overlay::canvas` blends it over the back buffer at both present sites
(with and without frame generation, so generated frames have it unwarped), in the picture's colours
(SDR, HDR10, scRGB; paper white from the menu).

The pixel shader clamps its address into the canvas. A pixel shader also runs for the helper pixels of
each 2x2 block, outside the scissor, and a root SRV has no bounds: without the clamp the read wrapped far
out of the buffer and hung the card (0x887A0006; card test `the_canvas_blends_over_the_picture_on_the_card`).

## In a run's log

- `fpv: installed parts=10 of=10`: every part's hooks are in; a missing one is a WARN naming it.
- `canvas: laid over the frames` every 600 presents: presents, buffers filled, MB, µs of CPU each.
- `transmission: ...`, `mirrors: ...`, `overlay: ...`: what was used.
- `first-person: View pressed state=.. dist=..`: each camera step (the first 12), `state 0 -> 2` first person on.
- `view fade: N kept out (effect 0x...)`: the black at a change of view not started (the first 16).
- `VICTORY_FPV_AB=1` (tests): `first-person A/B: switch N, our camera changes on|off`: every second switch to first
  person goes without our field of view, far detail, driving camera and exposure; for a second after each, a line a
  frame of the camera (routine 0 is first person) and of the exposure.

## Seen in a run, and not

Run c3fpv8 (no warnings or errors) with V: distances 0, 1, 2, first person, 0 again, in a car and on foot; the
driving camera off and on by holding V; 110 degrees in first person; the menu. Run c3fpv3: the gauges, manual
and automatic, the driver's sun visor, aiming a mirror. The gauges cost 0.3 to 0.6 ms of CPU a frame. (The
menu of that run was drawn on the CPU too, 3 to 4 ms a frame; as a scene 0.27 ms a drawing, 119 in 2,641 pictures: run c3menu4.)

The black at a switch: gone (`Addons/first-person/src/view_fade.rs`). The title starts screen effect `0xb3bb5c45` (kind
0x11) whenever first person begins (`+0x420f3e0`) or ends (`+0x420f460`): one frame fully black, then a blurred picture
coming back over 2-4 dark frames, on the game clock (a pause held it). Both calls of the effects' player (`+0xb2cb00`) are handed
the name 0, which it does not hold, so it returns at once. The name is read from `[[ctx+0x270]+0x190]`. The same
effect elsewhere (`+0x205f020`, 400 ms; `+0x2e360e0`, 500 ms) stays. `VICTORY_FPV_FADE=1` leaves the black in.

- Pinned in run c3fpv10, the effect kept out in turns: black at 6 of 6 changes with it, at 0 of 6 without.
- Confirmed in run c3fpv12: 12 changes, "view fade: N kept out" 1 to 12, no near-black frame from the first change on
  (measured to frame 5038; the last change is near 4100). c3fpv11 ended before the meter reached a change: no evidence.
- The meter of every frame (`VICTORY_METERS_FRAMES=1`) runs up to a minute or more behind; give a run 100 s after the last switch.
- Open from these runs: Streamline's "FC feedback" warning (9 in c3fpv12) and one long frame each in c3fpv9, 11 and
  12 (other work ran on the processor in 11 and 12); "title entity map ... skipped" in c3fpv9.

Not tried in a game: a pad, the title's other control scheme, the phone, repair, density, the
passenger's visor, seat offsets, exposure at speed, HDR.
