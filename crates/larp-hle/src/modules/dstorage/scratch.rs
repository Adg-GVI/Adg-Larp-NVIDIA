//! CGBJ C3BV (`sixty::CUT_SCRATCH`): the buffers a request's bytes pass
//! through on their way (the source read from the file, the stage between
//! zlib and BCPack, a plain read's copy beside its destination), kept by the
//! worker for its next request. They were made for each request, zeroed, and
//! then written whole.
//!
//! What such a buffer held before is never seen: a request sees its first
//! `len` bytes only, and only once a read has filled them all or a stream has
//! said how many it wrote ([`Scratch::truncate`]). A read that fails gives no
//! bytes, and its destination is not written ([`beside`]). The destinations
//! themselves are not among these. The mip buffers have a pool of their own
//! with the same cut (`larp_gpu::mips::read_buffers`).
//!
//! A worker keeps one buffer a stage, of [`KEPT`] bytes at most. A larger
//! request has its own, let go at its end. With the cut off every buffer is
//! made for its request as before, and the worker's kept one goes at the next
//! request, so nothing of it can be stale when the cut comes back.
//!
//! After bandaid's (`crates/larp-hle/src/modules/dstorage.rs`) and vodka's
//! (`dstorage/scratch.rs`, there after larpcity/larp #1544 by eyyun),
//! GPL-3.0-or-later. Without theirs for the decoded bytes. See
//! docs/topics/bv-ports.md "scratch".

use std::cell::RefCell;
use std::ops::{Deref, DerefMut};

use super::HRESULT;
use crate::modules::bv_cpu::{self, Count};

/// The largest buffer kept; the sources are 30 KB on average (c3lmb31).
const KEPT: usize = 1 << 20;
/// The smallest made to be kept, so that a worker's soon holds every request.
const LEAST: usize = 64 << 10;

/// What a buffer is for: a request may have one of each at a time.
#[derive(Clone, Copy)]
pub(super) enum Stage {
    Source,
    Intermediate,
}

thread_local! {
    /// The worker's buffers by [`Stage`]; empty: none, or in use.
    static WORKERS: RefCell<[Vec<u8>; 2]> = const { RefCell::new([Vec::new(), Vec::new()]) };
}

/// What the worker keeps for `stage`, out of its place.
fn take(stage: Stage) -> Vec<u8> {
    let bytes = WORKERS.with_borrow_mut(|kept| std::mem::take(&mut kept[stage as usize]));
    bv_cpu::scratch_kept(-(bytes.len() as i64));
    bytes
}

/// `len` bytes of a buffer, zeros or an earlier request's until written.
pub(super) struct Scratch {
    bytes: Vec<u8>,
    len: usize,
    /// Where it is kept at its end; none: it goes.
    stage: Option<Stage>,
}

impl Scratch {
    /// `keep`: the cut.
    pub(super) fn new(stage: Stage, len: usize, keep: bool) -> Scratch {
        bv_cpu::add(Count::Scratch, 1);
        if !keep || len > KEPT {
            if !keep {
                drop(take(stage));
            }
            bv_cpu::add(if keep { Count::ScratchLarge } else { Count::ScratchOld }, 1);
            return Scratch { bytes: vec![0; len], len, stage: None };
        }
        let mut bytes = take(stage);
        if bytes.len() < len {
            // (Made anew, not grown: that would copy bytes nobody reads.)
            drop(bytes);
            bytes = vec![0; len.next_power_of_two().clamp(LEAST, KEPT)];
            bv_cpu::add(Count::ScratchMade, 1);
        } else {
            bv_cpu::add(Count::ScratchReused, 1);
            bv_cpu::add(Count::ScratchSpared, len as u64);
        }
        Scratch { bytes, len, stage: Some(stage) }
    }

    /// Only the first `len` bytes are the request's.
    pub(super) fn truncate(&mut self, len: usize) {
        self.len = self.len.min(len);
    }
}

impl Deref for Scratch {
    type Target = [u8];

    fn deref(&self) -> &[u8] {
        &self.bytes[..self.len]
    }
}

impl DerefMut for Scratch {
    fn deref_mut(&mut self) -> &mut [u8] {
        &mut self.bytes[..self.len]
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let Some(stage) = self.stage else { return };
        // (One of the same stage given back meanwhile: the larger stays.)
        let other = take(stage);
        let bytes = std::mem::take(&mut self.bytes);
        let bytes = if other.len() > bytes.len() { other } else { bytes };
        bv_cpu::scratch_kept(bytes.len() as i64);
        WORKERS.with_borrow_mut(|kept| kept[stage as usize] = bytes);
    }
}

/// A compressed request's bytes: the title's own, or in a buffer.
pub(super) enum Source {
    Title(&'static [u8]),
    Buffer(Scratch),
}

impl Deref for Source {
    type Target = [u8];

    fn deref(&self) -> &[u8] {
        match self {
            Source::Title(bytes) => bytes,
            Source::Buffer(bytes) => bytes,
        }
    }
}

/// Fills `out` by `read` into a buffer beside it, and copies them in once
/// they are all there: after a failed read `out` is as it was.
pub(super) fn beside(
    out: &mut [u8],
    keep: bool,
    read: impl FnOnce(&mut [u8]) -> Result<(), HRESULT>,
) -> Result<usize, HRESULT> {
    let mut bytes = Scratch::new(Stage::Source, out.len(), keep);
    read(&mut bytes)?;
    out.copy_from_slice(&bytes);
    Ok(out.len())
}

#[cfg(test)]
mod tests {
    use super::super::END_OF_FILE;
    use super::*;

    /// The bytes the worker (this test's thread) keeps for each stage.
    fn kept() -> [usize; 2] {
        WORKERS.with_borrow(|kept| [kept[0].len(), kept[1].len()])
    }

    /// Lets go what a test before on this thread left.
    fn empty() {
        drop((take(Stage::Source), take(Stage::Intermediate)));
    }

    #[test]
    fn a_kept_buffer_serves_the_next_request() {
        empty();
        let mut first = Scratch::new(Stage::Source, 100_000, true);
        assert!(first.len() == 100_000 && first.iter().all(|&b| b == 0));
        first.fill(7);
        let at = first.as_ptr();
        drop(first);
        assert_eq!(kept(), [128 << 10, 0]);
        // A smaller one sees its own length only, in the same memory.
        let mut second = Scratch::new(Stage::Source, 10, true);
        assert_eq!((second.len(), second.as_ptr()), (10, at));
        // The other stage has its own, and one more of the same is new.
        let between = Scratch::new(Stage::Intermediate, 10, true);
        let third = Scratch::new(Stage::Source, 10, true);
        assert!(between.as_ptr() != at && third.as_ptr() != at);
        second.truncate(4);
        assert_eq!(second.len(), 4);
        second.truncate(9);
        assert_eq!(second.len(), 4);
        // Of two given back the larger stays.
        drop(second);
        drop(third);
        drop(between);
        assert_eq!(kept(), [128 << 10, LEAST]);
        assert_eq!(Scratch::new(Stage::Source, 100_000, true).as_ptr(), at);
    }

    #[test]
    fn a_large_buffer_goes_and_the_kept_one_stays() {
        empty();
        drop(Scratch::new(Stage::Source, 1, true));
        assert_eq!(kept(), [LEAST, 0]);
        for len in [KEPT + 1, 9 << 20] {
            let large = Scratch::new(Stage::Source, len, true);
            assert!(large.len() == len && large.iter().all(|&b| b == 0));
            drop(large);
            assert_eq!(kept(), [LEAST, 0]);
        }
        drop(Scratch::new(Stage::Source, KEPT, true));
        assert_eq!(kept(), [KEPT, 0]);
        assert!(Scratch::new(Stage::Source, 0, true).is_empty());
    }

    /// With the cut off a buffer is zeroed and goes, and the kept one with it.
    #[test]
    fn without_the_cut_nothing_is_kept() {
        for stage in [Stage::Source, Stage::Intermediate] {
            Scratch::new(stage, 5000, true).fill(9);
            let mut plain = Scratch::new(stage, 5000, false);
            assert!(plain.iter().all(|&b| b == 0));
            plain.fill(9);
            drop(plain);
            // (One taken before the cut went off comes back once, and goes at the next.)
            let before = Scratch::new(stage, 5000, true);
            drop(Scratch::new(stage, 5000, false));
            drop(before);
            drop(Scratch::new(stage, 5000, false));
        }
        assert_eq!(kept(), [0, 0]);
    }

    /// A read that fails or ends short, after another request's bytes were in
    /// the buffer: the destination is as it was, with the cut and without;
    /// the next that succeeds gives its own bytes alone.
    #[test]
    fn a_failed_read_shows_nobody_elses_bytes() {
        for keep in [true, false, true] {
            let mut out = vec![0x11; 3000];
            let whole = |b: &mut [u8]| {
                b.fill(0xEE);
                Ok(())
            };
            assert_eq!(beside(&mut out, keep, whole), Ok(3000));
            assert!(out.iter().all(|&b| b == 0xEE));
            for part in [0, 1, 1700, 2999] {
                let mut out = vec![0x11; 3000];
                let short = |b: &mut [u8]| {
                    b[..part].fill(0x22);
                    Err(END_OF_FILE)
                };
                assert_eq!(beside(&mut out, keep, short), Err(END_OF_FILE));
                assert!(out.iter().all(|&b| b == 0x11), "{part} bytes read");
            }
            let mut out = vec![0x11; 2000];
            assert_eq!(beside(&mut out, keep, whole), Ok(2000));
            assert!(out.iter().all(|&b| b == 0xEE));
        }
    }

    /// A stream that ends short of its buffer: what follows it is not shown.
    #[test]
    fn past_a_short_stream_nothing_is_seen() {
        Scratch::new(Stage::Intermediate, 4000, true).fill(0xEE);
        let mut raw = vec![0u8; 200];
        let (stream, rc) = zlib_rs::compress_slice(&mut raw, &[5; 600], zlib_rs::DeflateConfig::new(6));
        assert_eq!(rc, zlib_rs::ReturnCode::Ok);
        let ways: [fn(&[u8], &mut [u8]) -> Result<usize, HRESULT>; 2] = [super::super::inflate_into, |stream, out| {
            super::super::inflate::fast_into(stream, out).ok_or(END_OF_FILE)
        }];
        for inflate in ways {
            let mut packed = Scratch::new(Stage::Intermediate, 4000, true);
            let n = inflate(stream, &mut packed).unwrap();
            packed.truncate(n);
            assert_eq!(packed[..], [5u8; 600]);
        }
    }
}
