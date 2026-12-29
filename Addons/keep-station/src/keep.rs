//! What the player picked last, and what each vehicle they get into is asked for (docs/topics/keep-station.md).
//!
//! [`Keep::step`] looks once a frame, on the thread that updates the title's audio. While the player stays in a vehicle it
//! learns their picks; when they drive another it asks that one's radio for the last pick, or leaves it and says why; and
//! two seconds later it looks whether that is what plays.

use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use larp_addon::Tone;

use crate::title::{self, Asks, By, Game, PRIORITY, Player, Radio, Request, Station, Turn};

/// How long after a request the radio is looked at.
const LOOK_BACK: Duration = Duration::from_secs(2);
/// How long a radio may take to come on before it counts as one that did not.
const COMES_ON: Duration = Duration::from_secs(10);

/// What the player picked last.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Choice {
    /// The hash of the station's name; 0: none was picked.
    pub name: u32,
    /// Off: they switched the radio off. The station before it stays named.
    pub on: bool,
    /// The wheel showed the station when it was picked: it is then not asked for while the wheel does not (Spotify's, signed
    /// out).
    pub wheel: bool,
    /// The title's words for it, for the menu and the log.
    pub words: String,
}

impl Choice {
    pub const fn none() -> Choice {
        Choice { name: 0, on: true, wheel: false, words: String::new() }
    }

    /// Whether anything was picked.
    pub fn made(&self) -> bool {
        self.name != 0 || !self.on
    }

    /// Whether a vehicle would get the same from `other`.
    pub fn same(&self, other: &Choice) -> bool {
        (self.name, self.on, self.wheel) == (other.name, other.on, other.wheel)
    }

    pub fn said(&self) -> String {
        match self {
            Choice { on: false, .. } => "radio off".into(),
            Choice { name: 0, .. } => "nothing".into(),
            Choice { words, name, .. } if words.is_empty() => format!("{name:08x}"),
            Choice { words, .. } => format!("\"{words}\""),
        }
    }
}

/// Why a vehicle is left as the game has it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Left {
    /// The player sat in it when the switch was thrown.
    Adopted,
    Nothing,
    Mission,
    Gone,
    /// For the test run ([`Keep::load`]).
    Alternate,
}

impl Left {
    fn words(self) -> &'static str {
        match self {
            Left::Adopted => "switched on in it",
            Left::Nothing => "nothing chosen",
            Left::Mission => "a mission has it",
            Left::Gone => "that station is not there this time",
            Left::Alternate => "alternate",
        }
    }
}

/// How often what came about. Every vehicle counts once in `carried` or `left`, every carried one ends in one of the four
/// after it, and [`Counts::add_up`] holds them to it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Counts {
    frames: u64,
    picks: u32,
    cars: u32,
    carried: u32,
    left: [u32; 5],
    kept: u32,
    not_kept: u32,
    /// The player picked another before the look back.
    changed: u32,
    /// They got out before it, or switched the add-on off.
    unchecked: u32,
    /// Requests sent while the title had a station stored that it plays first.
    stored: u32,
}

impl Counts {
    fn add_up(&self, waits: u32) -> bool {
        self.cars == self.carried + self.left.iter().sum::<u32>()
            && self.carried == self.kept + self.not_kept + self.changed + self.unchecked + waits
    }
}

/// A request that is still to be looked back at.
#[derive(Debug)]
struct Wait {
    car: u32,
    since: Instant,
    name: u32,
    turn: Turn,
    said: String,
}

impl Wait {
    /// Whether the radio does as it was asked; `None`: that cannot be said yet.
    fn kept(&self, waited: Duration, plays: u32, r: &Radio, owner: u32) -> Option<bool> {
        match self.turn {
            Turn::Off => Some(!r.on),
            _ if r.on => Some(plays == self.name),
            // Someone else has it off for now (the title itself while the engine is off), or it is still coming on.
            _ if r.switch_by.owner != owner || waited < COMES_ON => None,
            _ => Some(false),
        }
    }
}

/// The vehicle that is being got into.
struct Car {
    id: u32,
    manager: usize,
    radio: usize,
    owner: u32,
    stored: usize,
    /// The title's game clock now.
    clock: u32,
}

/// All that is kept from frame to frame.
pub struct Keep {
    choice: Choice,
    /// The vehicle the player drives, seen to already.
    car: Option<u32>,
    /// The next one is the one they sat in when the switch was thrown.
    adopt: bool,
    /// The station of the choice is not there now: the next vehicle would not get it.
    gone: bool,
    /// The time of the newest pick that is known, of a station and of the switch: only what is newer is learned.
    seen: [u32; 2],
    waits: Option<Wait>,
    /// Whether the next vehicle that would get the station is left alone; `None`: no test run.
    alternate: Option<bool>,
    /// The stations' words by their names, each asked for once.
    words: Vec<(u32, String)>,
    counts: Counts,
    /// For [`Keep::line`]: the last vehicle's station when the player got in, what it plays now, and the frames said already.
    before: String,
    now: String,
    plays: Option<(usize, bool)>,
    lined: u64,
}

static KEEP: Mutex<Keep> = Mutex::new(Keep::new());

/// The one of this run. Held for no longer than a frame's look takes.
pub fn keep() -> MutexGuard<'static, Keep> {
    KEEP.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Keep {
    pub const fn new() -> Keep {
        Keep {
            choice: Choice::none(),
            car: None,
            adopt: false,
            gone: false,
            seen: [0; 2],
            waits: None,
            alternate: None,
            words: Vec::new(),
            counts: Counts { frames: 0, picks: 0, cars: 0, carried: 0, left: [0; 5], kept: 0, not_kept: 0, changed: 0, unchecked: 0, stored: 0 },
            before: String::new(),
            now: String::new(),
            plays: None,
            lined: 0,
        }
    }

    /// What was picked in the last session. `alternate`: every second vehicle that would get the station is left alone, so
    /// that a run shows both.
    pub fn load(&mut self, choice: Choice, alternate: bool) {
        self.choice = choice;
        self.alternate = alternate.then_some(false);
    }

    pub fn choice(&self) -> &Choice {
        &self.choice
    }

    /// For the menu, while the switch is on.
    pub fn status(&self) -> (String, Tone) {
        match &self.choice {
            c if !c.made() => ("No station picked yet".into(), Tone::Dim),
            c if !c.on => ("Next car: radio off".into(), Tone::Good),
            c if self.gone && c.words.is_empty() => ("The station you picked is not there now".into(), Tone::Dim),
            c if self.gone => (format!("{} is not there now", c.words), Tone::Dim),
            c if c.words.is_empty() => ("Next car: the station you picked".into(), Tone::Good),
            c => (format!("Next car: {}", c.words), Tone::Good),
        }
    }

    /// The switch was thrown while the game runs: the vehicle the player sits in stays as it is, and what they picked in it
    /// already is learned.
    pub fn adopt(&mut self) {
        self.car = None;
        self.adopt = true;
    }

    /// The player is out of the vehicle, or the switch is off: nothing more is done for it.
    pub fn out(&mut self) {
        self.car = None;
        if let Some(w) = self.waits.take() {
            self.counts.unchecked += 1;
            tracing::info!("keep-station: car {:08x}: over before it was looked back at", w.car);
        }
    }

    /// One frame, after the title's own update of its radios. Whether the choice is another one now.
    pub fn step(&mut self, game: &Game, manager: usize, now: Instant) -> bool {
        self.counts.frames += 1;
        let Some(player) = Player::at(manager) else { return false };
        // (In every frame, on foot too, so that the menu does not promise a station that has gone.)
        self.gone = self.is_gone(Station::at(self.look_up(game, manager)));
        if player.vehicle == 0 {
            self.adopt = false;
            self.out();
            return false;
        }
        // (0 is before the manager gave the owners out, all ones what asks in nobody's name.)
        if !player.drives || matches!(player.owner, 0 | u32::MAX) {
            return false;
        }
        let Some(id) = player.vehicle_id() else { return false };
        if self.car.is_some_and(|car| car != id) {
            self.out();
        }
        if (game.has_radio)(player.vehicle) == 0 {
            return false;
        }
        // (The radio may come some frames after the player.)
        let radio = (game.radio_of)(player.vehicle, 1, 0);
        let (Some(r), Some(clock)) = (Radio::at(radio), game.clock()) else { return false };
        let mut another = false;
        if self.car.is_some() {
            another = self.learn(game, &r, player.owner, clock);
            self.look_back(game, &r, player.owner, now);
        } else {
            let Some(asked) = title::asked(radio) else { return false };
            self.enter(game, &Car { id, manager, radio, owner: player.owner, stored: player.stored, clock }, &r, &asked, now);
        }
        if self.plays != Some((r.plays, r.on)) {
            self.plays = Some((r.plays, r.on));
            self.now = format!("{}, {}", self.said(game, Station::at(r.plays)), on(r.on));
        }
        another
    }

    /// The station of the choice as the title has it now; 0: none.
    fn look_up(&self, game: &Game, manager: usize) -> usize {
        if self.choice.on && self.choice.name != 0 { (game.named)(manager, self.choice.name) } else { 0 }
    }

    /// Whether a station was picked that the player cannot have now: the title has none of that name (`found`), or the wheel
    /// does not show it any more.
    fn is_gone(&self, found: Option<Station>) -> bool {
        self.choice.on && self.choice.name != 0 && found.is_none_or(|s| self.choice.wheel && s.away)
    }

    /// Takes over what the player picked since the last look. Theirs is only what was asked in the name the title keeps for
    /// them: all else, the title's own switching off as they get out too, comes in other names. But for one: a podcast that is
    /// over is switched off with the very request the wheel makes. So "off" while one plays is no pick of "radio off": nothing
    /// is picked then, and the next vehicle has its own station.
    fn learn(&mut self, game: &Game, r: &Radio, owner: u32, clock: u32) -> bool {
        // (The title's game clock may start from 0 again where it starts over.)
        self.seen = self.seen.map(|seen| seen.min(clock));
        let new = |by: &By, seen: u32| by.owner == owner && by.at > seen && by.at <= clock;
        let station = if new(&r.station_by, self.seen[0]) { Station::at(r.station) } else { None };
        let switch = new(&r.switch_by, self.seen[1]).then_some(r.switch);
        if station.is_none() && switch.is_none() {
            return false;
        }
        let mut choice = self.choice.clone();
        let mut said = None;
        if let Some(s) = station {
            self.seen[0] = r.station_by.at;
            if !matches!(s.name, 0 | title::ANY) {
                choice = Choice { name: s.name, on: true, wheel: !s.away, words: self.words(game, s.name) };
                said = Some(self.said(game, station));
            }
        }
        if let Some(switch) = switch {
            self.seen[1] = r.switch_by.at;
            match switch {
                1 => choice.on = true,
                2 if Station::at(r.station).is_some_and(|s| s.name == title::PODCASTS) => {
                    choice = Choice::none();
                    said = None;
                }
                2 => choice.on = false,
                _ => {}
            }
        }
        self.counts.picks += 1;
        if self.waits.take().is_some() {
            self.counts.changed += 1;
        }
        let said = said.filter(|_| choice.on).unwrap_or_else(|| choice.said());
        tracing::info!("keep-station: chosen {said}");
        let another = !choice.same(&self.choice);
        self.choice = choice;
        another
    }

    /// What is asked of the radio the player gets, or why nothing is. `found`: the station of the choice, if the title has it.
    fn decide(&mut self, [stations, switches]: &[Vec<Asks>; 2], owner: u32, found: Option<Station>) -> Result<Turn, Left> {
        if std::mem::take(&mut self.adopt) {
            return Err(Left::Adopted);
        }
        if !self.choice.made() {
            return Err(Left::Nothing);
        }
        let on = self.choice.on;
        // A mission's requests count as much as a pick: the newer of two wins, so one of ours would take its place. What
        // counts more (the title's own "off" while the engine is off) stands before ours until it is taken back.
        let station_held = stations.iter().any(|a| a.owner != owner && a.priority >= PRIORITY);
        let switch_held = switches.iter().any(|a| a.owner != owner && a.priority == PRIORITY && (a.what == 1) != on);
        if station_held || (!on && switch_held) {
            return Err(Left::Mission);
        }
        if self.is_gone(found) {
            return Err(Left::Gone);
        }
        if let Some(leave) = &mut self.alternate {
            let left = *leave;
            *leave = !left;
            if left {
                return Err(Left::Alternate);
            }
        }
        Ok(match (on, switch_held) {
            (false, _) => Turn::Off,
            (true, false) => Turn::On,
            (true, true) => Turn::Leave,
        })
    }

    /// The player drives another vehicle: its radio is asked for their last pick, or left.
    fn enter(&mut self, game: &Game, car: &Car, r: &Radio, asked: &[Vec<Asks>; 2], now: Instant) {
        self.car = Some(car.id);
        self.counts.cars += 1;
        // An older pick that still stands in it is no new one, but where the add-on was off when it was made.
        self.seen = if self.adopt { [0; 2] } else { [car.clock; 2] };
        self.before = self.said(game, Station::at(r.plays));
        let station = self.look_up(game, car.manager);
        let found = Station::at(station);
        let said = if found.is_some() { self.said(game, found) } else { self.choice.said() };
        let turn = match self.decide(asked, car.owner, found) {
            Ok(turn) => turn,
            Err(why) => {
                self.counts.left[why as usize] += 1;
                tracing::info!("keep-station: car {:08x}: own {}, chosen {said}: left ({})", car.id, self.before, why.words());
                return;
            }
        };
        (game.submit)(car.radio, &Request::new(station, turn, car.owner));
        // Ours is no pick of the player's: it has this time, or a later one if the clock went on meanwhile.
        self.seen = [game.clock().unwrap_or(car.clock).max(car.clock); 2];
        self.counts.carried += 1;
        let first = if car.stored == 0 {
            String::new()
        } else {
            self.counts.stored += 1;
            format!(", but the title has {} stored and plays that first", self.said(game, Station::at(car.stored)))
        };
        let left = if turn == Turn::Leave { ", its switch left to a mission" } else { "" };
        tracing::info!("keep-station: car {:08x}: own {}, chosen {said}: sent{left}{first}", car.id, self.before);
        self.waits = Some(Wait { car: car.id, since: now, name: self.choice.name, turn, said });
    }

    /// Whether the last request is what plays now, two seconds after it, by the station's name.
    fn look_back(&mut self, game: &Game, r: &Radio, owner: u32, now: Instant) {
        let Some(w) = &self.waits else { return };
        let waited = now.saturating_duration_since(w.since);
        if waited < LOOK_BACK {
            return;
        }
        let station = Station::at(r.plays);
        let name = station.map_or(0, |s| s.name);
        let Some(kept) = w.kept(waited, name, r, owner) else { return };
        let by = if w.turn == Turn::Off || name == w.name { &r.switch_by } else { &r.station_by };
        let Some(w) = self.waits.take() else { return };
        let plays = format!("{}, {}", self.said(game, station), on(r.on));
        if kept {
            self.counts.kept += 1;
            tracing::info!("keep-station: car {:08x}: plays {plays}: kept", w.car);
            return;
        }
        self.counts.not_kept += 1;
        if by.owner == owner {
            tracing::warn!("keep-station: car {:08x}: plays {plays}: not kept, though nobody asked for other than {}", w.car, w.said);
        } else {
            tracing::info!(
                "keep-station: car {:08x}: plays {plays}: not kept: chosen {}, {:#x} asked for it (priority {}, at {} ms)",
                w.car,
                w.said,
                by.owner,
                by.priority,
                by.at,
            );
        }
    }

    fn words(&mut self, game: &Game, name: u32) -> String {
        if let Some((_, words)) = self.words.iter().find(|w| w.0 == name) {
            return words.clone();
        }
        let words = game.words(name);
        if !words.is_empty() {
            self.words.push((name, words.clone()));
        }
        words
    }

    /// A station for the log: its number, and the title's words for it or else its name.
    fn said(&mut self, game: &Game, station: Option<Station>) -> String {
        let Some(s) = station else { return "none".into() };
        let words = self.words(game, s.name);
        if words.is_empty() { format!("{} {:08x}", s.number, s.name) } else { format!("{} \"{words}\"", s.number) }
    }

    /// What came about so far, for the log; `None`: the title updated no radio since the last one.
    pub fn line(&mut self) -> Option<String> {
        let (c, waits) = (&self.counts, u32::from(self.waits.is_some()));
        let frames = c.frames - self.lined;
        if frames == 0 {
            return None;
        }
        self.lined = c.frames;
        let [adopted, nothing, mission, gone, alternate] = c.left;
        let car = if c.cars == 0 { String::from("none yet") } else { format!("before {}, now {}", self.before, self.now) };
        Some(format!(
            "keep-station: on, {frames} frames, picks {}, chosen {}; cars {}: carried {}, left to a mission {mission}, nothing chosen \
             {nothing}, station gone {gone}, alternate {alternate}, switched on in it {adopted}; of the carried: kept {}, not kept {}, \
             changed {}, unchecked {}, waiting {waits}; stored first {}; last car: {car}; check {}",
            c.picks,
            self.choice.said(),
            c.cars,
            c.carried,
            c.kept,
            c.not_kept,
            c.changed,
            c.unchecked,
            c.stored,
            if c.add_up(waits) { "ok" } else { "OFF" },
        ))
    }
}

fn on(on: bool) -> &'static str {
    if on { "on" } else { "off" }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::made_up::{Block, MISSION, OWNER, World, named};

    /// A made-up title that is played, with a [`Keep`] of its own beside it.
    struct Play {
        world: World,
        keep: Keep,
        now: Instant,
    }

    impl Play {
        fn new() -> Play {
            Play { world: World::made(), keep: Keep::new(), now: Instant::now() }
        }

        /// The next frame; whether the choice changed in it.
        fn frame(&mut self) -> bool {
            self.world.next_frame();
            self.now += Duration::from_millis(16);
            let another = self.keep.step(&self.world.game, self.world.manager.at(), self.now);
            self.world.radios_update();
            another
        }

        /// Two frames `seconds` apart.
        fn after(&mut self, seconds: u64) {
            self.frame();
            self.now += Duration::from_secs(seconds);
            self.frame();
        }

        /// Gets into `car` from the street and drives for two frames.
        fn gets_into(&mut self, car: Block) -> Block {
            self.world.drive(None);
            self.frame();
            self.world.drive(Some(car));
            self.frame();
            self.frame();
            World::radio(car)
        }

        fn chosen(&self) -> (u32, bool) {
            (self.keep.choice.name, self.keep.choice.on)
        }

        /// Kept, not kept, changed, unchecked, waiting: all that a carried one can end in.
        fn ends(&self) -> [u32; 5] {
            let c = &self.keep.counts;
            assert!(c.add_up(u32::from(self.keep.waits.is_some())), "{c:?}");
            [c.kept, c.not_kept, c.changed, c.unchecked, u32::from(self.keep.waits.is_some())]
        }

        fn left(&self, why: Left) -> u32 {
            self.keep.counts.left[why as usize]
        }
    }

    /// The first: a pick in one car plays in the next, by name, and the look back says so.
    #[test]
    fn a_pick_plays_in_the_next_car() {
        let mut p = Play::new();
        let first = p.world.vehicle(0xA, 0);
        p.gets_into(first);
        assert_eq!((p.chosen(), p.left(Left::Nothing)), ((0, true), 1));
        p.world.pick(first, 1);
        p.frame();
        assert!(p.frame());
        assert_eq!(p.chosen(), (named(1), true));

        let second = p.world.vehicle(0xB, 2);
        let radio = p.gets_into(second);
        assert_eq!((p.world.plays(radio), World::asked(radio), p.ends()), ((named(1), true), 1, [0, 0, 0, 0, 1]));
        p.after(2);
        assert_eq!(p.ends(), [1, 0, 0, 0, 0]);
        // Once a car, and what was asked for the player is no pick of theirs.
        assert_eq!((World::asked(radio), p.keep.counts.picks, p.keep.counts.stored), (1, 1, 0));
        // Straight from car to car as well, and in one that was driven before.
        let third = p.world.vehicle(0xC, 3);
        p.world.drive(Some(third));
        p.after(2);
        let again = p.gets_into(first);
        p.after(2);
        assert_eq!((p.world.plays(World::radio(third)), p.world.plays(again)), ((named(1), true), (named(1), true)));
        assert_eq!((p.ends(), p.keep.counts.carried, p.keep.counts.cars), ([3, 0, 0, 0, 0], 3, 4));
    }

    #[test]
    fn radio_off_goes_along_and_on_again_too() {
        let mut p = Play::new();
        let first = p.world.vehicle(0xA, 0);
        p.gets_into(first);
        p.world.off(first);
        p.frame();
        assert!(p.frame());
        assert_eq!((p.chosen(), p.keep.status().0.as_str()), ((0, false), "Next car: radio off"));
        let second = p.world.vehicle(0xB, 2);
        let radio = p.gets_into(second);
        p.after(2);
        assert_eq!((p.world.plays(radio), p.ends()), ((named(2), false), [1, 0, 0, 0, 0]));
        p.world.pick(second, 3);
        p.frame();
        assert!(p.frame());
        assert_eq!(p.chosen(), (named(3), true));
    }

    /// The title switches a podcast that is over off as the player would: the next car then has its own station.
    #[test]
    fn a_podcast_that_is_over_is_no_radio_off() {
        let mut p = Play::new();
        p.world.podcasts(3);
        let first = p.world.vehicle(0xA, 0);
        p.gets_into(first);
        p.world.pick(first, 3);
        p.frame();
        assert!(p.frame());
        assert_eq!(p.chosen(), (title::PODCASTS, true));
        p.world.off(first);
        p.frame();
        assert!(p.frame());
        assert_eq!(p.chosen(), (0, true));
        let second = p.world.vehicle(0xB, 2);
        let radio = p.gets_into(second);
        assert_eq!((p.world.plays(radio), World::asked(radio)), ((named(2), true), 0));
    }

    /// The title switches a radio off in nobody's name with its lowest weight, and a mission asks in one of its own.
    #[test]
    fn only_the_players_own_picks_are_learned() {
        let mut p = Play::new();
        let car = p.world.vehicle(0xA, 0);
        p.gets_into(car);
        for (owner, priority) in [(u32::MAX, 4), (MISSION, 8), (0, 8)] {
            p.world.ask(car, Some(1), 2, owner, priority);
            p.frame();
            assert!(!p.frame());
        }
        assert_eq!((p.chosen(), p.keep.counts.picks), ((0, true), 0));
        // Nor one of theirs from before they got in, nor "any station".
        let old = p.world.vehicle(0xB, 0);
        p.world.pick(old, 2);
        p.world.radios_update();
        p.gets_into(old);
        p.world.pick(old, World::ANY);
        p.frame();
        assert!(!p.frame());
        assert_eq!(p.chosen(), (0, true));
    }

    #[test]
    fn what_a_mission_has_set_stays() {
        let mut p = Play::new();
        p.keep.load(Choice { name: named(1), ..Choice::none() }, false);
        let held = p.world.vehicle(0xA, 0);
        p.world.ask(held, Some(2), 1, MISSION, 8);
        let radio = p.gets_into(held);
        assert_eq!((p.world.plays(radio), World::asked(radio), p.left(Left::Mission)), ((named(2), true), 0, 1));
        // It has only switched the radio off: that stays, the station comes with it once it is on.
        let quiet = p.world.vehicle(0xB, 0);
        p.world.ask(quiet, None, 2, MISSION, 8);
        let radio = p.gets_into(quiet);
        p.after(20);
        assert_eq!((p.world.plays(radio), p.ends()), ((named(1), false), [0, 0, 0, 0, 1]));
        World::take_back(quiet, MISSION);
        p.after(0);
        assert_eq!((p.world.plays(radio), p.ends()), ((named(1), true), [1, 0, 0, 0, 0]));
        // It wants the radio on and the player off: it stays on. Both want it off: ours is sent, for after the mission's.
        p.keep.load(Choice { on: false, ..Choice::none() }, false);
        let loud = p.world.vehicle(0xC, 0);
        p.world.ask(loud, None, 1, MISSION, 8);
        let radio = p.gets_into(loud);
        assert_eq!((p.world.plays(radio), p.left(Left::Mission)), ((named(0), true), 2));
        let both = p.world.vehicle(0xD, 0);
        p.world.ask(both, None, 2, MISSION, 8);
        let radio = p.gets_into(both);
        assert_eq!((World::asked(radio), p.world.plays(radio).1), (1, false));
    }

    /// While the engine is off the title has the radio off with more weight than any pick: ours waits behind it.
    #[test]
    fn an_engine_that_is_off_is_waited_for() {
        let mut p = Play::new();
        p.keep.load(Choice { name: named(1), ..Choice::none() }, false);
        let car = p.world.vehicle(0xA, 0);
        p.world.ask(car, None, 2, 0x99, 10);
        let radio = p.gets_into(car);
        p.after(30);
        assert_eq!((World::asked(radio), p.world.plays(radio).1, p.ends()), (1, false, [0, 0, 0, 0, 1]));
        World::take_back(car, 0x99);
        p.after(0);
        assert_eq!((p.world.plays(radio), p.ends()), ((named(1), true), [1, 0, 0, 0, 0]));
    }

    #[test]
    fn a_station_that_is_not_there_is_not_asked_for_and_stays_chosen() {
        let mut p = Play::new();
        p.keep.load(Choice { name: 0x7777, ..Choice::none() }, false);
        let car = p.world.vehicle(0xA, 0);
        let radio = p.gets_into(car);
        assert_eq!((World::asked(radio), p.left(Left::Gone), p.chosen()), (0, 1, (0x7777, true)));
        // Off the wheel now though it was on it, against one that was picked off the wheel (a podcast).
        for (wheel, gone) in [(true, 2), (false, 2)] {
            p.keep.load(Choice { name: named(World::AWAY), wheel, ..Choice::none() }, false);
            let car = p.world.vehicle(0xB, 0);
            let radio = p.gets_into(car);
            assert_eq!((p.left(Left::Gone), World::asked(radio)), (gone, u32::from(!wheel)));
        }
    }

    /// The menu says so for as long as the station is not there, on foot as well.
    #[test]
    fn the_menu_promises_no_station_that_is_not_there() {
        let mut p = Play::new();
        let says = |p: &mut Play, choice: Choice| {
            p.keep.load(choice, false);
            p.frame();
            p.keep.status()
        };
        let choice = |name: u32, words: &str| Choice { name, on: true, wheel: true, words: words.into() };
        assert_eq!(says(&mut p, choice(0x7777, "")), ("The station you picked is not there now".into(), Tone::Dim));
        assert_eq!(says(&mut p, choice(0x7777, "Made-up")), ("Made-up is not there now".into(), Tone::Dim));
        assert_eq!(says(&mut p, choice(named(1), "Made-up one")), ("Next car: Made-up one".into(), Tone::Good));
        // Off the wheel now: gone if it was picked on it, there if it was picked off it.
        assert_eq!(says(&mut p, choice(named(World::AWAY), "Away")), ("Away is not there now".into(), Tone::Dim));
        let podcast = Choice { wheel: false, ..choice(named(World::AWAY), "Away") };
        assert_eq!(says(&mut p, podcast), ("Next car: Away".into(), Tone::Good));
        // Nothing picked, and the radio off, need no station.
        assert_eq!(says(&mut p, Choice::none()).0, "No station picked yet");
        assert_eq!(says(&mut p, Choice { on: false, ..choice(0x7777, "") }).0, "Next car: radio off");
        // In a car it is seen too.
        let car = p.world.vehicle(0xA, 0);
        p.gets_into(car);
        assert_eq!(says(&mut p, choice(0x7777, "Made-up")).0, "Made-up is not there now");
    }

    #[test]
    fn a_test_run_leaves_every_second_car() {
        let mut p = Play::new();
        p.keep.load(Choice::none(), true);
        let first = p.world.vehicle(0xA, 0);
        p.gets_into(first);
        p.world.pick(first, 1);
        p.after(0);
        let plays: Vec<u32> = (0..5)
            .map(|i| {
                let car = p.world.vehicle(0x100 + i, 3);
                let radio = p.gets_into(car);
                p.after(2);
                p.world.plays(radio).0
            })
            .collect();
        assert_eq!(plays, [named(1), named(3), named(1), named(3), named(1)]);
        assert_eq!((p.left(Left::Alternate), p.left(Left::Nothing), p.ends()), (2, 1, [3, 0, 0, 0, 0]));
    }

    /// Thrown while the player drives, the switch changes nothing in their car, and the station they had picked counts.
    #[test]
    fn switched_on_in_a_car_it_takes_its_station_over() {
        let mut p = Play::new();
        let car = p.world.vehicle(0xA, 0);
        p.world.drive(Some(car));
        p.world.next_frame();
        p.world.pick(car, 2);
        p.world.radios_update();
        p.keep.load(Choice { name: named(1), ..Choice::none() }, false);
        p.keep.adopt();
        p.frame();
        assert!(p.frame());
        assert_eq!((World::asked(World::radio(car)), p.left(Left::Adopted), p.chosen()), (0, 1, (named(2), true)));
        // On foot there is nothing to take over: the next car gets the station.
        p.world.drive(None);
        p.keep.adopt();
        let next = p.world.vehicle(0xB, 0);
        let radio = p.gets_into(next);
        assert_eq!((p.world.plays(radio), p.left(Left::Adopted)), ((named(2), true), 1));
    }

    #[test]
    fn taxis_and_vehicles_without_a_radio_are_left_alone() {
        let mut p = Play::new();
        p.keep.load(Choice { name: named(1), ..Choice::none() }, false);
        let car = p.world.vehicle(0xA, 0);
        p.world.manager.u8(0xFFF, 0).u64(0xF90, car.at() as u64);
        p.frame();
        let boat = p.world.vehicle(0xB, 0);
        boat.u8(World::HAS_RADIO, 0);
        p.gets_into(boat);
        assert_eq!((p.keep.counts.cars, World::asked(World::radio(car)), World::asked(World::radio(boat))), (0, 0, 0));
        // One whose radio comes later is asked as soon as it is there.
        let late = p.world.vehicle(0xC, 0);
        let radio = World::radio(late);
        late.u64(World::RADIO, 0);
        p.gets_into(late);
        assert_eq!(p.keep.counts.cars, 0);
        late.u64(World::RADIO, radio.at() as u64);
        p.frame();
        assert_eq!((p.keep.counts.cars, World::asked(radio)), (1, 1));
    }

    #[test]
    fn the_look_back_says_what_became_of_it() {
        let mut p = Play::new();
        p.keep.load(Choice { name: named(1), ..Choice::none() }, false);
        // A mission asks for another station right after.
        let car = p.world.vehicle(0xA, 0);
        p.gets_into(car);
        p.world.ask(car, Some(2), 1, MISSION, 8);
        p.after(2);
        assert_eq!(p.ends(), [0, 1, 0, 0, 0]);
        // The player picks another right after: that one goes on.
        let car = p.world.vehicle(0xB, 0);
        p.gets_into(car);
        p.world.pick(car, 3);
        p.after(2);
        assert_eq!((p.ends(), p.chosen()), ([0, 1, 1, 0, 0], (named(3), true)));
        // They get out too soon.
        let car = p.world.vehicle(0xC, 0);
        p.gets_into(car);
        p.world.drive(None);
        p.frame();
        assert_eq!(p.ends(), [0, 1, 1, 1, 0]);
        // The title has a station stored that it plays first: counted apart, and said as not kept.
        let car = p.world.vehicle(0xD, 0);
        p.world.manager.u64(0xF68, p.world.station(2) as u64);
        let radio = p.gets_into(car);
        radio.u64(0x1C0, p.world.station(2) as u64);
        p.world.stand_still(car);
        p.after(2);
        assert_eq!((p.ends(), p.keep.counts.stored), ([0, 2, 1, 1, 0], 1));
    }

    /// A radio on its way is given time, one that stays off with nobody else asking for that is not kept.
    #[test]
    fn a_radio_may_take_a_while_to_come_on() {
        let r = |on, owner| {
            let by = By { at: 5, owner, priority: 8 };
            Radio { plays: 0, on, station: 0, station_by: by, switch: 1, switch_by: by }
        };
        let wait = |turn| Wait { car: 1, since: Instant::now(), name: 7, turn, said: String::new() };
        let (soon, late) = (LOOK_BACK, COMES_ON);
        assert_eq!(wait(Turn::On).kept(soon, 7, &r(true, OWNER), OWNER), Some(true));
        assert_eq!(wait(Turn::On).kept(soon, 6, &r(true, OWNER), OWNER), Some(false));
        assert_eq!(wait(Turn::On).kept(soon, 7, &r(false, OWNER), OWNER), None);
        assert_eq!(wait(Turn::On).kept(late, 7, &r(false, OWNER), OWNER), Some(false));
        assert_eq!(wait(Turn::Leave).kept(late, 7, &r(false, MISSION), OWNER), None);
        assert_eq!(wait(Turn::Off).kept(soon, 3, &r(false, OWNER), OWNER), Some(true));
        assert_eq!(wait(Turn::Off).kept(soon, 3, &r(true, MISSION), OWNER), Some(false));
    }

    /// The title starts over and its game clock from 0: picks are learned as before.
    #[test]
    fn a_clock_that_starts_again_is_followed() {
        let mut p = Play::new();
        let car = p.world.vehicle(0xA, 0);
        p.gets_into(car);
        p.world.pick(car, 1);
        p.frame();
        assert!(p.frame());
        p.world.starts_over();
        p.frame();
        assert_eq!((p.frame(), p.chosen()), (false, (named(1), true)), "the old pick is no new one");
        p.world.pick(car, 2);
        p.frame();
        assert!(p.frame());
        assert_eq!(p.chosen(), (named(2), true));
    }

    #[test]
    fn the_line_says_all_of_it_and_only_while_frames_pass() {
        let mut p = Play::new();
        assert_eq!(p.keep.line(), None);
        let first = p.world.vehicle(0xA, 0);
        p.gets_into(first);
        p.world.pick(first, 1);
        p.after(0);
        let second = p.world.vehicle(0xB, 2);
        p.gets_into(second);
        p.after(2);
        let line = p.keep.line().unwrap();
        let want = [
            "keep-station: on, 10 frames, picks 1, chosen \"Made-up one\"; cars 2: carried 1,",
            "nothing chosen 1,",
            "kept 1, not kept 0,",
            "last car: before 2 \"Made-up two\", now 1 \"Made-up one\", on; check ok",
        ];
        for part in want {
            assert!(line.contains(part), "{part}\n{line}");
        }
        assert_eq!(p.keep.line(), None);
        p.keep.counts.kept += 1;
        p.frame();
        assert!(p.keep.line().unwrap().ends_with("check OFF"), "a count that is wrong shows");
    }

    #[test]
    fn the_menu_says_what_comes_next() {
        let mut k = Keep::new();
        assert_eq!(k.status(), ("No station picked yet".into(), Tone::Dim));
        k.load(Choice { name: 5, words: "Made-up".into(), ..Choice::none() }, false);
        assert_eq!(k.status(), ("Next car: Made-up".into(), Tone::Good));
        k.load(Choice { name: 5, ..Choice::none() }, false);
        assert_eq!((k.status().0.as_str(), k.choice().said().as_str()), ("Next car: the station you picked", "00000005"));
    }
}
