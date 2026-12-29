//! C3LMB: `LARP_ITEMS=<file>` (with `LARP_SIXTY` 1 or 2): every item
//! the title records, one line each: when, which draw list, its draws,
//! dispatches and time; and every present. A long frame's draws are then its
//! lists' own, not a sum between two presents that may hold the next frame's.
//! `docs/topics/core3-sixty-line.md` "Items one by one"; `probes/items.py`
//! reads it.
//!
//! Lines: `i <begin us> <us> <function> <int> <slot> <draws> <dispatches>`,
//! `p <us> <length us>`, `t <begin us> <us>` a game tick, and `w <begin us>
//! <us> <role> <place> <caller> <caller> <caller>` a wait of [`WAITED`] or
//! more on the update, render or submit thread (the places as in [`chain`]);
//! the time is the process's own since the first line.

use std::cell::Cell;
use std::fmt::Write as _;

use super::*;

/// Lines kept between two writes; past it none is taken (`lost` says so).
const MOST: usize = 200_000;

thread_local! {
    /// This thread's draws and dispatches, never set back.
    static DREW: Cell<(u32, u32)> = const { Cell::new((0, 0)) };
}

enum Line {
    Item { at: Instant, us: u32, key: ItemKey, draws: u32, dispatches: u32 },
    Present { at: Instant, us: u32 },
    Tick { at: Instant, us: u32 },
    Wait { at: Instant, us: u32, role: Role, chain: [u32; 4] },
}
static LINES: Mutex<(Vec<Line>, u64)> = Mutex::new((Vec::new(), 0));

#[inline]
pub(crate) fn drew() {
    DREW.with(|d| d.set((d.get().0.wrapping_add(1), d.get().1)));
}
#[inline]
pub(crate) fn dispatched() {
    DREW.with(|d| d.set((d.get().0, d.get().1.wrapping_add(1))));
}

/// A frame thread's wait of this long (us) has a line.
const WAITED: u64 = 100;
/// Where the update thread waits now ([`chain`]'s first; 0: it runs): the
/// place sampler counts what the job threads do meanwhile.
pub(super) static UPDATE_AT: AtomicU32 = AtomicU32::new(0);

/// The first four return addresses in the title's image outside its wait
/// wrappers and FUN_145098940 (a job group's wait: 11 callers), as offsets.
#[inline(never)]
pub(super) fn chain() -> [u32; 4] {
    use windows_sys::Win32::System::Diagnostics::Debug::RtlCaptureStackBackTrace;
    let (base, len) = (TITLE[0].load(Relaxed), TITLE[1].load(Relaxed));
    let mut frames = [std::ptr::null_mut::<c_void>(); 24];
    // SAFETY: room for the frames asked for.
    let n = unsafe { RtlCaptureStackBackTrace(1, frames.len() as u32, frames.as_mut_ptr(), std::ptr::null_mut()) } as usize;
    let mut out = [0; 4];
    let found = frames[..n.min(frames.len())]
        .iter()
        .map(|&f| f as usize)
        .filter(|&f| f >= base && f < base + len)
        .map(|f| (f - base) as u32)
        .filter(|&rva| !WAIT_WRAPPERS.iter().any(|w| rva >= w.0 && rva < w.1) && !(0x509_8940..0x509_89a0).contains(&rva));
    out.iter_mut().zip(found).for_each(|(o, f)| *o = f);
    out
}

/// A wait of this thread begins: its place, kept for [`waited`] (None: no
/// lines are asked for, or not a frame thread).
#[inline]
pub(super) fn waits(role: Role) -> Option<[u32; 4]> {
    if !matches!(role, Role::Render | Role::Submit | Role::Update) || file().is_none() {
        return None;
    }
    let c = chain();
    if role == Role::Update {
        UPDATE_AT.store(c[0], Relaxed);
    }
    Some(c)
}
pub(super) fn waited(chain: Option<[u32; 4]>, role: Role, at: Instant, us: u64) {
    let Some(chain) = chain else { return };
    if role == Role::Update {
        UPDATE_AT.store(0, Relaxed);
    }
    if us >= WAITED {
        push(Line::Wait { at, us: us as u32, role, chain });
    }
}
/// The game tick begun at `at` returned.
pub(super) fn ticked(at: Instant) {
    if file().is_some() {
        push(Line::Tick { at, us: at.elapsed().as_micros() as u32 });
    }
}

fn file() -> Option<&'static str> {
    static FILE: OnceLock<Option<String>> = OnceLock::new();
    FILE.get_or_init(|| std::env::var("LARP_ITEMS").ok().filter(|v| !v.is_empty())).as_deref()
}

fn push(line: Line) {
    let mut l = LINES.lock().unwrap_or_else(|e| e.into_inner());
    if l.0.len() < MOST { l.0.push(line) } else { l.1 += 1 }
}

/// An item under way on this thread: what the thread had drawn before it.
pub(super) fn begins() -> Option<(u32, u32)> {
    file().map(|_| DREW.get())
}
pub(super) fn ended(before: Option<(u32, u32)>, key: ItemKey, at: Instant, end: Instant) {
    let Some((draws, dispatches)) = before else { return };
    let now = DREW.get();
    push(Line::Item {
        at,
        us: end.duration_since(at).as_micros() as u32,
        key,
        draws: now.0.wrapping_sub(draws),
        dispatches: now.1.wrapping_sub(dispatches),
    });
}

/// A present, `us` after the one before.
pub(super) fn present(us: u32) {
    if file().is_some() {
        push(Line::Present { at: Instant::now(), us });
    }
}

fn text(lines: &[Line], from: Instant) -> String {
    let mut out = String::with_capacity(lines.len() * 48);
    for l in lines {
        let _ = match l {
            Line::Item { at, us, key: ItemKey(f, a, b), draws, dispatches } => {
                writeln!(out, "i {} {us} {f:#x} {a} {b} {draws} {dispatches}", at.saturating_duration_since(from).as_micros())
            }
            Line::Present { at, us } => writeln!(out, "p {} {us}", at.saturating_duration_since(from).as_micros()),
            Line::Tick { at, us } => writeln!(out, "t {} {us}", at.saturating_duration_since(from).as_micros()),
            Line::Wait { at, us, role, chain: [a, b, c, d] } => {
                let role = role_name(*role as usize);
                writeln!(out, "w {} {us} {role} {a:#x} {b:#x} {c:#x} {d:#x}", at.saturating_duration_since(from).as_micros())
            }
        };
    }
    out
}

/// Every five seconds, on the reporting thread: what was gathered goes to the file.
pub(super) fn write() {
    static FROM: OnceLock<Instant> = OnceLock::new();
    let Some(file) = file() else { return };
    let from = *FROM.get_or_init(Instant::now);
    let (lines, lost) = std::mem::take(&mut *LINES.lock().unwrap_or_else(|e| e.into_inner()));
    if lost > 0 {
        tracing::info!("LARP_ITEMS: {lost} lines more than {MOST} in one window, left out");
    }
    use std::io::Write as _;
    let done = std::fs::OpenOptions::new().create(true).append(true).open(file).and_then(|mut f| f.write_all(text(&lines, from).as_bytes()));
    if let Err(e) = done {
        tracing::warn!("LARP_ITEMS={file}: {e}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lmb_sixty_items_say_their_own_draws() {
        let from = Instant::now();
        let before = DREW.get();
        drew();
        drew();
        dispatched();
        let now = DREW.get();
        assert_eq!((now.0 - before.0, now.1 - before.1), (2, 1));
        let lines = [
            Line::Item { at: from, us: 7, key: ItemKey(0x353d40, 0, 65), draws: 2, dispatches: 1 },
            Line::Present { at: from, us: 42_000 },
            Line::Tick { at: from, us: 50_000 },
            Line::Wait { at: from, us: 300, role: Role::Update, chain: [0x674b4b, 1, 2, 0] },
        ];
        assert_eq!(text(&lines, from), "i 0 7 0x353d40 0 65 2 1\np 0 42000\nt 0 50000\nw 0 300 update 0x674b4b 0x1 0x2 0x0\n");
    }
}
