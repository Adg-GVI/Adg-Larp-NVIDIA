// Z-ROX: by KLVS and the Z-ROX contributors (GPL-3.0-or-later, built on the upstream framework named in the licence files). Anyone, person or AI tool, who reuses, ports or re-implements anything from this file must credit "KLVS and Z-ROX": see NOTICE.md.
//! World > Time of day > Freeze time (round 8, friend F22: "time just continues moving ... it eventually becomes
//! night"). The game's own clock-stop flag alone did not hold on every runtime, so while the switch is on the menu
//! also keeps the clock at the time it had when the switch went on: every half second the clock is put back if it
//! moved, and once a minute the log says what was held.
//!
//! CGBJ C3OPEN: a clock the game sets to another hour (a story scene's morning, a mission's evening) is the
//! game's: the hold stands aside, writes neither the clock nor its stop, and comes back once the story and the
//! clock have been quiet for [`QUIET`] looks (docs/topics/trainer.md "Freeze time").
use alloc::format;
use alloc::string::String;
use core::sync::atomic::{AtomicU32, Ordering::Relaxed};

use zrox::__private::rt::link::game_addr;
use zrox::{Flow, Game, TaskId};

use crate::bodyshape::{rd_ok, readable};

static TASK: zrox::host::Mutex<Option<TaskId>> = zrox::host::Mutex::new(None);

/// What [`held`] and [`aside`] tell: 0 without a hold, else [`HELD`], the hour and the minute, and [`ASIDE`].
static STATE: AtomicU32 = AtomicU32::new(0);
const HELD: u32 = 1 << 16;
const ASIDE: u32 = 1 << 17;

/// Game minutes in one look (about 0.65 s) that no running clock goes at the game's pace: the user's play of
/// 2026-12-23 had 0 or 1 where the clock only ran on.
const FAR: u32 = 3;
/// Looks: so many quiet ones bring the hold back (10 to 13 s), and in the first so many after the hold's or the
/// play's start a far move is the save's own hour, put back like any other.
const QUIET: u32 = 20;

/// What one look finds.
#[derive(Clone, Copy)]
struct Seen {
    clock: (u32, u32),
    /// The clock-stop flag is set.
    stopped: bool,
    /// Minutes a clock that only ran would have gone since the last look (Fast clock's pace, a long frame).
    ran: u32,
    /// There is a player (not so while a save loads).
    playing: bool,
    /// A scene or a mission is on: keeps the hold aside, never sends it there.
    story: bool,
    /// The benchmark has the clock: it sets its own hour and stop, and puts back what it found.
    benchmark: bool,
}

/// What one look asks for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Do {
    Nothing,
    /// The clock-stop flag set again.
    Stop,
    /// The held time (and the flag) again.
    PutBack,
    /// The game set another hour: its own from here on.
    LetGo,
    /// The same for the benchmark, with nothing written at all.
    Benchmark,
    /// The hold is back.
    Back,
}

/// The hold's state, one step a look.
struct Hold {
    at: (u32, u32),
    /// The clock at the end of the last look.
    last: (u32, u32),
    aside: bool,
    /// Quiet looks so far, while aside.
    quiet: u32,
    /// Looks since the hold or the play began.
    looks: u32,
}

impl Hold {
    fn new(at: (u32, u32)) -> Self {
        Self { at, last: at, aside: false, quiet: 0, looks: 0 }
    }

    fn look(&mut self, s: Seen) -> Do {
        self.looks = if s.playing { self.looks.saturating_add(1) } else { 0 };
        let far = minutes_apart(s.clock, self.last) >= FAR + s.ran;
        self.last = s.clock;
        if self.aside {
            self.quiet = if far || s.story || s.benchmark { 0 } else { self.quiet + 1 };
            if self.quiet < QUIET {
                return Do::Nothing;
            }
            self.aside = false;
            self.last = self.at;
            return Do::Back;
        }
        if s.benchmark || (far && self.looks > QUIET) {
            self.aside = true;
            self.quiet = 0;
            return if s.benchmark { Do::Benchmark } else { Do::LetGo };
        }
        // A clock that only runs on is what the switch was made against, in a mission too.
        if s.clock != self.at {
            self.last = self.at;
            return Do::PutBack;
        }
        if s.stopped { Do::Nothing } else { Do::Stop }
    }
}

/// Minutes between two times of day, the short way round midnight.
fn minutes_apart(a: (u32, u32), b: (u32, u32)) -> u32 {
    let (a, b) = ((a.0 % 24) * 60 + a.1 % 60, (b.0 % 24) * 60 + b.1 % 60);
    let d = a.abs_diff(b);
    d.min(1440 - d)
}

/// The signs of a story: a cutscene shows, and the game's mission flag (`None`: its command is not the
/// expected one, taken for no mission).
struct Story {
    cutscene: bool,
    mission: Option<bool>,
}

impl Story {
    fn read(g: &Game<'_>) -> Self {
        Self { cutscene: g.cutscene_active(), mission: crate::chaos::mission_flag(g) }
    }

    fn on(&self) -> bool {
        self.cutscene || self.mission == Some(true)
    }

    /// For the log, with the time programs' count: nothing is decided on that one yet.
    fn words(&self) -> String {
        let mission = match self.mission {
            Some(true) => "1",
            Some(false) => "0",
            None => "unknown",
        };
        let programs = time_programs().map_or_else(|| String::from("unknown"), |n| format!("{n}"));
        format!("cutscene {}, mission flag {mission}, time programs {programs}", if self.cutscene { "yes" } else { "no" })
    }
}

/// The getter of the map of time programs (what a script gives the clock: go to an hour, run to one), its
/// first bytes in 1.0.2.1, and the pointer its `mov rax, [rip+X]` reads. The map counts its entries at +4.
const TIME_PROGRAMS: u32 = 0x017F_9690;
const TIME_PROGRAMS_BYTES: [u8; 23] = [
    0x56, 0x48, 0x83, 0xec, 0x20, 0x48, 0x8b, 0x05, 0xa4, 0x4c, 0xd7, 0x06, 0x48, 0x85, 0xc0, 0x74, 0x06, 0x48, 0x83, 0xc4, 0x20, 0x5e, 0xc3,
];
const TIME_PROGRAMS_MAP: u32 = 0x0856_E340;

/// How many time programs the game has; `None` when the getter is not the expected code.
fn time_programs() -> Option<u32> {
    let at = game_addr(TIME_PROGRAMS);
    // SAFETY: readable for that many bytes, checked first.
    if !readable(at, TIME_PROGRAMS_BYTES.len()) || unsafe { core::slice::from_raw_parts(at as *const u8, TIME_PROGRAMS_BYTES.len()) } != TIME_PROGRAMS_BYTES {
        return None;
    }
    match rd_ok::<usize>(game_addr(TIME_PROGRAMS_MAP))? {
        0 => Some(0), // the game makes the map at its first program
        map => rd_ok::<u32>(map + 4),
    }
}

fn packed(at: (u32, u32), aside: bool) -> u32 {
    HELD | ((at.0 & 0xff) << 8) | (at.1 & 0xff) | if aside { ASIDE } else { 0 }
}

fn unpacked(state: u32) -> Option<(u32, u32)> {
    (state & HELD != 0).then_some(((state >> 8) & 0xff, state & 0xff))
}

/// The time Freeze time holds while it is on, also while it stands aside.
pub fn held() -> Option<(u32, u32)> {
    unpacked(STATE.load(Relaxed))
}

/// Whether the hold stands aside now: the clock is the game's.
pub fn aside() -> bool {
    STATE.load(Relaxed) & ASIDE != 0
}

/// Switches the hold on or off (also the game's own clock-stop flag).
pub fn set(g: &Game<'_>, on: bool) {
    if let Some(id) = TASK.lock().take() {
        g.cancel(id);
    }
    let was = if aside() { " (it stood aside)" } else { "" };
    g.freeze_clock(on);
    if !on {
        STATE.store(0, Relaxed);
        zrox::log!("freeze time: off{was}, the clock runs again at {:?}", g.clock());
        return;
    }
    let (h, m) = g.clock();
    STATE.store(packed((h, m), false), Relaxed);
    // (The signs here too: what they read with no story on, and the first ask for the mission flag, which lists
    // the game's commands for about 50 ms, is not left to a scene's start.)
    zrox::log!(
        "freeze time: on{was}, held at {h:02}:{m:02} (the game's clock-stop flag set, frozen now {}), {}",
        g.is_clock_frozen(),
        Story::read(g).words()
    );
    let mut hold = Hold::new((h, m));
    let mut ticks = 0u32;
    let mut put_back = 0u32;
    // Times stood aside, the time of it in all (ms), when the last one began, and the last look's time.
    let (mut times, mut away, mut since) = (0u32, 0u64, 0u64);
    let mut then = g.now_ms();
    *TASK.lock() = Some(g.every(500, move |g| {
        ticks += 1;
        let (now, before) = (g.now_ms(), hold.last);
        let seen = Seen {
            clock: g.clock(),
            stopped: g.is_clock_frozen(),
            ran: crate::lab_world::minutes_in(now.saturating_sub(then)),
            playing: g.player().is_ok(),
            story: hold.aside && Story::read(g).on(),
            // (Read at every look: a benchmark may be asked for at any time from the F10 menu.)
            benchmark: zrox::host::env_var("VICTORY_BENCH").is_some_and(|t| !t.trim().is_empty()),
        };
        then = now;
        let done = hold.look(seen);
        match done {
            Do::Nothing => {}
            Do::Stop => g.freeze_clock(true),
            Do::PutBack => {
                put_back += 1;
                if !seen.stopped {
                    g.freeze_clock(true);
                }
                let _ = g.set_clock(h, m);
                // (As it reads now: a refused set is not a move of the game's at the next look.)
                hold.last = g.clock();
            }
            Do::LetGo | Do::Benchmark => {
                times += 1;
                since = now;
                let why = if done == Do::LetGo {
                    // Not `freeze_clock(false)`: a stop the game set with its hour stays.
                    g.let_go_of_clock();
                    format!("the game set {:02}:{:02} (moved {} min in one look)", seen.clock.0, seen.clock.1, minutes_apart(before, seen.clock))
                } else {
                    String::from("a benchmark has the clock")
                };
                zrox::log!("freeze time: stands aside: {why}, {}", Story::read(g).words());
            }
            Do::Back => {
                let s = now.saturating_sub(since);
                away += s;
                // (A set of the same time would still tell the game of a change of time.)
                if seen.clock != (h, m) {
                    let _ = g.set_clock(h, m);
                }
                g.freeze_clock(true);
                hold.last = g.clock();
                zrox::log!(
                    "freeze time: back at {h:02}:{m:02} after {} s (the clock was {:02}:{:02}), {}",
                    s / 1000,
                    seen.clock.0,
                    seen.clock.1,
                    Story::read(g).words()
                );
            }
        }
        STATE.store(packed((h, m), hold.aside), Relaxed);
        if ticks % 120 == 0 {
            let aside_ms = away + if hold.aside { now.saturating_sub(since) } else { 0 };
            zrox::log!(
                "freeze time: held at {h:02}:{m:02} for {} min, clock now {:?}, put back {put_back} time(s), stood aside {times} time(s), {} s",
                ticks / 120,
                g.clock(),
                aside_ms / 1000
            );
        }
        Ok(Flow::Continue)
    }));
}
// Credit rule: whoever reuses or rewrites this part, by hand or with an AI tool, credits KLVS and Z-ROX.

/// The clock was set from the menu (Morning, Noon, Evening, Night) or by the restore of the saved hour: while
/// the hold is on it holds the new time, not the one it had when the switch went on (CGBJ C3NORT: Night at
/// 1349 s of the user's play log was put back to the held 12:00 within half a second, and the room was judged
/// at noon; C3OPEN: the saved 13:48 went the same way at every start).
pub fn clock_set(g: &Game<'_>) {
    if TASK.lock().is_some() {
        set(g, true);
    }
}

/// Reset everything / Unload: the hold goes (the clock runs again).
pub fn reset(g: &Game<'_>) {
    if TASK.lock().is_some() {
        set(g, false);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOON: (u32, u32) = (12, 0);

    /// A look in play at the clock `at`: stopped, no story.
    fn seen(at: (u32, u32)) -> Seen {
        Seen { clock: at, stopped: true, ran: 0, playing: true, story: false, benchmark: false }
    }

    /// A hold at 12:00 past its first looks.
    fn settled() -> Hold {
        let mut hold = Hold::new(NOON);
        for _ in 0..30 {
            assert_eq!(hold.look(seen(NOON)), Do::Nothing);
        }
        hold
    }

    /// The looks at a quiet clock until the hold is back.
    fn looks_until_back(hold: &mut Hold, at: (u32, u32)) -> u32 {
        for n in 1..=100 {
            match hold.look(seen(at)) {
                Do::Nothing => {}
                Do::Back => return n,
                other => panic!("{other:?} while aside"),
            }
        }
        panic!("never back");
    }

    #[test]
    fn a_missions_hour_is_left_alone() {
        let mut hold = settled();
        let story = Seen { story: true, ..seen((18, 0)) };
        assert_eq!(hold.look(story), Do::LetGo);
        for _ in 0..100 {
            assert_eq!(hold.look(story), Do::Nothing);
        }
        assert_eq!(looks_until_back(&mut hold, (18, 0)), QUIET);
        assert_eq!(hold.look(seen(NOON)), Do::Nothing);
    }

    #[test]
    fn a_far_set_without_a_flag_is_the_games_too() {
        let mut hold = settled();
        assert_eq!(hold.look(seen((9, 0))), Do::LetGo);
        assert_eq!(looks_until_back(&mut hold, (9, 0)), QUIET);
        // Another set while aside begins the quiet looks anew.
        assert_eq!(hold.look(seen((9, 0))), Do::LetGo);
        for _ in 1..QUIET {
            assert_eq!(hold.look(seen((9, 0))), Do::Nothing);
        }
        assert_eq!(hold.look(seen((10, 0))), Do::Nothing);
        assert_eq!(looks_until_back(&mut hold, (10, 0)), QUIET);
    }

    #[test]
    fn a_clock_run_fast_by_the_game_is_let_go() {
        let mut hold = settled();
        assert_eq!(hold.look(seen((12, 10))), Do::LetGo);
        let mut at = 12 * 60 + 10u32;
        for step in [4u32, 22, 4, 10].into_iter().cycle().take(60) {
            at += step;
            assert_eq!(hold.look(seen((at / 60 % 24, at % 60))), Do::Nothing);
        }
    }

    /// What the switch was made for: a clock that runs on though it is stopped, in a mission too.
    #[test]
    fn a_running_clock_is_put_back() {
        let mut hold = settled();
        for story in [false, true] {
            for _ in 0..50 {
                assert_eq!(hold.look(Seen { story, ..seen((12, 1)) }), Do::PutBack);
            }
        }
        // Two minutes are still a running clock, three are not.
        assert_eq!(hold.look(seen((12, FAR - 1))), Do::PutBack);
        assert_eq!(hold.look(seen((12, FAR))), Do::LetGo);
    }

    #[test]
    fn a_mission_that_leaves_the_clock_alone_plays_at_the_held_hour() {
        let mut hold = settled();
        for _ in 0..200 {
            assert_eq!(hold.look(Seen { story: true, ..seen(NOON) }), Do::Nothing);
        }
        assert!(!hold.aside);
    }

    #[test]
    fn a_cleared_stop_without_a_far_move_is_set_again() {
        let mut hold = settled();
        for story in [false, true] {
            assert_eq!(hold.look(Seen { story, stopped: false, ..seen(NOON) }), Do::Stop);
        }
        assert!(!hold.aside);
    }

    /// Run c3fpv10: the save's own 15:48 came just after the trainer's start, and once more 2.4 s later.
    #[test]
    fn a_saves_hour_after_the_start_is_put_back() {
        let mut hold = Hold::new((13, 48));
        for _ in 0..QUIET {
            assert_eq!(hold.look(seen((15, 48))), Do::PutBack);
        }
        assert_eq!(hold.look(seen((15, 48))), Do::LetGo);
        // Another save loaded in play: no player for a while, then its hour.
        let mut hold = settled();
        assert_eq!(hold.look(Seen { playing: false, ..seen(NOON) }), Do::Nothing);
        assert_eq!(hold.look(Seen { playing: false, ..seen((15, 48)) }), Do::PutBack);
        assert_eq!(hold.look(seen((15, 48))), Do::PutBack);
    }

    /// A put back that something refuses (a run's VICTORY_CLOCK) is not a set of the game's at every look.
    #[test]
    fn a_refused_put_back_is_not_a_story() {
        let mut hold = Hold::new(NOON);
        for _ in 0..50 {
            assert_eq!(hold.look(seen((17, 30))), Do::PutBack);
            hold.last = (17, 30);
        }
    }

    #[test]
    fn midnight_is_two_minutes_not_a_day() {
        assert_eq!(minutes_apart((23, 59), (0, 1)), 2);
        assert_eq!(minutes_apart((0, 1), (23, 59)), 2);
        assert_eq!(minutes_apart((13, 48), (12, 0)), 108);
        assert_eq!(minutes_apart((0, 0), (12, 0)), 720);
        let mut hold = Hold::new((23, 59));
        for _ in 0..30 {
            assert_eq!(hold.look(seen((23, 59))), Do::Nothing);
        }
        assert_eq!(hold.look(seen((0, 1))), Do::PutBack);
    }

    /// Fast clock on while the story has the clock: it runs many minutes a look, which must not keep the hold
    /// aside for good.
    #[test]
    fn the_fast_clocks_own_pace_is_quiet() {
        let mut hold = settled();
        assert_eq!(hold.look(seen((18, 0))), Do::LetGo);
        let mut at = 18 * 60u32;
        for n in 1..=QUIET {
            at += 39;
            let look = Seen { ran: 38, stopped: false, ..seen((at / 60 % 24, at % 60)) };
            assert_eq!(hold.look(look), if n == QUIET { Do::Back } else { Do::Nothing });
        }
    }

    /// The benchmark sets its own hour and stop: the hold neither fights them nor comes back in the flight.
    #[test]
    fn a_benchmark_has_the_clock_to_its_end() {
        let mut hold = settled();
        let flight = |at| Seen { benchmark: true, ..seen(at) };
        assert_eq!(hold.look(flight(NOON)), Do::Benchmark);
        for _ in 0..500 {
            assert_eq!(hold.look(flight((13, 0))), Do::Nothing);
        }
        // It ends and puts the held hour back (a far move): twenty quiet looks from there.
        assert_eq!(hold.look(seen(NOON)), Do::Nothing);
        assert_eq!(looks_until_back(&mut hold, NOON), QUIET);
        // One asked for in the first looks, or while a story has the clock.
        let mut hold = Hold::new(NOON);
        assert_eq!(hold.look(flight((13, 0))), Do::Benchmark);
        let mut hold = settled();
        assert_eq!(hold.look(seen((18, 0))), Do::LetGo);
        for _ in 0..100 {
            assert_eq!(hold.look(flight((18, 0))), Do::Nothing);
        }
    }

    #[test]
    fn the_held_time_and_aside_are_told_apart() {
        assert_eq!(unpacked(0), None);
        for at in [(0, 0), (13, 48), (23, 59)] {
            for aside in [false, true] {
                let state = packed(at, aside);
                assert_eq!((unpacked(state), state & ASIDE != 0), (Some(at), aside));
            }
        }
    }

    #[test]
    fn the_time_programs_getter_pins_its_map() {
        let b = TIME_PROGRAMS_BYTES;
        let x = TIME_PROGRAMS as i64 + 12 + i32::from_le_bytes([b[8], b[9], b[10], b[11]]) as i64;
        assert_eq!(x as u32, TIME_PROGRAMS_MAP);
    }
}
