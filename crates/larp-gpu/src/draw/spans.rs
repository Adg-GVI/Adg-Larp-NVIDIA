//! C3BV: a list's answers for title buffers, kept by the span they hold
//! for ([`crate::sixty::CUT_SPANS`]), and the count of its asks that reach
//! the table of title buffers. `docs/topics/bv-ports.md`.
//!
//! After vodka's `Memo` ranges (`crates/larp-gpu/src/draw.rs`,
//! GPL-3.0-or-later).
//!
//! The memo ([`super::Memo`]) keeps an answer by its very address and
//! length. Draws of one buffer at many places (indirect arguments, vertices,
//! constants) each ask the table, under its lock. With the cut an answer is
//! kept with the span the table gave it for (`crate::shadow::Span`) and
//! speaks for every ask inside. It goes with the memo's other answers: when
//! a change of the buffers is told, with the frame, and with the list
//! ([`super::Memo::clear`]). The memo empties itself so at each ask under
//! both states of the cut, so a span kept before the cut was switched off is
//! no staler than the answers beside it when it comes on again.

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};

use super::Asker;
use crate::shadow::{Shadow, Span};
use crate::sixty::{CUT_SPANS, cut, cut_asked};
use crate::threadset::Held;

/// Whether asks go by span now. (Diagnostics builds, which count each find
/// by its asker and compare the answers kept: no.)
pub(super) fn on() -> bool {
    !cfg!(feature = "diagnostics") && cut(CUT_SPANS)
}

/// Spans a list keeps at a time.
const PLACES: usize = 16;

/// Answers by span, the latest used first.
pub(super) struct Spans<T>(Vec<(Span, T)>);

impl<T> Default for Spans<T> {
    fn default() -> Self {
        Spans(Vec::new())
    }
}

impl<T> Spans<T> {
    /// C3HUNT: the answers kept.
    #[cfg(feature = "monitors")]
    pub(super) fn answers(&self) -> impl Iterator<Item = &T> {
        self.0.iter().map(|s| &s.1)
    }

    /// The answer kept for `[address, end)`.
    pub(super) fn find(&mut self, address: u64, end: u64) -> Option<&T> {
        let i = self.0.iter().position(|(s, _)| s.from <= address && address < s.until && end <= s.end)?;
        self.0[..=i].rotate_right(1);
        Some(&self.0[0].1)
    }

    /// Keeps `answer` for `span`; with no place free the last goes.
    pub(super) fn keep(&mut self, span: Span, answer: T) {
        self.0.truncate(PLACES - 1);
        self.0.insert(0, (span, answer));
    }

    pub(super) fn clear(&mut self) {
        self.0.clear();
    }
}

/// What a list's asks came to since it told ([`Sums::tell`]), the fed heap's
/// left out: they ask nothing.
#[derive(Default)]
pub(super) struct Sums {
    /// Answered by the memo's place for the very ask, and by a span.
    pub(super) kept: u32,
    pub(super) spans: u32,
    /// Of those by a span, with the check (`LARP_PLAIN_CHECK=1`): compared
    /// with the table's answer, and another.
    compared: u32,
    different: u32,
    /// Asked of the pieces' table, and of the title buffers', by who asked.
    pieces: u32,
    table: [u32; ASKERS],
}

/// The kinds of [`Asker`].
const ASKERS: usize = Asker::RootSrv as usize + 1;
/// What the line has: the first five of [`Sums`], then the table's.
const KINDS: usize = 5 + ASKERS;
static TOTAL: [AtomicU64; KINDS] = [const { AtomicU64::new(0) }; KINDS];

impl Sums {
    /// An ask of `address` for `asker` that no answer kept was for.
    pub(super) fn asked(&mut self, address: u64, len: u64, asker: Asker) {
        if crate::pieces::holds(address, len) {
            self.pieces += 1;
        } else {
            self.table[asker as usize] += 1;
        }
    }

    /// With the check: `copy`, a span's answer for `[address, address +
    /// len)` while the count of changes was `seq`, against the table's.
    pub(super) fn check(&mut self, copy: &Arc<Shadow>, address: u64, len: u64, seq: u64) {
        let now = crate::shadow::find(address, len);
        if now.as_ref().is_some_and(|now| Arc::ptr_eq(now, copy)) {
            self.compared += 1;
        } else if crate::descriptor::stage::seq() == seq {
            self.compared += 1;
            self.different += 1;
        }
    }

    /// Adds the list's counts to the line's and begins again.
    pub(super) fn tell(&mut self) {
        let Sums { kept, spans, compared, different, pieces, table } = std::mem::take(self);
        if !cut_asked(CUT_SPANS) {
            return;
        }
        let all = [kept, spans, compared, different, pieces].into_iter().chain(table);
        for (total, by) in TOTAL.iter().zip(all) {
            if by != 0 {
                total.fetch_add(u64::from(by), Relaxed);
            }
        }
    }
}

/// The line every 5 s where the run asks for the cut, whether it is on or
/// not: over its window, what the lists that ended asked. `table` is the asks
/// that went to the table; with the cut on `spans` is what did not for it, and
/// one that finds no made copy of a registered buffer looks there twice and is
/// counted once.
fn line() {
    static HELD: Held = Held::new();
    static FRAMES: AtomicU64 = AtomicU64::new(0);
    let on = HELD.over(CUT_SPANS);
    let now = crate::frame::current();
    let frames = now.saturating_sub(FRAMES.swap(now, Relaxed));
    let all: [u64; KINDS] = std::array::from_fn(|i| TOTAL[i].swap(0, Relaxed));
    let by = |asker: Asker| all[5 + asker as usize];
    let table: u64 = all[5..].iter().sum();
    let [kept, spans, compared, different, pieces, ..] = all;
    tracing::info!(
        target: "larp_gpu::dropit",
        "c3bv spans: cut={on} frames={frames} table={table} a_frame={} spans={spans} kept={kept} pieces={pieces} \
         vertex={} index={} root_constants={} root_views={} table_constants={} indirect={} check={} compared={compared} \
         different={different}",
        table / frames.max(1),
        by(Asker::Vertex),
        by(Asker::Index),
        by(Asker::RootCbv),
        by(Asker::RootSrv) + by(Asker::ViewBias),
        by(Asker::Constants),
        by(Asker::Indirect),
        u8::from(super::plain::checked()),
    );
}

/// Has the line written where the run asks for the cut (once).
pub(super) fn begin() {
    static BEGUN: std::sync::Once = std::sync::Once::new();
    BEGUN.call_once(|| {
        if cut_asked(CUT_SPANS) {
            crate::threadset::each_step(line);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn next(state: &mut u64) -> u64 {
        *state = state.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        *state >> 33
    }

    #[test]
    fn c3bv_spans_a_kept_answer_is_given_for_the_asks_inside_its_span_alone() {
        let mut state = 0x59A2;
        let mut spans = Spans::default();
        let mut found = 0;
        for round in 0..20_000 {
            // Forty buffers of 0x100 bytes apart, each with a smaller one
            // over its last quarter: a span ends where that begins.
            let n = next(&mut state) % 40;
            let span = Span { from: n << 12, until: (n << 12) + 0xC0, end: (n << 12) + 0x100 };
            let address = (n << 12) + next(&mut state) % 0x140;
            let end = address + 1 + next(&mut state) % 0x80;
            let inside = address < span.until && end <= span.end;
            match spans.find(address, end) {
                Some(&answer) => {
                    assert!(inside && answer == n, "round {round}: {answer} for [{address:#x}, {end:#x})");
                    found += 1;
                }
                None if inside => spans.keep(span, n),
                None => {}
            }
            assert!(spans.0.len() <= PLACES);
            if next(&mut state).is_multiple_of(500) {
                spans.clear();
                assert!(spans.find(address, end).is_none(), "nothing is given once emptied");
            }
        }
        assert!(found > 1_000, "{found} found");
    }

    #[test]
    fn c3bv_spans_the_latest_used_stay_when_places_run_out() {
        let mut spans = Spans::default();
        let span = |n: u64| Span { from: n * 0x100, until: n * 0x100 + 0x100, end: n * 0x100 + 0x100 };
        for n in 0..40u64 {
            spans.keep(span(n), n);
            // The first is used after each: it is never the one to go.
            assert_eq!(spans.find(0x10, 0x20), Some(&0));
            assert_eq!(spans.find(n * 0x100, n * 0x100 + 0x100), Some(&n), "the one just kept");
        }
        assert_eq!(spans.0.len(), PLACES);
    }
}
