# Input, controls and the settings menu

How keys, mouse and pads reach the title on core 3 (larp, `core3/`), and what of the main tree's
input (cores 1-2) is where. The controls table: README.md "Controls"; switches: README.md
"Switches" (Input and controls). The mod menu: [zrox.md](zrox.md), [trainer.md](trainer.md).
Core 3 itself: [core3.md](core3.md).

## Core 3: our input is the default

`crates/larp-hle/src/modules/vinput/` holds the main tree's input, the files as they are in
`crates/victory-hle/src/modules` (the sections below describe them): `gameinput.rs` (the
`gameinput.dll` hub), `gameinput/sony.rs`, `kbm.rs`, `camlook.rs`, `mapcursor.rs`, `vehicle.rs`,
`keyglyphs.rs`; the prompts' movie code is `crates/larp-formats/src/keyglyphs`. What they
asked of the main tree's other crates is answered in `vinput/glue.rs`; their hooks go through
larp's detours (`larp_loader::detour`, `vinput/detour.rs`; a stub sets `eax` for the camera
director's two hooks).

- **Choice:** `VICTORY_INPUT=larp` uses larp's own input (Darner's keyboard and mouse
  `gameinput/mnk.rs` with `bindings.ini`, `menumouse.rs`, `mouselook.rs`, SDL pads); anything else
  ours. Read once at start (`vinput::ours`, log `input: chosen`): the title's `gameinput.dll` and
  the hooks are picked before it runs, so it is a launch variable, as larp's start-only options
  are (`Setting::at_launch`), not an F10 entry.
- **Where larp is switched** (marked `CGBJ (C3INPUT)`, so the author's zips still merge):
  `larp-hle/src/modules/mod.rs` (the module list), `apps/larp/src/run.rs` (our hooks in place of
  `mouselook::install_for`), `larp-hle/src/modules/dstorage.rs` (`unpack`: the icon movie
  rewritten as it is inflated; `read_file_at` reads the title's font), `larp-hle/Cargo.toml`
  (HID features), `larp-formats/src/lib.rs`. larp's own modules are untouched.
- **Switches:** every `VICTORY_` input switch as in the main tree; `settings.toml` of the data
  folder (`[switches]`, our menu's file) is read at start for the input switches only
  (`glue::settings::load`, log `input: a switch from settings.toml`; `VICTORY_SETTINGS=0` none).
  `VICTORY_KEY_GLYPHS` is on unless `0`/`off` (the main tree's launcher set `solid`). The keymap:
  `VICTORY_KEYMAP`, else `keymap.txt` in the data folder (larp's: beside `settings.ini`, the
  folder of `LARP_DATA_DIR`).
- **Keys on core 3:** our key map (below); F10 larp's settings menu, and our F1/F6 (`Settings`)
  open and close it too; F3 larp's performance panel (our stats panel's key; larp's F9 is our
  camera look); F8 free mouse; F9 camera look; with diagnostics F7 larp's frame capture. While the
  F10 menu is open, or while larp makes the title's pipelines (`pipeline::holding_input`), the
  title gets no pad and no keys, and the mouse turns nothing (`glue::menu::input`). Our KEYS page
  is the F10 menu's Keys page, the Z-ROX mod menu is on F4 (the trainer's keys:
  [core3-additions.md](core3-additions.md) "Mod menu (C3MENU)").
- **F10 menu on core 3 (C3MENU2, `larp-hle` `settings/menu.rs`):** pages Game, Picture, Untested,
  Mods, Keys, Benchmark. A value picked waits, marked `*`, until Apply (the buttons under the
  list: Apply, Apply and restart, Discard; or F, the pad's X); B, Esc or F10 with changes waiting
  asks once, then drops them. Apply and restart relaunches `larp` with the same command line
  (`lifecycle::restart_from_menu`, the new process waits for the old one). The Keys page writes
  each key at once. Space picks as Enter and A do. Once larp's pipeline hold lets the title's
  start screen go (or the start screen comes up with no hold), the menu opens there by itself on
  the Game page with Enter game picked: A, Space or Enter closes it and the title gets A once
  everything is let go (`start_tick`, `start_press`). Not with `VICTORY_START_MENU=0`, the
  auto-start or a benchmark. (tests `settings::menu::tests`, `modmenu::tests`, `glue::tests`)
- **Not on core 3:** our settings menu (larp's F10 holds its options; the KEYS page is F10's Keys),
  the key hints on the
  stats panel (the input line goes to the log: `input: in use`), our launcher's focus handling. larp's
  loader frees no held cursor at a crash (the system lets go of a clip when another window comes
  forward).
- Tests: `cargo test -p larp-hle vinput` (the main tree's tests of these modules, and
  `glue::tests`, `keyglyphs::tests::glyphs_are_on_by_default_and_the_pad_set_follows_the_pad`,
  `keyglyphs::tests::icon_elements_are_measured_as_wide_as_their_keys`),
  `cargo test -p larp-formats keyglyphs`.

## Keys and the settings menu of the main tree (a record; its code left on 2026-12-06)

F1/F6 its settings menu (`victory-gpu` `menu.rs`: pages DISPLAY, CONTROLS, KEYS, GAME, APPLY into
`settings.toml`), F3 stats, F4 and F2/F5/F7/F10-F12/Insert Z-ROX, F8 free mouse, F9 mouse look,
Ctrl+F9 the frame recorder. On core 3 the F10 menu holds this (above); `settings.toml`'s
`[switches]` are still read for our input's switches (`glue.rs` `INPUT_SWITCHES`).
`VICTORY_KEYS=<s>:<key>,...` presses keys at times for unattended runs (`90:F6`). The keys page
writes `<scope> <old key> =` and `<scope> <new key> = <outputs>` for every map the default's table
is in; Reset renames the file to `keymap.txt.bak`. (test the_keys_page_writes_lines_the_keymap_reads)

## Hotkeys, benchmark input block, auto-start, focus (main tree; C3BENCH brings the block)

- Every `GetAsyncKeyState` key acts only with one of our windows in front (gameinput `focused()`);
  pads are read whatever is in front, except while a benchmark blocks.
- Benchmark block (`benchrun::blocking()`): `Hub::poll` sets every host pad to rest but connected,
  takes every key and the keys' pad away (`blank`); the mouse is never held. Esc held 2 s with our
  window in front asks for the abort (`EscHold`). (tests
  `a_benchmark_keeps_every_input_from_the_game`, `esc_held_two_seconds_asks_once`)
- Auto-start (`VICTORY_AUTOSTART=1`): A pulses as from the stand-in pad and pad 0 until play;
  focus kept off the title's window while it runs (lifecycle.rs). Runs benchab1-6.

## PlayStation pads (`gameinput/sony.rs`)

- DualShock 4 (054C:05C4/09CC/0BA0) and DualSense (054C:0CE6/0DF2) are read over HID, USB and
  Bluetooth, report layouts as Linux's `hid-playstation` reads them; a thread looks for them every
  2 s (`HidD_GetHidGuid`, SetupAPI) and one reads each. Square X, cross A, circle B, triangle Y,
  Options Menu, Share/Create and the touchpad's click View, PS the Xbox button (the Z-ROX menu).
  Rumble: the motors' output report (Bluetooth with CRC-32). (tests
  a_dualsense_on_usb_reads_as_an_xbox_pad, both_pads_read_on_bluetooth,
  rumble_reports_put_the_motors_where_the_pads_read_them)
- XInput keeps its slots: the n-th Sony pad fills slot n only where XInput has none, so a pad a
  tool (Steam, DS4Windows) already shows as an Xbox pad is not read twice. `VICTORY_SONY_PAD=0`
  leaves them to such a tool. Lines: `PlayStation pad connected` / `disconnected`, `pad slot:
  driven by`. (code gameinput.rs)
- **Icons**: `VICTORY_PAD_GLYPHS=auto` (the default) draws PlayStation icons when a Sony pad was
  seen by the time the icon movie is read (~9 s), else Xbox's; `xbox` or `ds4` fixes them (log
  `the pad's icons picked by the pad connected`). The icons are drawn into the movie with the key
  caps, so KEY ICONS off leaves the title's Xbox icons. A pad connected later needs a restart for
  its icons. (unverified)

## Map cursor (`mapcursor.rs`)

- The title's map handler (vtable image+0x61bae50, Update slot +0x38 = image+0x2322ea0) puts the
  white cursor in the view's middle every frame through SetCursorNorm image+0x23246d0(handler,
  &[x, y] 0..1) (call at image+0x2323392); the stick pans the map under it.
- SetCursorNorm is hooked: once the mouse moved on an open map, each call gets the mouse's point
  instead (counts / 1920 and / 1080 x `VICTORY_MAP_CURSOR_SPEED`, 0..1, reset to the middle when
  the map opens), the cursor is shown (image+0x23240c0, handler+0x159) and the map camera's
  blip-snap is held off (camera+0x48b, checked at image+0x22da95c). The title converts it to the
  world itself (image+0x2324f00), so the waypoint lands under the cursor. Keys (WASD) stay the left
  stick and pan; on the map the left button is A (waypoint), the right B, the middle X, the wheel
  the triggers (zoom: unverified). `VICTORY_MAP_CURSOR=0`: the older map mode below. Lines: `map
  cursor: the map is up`, `the mouse moved the map's cursor`, `the map closed`. (test
  on_the_map_the_mouse_moves_its_cursor_and_the_keys_the_map)
- **The pick in the camera's viewport** (C3MAPCUR, core 3): SetCursorNorm makes pixels with the
  device's size (image+0x22da840), but the pick (image+0x2324f00 -> image+0x2a7d690,
  `2 * px / camera+0x19a44 - 1`), the blip test and the camera's cursor use the map camera's
  viewport. With a render size under the output (2580x1080 under 3440x1440 at 0.75) waypoints
  landed at 4/3 of the cursor's distance from the top left (the user's play, 2026-12-06). The hook
  passes fractions x camera/device and puts the fractions back at handler+0xa8, for the pad's
  centre too. Line: `map cursor: the cursor's pixel size and the map camera's viewport` (once an
  opening, with both sizes). (test the_pick_uses_the_map_cameras_viewport)
  The size function's first argument is the set-cursor path's own (C3MAPCRASH): the scene getter
  image+0x23243c0 on the handler's holder (its object at holder+0x10, class-checked), never 0:
  the size function walks that object's parents (+0x70, image+0x144f21d00) and a null one faults
  (the user's map crash, 2026-12-06). No scene: no correction that frame. (test the_layout_is_1_0_2_1s)
- **The reticle at the cursor** (C3MAPRETICLE, core 3): the pick, the blip test and the blips'
  icons (image+0x2a7d600: projection / camera+0x19a44) all use the cursor's pixels in the view, so
  they agree; the white reticle does not come from them. SetCursorNorm hands the pixels to the map
  camera (image+0x2a7ebe0), and the map renderer finds the reticle's world point on the GPU
  (image+0x2a696e0 -> image+0x2a69120, constants: the pixels and 1 / the depth view's size,
  `[[renderer+0x7b8]+8]+0x38` u16 pair >> the view's mip): its uv is pixels / texture. The texture
  has the display mode's size (larp reports 3840x2160 to the title, `larp_gpu::dxgi`), so under a
  3440x1440 view the reticle sat at (0.896, 0.667) of the cursor's distance from the top left, and
  destinations and hovered blips lay down-right of it (the user's third report, 2026-12-06). The
  depth pick is hooked: its pixels are scaled by texture over view (both callers pass handler+0x140
  pixels: the reticle, and the query image+0x2a7ebc0), for the pad's centre too;
  `VICTORY_MAP_RETICLE=0` off. Check, every 0.5 s with the cursor still: the reticle's world point
  (renderer+0x880) projected back with the icons' projection, its distance from the cursor
  (handler+0xa8) in view pixels. Lines: `the reticle's depth texture and the cursor's view` (once an
  opening), `the reticle checked against the cursor` (first check), `the map closed` with
  `reticle_checks`, `reticle_off_mean_px`, `reticle_off_max_px`. (tests
  the_reticle_is_picked_at_the_cursors_fraction_of_the_depth_texture, the_layout_is_1_0_2_1s)
  Not the ring's offset (C3MAPRING is). Needed: the 14:55 play's texture was 3840x2160
  (`scaled=true`, the 20:15 one's 3440x1440) and its destinations landed on the cursor; its checks
  show outliers (`reticle_off_max_px` 38332, one 1.8e18), not explained.
- **The white ring** (C3MAPRING, core 3; `mapcursor.rs`): the ring is not drawn by the map
  renderer but by the title's UI prefab `map_scripted/controls/map_cursor` (`data.rpf/data/ui/
  ui_content.rpf`, RBF0): a Viewbox stretched over the screen holding a 3840x2160 canvas whose
  panel `PAN_Map_Cursor` (image `IMG_MapCrosshair`, 256 px, margins -128) takes Left and Top from
  the cursor's `ScreenPositionX/Y` (handler+0x140/+0x144, observable floats set through
  image+0x23247b0). The Viewbox fits the 16:9 canvas into 21:9 by height, centred, so on 3440x1440
  the ring sat at pixels x 2/3 + (440, 0) while pick, hover, icons and destinations were at the
  pixels (14:55 play, C3MAPDEST: cursor 2691,1212 = destination to 1e-5; the ring at 2245,808).
  Patching the prefab as it is read (C3MAPCANVAS) never ran: no read of it was seen in DirectStorage
  or the title's zlib inflate image+0x5532220. Now the title's five readers of those pixels (update
  hover 0x2322fec, drag start 0x23240fa, depth query 0x232415d, fractions 0x2324356, pick
  0x2324f1d: `vmovsd xmm, [reg+0x140]`) read a slot of ours near the code (RIP-relative, same
  length); after each set-cursor call the slot gets the pixels the title stored, and the
  observables get the ring's canvas place ((fraction x view size - offset) / scale) through the
  title's setter, so the UI is told. The camera hand-off inside the set-cursor function still reads
  the pixels. `VICTORY_MAP_RING=0` off. Lines: `the title's readers of the cursor's pixels read our
  slot` (install, `on=true`), `the ring's panel placed on the crosshair's canvas` (once an opening).
  (tests the_ring_is_placed_on_the_canvas_where_the_viewbox_draws_the_cursor, a_moved_reader_...)
- **Set Destination watched** (C3MAPDEST, core 3, measurement): Set Destination takes the depth
  query's world point (image+0x2325160 -> image+0x2325400(handler, &world)), the same depth pick
  as the reticle's (image+0x2324150 -> image+0x2a7ebc0). Logged per destination: the cursor, the
  destination's and reticle's world points and their projections, the pixels, the camera's size. Line: `a destination set (C3MAPDEST ...)`. 14:55
  play: all at the cursor (`dest_at` = `cursor` to 1e-5, `same_camera=true`).
- **The map's keys** (C3MAPKEYS, core 3): while the map is up the keys and their glyphs are the
  on-foot map's (`Kbm::mode_shown`), whatever the player is in: in a car W/S are the triggers,
  which zoom the map (the user, 2026-12-06). (test on_the_map_the_mouse_moves_its_cursor_and_the_keys_the_map)
- **The hover radius** (C3MAPHOVER, core 3): each map frame the blip test (image+0x2324d50, the
  cursor's pixels at handler+0x140) hovers the nearest blip within `[[image+0x74fc260]+0x154]` px
  (image+0x2324580, squared), and Set Destination takes that blip. A pad's cursor snaps onto it;
  the mouse's does not (`NO_SNAP`), so a blip ~180 px off was picked unseen (the user, 18:58).
  While the mouse drives, the radius is 3 % of the view's height (`VICTORY_MAP_HOVER`), never
  above the title's. Line: `the hover radius (C3MAPHOVER)` (both, once an opening).
  (tests the_mouse_picks_a_blip_only_near_its_cursor, the_layout_is_1_0_2_1s)
- larp's `mouselook.rs` hooks the same SetCursorNorm (and `look_pull` = our rebuild below); it is
  installed only with `VICTORY_INPUT=larp`, so the two never stack.

## Maps and vehicle detection (`kbm.rs`, `vehicle.rs`)

- Six maps (on foot, car, motorbike, boat, helicopter, plane), GTA V PC layout, hints generated
  from the bindings; `keymap.example.txt` (repository root) is the defaults (a test keeps them
  equal). (test the_titles_actions_are_on_gta_v_keys)
- **Vehicle detection**: player ped global image+0xab56e38; the ped's vehicle through the lookup
  leaf image+0x4dd7540 (`(id & 0x3e0000) == 0x60000`, slot table image+0xabbeed8, part `slot *
  store[+0x478] + store[+0x470]`, `part[+0x10] & 0x20` then `part[+0x898]`); type byte at
  vehicle+0xFA (VEHICLE_TYPE table image+0x6503180: 0 car, 1 plane, 5 heli, 7 bike, 9 boat).
  Memory is read with `ReadProcessMemory` on core 3 (`glue::read_title_memory`).
- **The map follows the reading only** (C3MAPFOLLOW): F presses Y and switches nothing while
  there is a reading (with none, F switches on foot / last vehicle); End picks by hand until the
  reading changes. Measured (`play`): the reading changes 3-7 s after a get-in's F, 2-4 s after a
  get-out's, late in the animation; the writer of bit 0x20 / `+0x898` was not found statically.
  (test f_on_foot_with_the_reading_on_foot_never_shows_the_car_map)
- Mouse as stick (outside camera look): made at the title's pad read (`kbm::read_look`,
  `gameinput` `State::look`); the title's stick dead zone is 0.25 (pad constructor image+0x5b15fe0,
  radial dead zone image+0x1fede0). (unverified)

## Mouse look (`camlook.rs`, `kbm.rs`)

- On by default (`VICTORY_CAMERA_LOOK=0` off, F9). Turn in radians = `mouse degrees` x
  sensitivity x counts. Class 0x1f13c983 is the on-foot and boat camera (vtable image+0x65b60b0,
  orientation block at camera+0x1250).
- The gameplay director (vtable image+0x65b6020; constructor image+0x5bcc730, destructor
  image+0x420e480, both hooked through one entry with the index in `eax`) holds the active camera
  at +0x910.
- Cameras turn through a look helper. Its per-frame rebuild image+0xe4e3d0 (called by the on-foot
  and boat camera's update at image+0x420a142 with the helper at camera+0x1cc0, and at
  image+0x3220cd3 with +0x2d0) builds the turn at helper+0 (yaw), +4 (pitch) and marks look input
  present (+0x94) and its time (+0x90 = the title's clock [0x14abbef40]). (unverified)
- The rebuild is hooked: after it the mouse's turn is added to every helper rebuilt that frame
  (a helper twice in one frame gets the same turn), and the helper is marked as a stick marks it
  (+0x94, +0x90, +0x8c = 1.0). Without the marks the camera's follow-heading logic pulled back
  against the mouse. Log every 30 s: `look helpers the mouse turned` with `outside_active_camera`.
  (test the_mouse_turns_the_active_cameras_helper_and_marks_it)
- **Vehicle auto-centre**: camFollowAutoCenter's update image+0xb69900(this, reset) (only caller
  image+0x7c5dc0) springs a vehicle camera back behind the vehicle. Hooked: while the player is in
  a vehicle and the keyboard and mouse are in use, a non-reset update holds the camera at its
  current heading and pitch. A pad gets the title's re-centring. `VICTORY_VEHICLE_AUTO_CENTER`:
  `mouse` (default), `off`, `on`. Log `vehicle_centres_held`. larp's mouselook does not port this.
  (test a_held_auto_centre_rests_at_the_current_angles)
- Counts are taken at the camera's own update (`kbm::camera_turn`); while a camera took the mouse
  in the last 700 ms, pad reads leave the counts.
- **Held stick (knob)**: while a prompt shows a right-stick icon, a selection wheel is held, or a
  `StickHold` key is down, the mouse is the right stick held like a knob (400 counts full). The
  prompt is known by the icon movie's right-stick icons naming their keys child `victory_rs`; the
  chooser reads `flash.system.Capabilities.serverString`, whose native getter (image+0x4d096d0)
  is hooked to count calls; a call in the last 400 ms = "a prompt wants the right stick held".
- **Map mode** (only with `VICTORY_MAP_CURSOR=0`): the title paused (its game clock the same over
  two frames, `Stillness`; on core 3 larp's frame count, `larp_gpu::frame::current`) gives no camera the mouse; a View key arms map mode while paused,
  the mouse is then the left stick as a speed. (test a_clock_standing_still_over_two_frames_is_a_pause)
- Not handled: look input switched off by a script.

## Key glyphs on prompts (`keyglyphs.rs` in hle and formats)

- The title's button icons are vector shapes in the Scaleform movie `input_icons` (data.rpf, zlib,
  28,148 bytes inflated); classes `platform_xbsx.input_icons.Main_Button_N` (4-11 d-pad, 12-20 left
  stick, 21-29 right stick, 30-33 A B X Y, 34-37 LB LT RB RT, 38/39 Menu/View). The movie is
  rewritten as the game reads it (same length) with key and DualShock sets, letters from the game's
  font `robin_pro_bold` read at run time (nothing committed). On core 3 the rewrite sits in larp's
  DirectStorage `unpack` (zlib-only requests are never in larp's decoded store).
- The icon classes extend our class `victory::KeyIcon`, which shows keys or pad icons by the case
  of the platform name the title builds from `Xbsx` (image+0x6778a46, getter image+0x58035e0; log
  "icon code read the platform name"). Icons are pure black and white.
- `victory key-icons <folder> --game <dir>` (main tree): every bindable key's cap as PNG/SVG.
- The title gives each icon in text a 64.0 box (image+0x615a3d8) in image+0x2a52d80; that function
  is hooked so a wide key's box is as wide as its keys (SPACE 124.25, SHIFT 114.25, CTRL 106.25 of
  64); pad icons keep the square. (test wide_keys_get_wide_text_boxes)
- List and bar prompts ("[SPACE] TURN OFF", "[F] VOLUME (LOW)") are an icon element (vtable
  image+0x619d9a0: draw slot 9 image+0x58c9570, measure slot 16 image+0x5c9b9b0) followed by a
  text element. The element's layout width is its content size (+0x24c, image+0x1be3bb0), which
  image+0x1be4230 gives as `n * 64 + (n - 1) * (gap + 8)` for n icons, whatever the keys; the
  draw widens each box (above), so a SPACE cap ran over the text after it ("SPACE URN OFF").
  Core 3 hooks the width's store (image+0x1be4717, `add ecx, edx; mov [r8], ecx`, the icon list
  in `rsi`): with the keys shown, each icon adds its box past 64 (SPACE 125, so the text starts
  61 later; F adds nothing). The draw spreads icons over the measured width less their boxes, so
  gaps keep their size. An element measured while the pad was in use keeps the square until its
  text changes. Log: `measured_wide` in the 30 s line "key glyphs: text boxes widened for wide
  keys, icon elements measured wide, ..." and the first 8 as "an icon element measured as wide as
  its keys". Core 2 (`victory-hle`) does not have it. (test
  icon_elements_are_measured_as_wide_as_their_keys; unverified in a run)
- **Key sets per map**: the icon movie carries several key sets as hidden children `vk<s>`; the
  platform name's case picks the set (`Xbsx` pad, `XBSX` set 0, `XBSx` set 1, ...). Run pcctl1:
  `maps=ON FOOT:0, CAR:1, MOTORBIKE:1, BOAT:1, HELICOPTER:2, PLANE:2`. (test
  the_titles_icon_movie_gets_keys)

## Key map (`kbm.rs`, `keymap.example.txt`)

- Every pad button has a key in every map; the title's actions sit on GTA V's PC keys: map P/M (V
  kept); Focus Caps Lock; partner menu Alt (+ X switches character); holster Tab and 1; quick swap
  = wheel while aiming (`SwapWeapon`); R X (reload; in melee block and counter); vehicle: lights H
  -> B, duck X, radio Q -> D-pad left, item wheel Tab -> LB, shoot left button -> RB, aim right ->
  LB (assumed), side kick R -> X, signals arrows; next vehicle map End; Enter A in every map
  (`EVERY`). Wheel keys (Tab, Alt, Q) press `StickHold`. A key pressing two buttons (Caps Lock)
  names neither on prompts (`key_for`). (test the_titles_actions_are_on_gta_v_keys)
- **Left button (C3ATTACK, `weapon.rs`)**: the title fires with RT (`INPUT_ATTACK`), but unarmed
  RT grapples and X (Square) attacks (`INPUT_MELEE_ATTACK`, tap light, hold heavy): its control table
  `data.rpf/data/control/common.rpf/3557263f88ce0394.zmt`, decoded in `weapon.rs`. Left click
  (`Attack`) sends RT with a gun in hand (or nothing read), X (`VICTORY_MELEE_BUTTON=B`: B) unarmed or
  with a `weapon_melee_*`, chosen at the press; H is RT (the grab; RT's key cap). The hands are read
  from the title's memory with the vehicle (layout and signatures in `weapon.rs`). The keys page's
  old `foot Mouse1 = RT` is read as today's default. Lines: `weapon in hand` (each change), `input
  (30 s)` (`attack_rt`, `attack_melee`). C3MELEEX: the `play` run (23:17) read the hands right
  (RT 41 with the revolver) but its 59 B presses unarmed never attacked; the user attacks with
  Square (X): X since. (tests `weapon::tests`, `kbm`)
- **The input in use (C3PADSWITCH, `gameinput.rs` `PadUse`)**: keys and the mouse take over at once;
  a pad only on a newly pressed button or a stick or trigger past 0.5 for 100 ms (was: any change
  past 0.3; the `play` run's DualShock 4, lying by, turned the prompts to the pad's 11 times, 7 in
  2 s in a store). Lines: `input: a pad took over from the keys` (its cause; the first 20),
  `to_pad` in `input (30 s)`. Unverified in a run. (test a_pad_counts_only_when_played)
- Not mapped: GTA V's key combos, weapon slots 2-9, radio station keys, cinematic camera.
- Unverified (a hand at the mouse): vehicle aim/handbrake buttons, no pull back while walking and
  turning or driving, the hot-wire ring's held stick, SPACE prompt boxes.
- How others did it: E:\Darner (larp's `mnk.rs`, `mouselook.rs` and `menumouse.rs` are ports of
  it) turns every look helper, skips the vehicle auto-centre and hooks SetCursorNorm the same ways.
  E:\VIctory-xmem-main reads Sony pads over HID as `sony.rs` does.
