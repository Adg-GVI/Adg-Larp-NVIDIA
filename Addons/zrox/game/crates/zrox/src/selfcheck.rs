//! The self-check: every place of the game's code or data, and every import slot, a mod changes,
//! with the bytes it held before and the bytes the mod put there. After Unload, after "Reset
//! everything" (the places Reset puts back) and at the start (what an earlier copy left), the live
//! bytes are compared and one line is logged for each:
//! `selfcheck: <name> ok | STILL OURS | CHANGED BY SOMEONE ELSE <hex>`, then a summary.
//!
//! Places come in three kinds:
//! - known: a place of the game's code whose stock bytes are known from the start (a call the mod
//!   redirects); anything else there that leads into a page of a Z-ROX copy (its pages start with
//!   "ZRX") is "ours", anything else "someone else's";
//! - recorded: a place whose bytes are only known when the mod changes it (an import slot, a data
//!   byte): the bytes before and the mod's bytes are taken then;
//! - probes: a question asked at check time (a movie of ours still in the game's draw list).

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use core::cell::UnsafeCell;
use core::sync::atomic::{AtomicBool, Ordering};

/// A small spin lock (the table is touched a few times a session; no OS call, so it works in the
/// unit tests too).
struct Mutex<T> {
    busy: AtomicBool,
    value: UnsafeCell<T>,
}

unsafe impl<T: Send> Sync for Mutex<T> {}

struct Guard<'a, T>(&'a Mutex<T>);

impl<T> Mutex<T> {
    const fn new(v: T) -> Self {
        Mutex { busy: AtomicBool::new(false), value: UnsafeCell::new(v) }
    }
    fn lock(&self) -> Guard<'_, T> {
        while self.busy.swap(true, Ordering::Acquire) {
            core::hint::spin_loop();
        }
        Guard(self)
    }
}

impl<T> core::ops::Deref for Guard<'_, T> {
    type Target = T;
    fn deref(&self) -> &T {
        // SAFETY: the lock is held.
        unsafe { &*self.0.value.get() }
    }
}

impl<T> core::ops::DerefMut for Guard<'_, T> {
    fn deref_mut(&mut self) -> &mut T {
        // SAFETY: the lock is held.
        unsafe { &mut *self.0.value.get() }
    }
}

impl<T> Drop for Guard<'_, T> {
    fn drop(&mut self) {
        self.0.busy.store(false, Ordering::Release);
    }
}

/// When a check runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum When {
    /// The mod has just started: what an earlier copy left (known places and probes only).
    Start,
    /// "Reset everything": the places Reset puts back.
    Reset,
    /// Unload: everything.
    Unload,
}

impl When {
    fn text(self) -> &'static str {
        match self {
            When::Start => "at the start",
            When::Reset => "after Reset everything",
            When::Unload => "after Unload",
        }
    }
}

/// What a place holds now.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Verdict {
    /// What it held before the mod changed it.
    Ok,
    /// Still the mod's bytes.
    StillOurs,
    /// Neither: someone else changed it since (the live bytes).
    Changed(Vec<u8>),
}

struct Entry {
    name: String,
    at: usize,
    original: Vec<u8>,
    /// The mod's bytes; empty for a known place (anything leading into a Z-ROX page is ours).
    ours: Vec<u8>,
    /// Reset everything puts it back.
    reset: bool,
    /// Its stock bytes are known from the start (checked at the start too).
    known: bool,
}

struct Probe {
    name: &'static str,
    /// `None`: nothing of ours left; `Some(what)`: still ours.
    ask: fn() -> Option<String>,
    reset: bool,
    start: bool,
}

static TABLE: Mutex<Vec<Entry>> = Mutex::new(Vec::new());
static PROBES: Mutex<Vec<Probe>> = Mutex::new(Vec::new());

/// The verdict for live bytes (pure, for the tests): `marked` says whether the live bytes lead into
/// a Z-ROX page (asked only for a known place, whose `ours` is empty).
pub fn verdict(live: &[u8], original: &[u8], ours: &[u8], marked: bool) -> Verdict {
    if live == original {
        Verdict::Ok
    } else if (!ours.is_empty() && live == ours) || (ours.is_empty() && marked) {
        Verdict::StillOurs
    } else {
        Verdict::Changed(live.to_vec())
    }
}

/// Where the bytes at `at` lead: a `call`/`jmp rel32`, or an 8-byte pointer (an import slot).
pub fn leads_to(at: usize, live: &[u8]) -> Option<usize> {
    if live.len() >= 5 && (live[0] == 0xE8 || live[0] == 0xE9) {
        let rel = i32::from_le_bytes([live[1], live[2], live[3], live[4]]);
        return Some((at + 5).wrapping_add(rel as isize as usize));
    }
    (live.len() == 8).then(|| u64::from_le_bytes(live.try_into().unwrap_or([0; 8])) as usize)
}

/// Whether `to` is in a page of a Z-ROX copy (its stub pages start with "ZRX").
fn marked_page(to: usize) -> bool {
    let page = to & !0xFFF;
    if page < 0x10000 {
        return false;
    }
    match zrox_rt::sys::query(page) {
        // SAFETY: a committed, readable page.
        Some(r) if r.readable() => unsafe { core::slice::from_raw_parts(page as *const u8, 3) == b"ZRX" },
        _ => false,
    }
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

/// The live bytes at `at` (`None` when the memory is not readable now).
fn live(at: usize, len: usize) -> Option<Vec<u8>> {
    let r = zrox_rt::sys::query(at)?;
    if !r.readable() || at + len > r.base + r.size {
        return None;
    }
    // SAFETY: readable memory, checked just now.
    Some((0..len).map(|i| unsafe { core::ptr::read_volatile((at + i) as *const u8) }).collect())
}

/// A place the mod changes now: the bytes it held (kept from the first time) and the mod's bytes.
pub fn record(name: &str, at: usize, original: &[u8], ours: &[u8], reset: bool) {
    if at == 0 {
        return;
    }
    let mut t = TABLE.lock();
    if let Some(e) = t.iter_mut().find(|e| e.at == at && e.original.len() == original.len()) {
        if !e.known {
            e.ours = ours.to_vec();
        }
        return;
    }
    t.push(Entry { name: name.into(), at, original: original.to_vec(), ours: ours.to_vec(), reset, known: false });
}

/// A place of the game's code with known stock bytes (checked at the start too).
pub fn known(name: &str, at: usize, stock: &[u8], reset: bool) {
    if at == 0 || stock.is_empty() {
        return;
    }
    let mut t = TABLE.lock();
    if t.iter().any(|e| e.at == at) {
        return;
    }
    t.push(Entry { name: name.into(), at, original: stock.to_vec(), ours: Vec::new(), reset, known: true });
}

/// A question asked at check time: `ask` answers `Some(what)` while something of ours is left.
pub fn probe(name: &'static str, ask: fn() -> Option<String>, reset: bool, start: bool) {
    let mut p = PROBES.lock();
    if !p.iter().any(|x| x.name == name) {
        p.push(Probe { name, ask, reset, start });
    }
}

/// The names of the places in the table now (for the tests and the log).
pub fn names() -> Vec<String> {
    TABLE.lock().iter().map(|e| e.name.clone()).chain(PROBES.lock().iter().map(|p| String::from(p.name))).collect()
}

/// Compares every place that matters `when` and logs one line each, then a summary. Returns
/// (places checked, still ours, changed by someone else).
pub fn run(when: When) -> (usize, usize, usize) {
    let (mut n, mut ours, mut other) = (0, 0, 0);
    let mut lines: Vec<String> = Vec::new();
    {
        let t = TABLE.lock();
        for e in t.iter() {
            let wanted = match when {
                When::Start => e.known,
                When::Reset => e.reset,
                When::Unload => true,
            };
            if !wanted {
                continue;
            }
            n += 1;
            let Some(now) = live(e.at, e.original.len()) else {
                lines.push(format!("selfcheck: {} not readable now", e.name));
                continue;
            };
            let marked = e.ours.is_empty() && leads_to(e.at, &now).is_some_and(marked_page);
            match verdict(&now, &e.original, &e.ours, marked) {
                Verdict::Ok => lines.push(format!("selfcheck: {} ok", e.name)),
                Verdict::StillOurs => {
                    ours += 1;
                    lines.push(format!("selfcheck: {} STILL OURS", e.name));
                }
                Verdict::Changed(b) => {
                    other += 1;
                    lines.push(format!("selfcheck: {} CHANGED BY SOMEONE ELSE {}", e.name, hex(&b)));
                }
            }
        }
    }
    let probes: Vec<(&'static str, fn() -> Option<String>)> = PROBES
        .lock()
        .iter()
        .filter(|p| match when {
            When::Start => p.start,
            When::Reset => p.reset,
            When::Unload => true,
        })
        .map(|p| (p.name, p.ask))
        .collect();
    for (name, ask) in probes {
        n += 1;
        match ask() {
            None => lines.push(format!("selfcheck: {name} ok")),
            Some(what) => {
                ours += 1;
                lines.push(format!("selfcheck: {name} STILL OURS ({what})"));
            }
        }
    }
    for l in &lines {
        crate::log!("{l}");
    }
    if ours == 0 && other == 0 {
        crate::log!("selfcheck: {n} sites, all put back ({})", when.text());
    } else {
        crate::log!("selfcheck: {n} sites, {ours} left ours, {other} changed by someone else ({})", when.text());
    }
    (n, ours, other)
}

/// The library's own places, registered once the mod runs: the pad update's calls (input gate), the
/// black bars' instruction, and the probes for the menu's movies (`alone`: this is the one mod in the
/// game; another linked mod's movies have no name either) and the cursor filter.
pub(crate) fn register_library(alone: bool) {
    let base = crate::hooks::game_base();
    if base != 0 {
        for (name, rva, stock) in library_sites() {
            known(&name, base + rva as usize, &stock, rva == crate::hud::BARS_SITE);
        }
    }
    if alone {
        probe("our movies in the game's draw list", movies_left, false, true);
    }
    probe("cursor filter import slots", cursor_left, false, true);
    probe("menu panel at its own place", panel_left, false, true);
}

fn panel_left() -> Option<String> {
    crate::runtime::panel_moved().then(|| alloc::string::String::from("the menu movie is still moved to the middle"))
}

/// The library's known places: (name, RVA, stock bytes).
pub fn library_sites() -> Vec<(String, u32, Vec<u8>)> {
    let mut v: Vec<(String, u32, Vec<u8>)> = crate::input_gate::stock_calls()
        .into_iter()
        .enumerate()
        .map(|(i, (rva, bytes))| (format!("input gate call {} {rva:#010x}", i + 1), rva, bytes.to_vec()))
        .collect();
    v.push((format!("black bars {:#010x}", crate::hud::BARS_SITE), crate::hud::BARS_SITE, crate::hud::BARS_GAME.to_vec()));
    v
}

fn movies_left() -> Option<String> {
    let n = zrox_rt::ui::unnamed_movies();
    (n > 0).then(|| format!("{n} unnamed movie component(s) still drawn"))
}

fn cursor_left() -> Option<String> {
    let n = crate::cursor_filter::still_filtered();
    (n > 0).then(|| format!("{n} slot(s) still go through a cursor filter"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn verdicts() {
        let stock = [0xE8, 1, 2, 3, 4];
        let ours = [0xE8, 9, 9, 9, 9];
        assert_eq!(verdict(&stock, &stock, &ours, false), Verdict::Ok);
        assert_eq!(verdict(&ours, &stock, &ours, false), Verdict::StillOurs);
        assert_eq!(verdict(&[0xE9, 0, 0, 0, 0], &stock, &ours, true), Verdict::Changed(alloc::vec![0xE9, 0, 0, 0, 0]), "a recorded place: only our exact bytes are ours");
        // A known place: anything leading into a Z-ROX page is ours.
        assert_eq!(verdict(&ours, &stock, &[], true), Verdict::StillOurs);
        assert_eq!(verdict(&ours, &stock, &[], false), Verdict::Changed(ours.to_vec()));
        assert_eq!(hex(&[0xe8, 0x0b, 0xff]), "e80bff");
    }

    #[test]
    fn where_bytes_lead() {
        assert_eq!(leads_to(0x1000, &[0xE8, 0xFB, 0x0F, 0, 0]), Some(0x2000));
        assert_eq!(leads_to(0x2000, &[0xE9, 0xFB, 0xEF, 0xFF, 0xFF]), Some(0x1000));
        assert_eq!(leads_to(0, &0x7FF0_1234_5000u64.to_le_bytes()), Some(0x7FF0_1234_5000));
        assert_eq!(leads_to(0, &[0xC5, 0xE8, 0x59, 0xC0]), None);
        assert_eq!(leads_to(0, &[0xFF]), None);
    }

    #[test]
    fn the_library_lists_every_input_gate_call_and_the_bars() {
        let sites = library_sites();
        let calls = crate::input_gate::stock_calls();
        assert_eq!(calls.len(), 17);
        for (rva, bytes) in calls {
            assert!(sites.iter().any(|(_, r, b)| *r == rva && *b == bytes.to_vec()), "{rva:#x}");
            assert_eq!(bytes[0], 0xE8);
        }
        assert!(sites.iter().any(|(_, r, b)| *r == crate::hud::BARS_SITE && *b == crate::hud::BARS_GAME.to_vec()));
        let mut rvas: Vec<u32> = sites.iter().map(|s| s.1).collect();
        rvas.sort();
        rvas.dedup();
        assert_eq!(rvas.len(), sites.len(), "each place once");
    }

    #[test]
    fn records_keep_the_first_original_and_names_are_listed() {
        record("test slot", 0x1234_5678, &[1, 2], &[3, 4], true);
        record("test slot", 0x1234_5678, &[9, 9], &[5, 6], true);
        {
            let t = TABLE.lock();
            let e = t.iter().find(|e| e.at == 0x1234_5678).unwrap();
            assert_eq!((e.original.clone(), e.ours.clone()), (alloc::vec![1, 2], alloc::vec![5, 6]));
        }
        record("nothing", 0, &[1], &[2], true);
        assert!(names().iter().any(|n| n == "test slot") && !names().iter().any(|n| n == "nothing"));
    }
}
