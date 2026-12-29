# First person and driving

Villain-FPV 1.4.0 by Villain-GH built into larp from its source (GPL-3.0-or-later; `CREDITS.md`): first person as the camera
key's next step, a driving camera, mirrors and sun visors, gauges, manual gears.

- **Switch**: F10, Addons, First person and driving; `addon_first_person` in `settings.ini`; `VICTORY_FPV=1` or `0` for one
  run. On unless chosen. It counts from the next start; what its page switches works at once.
- **Keys**: F9 (another key: its page, "Opens with") or D-pad down + RB opens its own menu, V or View the camera's next step (held: the driving camera on and off).
  In the menu: arrows or WASD, Q and E for the tabs, Enter, Esc; the pad's D-pad, LB and RB, A, B; or the mouse.
  In a vehicle `0` the next gauge, `=` manual gears, `[` `]` up and down, `-` the clutch.
- **The menu** has the gauge (layout, size, place, colors), the gears, the camera and field of view, repair, traffic and seats,
  visors and mirrors. It stands at the left, and what it changes shows in the game at once.
- **Settings**: `fpv.ini`, `fp-drivecam.ini`, `mirrors.ini` beside `settings.ini`, written by its menu and its page and read
  again when they change.
- **Needs** larp's own input: with `VICTORY_INPUT=larp` it is not put in.
- **Docs**: `docs/topics/fpv.md`.
