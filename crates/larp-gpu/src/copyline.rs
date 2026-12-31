//! C3DROPIT: the counts of the cuts `slabs`, `ahead` and `sweep`
//! (`docs/topics/dropit-ports.md` "Third: long frames while the city streams
//! in") and their line, every 5 s while the run asks for one of them in any
//! pass: `c3dropit copies: key=value ...`.
//!
//! What is counted whichever way the cuts stand, so that passes compare:
//! every small host copy made (by kind, from a standing heap or committed),
//! the time its making took by the asking thread's role, the standing heaps
//! their worker made (`slab_heaps`, each with its pieces), the heaps of
//! `crate::heaps` made on an asking thread, and the sweep's settles. A clock
//! is read only where one of those is made, never at a draw.
//!
//! The line checks itself (`check=ok`): the standing pieces by state against
//! those made, the copies served against those the heaps handed out, and the
//! copies made ahead by outcome against those made.

use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::sync::{Mutex, OnceLock};
use std::time::Instant;

use crate::sixty::{CUT_AHEAD, CUT_SLABS, CUT_SWEEP, cut, cut_asked};

/// Whether the run asks for one of the line's cuts in any pass.
pub(crate) fn active() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| cut_asked(CUT_SLABS | CUT_AHEAD | CUT_SWEEP))
}

/// The kinds of host copy counted.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(usize)]
pub(crate) enum Made {
    /// A title buffer's copy in the PC's memory (`crate::shadow` `mirrored`).
    Pc = 0,
    /// A buffer object's, in the card's memory (`Shadow::uploaded_copy`).
    Object = 1,
    /// Memory the GPU owns, in the card's memory (`Shadow::owned_copy`).
    Owned = 2,
}
const KINDS: usize = 3;

/// Copies made since the last line: by kind, committed or served.
static COPIES: [[AtomicU64; 2]; KINDS] = [const { [const { AtomicU64::new(0) }; 2] }; KINDS];
/// Nanoseconds their making took, by the thread's [`role`].
static COPY_NS: [AtomicU64; 3] = [const { AtomicU64::new(0) }; 3];
static COPY_LONGEST: AtomicU64 = AtomicU64::new(0);
/// Copies served since the start (the check's).
static SERVED: AtomicU64 = AtomicU64::new(0);

/// Heaps of `crate::heaps` made since the last line, on an asking thread
/// and ahead: how many, nanoseconds.
static HEAPS: [[AtomicU64; 2]; 2] = [const { [const { AtomicU64::new(0) }; 2] }; 2];
/// Heaps made ahead and let go at once: one had emptied meanwhile.
static HEAPS_SPARE: AtomicU64 = AtomicU64::new(0);

/// The sweep's settles since the last line, their microseconds, and sweeps
/// made behind the flights instead.
static SWEEPS: [AtomicU64; 3] = [const { AtomicU64::new(0) }; 3];

/// The calling thread's role: 0 a title thread, 1 a recording companion
/// (`larp-rec-N`), 2 another of the layer's.
fn role() -> usize {
    thread_local! {
        static ROLE: usize = match std::thread::current().name() {
            None => 0,
            Some(name) if name.starts_with("larp-rec") => 1,
            Some(_) => 2,
        };
    }
    ROLE.with(|r| *r)
}

/// The start of a making, where the run counts them.
pub(crate) fn begin() -> Option<Instant> {
    active().then(Instant::now)
}

/// A copy of `kind` was made in the time since `at`, `served` from a
/// standing heap or committed.
pub(crate) fn copy(at: Option<Instant>, kind: Made, served: bool) {
    let Some(at) = at else { return };
    let ns = at.elapsed().as_nanos() as u64;
    COPIES[kind as usize][usize::from(served)].fetch_add(1, Relaxed);
    COPY_NS[role()].fetch_add(ns, Relaxed);
    #[cfg(feature = "monitors")]
    HERE.with(|h| {
        let [all, all_ns, own, own_ns] = h.get();
        let committed = u64::from(!served);
        h.set([all + 1, all_ns + ns, own + committed, own_ns + committed * ns]);
    });
    COPY_LONGEST.fetch_max(ns, Relaxed);
    if served {
        SERVED.fetch_add(1, Relaxed);
    }
}

#[cfg(feature = "monitors")]
thread_local! {
    static HERE: std::cell::Cell<[u64; 4]> = const { std::cell::Cell::new([0; 4]) };
}

/// C3HUNT: the copies this thread made so far and their nanoseconds, and of
/// them those that are buffers of their own (`crate::draw`'s `passwhy`).
#[cfg(feature = "monitors")]
pub(crate) fn here() -> [u64; 4] {
    HERE.get()
}

/// A heap of `crate::heaps` was made in the time since `at`.
pub(crate) fn heap(at: Option<Instant>, ahead: bool) {
    let Some(at) = at else { return };
    HEAPS[usize::from(ahead)][0].fetch_add(1, Relaxed);
    let ns = at.elapsed().as_nanos() as u64;
    HEAPS[usize::from(ahead)][1].fetch_add(ns, Relaxed);
    HEAPS_TOP.fetch_max(ns, Relaxed);
}

/// Takes that waited for another thread's making of a heap since the last
/// line, their microseconds, the longest; the longest making.
static HEAPS_WAITED: [AtomicU64; 3] = [const { AtomicU64::new(0) }; 3];
static HEAPS_TOP: AtomicU64 = AtomicU64::new(0);
/// Heaps made on an asking thread since the last line by `crate::heaps::Kind`.
static HEAP_KINDS: [AtomicU64; 4] = [const { AtomicU64::new(0) }; 4];

/// A heap of `kind` was made on an asking thread.
pub(crate) fn heap_kind(kind: usize) {
    HEAP_KINDS[kind].fetch_add(1, Relaxed);
}

/// A take waited for a heap another thread made (`crate::heaps` `Table::take`).
pub(crate) fn heap_waited(time: std::time::Duration) {
    let us = time.as_micros() as u64;
    HEAPS_WAITED[0].fetch_add(1, Relaxed);
    HEAPS_WAITED[1].fetch_add(us, Relaxed);
    HEAPS_WAITED[2].fetch_max(us, Relaxed);
}

/// A heap made ahead was let go at once.
pub(crate) fn heap_spare() {
    HEAPS_SPARE.fetch_add(1, Relaxed);
}

/// Ahead of a sweep of idle copies with flights in the air: `settle`, which
/// waits for every one of them, and the microseconds that took; with cut
/// `sweep` nothing, and the sweep goes behind the flights (`LARP_SWEEP_BEHIND`
/// of the cnf-extras public package; GPL-3.0-or-later, as this workspace).
///
/// What the sweep lets go of is held by its table alone: a flight and a list
/// not yet landed or reset each hold what they name (`crate::shadow`
/// `let_go_idle` looks), and it goes once the submissions started by now have
/// finished (`crate::host::retire`); staged views end by the lists alive
/// (`crate::descriptor::stage` `sweep`).
pub(crate) fn sweep(settle: impl FnOnce()) -> Option<u64> {
    if cut(CUT_SWEEP) {
        SWEEPS[2].fetch_add(1, Relaxed);
        return None;
    }
    let at = Instant::now();
    settle();
    let us = at.elapsed().as_micros() as u64;
    SWEEPS[0].fetch_add(1, Relaxed);
    SWEEPS[1].fetch_add(us, Relaxed);
    Some(us)
}

/// Sets the calling thread below normal priority (the cuts' workers; never
/// above: a raised worker once starved the PC).
pub(crate) fn below_normal() {
    use windows::Win32::System::Threading::{GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_BELOW_NORMAL};
    // SAFETY: our own thread, lowered.
    let _ = unsafe { SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_BELOW_NORMAL) };
}

/// How far the copies served may differ from the pieces handed out while
/// threads are between the two counts.
const BETWEEN: u64 = 32;

/// What fails in the line's figures (`None`: nothing).
fn fault(slabs: Option<&crate::copyslab::Books>, served: u64, ahead: &crate::bufahead::Counts) -> Option<String> {
    if let Some(b) = slabs {
        for (kind, k) in ["pc", "card"].iter().zip(&b.kinds) {
            let held = k.free + k.dirty + k.parked + k.out + k.coming;
            if held != k.made {
                return Some(format!("{kind}_pieces:{held}/{}", k.made));
            }
            if k.asked != k.served + k.missed {
                return Some(format!("{kind}_asks:{}/{}", k.served + k.missed, k.asked));
            }
        }
        let out: u64 = b.kinds.iter().map(|k| k.served).sum();
        if out.abs_diff(served) > BETWEEN {
            return Some(format!("served:{served}/{out}"));
        }
        if b.busy > 0 {
            return Some(format!("held_pieces_back:{}", b.busy));
        }
    }
    if ahead.named > 0 {
        return Some(format!("ahead_held_unasked:{}", ahead.named));
    }
    let ended = ahead.used + ahead.unused + ahead.waiting;
    (ended != ahead.made).then(|| format!("ahead:{ended}/{}", ahead.made))
}

/// About once a second, from the submission's sweep: starts what the run's
/// cuts need before the pass that has them, and writes the line every 5 s.
pub(crate) fn second() {
    if !active() {
        return;
    }
    crate::copyslab::prepare();
    static LAST: Mutex<Option<(Instant, crate::copyslab::Totals, crate::onemaker::Totals, crate::bufahead::Counts)>> =
        Mutex::new(None);
    let mut last = LAST.lock().unwrap_or_else(|e| e.into_inner());
    let now = Instant::now();
    let window = last.as_ref().map_or(0.0, |l| now.duration_since(l.0).as_secs_f64());
    if last.is_some() && window < 4.9 {
        return;
    }
    // (The served first: a copy served is counted after its piece.)
    let served = SERVED.load(Relaxed);
    let books = crate::copyslab::books();
    let totals = books.as_ref().map(|b| b.totals()).unwrap_or_default();
    let turns = crate::onemaker::totals();
    let ahead = crate::bufahead::counts();
    let began = last.replace((now, totals, turns, ahead));
    let take = |a: &AtomicU64| a.swap(0, Relaxed);
    let copies: [[u64; 2]; KINDS] = std::array::from_fn(|k| std::array::from_fn(|s| take(&COPIES[k][s])));
    let ns: [u64; 3] = std::array::from_fn(|r| take(&COPY_NS[r]));
    let (longest, slab_top) = (take(&COPY_LONGEST), crate::copyslab::heap_top());
    let heaps: [[u64; 2]; 2] = std::array::from_fn(|a| std::array::from_fn(|n| take(&HEAPS[a][n])));
    let (waited, heap_top) = (HEAPS_WAITED.each_ref().map(take), take(&HEAPS_TOP));
    let by_kind = HEAP_KINDS.each_ref().map(take);
    let (textures, pieces) = (crate::texevents::arenas(), crate::pieces::arenas());
    let (spare, sweeps) = (take(&HEAPS_SPARE), std::array::from_fn::<u64, 3, _>(|i| take(&SWEEPS[i])));
    // The first call only opens the window.
    let Some((_, totals_was, turns_was, ahead_was)) = began else { return };
    let ms = |ns: u64| ns as f64 / 1e6;
    let mb = |b: u64| b as f64 / f64::from(1 << 20);
    let cuts: Vec<&str> = [("slabs", CUT_SLABS), ("ahead", CUT_AHEAD), ("sweep", CUT_SWEEP)]
        .into_iter()
        .filter(|c| cut(c.1))
        .map(|c| c.0)
        .collect();
    let check = fault(books.as_ref(), served, &ahead).map_or_else(|| "ok".to_owned(), |f| format!("bad({f})"));
    let state = |f: fn(&crate::copyslab::KindBooks) -> u64| books.as_ref().map_or(0, |b| b.kinds.iter().map(f).sum::<u64>());
    tracing::info!(
        target: "larp_gpu::dropit",
        "c3dropit copies: window_s={window:.1} cuts={} pc_served={} pc_committed={} object_served={} object_committed={} \
         owned_served={} owned_committed={} made_ms_title={:.1} made_ms_rec={:.1} made_ms_other={:.1} made_longest_ms={:.2} \
         stock_missed={} over_bound={} past_was={} slab_heaps={} slab_heaps_ms={:.1} slab_heaps_top_ms={:.2} \
         stock_busy={} zeroed_here={} pc_mb={:.0} card_mb={:.0} free={} parked={} out={} \
         waits={} wait_ms={:.1} gave_up={} \
         ahead_noted={} ahead_made={} ahead_mb={:.1} ahead_ms={:.1} ahead_used={} ahead_unused={} ahead_skipped={} ahead_busy={} ahead_waiting={} \
         heaps_ahead={} heaps_ahead_ms={:.1} heaps_spare={spare} heaps_asked={} heaps_asked_ms={:.1} \
         heaps_by=card:{},upload:{},readback:{},shared:{} heaps_top_ms={:.1} heaps_waited={} heaps_waited_ms={:.1} heaps_waited_top_ms={:.1} \
         tex_arenas={} tex_waited={} piece_arenas={} piece_waited={} heaps_held={} \
         sweep_settles={} sweep_settle_ms={:.1} sweeps_behind={} check={check}",
        if cuts.is_empty() { "none".to_owned() } else { cuts.join("+") },
        copies[0][1],
        copies[0][0],
        copies[1][1],
        copies[1][0],
        copies[2][1],
        copies[2][0],
        ms(ns[0]),
        ms(ns[1]),
        ms(ns[2]),
        ms(longest),
        totals.missed - totals_was.missed,
        totals.over_bound - totals_was.over_bound,
        totals.past - totals_was.past,
        totals.heaps - totals_was.heaps,
        ms(totals.heap_ns - totals_was.heap_ns),
        ms(slab_top),
        totals.contended - totals_was.contended,
        totals.zeroed_here - totals_was.zeroed_here,
        mb(books.as_ref().map_or(0, |b| b.kinds[0].bytes)),
        mb(books.as_ref().map_or(0, |b| b.kinds[1].bytes)),
        state(|k| k.free + k.dirty),
        state(|k| k.parked + k.coming),
        state(|k| k.out),
        turns.waits - turns_was.waits,
        ms(turns.wait_ns - turns_was.wait_ns),
        turns.gave_up - turns_was.gave_up,
        ahead.noted - ahead_was.noted,
        ahead.made - ahead_was.made,
        mb(ahead.bytes - ahead_was.bytes),
        ms(ahead.ns - ahead_was.ns),
        ahead.used - ahead_was.used,
        ahead.unused - ahead_was.unused,
        ahead.skipped - ahead_was.skipped,
        ahead.busy - ahead_was.busy,
        ahead.waiting,
        heaps[1][0],
        ms(heaps[1][1]),
        heaps[0][0],
        ms(heaps[0][1]),
        by_kind[0],
        by_kind[1],
        by_kind[2],
        by_kind[3],
        ms(heap_top),
        waited[0],
        waited[1] as f64 / 1e3,
        waited[2] as f64 / 1e3,
        textures[0],
        crate::onemaking::waits_text(textures[1], textures[2], textures[3]),
        pieces[0],
        crate::onemaking::waits_text(pieces[1], pieces[2], pieces[3]),
        crate::heaps::counts()[3],
        sweeps[0],
        sweeps[1] as f64 / 1e3,
        sweeps[2],
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The line's check passes figures that add up and names each that does
    /// not.
    #[test]
    fn the_copies_line_names_what_does_not_add_up() {
        let mut b = crate::copyslab::Books::default();
        b.kinds[0] = crate::copyslab::KindBooks {
            made: 64,
            free: 10,
            dirty: 4,
            parked: 1,
            coming: 2,
            out: 47,
            asked: 50,
            served: 48,
            missed: 2,
            ..Default::default()
        };
        let ahead = crate::bufahead::Counts { made: 5, used: 2, unused: 1, waiting: 2, ..Default::default() };
        assert_eq!(fault(Some(&b), 48, &ahead), None);
        assert_eq!(fault(None, 0, &ahead), None);
        assert!(fault(Some(&b), 48 + BETWEEN + 1, &ahead).is_some_and(|f| f.starts_with("served")));
        b.kinds[0].out = 46;
        assert!(fault(Some(&b), 48, &ahead).is_some_and(|f| f.starts_with("pc_pieces")));
        b.kinds[0].out = 47;
        b.kinds[0].missed = 1;
        assert!(fault(Some(&b), 48, &ahead).is_some_and(|f| f.starts_with("pc_asks")));
        b.kinds[0].missed = 2;
        b.busy = 1;
        assert!(fault(Some(&b), 48, &ahead).is_some_and(|f| f.starts_with("held")));
        let held = crate::bufahead::Counts { named: 1, ..ahead };
        assert!(fault(None, 0, &held).is_some_and(|f| f.starts_with("ahead_held")));
        let lost = crate::bufahead::Counts { waiting: 1, ..ahead };
        assert!(fault(None, 0, &lost).is_some_and(|f| f.starts_with("ahead")));
    }
}
