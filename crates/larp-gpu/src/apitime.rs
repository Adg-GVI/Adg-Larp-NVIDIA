//! C3MAP: every call of the title's into the layer (each `extern
//! "system" fn` larp gives it), timed by name and thread with `LARP_SIXTY`
//! on, and each call a `crate::defer` companion runs; summed by the thread's
//! role every 5 s (`apitime: ...`, docs/topics/core3-sixty.md "The frame's
//! map"). A call inside another one counts in the outer one only. Off
//! (without `LARP_SIXTY`, or with `LARP_APITIME=0`), a call costs one load.

use std::cell::Cell;
use std::collections::HashMap;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU8, AtomicU64, AtomicUsize, Ordering::Acquire, Ordering::Relaxed, Ordering::Release};

/// Names a thread's table holds; past them a call counts as `other`.
const SLOTS: usize = 256;

struct Slot {
    name: AtomicUsize,
    len: AtomicUsize,
    n: AtomicU64,
    cycles: AtomicU64,
    most: AtomicU64,
}

/// One thread's sums; written by that thread only, taken by the line.
struct Table {
    tid: u32,
    slots: [Slot; SLOTS],
    other_n: AtomicU64,
    other_cycles: AtomicU64,
}

static TABLES: Mutex<Vec<&'static Table>> = Mutex::new(Vec::new());
/// Threads with a table at most (each table is leaked: about 10 KB).
const TABLES_MOST: usize = 1024;
/// 0 not read yet, 1 off, 2 on.
static STATE: AtomicU8 = AtomicU8::new(0);

thread_local! {
    static MINE: Cell<Option<&'static Table>> = const { Cell::new(None) };
    static DEPTH: Cell<u32> = const { Cell::new(0) };
}

fn enabled() -> bool {
    match STATE.load(Relaxed) {
        2 => true,
        1 => false,
        _ => {
            let on = std::env::var("LARP_SIXTY").ok().and_then(|v| v.trim().parse::<u8>().ok()).unwrap_or(0) > 0
                // C4STEPS: off for a comparison of cuts that save calls (a timed call costs some 50 ns more).
                && std::env::var("LARP_APITIME").map_or(true, |v| v.trim() != "0");
            STATE.store(if on { 2 } else { 1 }, Relaxed);
            on
        }
    }
}

fn tsc() -> u64 {
    // SAFETY: rdtsc has no preconditions.
    unsafe { core::arch::x86_64::_rdtsc() }
}

/// A call being timed, until the guard goes.
pub(crate) struct Api {
    t0: u64,
    name: &'static str,
    /// 0 not timed, 1 inside another call (depth only), 2 timed.
    mode: u8,
}

/// The title's call `name` (`<file>::<fn>`) begins.
#[inline]
pub(crate) fn enter(name: &'static str) -> Api {
    if !enabled() {
        return Api { t0: 0, name, mode: 0 };
    }
    let depth = DEPTH.get();
    DEPTH.set(depth + 1);
    if depth > 0 {
        return Api { t0: 0, name, mode: 1 };
    }
    Api { t0: tsc(), name, mode: 2 }
}

impl Drop for Api {
    fn drop(&mut self) {
        if self.mode == 0 {
            return;
        }
        DEPTH.set(DEPTH.get().saturating_sub(1));
        if self.mode == 2 {
            record(self.name.as_ptr() as usize, self.name.len(), tsc().wrapping_sub(self.t0));
        }
    }
}

/// A call a companion ran (`crate::defer`), `name` its closure's type name.
pub(crate) fn companion_call(name: usize, len: usize, cycles: u64) {
    if enabled() && name != 0 {
        record(name, len, cycles);
    }
}

fn table() -> Option<&'static Table> {
    if let Some(t) = MINE.get() {
        return Some(t);
    }
    let mut all = TABLES.lock().unwrap_or_else(|e| e.into_inner());
    if all.len() >= TABLES_MOST {
        return None;
    }
    // SAFETY: plain query.
    let tid = unsafe { windows_sys::Win32::System::Threading::GetCurrentThreadId() };
    let t: &'static Table = Box::leak(Box::new(Table {
        tid,
        slots: std::array::from_fn(|_| Slot {
            name: AtomicUsize::new(0),
            len: AtomicUsize::new(0),
            n: AtomicU64::new(0),
            cycles: AtomicU64::new(0),
            most: AtomicU64::new(0),
        }),
        other_n: AtomicU64::new(0),
        other_cycles: AtomicU64::new(0),
    }));
    all.push(t);
    MINE.set(Some(t));
    Some(t)
}

fn record(name: usize, len: usize, cycles: u64) {
    let Some(t) = table() else { return };
    let mut i = (name >> 3).wrapping_mul(0x9E37_79B9_7F4A_7C15) >> 56;
    for _ in 0..SLOTS {
        let s = &t.slots[i % SLOTS];
        let held = s.name.load(Relaxed);
        if held == name || held == 0 {
            if held == 0 {
                // Only this thread writes its keys: the length first, then
                // the name the line looks for.
                s.len.store(len, Relaxed);
                s.name.store(name, Release);
            }
            s.n.fetch_add(1, Relaxed);
            s.cycles.fetch_add(cycles, Relaxed);
            s.most.fetch_max(cycles, Relaxed);
            return;
        }
        i += 1;
    }
    t.other_n.fetch_add(1, Relaxed);
    t.other_cycles.fetch_add(cycles, Relaxed);
}

fn name_of(name: usize, len: usize) -> String {
    // SAFETY: a `&'static str` (a literal or a `type_name`) its caller gave
    // with its length.
    let text = unsafe { std::str::from_utf8_unchecked(std::slice::from_raw_parts(name as *const u8, len)) };
    if text.contains("{{closure}}") || text.contains('<') { format!("q:{}", crate::defer::short_name(text)) } else { text.to_owned() }
}

/// Every 5 s, per frame and role: the threads with calls, their calls' ms
/// and count, then the heaviest names as `name:ms/n/avg us/most ms`
/// (`apitime: role=...`). The names' sums are the role's sum (`check=`).
pub(crate) fn line(frames: f64) {
    if !enabled() || frames <= 0.0 {
        return;
    }
    let per_us = crate::sixty::cycles_per_us();
    if per_us <= 0.0 {
        return;
    }
    let tables: Vec<&'static Table> = TABLES.lock().unwrap_or_else(|e| e.into_inner()).clone();
    // role -> (threads, by name: (n, cycles, most))
    let mut by_role: HashMap<&'static str, (u32, HashMap<String, (u64, u64, u64)>)> = HashMap::new();
    for t in tables {
        let mut sums: Vec<(String, u64, u64, u64)> = Vec::new();
        for s in &t.slots {
            let name = s.name.load(Acquire);
            if name == 0 {
                continue;
            }
            let n = s.n.swap(0, Relaxed);
            if n == 0 {
                continue;
            }
            let (cycles, most) = (s.cycles.swap(0, Relaxed), s.most.swap(0, Relaxed));
            sums.push((name_of(name, s.len.load(Relaxed)), n, cycles, most));
        }
        let other_n = t.other_n.swap(0, Relaxed);
        if other_n > 0 {
            sums.push(("other".to_owned(), other_n, t.other_cycles.swap(0, Relaxed), 0));
        }
        if sums.is_empty() {
            continue;
        }
        let role = crate::sixty::role_label(t.tid);
        let entry = by_role.entry(role).or_default();
        entry.0 += 1;
        for (name, n, cycles, most) in sums {
            let e = entry.1.entry(name).or_default();
            e.0 += n;
            e.1 += cycles;
            e.2 = e.2.max(most);
        }
    }
    let mut roles: Vec<_> = by_role.into_iter().collect();
    roles.sort_by_key(|r| std::cmp::Reverse(r.1.1.values().map(|v| v.1).sum::<u64>()));
    for (role, (threads, names)) in roles {
        let total_cycles: u64 = names.values().map(|v| v.1).sum();
        let total_n: u64 = names.values().map(|v| v.0).sum();
        let ms = total_cycles as f64 / per_us / 1e3 / frames;
        if ms < 0.05 {
            continue;
        }
        let mut names: Vec<_> = names.into_iter().collect();
        names.sort_by_key(|v| std::cmp::Reverse(v.1.1));
        let shown: Vec<String> = names
            .iter()
            .take(16)
            .map(|(name, (n, cycles, most))| {
                format!(
                    "{name}:{:.2}/{:.1}/{:.1}/{:.1}",
                    *cycles as f64 / per_us / 1e3 / frames,
                    *n as f64 / frames,
                    *cycles as f64 / per_us / (*n).max(1) as f64,
                    *most as f64 / per_us / 1e3
                )
            })
            .collect();
        let check: f64 = names.iter().map(|v| v.1.1 as f64).sum::<f64>() / per_us / 1e3 / frames;
        tracing::info!(
            "apitime: role={role} threads={threads} ms={ms:.2} n={:.0} names={} check={check:.2} | {}",
            total_n as f64 / frames,
            names.len(),
            shown.join(",")
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Calls are summed by name on their thread; a call inside another
    /// counts in the outer one only; the line takes the sums.
    #[test]
    fn calls_sum_by_name_and_nested_count_once() {
        STATE.store(2, Relaxed);
        for _ in 0..3 {
            let _outer = enter("test::outer");
            let _inner = enter("test::inner");
        }
        let t = MINE.get().expect("a table");
        let find = |name: &str| t.slots.iter().find(|s| s.name.load(Relaxed) == name.as_ptr() as usize).map(|s| s.n.load(Relaxed));
        assert_eq!(find("test::outer"), Some(3));
        assert_eq!(find("test::inner"), None);
        assert_eq!(DEPTH.get(), 0);
    }
}
