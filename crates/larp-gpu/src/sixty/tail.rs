//! C3LMB: what the longest frames have that the others have not
//! (`LARP_SIXTY` 1 or 2; `LARP_SIXTY_TAIL=0` without it). The sixty line has
//! medians and sums over five seconds; a frame of 75 ms among frames of 38
//! is a hundredth of them and does not show.
//! `docs/topics/core3-sixty-line.md` "The tail line".
//!
//! At each present every counter below is read, and its growth since the
//! present before is that frame's: the processor time of the threads by role
//! (the layer's, the host's and the title's other threads by name or
//! function), the title's waits and sleeps by role and place, the calls into
//! the layer, the recording, the submission's places, the page faults, the
//! storage requests ([`note`]). Every line: the counters whose mean over the
//! long frames is most above their median over all, and the same for the
//! longest frame alone.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering::Relaxed};
use std::sync::{Mutex, OnceLock};

use super::*;

/// A frame this many times the window's median is long.
const LONG: f64 = 1.45;
/// Counters named for the long frames, and for the longest.
const SHOWN: [usize; 2] = [22, 12];
/// Functions named (`sixty tail functions:`).
const FUNCTIONS: usize = 24;

/// What the rest of the layer counts for the frame ([`note`]).
#[derive(Clone, Copy)]
#[repr(usize)]
pub enum Note {
    /// Storage requests done, and their bytes in the title's memory (KB).
    Requests,
    RequestKb,
    Last,
}
const NOTES: [&str; Note::Last as usize] = ["io.requests", "io.kb"];
static NOTED: [AtomicU64; Note::Last as usize] = [const { AtomicU64::new(0) }; Note::Last as usize];

#[inline]
pub fn note(what: Note, n: u64) {
    NOTED[what as usize].fetch_add(n, Relaxed);
}

/// A counter: its kind, and what of it.
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Debug)]
enum Key {
    /// Processor time (us): a role's, its busiest thread's, a named group's.
    Cpu(u8),
    Most(u8),
    Group(u16),
    /// Waits (0) and sleeps (1) of a role by place in the title (us).
    Place(u8, u8, u32),
    Wait(u8),
    Sleep(u8),
    Throttle(u8),
    /// The title's calls: execute, present.
    Call(u8),
    Tick,
    /// Items, their wall, (cycles), the time any ran; and [`SPANS`]' longest and lone.
    Rec(u8),
    Zone(u8, u8),
    Note(u8),
    Faults,
    Process,
}

struct State {
    /// The counters as last read.
    before: HashMap<Key, u64>,
    threads: HashMap<u32, u64>,
    groups: Vec<String>,
    /// The number of the window's first frame ([`MADE`]).
    first: u32,
    /// The window's frames: their length (us) and counters.
    frames: Vec<(u32, HashMap<Key, f32>)>,
}

static STATE: Mutex<Option<State>> = Mutex::new(None);

/// Presents since the start: the number of the frame being made.
static MADE: AtomicU32 = AtomicU32::new(0);
pub(super) fn made() -> u32 {
    MADE.load(Relaxed)
}
/// What the sampler (`LARP_SIXTY=2`) saw since the last line: the frame, the thread's slot, the function (its module and
/// place; none for a thread parked in a system call, whose time is not the call's), the cycles since the look before.
type Look = (u32, u8, Option<(u16, u32)>, u64);
static SEEN: Mutex<Vec<Look>> = Mutex::new(Vec::new());
/// Looks kept at most (a window has some 60,000).
const SEEN_MOST: usize = 400_000;

/// From the sampler: `cycles` of a thread in `function`.
pub(super) fn sampled(slot: u8, function: Option<(u16, u32)>, cycles: u64) {
    if !wanted() {
        return;
    }
    let mut seen = SEEN.lock().unwrap_or_else(|e| e.into_inner());
    if seen.len() < SEEN_MOST {
        seen.push((MADE.load(Relaxed), slot, function, cycles));
    }
}

/// Functions by what a long frame has more of than another: (slot and function, cycles more a frame, cycles in another).
fn functions(seen: &[Look], first: u32, long: &[bool]) -> Vec<((u8, Option<(u16, u32)>), f64, f64)> {
    let n = long.iter().filter(|&&l| l).count();
    if n == 0 || n == long.len() {
        return Vec::new();
    }
    let mut by: HashMap<(u8, Option<(u16, u32)>), [f64; 2]> = HashMap::new();
    for &(frame, slot, function, cycles) in seen {
        if let Some(&l) = long.get(frame.wrapping_sub(first) as usize) {
            by.entry((slot, function)).or_default()[usize::from(l)] += cycles as f64;
        }
    }
    let each = [(long.len() - n) as f64, n as f64];
    let mut v: Vec<_> = by.into_iter().map(|(k, c)| (k, c[1] / each[1] - c[0] / each[0], c[0] / each[0])).collect();
    v.sort_unstable_by(|a, b| b.1.total_cmp(&a.1));
    v
}

fn wanted() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| on() > 0 && !std::env::var("LARP_SIXTY_TAIL").is_ok_and(|v| v.trim() == "0"))
}

/// A thread's name without its number: threads of one kind are one group.
pub(super) fn group_of(name: &str) -> String {
    let t = name.trim_end_matches(|c: char| c.is_ascii_digit() || matches!(c, ' ' | '-' | '_' | '#'));
    if t.is_empty() { "unnamed".to_owned() } else { t.replace(' ', "_") }
}

fn faults() -> u64 {
    use windows_sys::Win32::System::ProcessStatus::{K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS};
    // SAFETY: plain data the call fills, its size given.
    unsafe {
        let mut c: PROCESS_MEMORY_COUNTERS = std::mem::zeroed();
        c.cb = std::mem::size_of::<PROCESS_MEMORY_COUNTERS>() as u32;
        if K32GetProcessMemoryInfo(GetCurrentProcess(), &mut c, c.cb) == 0 { 0 } else { u64::from(c.PageFaultCount) }
    }
}

/// How far a counter has grown; one that is less than before was taken by
/// the line meanwhile and begun again.
fn grown(before: Option<u64>, now: u64) -> u64 {
    match before {
        Some(b) if now >= b => now - b,
        _ => now,
    }
}

/// A frame of `us` was presented: its counters.
pub(super) fn frame(us: u32, _at: std::time::Instant) {
    if !wanted() {
        return;
    }
    let hz = HZ.load(Relaxed) as f64;
    let mut guard = STATE.lock().unwrap_or_else(|e| e.into_inner());
    let s = guard.get_or_insert_with(|| State {
        before: HashMap::new(),
        threads: HashMap::new(),
        groups: Vec::new(),
        first: 0,
        frames: Vec::new(),
    });
    let mut out: HashMap<Key, f32> = HashMap::with_capacity(160);
    // The threads the census follows (new ones from its next line). Its lock is held for 100 ms and
    // more while the line is made (run c3lmb4: a frame of 150 ms every five seconds, in the present
    // that waited here): such a present reads nothing of it, and the next one's growth is for both.
    if hz > 0.0
        && let Some(c) = CENSUS.try_lock().ok().as_deref().and_then(Option::as_ref)
    {
        let to_us = 1e6 / hz;
        for (&tid, seen) in &c.threads {
            let now = cycles_of(seen.handle);
            let Some(before) = s.threads.insert(tid, now) else { continue };
            let d = (now.saturating_sub(before) as f64 * to_us) as f32;
            if d <= 0.0 {
                continue;
            }
            let role = seen.role as u8;
            *out.entry(Key::Cpu(role)).or_default() += d;
            let most = out.entry(Key::Most(role)).or_default();
            *most = most.max(d);
            if matches!(seen.role, Role::Host | Role::LarpOther | Role::TitleOther | Role::Unknown) {
                let name = if seen.role == Role::TitleOther {
                    format!("title@{:#x}", 0x1_4000_0000usize + seen.entry)
                } else {
                    group_of(&seen.name)
                };
                let i = s.groups.iter().position(|g| *g == name).unwrap_or_else(|| {
                    s.groups.push(name);
                    s.groups.len() - 1
                });
                *out.entry(Key::Group(i as u16)).or_default() += d;
            }
        }
    }
    let mut now: Vec<(Key, u64)> = Vec::with_capacity(128);
    for r in 0..ROLES {
        now.push((Key::Wait(r as u8), WAITS[r].load(Relaxed)));
        now.push((Key::Sleep(r as u8), SLEEPS[r].load(Relaxed)));
        now.push((Key::Throttle(r as u8), THROTTLE[r].load(Relaxed)));
    }
    for (r, zones) in ZONE_US.iter().enumerate().filter(|(r, _)| *r == Role::Submit as usize || *r == Role::Relay as usize) {
        now.extend(zones.iter().enumerate().map(|(z, us)| (Key::Zone(r as u8, z as u8), us.load(Relaxed))));
    }
    now.extend(CALLS.iter().enumerate().map(|(i, c)| (Key::Call(i as u8), c.load(Relaxed))));
    now.push((Key::Tick, TICKS.load(Relaxed)));
    now.extend([0usize, 1, 3].map(|i| (Key::Rec(i as u8), REC[i].load(Relaxed))));
    now.extend([(1usize, 4u8), (4, 5)].map(|(i, k)| (Key::Rec(k), SPANS[i].load(Relaxed))));
    now.extend(NOTED.iter().enumerate().map(|(i, c)| (Key::Note(i as u8), c.load(Relaxed))));
    now.push((Key::Faults, faults()));
    if let Some(places) = PLACES.try_lock().ok().as_deref().and_then(Option::as_ref) {
        now.extend(places.iter().map(|(&(kind, role, place), &us)| (Key::Place(kind, role, place), us)));
    }
    let mut cycles = 0;
    // SAFETY: the process's own pseudo handle.
    unsafe { QueryProcessCycleTime(GetCurrentProcess(), &mut cycles) };
    if hz > 0.0 {
        let grown = cycles.saturating_sub(s.before.get(&Key::Process).copied().unwrap_or(cycles));
        out.insert(Key::Process, (grown as f64 * 1e6 / hz) as f32);
    }
    for (key, v) in now {
        let d = grown(s.before.insert(key, v), v);
        if d > 0 {
            out.insert(key, d as f32);
        }
    }
    s.before.insert(Key::Process, cycles);
    let number = MADE.fetch_add(1, Relaxed);
    // C3HUNT: the benchmark samples slightly later on this same thread.
    #[cfg(feature = "monitors")]
    if crate::benchrun::link::wanted() {
        let submit = Role::Submit as u8;
        let value = |key| out.get(&key).copied().unwrap_or_default() as u32;
        crate::benchrun::link::record(
            _at, number, us, value(Key::Wait(submit)),
            value(Key::Zone(submit, crate::submitzones::Place::TextureSend as u8)),
            value(Key::Note(Note::Requests as u8)), value(Key::Note(Note::RequestKb as u8)),
        );
    }
    if s.frames.is_empty() {
        s.first = number;
    }
    s.frames.push((us, out));
}

fn name(key: Key, groups: &[String]) -> String {
    let role = |r: u8| role_name(r as usize);
    match key {
        Key::Cpu(r) => format!("cpu.{}", role(r)),
        Key::Most(r) => format!("cpu1.{}", role(r)),
        Key::Group(i) => format!("cpu.{}", groups.get(i as usize).map_or("?", String::as_str)),
        Key::Place(0, r, at) => format!("wait.{}@{:#x}", role(r), 0x1_4000_0000u64 + u64::from(at)),
        Key::Place(_, r, at) => format!("sleep.{}@{:#x}", role(r), 0x1_4000_0000u64 + u64::from(at)),
        Key::Wait(r) => format!("waits.{}", role(r)),
        Key::Sleep(r) => format!("sleeps.{}", role(r)),
        Key::Throttle(r) => format!("throttle.{}", role(r)),
        Key::Call(0) => "call.execute".into(),
        Key::Call(_) => "call.present".into(),
        Key::Tick => "tick".into(),
        Key::Rec(i) => ["rec.items", "rec.wall", "rec.cycles", "rec.active", "rec.longest", "rec.lone"][i as usize].into(),
        Key::Zone(r, z) => format!("{}.{}", role(r), crate::submitzones::NAMES.get(z as usize).copied().unwrap_or("?")),
        Key::Note(i) => NOTES[i as usize].into(),
        Key::Faults => "faults".into(),
        Key::Process => "cpu.all".into(),
    }
}

/// Whether the counter is a time (said in ms), not a count.
fn timed(key: Key) -> bool {
    !matches!(key, Key::Rec(0) | Key::Note(_) | Key::Faults)
}

fn median(v: &mut [f32]) -> f64 {
    if v.is_empty() {
        return 0.0;
    }
    v.sort_unstable_by(f32::total_cmp);
    f64::from(v[v.len() / 2])
}

/// The long frames of a window: how many, their mean length, the median
/// frame, and each counter's (median, mean over the long, in the longest),
/// most above its median first by share of the frame's own excess for times.
struct Tail {
    long: usize,
    mean: f64,
    median: f64,
    worst: f64,
    keys: Vec<(Key, f64, f64, f64)>,
}

fn tail(frames: &[(u32, HashMap<Key, f32>)]) -> Option<Tail> {
    let mut lengths: Vec<f32> = frames.iter().map(|f| f.0 as f32).collect();
    let median_us = median(&mut lengths);
    let long: Vec<&(u32, HashMap<Key, f32>)> = frames.iter().filter(|f| f64::from(f.0) > median_us * LONG).collect();
    let worst = long.iter().max_by_key(|f| f.0)?;
    let mut all: Vec<Key> = frames.iter().flat_map(|f| f.1.keys().copied()).collect();
    all.sort_unstable();
    all.dedup();
    let keys = all
        .into_iter()
        .map(|k| {
            let mut v: Vec<f32> = frames.iter().map(|f| f.1.get(&k).copied().unwrap_or(0.0)).collect();
            let mean = long.iter().map(|f| f64::from(f.1.get(&k).copied().unwrap_or(0.0))).sum::<f64>() / long.len() as f64;
            (k, median(&mut v), mean, f64::from(worst.1.get(&k).copied().unwrap_or(0.0)))
        })
        .collect();
    Some(Tail {
        long: long.len(),
        mean: long.iter().map(|f| f64::from(f.0)).sum::<f64>() / long.len() as f64,
        median: median_us,
        worst: f64::from(worst.0),
        keys,
    })
}

/// C3HUNT: the longest frame by the submitting threads' own places, longest first: its places (each without those inside it), the
/// title's waits and sleeps there, the shorter ones as `other`, and `rest`, the frame less all of them: the parts are the frame.
fn submit_of(t: &Tail) -> String {
    const SAID: usize = 9;
    let own = Role::Submit as u8;
    let mut parts: Vec<(Key, f64)> = t
        .keys
        .iter()
        .filter(|k| k.3 > 0.0 && matches!(k.0, Key::Zone(r, _) | Key::Wait(r) | Key::Sleep(r) if r == own))
        .map(|k| (k.0, k.3))
        .collect();
    parts.sort_unstable_by(|a, b| b.1.total_cmp(&a.1));
    // (The sum of nothing is -0.0, and was said so.)
    let sum = |p: &[(Key, f64)]| p.iter().fold(0.0, |all, p| all + p.1);
    let shown = parts.len().min(SAID);
    let place = |k: Key| match k {
        Key::Zone(_, z) => crate::submitzones::NAMES.get(z as usize).copied().unwrap_or("?"),
        Key::Wait(_) => "title_waits",
        _ => "title_sleeps",
    };
    let mut said: Vec<String> = parts[..shown].iter().map(|p| format!("{}:{:.1}", place(p.0), p.1 / 1e3)).collect();
    said.push(format!("other:{:.1}", sum(&parts[shown..]) / 1e3));
    said.push(format!("rest:{:.1}", (t.worst - sum(&parts)) / 1e3));
    said.join(",")
}

/// C3HUNT: the secondary hitch after a preset change disappears in a five-second mean.
/// Use the existing sampler after the window lock is dropped. Samples are CPU cycles,
/// never added to elapsed waits, which can overlap across threads and frame boundaries.
#[cfg(feature = "monitors")]
fn hitch_lines(first: u32, frames: &[(u32, HashMap<Key, f32>)], seen: &[Look], groups: &[String], names: &[String], long: &[bool]) {
    type Site = (u8, Option<(u16, u32)>);
    let mut hits = HashMap::<u32, (u128, HashMap<Site, u128>)>::new();
    for (i, (us, _)) in frames.iter().enumerate() {
        // C3HUNT. The recurring route hitch in c3hunt105 never reached 100 ms.
        // Reuse the tail's own window classification for linked benchmarks.
        if *us >= 100_000 || (long[i] && crate::benchrun::link::enabled()) {
            hits.insert(first.wrapping_add(i as u32), (0, HashMap::new()));
        }
    }
    if hits.is_empty() {
        return;
    }
    for &(number, slot, function, cycles) in seen {
        if let Some((total, by_site)) = hits.get_mut(&number) {
            *total += u128::from(cycles);
            *by_site.entry((slot, function)).or_default() += u128::from(cycles);
        }
    }
    for (i, (us, counters)) in frames.iter().enumerate() {
        let number = first.wrapping_add(i as u32);
        let Some((total, by_site)) = hits.remove(&number) else { continue };
        let mut sites: Vec<_> = by_site.into_iter().collect();
        sites.sort_unstable_by_key(|s| std::cmp::Reverse(s.1));
        let mut ranks = [0; SLOTS];
        let mut shown = 0;
        let mut rest = 0;
        let mut top = Vec::new();
        for ((slot, site), cycles) in sites {
            let at = slot as usize;
            ranks[at] += 1;
            if ranks[at] > 4 {
                rest += cycles;
                continue;
            }
            shown += cycles;
            let place = site.map_or_else(|| "parked".to_owned(), |(m, p)| function_name(names, m, p));
            top.push(format!("{}/{place}:{cycles}", SLOT_NAMES[at]));
        }
        let mut keys: Vec<_> = counters.iter().filter(|(k, _)| matches!(k, Key::Cpu(_) | Key::Wait(_) | Key::Tick | Key::Call(_) | Key::Zone(_, _) | Key::Place(_, _, _))).collect();
        keys.sort_unstable_by(|a,b| b.1.total_cmp(a.1));
        let details = keys.into_iter().filter(|(_, v)| **v >= 3000.0).map(|(&k,v)| format!("{}:{v:.0}", name(k, groups))).collect::<Vec<_>>();
        tracing::info!(
            "C3HUNT hitch: index={number} us={us} cycles={total} shown={shown} rest={rest} check={} counters_us={} sites={}",
            total != 0 && total == shown + rest, details.join(","), top.join(",")
        );
    }
}

/// Behind the sixty line: the window's long frames.
pub(super) fn line() {
    if !wanted() {
        return;
    }
    let mut guard = STATE.lock().unwrap_or_else(|e| e.into_inner());
    let Some(s) = guard.as_mut() else { return };
    let frames = std::mem::take(&mut s.frames);
    let (groups, first) = (s.groups.clone(), s.first);
    drop(guard);
    let seen = std::mem::take(&mut *SEEN.lock().unwrap_or_else(|e| e.into_inner()));
    let n = frames.len();
    let Some(t) = tail(&frames) else {
        tracing::info!("sixty tail: frames={n} long=0");
        return;
    };
    let ms = |us: f64| us / 1e3;
    let say = |of: fn(&(Key, f64, f64, f64)) -> f64, shown: usize| {
        let mut v: Vec<&(Key, f64, f64, f64)> = t.keys.iter().collect();
        // (Counts beside times: a fault as a microsecond, a KB as a tenth.)
        let weight = |k: Key| match k {
            Key::Note(1) => 0.1,
            Key::Note(_) | Key::Rec(0) => 100.0,
            _ => 1.0,
        };
        let above = |k: &(Key, f64, f64, f64)| (of(k) - k.1) * weight(k.0);
        v.sort_unstable_by(|a, b| above(b).total_cmp(&above(a)));
        v.iter()
            .take(shown)
            .filter(|k| above(k) > 0.0)
            .map(|k| {
                let d = of(k) - k.1;
                if timed(k.0) {
                    format!("{}:+{:.1}/{:.1}", name(k.0, &groups), ms(d), ms(k.1))
                } else {
                    format!("{}:+{:.0}/{:.0}", name(k.0, &groups), d, k.1)
                }
            })
            .collect::<Vec<_>>()
            .join(",")
    };
    tracing::info!(
        "sixty tail: frames={n} long={} median_ms={:.1} long_ms={:.1} worst_ms={:.1} long_by={} worst_by={} worst_submit={}",
        t.long,
        ms(t.median),
        ms(t.mean),
        ms(t.worst),
        say(|k| k.2, SHOWN[0]),
        say(|k| k.3, SHOWN[1]),
        submit_of(&t),
    );
    let hz = HZ.load(Relaxed) as f64;
    if seen.is_empty() || hz <= 0.0 {
        return;
    }
    let is_long: Vec<bool> = frames.iter().map(|f| f64::from(f.0) > t.median * LONG).collect();
    let names = MODULE_NAMES.lock().unwrap_or_else(|e| e.into_inner()).clone();
    #[cfg(feature = "monitors")]
    hitch_lines(first, &frames, &seen, &groups, &names, &is_long);
    let said: Vec<String> = functions(&seen, first, &is_long)
        .iter()
        .take(FUNCTIONS)
        .map(|&((slot, function), more, other)| {
            let name = match function {
                None => "parked".to_owned(),
                Some((module, at)) => function_name(&names, module, at),
            };
            format!("{}/{name}:+{:.2}/{:.2}", SLOT_NAMES[slot as usize], more * 1e3 / hz, other * 1e3 / hz)
        })
        .collect();
    tracing::info!("sixty tail functions: long={} looks={} {}", t.long, seen.len(), said.join(","));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_function_counts_by_the_frame_it_ran_in() {
        let f = Some((0, 0x10));
        let g = Some((1, 0x20));
        // Frames 7 to 10; 9 is long. A look from before the window is left out.
        let seen = [(6, 5, f, 900), (7, 5, f, 30), (8, 5, f, 30), (9, 5, f, 130), (10, 5, f, 30), (9, 2, g, 50), (9, 5, None, 7)];
        let v = functions(&seen, 7, &[false, false, true, false]);
        assert_eq!(v, vec![((5, f), 100.0, 30.0), ((2, g), 50.0, 0.0), ((5, None), 7.0, 0.0)]);
        assert!(functions(&seen, 7, &[false; 4]).is_empty());
    }

    #[test]
    fn a_long_frame_names_what_grew_in_it() {
        let mut frames: Vec<(u32, HashMap<Key, f32>)> =
            (0..20).map(|i| (38_000 + i, HashMap::from([(Key::Cpu(5), 200_000.0), (Key::Tick, 38_000.0)]))).collect();
        assert!(tail(&frames).is_none());
        frames.push((76_000, HashMap::from([(Key::Cpu(5), 200_000.0), (Key::Tick, 38_000.0), (Key::Place(0, 4, 0x9898d), 40_000.0)])));
        let t = tail(&frames).unwrap();
        assert_eq!((t.long, t.worst), (1, 76_000.0));
        let by = |k: Key| t.keys.iter().find(|x| x.0 == k).map(|x| x.2 - x.1).unwrap();
        assert_eq!(by(Key::Place(0, 4, 0x9898d)), 40_000.0);
        assert_eq!(by(Key::Cpu(5)), 0.0);
    }

    /// C3HUNT: the submitting threads' places of the longest frame, and what is left of it, are that frame.
    #[test]
    fn the_longest_frame_is_told_by_the_submitting_threads_places() {
        let own = Role::Submit as u8;
        let place = |name: &str| Key::Zone(own, crate::submitzones::NAMES.iter().position(|n| *n == name).unwrap() as u8);
        let mut frames: Vec<(u32, HashMap<Key, f32>)> = (0..20).map(|_| (38_000, HashMap::from([(place("textures"), 1_000.0)]))).collect();
        frames.push((
            172_000,
            HashMap::from([
                (place("passes"), 99_000.0),
                (place("textures"), 41_000.0),
                (Key::Wait(own), 12_000.0),
                (Key::Zone(Role::Relay as u8, 0), 50_000.0),
                (Key::Cpu(own), 150_000.0),
            ]),
        ));
        assert_eq!(submit_of(&tail(&frames).unwrap()), "passes:99.0,textures:41.0,title_waits:12.0,other:0.0,rest:20.0");
    }

    #[test]
    fn a_counter_taken_meanwhile_begins_again() {
        assert_eq!(grown(Some(10), 25), 15);
        assert_eq!(grown(Some(900), 25), 25);
        assert_eq!(grown(None, 25), 25);
    }

    #[test]
    fn threads_of_a_kind_are_one_group() {
        assert_eq!(group_of("dstorage 12"), "dstorage");
        assert_eq!(group_of("larp-rec-3"), "larp-rec");
        assert_eq!(group_of(""), "unnamed");
    }
}
