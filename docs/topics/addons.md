# Add-ons: `Addons/<name>/`, their switch, their hooks, and how to add one (C3MENU3)

Everything that adds to the game rather than makes it run is an add-on: Z-ROX, Spotify, first person, the benchmark,
and whatever comes. Each lives in a folder of its own, is switched in one place (F10, tab Addons) and is put in by one
list.

| Folder | What | Package | On by default | Its topic |
|---|---|---|---|---|
| `Addons/zrox/` | The mod menu and trainer (F4) | `victory-zrox` | no | [trainer.md](trainer.md), [zrox.md](zrox.md) |
| `Addons/spotify/` | The user's Spotify on a radio station and on the phone | `larp-spotify` | yes | [spotify.md](spotify.md) |
| `Addons/keep-station/` | The radio station the player picked, in every vehicle they drive next | `larp-keep-station` | yes | [keep-station.md](keep-station.md) |
| `Addons/first-person/` | First person, driving camera, mirrors, gauges, manual gears | `larp-fpv` | yes | [fpv.md](fpv.md) |
| `Addons/benchmark/` | The benchmark flight | `larp-benchmark` | yes | [benchmark.md](benchmark.md), [benchmark-flight.md](benchmark-flight.md) |
| `Addons/live/` | A test program on this PC watches and plays the running game. **Dev builds alone**: no release has it | `larp-live` | no | [live.md](live.md) |
| `Addons/owned/` | What the player owns: Ultimate Edition, Vintage Vice City Pack, GTA+, a switch each | `larp-owned` | no | [ultimate.md](ultimate.md) |

## What an add-on is

- **A type that is `larp_addon::Addon`** (`crates/larp-addon`), in the folder's `src/addon.rs`:

| Function | When | What for |
|---|---|---|
| `info` | any time | folder, name, a line, a few sentences, icon, default, variable, builds |
| `before` | at the start | the choice an older version kept elsewhere |
| `forced` | at the start | what asks for it in this run whatever the switch says (`VICTORY_BENCH`) |
| `link` | the title's file is read, not mapped | changes the file: only for what must be part of it (Z-ROX) |
| `install` | the title is mapped, no code of it runs yet | hooks, sources, threads |
| `parts` | after `install` | what it put in, for the log's line |
| `set` | the menu's Apply | a switch that works at once (`Info::live`; those of `Addons/owned` and `Addons/keep-station`) |
| `status` | the menu draws it | how it does in this run, in a few words |
| `rows`, `press` | its page is open | the page's rows, each with its explanation, and what a press does |
| `button` | the list is drawn | the word on the button beside its switch, and the row of its page it presses: "Open menu" for one with a menu of its own; else "Settings" opens the page |
| `section`, `folder` | any time | a heading above it in the list; the folder, where several share one |

- **One line in the list** of `apps/larp/src/addons.rs` (behind the feature `dev` for one that is not for players: Live line). The menu's tab, the switches, the log's lines and the order they
  are put in come from it: nothing else in the layer keeps a switch for an add-on, or names one.
- `run.rs` calls the list twice: `start` before the title's file is prepared (the switches, then `link`), and `install`
  after every hook of larp's own.

## What decides whether it is on

1. The environment variable (`Info::env`, `0` or `1`): for one run; the menu then says so and cannot change it.
2. `addon_<name>` (`-` written `_`) in `settings.ini`'s `[addons]`: `on`, `off` or `default`. The menu writes it.
3. What an older version kept elsewhere (`before`): `mod_menu` for Z-ROX, `enabled` in `spotify.ini` for Spotify,
   `owned_addons` for what the player owns.
4. Its default (`Info::on`).

`forced` puts it into this run on top of that and leaves the switch as it is. Off means nothing of it is in the title: no
hook, no thread. Only a live one (`Info::live`) is put in while it is off, and then hands every call on to the title. A failure or a panic of one takes its function hooks out again, is a WARN in the log and its row in the menu
(`Run::Failed`), and the game and the other add-ons go on.

## The folder

```text
Addons/<name>/
  Cargo.toml      the package: larp-<name>, a workspace member and dependency in the root Cargo.toml
  README.md       short: what it is, its switch, its keys, its settings, where its docs are, credits
  src/lib.rs      `pub use addon::<Type>;` and the modules
  src/addon.rs    the `Addon`: everything the layer asks of it
  src/page.rs     its page, where that is long
  tests/          tests that need a program of their own
  game/           what runs inside the title, if it is built for the title itself (Z-ROX): a workspace of its own
  CREDITS.md      whose work it holds, with their licence, if any
```

The Z-ROX trainer also looks into the game's own folder (`mods\zrox-trainer\music`, a `zrox.toml` beside the
executable). Those are Z-ROX's places, not ours: they keep their names.

## Adding one, step by step

1. **Ask what the title does already**: its code in Ghidra, the console's runtime in the GDK tools, `docs/history/`.
   Write the addresses with the bytes that must stand there.
2. **Make the folder** as above. Name it in lower case with `-`; the id in `Info` is the folder's name.
3. **Root `Cargo.toml`** (`members` takes every `Addons/*`): `larp-<name> = { path = "Addons/<name>" }` under
   `[workspace.dependencies]`. **`apps/larp/Cargo.toml`**: the dependency.
4. **Write the `Addon`** (the example below). Start with `info` and `install`; the rest has defaults.
5. **`apps/larp/src/addons.rs`**: add it to `ADDONS`, after Z-ROX; those under one heading stand together.
6. **A README.md**, a topic `docs/topics/<name>.md` with its line in `docs/INDEX.md`, a history entry, and its row in the
   root `README.md`'s add-on table (and in its credits, if it holds others' work).
7. **Test and check** it as under "Before it goes to main".

A whole one, small: it counts the honks of the player's car, has a switch of its own on its page, and says how it does.

```rust
// Addons/honks/src/lib.rs: how often the horn was pressed.
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering::Relaxed};

use larp_addon::{About, Addon, BUILD_1_0_2_1, Control, Icon, Info, Press, Row, Title, Tone};
use larp_loader::chain;

static INFO: Info = Info {
    id: "honks",
    name: "Honk counter",
    line: "Counts how often you press the horn",
    about: "Counts the presses of the horn since the game started. It changes nothing in the game.",
    icon: Icon::Gauge,
    on: false,
    env: Some("LARP_HONKS"),
    live: false,
    builds: &[BUILD_1_0_2_1],
};

/// `void horn(vehicle)` of 1.0.2.1 (made up here), and its first whole instructions, none relative.
const HORN: usize = 0x123_4560;
const HORN_HEAD: [u8; 6] = [0x48, 0x89, 0x5C, 0x24, 0x08, 0x57];

/// What to call to go on: the next hook in the row, or the function itself.
static NEXT: AtomicUsize = AtomicUsize::new(0);
static COUNT: AtomicU32 = AtomicU32::new(0);
static COUNTING: AtomicBool = AtomicBool::new(true);

extern "system" fn horn(vehicle: usize) {
    if COUNTING.load(Relaxed) {
        COUNT.fetch_add(1, Relaxed);
    }
    // SAFETY: stored by `attach` before the title could reach us: a function of this signature.
    let next: extern "system" fn(usize) = unsafe { std::mem::transmute(NEXT.load(Relaxed)) };
    next(vehicle);
}

pub struct Honks;

impl Addon for Honks {
    fn info(&self) -> &'static Info {
        &INFO
    }

    unsafe fn install(&self, title: &Title<'_>) -> Result<(), String> {
        let ours = horn as *const () as usize;
        // SAFETY: the title is mapped and not running; `horn` has the function's signature.
        unsafe { chain::attach(title.base + HORN, &HORN_HEAD, &[], ours, &NEXT, INFO.id) }.map_err(|e| e.to_string())
    }

    fn status(&self) -> Option<(String, Tone)> {
        Some((format!("{} so far", COUNT.load(Relaxed)), Tone::Good))
    }

    fn rows(&self) -> Vec<(Row, About)> {
        let row = Row { label: "Count".into(), control: Control::Switch(COUNTING.load(Relaxed)), ..Row::default() };
        let about = About { title: "Count".into(), text: "Off: the horn is not counted until it is on again.".into(), ..About::default() };
        vec![(row, about)]
    }

    fn press(&self, row: usize, press: Press) -> Option<String> {
        if row == 0 && !matches!(press, Press::To(_) | Press::Pick(_)) {
            COUNTING.fetch_xor(true, Relaxed);
        }
        None
    }
}
```

(The example is compiled with `larp-addon`'s tests.)

## The key of a menu

An add-on with a menu of its own says what opens it (`opens()`: the key now, what is held with it, the default, the pad's
buttons) and takes another key (`set_key`). The layer does the rest, the same for every one:

- **In the list** its caps stand beside its button: the key, or the pad's buttons while a pad is played with. `status()`
  says only how it does ("In the game").
- **To change it**: "Opens with", the second row of its page, and "The add-ons' menus" in the Controls tab. The key counts
  at once. Refused, with why: larp's own keys, another add-on's, one that does something in the game, a mouse button and
  the keys a menu needs (Enter, Space, Shift, Delete ...); what the add-on itself refuses. A function of the Controls tab
  cannot take an add-on's key either (`settings/menu/openers.rs`; `the_key_that_opens_an_addons_menu_is_shown_alike_and_changed`).
- **Changed elsewhere** (in its own menu, in its file): `larp_addon::keys_changed()`, so that the trainer's clash check
  hears of it.
- Kept by the add-on: first person in `fpv.ini` (`menu_key`), Z-ROX with the trainer's own settings, which is asked over the
  page the two share ([zrox.md](zrox.md) "The menu on screen").

## The rules

1. **One folder.** Everything of an add-on is in `Addons/<name>/`. What it needs in the layer itself (a source, a place in
   the input's order) is a function the layer offers to any add-on, marked with the line of work's tag.
2. **No switch elsewhere.** No variable read in `install` to stay out, no key in another file, no page of its own in the F10
   menu's code. Variables for tests and details are fine and stand in its topic.
3. **The title's code is changed only in `install`** (its file only in `link`), before any of it runs, and by the shared
   functions below. Nothing is patched later.
4. **Bytes before addresses.** Every place is compared with the bytes it was written for; other bytes: the add-on stays out
   whole and says which place. `Info::builds` names the builds.
5. **No waiting on the title's or the present's thread.** A hook does what it must and goes on: no file, no network, no
   lock that another thread holds long, no allocation where it runs many times a frame. Work of more than about 0.1 ms a
   frame goes to a thread of the add-on's own, at normal priority. A counter in the log says what it costs.
6. **A panic stays inside.** The layer catches those of its own calls; a hook that can panic catches its own.
7. **Drawing** only through the layer ("What the layer offers"), made of `larp_ui::parts` in the shared style, by the design
   guide ([design.md](design.md)). A look that is missing is added to `parts`, not to the add-on. A menu of its own opens
   from its button in the list (`button`).
8. **Settings** that are not its switch: a file named after it beside `settings.ini` (`Title::title_data`), or a folder of
   its name in the data folder (`Title::data`) for what is not the title's. Its page changes them through the same code its
   own menu uses, so the two never differ. What can be made again goes to `Title::cache`.
9. **Keys.** A key that makes the title do something is a line of `crates/larp-controls/bindings/default.txt` with a name
   under `[labels <group>]`: the Controls tab then shows it and can move it. A key only the add-on reads stands on its page
   (`Control::Keys`) and in its README and is off or free by default (not in `larp_controls::bindings::used()`, not
   `bindings::reserved`, not another add-on's). The key that opens its own menu is `opens()` ("The key of a menu"), and no
   text names a key it did not ask for: the player may have given it another.
10. **Nothing of the game's** (files, text, pictures, sounds) and nothing of a third party's service goes into the repository
    or the release ([asset-policy.md](asset-policy.md)). Keys and sign-ins are the user's, never logged.
11. **Licence and credits.** Others' code only under a licence that GPL-3.0-or-later takes in; whose it is stands in the
    folder's `CREDITS.md`, the root `README.md` and, if the licence asks, in `probes/Package.ps1`'s `licenses`.
12. **Words for the player** are short and plain: what it does, not how; a figure that is not known is not shown.
13. **Tests** beside the code ("Before it goes to main"), a **topic** in `docs/topics/` in the present tense, and a
    **history** entry for each piece of work.

## Hooks

- **A title function**: `larp_loader::chain::attach`, named by the add-on's id. It compares the bytes first, so another
  build is refused. Several add-ons may hook the same function: the last put in runs first, and each calls on through its
  `original`, which is the one before it or the function itself.
- **A function the title's file may have a jump on** (the trainer's, linked in): `chain::attach_linked` takes the jump over
  and calls on through it.
- **All or nothing**: `chain::fits` asks for every place before the first hook goes in; after an error or a panic in
  `install` the layer takes the add-on's function hooks out again (`chain::undo`). Call sites and other bytes it changed
  stay: change those last, after everything that can fail.
- **A call site**: `larp_loader::call_site` (or `callhook`), refused when the call is not the one expected. Two add-ons
  cannot share a site; hook the function where that could be.
- **With all registers, before and after**: `Addons/first-person/src/hooks.rs`.
- larp's own hooks are in before the add-ons'. No function an add-on hooks today is hooked by larp too.

| Add-on | Functions it hooks (offsets in 1.0.2.1) |
|---|---|
| Z-ROX | `+0x1bae8b0` (in the file), the title's handler of its pad cheats |
| Benchmark | the same, in front of it |
| Spotify | thirteen: `Addons/spotify/src/title.rs`, `station.rs` ([spotify.md](spotify.md) "In the title") |
| Keep the radio station | one: `+0xad8590`, the radio manager's update each frame; it calls five more ([keep-station.md](keep-station.md)) |
| First person | five, and call sites ([fpv.md](fpv.md)) |
| GTA+ | seven: `Addons/owned/src/gtaplus.rs` ([ultimate.md](ultimate.md)); the two packs none |

## What the layer offers

- **The title**: `Title` has the build's hash, where it is mapped and how long it is, and the folders.
- **Input**: `larp_hle::modules::vinput` gives each add-on its turn on the pads and keys in `gameinput.rs`, after F10 and the
  mod menu: `through_spotify`, `through_fpv`. A new one gets a function of the same shape there: what is down goes in, what
  the title may see comes out. While F10 or a benchmark has the input it gets none.
- **Drawing**: `larp_gpu::overlay::ui::show(layer, scene)` for a scene of `larp_ui` (a layer of its own in `Layer`), or
  `overlay::canvas` for pixels drawn on the processor, blended over the frame; both with frame generation and HDR.
- **Sound**: nothing of the layer's own. Spotify's comes from a player beside the game whose volume follows the title's.
- **The menu**: rows and pages by the `Addon`; `larp_addon::close_menu` for a row that hands over to something of its own.
  The layer then leaves the title's pause menu if F10 was opened from it, so what the row asked for has to wait for play
  (`larp_controls::world`, `drivecam::unpaused`). One add-on's menu at a time: the mod menu closes for the first-person one
  (`glue.rs` `wants_press`), and a menu that stands at the left without making room is named to `stats::beside`.
- **The log**: `tracing`, each line starting with the add-on's name. `larp_addon::install` prints one line each.

## In a run's log

`addon          <name>: on, <n> functions hooked, <its parts> (<what decided it>)`, one for each add-on, after they are in;
`off (...)`, or `not in this run: <why>` with a WARN `addon <id>: not in this run`. Then each one's own lines:

| Add-on | Lines |
|---|---|
| Z-ROX | `mod menu       Z-ROX trainer linked (...)`, or `not linked: <why>` |
| Spotify | `spotify: in the game: station ...`, every 10 s `spotify: in 10 s: ...` |
| Keep the radio station | `keep-station: chosen ..`, `keep-station: car ..` for each one, every 5 s `keep-station: on, ..` |
| First person | `fpv: installed parts=.. of=..`, `canvas: laid over the frames` |
| Benchmark | `benchmark      ready (F10, Addons, Benchmark)`, or `not available: <why>`; the flight's `bench:` lines |
| Live line (dev builds) | `live           ready (port <n>, this PC alone)`, `live: the line is open`, `live: mark: ..` |
| What the player owns | `owned: <name> switched ..`, `store: durable licence asked ..`, `gta+: ..` |

## Before it goes to main

1. **Its tests**: the settings read as written, the page changes them, other bytes are refused, a failure leaves nothing
   behind, and with the title's executable at hand its hooks find their places (as in `Addons/first-person/src/lib.rs`).
   On the card where it draws.
2. **`cargo test -p larp`**: the list's own test asks for the folder, the README, the words and a key no other add-on has.
3. **`cargo xtask policy`** and `python probes\doccheck.py`.
4. **Two runs**: with it on, its `addon` line and a counter of its own above 0, no new WARN or ERROR; with it off, its line
   says off and nothing of it is in the log.
5. **What it costs**: the same benchmark spot with it on and off, side by side (`runlog.py bench-compare`).
6. Switched off and on again in the menu, restarted each time, and with the other add-ons on beside it.
