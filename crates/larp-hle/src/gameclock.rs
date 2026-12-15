//! Ours (CGBJ, not larp's): a fixed game clock for runs (`VICTORY_CLOCK=HH:MM`,
//! docs/topics/workflow.md "A fixed game clock"). larp has nothing that sets the world's time
//! of day. Hooks through larp's `larp_loader::detour`; every site is checked byte for byte.
//!
//! The world's time of day comes from the save: loading it, the title applies
//! the save's clock record (FUN_142880d50, slot 2 of its vtable at
//! image+0x62fb0c0: hour, minute, second at +8/+0xc/+0x10, then the date, the
//! weather and the rest) through the clock's setter FUN_141ab9b20
//! (docs/topics/title.md "The wall clock"). Every run autosaves (slot
//! `SARC0015`, about a minute after the load), so each run starts where the
//! last one left the world, and the hour drifts from run to run. Run clk1:
//! the PC's wall-clock imports shifted to 17:30 left the world clock at the
//! save's 20:05.
//!
//! With the switch set, our function takes that vtable slot: it writes the set
//! hour and minute (second 0) into the record and calls the title's own, which
//! applies it. The date, the weather and the clock's step are the save's;
//! the clock runs on normally. Unset, or another build: nothing is patched.
//!
//! Runs clk2, core2rq4, core2rec4: the record applied as 17:30, and within
//! 5 s the world clock was the save's time again (20:31 after 20:30:22),
//! through no second load of the record. Only two functions write the world
//! clock besides its minute step: the setter FUN_141ab9b20 (hour, minute,
//! second) and FUN_143013930 (moves it on by hours, minutes, seconds; the
//! time-of-day controller FUN_14334a6f0 uses it to reach a target time). Both
//! are hooked with the switch set: every call within [`WATCH`] of a load is
//! logged with its three callers in the title (the measurement), and within
//! [`HOLD`] of it a call that would move the clock 10 game minutes or more
//! is held (the setter keeps the clock's own time, the move becomes 0). After
//! that the title's time changes go through untouched.
//!
//! `VICTORY_CLOCK_STEPS=60=19:00,105=00:00` (CGBJ C3NORT, with `VICTORY_CLOCK`): the clock changed
//! during the run as the mod menu's time rows change it: the title's setter with that hour and
//! minute, so many seconds after the load's clock was applied, called from the title's own clock
//! update (FUN_1415120b0, once a frame). The mod menu's freeze puts the time it holds back twice a
//! second (runs c3nort36-38), so with steps set far moves are held for the whole run, and a held
//! call never reaches the title's setter: even with the clock's own time that tells the title of a
//! time change.

use std::cell::Cell;
use std::sync::atomic::{AtomicU32, AtomicUsize, Ordering};
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, Instant};

/// The save clock record's vtable slot that applies it (slot 2).
const APPLY_SLOT: usize = 0x62f_b0d0;
/// The title's apply function (1.0.2.1), and its first 16 bytes.
const APPLY_FN: usize = 0x288_0d50;
const APPLY_HEAD: [u8; 16] = [
    0x56, 0x48, 0x83, 0xec, 0x20, 0x48, 0x89, 0xce, 0x44, 0x8b, 0x41, 0x10, 0x8b, 0x49, 0x08, 0x8b,
];
/// In the record: hour, minute, second (u32 each).
const HOUR: usize = 0x8;

/// The title's apply function, once hooked.
static ORIGINAL: AtomicUsize = AtomicUsize::new(0);
/// Loads seen (records applied).
static APPLIED: AtomicU32 = AtomicU32::new(0);

/// The clock's setter (hour, minute, second) and its first whole instructions
/// (`push rsi; push rdi; push rbx; sub rsp, 0x50`).
const SET_FN: usize = 0x1ab_9b20;
const SET_HEAD: [u8; 7] = [0x56, 0x57, 0x53, 0x48, 0x83, 0xec, 0x50];
/// The clock moved on by (hours, minutes, seconds) (`push rsi; push rdi; sub rsp, 0x58`).
const MOVE_FN: usize = 0x301_3930;
const MOVE_HEAD: [u8; 6] = [0x56, 0x57, 0x48, 0x83, 0xec, 0x58];
/// The world clock's hour, minute, second (u32 each).
const WORLD_HOUR: usize = 0xab5_cdd0;
/// The title's clock update, once a frame, a stopped clock too (`push rsi; push rdi; push rbp;
/// push rbx; sub rsp, 0x58`): hooked only with steps set.
const UPDATE_FN: usize = 0x151_20b0;
const UPDATE_HEAD: [u8; 8] = [0x56, 0x57, 0x55, 0x53, 0x48, 0x83, 0xec, 0x58];

/// After a load: how long the setter's and the move's calls are logged, and
/// how long one that would move the clock far is held.
const WATCH: Duration = Duration::from_secs(60);
const HOLD: Duration = Duration::from_secs(30);
/// Game minutes a call must move the clock to be held.
const FAR: u32 = 10;

static IMAGE: AtomicUsize = AtomicUsize::new(0);
static SET_TRAMPOLINE: AtomicUsize = AtomicUsize::new(0);
static MOVE_TRAMPOLINE: AtomicUsize = AtomicUsize::new(0);
static UPDATE_TRAMPOLINE: AtomicUsize = AtomicUsize::new(0);
/// With steps set: the next one, and the setter's and the move's calls held since the load or the
/// step before.
static NEXT_STEP: AtomicUsize = AtomicUsize::new(0);
static HELD: AtomicU32 = AtomicU32::new(0);
/// When the last save's record was applied.
static LOADED_AT: Mutex<Option<Instant>> = Mutex::new(None);

thread_local! {
    /// Inside our apply: the record's own call of the setter.
    static IN_APPLY: Cell<bool> = const { Cell::new(false) };
}

/// Minutes between two times of day, the short way round.
pub(crate) fn gap_minutes(a: (u32, u32), b: (u32, u32)) -> u32 {
    let (a, b) = ((a.0 % 24) * 60 + a.1 % 60, (b.0 % 24) * 60 + b.1 % 60);
    let d = a.abs_diff(b);
    d.min(1440 - d)
}

/// A setter's call `want` while the clock reads `now`, `since` the load (none:
/// no load yet), held for `hold` after it: the arguments to call it with instead, if it is held.
pub(crate) fn hold_set(
    now: (u32, u32, u32),
    want: (u32, u32, u32),
    since: Option<Duration>,
    hold: Duration,
) -> Option<(u32, u32, u32)> {
    let within = since.is_some_and(|s| s < hold);
    (within && gap_minutes((now.0, now.1), (want.0, want.1)) >= FAR).then_some(now)
}

/// A move by (hours, minutes, seconds) `since` the load, held for `hold` after it: whether it is held.
pub(crate) fn hold_move(by: (i32, i32, i32), since: Option<Duration>, hold: Duration) -> bool {
    let minutes = (i64::from(by.0) * 3600 + i64::from(by.1) * 60 + i64::from(by.2)) / 60;
    since.is_some_and(|s| s < hold) && minutes.unsigned_abs() >= u64::from(FAR)
}

/// How long far moves are held after a load: with steps set, the whole run.
fn hold() -> Duration {
    if steps().is_empty() { HOLD } else { Duration::MAX }
}

/// The same for the log.
fn held_for() -> String {
    if steps().is_empty() { format!("{} s", HOLD.as_secs()) } else { "the whole run (VICTORY_CLOCK_STEPS)".into() }
}

/// How long ago the last save's record was applied with the switch set (none: not yet, or unset).
pub(crate) fn since_load() -> Option<Duration> {
    LOADED_AT.lock().unwrap_or_else(|e| e.into_inner()).map(|t| t.elapsed())
}

fn world() -> (u32, u32, u32) {
    let t = (IMAGE.load(Ordering::Relaxed) + WORLD_HOUR) as *const u32;
    // SAFETY: the title's clock statics, inside its image (checked at install).
    unsafe { (t.read_volatile(), t.add(1).read_volatile(), t.add(2).read_volatile()) }
}

/// The first three return addresses in the title (as Ghidra numbers them).
fn callers() -> String {
    use windows_sys::Win32::System::Diagnostics::Debug::RtlCaptureStackBackTrace;
    let base = IMAGE.load(Ordering::Relaxed);
    let mut frames = [std::ptr::null_mut::<core::ffi::c_void>(); 16];
    // SAFETY: room for 16 frames.
    let n = unsafe { RtlCaptureStackBackTrace(1, 16, frames.as_mut_ptr(), std::ptr::null_mut()) } as usize;
    let found: Vec<String> = frames[..n.min(16)]
        .iter()
        .map(|&f| f as usize)
        .filter(|&f| f.wrapping_sub(base) < 0x1000_0000)
        .take(3)
        .map(|f| format!("{:#x}", 0x1_4000_0000 + (f - base)))
        .collect();
    if found.is_empty() { "?".into() } else { found.join(" < ") }
}

/// A held call with steps set: counted, the first since the load or the last step logged, and not
/// to be passed on. False without steps.
fn swallowed(call: std::fmt::Arguments<'_>, now: (u32, u32, u32)) -> bool {
    if steps().is_empty() {
        return false;
    }
    if HELD.fetch_add(1, Ordering::Relaxed) == 0 {
        tracing::info!(
            "clock: {call} (clock {:02}:{:02}:{:02}) from {}: held, as every far one until the next step (VICTORY_CLOCK_STEPS)",
            now.0,
            now.1,
            now.2,
            callers(),
        );
    }
    true
}

/// Ours at the setter's entry.
extern "system" fn set_time(h: u32, m: u32, s: u32) {
    let since = since_load();
    let own = IN_APPLY.with(Cell::get);
    let now = world();
    let held = if own { None } else { hold_set(now, (h, m, s), since, hold()) };
    if held.is_some() && swallowed(format_args!("setter {h:02}:{m:02}:{s:02}"), now) {
        return;
    }
    if let Some(t) = since.filter(|t| *t < WATCH) {
        tracing::info!(
            "clock: setter {h:02}:{m:02}:{s:02} at {:.1} s after the load (clock {:02}:{:02}:{:02}) from {}: {}",
            t.as_secs_f32(),
            now.0,
            now.1,
            now.2,
            callers(),
            if own { "the save's record (ours)" } else if held.is_some() { "held" } else { "passed" },
        );
    }
    let (h, m, s) = held.unwrap_or((h, m, s));
    let f = SET_TRAMPOLINE.load(Ordering::Acquire);
    // SAFETY: the trampoline runs the title's setter.
    unsafe { std::mem::transmute::<usize, extern "system" fn(u32, u32, u32)>(f)(h, m, s) }
}

/// Ours at the move's entry.
extern "system" fn move_time(h: i32, m: i32, s: i32) {
    let since = since_load();
    let held = hold_move((h, m, s), since, hold());
    if held && swallowed(format_args!("move by {h}:{m:02}:{s:02}"), world()) {
        return;
    }
    if let Some(t) = since.filter(|t| *t < WATCH) {
        let now = world();
        tracing::info!(
            "clock: move by {h}:{m:02}:{s:02} at {:.1} s after the load (clock {:02}:{:02}:{:02}) from {}: {}",
            t.as_secs_f32(),
            now.0,
            now.1,
            now.2,
            callers(),
            if held { "held" } else { "passed" },
        );
    }
    let (h, m, s) = if held { (0, 0, 0) } else { (h, m, s) };
    let f = MOVE_TRAMPOLINE.load(Ordering::Acquire);
    // SAFETY: the trampoline runs the title's move.
    unsafe { std::mem::transmute::<usize, extern "system" fn(i32, i32, i32)>(f)(h, m, s) }
}

/// Ours at the clock update's entry (hooked only with steps set).
extern "system" fn update() {
    take_step();
    let f = UPDATE_TRAMPOLINE.load(Ordering::Acquire);
    // SAFETY: the trampoline runs the title's clock update.
    unsafe { std::mem::transmute::<usize, extern "system" fn()>(f)() }
}

/// The next step, if its time has come: the title's setter, as the mod menu's time rows call it.
fn take_step() {
    let Some(since) = since_load() else { return };
    let n = NEXT_STEP.load(Ordering::Relaxed);
    let Some((h, m)) = due(steps(), n, since) else { return };
    let set = SET_TRAMPOLINE.load(Ordering::Acquire);
    if set == 0 {
        return; // not hooked: warned of at the start
    }
    NEXT_STEP.store(n + 1, Ordering::Relaxed);
    let before = world();
    // SAFETY: the trampoline runs the title's setter, on the title's thread that updates the clock.
    unsafe { std::mem::transmute::<usize, extern "system" fn(u32, u32, u32)>(set)(h.into(), m.into(), 0) };
    let after = world();
    tracing::info!(
        "clock: step {} of {} (VICTORY_CLOCK_STEPS) to {h:02}:{m:02} at {:.1} s after the load: \
         clock {:02}:{:02}:{:02} before, {:02}:{:02}:{:02} after; {} far call(s) held before it",
        n + 1,
        steps().len(),
        since.as_secs_f32(),
        before.0,
        before.1,
        before.2,
        after.0,
        after.1,
        after.2,
        HELD.swap(0, Ordering::Relaxed),
    );
}

/// A step: seconds after the load's clock was applied, and the hour and minute to set.
type Step = (u32, (u8, u8));

/// Step `next` of `steps`, if its time has come `since` the load.
pub(crate) fn due(steps: &[Step], next: usize, since: Duration) -> Option<(u8, u8)> {
    steps.get(next).filter(|s| since >= Duration::from_secs(s.0.into())).map(|s| s.1)
}

/// `seconds=HH:MM`, one after another with `,` or `;` between (`Run.ps1 -Extra` splits at `;`),
/// the seconds going up.
pub(crate) fn parse_steps(value: &str) -> Result<Vec<Step>, String> {
    let bad = || format!("VICTORY_CLOCK_STEPS={value:?} is not seconds=HH:MM,seconds=HH:MM with the seconds going up");
    let mut steps: Vec<Step> = Vec::new();
    for step in value.split([',', ';']) {
        let (at, time) = step.split_once('=').ok_or_else(bad)?;
        let at: u32 = at.trim().parse().map_err(|_| bad())?;
        let time = parse(time).map_err(|_| bad())?;
        if steps.last().is_some_and(|last| at <= last.0) {
            return Err(bad());
        }
        steps.push((at, time));
    }
    Ok(steps)
}

/// The steps, read once: none when unset, refused (with a warning) or without `VICTORY_CLOCK`.
fn steps() -> &'static [Step] {
    static SET: LazyLock<Vec<Step>> = LazyLock::new(|| {
        let Some(value) = std::env::var("VICTORY_CLOCK_STEPS").ok().filter(|v| !v.trim().is_empty()) else {
            return Vec::new();
        };
        if wanted().is_none() {
            tracing::warn!("clock: VICTORY_CLOCK_STEPS counts from the clock VICTORY_CLOCK applies at a load, which is not set; no steps");
            return Vec::new();
        }
        parse_steps(&value)
            .map_err(|why| tracing::warn!("clock: {why}; no steps"))
            .unwrap_or_default()
    });
    &SET
}

/// `HH:MM` (or `H:MM`): hours 0-23, minutes 0-59.
pub(crate) fn parse(value: &str) -> Result<(u8, u8), String> {
    let bad = || format!("VICTORY_CLOCK={value:?} is not HH:MM (00:00 to 23:59)");
    let (h, m) = value.trim().split_once(':').ok_or_else(bad)?;
    if h.is_empty() || h.len() > 2 || m.len() != 2 {
        return Err(bad());
    }
    let h: u8 = h.parse().map_err(|_| bad())?;
    let m: u8 = m.parse().map_err(|_| bad())?;
    if h > 23 || m > 59 {
        return Err(bad());
    }
    Ok((h, m))
}

/// The switch, read once: the time asked for, or none (unset, or refused
/// with a warning).
pub(crate) fn wanted() -> Option<(u8, u8)> {
    static SET: LazyLock<Option<(u8, u8)>> = LazyLock::new(|| {
        let value = std::env::var("VICTORY_CLOCK").ok().filter(|v| !v.trim().is_empty())?;
        parse(&value)
            .map_err(|why| tracing::warn!("clock: {why}; the world's time is the save's"))
            .ok()
    });
    *SET
}

/// Writes `set` (second 0) into a save clock record's hour, minute and second;
/// returns what the record held.
///
/// # Safety
/// `record` points to a clock record (at least 0x14 bytes, u32-aligned fields).
pub(crate) unsafe fn rewrite(record: *mut u8, set: (u8, u8)) -> (u32, u32, u32) {
    // SAFETY: the caller's record.
    unsafe {
        let t = record.add(HOUR).cast::<u32>();
        let old = (t.read_unaligned(), t.add(1).read_unaligned(), t.add(2).read_unaligned());
        t.write_unaligned(u32::from(set.0));
        t.add(1).write_unaligned(u32::from(set.1));
        t.add(2).write_unaligned(0);
        old
    }
}

type Apply = unsafe extern "system" fn(*mut u8, usize, usize, usize);

/// Ours in the slot: the set time into the record, then the title's own.
unsafe extern "system" fn apply(record: *mut u8, a: usize, b: usize, c: usize) {
    let ours = wanted().is_some();
    if let Some(set) = wanted() {
        // SAFETY: the title passes its clock record.
        let (h, m, s) = unsafe { rewrite(record, set) };
        let n = APPLIED.fetch_add(1, Ordering::Relaxed) + 1;
        tracing::info!(
            "clock: the save's world clock {h:02}:{m:02}:{s:02} applied as {:02}:{:02}:00 (VICTORY_CLOCK, load {n}); \
             far moves of the clock held for {}",
            set.0,
            set.1,
            held_for()
        );
        *LOADED_AT.lock().unwrap_or_else(|e| e.into_inner()) = Some(Instant::now());
        // The steps count from this load (after its time is in: none is due yet).
        NEXT_STEP.store(0, Ordering::Relaxed);
        HELD.store(0, Ordering::Relaxed);
        IN_APPLY.with(|c| c.set(true));
    }
    let original = ORIGINAL.load(Ordering::Acquire);
    // SAFETY: the title's apply function, its slot's value before ours.
    unsafe { std::mem::transmute::<usize, Apply>(original)(record, a, b, c) };
    if ours {
        IN_APPLY.with(|c| c.set(false));
    }
}

/// Puts `ours` into the pointer slot at `slot` if it holds `expected`.
///
/// # Safety
/// `slot` is a writable, aligned pointer slot.
pub(crate) unsafe fn swap_slot(slot: *mut usize, expected: usize, ours: usize) -> Result<(), &'static str> {
    // SAFETY: the caller's slot.
    unsafe {
        if slot.read_volatile() != expected {
            return Err("the slot does not hold the title's apply function");
        }
        slot.write_volatile(ours);
    }
    Ok(())
}

/// With the switch set: the save clock record's apply hooked in the title's
/// image at `base` (before it runs), and the start line.
pub fn install(base: usize) {
    use windows_sys::Win32::System::Memory::{PAGE_READWRITE, VirtualProtect};
    let steps = steps(); // warns of steps without VICTORY_CLOCK
    let Some(set) = wanted() else { return };
    // SAFETY: the mapped image's PE headers.
    let size = unsafe {
        let pe = base + (base as *const u8).add(0x3c).cast::<u32>().read_unaligned() as usize;
        (pe as *const u8).add(0x50).cast::<u32>().read_unaligned() as usize
    };
    let result = (|| {
        if APPLY_SLOT + 8 > size {
            return Err("the image is smaller than 1.0.2.1's");
        }
        // SAFETY: inside the image.
        let head = unsafe { std::slice::from_raw_parts((base + APPLY_FN) as *const u8, APPLY_HEAD.len()) };
        if head != APPLY_HEAD {
            return Err("the save clock's apply function is not 1.0.2.1's");
        }
        ORIGINAL.store(base + APPLY_FN, Ordering::Release);
        let slot = (base + APPLY_SLOT) as *mut usize;
        // SAFETY: the title's read-only vtable (nothing of the title runs yet),
        // made writable for the slot and put back.
        unsafe {
            let mut old = 0;
            if VirtualProtect(slot.cast(), 8, PAGE_READWRITE, &mut old) == 0 {
                return Err("the vtable could not be written");
            }
            let swapped = swap_slot(slot, base + APPLY_FN, apply as *const () as usize);
            VirtualProtect(slot.cast(), 8, old, &mut old);
            swapped?;
        }
        if WORLD_HOUR + 12 > size {
            return Err("the image is smaller than 1.0.2.1's");
        }
        IMAGE.store(base, Ordering::Relaxed);
        // SAFETY: the title's code (its first whole instructions, no relative branch, as the
        // retail build's disassembly shows); nothing of it runs yet.
        if let Err(e) = unsafe { larp_loader::detour(base + SET_FN, &SET_HEAD, &[], set_time as *const () as usize, &SET_TRAMPOLINE) } {
            tracing::warn!(error = %e, "clock: the clock's setter is not hooked");
        }
        // SAFETY: as above.
        if let Err(e) = unsafe { larp_loader::detour(base + MOVE_FN, &MOVE_HEAD, &[], move_time as *const () as usize, &MOVE_TRAMPOLINE) } {
            tracing::warn!(error = %e, "clock: the clock's move is not hooked");
        }
        if !steps.is_empty() {
            // SAFETY: as above.
            match unsafe { larp_loader::detour(base + UPDATE_FN, &UPDATE_HEAD, &[], update as *const () as usize, &UPDATE_TRAMPOLINE) } {
                Ok(()) => tracing::info!(
                    "clock: VICTORY_CLOCK_STEPS: {} step(s) (seconds after a load, hour and minute): {steps:?}",
                    steps.len()
                ),
                Err(e) => tracing::warn!(error = %e, "clock: the clock's update is not hooked; no VICTORY_CLOCK_STEPS"),
            }
        }
        Ok(())
    })();
    match result {
        Ok(()) => tracing::info!(
            "clock: VICTORY_CLOCK={:02}:{:02}: a loaded save's world clock is applied as {:02}:{:02}:00 \
             (the save clock record's apply, image+{APPLY_FN:#x}, hooked); for {} after a load the clock's \
             setter (hooked: {}) and move (hooked: {}) may not move it {FAR} game minutes or more; calls logged for {} s",
            set.0,
            set.1,
            set.0,
            set.1,
            held_for(),
            SET_TRAMPOLINE.load(Ordering::Relaxed) != 0,
            MOVE_TRAMPOLINE.load(Ordering::Relaxed) != 0,
            WATCH.as_secs()
        ),
        Err(why) => tracing::warn!(why, "clock: VICTORY_CLOCK not applied; the world's time is the save's"),
    }
}


#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clock_parses_hh_mm_and_refuses_the_rest() {
        assert_eq!(parse("17:30"), Ok((17, 30)));
        assert_eq!(parse("7:05"), Ok((7, 5)));
        assert_eq!(parse(" 00:00 "), Ok((0, 0)));
        assert_eq!(parse("23:59"), Ok((23, 59)));
        for bad in ["24:00", "12:60", "1730", "17:3", "17:300", ":30", "ab:cd", "-1:30", "17:30:00", ""] {
            let why = parse(bad).unwrap_err();
            assert!(why.contains("VICTORY_CLOCK") && why.contains("HH:MM"), "{bad}: {why}");
        }
    }

    #[test]
    fn clock_hold_stops_far_moves_only_soon_after_the_load() {
        let soon = Some(Duration::from_secs(5));
        let late = Some(Duration::from_secs(31));
        assert_eq!(gap_minutes((17, 30), (20, 30)), 180);
        assert_eq!(gap_minutes((23, 55), (0, 5)), 10);
        assert_eq!(gap_minutes((17, 30), (17, 39)), 9);
        // clk2: the save's time again 5 s after the load: held at the clock's own.
        assert_eq!(hold_set((17, 30, 40), (20, 30, 22), soon, HOLD), Some((17, 30, 40)));
        // A near time, a call after the hold, or before any load: passed.
        assert_eq!(hold_set((17, 30, 40), (17, 35, 0), soon, HOLD), None);
        assert_eq!(hold_set((17, 30, 40), (20, 30, 22), late, HOLD), None);
        assert_eq!(hold_set((17, 30, 40), (20, 30, 22), None, HOLD), None);
        // Moves: three hours on is held, a minute or one after the hold is not.
        assert!(hold_move((3, 0, 0), soon, HOLD));
        assert!(hold_move((0, 0, 600), soon, HOLD));
        assert!(!hold_move((0, 1, 0), soon, HOLD));
        assert!(!hold_move((3, 0, 0), late, HOLD));
        assert!(!hold_move((3, 0, 0), None, HOLD));
    }

    #[test]
    fn clock_steps_parse_and_refuse_the_rest() {
        let want = vec![(60, (19, 0)), (105, (0, 0))];
        // `;` or `,` between (Run.ps1's -Extra takes `;` for itself).
        assert_eq!(parse_steps("60=19:00;105=00:00"), Ok(want.clone()));
        assert_eq!(parse_steps(" 60 = 19:00 , 105=0:00 "), Ok(want));
        assert_eq!(parse_steps("0=7:05"), Ok(vec![(0, (7, 5))]));
        for bad in ["", "60", "19:00", "60=", "=19:00", "60=24:00", "60=1900", "-1=19:00", "1.5=19:00", "60=19:00,", "60=19:00;60=00:00", "105=00:00;60=19:00"] {
            let why = parse_steps(bad).unwrap_err();
            assert!(why.contains("VICTORY_CLOCK_STEPS") && why.contains("HH:MM"), "{bad}: {why}");
        }
    }

    #[test]
    fn clock_steps_come_once_each_at_their_time() {
        let steps = parse_steps("60=19:00,105=00:00").unwrap();
        let at = |s: f32| Duration::from_secs_f32(s);
        assert_eq!(due(&steps, 0, at(59.9)), None);
        assert_eq!(due(&steps, 0, at(60.0)), Some((19, 0)));
        // The first taken: the second not before its own time, then nothing more.
        assert_eq!(due(&steps, 1, at(60.1)), None);
        assert_eq!(due(&steps, 1, at(105.5)), Some((0, 0)));
        assert_eq!(due(&steps, 2, at(500.0)), None);
        assert_eq!(due(&[], 0, at(500.0)), None);
        // The mod menu's freeze putting its 12:04 back long after the load: held with steps, at
        // the step's time; the same call without steps passes.
        let late = Some(at(70.0));
        assert_eq!(hold_set((19, 0, 0), (12, 4, 0), late, Duration::MAX), Some((19, 0, 0)));
        assert_eq!(hold_set((19, 0, 0), (12, 4, 0), late, HOLD), None);
        assert!(hold_move((7, 0, 0), late, Duration::MAX));
    }

    /// A save clock record as FUN_142880cb0 fills it: hour, minute, second at
    /// +8, then day, month, year, minute length.
    fn record(h: u32, m: u32, s: u32) -> [u32; 16] {
        let mut r = [0u32; 16];
        r[2..9].copy_from_slice(&[h, m, s, 2, 11, 2026, 5000]);
        r
    }

    #[test]
    fn clock_rewrites_only_the_records_time() {
        let mut r = record(20, 5, 12);
        // SAFETY: a record-sized buffer.
        let old = unsafe { rewrite(r.as_mut_ptr().cast(), (17, 30)) };
        assert_eq!(old, (20, 5, 12));
        assert_eq!(r[2..5], [17, 30, 0]);
        // Date, minute length and the rest are the save's.
        assert_eq!(r[5..9], [2, 11, 2026, 5000]);
        assert_eq!(r[0..2], [0, 0]);
        assert!(r[9..].iter().all(|&v| v == 0));
    }

    static SEEN: std::sync::Mutex<Vec<[u32; 3]>> = std::sync::Mutex::new(Vec::new());

    unsafe extern "system" fn title_apply(record: *mut u8, _: usize, _: usize, _: usize) {
        // SAFETY: the test's record.
        let t = unsafe { std::slice::from_raw_parts(record.add(HOUR).cast::<u32>(), 3) };
        SEEN.lock().unwrap().push([t[0], t[1], t[2]]);
    }

    #[test]
    fn clock_hook_takes_the_slot_and_the_title_applies_the_set_time() {
        // A vtable like the title's: slot 2 holds the apply function.
        let title = title_apply as *const () as usize;
        let mut vtable = [1usize, 2, title, 4];
        // A slot holding anything else is left alone.
        // SAFETY: our own array.
        assert!(unsafe { swap_slot(&mut vtable[1], title, apply as *const () as usize) }.is_err());
        assert_eq!(vtable[1], 2);
        // SAFETY: our own array.
        unsafe { swap_slot(&mut vtable[2], title, apply as *const () as usize) }.unwrap();
        assert_eq!(vtable[2], apply as *const () as usize);
        ORIGINAL.store(title, Ordering::Release);
        // The title calls through the slot: with the switch unset (tests) the
        // save's time goes through unchanged...
        let mut r = record(20, 5, 12);
        // SAFETY: the slot holds `apply`; a record-sized buffer.
        unsafe { std::mem::transmute::<usize, Apply>(vtable[2])(r.as_mut_ptr().cast(), 0, 0, 0) };
        let set = wanted();
        let mut seen = SEEN.lock().unwrap().clone();
        match set {
            None => assert_eq!(seen.pop(), Some([20, 5, 12])),
            Some((h, m)) => assert_eq!(seen.pop(), Some([u32::from(h), u32::from(m), 0])),
        }
        // ...and the rewrite the hook makes with it set is what the title applies.
        let mut r = record(20, 5, 12);
        // SAFETY: a record-sized buffer.
        unsafe { rewrite(r.as_mut_ptr().cast(), (17, 30)) };
        // SAFETY: as above.
        unsafe { title_apply(r.as_mut_ptr().cast(), 0, 0, 0) };
        assert_eq!(SEEN.lock().unwrap().last(), Some(&[17, 30, 0]));
    }
}
