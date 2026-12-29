//! C3CPU (docs/topics/pipelines.md "The first launch"): the title's own frames while it is held
//! at its menu for its pipelines (`super::make::holding_input`).
//!
//! A first launch compiles for minutes with one worker for each processor, below normal priority,
//! and the title draws its menu beside them sixty times a second, all of its threads above theirs.
//! Nobody plays that menu: with pipelines left to compile its flip wait gives it [`FRAME`] a frame.
//!
//! `LARP_HOLD_FPS`: `0` leaves the title its own pace, a number is the frames a second it gets, and
//! `alternate` changes between the two at each line, to measure what it is worth. The line, every
//! [`SAID_S`] s of a hold that compiles: what was made, and the processors the workers and the rest
//! of the process had busy.

use std::cell::Cell;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

/// A frame of the title's while it is held: its panel changes four times a second.
const FRAME: Duration = Duration::from_millis(250);
/// It is slowed with this many left to compile and [`MADE_FROM`] made in this run (a start that
/// finds its pipelines on disk has something else to do beside them: load).
const FROM: u64 = 100;
const MADE_FROM: u64 = 50;
const SAID_S: u64 = 30;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Rule {
    Off,
    Slowed(Duration),
    Alternate,
}

fn parse(value: Option<&str>) -> Rule {
    match value.map(str::trim) {
        None | Some("") => Rule::Slowed(FRAME),
        Some("alternate") => Rule::Alternate,
        Some(v) => match v.parse::<f32>() {
            Ok(fps) if fps > 0.0 => Rule::Slowed(Duration::from_secs_f32(1.0 / fps.clamp(1.0, 240.0))),
            Ok(_) => Rule::Off,
            Err(_) => Rule::Slowed(FRAME),
        },
    }
}

fn rule() -> Rule {
    static RULE: OnceLock<Rule> = OnceLock::new();
    *RULE.get_or_init(|| parse(std::env::var("LARP_HOLD_FPS").ok().as_deref()))
}

/// With [`Rule::Alternate`]: this window is a slowed one.
static SLOWED_NOW: AtomicBool = AtomicBool::new(true);

/// How long a title's frame lasts now, with `left` pipelines to compile while it is held (`None`:
/// it is not) and `made` compiled in this run; zero: as long as it takes.
fn frame(rule: Rule, slowed_now: bool, left: Option<u64>, made: u64) -> Duration {
    if left.is_none_or(|left| left < FROM) || made < MADE_FROM {
        return Duration::ZERO;
    }
    match rule {
        Rule::Off => Duration::ZERO,
        Rule::Slowed(frame) => frame,
        Rule::Alternate if slowed_now => FRAME,
        Rule::Alternate => Duration::ZERO,
    }
}

/// At the title's flip wait, on its own thread: waits until its frame is as long as [`frame`] has it.
pub(crate) fn title_frame() {
    static LAST: Mutex<Option<Instant>> = Mutex::new(None);
    let left = super::make::left_to_compile_while_held();
    if left.is_none() {
        return;
    }
    let length = frame(rule(), SLOWED_NOW.load(Relaxed), left, super::blobs::MADE.load(Relaxed));
    let mut last = LAST.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(before) = *last {
        std::thread::sleep(length.saturating_sub(before.elapsed()));
    }
    *last = Some(Instant::now());
}

/// The processor time so far in microseconds: this thread's, or the process's.
fn processor_us(process: bool) -> u64 {
    use windows::Win32::Foundation::FILETIME;
    use windows::Win32::System::Threading::{GetCurrentProcess, GetCurrentThread, GetProcessTimes, GetThreadTimes};
    let mut t = [FILETIME::default(); 4];
    let [a, b, kernel, user] = &mut t;
    // SAFETY: our own thread or process and four times of ours.
    let _ = unsafe {
        if process {
            GetProcessTimes(GetCurrentProcess(), a, b, kernel, user)
        } else {
            GetThreadTimes(GetCurrentThread(), a, b, kernel, user)
        }
    };
    [t[2], t[3]].iter().map(|t| (u64::from(t.dwHighDateTime) << 32 | u64::from(t.dwLowDateTime)) / 10).sum()
}

/// The workers' processor time, in microseconds.
static WORKED: AtomicU64 = AtomicU64::new(0);

/// A worker made a pipeline: its processor time since it last said so.
pub(super) fn worked() {
    thread_local!(static BEFORE: Cell<u64> = const { Cell::new(0) });
    let now = processor_us(false);
    WORKED.fetch_add(now.saturating_sub(BEFORE.replace(now)), Relaxed);
}

/// What the line is from.
#[derive(Clone, Copy)]
struct Seen {
    at: Instant,
    made: u64,
    loaded: u64,
    workers: u64,
    process: u64,
    flushes: [u64; 6],
}

/// A look a quarter of a second (`super::make`'s progress), with the title held or not: the line.
pub(super) fn turn(held: bool) {
    static SEEN: Mutex<Option<Seen>> = Mutex::new(None);
    let mut seen = SEEN.lock().unwrap_or_else(|e| e.into_inner());
    if !held {
        *seen = None;
        return;
    }
    if seen.is_some_and(|s| s.at.elapsed() < Duration::from_secs(SAID_S)) {
        return;
    }
    let now = Seen {
        at: Instant::now(),
        made: super::blobs::MADE.load(Relaxed),
        loaded: super::blobs::LOADED.load(Relaxed),
        workers: WORKED.load(Relaxed),
        process: processor_us(true),
        flushes: super::driverstore::counts(),
    };
    if let Some(was) = seen.replace(now) {
        let us = (now.at - was.at).as_micros().max(1) as f64;
        let workers = (now.workers - was.workers) as f64 / us;
        let process = now.process.saturating_sub(was.process) as f64 / us;
        let left = super::make::left_to_compile_while_held();
        let slowed = !frame(rule(), SLOWED_NOW.load(Relaxed), left, was.made).is_zero();
        let [put_off, made, made_ms, ours, ours_ms, ranges]: [u64; 6] = std::array::from_fn(|i| now.flushes[i] - was.flushes[i]);
        tracing::info!(
            title_slowed = slowed,
            made = now.made - was.made,
            loaded = now.loaded - was.loaded,
            a_second = format_args!("{:.1}", (now.made - was.made) as f64 * 1e6 / us),
            workers_busy = format_args!("{workers:.1}"),
            rest_of_the_process_busy = format_args!("{:.1}", process - workers),
            left_to_compile = left.unwrap_or(0),
            driver_flushes = format_args!("put off {put_off}, made {made} in {made_ms} ms, ours {ours} of {ranges} ranges in {ours_ms} ms"),
            "pipelines: compiling while the title is held (processors busy on average)"
        );
        SLOWED_NOW.fetch_xor(true, Relaxed);
        super::driverstore::by_turns();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_hold_that_compiles_slows_the_title() {
        let on = parse(None);
        assert_eq!(on, Rule::Slowed(FRAME));
        assert_eq!(frame(on, true, Some(5000), 900), FRAME);
        assert_eq!(frame(on, true, None, 900), Duration::ZERO, "it plays");
        assert_eq!(frame(on, true, Some(40_000), 0), Duration::ZERO, "all found on disk so far");
        assert_eq!(frame(on, true, Some(20), 90_000), Duration::ZERO, "nearly there");
        assert_eq!(parse(Some("0")), Rule::Off);
        assert_eq!(frame(Rule::Off, true, Some(5000), 900), Duration::ZERO);
        assert_eq!(parse(Some("8")), Rule::Slowed(Duration::from_millis(125)));
        let by_turns = parse(Some("alternate"));
        assert_eq!(frame(by_turns, true, Some(5000), 900), FRAME);
        assert_eq!(frame(by_turns, false, Some(5000), 900), Duration::ZERO);
    }
}
