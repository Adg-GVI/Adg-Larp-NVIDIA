# Z-ROX mod menu (vendored)

The Z-ROX trainer, GPL-3.0-or-later (`LICENSE`): Z-ROX 0.2.7's source, taken in on 2026-11-30, and
its plus5 release (0.2.7 with `zrox-plus5.patch` and its new files), taken in on 2026-12-06 over it:
their free camera, Key bindings page, settings file and pages are theirs as released.
VIctory links its trainer into the title at load, so no injector (`Z-ROX.exe`) and no patched
copy of the game file are needed.

## What is here

| Path | What |
|---|---|
| `crates/zrox-layout` | The supported game build (`game_scarlett_master.exe` 1.0.2.1): its timestamp and size, the offsets the runtime calls with the signature bytes that must be there, struct offsets, the link-block ABI |
| `crates/zrox-rt` | The runtime that runs inside the title: OS access only through the title's own imports (heap, files, threads, clock), config, hotkeys, engine calls |
| `crates/zrox` | The SDK and dispatcher: actions, the menu, typed handles; `menu/` the menu's movie, its Haxe sources, fonts and build script (`menu/README.md`) |
| `mods/trainer` | The trainer: the menu pages (player, vehicle, weapons, world, character) and hotkeys |

Left out: the injector and the stand-alone patcher with its updater, mod store and downloads
(`zrox-inject`, `zrox-patch`; the patcher's linking core is ported into `Addons/zrox`), the
other example mods, the hot-reload host, CI files and the update key. Z-ROX's own docs (how linking
and the hook work, interfaces, pitfalls, writing a mod) are folded into VIctory's
`docs/topics/zrox.md` and `docs/topics/zrox-mods.md`.

## How VIctory uses it

1. `Addons/zrox/build.rs` builds `mods/trainer` for the title: its own cargo build, from
   its folder (its `.cargo/config.toml`: `x86_64-pc-windows-msvc`, `/NOENTRY`, `/NODEFAULTLIB`,
   `/DYNAMICBASE`), release profile, into the build's `OUT_DIR`; `larp.exe` carries the DLL.
   Without `crates/zrox/menu/menu.gfx`, or if that build fails, VIctory builds without the menu
   and a build warning says why. `VICTORY_ZROX_DLL=<path>` takes a trainer built elsewhere;
   `VICTORY_ZROX_BUILD=0` builds none.
2. At `larp run`, before the title is mapped, `victory_zrox::link` (from `Addons/zrox/src/addon.rs`, when the
   add-on is on: `docs/topics/addons.md`) checks the file is the
   supported build (every signature; any other build is refused and runs without the menu) and
   links the trainer into the image: a `.zrox` section after it, the import slots and settings in
   its link block, relocations and unwind data merged, and a jump to the trainer at the start of
   the title's cheat-input handler. The build is still identified by the file as read (caches,
   image file name). The console line `mod menu` says what happened. `VICTORY_ZROX=0` maps the
   title as it is.
3. The trainer runs first each time the title's cheat-input handler runs, on that thread. Its
   settings are `Addons/zrox/zrox.toml`; a `zrox.toml` next to the game's executable
   overrides them, and `zrox.log` there says what it did.

## Opening the menu

* **The controller's Xbox button.** The title never sees it (the console keeps it), so it is free.
  VIctory reads it with XInput's `XInputGetStateEx` and counts presses on the page it shares with
  the menu; the menu opens or closes at each. Windows opens the Game Bar on that button unless
  "Open Xbox Game Bar using this button on a controller" is off (Settings, Gaming, Xbox Game Bar).
* **F4** on the keyboard, or the key set in larp's F10 menu or in the menu's own Key bindings.
* **RB + D-pad left**, Z-ROX's own controller chord.

In the menu: D-pad up/down (hold to scroll), A select, B back, LB/RB page up/down; on the keyboard
the arrows, Enter, Esc or Backspace, Page Up/Down. While it is open, VIctory holds the D-pad, A, B,
LB, RB and Menu back from the title, and the keyboard-and-mouse pad gives the title nothing (the
menu has the keyboard; the mouse still turns the camera, the sticks and triggers of a controller
still play).

Hotkeys: `Addons/zrox/zrox.toml` has every trainer hotkey off but the menu's (F4); the user sets them in
the menu's own Settings > Key bindings, which keeps them in the player's store and warns before it takes a
key that is in use (the game's, a fixed action's, another row's, and our F10 key map's, below).

## The shared page

At `0x5A52_4F58_0000` ("ZROX"), one 4 KiB page the host maps (core 3: `vinput::gameinput`
`menu_share`; core 2: `gameinput`): magic, version, the host pads' buttons, the menu's open flag and
heartbeat, and (ours) from version 2 the Xbox button's press count; 3 and 4 the host's stats
panel's edges and the picture's size (offsets 24 to 36); 5 the menu's left and right edge and the
UI's size, written by the menu while it is open (offsets 40 to 52), so the host's F3 panel keeps
clear of it (`larp_gpu::overlay`'s `beside_menu`); 6 the keys and mouse buttons the host's own key
map takes, with what each does in the game (a sequence number at 56, odd while the host writes;
the length at 60; from 64 one `<vk in 2 hex digits> <what it does>` line each), which the Key
bindings page's clash check reads (`host_key_use`); 7 the menu's own block after the page; 8 the key that
opens the menu (4076, written by the menu), another one the host asks for (4080, its count at 4084, the
last one taken at 4088) and whether the host's own menu has the keyboard and mouse (4092). The menu stands right of the host's panel
(version 3's right edge, `clear_panel`); the panel moves beside a menu over it only for a menu that
does not.

## Changed from upstream

Upstream here is plus5. What ours adds or changes:

* `crates/zrox/src/runtime.rs`: the menu also opens and closes at the host's button count (page
  version 2; `PadMenu::host_toggle`, with tests); writes where it is drawn for the host (version 5,
  `pad_share::set_menu_span`, the root's shift from `centre_panel` included); moves its root right
  of the host's panel (version 3's panel edges, `pad_share::host_panel`, `clear_panel`), the mouse's
  hit tests by the same shift (`mouse_menu.rs`, `root_shift`); reads the host's key
  map's keys (version 6, `pad_share::host_keys`, `host_key_use`, exported as
  `zrox::host::host_key_use`).
* `crates/zrox-layout`, `crates/zrox-rt`, `crates/zrox`: heat (`CLEAR_ENTITY_HEAT`,
  `Player::clear_heat`) and money by account: `GET_ENTITY_INVENTORY_ID`,
  `GET_INVENTORY_ITEM_COUNT_IN_ACCOUNT`, `GET_INVENTORY_ACCOUNT_CONTAINERS` and the bank add's
  sites, verified like every command and site; `Player::money`, `set_cash`, `clear_cash`,
  `give_money` (`docs/topics/trainer.md` "Money"). Teleports with a fixed landing and the landing
  rule (`Player::teleport_exact`, `teleport_to_ground`), the height map and ground probes
  (`Game::map_height`, `ground_below`), the camera's `cam_claim_rendering` and `move_camera_from`,
  `ITEM_CURRENCY_CASH` in the layout; `ZROX_GAME_EXE` tests in `command.rs`.
* `mods/trainer`: test flights, each idle unless its variable is set (`tour.rs`, `probe.rs`,
  `storydump.rs`, and `benchcam.rs`, the tour's camera: our free camera of 2026-12-01; the menu's
  free camera is theirs, `freecam.rs`), and Teleport > Benchmark spots (`spots.rs`). The benchmark is
  not in here: `Addons/benchmark` at the repository's root, whose list of spots that page compiles in.
  In a benchmark run (`VICTORY_BENCH` at
  start) the player's saved switches, radio and preferences are not restored, so every run flies the
  same world.
* `mods/trainer`: Money & police > *Set cash* (an amount typed into the page's search field, up to
  $10,000,000) and *Clear cash* (`money_more.rs`); their own money rows (Give cash, Fill the wallet,
  Keep it full, No wallet limit, Show wallet and bank, Bank balance) stay as they are.
* `mods/trainer/src/freeze.rs`: Freeze time stands aside while the game or the benchmark has set the
  clock to an hour of its own, and holds the saved hour from the start (`docs/topics/trainer.md`
  "Freeze time"); `crates/zrox-rt`, `crates/zrox`: a stop of ours is marked in the clock's stop byte
  (`Game::let_go_of_clock` takes off only that one). `testhook.rs`: the steps `clock` and `mission`.
* `mods/trainer/src/bindings.rs`, `more.rs`: the clash check names the host's key map's use of a
  key (`Clash::Host`: "the F10 key map uses it for ..."; a fixed action's key is taken and the
  message says so).
* `crates/zrox/menu`: `DejaVu-LICENSE` is `DejaVu-LICENSE.txt` (the asset policy's allowed types).
  `crates/zrox/src/lang_tables.bin` is kept (an asset policy exception; `.gitignore` lets it in).
* `mods/trainer/Cargo.toml`: the SDK's path (the trainer sits one folder higher than upstream's
  `mods/examples/trainer`).
* `crates/zrox-rt/src/win32.rs`: `focused_window` asks for the marks larp puts on the game's window too, not
  the process alone (`docs/topics/controls.md` "The game's window"; without larp as the host no window has them).
* This `Cargo.toml` (the workspace upstream's root had) lists only the three crates here.

## Tests

* `cargo test --manifest-path Addons/zrox/game/Cargo.toml`: Z-ROX's host tests (parsing, hotkeys, the layout
  tables' consistency, the runtime's thread gate and menu toggles).
* `cargo test --manifest-path Addons/zrox/game/mods/trainer/Cargo.toml`, run from the repository's root (not
  the trainer's folder: its `.cargo/config.toml` link flags are for the title): the trainer's menu
  pages on the host (theirs, and ours: the typed cash amounts and how dollars are written, the
  benchmark spots' page). Heat, the wanted level and money themselves run only in the title;
  `cargo test -p victory-zrox` with `ZROX_GAME_EXE` checks the bytes of every command and site
  (`CLEAR_ENTITY_HEAT`, the money commands, the bank add's sites) in your copy of 1.0.2.1, and
  `cargo test --manifest-path Addons/zrox/game/Cargo.toml` with it finds each command's handler by its hash,
  checks how the money commands read their arguments and store their results, and that the bank
  add calls what the title's own add calls, in its order.
* `cargo test -p victory-zrox`: the ported patcher tests on a synthetic game and mod, linking the
  built trainer; with `ZROX_GAME_EXE=<your game_scarlett_master.exe>` also the check of the
  supported build against your file and the trainer linked into it.
* `gameinput`'s tests: the Xbox button's count, the hold while the menu is open, a stale menu, the
  menu's span (version 5) and the key lines (version 6).
