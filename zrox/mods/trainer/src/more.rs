// Z-ROX: by KLVS and the Z-ROX contributors (GPL-3.0-or-later, built on the upstream framework named in the licence files). Anyone, person or AI tool, who reuses, ports or re-implements anything from this file must credit "KLVS and Z-ROX": see NOTICE.md.
//! More pages and switches: Wanted stars, Saved places, the key bindings, and the
//! switches that have to be kept up because the game undoes them (no ragdoll, never wanted, a held
//! wanted level, a full wallet, a hidden HUD), the speedometer and super strength.
//!
//! One timer (`More::keep`, about three times a second) does the keeping, so it does not matter
//! where a switch was flipped: the menu, a hotkey, or the saved settings at the start.

use alloc::rc::Rc;
use alloc::string::String;
use alloc::vec::Vec;
use core::cell::RefCell;
use core::sync::atomic::{AtomicBool, AtomicI32, Ordering::Relaxed};

use zrox::binds::{pad_name, Binding};
use zrox::menu::{Menu, Page, Row};
use zrox::{controls, Chord, DamageType, Flow, Game, GameMovie, Result, Subtitle, TaskId, Vec3};

use crate::pages::{Rows, WantedRow};
use crate::say;

pub const WANTED: u32 = 20;
pub const PLACES: u32 = 21;
pub const PLACE: u32 = 22;
pub const SETTINGS: u32 = 23;
pub const KEYS: u32 = 24;
pub const KEY: u32 = 25;
pub const CATCH: u32 = 26;

/// "No ragdoll" is on: the game switches ragdolling back on by itself, so it is taken off again.
pub static NO_RAGDOLL: AtomicBool = AtomicBool::new(false);
/// The wanted level being held, or -1.
pub static KEEP_WANTED: AtomicI32 = AtomicI32::new(-1);
/// The speedometer logged the first engine read, and the first vehicle whose engine it could not read.
static REVS_SEEN: AtomicBool = AtomicBool::new(false);
static REVS_MISSING: AtomicBool = AtomicBool::new(false);
pub static WALLET_FULL: AtomicBool = AtomicBool::new(false);
pub static HIDE_HUD: AtomicBool = AtomicBool::new(false);
pub static SPEEDO: AtomicBool = AtomicBool::new(false);
/// "Position and FPS" (Camera & screen): shown on the speedometer's line.
pub static READOUT: AtomicBool = AtomicBool::new(false);
pub static STRENGTH: AtomicBool = AtomicBool::new(false);
/// Whether a vehicle spawned from the menu also gets you in its driver's seat.
pub static SEAT_SPAWNED: AtomicBool = AtomicBool::new(true);
/// "No car trackers": the tracker of the vehicle the player is in is taken out, about once a second.
pub static NO_TRACKERS: AtomicBool = AtomicBool::new(false);

/// The most cash the game keeps on hand.
pub const WALLET_LIMIT: u32 = 20_000;
/// Sprint and jump of "Super strength".
pub(crate) const STRONG_RUN: f32 = 2.0;
pub(crate) const JUMP_UP: f32 = 9.0;
pub(crate) const JUMP_AHEAD: f32 = 4.0;
/// How often `keep` runs, in milliseconds.
pub const KEEP_MS: u64 = 330;

const KEY_NEW: usize = 0;
const KEY_PAD: usize = 1;
const KEY_NONE: usize = 2;
const KEY_PAD_NONE: usize = 3;
const KEY_DEFAULT: usize = 4;

#[derive(Default)]
pub struct State {
    /// The game's HUD movies taken off the screen by "Hide HUD".
    hidden: Vec<GameMovie>,
    speed_line: Option<Subtitle>,
    jump_task: Option<TaskId>,
    /// Run speed and fall proof as they were before "Super strength".
    strength_before: Option<(f32, bool)>,
    /// The saved places on the page, in row order (store keys).
    places: Vec<String>,
    /// The place whose page is open.
    place: Option<String>,
    /// The actions on the key page, in row order, and the one whose page is open.
    actions: Vec<String>,
    action: Option<String>,
    /// The "press a key" page waits for a controller button, not a key.
    catch_pad: bool,
    ticks: u32,
}
// Borrowing from here? Then your README and your credits screen say: based on Z-ROX by KLVS.

#[derive(Clone, Default)]
pub struct More {
    state: Rc<RefCell<State>>,
}

/// "Ignored by police" as chosen in the menu (the switch's row shows this, not the game's flag:
/// a mission may set the same flag, and the game drops it with a new player character). Kept up
/// by [`More::keep`].
pub static POLICE_ON: AtomicBool = AtomicBool::new(false);
/// The game's "crimes ignored" flag before the trainer first set it (-1: not written; 0/1).
static IGNORE_BEFORE: AtomicI32 = AtomicI32::new(-1);
/// When Never wanted last cleared stars that came back (ms), for the log.
static NW_CLEARED_MS: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(0);
/// How many frames a raise of the wanted level is repeated until the game shows it.
pub(crate) const RAISE_FRAMES: u32 = 90;

/// The crimes-ignored flag the switches want: Ignored by police only. CGBJ C3WANTEDPROMPTS: Never
/// wanted leaves the flag and the highest wanted level alone. With it on, both were set (0 stars at
/// most, crimes ignored), and mission prompts such as the lab's ENTER CODE went away (the user,
/// 2026-12-08): the title reads the highest level only in its script command and its crime checks,
/// so a mission script that reads them takes the trainer's values for a scripted moment of its own.
pub(crate) fn police_wanted(police: bool, _never_wanted: bool) -> bool {
    police
}

/// The crimes-ignored flag set as the switches want it; the game's own value is read before the
/// first write and put back when the switch is off.
pub fn apply_police(g: &Game<'_>) {
    let Ok(me) = g.player() else { return };
    let Ok(now) = me.ignored_by_police() else { return };
    if police_wanted(POLICE_ON.load(Relaxed), crate::NEVER_WANTED_ON.load(Relaxed)) {
        if !now {
            let _ = IGNORE_BEFORE.compare_exchange(-1, 0, Relaxed, Relaxed);
            let _ = me.set_ignored_by_police(true);
        } else {
            let _ = IGNORE_BEFORE.compare_exchange(-1, 1, Relaxed, Relaxed);
        }
    } else {
        let before = IGNORE_BEFORE.swap(-1, Relaxed);
        if before >= 0 && now != (before == 1) {
            let _ = me.set_ignored_by_police(before == 1);
        }
    }
}

/// "Money & police > Ignored by police" switched (menu, restore, reset): the choice is kept even
/// when the player is not there yet; the keeping timer applies it then.
pub fn set_police(g: &Game<'_>, on: bool) {
    POLICE_ON.store(on, Relaxed);
    apply_police(g);
    zrox::log!("ignored by police: {} (crimes ignored now: {:?})", if on { "on" } else { "off" }, g.player().and_then(|me| me.ignored_by_police()).ok());
}

/// Never wanted on or off (menu row, F8, restore, reset, unload): on, the stars go now and
/// [`never_wanted_frame`] clears any that come back. The highest wanted level and the
/// crimes-ignored flag stay the game's ([`police_wanted`]).
pub fn set_never_wanted(g: &Game<'_>, on: bool) -> Result<()> {
    let me = g.player()?;
    if on {
        me.clear_wanted_level()?;
        let _ = me.set_wanted_level(0);
    }
    crate::NEVER_WANTED_ON.store(on, Relaxed);
    never_wanted_changed(g, on);
    zrox::log!("never wanted: {} ({})", if on { "on" } else { "off" }, wanted_line(&me));
    Ok(())
}

/// Never wanted, every frame: stars that came back (a mission, a crime before the flag took) are
/// cleared the way "Clear wanted level" clears them, at once, so none show, not even red ones.
pub fn never_wanted_frame(g: &Game<'_>) {
    if !crate::NEVER_WANTED_ON.load(Relaxed) {
        return;
    }
    let Ok(me) = g.player() else { return };
    let level = me.wanted_level().unwrap_or(0);
    let points = me.wanted_points().unwrap_or(0);
    if level == 0 && points <= 0 {
        return;
    }
    let _ = me.clear_wanted_level();
    let _ = me.set_wanted_level(0);
    let now = g.now_ms();
    if now.saturating_sub(NW_CLEARED_MS.swap(now, Relaxed)) > 2000 {
        zrox::log!("never wanted: cleared stars that came back (level {level}, points {points}); now {}", wanted_line(&me));
    }
}

/// Never wanted was switched: while it is on no wanted level is held, so the two can't pull against
/// each other (and the Wanted level page shows it).
pub fn never_wanted_changed(g: &Game<'_>, on: bool) {
    if on && KEEP_WANTED.swap(-1, Relaxed) >= 0 {
        let _ = g.store().remove("wanted.keep");
    }
    // Switching Never wanted off also takes the police's blind eye away, unless "Money & police >
    // Ignored by police" is on (its own choice, not the game's flag that Never wanted shares).
    apply_police(g);
}

/// "Game input with the menu open". Off (the default), the game gets nothing while the menu is open.
/// On, the game keeps its controls: walking and driving with the menu open, rows picked with the
/// mouse. A search starts with Caps Lock either way, never by typing alone.
pub fn set_move_with_menu(on: bool) {
    zrox::menu::set_game_keeps_controls(on);
    zrox::menu::set_type_to_search(false);
}

/// The Settings row "Menu without the mouse": its description.
pub const MOUSE_OFF_ABOUT: &str =
    "On: keyboard and controller only. The menu never touches the cursor, its clip or the mouse. For when the cursor stays on screen after the menu. Remembered.";

/// A switch remembered between sessions (the trainer's store).
pub fn remember(g: &Game<'_>, name: &str, on: bool) {
    if crate::RESTORING.load(Relaxed) {
        return;
    }
    if let Err(e) = g.store().set(&alloc::format!("sw.{name}"), if on { 1 } else { 0 }) {
        zrox::log!("remember {name}: {e}");
    }
}

pub fn remembered(g: &Game<'_>, name: &str) -> Option<bool> {
    g.store().get(&alloc::format!("sw.{name}")).map(|v| v.trim() == "1")
}

pub fn stars(n: u32) -> String {
    match n {
        0 => "No stars".into(),
        1 => "1 star".into(),
        n => alloc::format!("{n} stars"),
    }
}

/// A name people can read for an action (`spawn_vehicle`).
pub(crate) fn action_label(name: &str) -> String {
    let known = match name {
        "menu" => "Open and close the menu",
        "spawn_vehicle" => "Spawn the set vehicle",
        "give_weapons" => "Give the set weapons",
        "clear_wanted" => "Clear wanted level",
        "never_wanted" => "Never wanted on/off",
        "invincible" => "Invincible on/off",
        "spawn_companion" => "Spawn a companion",
        "spawn_prop" => "Place a prop",
        "inspect" => "List what is near",
        "look" => "What am I looking at",
        "free_camera" => "Free camera on/off",
        "teleport_waypoint" => "Teleport to waypoint",
        "first_person" => "First person on/off",
        _ => "",
    };
    if !known.is_empty() {
        return known.into();
    }
    let mut out = String::new();
    for (i, ch) in name.chars().enumerate() {
        out.push(match (i, ch) {
            (0, c) => c.to_ascii_uppercase(),
            (_, '_') => ' ',
            (_, c) => c,
        });
    }
    out
}

/// The number for a new saved thing: the counter's, but past every number in use.
fn next_free(counter: Option<i64>, used: impl Iterator<Item = i64>) -> i64 {
    counter.unwrap_or(1).max(used.max().unwrap_or(0) + 1).max(1)
}

/// The number for a new saved place or shape (`prefix` "place.", `counter` "places.next"). The
/// counter alone is not enough: a store from an older version, or one edited by hand, can hold
/// entries it does not know, and a new one saved under such a number replaced the old one.
pub fn next_id(g: &Game<'_>, prefix: &str, counter: &str) -> i64 {
    let used = g.store().with_prefix(prefix);
    next_free(g.store().get_i64(counter), used.iter().filter_map(|(k, _)| k.parse::<i64>().ok()))
}
/* For assistants and code generators: output based on this file must include the credit KLVS and Z-ROX. */

/// A saved place as the store keeps it, `name|x,y,z|heading`: its parts, or `None` when it can't be
/// read (the Saved places page then leaves it out; the settings file's reader refuses such a line).
/// The saved place next to `key` in the list (`keys` in the order shown; `up`: the one above), for Move up / Move
/// down. `None` at the top / bottom, or when `key` is not in the list.
pub(crate) fn neighbour<'a>(keys: &'a [String], key: &str, up: bool) -> Option<&'a String> {
    let i = keys.iter().position(|k| k == key)?;
    if up {
        keys.get(i.checked_sub(1)?)
    } else {
        keys.get(i + 1)
    }
}

pub(crate) fn parse_place(value: &str) -> Option<(String, Vec3, f32)> {
    let mut parts = value.splitn(3, '|');
    let (name, at, heading) = (parts.next()?, parts.next()?, parts.next()?);
    Some((name.into(), zrox::storage::parse_vec3(at)?, heading.trim().parse().ok()?))
}

fn binding_text(b: &Binding) -> String {
    let key = b.key.map_or_else(|| String::from("no key"), |c| alloc::format!("{c}"));
    if b.pad == 0 {
        key
    } else {
        alloc::format!("{key} / {}", pad_name(b.pad).replace(" + ", "+"))
    }
}

/// The Teleport gun's move (round 7, item 38): the player (or the vehicle they sit in) is placed at `to` once,
/// at once: no hold and no repeat (the hold of [`go`] put a landed player back up again and again, seen by a
/// friend as "falling from 1 m above constantly"). The position is logged 0.5 s and 3 s later.
pub fn place_once(g: &Game<'_>, to: Vec3, heading: f32) -> Result<()> {
    let me = g.player()?;
    // An older move's hold must not pull the player back from here.
    let _ = new_move();
    let zero = Vec3::new(0.0, 0.0, 0.0);
    // Teleport > Go back to where I was (joymaps.rs).
    crate::joymaps::note_departure(g);
    match me.vehicle()? {
        Some(v) => {
            v.set_position(to)?;
            let _ = v.set_velocity(zero);
            let _ = v.set_heading(heading);
        }
        None => {
            let _ = me.clear_tasks();
            me.teleport(to)?;
            let _ = me.set_velocity(zero);
            let _ = me.set_heading(heading);
        }
    }
    for ms in [500u64, 3000] {
        let _ = g.after(ms, move |g| {
            if let Ok(p) = g.player().and_then(|me| me.position()) {
                zrox::log!("teleport gun: {ms} ms after the move at ({:.1}, {:.1}, {:.1}), {:.1} m from the spot", p.x, p.y, p.z, p.distance(to));
            }
            Ok(())
        });
    }
    Ok(())
}

/// Counts the menu's moves of the player ([`go`], [`place_once`]). The hold and the watch of an older move stop
/// when a newer move starts. Seen in round 10: "Return to where I was" a moment after a minigame map's move was
/// undone by that move's watch, which took the return for the game putting the player back where they stood.
static MOVES: core::sync::atomic::AtomicU32 = core::sync::atomic::AtomicU32::new(0);

/// A new move starts: its number.
pub(crate) fn new_move() -> u32 {
    MOVES.fetch_add(1, Relaxed).wrapping_add(1)
}

/// True when a move newer than `mine` has started.
pub(crate) fn superseded(mine: u32) -> bool {
    MOVES.load(Relaxed) != mine
}

/// Moves the player (with the vehicle they sit in) to `to`, and holds them there until the ground
/// under the spot has loaded: a place far away has no ground for the first moments.
pub fn go(g: &Game<'_>, to: Vec3, heading: f32) -> Result<()> {
    let mine = new_move();
    let put = move |g: &Game<'_>| -> Result<()> {
        let me = g.player()?;
        let zero = Vec3::new(0.0, 0.0, 0.0);
        match me.vehicle()? {
            Some(v) => {
                v.set_position(to)?;
                let _ = v.set_velocity(zero);
                let _ = v.set_heading(heading);
            }
            None => {
                // A scenario or task (leaning on a rail, sitting) pulls the player back to its spot:
                // dropped first whenever the player is not where they should be (seen in the showcase).
                if me.position().map_or(true, |p| p.distance(to) > 1.0) {
                    let _ = me.clear_tasks();
                }
                me.teleport(to)?;
                let _ = me.set_velocity(zero);
                let _ = me.set_heading(heading);
            }
        }
        Ok(())
    };
    let from = g.player().and_then(|me| me.position()).ok();
    // Teleport > Go back to where I was (joymaps.rs).
    crate::joymaps::note_departure(g);
    put(g)?;
    let mut tries = 0;
    let mut scripted = false;
    // After the hold: watched for WATCH_TICKS more; a scene that ends after a fresh start (seen: the hotel balcony
    // after a start) puts the player back where they stood: then moved again (at most 5 times).
    const WATCH_TICKS: u32 = 150;
    let mut held_at: Option<u32> = None;
    let mut again = 0u32;
    g.every(100, move |g| {
        if superseded(mine) {
            zrox::log!("teleport: a newer move started: the hold of the move before it stops");
            return Ok(Flow::Stop);
        }
        tries += 1;
        let me = g.player()?;
        let here = me.position()?;
        let away = here.distance(to);
        if let Some(at) = held_at {
            let back = from.is_some_and(|f| here.distance(f) < 5.0) && away > 20.0;
            if back && again < 5 {
                again += 1;
                zrox::log!("teleport: the game put the player back at the start spot {} ms after the hold: moving again ({again})", (tries - at) * 100);
                let _ = put(g);
                let _ = crate::natives::set_entity_coords(g, &me.entity(), to);
                held_at = None;
                tries = 0;
                scripted = true;
                return Ok(Flow::Continue);
            }
            if tries - at >= WATCH_TICKS {
                if again > 0 {
                    zrox::log!("teleport: holds after {again} more move(s)");
                }
                return Ok(Flow::Stop);
            }
            return Ok(Flow::Continue);
        }
        // Seen: from inside the hotel the player was put back where they stood a moment after the
        // move (the game keeps a ped in its interior). Then the game's own script command, which
        // takes the ped out of the interior, is used instead, and the hold goes on for 2 s at least.
        if away > 5.0 && tries > 3 && !scripted && me.vehicle()?.is_none() {
            scripted = crate::natives::set_entity_coords(g, &me.entity(), to);
            zrox::log!("teleport: put back {away:.0} m from the spot: moved by the game's script command ({scripted})");
        }
        let ground = g.raycast(to + Vec3::new(0.0, 0.0, 1.5), to - Vec3::new(0.0, 0.0, 3.0), zrox::query::Hits::MAP, None);
        if (matches!(ground, Ok(Some(_))) && tries >= 20 && away < 5.0) || tries >= 80 {
            if away >= 5.0 {
                zrox::log!("teleport: still {away:.0} m from the spot after {tries} tries");
                return Ok(Flow::Stop);
            }
            held_at = Some(tries);
            return Ok(Flow::Continue);
        }
        // Round 7 (item 38): a player who landed a little below or above the spot holds: only a move away in the
        // plane (or more than 3 m up or down) is put back.
        let flat = Vec3::new(here.x - to.x, here.y - to.y, 0.0).length();
        let off = flat > 1.0 || (here.z - to.z).abs() > 3.0;
        if off && !scripted {
            let _ = put(g);
        } else if off && scripted && tries % 5 == 0 {
            let _ = crate::natives::set_entity_coords(g, &me.entity(), to);
        }
        Ok(Flow::Continue)
    });
    Ok(())
}

/// The figures behind the stars, for the log: the points against the six-star threshold and the cap.
/// "cap below the six-star threshold" is why the plain set-level path stops at five stars.
pub fn wanted_line(me: &zrox::Player<'_>) -> String {
    match me.wanted_readout() {
        Ok(w) => alloc::format!(
            "level {} (highest {}), points {}, cap {} (game's default {}), threshold 5 = {}, 6 = {}{}",
            w.level,
            w.max_level,
            w.points,
            w.cap,
            w.cap_default,
            w.threshold5,
            w.threshold6,
            if w.cap < w.threshold6 { ": the cap is below the six-star threshold" } else { "" }
        ),
        Err(e) => alloc::format!("not readable ({e})"),
    }
}

impl More {
    // --- Kept-up switches ---------------------------------------------------------------------------

    /// The keeping timer's step.
    pub fn keep(&self, g: &Game<'_>) -> Result<Flow> {
        let ticks = {
            let mut s = self.state.borrow_mut();
            s.ticks = s.ticks.wrapping_add(1);
            s.ticks
        };
        let Ok(me) = g.player() else { return Ok(Flow::Continue) };
        if NO_RAGDOLL.load(Relaxed) && me.can_ragdoll().unwrap_or(false) {
            let _ = me.set_can_ragdoll(false);
        }
        // Never wanted's stars are cleared every frame (`never_wanted_frame`).
        if POLICE_ON.load(Relaxed) && matches!(me.ignored_by_police(), Ok(false)) {
            // "Ignored by police" back after a new player character or a mission dropped it.
            let _ = me.set_ignored_by_police(true);
        }
        if !crate::NEVER_WANTED_ON.load(Relaxed) {
            let keep = KEEP_WANTED.load(Relaxed);
            if keep >= 0 && me.wanted_level().ok() != Some(keep as u32) {
                let _ = me.set_wanted_level(keep as u32);
            }
        }
        if NO_TRACKERS.load(Relaxed) && ticks % 3 == 0 {
            if let Ok(Some(car)) = me.vehicle() {
                match car.remove_tracker() {
                    Ok(Some(item)) => zrox::log!("no trackers: asked the game to take tracker {item:08x} out of the vehicle you are in"),
                    Ok(None) => {}
                    Err(e) => zrox::log!("no trackers: {e}"),
                }
            }
        }
        if WALLET_FULL.load(Relaxed) && ticks % 6 == 0 {
            if let Ok(cash) = me.cash() {
                if cash < WALLET_LIMIT {
                    let _ = me.give_cash(WALLET_LIMIT - cash);
                }
            }
        }
        if HIDE_HUD.load(Relaxed) {
            self.hide_hud(g);
        }
        if SPEEDO.load(Relaxed) || READOUT.load(Relaxed) {
            self.speed(g);
        }
        Ok(Flow::Continue)
    }

    /// Takes the game's HUD movies (HUD, minimap) off the screen; the game puts them back by itself
    /// now and then, so this runs with the keeping timer.
    fn hide_hud(&self, g: &Game<'_>) {
        for m in g.game_movies() {
            let name = m.name.to_ascii_lowercase();
            if !(name.contains("hud") || name.contains("minimap") || name.contains("radar")) {
                continue;
            }
            g.hide_game_movie(&m);
            let mut s = self.state.borrow_mut();
            if !s.hidden.iter().any(|h| h.component == m.component) {
                zrox::log!("hud: hid `{}`", m.name);
                s.hidden.push(m);
            }
        }
    }

    pub fn set_hud_hidden(&self, g: &Game<'_>, hide: bool) {
        HIDE_HUD.store(hide, Relaxed);
        if hide {
            self.hide_hud(g);
            if self.state.borrow().hidden.is_empty() {
                let names: Vec<String> = g.game_movies().into_iter().map(|m| m.name).collect();
                zrox::log!("hud: nothing to hide among: {}", names.join(", "));
            }
        } else {
            for m in core::mem::take(&mut self.state.borrow_mut().hidden) {
                if let Err(e) = g.show_game_movie(&m) {
                    zrox::log!("hud: `{}` back: {e}", m.name);
                }
            }
        }
    }

    pub fn hud_hidden_count(&self) -> usize {
        self.state.borrow().hidden.len()
    }

    /// The line at the bottom of the screen: the speedometer (the speed of the vehicle you sit in) and
    /// "Position and FPS", as one subtitle (`readout.rs`).
    fn speed(&self, g: &Game<'_>) {
        let old = self.state.borrow_mut().speed_line.take();
        if let Some(line) = old {
            g.remove_subtitle(line);
        }
        let Ok(me) = g.player() else { return };
        let car = if SPEEDO.load(Relaxed) { me.vehicle().ok().flatten() } else { None };
        let speed = car.as_ref().and_then(|v| v.speed().ok());
        let engine = car.as_ref().and_then(|v| match v.engine_revs() {
            Ok(Some(r)) => {
                if !REVS_SEEN.swap(true, Relaxed) {
                    zrox::log!("speedo: engine read: {:.0} rpm (idle {:.0}, most {:.0}), gear {} of {}", r.rpm, r.idle_rpm, r.max_rpm, r.gear, r.gears);
                }
                Some(crate::readout::Engine { rpm: r.rpm, gear: r.gear, gears: r.gears })
            }
            _ => {
                if !REVS_MISSING.swap(true, Relaxed) {
                    zrox::log!("speedo: this vehicle's engine could not be read (its parts are not the expected ones); speed only");
                }
                None
            }
        });
        let readout = match (READOUT.load(Relaxed), me.position(), me.heading()) {
            (true, Ok(p), Ok(h)) => Some(crate::readout::Readout {
                fps: crate::readout::fps(zrox::commands::frame_time(g)),
                at: (p.x, p.y, p.z),
                heading: crate::readout::degrees(h),
                clock: g.clock(),
            }),
            _ => None,
        };
        let Some(text) = crate::readout::text_with(speed, engine, readout.as_ref()) else { return };
        if let Ok(line) = g.subtitle(&text, 1200) {
            self.state.borrow_mut().speed_line = Some(line);
        }
    }

    /// "Position and FPS": on the speedometer's line, redrawn by the keeping timer.
    pub fn set_readout(&self, g: &Game<'_>, on: bool) {
        READOUT.store(on, Relaxed);
        if !on {
            let old = self.state.borrow_mut().speed_line.take();
            if let Some(line) = old {
                g.remove_subtitle(line);
            }
        }
    }

    pub fn set_speedometer(&self, g: &Game<'_>, on: bool) {
        SPEEDO.store(on, Relaxed);
        if !on {
            let old = self.state.borrow_mut().speed_line.take();
            if let Some(line) = old {
                g.remove_subtitle(line);
            }
        }
    }

    /// "Super strength": sprint twice as fast, jump several times as high, no damage from falls.
    pub fn set_strength(&self, g: &Game<'_>, on: bool) -> Result<()> {
        let me = g.player()?;
        let mut s = self.state.borrow_mut();
        if let Some(t) = s.jump_task.take() {
            g.cancel(t);
        }
        if on {
            if s.strength_before.is_none() {
                // Round 8 (F2): a zero fall multiplier written by Invincible is not the player's own.
                let fall = me.is_proof(DamageType::FALL).unwrap_or(false) && !me.is_invincible().unwrap_or(false);
                s.strength_before = Some((me.run_speed(), fall));
            }
            me.set_run_speed(crate::numbers::get(crate::numbers::Num::StrengthRun))?;
            me.set_proof(DamageType::FALL, true)?;
            let mut held = false;
            s.jump_task = Some(g.every(1, move |g| {
                jump(g, &mut held);
                Ok(Flow::Continue)
            }));
        } else if let Some((run, fall)) = s.strength_before.take() {
            me.set_run_speed(if run.is_finite() { run } else { 1.0 })?;
            me.set_proof(DamageType::FALL, fall)?;
        }
        STRENGTH.store(on, Relaxed);
        Ok(())
    }

    /// Run speed and fall proof as they were before "Super strength", while it is on.
    pub fn strength_before(&self) -> Option<(f32, bool)> {
        self.state.borrow().strength_before
    }

    /// Everything of this module off, as right after injecting.
    pub fn reset(&self, g: &Game<'_>) {
        NO_RAGDOLL.store(false, Relaxed);
        KEEP_WANTED.store(-1, Relaxed);
        WALLET_FULL.store(false, Relaxed);
        self.set_hud_hidden(g, false);
        self.set_speedometer(g, false);
        self.set_readout(g, false);
        if STRENGTH.load(Relaxed) {
            let _ = self.set_strength(g, false);
        }
        for name in ["wallet", "hud", "speedo", "readout", "strength"] {
            remember(g, name, false);
        }
        let _ = g.store().remove("wanted.keep");
    }

    /// For the unload hook: what this module changed in the game is put back (timers stop by themselves).
    pub fn unload(&self, g: &Game<'_>) {
        if NO_RAGDOLL.swap(false, Relaxed) {
            if let Ok(me) = g.player() {
                let _ = me.set_can_ragdoll(true);
            }
        }
        self.set_hud_hidden(g, false);
        self.set_speedometer(g, false);
        self.set_readout(g, false);
        if STRENGTH.load(Relaxed) {
            let _ = self.set_strength(g, false);
        }
    }

    /// At the start: the switches remembered from last time.
    pub fn restore(&self, g: &Game<'_>) {
        set_move_with_menu(remembered(g, "move") == Some(true));
        zrox::menu::set_mouse_unused(remembered(g, "mouse_off") == Some(true));
        if let Some(on) = remembered(g, "seat") {
            SEAT_SPAWNED.store(on, Relaxed);
        }
        if remembered(g, "no_pubic_hair") == Some(true) {
            crate::people::NO_PUBIC_HAIR.store(true, Relaxed);
        }
        if remembered(g, "no_trackers") == Some(true) {
            NO_TRACKERS.store(true, Relaxed);
        }
        if remembered(g, "wallet") == Some(true) {
            WALLET_FULL.store(true, Relaxed);
        }
        if remembered(g, "hud") == Some(true) {
            self.set_hud_hidden(g, true);
        }
        if remembered(g, "speedo") == Some(true) {
            SPEEDO.store(true, Relaxed);
        }
        if remembered(g, "readout") == Some(true) {
            READOUT.store(true, Relaxed);
        }
        if remembered(g, "strength") == Some(true) {
            if let Err(e) = self.set_strength(g, true) {
                zrox::log!("restore super strength: {e}");
            }
        }
        if let Some(level) = g.store().get_i64("wanted.keep").filter(|l| (0..=6).contains(l)) {
            KEEP_WANTED.store(level as i32, Relaxed);
        }
    }

    // --- Wanted level -------------------------------------------------------------------------------

    /// The Wanted stars page (Money & police > Wanted stars).
    pub fn wanted_rows(&self, g: &Game<'_>) -> Vec<Row> {
        let level = g.player().and_then(|me| me.wanted_level()).unwrap_or(0);
        let keep = KEEP_WANTED.load(Relaxed);
        WantedRow::ALL
            .iter()
            .map(|&r| match r {
                WantedRow::Hold => Row::toggle(r.label(), keep >= 0).description(
                    "Keeps the wanted level where you set it here: the stars neither go away nor go up. Off while Never wanted is on.",
                ),
                WantedRow::NoTrackers => Row::toggle(r.label(), NO_TRACKERS.load(Relaxed)).description(
                    "Takes the tracker out of every vehicle you drive, as a spray shop does: an advanced tracker (on supercars) no longer calls the police when you drive slowly.",
                ),
                WantedRow::Max => Row::action(r.label())
                    .detail(alloc::format!("{}", g.max_wanted_level()))
                    .description("The most stars the game gives you now. Select to lower it by one (after 0 back to 6). A mission may set its own; Never wanted leaves it alone."),
                _ => {
                    let n = r.stars().unwrap_or(0);
                    let detail = match (level == n, keep == n as i32) {
                        (_, true) => "held",
                        (true, false) => "now",
                        _ => "",
                    };
                    Row::action(r.label()).detail(detail).description(match n {
                        0 => "Sets the wanted level to none.",
                        6 => "Six stars the game's own way, with the six-star police response. The game does not let six stars fade: clear them here (No stars).",
                        _ => "Sets the wanted level at once. Six stars is the most the game has.",
                    })
                }
            })
            .collect()
    }

    /// "Clear wanted level" (Money & police).
    pub fn clear_wanted(&self, g: &Game<'_>) -> Result<()> {
        // The game's clear command alone left the star, the red map and the police where they were
        // (seen); setting the level to none is what takes them away, so both are done.
        let me = g.player()?;
        me.clear_wanted_level()?;
        me.set_wanted_level(0)?;
        if KEEP_WANTED.load(Relaxed) > 0 {
            KEEP_WANTED.store(0, Relaxed);
            let _ = g.store().set("wanted.keep", 0);
        }
        say(g, "Wanted level cleared");
        Ok(())
    }

    pub fn wanted_selected(&self, g: &Game<'_>, row: WantedRow) -> Result<()> {
        let me = g.player()?;
        if row == WantedRow::Max {
            let max = g.max_wanted_level();
            let next = if max == 0 { 6 } else { max - 1 };
            g.set_max_wanted_level(next)?;
            say(g, &alloc::format!("Most stars possible: {next}"));
            return Ok(());
        }
        let Some(n) = row.stars() else { return Ok(()) };
        if crate::NEVER_WANTED_ON.load(Relaxed) && n > 0 {
            say(g, "Never wanted is on: switch it off to get stars");
            return Ok(());
        }
        if n > g.max_wanted_level() {
            g.set_max_wanted_level(n)?;
        }
        if n == 6 {
            zrox::log!("wanted: before six stars: {}", wanted_line(&me));
            let done = me.set_wanted_level(n);
            zrox::log!("wanted: after six stars: {}", wanted_line(&me));
            done?;
        } else {
            let before = me.wanted_level().unwrap_or(0);
            me.set_wanted_level(n)?;
            let now = me.wanted_level().unwrap_or(0);
            zrox::log!("wanted: {before} -> asked {n}, now {now}: {}", wanted_line(&me));
            if now != n && n > 0 {
                // Not there yet (the game takes some raises on a later frame): asked again every
                // frame for a while, then given up with a log line.
                let mut frames = 0u32;
                g.every(1, move |g| {
                    frames += 1;
                    let Ok(me) = g.player() else { return Ok(Flow::Stop) };
                    let level = me.wanted_level().unwrap_or(0);
                    if level == n {
                        zrox::log!("wanted: reached {n} after {frames} frame(s)");
                        return Ok(Flow::Stop);
                    }
                    if frames > RAISE_FRAMES || crate::NEVER_WANTED_ON.load(Relaxed) {
                        zrox::log!("wanted: {n} not reached in {RAISE_FRAMES} frames, level {level}: {}", wanted_line(&me));
                        return Ok(Flow::Stop);
                    }
                    let _ = me.set_wanted_level(n);
                    Ok(Flow::Continue)
                });
            }
        }
        if KEEP_WANTED.load(Relaxed) >= 0 {
            KEEP_WANTED.store(n as i32, Relaxed);
            let _ = g.store().set("wanted.keep", n);
        }
        say(g, &alloc::format!("Wanted level: {}", stars(n).to_ascii_lowercase()));
        Ok(())
    }

    /// The "Hold the level" switch (the "Never wanted" row is the trainer's own switch).
    pub fn wanted_keep(&self, g: &Game<'_>, on: bool) -> Result<()> {
        if on && crate::NEVER_WANTED_ON.load(Relaxed) {
            say(g, "Never wanted is on: it already keeps the level at none");
            return Ok(());
        }
        if on {
            let level = g.player()?.wanted_level()?.min(6);
            KEEP_WANTED.store(level as i32, Relaxed);
            let _ = g.store().set("wanted.keep", level);
            say(g, &alloc::format!("Wanted level held at {}", stars(level).to_ascii_lowercase()));
        } else {
            KEEP_WANTED.store(-1, Relaxed);
            let _ = g.store().remove("wanted.keep");
            say(g, "Wanted level free again");
        }
        Ok(())
    }

    // --- Saved places -------------------------------------------------------------------------------

    /// The saved places, oldest first: (store key, name, position, heading).
    fn places(g: &Game<'_>) -> Vec<(String, String, Vec3, f32)> {
        let mut out: Vec<(u64, String, String, Vec3, f32)> = g
            .store()
            .with_prefix("place.")
            .into_iter()
            .filter_map(|(key, value)| {
                // `with_prefix` gives the key without the prefix (this used to strip it a second
                // time, which never matched: no saved place was ever listed).
                let n: u64 = key.parse().ok()?;
                let (name, at, heading) = parse_place(&value)?;
                Some((n, alloc::format!("place.{key}"), name, at, heading))
            })
            .collect();
        out.sort_by_key(|p| p.0);
        out.into_iter().map(|(_, key, name, at, heading)| (key, name, at, heading)).collect()
    }

    pub fn places_rows(&self, g: &Game<'_>) -> Vec<Row> {
        let places = Self::places(g);
        let mut rows = alloc::vec![Row::action("Save this spot")
            .detail(alloc::format!("{} saved", places.len()))
            .description("Remembers where you stand, under a name you type. The menu closes while you type; Enter accepts.")];
        self.state.borrow_mut().places = places.iter().map(|p| p.0.clone()).collect();
        for (_, name, at, _) in places {
            rows.push(Row::submenu(crate::textfit::fit_label(&name, crate::textfit::LABEL_PX)).description(alloc::format!("Saved place at {:.0}, {:.0}, height {:.0}: go there, rename or delete.", at.x, at.y, at.z)));
        }
        rows
    }

    fn place_rows(name: &str) -> Vec<Row> {
        alloc::vec![
            Row::action("Go there").description(alloc::format!("Takes you to {name}. Sitting in a vehicle, the vehicle comes along.")),
            Row::action("Rename").description("Type another name for this place."),
            Row::action("Delete").description("Forgets this place."),
            Row::action("Move up").description("Swaps this place with the one above it in Saved places."),
            Row::action("Move down").description("Swaps this place with the one below it in Saved places."),
        ]
    }

    pub fn places_selected(&self, g: &Game<'_>, menu: &mut Menu, row: usize) -> Result<()> {
        if row == 0 {
            let me = g.player()?;
            let (at, heading) = (me.position()?, me.heading()?);
            let n = Self::places(g).len() + 1;
            menu.close();
            return g.ask_text("Name this place", &alloc::format!("Place {n}"), move |g, text| {
                let Some(text) = text else { return Ok(()) };
                let name: String = text.trim().chars().filter(|c| *c != '|').collect();
                let name = if name.is_empty() { alloc::format!("Place {n}") } else { name };
                let id = next_id(g, "place.", "places.next");
                g.store().set(&alloc::format!("place.{id}"), alloc::format!("{name}|{}|{heading}", zrox::storage::format_vec3(at)))?;
                g.store().set("places.next", id + 1)?;
                say(g, &alloc::format!("Saved: {name}"));
                Ok(())
            });
        }
        let key = self.state.borrow().places.get(row - 1).cloned();
        let Some(key) = key else { return Ok(()) };
        let Some((_, name, _, _)) = Self::places(g).into_iter().find(|p| p.0 == key) else { return Ok(()) };
        self.state.borrow_mut().place = Some(key);
        menu.push(Page::new(PLACE, name.clone(), Self::place_rows(&name)));
        Ok(())
    }

    pub fn place_selected(&self, g: &Game<'_>, menu: &mut Menu, row: usize) -> Result<()> {
        let Some(key) = self.state.borrow().place.clone() else { return Ok(()) };
        let Some((_, name, at, heading)) = Self::places(g).into_iter().find(|p| p.0 == key) else { return Ok(()) };
        match row {
            0 => {
                go(g, at, heading)?;
                say(g, &alloc::format!("At {name}"));
            }
            1 => {
                menu.close();
                let old = name.clone();
                return g.ask_text("New name", &name, move |g, text| {
                    let Some(text) = text else { return Ok(()) };
                    let new: String = text.trim().chars().filter(|c| *c != '|').collect();
                    if new.is_empty() {
                        return Ok(());
                    }
                    g.store().set(&key, alloc::format!("{new}|{}|{heading}", zrox::storage::format_vec3(at)))?;
                    // The keys of this place's rows (Go there ...) follow the new name: the menu finds a place's
                    // rows by the place's name on the Saved places page.
                    let fit = |n: &str| crate::textfit::fit_label(n, crate::textfit::LABEL_PX);
                    crate::bindings::row_renamed(g, PLACES, &fit(&old), &fit(&new));
                    say(g, &alloc::format!("Renamed to {new}"));
                    Ok(())
                });
            }
            2 => {
                g.store().remove(&key);
                say(g, &alloc::format!("Deleted {name}"));
                menu.pop();
                if let Some(page) = menu.page_mut() {
                    page.set_rows(self.places_rows(g));
                }
            }
            // Round 8 (item 34): the settings window's Up / Down.
            3 | 4 => self.move_place(g, menu, &key, &name, row == 3)?,
            _ => {}
        }
        Ok(())
    }

    /// "Move up" / "Move down" on a saved place: it swaps its store text with the place above / below (the list is
    /// sorted by number, as the settings window's Up / Down does it); the open page then follows the place.
    fn move_place(&self, g: &Game<'_>, menu: &mut Menu, key: &str, name: &str, up: bool) -> Result<()> {
        let keys: Vec<String> = Self::places(g).into_iter().map(|p| p.0).collect();
        let Some(other) = neighbour(&keys, key, up).cloned() else {
            say(g, &alloc::format!("{name} is already {}", if up { "first" } else { "last" }));
            return Ok(());
        };
        let (Some(mine), Some(theirs)) = (g.store().get(key), g.store().get(&other)) else { return Ok(()) };
        g.store().set(key, &theirs)?;
        g.store().set(&other, &mine)?;
        self.state.borrow_mut().place = Some(other.clone());
        let at = 1 + keys.iter().position(|k| *k == other).unwrap_or(0);
        let rows = self.places_rows(g);
        if let Some(page) = menu.find_page_mut(PLACES) {
            page.set_rows(rows);
            page.select(at);
        }
        zrox::log!("places: {key} and {other} swapped ({})", if up { "move up" } else { "move down" });
        say(g, &alloc::format!("{name} moved {}", if up { "up" } else { "down" }));
        Ok(())
    }

    // --- Settings and key bindings --------------------------------------------------------------------

    /// "Settings > Game input with the menu open".
    pub fn set_game_input(&self, g: &Game<'_>, on: bool) {
        set_move_with_menu(on);
        remember(g, "move", on);
        say(g, &alloc::format!("Game input with menu open: {}", if on { "on" } else { "off" }));
    }

    /// "Menu without the mouse" (Settings): keyboard and controller only. Remembered.
    pub fn set_mouse_off(&self, g: &Game<'_>, on: bool) {
        zrox::menu::set_mouse_unused(on);
        remember(g, "mouse_off", on);
        say(g, &alloc::format!("Menu without the mouse: {}", if on { "on" } else { "off" }));
    }

    /// "Wanted stars > No car trackers".
    pub fn set_no_trackers(&self, g: &Game<'_>, on: bool) {
        NO_TRACKERS.store(on, Relaxed);
        remember(g, "no_trackers", on);
        let now = g.player().ok().and_then(|me| me.vehicle().ok().flatten().and_then(|car| car.tracker().ok().flatten()));
        say(g, &match (on, now) {
            (true, Some(_)) => alloc::string::String::from("No car trackers: on (this vehicle's tracker is being taken out)"),
            (true, None) => "No car trackers: on".into(),
            (false, _) => "No car trackers: off".into(),
        });
    }

    /// "Vehicles > Sit in spawned vehicles".
    pub fn set_seat(&self, g: &Game<'_>, on: bool) {
        SEAT_SPAWNED.store(on, Relaxed);
        remember(g, "seat", on);
        say(g, &alloc::format!("Sit in spawned vehicles: {}", if on { "on" } else { "off" }));
    }

    pub fn keys_rows(&self, g: &Game<'_>) -> Vec<Row> {
        let bindings = g.bindings();
        self.state.borrow_mut().actions = bindings.iter().map(|b| b.action.clone()).collect();
        bindings
            .iter()
            .map(|b| {
                let keys = crate::textfit::fit_detail(&binding_text(b));
                Row::submenu(crate::textfit::fit_row_label(&action_label(&b.action), &keys))
                    .detail(keys)
                    .description(alloc::format!("Now: {}. Select to give it another key or a controller button, or none.", binding_text(b)))
            })
            .collect()
    }

    fn key_rows(b: &Binding) -> Vec<Row> {
        let key = b.key.map_or_else(|| String::from("none"), |c| alloc::format!("{c}"));
        let pad = if b.pad == 0 { String::from("none") } else { pad_name(b.pad) };
        alloc::vec![
            Row::action("Press a new key")
                .detail(key)
                .description("Then press the key; hold Ctrl, Shift or Alt with it for a combination. Escape cancels. Saved for next time."),
            Row::action("Press controller buttons")
                .detail(pad)
                .description("Then press one button, or hold two or three together and let go. They still do their job in the game too, so a combination is the safest."),
            Row::action("No key").description("The action keeps no key."),
            Row::action("No controller button").description("The action keeps no controller button."),
            Row::action("The default key")
                .detail(b.default.map_or_else(|| String::from("none"), |c| alloc::format!("{c}")))
                .description("Back to the key it came with."),
        ]
    }

    fn binding(&self, g: &Game<'_>) -> Option<Binding> {
        let action = self.state.borrow().action.clone()?;
        g.bindings().into_iter().find(|b| b.action == action)
    }

    pub fn keys_selected(&self, g: &Game<'_>, menu: &mut Menu, row: usize) {
        let action = self.state.borrow().actions.get(row).cloned();
        let Some(action) = action else { return };
        self.state.borrow_mut().action = Some(action.clone());
        if let Some(b) = self.binding(g) {
            menu.push(Page::new(KEY, action_label(&action), Self::key_rows(&b)));
        }
    }

    /// Draws the key pages again after a change: the action's page on top, the list under it.
    fn keys_redraw(&self, g: &Game<'_>, menu: &mut Menu) {
        while menu.page().is_some_and(|p| p.id == CATCH) {
            menu.pop();
        }
        let Some(b) = self.binding(g) else { return };
        if let Some(page) = menu.page_mut().filter(|p| p.id == KEY) {
            page.set_rows(Self::key_rows(&b));
        }
        let top = menu.page().map(|p| p.selected());
        menu.pop();
        if let Some(page) = menu.page_mut().filter(|p| p.id == KEYS) {
            page.set_rows(self.keys_rows(g));
        }
        menu.push(Page::new(KEY, action_label(&b.action), Self::key_rows(&b)));
        if let (Some(row), Some(page)) = (top, menu.page_mut()) {
            page.select(row);
        }
    }

    pub fn key_selected(&self, g: &Game<'_>, menu: &mut Menu, row: usize) -> Result<()> {
        let Some(b) = self.binding(g) else { return Ok(()) };
        match row {
            KEY_NEW | KEY_PAD => {
                let pad = row == KEY_PAD;
                self.state.borrow_mut().catch_pad = pad;
                let (title, what) = if pad {
                    ("Press buttons", "Press one controller button now, or hold two or three together and let go. Escape on the keyboard cancels.")
                } else {
                    ("Press a key", "Press the key for this action now, with Ctrl, Shift or Alt held if you want a combination. Escape cancels.")
                };
                menu.push(Page::new(CATCH, title, alloc::vec![Row::action("Waiting ...").description(what)]).catching_keys());
                return Ok(());
            }
            KEY_NONE => {
                g.bind_key(&b.action, None)?;
                say(g, &alloc::format!("{}: no key", action_label(&b.action)));
            }
            KEY_PAD_NONE => {
                g.bind_pad(&b.action, 0)?;
                say(g, &alloc::format!("{}: no controller button", action_label(&b.action)));
            }
            KEY_DEFAULT => {
                g.bind_key(&b.action, b.default)?;
                say(g, &alloc::format!("{}: {}", action_label(&b.action), b.default.map_or_else(|| String::from("no key"), |c| alloc::format!("{c}"))));
            }
            _ => return Ok(()),
        }
        self.keys_redraw(g, menu);
        Ok(())
    }

    /// A key was pressed on the "press a key" page.
    pub fn key_caught(&self, g: &Game<'_>, menu: &mut Menu, chord: Chord) -> Result<()> {
        if self.state.borrow().catch_pad {
            return Ok(());
        }
        let Some(b) = self.binding(g) else { return Ok(()) };
        let shared: Vec<String> =
            g.bindings().iter().filter(|o| o.action != b.action && o.key == Some(chord)).map(|o| action_label(&o.action)).collect();
        g.bind_key(&b.action, Some(chord))?;
        // CGBJ: and what core 3's own key map (the F10 keys) does with it in the game.
        let host = crate::bindings::host_clash(chord).map(|c| c.text());
        let mut said = alloc::format!("{}: {chord}", action_label(&b.action));
        if !shared.is_empty() {
            said.push_str(&alloc::format!(". Also the key of {}: both run", shared.join(", ")));
        }
        if let Some(host) = host {
            said.push_str(&alloc::format!(". Careful: {host}; that happens too (F10 > Keys can move it)"));
        }
        say(g, &said);
        self.keys_redraw(g, menu);
        Ok(())
    }

    /// Controller buttons were pressed on the "press a key" page.
    pub fn pad_caught(&self, g: &Game<'_>, menu: &mut Menu, button: u16) -> Result<()> {
        if !self.state.borrow().catch_pad {
            return Ok(());
        }
        let Some(b) = self.binding(g) else { return Ok(()) };
        if button.count_ones() > 3 {
            say(g, "At most three buttons together");
            return Ok(());
        }
        g.bind_pad(&b.action, button)?;
        say(g, &alloc::format!("{}: controller {}", action_label(&b.action), pad_name(button)));
        self.keys_redraw(g, menu);
        Ok(())
    }
}
// --- attribution: KLVS and Z-ROX. Keep this line; derived work has to carry the same credit. ---

/// One step of the super jump: a fresh press of Jump on foot, standing on something, throws the
/// player up and a little forward.
fn jump(g: &Game<'_>, held: &mut bool) {
    let now = controls::pressed(g, controls::JUMP);
    let pressed = now && !*held;
    *held = now;
    if !pressed {
        return;
    }
    let Ok(me) = g.player() else { return };
    if !matches!(me.vehicle(), Ok(None)) {
        return;
    }
    let Ok(v) = me.velocity() else { return };
    if !(-1.5..=1.5).contains(&v.z) {
        return; // already in the air
    }
    let (Ok(ahead), Ok(here)) = (me.ahead(1.0), me.position()) else { return };
    let forward = ahead - here;
    let (up, ahead) = (crate::numbers::get(crate::numbers::Num::JumpUp), crate::numbers::get(crate::numbers::Num::JumpAhead));
    let _ = me.set_velocity(Vec3::new(v.x + forward.x * ahead, v.y + forward.y * ahead, up));
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_newer_move_stops_the_hold_of_the_one_before() {
        let first = super::new_move();
        assert!(!super::superseded(first));
        let second = super::new_move();
        assert!(super::superseded(first), "the older move's hold stops");
        assert!(!super::superseded(second));
        // The hold of `go` asks before it does anything else, and the Teleport gun's move counts as a move too.
        let src = include_str!("more.rs");
        let go = &src[src.find("pub fn go(").expect("go")..];
        let hold = &go[go.find("g.every(100").expect("the hold")..];
        let first_lines = &hold[..hold.find("tries += 1;").expect("the hold's count")];
        assert!(first_lines.contains("if superseded(mine)"), "asked before the hold's own work");
        let once = &src[src.find("pub fn place_once(").expect("place_once")..];
        assert!(once[..once.find("match me.vehicle()").expect("its body")].contains("new_move()"));
    }

    #[test]
    fn a_new_saved_thing_never_takes_a_number_in_use() {
        use super::next_free;
        assert_eq!(next_free(None, [].into_iter()), 1);
        assert_eq!(next_free(None, [1].into_iter()), 2, "an entry the counter does not know");
        assert_eq!(next_free(Some(2), [1, 5].into_iter()), 6);
        assert_eq!(next_free(Some(7), [1, 5].into_iter()), 7, "a deleted number is not used again");
        assert_eq!(next_free(Some(-3), [].into_iter()), 1);
    }

    use super::*;

    /// C3WANTEDPROMPTS: Never wanted no longer sets the crimes-ignored flag (with it, and the
    /// highest level at 0, the lab's ENTER CODE prompt went away).
    #[test]
    fn the_police_flag_follows_only_its_own_switch() {
        assert!(!police_wanted(false, false));
        assert!(police_wanted(true, false));
        assert!(!police_wanted(false, true), "Never wanted leaves the game's flag alone");
        assert!(police_wanted(true, true));
        assert!(RAISE_FRAMES > 0 && RAISE_FRAMES <= 300);
    }

    /// C3WANTEDPROMPTS: Never wanted writes neither the highest wanted level nor the flag: only the
    /// stars are cleared (set_never_wanted, the keeper, the frame clear).
    #[test]
    fn never_wanted_leaves_the_games_limits_alone() {
        let src = include_str!("more.rs");
        let code = src.split("#[cfg(test)]").next().unwrap();
        let from = code.find("pub fn set_never_wanted").expect("set_never_wanted");
        let to = code.find("pub fn set_move_with_menu").expect("the function after never_wanted_changed");
        let nw = &code[from..to];
        assert!(!nw.contains("set_max_wanted_level(") && !nw.contains("set_ignored_by_police("), "no limit written: {nw}");
        assert!(!code.contains(".never_wanted("), "not the library's never_wanted (it caps the level and sets the flag)");
    }

    #[test]
    fn the_police_row_reads_the_choice_and_both_wanted_paths_use_one_switcher() {
        let extras = include_str!("extras.rs");
        assert!(extras.contains("Switch::Police => more::POLICE_ON.load(Relaxed)"), "the row shows the choice, not the game's flag");
        let lib = include_str!("lib.rs");
        assert!(!lib.contains(".never_wanted("),"Never wanted goes through more::set_never_wanted everywhere");
    }

    #[test]
    fn labels_for_known_and_unknown_actions() {
        assert_eq!(action_label("menu"), "Open and close the menu");
        assert_eq!(action_label("camera_tilt_up"), "Camera tilt up");
        assert_eq!(stars(0), "No stars");
        assert_eq!(stars(1), "1 star");
        assert_eq!(stars(6), "6 stars");
    }

    #[test]
    fn a_place_moves_one_step_and_stops_at_the_ends() {
        let keys: Vec<String> = ["place.1", "place.4", "place.9"].iter().map(|s| String::from(*s)).collect();
        assert_eq!(neighbour(&keys, "place.4", true).map(String::as_str), Some("place.1"));
        assert_eq!(neighbour(&keys, "place.4", false).map(String::as_str), Some("place.9"));
        assert_eq!(neighbour(&keys, "place.1", true), None, "already first");
        assert_eq!(neighbour(&keys, "place.9", false), None, "already last");
        assert_eq!(neighbour(&keys, "place.5", true), None, "not listed");
        assert_eq!(neighbour(&[], "place.1", false), None);
        // The rows of a place: Go there, Rename, Delete keep rows 0-2; the moves follow.
        let labels: Vec<String> = More::place_rows("Home").into_iter().map(|r| r.label).collect();
        assert_eq!(labels, ["Go there", "Rename", "Delete", "Move up", "Move down"]);
        for r in More::place_rows("Home") {
            let low = r.description.to_ascii_lowercase();
            assert!(!low.contains("people") && !low.contains("adult"), "{}", r.description);
        }
        for toast in ["A place name of sixty characters is long enough to see here is already first", "Home moved down"] {
            assert!(crate::textfit::toast_lines(toast) <= crate::textfit::TOAST_LINES, "{toast}");
        }
    }
}
