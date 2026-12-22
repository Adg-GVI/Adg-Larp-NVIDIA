# History: input, controls, display and menus

Newest first. One entry per item. Grep before trying something.

## 2026-12-22 The black at a first person switch taken out

- The title's own screen effect `0xb3bb5c45`, started where first person begins and ends; both calls now start nothing
  (`larp-fpv/src/view_fade.rs`). c3fpv10 in turns: black 6 of 6 with it, 0 of 6 without; c3fpv12: 0 of 12.
- Not it: our camera changes (c3fpv9, muted in turns); `FUN_144224710`, an event 5 s after a change; the name hash of
  `FirstPersonSwitchFade`, which met AVX instruction bytes by chance.

## 2026-12-22 C3FPV: Villain-FPV v1.4.0 built in from its source
- The user: its features in our repo, no DLL. `crates/larp-fpv` has its modules; left out: its loader, import,
  swap chain, XInput and GameInput hooks, the clean-up of its old installs, its list of refused launchers.
- F9 opens its menu (F6 is ours). New here: the keyboard's gas and brake go through the manual gears too
  (`pedals.rs`); the mod changes only a pad's triggers.
- The canvas's first draw hung the card in its own card test (three resets): helper pixels read outside a
  root SRV. Clamped.
- V never stepped the camera: it was on `NEXT_CAMERA`; the step reads the unnamed action 0x16B, on no button
  in the title's scheme in use. A key on it (c3fpv5: "no mapping") and its value (c3fpv6) did nothing; V
  now answers the title's camera update itself.

## 2026-12-10 C3TRUEKEYS: keyboard and mouse from truekeys, native; the pad-emulating key map gone
- The user: use https://github.com/FiveNine/truekeys if its mouse is native. Read first: raw counts
  go into the cameras' look deltas in their own update; a stick only where the title has nothing else.
- Imported as `crates/larp-controls` (0.2.2, 2eec572) without loader, installer, updater and window;
  its defaults are ours now. `kbm`, `camlook`, `vehicle`, `weapon`, `mapcursor`, `keyglyphs`, `detour`
  of `vinput/` and `keymap.example.txt` deleted; our map corrections kept in `mapview.rs`.
- truekeys' native keys take the pad's place in the title's table for good; ours swap with the device in
  use, so a pad and its DualShock prompts work as before.
- F10 > Keys moves functions (`controls.txt`) and sets the mouse.
- Run truekeys4 crashed after a switch to the pad (image+0x613b56): a freed prompt stayed in the group of
  our M (0x4d), found by the sources we had swapped. Filed again after every swap since (`sources.rs`).

## 2026-12-07 C3MENUSIZE: the mod menu right of the F3 panel again
- The user's play (23:11): the Z-ROX menu under the F3 panel. zrox: `screen canvas None, first
  view (1024, 1024)`, no `menu: right of the host's panel` line (16:26 play: first view 3440 x
  1440, moved +242). The UI size came from the first view only: a square movie was first.
- `zrox-rt` `pick_canvas`: the widest 16:9 view, else the widest screen-like one of all views.
  Counter to move: `menu: right of the host's panel` with the panel shown.

## 2026-12-07 C3MELEEX: the left button's melee attack is X (Square), not B
- The user's `play` (23:17): left click never attacked unarmed. The run: hands read right
  (`weapon in hand` unarmed / revolver), `attack_melee` 22+3+34 sent as B, `attack_rt` 12+29.
  The user attacks with Square (X on our pad mapping); B is crouch/cover (the keymap's own note).
- C3ATTACK's B came from reading the control table's triples; that read named the wrong source.
  Default now X; `VICTORY_MELEE_BUTTON=B` for B. Counter to move: unarmed left clicks attack.

## 2026-12-07 C3MAPFOLLOW: the key map follows the title's reading, not F
- The user: on keys the prompts swap (store exit "sometimes ctrl and sometimes H"). `play`:
  `keyboard and mouse map="CAR"` with no `the title's player says` before it at 685, 809, 823,
  903 s, back to ON FOOT 5-6 s later; `to_pad` 0. Cause: `Kbm::step` switched to the last
  vehicle's map on every F press (a guess from before detection) and `RESYNC` (5 s) undid it.
- The reading changes 3-7 s after a get-in's F, 2-4 s after a get-out's (same run). Now F only
  presses Y while there is a reading; `entered_at`/`RESYNC` gone; End stays the manual pick.
- Counter: `keyboard and mouse map=` lines without a `the title's player says` line before them
  must be 0 except after End.

## 2026-12-07 C3ATTACK, C3PADSWITCH: the left button attacks by what is in hand; a lying pad switches no more
- The user's play: left click grabbed and never attacked; prompts kept switching keys/pad (store).
- Cause (title's control table `3557263f88ce0394.zmt`, triples): RT fires (`INPUT_ATTACK`), but
  unarmed RT grapples and B attacks (`INPUT_MELEE_ATTACK`); our left click was RT on foot.
  Fix: `Attack` (left click) RT with a gun, B unarmed or melee (hands read, `weapon.rs`); H grabs.
- `play` run: `input: in use` flipped to CONTROLLER 11 times (7 in 903-905 s) from a DualShock 4
  (USB) on any change past 0.3. Fix: only a new button press or a push past 0.5 for 100 ms counts;
  the cause is logged. Card tests only; counters to move in a run: `attack_melee` > 0 unarmed,
  `attack_rt` > 0 with a gun, `to_pad` 0 while playing on keys.

## 2026-12-06 C3GLYPH: wide keys in list prompts measured as wide as they are
- The user's play: "[SPACE] TURN OFF" read "SPACE URN OFF"; "[F] VOLUME (LOW)" was fine.
- Cause (from the title's code): the icon element's measure image+0x1be4230 gives every icon 64
  (`n * 64 + (n - 1) * (gap + 8)`); the text element after it starts there; only the draw's boxes
  were widened (image+0x2a52d80), and the 2026-12-01 left-edge placing pushed the overflow right,
  onto the text.
- Fix (core 3): hook at image+0x1be4717 adds each key's box past 64 to the measured width (icon
  list in `rsi`). Counter `measured_wide`. Tests pass (larp-hle vinput 69, larp-formats keyglyphs
  18); not seen in a run yet.

## 2026-12-04 C2PACE round 3: frames ~20 % slower since benchab5 = a 30 fps floor on presents
- benchab5 -> pace2 (downtown look 37.5 -> 46.9 ms) was blamed on Run-Bench's launcher switches.
  crash1 (no switches) is as slow; benchab6 (benchab5's exe) already 11.7 % slower.
- From benchab6 on the host's presents sit at 33.3 ms (35-55 % of intervals, 1 % under 32.5;
  benchab5 55 % under) and `Present` takes 4-9 ms a frame (benchab5 0.4). A 33.3 ms floor on
  benchab5's intervals reproduces the later averages within 2 ms. Not our code; the cause
  (a background frame limit? the window is never in front) is not measured yet.
- Core 2's timing line now gives our window in front, intervals at the floor, and the
  presentation mode (benchmark.md "The 33.3 ms floor").

## 2026-12-04 C2PACE round 2: the beat held at the picture; the loading rule over a second
- pace1 (flip wait held, round 1): let-go change about halved (2-35 ms against 14-44), flips still
  46-86 %; the margin ran to 20 %, 11-53 % of waits held. The chain after the flip wait kept its
  noise in pictures and steps (pair model: 8-34 ms with the flip held).
- Now under core 2 the host queue waits before each picture's copy for the beat and the frame
  token waits for its picture; the target is the median of natural pair costs, no margin. Model:
  pictures and steps 0.4-6.9 ms, 2-6 % of the rate. No run yet (display.md "Even pacing").
- crash1 marked 29 of 30 world segments `loading`: presents read 0 draws and then two frames'
  worth. The loading rule and the go now use the mean over the last second (benchmark.md).

## 2026-12-04 C2PACE: presents in short/long pairs; even pacer; pacing in the benchmark
- benchab5's presents alternate (changes reverse 75-94 %, lag-1 correlation down to -0.81, median
  change 8-93 ms): the title's one frame in flight fixes only a pair's sum `C + R`, not its split
  (title 0x142474740). `VICTORY_PACE` (off; `1`, `turns`) holds the title's flip wait to the
  recent pairs' mean less a self-adjusting margin. No run yet (display.md "Even pacing").
- The benchmark gives each segment the presents', the card's and the game step's evenness, files
  the card's finish and the step per frame, and splits by the pacer's turns.
- benchshot1's go came on the loading screen (14 draws a frame; downtown settle/look timed it):
  the go now also waits for 2 s of frames over 1,000 draws; such segments are `plan=loading`.
  Runs after this are not compared with earlier benchmarks.

## 2026-12-04 Benchmark flight: smooth glides, 90 s stops, start on the host's go (benchab1-6)
- The user saw the camera choppy at good frame rates: a glide restarted at every hook call, from
  the plan's pose while the camera sat on a chord. Now each glide follows on from the last's own
  position and runs untouched until under 0.9 s is left; the climb is one Bézier curve.
- The user: stops of 1-1.5 min, start once in play with no pipeline building. Stops are 90 s at
  most; the host sets `VICTORY_BENCH_GO` (2 s with none building): start 3 s after the trainer's,
  was 90 s. The first landing then comes undone for ~48 s (checked 5 s, 40 tries).
- Suburbs South's spot moved onto the street (the roadside stop's route ran into a wall); the
  camera flies through the map (stopping made runs differ); Watchdog.ps1 now sees the warm exe.
- Every run of all ten spots ended in a core 2 card loss or the title's GPU watchdog (10-17 min).

## 2026-12-04 The benchmark's host side: segments timed, files, exit
- The user: runs must have exactly the same inputs so benchmark runs compare (FPS, memory,
  picture). The trainer flies a fixed path and writes marks; `benchrun.rs` reads them from the
  title's debug output and times every present in each segment: `bench: result` lines (avg,
  p50/p90/p99, 1 %/0.1 % lows, hitches, GPU ms, draws, drops, VRAM, RAM, pipelines building),
  each checked against the marks (`check=`), a summary per phase, CSVs (`VICTORY_BENCH_OUT`), a
  clean exit (`VICTORY_BENCH_EXIT`). `runlog.py bench / bench-compare`, `probes\Run-Bench.ps1`.
- The host's frame capture is diagnostics-only: shots come from Run-Bench `-Shots` (PrintWindow).
- Unit tests only; not yet seen in a run (benchmark.md).

## 2026-12-04 No system keys, no focus: input block, auto-start, hotkeys in front only
- The user: Probe-Save's SetForegroundWindow + keybd_event(Enter) stole the focus and sent Enter to
  other programs; a benchmark must take none of the user's input and keep the cursor free.
- Now: `VICTORY_AUTOSTART` starts the game through our own GameInput (START GAME picked, A pulsed
  until play, cutscenes held); the title's window is made `WS_EX_NOACTIVATE` and its `ShowWindow`
  (FUN_142478440, Ghidra) shown without activation; while `benchrun::blocking()` every pad, key
  and the mouse are kept from the game and both menus, Esc held 2 s in front aborts.
- Every `GetAsyncKeyState` hotkey now acts only with our window in front (F7, Ctrl+F9, the menu's
  mouse binding were not). The start screen's menu gains START BENCHMARK (all spots or one, the
  trainer's slugs). Unit tests only; not yet seen in a run (controls.md "Hotkeys, benchmark input block, auto-start, focus").

## 2026-12-04 Teleport spots from the game's own map data
- The fan-map estimates were 2 km off. vicerpf (RPF9 reader, built from source, MCP in `.mcp.json`)
  reads `gameshapes/americascommon.rpf`: `default/stream_focus_<area>.zmt` is a world-space box in
  each area (18 of 61 in that layout). Key Lento's lies 25 m from where freecam1 put Jason.
- Ten spots now: eight area boxes' centres, the measured house, and the airport runway's middle,
  inferred from two zones of `airport_pedresponse_layer` 1265 m apart (taken as the runway ends).
  The `map_regions_*` files convert to XML only in part (vicerpf shows the first object); not
  needed. Not seen in a run yet (trainer.md "Free camera and teleports").

## 2026-12-04 C2PROBE: probe views in the trainer
- The user: stop the guesswork; teleport to the spot, remove the waves, record what happens.
  `VICTORY_PROBE_VIEW` (src/probe.rs): once play has settled, the player put near the first view
  and held (invincible), the clock stopped, a fixed script camera showing each view in turn
  (default 30 s), marker `probe-view-<k>` per view for the GPU side, the drawn camera logged a
  second later. The minute log gives the gameplay camera too. zrox-rt `env_var` reads up to 1023
  characters (was 255). Host tests pass; not seen in a run yet (trainer.md "Probe views").

## 2026-12-04 Settings menu: APPLY, APPLY AND RESTART, tags, new look
- User: make sure the menu saves, say clearly what needs a restart, add Apply / Apply and
  Restart, make it look nice. Changes now wait (`*`, blue) until APPLY (F, X, button); tags LIVE /
  RESTART / NEEDS RESTART; APPLY AND RESTART reuses XLaunchNewGame's relaunch
  (`lifecycle::restart_from_menu`); closing with changes asks twice. Box redrawn with colours per
  character, framed, title and key bars, lit tabs and buttons (`panel::painted_menu`).
- RUMBLE 0-100 % (`VICTORY_RUMBLE`, live). Log `pad slot: driven by` (DS4Windows' XInput pad
  had won over the DS4 in pcin2). menuap1: apply wrote the file, the restart relaunched and the
  new process took the value, native DS4 on slot 0, icons Ds4. "No menu after the restart": the
  probe's Enter came 1.7 s after it reopened; menuap2 (8 s wait) drew it on 409 frames, in front.

## 2026-12-04 Vehicle mouse, map cursor, F1 menu pages, PlayStation pads
- User: mouse pulled back in vehicles, map cursor did not move and was off from its target, F1
  menu to hold all switches and key rebinding and open on the start screen, DualShock without
  emulation. Looked at Darner and VIctory-xmem (read only, own code written).
- camlook turns every rebuilt helper once a frame (+0x8c = 1.0); camFollowAutoCenter
  image+0xb69900 held while driving with the mouse. mapcursor hooks SetCursorNorm image+0x23246d0.
  Menu: DISPLAY/CONTROLS/KEYS/GAME, live mouse switches, key rebinding to keymap.txt, START GAME
  at the start screen (Enter/A start from any row). sony.rs: HID DS4/DualSense, icons auto.
- Card tests only; not seen in a run yet (controls.md "Settings menu", "Map cursor").

## 2026-12-04 Mod menu: free camera and debugging teleports
- Free camera (main page toggle, Shift+F4): a script camera flown by the movement controls, turned
  by the gameplay camera's turn (look stick where that stands still); player held and invincible;
  streaming focus follows it past 150 m. Teleports page: eight spots city to beach from a fan
  map (units unchecked), to the camera, saved spots, show position. `teleport_to_ground` waits up
  to 15 s held in the air (the waypoint teleport too). Host tests and the trainer's link into
  1.0.2.1 pass (trainer.md "Free camera and teleports").
- Run freecam1: Jason's house is (-2347.3, -5534.0) in the game, (1227, -6097) on the fan map:
  its numbers are not the game's; spots moved by that one offset (estimates) until a second place
  is measured. The store's first write failed in every run ("can't create the mod's folder": the
  game folder had no `mods`); with `mods` made first, freecam1 wrote `mods\zrox-trainer\store.txt`.

## 2026-12-01 PC controls overhaul (pcctl1)
- Mouse dragged back: the look helper's marks (+0x94, +0x90) were never set by the first mouse
  look, so follow-heading fought it; fixed by hooking the rebuild image+0xe4e3d0. Uneven mouse:
  counts taken at the camera's update. Hot-wiring: held-stick knob while a right-stick prompt shows
  (`serverString` getter hook). Key caps over words: widened boxes. Keys per map in the icon movie.
  The title's pad actions put on GTA V's keys. Map cursor by mouse (pause = map mode).
- pcctl1: all hooks in, three key sets, chooser every frame; walking-while-turning, hot-wire ring
  and SPACE boxes unverified (nobody at the mouse).
- Display (same day): `VICTORY_WIDE=native`, `VICTORY_RENDER`, settings menu F6, DLSS SR
  (disp1: error 27 fixed). Run disp1's scripted Enter toggled RAY TRACING six times (Enter changes
  the entry): Probe-Save now presses no Enter while the menu is open.

## 2026-11-29 Screen, frame generation and key prompts
- True widescreen by replacing the title's largest 16:9 mode; arena size rule from crashes
  (5160x2160 and 4416x1848 overflowed; 4248x1776 left 0x480000): 4296x1800 on 3440x1440 (runs
  wide3..wide6). Front-end viewport patch (capture menu4).
- Frame generation (dlssg2: two presented per rendered frame); G-buffer choice fixed (camlook7: one
  2880x1216 frame shut out 2864x1200 ones).
- Key prompts as keys or DualShock icons (`victory::KeyIcon`; first attempt never ran because the
  HUD's own `mx.core::SpriteAsset` wins). Dead end: gradient-ramp textures (glyph2).

## 2026-11-29 Mouse look found by recording raw camera memory
- Mouse look found by recording raw camera memory in one run (camrec1; +0xa70 yaw -0.0105 a frame
  with the stick right) after many single-guess launches failed (camlook1..6, camsnap1..3,
  camprobe, camwatch, stickwatch, actwatch, facemouse: the camera reads no LOOK action inline, adding
  to +0x37fbf0's value, +0x1c70, +0x1c60 or +0x8f3960's output never moved it). Lesson: record raw
  memory in one unattended run and decide offline. camlook7: wanted vs turned +1.08/+0.98.
- Saves: camlook7 on used "Chapter 1 - Jason's House" (SARC0001); the user's slots SARC0000,
  SARC0015 were moved aside to `E:\CGBJ-deps\save-backups\20261129-073229` (unverified whether put
  back).
