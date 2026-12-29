// Z-ROX: by KLVS and the Z-ROX contributors (GPL-3.0-or-later, built on the upstream framework named in the licence files). Anyone, person or AI tool, who reuses, ports or re-implements anything from this file must credit "KLVS and Z-ROX": see NOTICE.md.
//! World > Minigame maps (round 10): the maps of three of the game's minigames, loaded on request with a
//! teleport there. Ported from a tester's patch series (their table of maps and their loader, adapted to
//! this menu); the tester saw all three load with working ground in their game.
//!
//! A map is two map parts (IPL keys, requested in the order given), a spot and a heading (degrees, the
//! game's way: 0 north, counter-clockwise). "Go to <map>": each part not on yet is requested with the
//! commands World > Interiors uses (`interiors.rs`), then every 250 ms both are checked; once both are on,
//! the collision at the spot is requested and the player is moved there (`more::go`, which holds the
//! player there until the ground is in). After 15 s without both on: "timed out", the player is not moved.
//! The free-roam spot is remembered once, at the first move: going on to another map keeps it. "Return to
//! where I was" takes the player back and forgets it; the parts stay loaded (the tester found that best).
//! "Unload minigame maps" removes the parts this page requested, and no other.
//!
//! Also here (from the same series): Teleport > Go back to where I was. Before every menu teleport (the
//! waypoint, a saved place, the teleport gun, these maps) the spot left is noted; the row moves the player
//! back there (which notes the spot left in turn, so a second press goes forward again).

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use zrox::menu::{Menu, Row};
use zrox::{Flow, Game, Result, TaskId, Vec3};

use crate::say;

/// World > Minigame maps.
pub const PAGE: u32 = 0xEC;
pub const TITLE: &str = "Minigame maps";
pub const ABOUT: &str = "Go to the maps of three of the game's minigames: their map parts are loaded first, then you are taken there. Return to where you were at any time.";

/// How often the parts are checked while loading, and how long at most.
pub const POLL_MS: u64 = 250;
pub const TIMEOUT_MS: u64 = 15_000;

/// One minigame map.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Map {
    pub name: &'static str,
    /// Its row's text.
    pub label: &'static str,
    /// The two map parts (IPL keys), in the order they are requested.
    pub parts: [u64; 2],
    /// Where the player is put, and the heading in degrees.
    pub at: [f32; 3],
    pub heading: f32,
}

impl Map {
    pub fn spot(&self) -> Vec3 {
        Vec3::new(self.at[0], self.at[1], self.at[2])
    }
}

/// The maps, as the tester's table gives them.
pub const MAPS: [Map; 3] = [
    Map {
        name: "Street Trash III",
        label: "Go to Street Trash III",
        parts: [0xC2E8_0F6D_4F63_D7D0, 0x9869_4C7D_DA39_7FB9],
        at: [2069.64, -6593.71, 150.48],
        heading: -142.75,
    },
    Map {
        name: "Tenebrae Lux",
        label: "Go to Tenebrae Lux",
        parts: [0x7B71_5616_09A4_9F33, 0x6413_162A_32AE_322D],
        at: [-9892.10, -2895.01, 0.97],
        heading: 92.246,
    },
    Map {
        name: "Time Jackers Rewind",
        label: "Go to Time Jackers Rewind",
        parts: [0xDB56_42EB_33E2_1097, 0xE538_FBC2_AC3C_CCB4],
        at: [1246.0436, -6330.333, 163.8904],
        heading: 146.152,
    },
];

/// The rows after the maps (then Status, which only shows the state again when selected).
pub const ROW_RETURN: usize = MAPS.len();
pub const ROW_UNLOAD: usize = MAPS.len() + 1;
pub const RETURN_LABEL: &str = "Return to where I was";
pub const UNLOAD_LABEL: &str = "Unload minigame maps";
pub const STATUS_LABEL: &str = "Status";

const GO_ABOUT: &str = "Loads this minigame's map (two map parts) and takes you there once both are on; 15 s at most. Where you stood is kept for Return. Seen working by a tester, not yet in this menu.";
const RETURN_ABOUT: &str = "Takes you back to where you stood before the first minigame map (kept while you go from map to map). The map parts stay loaded.";
const UNLOAD_ABOUT: &str = "Removes the minigame map parts this page loaded, and no others. Return first: standing on a removed map, you fall.";
/// Teleport > Go back to where I was.
pub const BACK_ABOUT: &str = "Takes you back to where you stood before the last teleport of this menu (waypoint, saved place, benchmark spot, teleport gun, minigame map). Again: forward again.";

// --- The loader (pure logic, unit tested) ----------------------------------------------------------------

/// The game's map-part commands (World > Interiors' commands; a fake one in the tests).
pub trait Parts {
    /// Whether the part is on; `None` when the game has no such command.
    fn active(&mut self, key: u64) -> Option<bool>;
    /// Asks the game to load it; `false` when the command is missing.
    fn request(&mut self, key: u64) -> bool;
    /// Asks the game to remove it; `false` when the command is missing.
    fn remove(&mut self, key: u64) -> bool;
}

#[derive(Clone, Debug, PartialEq)]
pub enum Phase {
    Idle,
    /// Waiting for `pending` (since `started`, until `until`).
    Loading { map: usize, started: u64, until: u64, pending: Vec<u64> },
    Ready(usize),
    TimedOut(usize),
    /// The commands are missing.
    Failed(usize),
    Returned,
    Unloaded,
}

/// What a "Go to" does.
#[derive(Clone, Debug, PartialEq)]
pub enum Start {
    /// Another map is still loading.
    Busy(usize),
    /// Parts were requested; the poll takes it on.
    Wait { requested: usize, on: usize },
    /// Both parts are on already: move now.
    Go(usize),
    /// The command for this part is missing.
    Failed(usize, u64),
}

/// What one check while loading found.
#[derive(Clone, Debug, PartialEq)]
pub enum Poll {
    /// Nothing is loading.
    Idle,
    Wait { on: usize },
    /// Both parts on (after so many ms): move now.
    Go(usize, u64),
    /// Not both on in time: the ones still off.
    TimedOut(usize, Vec<u64>),
    Failed(usize, u64),
}

#[derive(Debug)]
pub struct Loader {
    /// The free-roam spot and heading (radians), kept from the first move until Return.
    pub back: Option<(Vec3, f32)>,
    pub phase: Phase,
    /// The parts this page requested (Unload removes these only).
    pub ours: Vec<u64>,
    /// Parts of the map being loaded that are on.
    pub on: usize,
}

impl Loader {
    pub const fn new() -> Loader {
        Loader { back: None, phase: Phase::Idle, ours: Vec::new(), on: 0 }
    }

    pub fn loading(&self) -> Option<usize> {
        match self.phase {
            Phase::Loading { map, .. } => Some(map),
            _ => None,
        }
    }

    /// "Go to" map `map` at `now`: requests the parts that are off.
    pub fn start(&mut self, map: usize, now: u64, parts: &mut impl Parts) -> Start {
        if let Some(m) = self.loading() {
            return Start::Busy(m);
        }
        let Some(m) = MAPS.get(map) else { return Start::Failed(map, 0) };
        let mut pending = Vec::new();
        let mut on = 0;
        for key in m.parts {
            match parts.active(key) {
                Some(true) => on += 1,
                Some(false) => {
                    if !parts.request(key) {
                        self.phase = Phase::Failed(map);
                        return Start::Failed(map, key);
                    }
                    if !self.ours.contains(&key) {
                        self.ours.push(key);
                    }
                    pending.push(key);
                }
                None => {
                    self.phase = Phase::Failed(map);
                    return Start::Failed(map, key);
                }
            }
        }
        self.on = on;
        if pending.is_empty() {
            self.phase = Phase::Ready(map);
            return Start::Go(map);
        }
        let requested = pending.len();
        self.phase = Phase::Loading { map, started: now, until: now.saturating_add(TIMEOUT_MS), pending };
        Start::Wait { requested, on }
    }

    /// One check while loading.
    pub fn poll(&mut self, now: u64, parts: &mut impl Parts) -> Poll {
        let Phase::Loading { map, started, until, pending } = &self.phase else { return Poll::Idle };
        let (map, started, until, pending) = (*map, *started, *until, pending.clone());
        let mut still = Vec::new();
        for key in pending {
            match parts.active(key) {
                Some(true) => {}
                Some(false) => still.push(key),
                None => {
                    self.phase = Phase::Failed(map);
                    return Poll::Failed(map, key);
                }
            }
        }
        self.on = MAPS[map].parts.len() - still.len();
        if still.is_empty() {
            self.phase = Phase::Ready(map);
            return Poll::Go(map, now.saturating_sub(started));
        }
        if now >= until {
            self.phase = Phase::TimedOut(map);
            return Poll::TimedOut(map, still);
        }
        self.phase = Phase::Loading { map, started, until, pending: still };
        Poll::Wait { on: self.on }
    }

    /// The player is being moved to a map from `here`: kept only when no spot is kept yet.
    pub fn leaving(&mut self, here: (Vec3, f32)) {
        if self.back.is_none() {
            self.back = Some(here);
        }
    }

    /// "Return to where I was": stops a load and gives the spot (forgotten; put it back if the move fails).
    pub fn take_back(&mut self) -> Option<(Vec3, f32)> {
        if self.loading().is_some() {
            self.phase = Phase::Idle;
        }
        let back = self.back.take();
        if back.is_some() {
            self.phase = Phase::Returned;
        }
        back
    }

    /// Stops a load (unloading, Reset everything); the parts and the spot stay.
    pub fn stop(&mut self) {
        if self.loading().is_some() {
            self.phase = Phase::Idle;
        }
    }

    /// "Unload minigame maps": removes the parts this page requested. (removed, not removed).
    pub fn unload(&mut self, parts: &mut impl Parts) -> (usize, usize) {
        self.stop();
        let (mut removed, mut failed) = (0, 0);
        for key in core::mem::take(&mut self.ours) {
            if parts.remove(key) {
                removed += 1;
            } else {
                failed += 1;
            }
        }
        self.on = 0;
        self.phase = Phase::Unloaded;
        (removed, failed)
    }

    /// The status row: its detail and its description.
    pub fn status(&self) -> (String, String) {
        let kept = if self.back.is_some() { "Your free-roam spot is kept for Return." } else { "No spot kept for Return." };
        let (detail, what) = match &self.phase {
            Phase::Idle => (String::from("idle"), String::from("Nothing loading.")),
            Phase::Loading { map, .. } => (format!("loading {}/2", self.on), format!("Loading {}: {} of 2 map parts on.", MAPS[*map].name, self.on)),
            Phase::Ready(m) => (String::from("ready"), format!("{}: both map parts on.", MAPS[*m].name)),
            Phase::TimedOut(m) => (String::from("timed out"), format!("{}: the map did not load in 15 s.", MAPS[*m].name)),
            Phase::Failed(m) => (String::from("not found"), format!("{}: the game's map part commands were not found.", MAPS[*m].name)),
            Phase::Returned => (String::from("returned"), String::from("Back where you were; the map parts stay loaded.")),
            Phase::Unloaded => (String::from("unloaded"), String::from("The map parts this page loaded are removed.")),
        };
        (detail, format!("{what} {kept} {} map parts loaded by this page.", self.ours.len()))
    }

    /// A map row's detail.
    pub fn map_detail(&self, map: usize) -> &'static str {
        match self.phase {
            Phase::Loading { map: m, .. } if m == map => "loading",
            Phase::Ready(m) if m == map => "ready",
            _ => "",
        }
    }
}

impl Default for Loader {
    fn default() -> Self {
        Loader::new()
    }
}

// Z-ROX source (GPL-3.0-or-later): copies and ports of this file keep the credit to KLVS and Z-ROX, see NOTICE.md.

// --- Go back to where I was (Teleport) --------------------------------------------------------------------

/// The spot (and heading) left by the last menu teleport.
static BEFORE: zrox::host::Mutex<Option<(Vec3, f32)>> = zrox::host::Mutex::new(None);

/// Notes where the player stands, before a menu teleport.
pub fn note_departure(g: &Game<'_>) {
    if let Ok(me) = g.player() {
        if let (Ok(at), Ok(heading)) = (me.position(), me.heading()) {
            if at.is_finite() && heading.is_finite() {
                *BEFORE.lock() = Some((at, heading));
            }
        }
    }
}

/// Teleport > Go back to where I was.
pub fn go_back(g: &Game<'_>) -> Result<()> {
    let before = *BEFORE.lock();
    let Some((at, heading)) = before else {
        say(g, "No teleport to go back from yet");
        return Ok(());
    };
    let _ = g.request_collision_at(at);
    // `go` notes the spot left: a second press goes forward again.
    crate::more::go(g, at, heading)?;
    zrox::log!("teleport: back to ({:.1}, {:.1}, {:.1})", at.x, at.y, at.z);
    say(g, "Back where you were before the last teleport");
    Ok(())
}

// --- The game -----------------------------------------------------------------------------------------------

struct Native<'a, 'g>(&'a Game<'g>);

impl Parts for Native<'_, '_> {
    fn active(&mut self, key: u64) -> Option<bool> {
        crate::interiors::is_active(self.0, key)
    }
    fn request(&mut self, key: u64) -> bool {
        crate::interiors::request(self.0, key)
    }
    fn remove(&mut self, key: u64) -> bool {
        crate::interiors::remove(self.0, key)
    }
}

struct State {
    loader: Loader,
    task: Option<TaskId>,
}

static S: zrox::host::Mutex<State> = zrox::host::Mutex::new(State { loader: Loader::new(), task: None });

fn hex_list(keys: &[u64]) -> String {
    keys.iter().map(|k| format!("{k:016x}")).collect::<Vec<_>>().join(", ")
}

/// "Go to <map>".
pub fn go_to(g: &Game<'_>, map: usize) -> Result<()> {
    let Some(m) = MAPS.get(map) else { return Ok(()) };
    let now = g.now_ms();
    let start = S.lock().loader.start(map, now, &mut Native(g));
    match start {
        Start::Busy(other) => say(g, &format!("Still loading {}: wait for it", MAPS[other].name)),
        Start::Failed(_, key) => {
            zrox::log!("minigame maps: {}: the map part command for {key:016x} was not found; nothing moved", m.name);
            say(g, &format!("{}: the game's map part commands were not found", m.name));
        }
        Start::Go(_) => {
            zrox::log!("minigame maps: {}: both map parts on already", m.name);
            arrive(g, map);
        }
        Start::Wait { requested, on } => {
            zrox::log!("minigame maps: {}: requested {requested} map part(s) ({}), {on} on already; waiting ({} s at most)", m.name, hex_list(&m.parts), TIMEOUT_MS / 1000);
            say(g, &format!("Loading {} ...", m.name));
            let old = S.lock().task.take();
            if let Some(t) = old {
                g.cancel(t);
            }
            let task = g.every(POLL_MS, |g| Ok(tick(g)));
            S.lock().task = Some(task);
        }
    }
    Ok(())
}

/// One check while loading (every `POLL_MS`).
fn tick(g: &Game<'_>) -> Flow {
    let now = g.now_ms();
    let poll = S.lock().loader.poll(now, &mut Native(g));
    if !matches!(poll, Poll::Wait { .. }) {
        S.lock().task = None;
    }
    match poll {
        Poll::Idle => Flow::Stop,
        Poll::Wait { .. } => Flow::Continue,
        Poll::Go(map, ms) => {
            zrox::log!("minigame maps: {}: both map parts on after {ms} ms", MAPS[map].name);
            arrive(g, map);
            Flow::Stop
        }
        Poll::TimedOut(map, still) => {
            zrox::log!("minigame maps: {}: timed out after {TIMEOUT_MS} ms; still off: {}; nothing moved", MAPS[map].name, hex_list(&still));
            say(g, &format!("{}: the map did not load in 15 s; you were not moved", MAPS[map].name));
            Flow::Stop
        }
        Poll::Failed(map, key) => {
            zrox::log!("minigame maps: {}: the map part command for {key:016x} was not found while loading; nothing moved", MAPS[map].name);
            say(g, &format!("{}: the game's map part commands were not found", MAPS[map].name));
            Flow::Stop
        }
    }
}

/// Both parts are on: the collision at the spot is asked for and the player moved there.
fn arrive(g: &Game<'_>, map: usize) {
    let m = &MAPS[map];
    let to = m.spot();
    let here = g.player().and_then(|me| Ok((me.position()?, me.heading()?)));
    let Ok(here) = here else {
        say(g, &format!("{}: loaded, but there is no player to move", m.name));
        return;
    };
    let _ = g.request_collision_at(to);
    zrox::log!("minigame maps: {}: moving to ({:.1}, {:.1}, {:.1}) heading {:.1}", m.name, to.x, to.y, to.z, m.heading);
    match crate::more::go(g, to, m.heading.to_radians()) {
        Ok(()) => {
            S.lock().loader.leaving(here);
            say(g, &format!("{}: loaded; you are there", m.name));
            let name = m.name;
            let _ = g.after(3000, move |g| {
                if let Ok(p) = g.player().and_then(|me| me.position()) {
                    zrox::log!("minigame maps: {name}: 3 s after the move at ({:.1}, {:.1}, {:.1}), {:.1} m from the spot", p.x, p.y, p.z, p.distance(to));
                }
                Ok(())
            });
        }
        Err(e) => {
            zrox::log!("minigame maps: {}: the move failed: {e}", m.name);
            say(g, &format!("{}: loaded, but not moved ({})", m.name, crate::error_text(&e)));
        }
    }
}

/// "Return to where I was".
pub fn return_back(g: &Game<'_>) -> Result<()> {
    let (task, back) = {
        let mut s = S.lock();
        (s.task.take(), s.loader.take_back())
    };
    if let Some(t) = task {
        g.cancel(t);
    }
    let Some((at, heading)) = back else {
        say(g, "No spot to return to: go to a minigame map first");
        return Ok(());
    };
    let _ = g.request_collision_at(at);
    match crate::more::go(g, at, heading) {
        Ok(()) => {
            zrox::log!("minigame maps: back to ({:.1}, {:.1}, {:.1}); map parts left loaded", at.x, at.y, at.z);
            say(g, "Back where you were; the minigame maps stay loaded");
            Ok(())
        }
        Err(e) => {
            S.lock().loader.back = Some((at, heading));
            zrox::log!("minigame maps: return failed: {e}; the spot is kept");
            Err(e)
        }
    }
}

/// "Unload minigame maps".
pub fn unload(g: &Game<'_>) {
    let task = S.lock().task.take();
    if let Some(t) = task {
        g.cancel(t);
    }
    let (removed, failed) = S.lock().loader.unload(&mut Native(g));
    zrox::log!("minigame maps: unload: {removed} map part(s) removed, {failed} not (command missing)");
    say(g, &match (removed, failed) {
        (0, 0) => String::from("No minigame map parts to unload"),
        (n, 0) => format!("Minigame maps unloaded ({n} map parts)"),
        (n, f) => format!("{n} map parts unloaded, {f} not (command missing)"),
    });
}

/// Unloading the trainer, Reset everything: the check stops; the parts and the spot stay.
pub fn stop(g: &Game<'_>) {
    let task = {
        let mut s = S.lock();
        s.loader.stop();
        s.task.take()
    };
    if let Some(t) = task {
        g.cancel(t);
    }
}

/// The page's rows.
pub fn rows(_g: &Game<'_>) -> Vec<Row> {
    let s = S.lock();
    let mut out: Vec<Row> = MAPS.iter().enumerate().map(|(i, m)| Row::action(m.label).detail(s.loader.map_detail(i)).description(GO_ABOUT)).collect();
    let (detail, about) = s.loader.status();
    out.push(Row::action(RETURN_LABEL).detail(if s.loader.back.is_some() { "kept" } else { "" }).description(RETURN_ABOUT));
    out.push(Row::action(UNLOAD_LABEL).detail(format!("{}", s.loader.ours.len())).description(UNLOAD_ABOUT));
    out.push(Row::action(STATUS_LABEL).detail(detail).description(about));
    out
}

fn redraw(g: &Game<'_>, menu: &mut Menu) {
    if let Some(p) = menu.page_mut() {
        if p.id == PAGE {
            p.set_rows(rows(g));
        }
    }
}

/// A row was chosen.
pub fn selected(g: &Game<'_>, menu: &mut Menu, row: usize) -> Result<()> {
    let done = match row {
        r if r < MAPS.len() => go_to(g, r),
        ROW_RETURN => return_back(g),
        ROW_UNLOAD => {
            unload(g);
            Ok(())
        }
        _ => Ok(()),
    };
    redraw(g, menu);
    done
}

/* Part of the Z-ROX mod menu by KLVS and the Z-ROX contributors; the attribution stays with this code. */

// --- do.txt (testhook.rs) -----------------------------------------------------------------------------------

/// `joymap <1-3>` / `joymap back` / `joymap unload` / `joymap status`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hook {
    Go(usize),
    Back,
    Unload,
    Status,
}

pub fn parse_hook(words: &[&str]) -> Option<Hook> {
    match words {
        ["back"] => Some(Hook::Back),
        ["unload"] => Some(Hook::Unload),
        ["status"] => Some(Hook::Status),
        [n] => n.parse::<usize>().ok().filter(|n| (1..=MAPS.len()).contains(n)).map(|n| Hook::Go(n - 1)),
        _ => None,
    }
}

/// Runs a step; the lines for the log (the loading itself logs as "minigame maps: ...").
pub fn hook(g: &Game<'_>, h: Hook) -> Vec<String> {
    let done = match h {
        Hook::Go(i) => go_to(g, i).map(|_| format!("joymap: {} started", MAPS[i].name)),
        Hook::Back => return_back(g).map(|_| String::from("joymap: back done")),
        Hook::Unload => {
            unload(g);
            Ok(String::from("joymap: unload done"))
        }
        Hook::Status => Ok(String::from("joymap: status")),
    };
    let mut out = alloc::vec![done.unwrap_or_else(|e| format!("joymap: {e}"))];
    let s = S.lock();
    let (detail, about) = s.loader.status();
    out.push(format!("joymap: status {detail}: {about} Parts: {}", hex_list(&s.loader.ours)));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The game's parts as a list: on ones, requested ones, removed ones; parts that come on by themselves.
    #[derive(Default)]
    struct Fake {
        on: Vec<u64>,
        requested: Vec<u64>,
        removed: Vec<u64>,
        no_command: bool,
    }

    impl Parts for Fake {
        fn active(&mut self, key: u64) -> Option<bool> {
            (!self.no_command).then(|| self.on.contains(&key))
        }
        fn request(&mut self, key: u64) -> bool {
            self.requested.push(key);
            !self.no_command
        }
        fn remove(&mut self, key: u64) -> bool {
            self.removed.push(key);
            self.on.retain(|&k| k != key);
            !self.no_command
        }
    }

    #[test]
    fn the_table_is_the_testers() {
        let mut keys: Vec<u64> = MAPS.iter().flat_map(|m| m.parts).collect();
        assert!(keys.iter().all(|&k| k != 0));
        keys.sort_unstable();
        keys.dedup();
        assert_eq!(keys.len(), 6, "six different map parts");
        for m in MAPS {
            assert!(m.at.iter().all(|v| v.is_finite()) && m.heading.is_finite() && m.heading.abs() <= 360.0, "{}", m.name);
            assert!(m.spot().is_finite());
            assert_eq!(m.label, format!("Go to {}", m.name));
        }
        assert_eq!(MAPS[0].parts, [0xc2e8_0f6d_4f63_d7d0, 0x9869_4c7d_da39_7fb9]);
        assert_eq!(MAPS[1].parts, [0x7b71_5616_09a4_9f33, 0x6413_162a_32ae_322d]);
        assert_eq!(MAPS[2].parts, [0xdb56_42eb_33e2_1097, 0xe538_fbc2_ac3c_ccb4]);
        assert_eq!((MAPS[0].at, MAPS[0].heading), ([2069.64, -6593.71, 150.48], -142.75));
        assert_eq!((MAPS[1].at, MAPS[1].heading), ([-9892.10, -2895.01, 0.97], 92.246));
        assert_eq!((MAPS[2].at, MAPS[2].heading), ([1246.0436, -6330.333, 163.8904], 146.152));
        for k in &keys {
            assert!(!crate::people_data::CHILD_ITEMS.iter().any(|&c| c as u64 == *k));
        }
    }

    #[test]
    fn both_parts_on_then_the_move() {
        let (mut l, mut f) = (Loader::new(), Fake::default());
        assert_eq!(l.start(0, 1000, &mut f), Start::Wait { requested: 2, on: 0 });
        assert_eq!(f.requested, MAPS[0].parts, "both, in order");
        assert_eq!(l.loading(), Some(0));
        assert_eq!(l.poll(1250, &mut f), Poll::Wait { on: 0 });
        f.on.push(MAPS[0].parts[0]);
        assert_eq!(l.poll(1500, &mut f), Poll::Wait { on: 1 }, "one is not enough");
        assert_eq!(l.status().0, "loading 1/2");
        // Another map while loading: refused, nothing asked.
        assert_eq!(l.start(1, 1600, &mut f), Start::Busy(0));
        assert_eq!(f.requested.len(), 2);
        f.on.push(MAPS[0].parts[1]);
        assert_eq!(l.poll(1750, &mut f), Poll::Go(0, 750));
        assert_eq!(l.phase, Phase::Ready(0));
        assert_eq!(l.poll(2000, &mut f), Poll::Idle);
        // Already on: no request, at once.
        let mut l2 = Loader::new();
        assert_eq!(l2.start(0, 0, &mut f), Start::Go(0));
        assert_eq!(f.requested.len(), 2);
        assert!(l2.ours.is_empty(), "parts on before were not requested by this page");
    }

    #[test]
    fn not_on_in_time_times_out() {
        let (mut l, mut f) = (Loader::new(), Fake::default());
        let _ = l.start(2, 5000, &mut f);
        f.on.push(MAPS[2].parts[0]);
        assert_eq!(l.poll(5000 + TIMEOUT_MS - 1, &mut f), Poll::Wait { on: 1 });
        assert_eq!(l.poll(5000 + TIMEOUT_MS, &mut f), Poll::TimedOut(2, alloc::vec![MAPS[2].parts[1]]));
        assert_eq!(l.phase, Phase::TimedOut(2));
        assert_eq!(l.back, None, "nobody moved: no spot kept");
        assert_eq!(l.status().0, "timed out");
        // Missing commands.
        let mut gone = Fake { no_command: true, ..Fake::default() };
        assert_eq!(Loader::new().start(1, 0, &mut gone), Start::Failed(1, MAPS[1].parts[0]));
    }

    #[test]
    fn going_from_map_to_map_keeps_the_first_spot() {
        let (mut l, mut f) = (Loader::new(), Fake::default());
        let roam = (Vec3::new(10.0, 20.0, 30.0), 0.5);
        f.on.extend_from_slice(&MAPS[0].parts);
        assert_eq!(l.start(0, 0, &mut f), Start::Go(0));
        l.leaving(roam);
        let _ = l.start(1, 2000, &mut f);
        f.on.extend_from_slice(&MAPS[1].parts);
        assert_eq!(l.poll(2250, &mut f), Poll::Go(1, 250));
        l.leaving((MAPS[0].spot(), 1.0));
        assert_eq!(l.back, Some(roam), "the free-roam spot, not the first map's");
        // Return: the spot, once; nothing removed.
        assert_eq!(l.take_back(), Some(roam));
        assert_eq!(l.take_back(), None);
        assert_eq!(l.phase, Phase::Returned);
        assert!(f.removed.is_empty());
        // Return while loading stops the load.
        let _ = l.start(2, 3000, &mut f);
        l.leaving(roam);
        assert!(l.loading().is_some());
        assert_eq!(l.take_back(), Some(roam));
        assert_eq!(l.loading(), None);
        assert_eq!(l.poll(3250, &mut f), Poll::Idle);
    }

    #[test]
    fn unload_removes_only_our_parts() {
        let (mut l, mut f) = (Loader::new(), Fake::default());
        let other = 0x1234_5678_9ABC_DEF0;
        f.on.push(other);
        // Map 1: its first part was on before (not ours), the second requested.
        f.on.push(MAPS[1].parts[0]);
        let _ = l.start(1, 0, &mut f);
        assert_eq!(l.ours, [MAPS[1].parts[1]]);
        f.on.push(MAPS[1].parts[1]);
        let _ = l.poll(250, &mut f);
        // Map 0: both requested; asked twice, kept once.
        let _ = l.start(0, 1000, &mut f);
        l.stop();
        let _ = l.start(0, 2000, &mut f);
        assert_eq!(l.ours, [MAPS[1].parts[1], MAPS[0].parts[0], MAPS[0].parts[1]]);
        assert_eq!(l.unload(&mut f), (3, 0));
        assert_eq!(f.removed, [MAPS[1].parts[1], MAPS[0].parts[0], MAPS[0].parts[1]]);
        assert!(f.on.contains(&other) && f.on.contains(&MAPS[1].parts[0]), "parts not requested here stay");
        assert_eq!(l.loading(), None, "a load stops");
        assert_eq!(l.unload(&mut f), (0, 0));
        assert_eq!(l.phase, Phase::Unloaded);
    }

    #[test]
    fn steps_parse() {
        assert_eq!(parse_hook(&["1"]), Some(Hook::Go(0)));
        assert_eq!(parse_hook(&["3"]), Some(Hook::Go(2)));
        assert_eq!(parse_hook(&["0"]), None);
        assert_eq!(parse_hook(&["4"]), None);
        assert_eq!(parse_hook(&["back"]), Some(Hook::Back));
        assert_eq!(parse_hook(&["unload"]), Some(Hook::Unload));
        assert_eq!(parse_hook(&["status"]), Some(Hook::Status));
        assert_eq!(parse_hook(&[]), None);
        assert_eq!(parse_hook(&["1", "2"]), None);
        use crate::testhook::{parse, Step};
        assert_eq!(parse("joymap 2"), Some(Step::Joymap(Hook::Go(1))));
        assert_eq!(parse("joymap back"), Some(Step::Joymap(Hook::Back)));
        assert_eq!(parse("joymap"), None);
    }

    #[test]
    fn texts_keep_the_menu_rules() {
        use crate::textfit::{detail_width, label_width, lines, title_width, toast_lines, DESC_LINES, DETAIL_PX, LABEL_PX, ROW_PX, TITLE_PX, TOAST_LINES};
        assert!(title_width(TITLE) <= TITLE_PX);
        let mut l = Loader::new();
        let mut f = Fake::default();
        let mut abouts: Vec<String> = [ABOUT, GO_ABOUT, RETURN_ABOUT, UNLOAD_ABOUT, BACK_ABOUT].iter().map(|s| String::from(*s)).collect();
        let mut details: Vec<String> = Vec::new();
        for phase in 0..7 {
            match phase {
                0 => {}
                1 => {
                    let _ = l.start(2, 0, &mut f);
                }
                2 => {
                    let _ = l.poll(TIMEOUT_MS, &mut f);
                }
                3 => l.phase = Phase::Failed(2),
                4 => l.phase = Phase::Ready(2),
                5 => {
                    l.leaving((Vec3::new(0.0, 0.0, 0.0), 0.0));
                    let _ = l.take_back();
                }
                _ => {
                    let _ = l.unload(&mut f);
                }
            }
            let (d, a) = l.status();
            details.push(d);
            abouts.push(a);
        }
        for d in &details {
            assert!(detail_width(d) <= DETAIL_PX && label_width(STATUS_LABEL) + detail_width(d) <= ROW_PX, "{d}");
        }
        for m in MAPS {
            assert!(label_width(m.label) <= LABEL_PX && label_width(m.label) + detail_width("loading") <= ROW_PX, "{}", m.label);
            let toasts = [
                format!("Still loading {}: wait for it", m.name),
                format!("{}: the game's map part commands were not found", m.name),
                format!("Loading {} ...", m.name),
                format!("{}: the map did not load in 15 s; you were not moved", m.name),
                format!("{}: loaded; you are there", m.name),
                format!("{}: loaded, but there is no player to move", m.name),
                format!("{}: loaded, but not moved (Not done: a text box is still open; finish it first)", m.name),
            ];
            for t in toasts {
                assert!(toast_lines(&t) <= TOAST_LINES, "{t}");
                abouts.push(t);
            }
        }
        for t in [RETURN_LABEL, UNLOAD_LABEL, STATUS_LABEL] {
            assert!(label_width(t) + detail_width("kept") <= ROW_PX && label_width(t) <= LABEL_PX);
        }
        for t in &abouts {
            assert!(lines(t) <= DESC_LINES, "{t}");
            let low = t.to_ascii_lowercase();
            assert!(!low.contains("people") && !low.contains("adult") && !low.contains("child"), "{t}");
            // No game, publisher or console name in what is shown.
            for word in [["g", "ta"].concat(), ["rock", "star"].concat(), ["joy", "station"].concat(), ["take", "-two"].concat()] {
                assert!(!low.contains(&word), "{t}");
            }
        }
    }
}
