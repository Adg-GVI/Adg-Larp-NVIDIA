//! C3LIGHT: the host's side of the far cut (`larp_shader` `emit/by_hash/farcut.rs`, docs/topics/grain.md "Far netting"):
//! the word that says how the title's programs decide whether a pixel of a net or a fence is there where the holes are smaller
//! than a pixel, and how many take it. And the word that says how steep the leaves of plants fade by the same lot
//! (`emit/by_hash/leafcut.rs`, "Leaves").
//!
//! Ours while DLSS answers, with Ray Reconstruction or without, waves of [`WAVES`] pixels; the title's lot with its own upscaling,
//! which averages it, and with FSR, where ours was not tried.
//! A trial says `farcut=<pixels>` ([`crate::trial`]), 0 for the title's; `LARP_FAR_CUT=0` leaves the title's programs as they
//! are, and then nothing here is asked. The line every ten seconds:
//! `far cut: 41 programs, binds a frame 230, of them 230 by waves of 48 pixels`.
//! For leaves the same, but with every upscaler, the title's own as well: a trial's `leafcut=<times steeper>`, `LARP_LEAF_CUT=0`, and
//! `leaf cut: 5 programs, binds a frame 60, of them 60 with a fade 8 times as steep`.

use std::collections::BTreeSet;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::time::{Duration, Instant};

use larp_shader::RootType;
use larp_shader::emit::{HostShader, USER_FAR_CUT, USER_LEAF_CUT};

use crate::trial::{self, Name};

/// The pixels of the render from one wave to the next.
const WAVES: f32 = 48.0;
/// How many times steeper than the title's the leaves fade.
const STEEP: f32 = 8.0;

/// One of the two rules: its programs, by the length and the sum of their code, and the stages bound with the title's rule and with ours.
struct Rule {
    kind: u32,
    programs: Mutex<BTreeSet<(usize, u64)>>,
    binds: [AtomicU64; 2],
}

const fn rule(kind: u32) -> Rule {
    Rule { kind, programs: Mutex::new(BTreeSet::new()), binds: [const { AtomicU64::new(0) }; 2] }
}

static NETS: Rule = rule(USER_FAR_CUT);
static LEAVES: Rule = rule(USER_LEAF_CUT);

impl Rule {
    fn word(&self, word: u32) -> u32 {
        self.binds[usize::from(word != 0)].fetch_add(1, Relaxed);
        word
    }

    /// Since the last time: how many programs there are, and the binds a frame, all of them and ours; `None`: none.
    fn told(&self, frames: u64) -> Option<(usize, u64, u64)> {
        let [title, ours] = [&self.binds[0], &self.binds[1]].map(|n| n.swap(0, Relaxed));
        let programs = self.programs.lock().unwrap_or_else(|e| e.into_inner()).len();
        (title + ours > 0).then(|| (programs, (title + ours) / frames, ours / frames))
    }
}

fn waves() -> f32 {
    trial::value(Name::FarCut).unwrap_or(if crate::dlss::evens() { WAVES } else { 0.0 })
}

fn steep() -> f32 {
    trial::value(Name::LeafCut).unwrap_or(STEEP)
}

/// The word for waves of `pixels`.
fn word_of(pixels: f32) -> u32 {
    if pixels >= 1.0 { (1.0 / pixels).to_bits() } else { 0 }
}

/// The word for a fade `times` as steep.
fn steep_of(times: f32) -> u32 {
    if times >= 1.0 { times.to_bits() } else { 0 }
}

/// The value of this module's words; `None`: another's.
#[inline]
pub(crate) fn word(kind: u32) -> Option<u32> {
    match kind {
        USER_FAR_CUT => Some(NETS.word(word_of(waves()))),
        USER_LEAF_CUT => Some(LEAVES.word(steep_of(steep()))),
        _ => None,
    }
}

/// A pipeline is made with `host`.
pub(crate) fn made(host: &HostShader) {
    for rule in [&NETS, &LEAVES] {
        if host.user_data.iter().any(|u| u.root == RootType::Other(rule.kind)) {
            let sum = host.dxil.iter().fold(0u64, |h, &b| (h ^ u64::from(b)).wrapping_mul(0x0000_0100_0000_01b3));
            rule.programs.lock().unwrap_or_else(|e| e.into_inner()).insert((host.dxil.len(), sum));
        }
    }
}

/// Every frame ([`crate::trial::frame`]'s caller): the lines.
pub fn frame() {
    static SINCE: Mutex<Option<(Instant, u64)>> = Mutex::new(None);
    let mut since = SINCE.lock().unwrap_or_else(|e| e.into_inner());
    let (began, frames) = since.get_or_insert_with(|| (Instant::now(), 0));
    *frames += 1;
    if began.elapsed() < Duration::from_secs(10) {
        return;
    }
    if let Some((programs, all, ours)) = NETS.told(*frames) {
        tracing::info!("far cut: {programs} programs, binds a frame {all}, of them {ours} by waves of {} pixels", waves());
    }
    if let Some((programs, all, ours)) = LEAVES.told(*frames) {
        tracing::info!("leaf cut: {programs} programs, binds a frame {all}, of them {ours} with a fade {} times as steep", steep());
    }
    *since = None;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn c3light_the_word_of_the_far_cut() {
        assert_eq!(word_of(0.0), 0);
        assert_eq!(word_of(f32::NAN), 0);
        assert_eq!(f32::from_bits(word_of(96.0)), 1.0 / 96.0);
        assert!(word(USER_FAR_CUT).is_some());
        assert_eq!([0.0, f32::NAN, 0.5].map(steep_of), [0; 3]);
        assert_eq!(f32::from_bits(steep_of(8.0)), 8.0);
        assert!(word(USER_LEAF_CUT).is_some());
        assert_eq!(word(larp_shader::emit::USER_LEAF_SWAY), None);
    }
}
