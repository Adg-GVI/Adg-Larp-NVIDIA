//! C3HUNT: why heap passes ([`super::State::heap_pass`]) looked at every slot of the heap, and how
//! much was told between two looks, for the line `c3dropit pass:` (`crate::passahead`;
//! docs/topics/dropit-ports.md "Passes over every slot"). Dev builds alone.
//!
//! And who holds the passes' lock while another waits for it ([`Hold`]): what the holder did in that time, of which the
//! host copies it made.

use std::fmt::Write;
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// Who takes the passes' lock.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Who {
    /// The thread of the pass made ahead: the pass, and the slots written since.
    Pass,
    CatchUp,
    /// A submission: the slots written since, and what was found of them all.
    Submission,
    Take,
    /// The frame's pass, made by the submission as the thread had not begun it in time (`passahead::sending`).
    Made,
    /// A pass inside a list, by the thread that translates it: none was made ahead.
    Inside,
}

impl Who {
    /// The calling thread's look: a whole pass, of this number (one of `passahead::NUMBERS` if meant to be made ahead), or (`None`) the
    /// slots written since.
    pub(super) fn looks(pass: Option<u64>) -> Who {
        match (std::thread::current().name() == Some(crate::passahead::THREAD), pass) {
            (true, Some(_)) => Who::Pass,
            (true, None) => Who::CatchUp,
            (false, Some(number)) if number >= crate::passahead::NUMBERS => Who::Made,
            (false, Some(_)) => Who::Inside,
            (false, None) => Who::Submission,
        }
    }

    fn name(self) -> &'static str {
        match self {
            Who::Pass => "pass",
            Who::CatchUp => "catch-up",
            Who::Submission => "submission",
            Who::Take => "submission_takes",
            Who::Made => "submission_makes",
            Who::Inside => "pass_in_a_list",
        }
    }
}

/// The time one held the lock.
#[derive(Clone, Copy)]
struct Held {
    who: Who,
    from: Instant,
    to: Instant,
    slots: usize,
    /// Host slots made.
    made: u64,
    /// `crate::copyline::here`, of that time.
    copies: [u64; 4],
}

impl Held {
    fn words(&self) -> String {
        let [copies, ns, own, own_ns] = self.copies;
        let ms = |ns: u64| ns as f64 / 1e6;
        format!(
            "{}({:.1}ms,{}slots,{}made,{copies}copies:{:.1}ms,{own}committed:{:.1}ms)",
            self.who.name(),
            (self.to - self.from).as_secs_f64() * 1e3,
            self.slots,
            self.made,
            ms(ns),
            ms(own_ns),
        )
    }

    /// How long of `[asked, got)` it was held.
    fn within(&self, asked: Instant, got: Instant) -> Duration {
        self.to.min(got).saturating_duration_since(self.from.max(asked))
    }
}

/// The last times it was held for [`NOTED`] or more.
static HELD: Mutex<([Option<Held>; 8], usize)> = Mutex::new(([None; 8], 0));
const NOTED: Duration = Duration::from_micros(200);
/// Waits from here on name who had it.
const NAMED: Duration = Duration::from_millis(1);

/// Of `held`, the one that had the lock the longest while another waited from `asked` to `got`.
fn holder(held: &[Option<Held>], asked: Instant, got: Instant) -> Option<Held> {
    held.iter().flatten().filter(|h| !h.within(asked, got).is_zero()).max_by_key(|h| h.within(asked, got)).copied()
}

/// The passes' lock, taken: until this goes, ahead of the lock.
pub(super) struct Hold {
    who: Who,
    from: Instant,
    slots: usize,
    made: u64,
    copies: [u64; 4],
}

fn made_here() -> u64 {
    crate::descriptor::host::HostHeap::made_here()
}

impl Hold {
    /// `who`, who asked for the lock at `asked`, has it.
    pub(super) fn taken(who: Who, asked: Instant) -> Hold {
        let from = Instant::now();
        let wait = from - asked;
        if wait >= NAMED && seen().wait < wait {
            let by = holder(&HELD.lock().unwrap_or_else(|e| e.into_inner()).0, asked, from);
            seen().waited(wait, who, by.as_ref());
        }
        Hold { who, from, slots: 0, made: made_here(), copies: crate::copyline::here() }
    }

    pub(super) fn slots(&mut self, slots: usize) {
        self.slots = slots;
    }
}

impl Drop for Hold {
    fn drop(&mut self) {
        let to = Instant::now();
        if to - self.from < NOTED {
            return;
        }
        let copies = crate::copyline::here();
        let held = Held {
            who: self.who,
            from: self.from,
            to,
            slots: self.slots,
            made: made_here() - self.made,
            copies: std::array::from_fn(|i| copies[i] - self.copies[i]),
        };
        {
            let mut ring = HELD.lock().unwrap_or_else(|e| e.into_inner());
            let at = ring.1;
            ring.0[at] = Some(held);
            ring.1 = (at + 1) % ring.0.len();
        }
        seen().held(&held);
    }
}

/// What one look asked of the two logs, a pass's or a catch-up's.
#[derive(Clone, Copy, Default)]
pub(super) struct Look {
    /// The heap's first pass: it looks at every slot whatever was told.
    pub(super) first: bool,
    /// Changes of host copies told since the last look, how many the log was asked for at most, and
    /// whether it had them no more. The same of the views that ended.
    pub(super) changes: (u64, usize, bool),
    pub(super) ended: (u64, usize, bool),
    /// Of the changes, those of one address: a texture's (`crate::texevents`, `crate::resource`).
    pub(super) points: usize,
    /// The wait for the passes' lock, and from there on to the slots named.
    pub(super) lock: Duration,
    pub(super) named: Duration,
}

/// How many passes over every slot a line names one by one.
const EACH: usize = 6;

/// Since the last line.
struct Seen {
    /// Passes, those over every slot, and of them: a heap's first, for the changes, for the ended
    /// views, for both.
    passes: u64,
    all: u64,
    by: [u64; 4],
    /// Catch-ups that left what was told to the next pass, as a log had it no more.
    left: u64,
    /// Looks told more than the logs held before, that took the slots named alone: passes, and catch-ups, after which the
    /// next pass is told of what came since alone.
    spared: [u64; 2],
    slots: u64,
    top_us: u64,
    /// The most told between two looks (a first pass aside), of which changes of one address, and
    /// what the logs were asked for at most by the last look.
    changes: u64,
    points: usize,
    ended: u64,
    most: (usize, usize),
    lock: Duration,
    named: Duration,
    /// The longest wait for the lock, a look's or not, who waited and who had it; the longest time it was held, by whom.
    wait: Duration,
    wait_by: String,
    held: Duration,
    held_by: String,
    each: String,
    /// Looks whose log had lost what it must have had, or had what it must have lost.
    off: u64,
}

impl Seen {
    const NONE: Seen = Seen {
        passes: 0,
        all: 0,
        by: [0; 4],
        left: 0,
        spared: [0; 2],
        slots: 0,
        top_us: 0,
        changes: 0,
        points: 0,
        ended: 0,
        most: (0, 0),
        lock: Duration::ZERO,
        named: Duration::ZERO,
        wait: Duration::ZERO,
        wait_by: String::new(),
        held: Duration::ZERO,
        held_by: String::new(),
        each: String::new(),
        off: 0,
    };

    fn waited(&mut self, wait: Duration, who: Who, by: Option<&Held>) {
        if wait > self.wait {
            self.wait = wait;
            self.wait_by = format!("{:.1}ms:{}<{}", wait.as_secs_f64() * 1e3, who.name(), by.map_or("?".to_owned(), Held::words));
        }
    }

    fn held(&mut self, held: &Held) {
        if held.to - held.from > self.held {
            self.held = held.to - held.from;
            self.held_by = held.words();
        }
    }

    fn looked(&mut self, pass: bool, look: &Look) {
        self.passes += u64::from(pass);
        self.left += u64::from(!pass && (look.changes.2 || look.ended.2));
        for (told, most, lost) in [look.changes, look.ended] {
            // (One just short of the bound may be lost to what came as it asked.)
            self.off += u64::from(if lost { told <= most as u64 / 2 } else { told > most as u64 });
        }
        self.most = (look.changes.1, look.ended.1);
        self.lock = self.lock.max(look.lock);
        self.named = self.named.max(look.named);
        if look.first {
            return;
        }
        let was = [crate::descriptor::stage::LOG_WAS as u64, crate::descriptor::ENDED_LOG_WAS as u64];
        let more = look.changes.0 > was[0] || look.ended.0 > was[1];
        self.spared[usize::from(!pass)] += u64::from(more && !look.changes.2 && !look.ended.2);
        if look.changes.0 > self.changes {
            (self.changes, self.points) = (look.changes.0, look.points);
        }
        self.ended = self.ended.max(look.ended.0);
    }

    fn over_all(&mut self, look: &Look, slots: usize, us: u64) {
        let (at, why) = match (look.first, look.changes.2, look.ended.2) {
            (true, ..) => (0, "first"),
            (_, true, false) => (1, "changes"),
            (_, false, true) => (2, "ended"),
            (_, true, true) => (3, "both"),
            // (Nothing was lost: no such pass.)
            (_, false, false) => return self.off += 1,
        };
        self.by[at] += 1;
        self.all += 1;
        self.slots += slots as u64;
        self.top_us = self.top_us.max(us);
        if self.all as usize <= EACH {
            let comma = if self.each.is_empty() { "" } else { ";" };
            let _ = write!(
                self.each,
                "{comma}{why}({}of{},{}of{},{slots}slots,{:.1}ms)",
                look.changes.0,
                look.changes.1,
                look.ended.0,
                look.ended.1,
                us as f64 / 1e3
            );
        }
    }

    /// Its words of the line, and whether it adds up.
    fn words(&self) -> (String, bool) {
        let ms = |d: Duration| d.as_secs_f64() * 1e3;
        let [first, changes, ended, both] = self.by;
        let said = |s: &str| if s.is_empty() { "-".to_owned() } else { s.to_owned() };
        let (each, wait_by, held_by) = (said(&self.each), said(&self.wait_by), said(&self.held_by));
        let words = format!(
            " all={} all_of={} all_first={first} all_changes={changes} all_ended={ended} all_both={both} all_left={} all_slots={} all_top_ms={:.1} \
             told_changes_top={} told_points={} told_ended_top={} log_changes={} log_ended={} names_top_ms={:.2} picks_wait_top_ms={:.2} \
             picks_wait_by={wait_by} picks_held_top={held_by} all_spared={} all_spared_caught={} all_each={each}",
            self.all,
            self.passes,
            self.left,
            self.slots,
            self.top_us as f64 / 1e3,
            self.changes,
            self.points,
            self.ended,
            self.most.0,
            self.most.1,
            ms(self.named),
            ms(self.lock),
            self.spared[0],
            self.spared[1],
        );
        (words, self.off == 0 && self.by.iter().sum::<u64>() == self.all)
    }
}

static SEEN: Mutex<Seen> = Mutex::new(Seen::NONE);

fn seen() -> std::sync::MutexGuard<'static, Seen> {
    SEEN.lock().unwrap_or_else(|e| e.into_inner())
}

/// A look named its slots: a pass's (`pass`) or a catch-up's.
pub(super) fn looked(pass: bool, look: &Look) {
    seen().looked(pass, look);
}

/// A pass looked at all `slots` and took `us`.
pub(super) fn over_all(look: &Look, slots: usize, us: u64) {
    seen().over_all(look, slots, us);
}

/// The line's words since the last one, and whether they add up.
pub(crate) fn line() -> (String, bool) {
    std::mem::replace(&mut *seen(), Seen::NONE).words()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pass_over_all_is_named_with_the_log_that_lost() {
        let mut seen = Seen::NONE;
        let first = Look { first: true, changes: (90_000, 65_536, true), ended: (3, 65_536, false), ..Default::default() };
        seen.looked(true, &first);
        seen.over_all(&first, 110_000, 560_000);
        let ordinary = Look { changes: (12, 4096, false), ended: (0, 16_384, false), points: 5, ..Default::default() };
        seen.looked(true, &ordinary);
        let jump = Look { changes: (6120, 4096, true), ended: (812, 16_384, false), named: Duration::from_micros(2500), ..Default::default() };
        // The catch-up before it leaves what it lost to it.
        seen.looked(false, &jump);
        seen.looked(true, &jump);
        seen.over_all(&jump, 99_775, 240_600);
        let (words, ok) = seen.words();
        assert!(ok);
        for want in [
            " all=2 all_of=3 all_first=1 all_changes=1 all_ended=0 all_both=0 all_left=1 all_slots=209775 all_top_ms=560.0 ",
            " told_changes_top=6120 told_points=0 told_ended_top=812 log_changes=4096 log_ended=16384 names_top_ms=2.50 ",
            " all_spared=0 all_spared_caught=0 all_each=first(90000of65536,3of65536,110000slots,560.0ms);changes(6120of4096,812of16384,99775slots,240.6ms)",
        ] {
            assert!(words.contains(want), "{want} in {words}");
        }
    }

    #[test]
    fn a_pass_told_more_than_the_old_logs_held_is_counted_as_spared() {
        let mut seen = Seen::NONE;
        for (pass, changes, ended) in [(true, 4096, 16_384), (true, 4097, 0), (true, 0, 16_385), (false, 9000, 0)] {
            let look = Look { changes: (changes, 65_536, false), ended: (ended, 65_536, false), ..Default::default() };
            seen.looked(pass, &look);
        }
        let (words, ok) = seen.words();
        assert!(ok && words.contains(" all=0 all_of=3 ") && words.contains(" all_spared=2 all_spared_caught=1 all_each=-"), "{words}");
    }

    /// A wait names the one that had the lock for the most of it, with what it did meanwhile; one no known hold covers says so.
    #[test]
    fn a_wait_names_who_had_the_lock_the_longest_meanwhile() {
        let zero = Instant::now();
        let at = |ms: u64| zero + Duration::from_millis(ms);
        let held = |who, from, to, committed: u64| Held {
            who,
            from: at(from),
            to: at(to),
            slots: 1395,
            made: 1390,
            copies: [30, 80_000_000, committed, committed * 3_000_000],
        };
        // The first had it the longest of all, but for 2 ms of the wait alone.
        let ring = [Some(held(Who::Inside, 0, 102, 0)), Some(held(Who::Submission, 102, 105, 0)), Some(held(Who::CatchUp, 105, 198, 25)), None];
        let by = holder(&ring, at(100), at(199)).expect("one of them");
        assert_eq!(by.who, Who::CatchUp);
        assert!(holder(&ring, at(300), at(310)).is_none());
        let mut seen = Seen::NONE;
        seen.waited(Duration::from_millis(3), Who::Take, None);
        assert!(seen.words().0.contains(" picks_wait_by=3.0ms:submission_takes<? "));
        seen.waited(Duration::from_millis(99), Who::Submission, Some(&by));
        seen.waited(Duration::from_millis(50), Who::Pass, None);
        ring.iter().flatten().for_each(|h| seen.held(h));
        let (words, ok) = seen.words();
        for want in [
            " picks_wait_by=99.0ms:submission<catch-up(93.0ms,1395slots,1390made,30copies:80.0ms,25committed:75.0ms) ",
            " picks_held_top=pass_in_a_list(102.0ms,1395slots,1390made,30copies:80.0ms,0committed:0.0ms) all_spared=",
        ] {
            assert!(ok && words.contains(want), "{want} in {words}");
        }
    }

    /// A pass the submission had to make itself is not taken for one inside a list.
    #[test]
    fn a_look_is_named_by_its_thread_and_its_number() {
        let named = |thread: &str, pass: Option<u64>| {
            std::thread::Builder::new().name(thread.into()).spawn(move || Who::looks(pass).name()).unwrap().join().unwrap()
        };
        let (ahead, frame) = (Some(crate::passahead::NUMBERS + 7), Some(52_047));
        assert_eq!([ahead, None].map(|pass| named(crate::passahead::THREAD, pass)), ["pass", "catch-up"]);
        assert_eq!([ahead, frame, None].map(|pass| named("another", pass)), ["submission_makes", "pass_in_a_list", "submission"]);
    }

    /// The lock taken by turns: the second waits, and is told of the first by what it did.
    #[test]
    fn a_hold_is_known_to_the_one_that_waited_for_it() {
        static LOCK: Mutex<()> = Mutex::new(());
        let asked = Instant::now();
        let kept = LOCK.lock().unwrap();
        let mut hold = Hold::taken(Who::Inside, asked);
        hold.slots(4_242_424);
        let waits = std::thread::spawn(|| {
            let asked = Instant::now();
            let _kept = LOCK.lock().unwrap();
            let got = Instant::now();
            holder(&HELD.lock().unwrap_or_else(|e| e.into_inner()).0, asked, got)
        });
        std::thread::sleep(Duration::from_millis(30));
        drop(hold);
        drop(kept);
        let by = waits.join().unwrap().expect("known by the time the lock is free");
        assert_eq!((by.who, by.slots), (Who::Inside, 4_242_424));
    }

    #[test]
    fn a_log_that_contradicts_its_count_does_not_add_up() {
        for wrong in [(5000, 4096, false), (12, 4096, true)] {
            let mut seen = Seen::NONE;
            seen.looked(true, &Look { changes: wrong, ..Default::default() });
            assert!(!seen.words().1, "{wrong:?}");
        }
        let mut seen = Seen::NONE;
        seen.over_all(&Look::default(), 7, 1);
        assert!(!seen.words().1, "a pass over all for no reason");
        let (words, ok) = Seen::NONE.words();
        assert!(ok && words.starts_with(" all=0 all_of=0 ") && words.ends_with(" all_each=-"), "{words}");
    }
}
