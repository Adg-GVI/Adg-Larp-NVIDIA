//! CGBJ C3BV: [`super::find`] with the span its answer holds for, for a list
//! that keeps its answers by span (`crate::draw`'s memo,
//! [`crate::sixty::CUT_SPANS`]). `docs/topics/bv-ports.md`.
//!
//! After vodka's `try_find_with_span` (`crates/larp-gpu/src/shadow.rs`,
//! GPL-3.0-or-later).

use std::sync::Arc;

use super::{Shadow, buffers, find, holding_span, note_small};

/// Where an answer holds: an ask that starts in `[from, until)` and ends at
/// or below `end` finds the same copy, while no change of the buffers is
/// told (`crate::descriptor::stage::seq`).
#[derive(Clone, Copy)]
pub(crate) struct Span {
    pub(crate) from: u64,
    pub(crate) until: u64,
    pub(crate) end: u64,
}

/// The copy [`find`] gives, with its span where one ask speaks for others:
/// of a registered buffer whose copy is made. The span is the table's as it
/// is under the read lock, and every change of a buffer is told under the
/// write lock, so a count read before the ask is past once the span is not.
///
/// No span, and the answer as [`find`] gives it: a buffer object's copy
/// (it may leave its class without the table changing, and a use of it
/// under an open lock is the list's to note), the fed heap's (kept by the
/// thread, [`super::Kept`]), a piece's, a window's, a copy made at this ask,
/// and an ask that begins in a shorter buffer over the same bytes.
#[track_caller]
pub(crate) fn find_spanned(address: u64, len: u64) -> Option<(Arc<Shadow>, Option<Span>)> {
    let end = address.checked_add(len.max(1))?;
    // (A piece's address is answered ahead of the table.)
    if !crate::pieces::holds(address, len) {
        let map = buffers();
        if let Some((key, from, until)) = holding_span(&map, address, end)
            && let Some(entry) = map.get(&key)
            && let Some(shadow) = &entry.shadow
        {
            match &entry.object {
                Some(object) if object.in_class() => return Some((shadow.clone(), None)),
                None if !shadow.fed => {
                    note_small(shadow);
                    // (Not of an ask that begins in a buffer too short for it: the
                    // span is what lies past that one, and the ask is not in it.)
                    let span = (from <= address).then_some(Span { from, until, end: entry.end });
                    return Some((shadow.clone(), span));
                }
                _ => {}
            }
        }
    }
    find(address, len).map(|copy| (copy, None))
}

#[cfg(test)]
mod tests {
    use super::super::{Buffers, Entry, holding, holding_span};

    fn next(state: &mut u64) -> u64 {
        *state = state.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        *state >> 33
    }

    #[test]
    fn c3bv_spans_every_ask_in_a_span_finds_the_buffer_that_gave_it() {
        let mut state = 0x5BA9;
        let (mut asked, mut past, mut outside) = (0, 0, 0);
        for _ in 0..400 {
            // Buffers beside, inside, over and under each other, some of no
            // length, some at one start.
            let mut map = Buffers::new();
            for resource in 0..next(&mut state) as usize % 24 + 1 {
                let start = 0x1000 + next(&mut state) % 64 * 16;
                let end = start + next(&mut state) % 24 * 16;
                map.insert((start, resource), Entry { end, shadow: None, taken: false, upload: false, object: None, frame: 0 });
            }
            for _ in 0..40 {
                let address = 0xFF0 + next(&mut state) % 0x600;
                let end = address + 1 + next(&mut state) % 64;
                let Some((key, from, until)) = holding_span(&map, address, end) else {
                    assert!(holding(&map, address, end).is_none());
                    continue;
                };
                assert_eq!(holding(&map, address, end), Some(key));
                // (One that begins in a buffer too short for it is not in the span
                // past that one: `find_spanned` gives none.)
                assert!(address < until);
                if from > address {
                    assert_ne!(holding(&map, address, address + 1), Some(key));
                    outside += 1;
                }
                let last = map[&key].end;
                for at in from.max(address.saturating_sub(90))..until.min(address + 90) {
                    for to in [at + 1, at + 1 + next(&mut state) % 200, last] {
                        if at < to && to <= last {
                            assert_eq!(holding(&map, at, to), Some(key), "[{at:#x}, {to:#x}) by [{address:#x}, {end:#x})");
                            asked += 1;
                        }
                    }
                }
                // (Past the span another buffer may answer: it says so.)
                past += u32::from(until < last && holding(&map, until, until + 1) != Some(key));
            }
        }
        assert!(asked > 100_000 && past > 100 && outside > 100, "{asked} asks in spans, {past} past one found another, {outside} outside");
    }
}
