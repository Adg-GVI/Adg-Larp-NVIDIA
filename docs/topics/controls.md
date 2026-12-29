# Input, controls and the settings menu

How keys, mouse and pads reach the title, and what the button prompts show. Switches: below.
The mod menu: [zrox.md](zrox.md), [trainer.md](trainer.md). Core 3 itself:
[core3.md](core3.md).

## Our input is the default

| Part | Where |
|---|---|
| Keyboard, mouse, prompts: truekeys, imported | `crates/larp-controls` ("Keyboard and mouse" below) |
| Pads, the keyboard as a device, the Z-ROX page, which device is played with | `crates/larp-hle/src/modules/vinput/` (`gameinput.rs`, `gameinput/sony.rs`, `keyboard.rs`) |
| What joins them to larp's menu, bench and settings | `vinput/glue.rs` |
| The icons' drawing (keys, DualShock 4) | `crates/larp-formats/src/keyglyphs` |

- **Choice:** `VICTORY_INPUT=larp` uses larp's own input (Darner's keyboard and mouse
  `gameinput/mnk.rs` with `bindings.ini`, `menumouse.rs`, `mouselook.rs`, SDL pads); anything else
  ours. Read once at start (`vinput::ours`, log `input: chosen`). The two never stack: only one's
  hooks go in.
- **Where larp is switched** (marked `C3INPUT`, so the author's zips still merge):
  `larp-hle/src/modules/mod.rs` (the module list), `apps/larp/src/run.rs` (our hooks in place of
  `mouselook::install_for`), `larp-hle/Cargo.toml` (HID features), `larp-formats/src/lib.rs`.
- **Switches:** `VICTORY_KEY_GLYPHS=0` (the title's own icons), `VICTORY_PAD_GLYPHS`,
  `VICTORY_SONY_PAD`, `VICTORY_RUMBLE`; `settings.toml` of the data folder (`[switches]`) may hold
  them too (`glue::settings::load`; `VICTORY_SETTINGS=0` none). Everything about keys and mouse is
  in `controls.txt` instead.
- **larp's keys:** F10 its settings menu, and F1 and F6 open and close it too; F3 its stats
  ([ui.md](ui.md) "The stats"); in the capture and diagnostics builds F7 its frame capture
  ([replay.md](replay.md) "The capture build"). While the F10 menu is open, or while
  larp makes the title's pipelines (`pipeline::holding_input`), the title gets no pad, key or mouse
  (`glue::menu::input`, `larp_controls::set_held`).
- `VICTORY_KEYS=<s>:<key>,...` presses keys at times for unattended runs (`90:F6`, `10-12:W`, `20:0xDB` by virtual key);
  `<from>-<to>:Pad` is as if a pad were played with, then the keys again; `<from>-<to>:Keys` leaves out the stand-in
  pad's buttons that go with the keys, as for a player at a keyboard. The seconds count from
  input's start; with `VICTORY_KEYS_FROM=load` (and `VICTORY_CLOCK`) from the save's load, so
  shader compiles at the start do not use them up.
  `VICTORY_KEYS=@<file>` takes them from lines added to the file while the game runs (`F10`, `W 2000`, `mouse 0.5 0.4 left`,
  `wheel 3`): who drives the run looks first and presses then.
- Tests: `cargo test -p larp-controls` (its `tests/title.rs` puts every hook into the title's file,
  laid out as an image and never run, and wants no problem), `-p larp-hle vinput settings`,
  `-p larp-formats keyglyphs`.

## The F10 menu (C3MENU3, `larp-hle` `settings/menu.rs`)

What it does; how it looks: [ui.md](ui.md) "The menu".

| Part of `settings/menu/` | What |
|---|---|
| `menu.rs` beside it | the state, what each press, click and drag does, the calls into add-ons |
| `options.rs` | the values picked and waiting, Apply, Undo, what this card or generator offers, the rumble |
| `preset.rs` | the row over the Quality tab's options that picks their levels together: [presets.md](presets.md) |
| `controls.rs`, `openers.rs` | the Controls page and its wait for a key; the keys that open the add-ons' menus |
| `view.rs` | the state as a `larp_ui::menu::View` |
| `paint.rs` | the drawing thread: asleep while the menu is closed; draws when the view, the pointer or the picture's size changed, else once a present while something moves, 120 times a second at most |
| `pointer.rs`, `start.rs`, `pause.rs` | the mouse; the start screen; the way out of the title's pause menu |

- **Tabs:** Game (Enter game or Back to the game, Controller rumble, Restart, Exit), Picture and Quality (the options of
  `settings.ini` under the headings of `larp_game::settings` `Setting::section`), Addons ([addons.md](addons.md)), Controls.
- **A value picked waits** for Apply (the user, 2026-12-06). Apply, Apply and restart (when something waits for a restart)
  and Undo work from every page. Closing with changes waiting asks: Apply, Discard, Stay. Restart, Exit and Reset ask
  too. The rumble, the keys and the mouse's settings count at once.
- An add-on's switch waits like any value and is written as `addon_<name>` in `[addons]`. A on its row opens its page if
  it has one, and the button beside the switch its menu, or the page; the page's rows and the add-ons' states are asked for four times a second, on the drawing thread and
  without the menu's lock, as are the presses on them. `larp_addon::close_menu()` in a press closes the menu.
- An option the environment fixes is dim, marked `fixed`, with the variable's name beside the list. Ray tracing's On is
  refused on a card without it.

| Does | Keys | Pad | Mouse |
|---|---|---|---|
| Open, close | F10, F1, F6 | | |
| Move | Up, Down (held: repeats), Page Up, Page Down, Home, End | D-pad, left stick | the pointer; the wheel scrolls |
| A step of the value | Left, Right | D-pad, left stick | the value's arrows, its track |
| Switch, press, open the list of values | Enter, Space | A | left button |
| Back | Esc | B | right button, the crumb |
| Tabs | Q, E, Tab, Shift+Tab | LB, RB | the tab |
| The add-on's button ("Open menu", "Settings") | M | Menu | the button |
| Apply; Apply and restart; Undo | F; R; Z | X; Y; View | the bar |

- While it is open the title gets no pad, key, mouse button or wheel, and after it closes none until all is let go.
- `larp_hle::settings::open_menu()` and `exit_game()` do from the title's own menus what F10 and Exit game do.
- **The start.** Once the pipelines' hold ends (or the start screen comes up with none) the menu opens on Game with Enter
  game picked; not with `VICTORY_START_MENU=0`, the auto-start or a benchmark. Enter game closes it and presses A for
  0.25 s every 1.5 s until the title has left the screen: the title misses presses for up to 10 s after the hold.
  - The sign that it is left: 0.5 to 0.7 s after the A it takes, the title opens `pack\core_restofworld*` (DirectStorage)
    and asks for the owned add-ons' licences (XStore; from its story session's entitlement manager, image+0x2929500);
    neither comes before. A player character counts too.
  - None while the pipelines still hold (they follow by themselves when the hold ends), none before the title's own
    first setup is done, and no more once the player presses anything, the menu opens or 60 s are over.
  - Lines: `start: Enter game`, `start: title screen left after N presses, T s`, or why it stopped.
- Tests: `cargo test -p larp-hle --lib settings vinput`.

## Keyboard and mouse (`crates/larp-controls`)

From truekeys 0.2.2 (<https://github.com/FiveNine/truekeys>, MIT, commit 2eec572; `LICENSE-MIT`,
`THIRD-PARTY.md` in the crate). Left out: its loader, installer, updater, settings window and its own
hook library's injection. larp maps the title, so `install` goes in before it runs; the engine starts
with the title's first lookup of an interface file.

- **Keys are native.** The title has a keyboard device and an input table it fills from the console;
  a key of `[native]` takes the place of the pad's button in an action's source list, and the title
  decides which actions count when, as with a pad. The rest (`[foot]`, `[car]`, ...) sets the title's
  own actions per what the player is doing. Two lines are still a stick: a motorbike's and bicycle's
  lean (`Num8`, `Num5`), since the lean actions alone don't lean.
- **The mouse is native.** Raw counts (`mouse.rs`, `WM_INPUT`) are added to the heading and pitch a
  camera is about to turn by, inside its own update (`camera.rs`; the look block's rebuild
  image+0xe4e3d0, called at image+0x3220cd3 and image+0x420a142): counts x 0.0007 rad x sensitivity,
  less when zoomed. No stick, curve, dead zone or frame of lag. Menus: the Windows cursor moves the
  title's focus. The world map: its own cursor and camera functions (below).
- **Where a stick is left:** the weapon wheel, the lockpick and hot-wire minigames and the cable at
  the safe have only a stick in the title, so the mouse is a pointer held there. `camera = look`
  (not the default) is a stick too.
- **The step runs in the title's pad update**, so the hub's one pad, which is always there, stays
  (`gameinput.rs` `FALLBACK`).
- **Every place is checked** against build 1.0.2.1 byte for byte; one that differs is left alone, with
  a `WARN controls:` line (`larp_controls::problems`).

**Bindings.** The defaults are truekeys' own, `bindings/default.txt` (its head explains the format).
The player's changes are in `controls.txt` in the data folder, in the same format over the defaults,
read again within a second of a change. The F10 menu's Controls page writes it:

- a group under the other (Everywhere, On foot, Vehicles, Weapon wheel, Menus and map) with each key's
  functions by name. A, Enter or a click waits for a key or mouse button; the whole function moves with
  everything it does (`[keys]`: `foot Space = J`). If the key had another function in the group, the
  two change places and the page says so; a key used in another group at the same time is named. F1,
  F3, F6, F7 and F10 are refused, and the keys that open the add-ons' menus;
- "The add-ons' menus": the key of each ([addons.md](addons.md) "The key of a menu"), kept by the add-on, not here;
- "Mouse": sensitivity (also aiming, in vehicles, up and down, the wheel's pointer), inversion, the
  vehicle camera's swing back. Left and Right change a value, A opens the list of them;
- Reset asks; the file is kept as `controls.bak`.

(tests `bindings::tests`, `config::tests`, `settings::menu_tests::the_controls_tab_lists_every_group_and_the_mouse`)

**What a press opened, Esc closes (C3NIGHT, `closing.rs`).** The vehicle and radio menu is a toggle of ours on Q (the pad's D-pad left, held on as
F15), so the title is still in the car while it shows, and Esc there was only its pause and cinematic camera, which it ignores under that menu: in the
user's play of 2026-12-27 it stayed open from one press of Q to the end. `[radio] Esc = close` turns the toggle off. The key is kept from the title from
the press until it is let go (`hide_closing`, called where `gameinput.rs` hands the keys on), or the same press would pause as the menu closes; a key
already down as the menu opens closes nothing. Line: `TOGGLE all off (its closing key)`. (tests `closing::tests`, `config::tests::c3night_...`)

**One device at a time (C3PADSWITCH).** A key natively bound has its pad button's place, so the pad's
lists must come back when a pad is played with. `vinput/keyboard.rs` `InUse` says which device was used
last: a key, a mouse button or 40 counts of movement within a quarter second; a pad only by a newly
pressed button, or a stick or trigger past 0.5 for 100 ms (`gameinput.rs` `PadUse`). At a change
(`set_pad_in_use`) the engine puts the title's own lists back, or ours, lets go of what it held, has the
title work its routing out again, and the prompts are made again (`engine.rs` `swap_lists`). While the
Z-ROX menu is open the keys are its (`set_keys_away`) and the mouse still looks. Lines: `input: a pad
took over from the keys` (its cause, the first 20), `switches from the keys to a pad` (every 30 s).

**After any change of a source list** (a device switch, a key moved, our lists put back after the
title's own rebuild: `engine.rs` `mark_routing`) the title's prompts are filed again (`sources.rs`).
The title keeps its on-screen prompts in groups by the source of their action and looks the group up
again to take a prompt out, so a list swapped in between left a freed prompt behind and crashed the
title (image+0x613b56, run truekeys4). The prompt manager (image+0x9e25800) is made to file them all
with its own function (image+0x56e1b90), under its lock, before its next walk. Line: `prompts: filed
again by their new sources`, with the prompts per source before and after; `dead_after` must be 0.

**Starting the game.** Enter game and the auto-start press the pad's A and, since "accept" is off the
pad while the keyboard is in use, the key of the title's accept action (`bindings::accept_key`).

## Hotkeys, benchmark input block, auto-start, focus (main tree; C3BENCH brings the block)

- Every `GetAsyncKeyState` key acts only with the game's window in front ("The game's window" below);
  pads are read whatever is in front, except while a benchmark blocks.
- Benchmark block (`benchrun::blocking()`): `Hub::poll` sets every host pad to rest but connected,
  takes every key and the keys' pad away (`blank`); the mouse is never held. Esc held 2 s with our
  window in front asks for the abort (`EscHold`). (tests
  `a_benchmark_keeps_every_input_from_the_game`, `esc_held_two_seconds_asks_once`)
- Auto-start (`VICTORY_AUTOSTART=1`): A pulses as from the stand-in pad and pad 0 until play;
  focus kept off the title's window while it runs (lifecycle.rs). Runs benchab1-6.

## The game's window (`crates/larp-loader/src/game_window.rs`, C3OPEN)

- "Is the game's window in front" has one answer, `game_window::front`: the window in front is this
  process's and has one of two marks (window properties). `larp.wndproc` is on every window the title
  makes, for its whole life (`larp-hle` `lifecycle.rs`); `larp.fallback` is on larp's own window where
  the title made none (`larp-gpu` `host.rs` `make_window`). The second has a name of its own because
  `title_window` takes the first window with `larp.wndproc`, and a window the title makes later must
  win over larp's.
- The process alone does not tell: Windows counts a console's window as the first process's of that
  console. larp is that process after a double click on `larp.exe` or a start by `probes\Run.ps1`, not
  from `GTA6_Larp.bat` (that console is cmd's). A classic console (`ConsoleWindowClass`) has a client area
  the cursor could be held in; Windows Terminal's `PseudoConsoleWindow` is 0x0.
- What goes by it: the keys and the hold on the mouse (asked once a poll, `vinput/gameinput.rs`
  `Host::keys`), the raw mouse, the wheel and the mouse's buttons (`larp-controls` `os::our_window`), the
  F10 menu's pointer and its wait for a key (`settings/menu/pointer.rs`, `glue.rs`), the first-person menu's pointer (`larp-fpv`), larp's own input, and the trainer,
  which looks for the two names itself (`zrox-rt` `win32.rs` `focused_window`: a freestanding image).
- A window with no client area (minimised) is no hold: `mouse::hold` lets the cursor go.
- Lines: `controls: the mouse is held in this window` (`hwnd`, `class`, `client`), once each time the window
  is another than the last held one: `class=sgaWindowClass`, the title's. `input: a window of larp's that is
  not the game's is in front` (`class`, `spell`) and at its end `... is no longer in front` (`spell`, `ms`,
  `polls`): the first 20 spells, then each hundredth.
- Seen by switching (classic console, the front changed by a script): before, the cursor was held in the console in 232 of
  232 samples (c3open2); now in 0 of 233, with the console beside the game or not (c3open10, c3open3).
  (tests `bench::tests::only_a_window_the_title_made_is_the_game_s`,
  `another_window_of_larp_s_in_front_is_counted_by_spells`)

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
- **Icons**: with a pad played with, the prompts show the DualShock 4's buttons if a Sony pad was
  seen, else Xbox's; `VICTORY_PAD_GLYPHS=xbox` or `ds4` fixes them. Looked at live: a pad connected
  later needs no restart. `VICTORY_KEY_GLYPHS=0` leaves the title's Xbox icons.

## Map cursor (`larp-controls` `worldmap.rs`, `mapview.rs`)

- **Moving it** (`worldmap.rs`, truekeys): the mouse moves the map's own cursor, W A S D and a
  left-button drag pan, the wheel zooms about the cursor, a click sets a waypoint: through the map's
  own functions, in its update (image+0x2322ea0), no stick. The cursor's per-frame return to the
  middle (call at image+0x2323392) is given the mouse's point instead.
- **Getting it right at our picture sizes** (`mapview.rs`, ours; for a pad's cursor too). The title
  mixes four sizes that are one on the console:
  - the pick (C3MAPCUR): the set-cursor function image+0x23246d0 makes pixels with the output's size
    (image+0x22da840), the pick and the blip test read them with the map camera's viewport
    (camera+0x19a44). With a render size under the output waypoints landed short. The function is given
    the fractions x camera / output, and the fractions are put back (handler+0xa8). The size
    function's first argument is the title's own scene getter's, never 0 (C3MAPCRASH);
  - the reticle's world point (C3MAPRETICLE): found at pixels / depth texture (image+0x2a69120), a
    texture of the display mode's size. Its pixels are scaled by texture / view;
  - the white ring (C3MAPRING): a UI prefab on a 3840x2160 canvas fitted by its height, so off the
    cursor at 21:9. The title's five readers of the cursor's pixels read a place of ours, and the ring
    gets its place on the canvas through the title's setter (image+0x23247b0);
  - the hover radius (C3MAPHOVER): Set Destination takes the hovered blip, which a pad's cursor snaps
    onto and the mouse's does not. While the mouse has the cursor the radius is 3 % of the view's
    height, never above the title's (image+0x2324580).
  Lines, once an opening: `map: the size its cursor's pixels are made with`, `map: the depth texture
  its reticle is found in`. (tests `mapview::tests`)

## Button prompts (`glyphs.rs`, `icons.rs`, `library.rs`, `boxes.rs`)

- The title draws its prompts from the movie `input_icons`, by number. At the start a library is made
  from the player's own game (its icons, caps with the letters of its font, the DualShock 4's
  buttons): pad icons keep their numbers, keys on their own are 1000+, combinations 2000+, the
  DualShock 4's 3000+, a pad button's keys 4000+. Nothing of the title is in the repository. Line:
  `prompts: button icons made`.
- The title's lookup of the movie is answered with ours; each prompt's number is picked as it is drawn,
  by the action it names, the bindings, what the player is doing and the device in use.
- **At a change of device or binding** the title makes every widget again by its own refresh
  (`make_prompts_again`): bit 4 of an interface's byte +0x1348, set once per interface at the start of
  its update (image+0x530d3a4). Hooks in the widgets' own updates are not enough: a button icon that
  stands still (the pause menu's footer) is never updated. Line: `prompts: made again change=
  interfaces=` (told at the next change). A whole stick's picture (W A S D) is drawn at the start: a
  key moved there shows in it from the next start.
- Wide keys (SPACE, SHIFT) get their width in texts and in icon lists (`boxes.rs`; the title gives
  every icon 64 pixels: image+0x2a52d80, image+0x1be4717).
- The trigger pressure meter (Alt, truekeys') is a movie of ours (`larp-formats` `keyglyphs/meter.rs`).

## Not there any more

The pad-emulating key map (`kbm.rs`, `keymap.txt`), its camera look, vehicle detection and weapon
reading left on 2026-12-10 (git history, [../history/controls.md](../history/controls.md)). With them
F8 (free mouse), F9 (camera look), End (next vehicle map), and the switches `VICTORY_KBM`, `_KEYMAP`,
`_MOUSE_*`, `_CAMERA_LOOK`, `_VEHICLE_*`, `_MAP_*`, `_KEY_HINTS`, `_MELEE_BUTTON`. An old `keymap.txt`
is not read, and not touched.
