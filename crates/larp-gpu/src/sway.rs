//! C3LIGHT: the host's side of the leaves' motion (`larp_shader` `emit/by_hash/sway.rs`, docs/topics/grain.md "Leaves and their
//! motion"): the word that says whether a program's previous position has the sway of the frame before, and how many take it.
//!
//! On unless a trial says `leafsway=0` ([`crate::trial`]); `LARP_LEAF_SWAY=0` leaves the title's programs as they are, and then
//! nothing here is asked. The line every ten seconds:
//! `leaf sway: 23 programs, binds a frame 412, of them 412 with last frame's sway`.

use std::collections::BTreeSet;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::time::{Duration, Instant};

use larp_shader::RootType;
use larp_shader::emit::{HostShader, USER_LEAF_SWAY};

use crate::trial::{self, Name};

/// The programs pipelines were made with, by the length and the sum of their code.
static PROGRAMS: Mutex<BTreeSet<(usize, u64)>> = Mutex::new(BTreeSet::new());
/// Stages bound with the title's previous position and with ours.
static BINDS: [AtomicU64; 2] = [const { AtomicU64::new(0) }; 2];

/// The value of this module's word; `None`: another's.
#[inline]
pub(crate) fn word(kind: u32) -> Option<u32> {
    (kind == USER_LEAF_SWAY).then(|| {
        let ours = trial::on(Name::LeafSway, true);
        BINDS[usize::from(ours)].fetch_add(1, Relaxed);
        u32::from(ours)
    })
}

/// A pipeline is made with `host`.
pub(crate) fn made(host: &HostShader) {
    if host.user_data.iter().any(|u| u.root == RootType::Other(USER_LEAF_SWAY)) {
        let sum = host.dxil.iter().fold(0u64, |h, &b| (h ^ u64::from(b)).wrapping_mul(0x0000_0100_0000_01b3));
        PROGRAMS.lock().unwrap_or_else(|e| e.into_inner()).insert((host.dxil.len(), sum));
    }
}

/// Every frame ([`crate::trial::frame`]'s caller): the line.
pub fn frame() {
    static SINCE: Mutex<Option<(Instant, u64)>> = Mutex::new(None);
    let mut since = SINCE.lock().unwrap_or_else(|e| e.into_inner());
    let (began, frames) = since.get_or_insert_with(|| (Instant::now(), 0));
    *frames += 1;
    if began.elapsed() < Duration::from_secs(10) {
        return;
    }
    let [title, ours] = [&BINDS[0], &BINDS[1]].map(|n| n.swap(0, Relaxed));
    let programs = PROGRAMS.lock().unwrap_or_else(|e| e.into_inner()).len();
    if title + ours > 0 {
        let [all, ours] = [title + ours, ours].map(|n| n / *frames);
        tracing::info!("leaf sway: {programs} programs, binds a frame {all}, of them {ours} with last frame's sway");
    }
    *since = None;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_word_is_on_without_a_trial() {
        assert_eq!(word(USER_LEAF_SWAY), Some(1));
        assert_eq!(word(larp_shader::emit::USER_GROUP_BASE), None);
        assert!(BINDS[1].load(Relaxed) > 0);
    }
}
