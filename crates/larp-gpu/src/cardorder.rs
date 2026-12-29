//! C4CARD: the card's work in the order it ran, for a few frames of
//! every 5 s: `LARP_CARD_ORDER=<file>`, with `LARP_CARD_TIMES=1`, in a
//! benchmark from its second pass on. `docs/topics/core3-card.md` "The card's
//! work in order".
//!
//! [`crate::cardzones`] sums the stretches between its timestamps by what
//! ran; here the same stretches are kept as they stand, with their queue and
//! submission, for [`FRAMES`] frames after each report. A thread of its own
//! appends them to the file, with both queues' clocks beside the performance
//! counter and the time of day, so that samples of the card's counters taken
//! from outside (Nsight Systems) can be laid over them. `probes\cardorder.py`
//! reads it.
//!
//! The file's lines: `window <n> pass <p> frames <n>`; `clock <queue> <card>
//! <counter> <hz>`; `day <counter> <counter's hz> <ns since 1970>`; `name <i>
//! <text>` once for each name; `<queue> <i> <start> <ticks> <submission>` for
//! each stretch.

use std::collections::HashMap;
use std::io::Write as _;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};
use std::sync::{Mutex, OnceLock};

/// Frames kept after each report.
const FRAMES: u32 = 20;
/// Stretches kept of them at most.
const MOST: usize = 1_000_000;

/// The file asked for; none without the times it is made of.
fn file() -> Option<&'static str> {
    static FILE: OnceLock<Option<String>> = OnceLock::new();
    FILE.get_or_init(|| std::env::var("LARP_CARD_ORDER").ok().filter(|f| !f.is_empty() && crate::cardzones::times()))
        .as_deref()
}

/// Stretches are being kept; the frames still to come; the window's number.
static KEEPS: AtomicBool = AtomicBool::new(false);
static LEFT: AtomicU32 = AtomicU32::new(0);
static WINDOW: AtomicU32 = AtomicU32::new(0);

/// A stretch: its queue, its name's number, where it began and how long it
/// was (the queue's ticks), the submission its list was sent with.
struct Stretch {
    queue: u8,
    name: u32,
    start: u64,
    ticks: u64,
    submission: u64,
}

/// The stretches of the window under way, the names given numbers so far and
/// those not written yet.
#[derive(Default)]
struct Kept {
    stretches: Vec<Stretch>,
    numbers: HashMap<String, u32>,
    new: Vec<(u32, String)>,
}

impl Kept {
    fn number(&mut self, name: &str) -> u32 {
        if let Some(&n) = self.numbers.get(name) {
            return n;
        }
        let n = self.numbers.len() as u32;
        self.numbers.insert(name.to_owned(), n);
        self.new.push((n, name.to_owned()));
        n
    }

    /// The stretches of a list that ran on `queue`: `names[k]` from `t[k]` to `t[k + 1]`.
    fn list<'a>(&mut self, queue: usize, names: impl Iterator<Item = &'a str>, t: &[u64], submission: u64) {
        for (k, name) in names.enumerate() {
            let [start, end, ..] = t[k..] else { return };
            if self.stretches.len() >= MOST {
                return;
            }
            let name = self.number(name);
            self.stretches.push(Stretch { queue: queue as u8, name, start, ticks: end.saturating_sub(start), submission });
        }
    }

    /// The lines of the names not written yet and of the stretches, by when they began.
    fn lines(&mut self) -> String {
        let mut out = String::new();
        for (n, name) in self.new.drain(..) {
            out.push_str(&format!("name {n} {name}\n"));
        }
        self.stretches.sort_by_key(|s| (s.start, s.queue));
        for s in self.stretches.drain(..) {
            out.push_str(&format!("{} {} {} {} {}\n", s.queue, s.name, s.start, s.ticks, s.submission));
        }
        out
    }
}

static KEPT: Mutex<Option<Kept>> = Mutex::new(None);

/// A list landed (`crate::cardzones::landed`).
pub(crate) fn landed<'a>(queue: usize, names: impl Iterator<Item = &'a str>, t: &[u64], submission: u64) {
    if KEEPS.load(Relaxed) {
        KEPT.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_default().list(queue, names, t, submission);
    }
}

/// The 5 s report is written: the next frames are kept.
pub(crate) fn reported() {
    if file().is_none() || crate::sixty::bench_pass_now() < 2 || KEEPS.load(Relaxed) {
        return;
    }
    LEFT.store(FRAMES, Relaxed);
    KEEPS.store(true, Relaxed);
}

/// A frame was presented.
pub(crate) fn frame() {
    if !KEEPS.load(Relaxed) || LEFT.fetch_sub(1, Relaxed) != 1 {
        return;
    }
    KEEPS.store(false, Relaxed);
    let (Some(file), pass) = (file(), crate::sixty::bench_pass_now()) else { return };
    let window = WINDOW.fetch_add(1, Relaxed) + 1;
    let mut head = format!("window {window} pass {pass} frames {FRAMES}\n");
    if let Some(host) = crate::host::host() {
        for queue in 0..2 {
            if let Some((card, counter, hz)) = host.queue_clocks(queue) {
                head.push_str(&format!("clock {queue} {card} {counter} {hz}\n"));
            }
        }
    }
    let (counter, hz) = counter();
    let day = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos());
    head.push_str(&format!("day {counter} {hz} {day}\n"));
    let _ = std::thread::Builder::new().name("larp-card-order".into()).spawn(move || {
        // (A window is over seconds before the next begins, so nothing waits for this lock but a list that lands late.)
        let lines = KEPT.lock().unwrap_or_else(|e| e.into_inner()).as_mut().map(Kept::lines).unwrap_or_default();
        let opened = std::fs::OpenOptions::new().create(true).append(window > 1).truncate(window == 1).write(true).open(file);
        let done = opened.and_then(|mut f| f.write_all(head.as_bytes()).and_then(|()| f.write_all(lines.as_bytes())));
        match done {
            Ok(()) => tracing::info!("card order: window {window}, pass {pass}, {} bytes to {file}", lines.len()),
            Err(e) => tracing::warn!("LARP_CARD_ORDER={file}: {e}"),
        }
    });
}

/// The performance counter and its ticks a second.
fn counter() -> (i64, i64) {
    use windows_sys::Win32::System::Performance::{QueryPerformanceCounter, QueryPerformanceFrequency};
    let (mut now, mut hz) = (0, 0);
    // SAFETY: room for each.
    unsafe {
        QueryPerformanceCounter(&mut now);
        QueryPerformanceFrequency(&mut hz);
    }
    (now, hz)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn c4card_stretches_stand_in_order_with_each_name_written_once() {
        let mut kept = Kept::default();
        kept.list(1, ["b"].into_iter(), &[50, 70], 4);
        kept.list(0, ["a", "b", "a"].into_iter(), &[10, 20, 25, 60], 3);
        assert_eq!(kept.lines(), "name 0 b\nname 1 a\n0 1 10 10 3\n0 0 20 5 3\n0 1 25 35 3\n1 0 50 20 4\n");
        // (Fewer timestamps than names: what they bound; names already written stay so.)
        kept.list(0, ["a", "c"].into_iter(), &[80, 90], 5);
        assert_eq!(kept.lines(), "0 1 80 10 5\n");
        assert_eq!(kept.lines(), "");
    }
}
