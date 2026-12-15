//! C3DROPIT (`sixty::CUT_AUDIO`): the sample buffers of XMA voices, kept when
//! a voice is disabled for the next ones enabled. The title enables and
//! disables contexts on its mixer thread, and the process heap's lock is
//! every thread's. The samples are the same: the buffers are emptied.
//!
//! From the fork DropItLikeItsHot (2409bb1, `audio/pool.rs`), which has it
//! from larp-dan's nerr-fork, there after gamingwithhomie's larp #763 by
//! DavidDsz. GPL-3.0-or-later. Without its taking a voice enabled during a
//! pass into that pass, a change of behaviour. See
//! docs/topics/dropit-ports.md "cpu".

use std::collections::VecDeque;
use std::sync::Mutex;

use larp_formats::xma;

use super::{SAMPLES_PER_BLOCK, lock};

static SPARE: Mutex<Vec<(VecDeque<i16>, Vec<i16>)>> = Mutex::new(Vec::new());

/// Pairs kept, more than the title plays voices at once; one is 5 KB.
const KEPT: usize = 512;

/// A voice's samples on their way out and the frame being decoded, both
/// empty, with room for two channels.
pub(super) fn take() -> (VecDeque<i16>, Vec<i16>) {
    let spare = lock(&SPARE).pop();
    spare.unwrap_or_else(|| {
        (
            VecDeque::with_capacity(2 * xma::FRAME_SAMPLES + SAMPLES_PER_BLOCK),
            Vec::with_capacity(2 * xma::FRAME_SAMPLES),
        )
    })
}

/// A disabled voice's.
pub(super) fn give(mut pcm: VecDeque<i16>, mut frame: Vec<i16>) {
    pcm.clear();
    frame.clear();
    let mut spare = lock(&SPARE);
    if spare.len() < KEPT {
        spare.push((pcm, frame));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn buffers_come_back_empty() {
        let (mut pcm, mut frame) = take();
        pcm.extend([1i16; 300]);
        frame.extend([2i16; 300]);
        give(pcm, frame);
        for _ in 0..3 {
            let (pcm, frame) = take();
            assert!(pcm.is_empty() && frame.is_empty());
            assert!(frame.capacity() >= 2 * xma::FRAME_SAMPLES || frame.capacity() >= 300);
        }
    }
}
