//! CGBJ C3DROPIT, cut `objplace` (`crate::sixty::CUT_OBJ_PLACE`): a buffer object's
//! copy in card memory the CPU maps (`Shadow::uploaded_copy`), and the whole
//! object written there in place at a write lock's close, where that is as
//! safe as the queued upload it replaces. After `LARP_OBJECT_DIRECT` of
//! DropItLikeItsHot (by Nipeno, its pull request #289; GPL-3.0-or-later).
//! docs/topics/dropit-ports.md "First: the ones to port", 3.
//!
//! The rule is the fed heap's (`crate::heapfeed::place`), with the object as
//! its one stripe: the submission whose take of the queued uploads
//! (`owned_sends`) took the newest upload of the copy, or [`PENDING`] while
//! one waits for a take (the take and the cut are two moments here); and the
//! first submission that sees the newest write in place. The decision is
//! made under `OWNED_SENDS`, so in order with the uploads queued around it.
//! The bytes are written under the copy's own lock with `OWNED_SENDS` let
//! go, inside the close's call, so before any submission the title makes
//! after the close. An upload queued meanwhile takes that lock first
//! ([`queued`]), so its copy lands after the write in place (the reference
//! leaves that window).
//!
//! A copy made in a run that never asks for the cut, or on a host without
//! such heaps, has no [`Direct`], and nothing here runs.

use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::sync::{Arc, Mutex};

use super::{OWNED_SENDS, Shadow};
use crate::heapfeed::place::{VERDICTS, Verdict, cut_now, refusal};

/// A copy's mark while an upload of it waits for a take.
const PENDING: u64 = u64::MAX;

/// What a buffer object's copy in card memory the CPU maps has.
pub(super) struct Direct {
    /// Where the CPU maps the copy's buffer (`len` bytes at least).
    /// Write-combined: never read.
    map: usize,
    /// Changed under `OWNED_SENDS`.
    copy: AtomicU64,
    direct: AtomicU64,
    /// Held while bytes are written in place. Taken with `OWNED_SENDS`
    /// held, in that order only.
    writing: Mutex<()>,
}

impl Direct {
    pub(super) fn new(map: *mut u8) -> Direct {
        Direct { map: map as usize, copy: AtomicU64::new(0), direct: AtomicU64::new(0), writing: Mutex::new(()) }
    }
}

/// Whether the run asks for the cut in any of its passes: buffer objects'
/// copies are then made in card memory the CPU maps, and never in a slab.
pub(crate) fn objects_asked() -> bool {
    crate::sixty::cut_asked(crate::sixty::CUT_OBJ_PLACE)
}

/// Closes and their bytes since the last line: all, and by [`Verdict`].
type Counts = ([u64; 2], [[u64; 2]; VERDICTS]);
static COUNTS: Mutex<Counts> = Mutex::new(([0; 2], [[0; 2]; VERDICTS]));

fn count(how: Verdict, bytes: usize) {
    let mut c = COUNTS.lock().unwrap_or_else(|e| e.into_inner());
    let (all, by) = &mut *c;
    for c in [all, &mut by[how as usize]] {
        c[0] += 1;
        c[1] += bytes as u64;
    }
}

/// The counts since the last call (`crate::heapfeed::place`'s line).
pub(crate) fn object_counts() -> Counts {
    std::mem::replace(&mut *COUNTS.lock().unwrap_or_else(|e| e.into_inner()), ([0; 2], [[0; 2]; VERDICTS]))
}

/// An upload of `shadow` is about to be queued (under `OWNED_SENDS`, before
/// its bytes are read): pending until a take, and behind a write in place
/// under way.
pub(super) fn queued(shadow: &Shadow) {
    if let Some(d) = &shadow.direct {
        d.copy.store(PENDING, Relaxed);
        drop(d.writing.lock().unwrap_or_else(|e| e.into_inner()));
    }
}

/// Submission `number` took the queued uploads, `shadow`'s among them
/// (under `OWNED_SENDS`; a take empties the list).
pub(super) fn taken(shadow: &Shadow, number: u64) {
    if let Some(d) = &shadow.direct {
        d.copy.store(number, Relaxed);
    }
}

/// A write lock on the buffer object whose copy is `shadow` closed: whether
/// its bytes went into the copy in place. If not (nothing done), the caller
/// queues the upload as before.
pub(super) fn written(shadow: &Arc<Shadow>) -> bool {
    let (Some(d), Some(object)) = (&shadow.direct, &shadow.uploaded) else { return false };
    let len = shadow.len as usize;
    if !crate::sixty::cut(crate::sixty::CUT_OBJ_PLACE) {
        count(Verdict::Off, len);
        return false;
    }
    let sends = OWNED_SENDS.lock().unwrap_or_else(|e| e.into_inner());
    let cut = cut_now();
    if let Some(why) = refusal(d.copy.load(Relaxed), d.direct.load(Relaxed), crate::host::finished(), cut) {
        drop(sends);
        count(why, len);
        return false;
    }
    d.direct.store(cut + 1, Relaxed);
    let writing = d.writing.lock().unwrap_or_else(|e| e.into_inner());
    drop(sends);
    // SAFETY: the copy is mapped whole at `map`, `len` bytes at least;
    // written only under `writing`.
    let into = unsafe { std::slice::from_raw_parts_mut(d.map as *mut u8, len) };
    // Diagnostics builds' check hashes what goes up: read beside, not from
    // the copy (write-combined).
    #[cfg(feature = "diagnostics")]
    {
        let mut beside = vec![0u8; len];
        if !crate::host::read_title(shadow.start as *const u8, &mut beside) {
            beside.fill(0);
        }
        into.copy_from_slice(&beside);
        crate::bufobj::sent(object, crate::bufobj::Sent::Close, &beside);
    }
    #[cfg(not(feature = "diagnostics"))]
    {
        if !crate::host::read_title(shadow.start as *const u8, into) {
            into.fill(0);
        }
        // (Counts the bytes, reads none.)
        crate::bufobj::sent(object, crate::bufobj::Sent::Close, into);
    }
    // The processor's write-combining buffers are emptied before the lock
    // goes.
    std::sync::atomic::fence(std::sync::atomic::Ordering::SeqCst);
    drop(writing);
    count(Verdict::InPlace, len);
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The marks of one copy through a queued upload, its take, its landing
    /// and writes in place around cuts.
    #[test]
    fn a_copy_is_written_in_place_only_between_its_uploads() {
        let mut shadow_marks = Direct::new(std::ptr::null_mut());
        let may = |d: &Direct, finished, cut| refusal(d.copy.load(Relaxed), d.direct.load(Relaxed), finished, cut);
        // New: nothing of it on any queue.
        assert_eq!(may(&shadow_marks, 4, 6), None);
        // Queued and not taken, whatever was cut meanwhile.
        *shadow_marks.copy.get_mut() = PENDING;
        assert_eq!(may(&shadow_marks, 6, 6), Some(Verdict::Copy));
        // Taken by 7: until 7 has finished.
        *shadow_marks.copy.get_mut() = 7;
        assert_eq!(may(&shadow_marks, 6, 7), Some(Verdict::Copy));
        assert_eq!(may(&shadow_marks, 7, 8), None);
        // Written in place for 9: again until 9 is cut, then once it is done.
        *shadow_marks.direct.get_mut() = 9;
        assert_eq!(may(&shadow_marks, 7, 8), None);
        assert_eq!(may(&shadow_marks, 8, 9), Some(Verdict::Flight));
        assert_eq!(may(&shadow_marks, 9, 10), None);
    }
}
