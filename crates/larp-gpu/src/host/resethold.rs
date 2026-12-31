//! C3HUNT: the title's first native frame after DLAA has a displaced view and wrong exposure
//! (c3hunt41, c3hunt42). Keep the last complete picture on screen for that one flip. The title
//! still submits its work, and the live film and meters see the picture it actually made.

use std::sync::atomic::{AtomicU64, Ordering};

static CANDIDATE: AtomicU64 = AtomicU64::new(0);

fn plain() -> bool {
    !crate::dlssfg::needs_upscaler() && crate::dlssfg::running().is_none() && crate::dlssfg::generated_each() == 0
}

/// Arm at the actual reset, not the setting request. Only the exact next present is eligible.
/// A later reset supersedes this one even when it does not switch upscalers.
pub(crate) fn reset(matches: bool) {
    let next = if matches && plain() { crate::queue::presented().saturating_add(1) } else { 0 };
    CANDIDATE.store(next, Ordering::Release);
    if next != 0 {
        tracing::info!("reset hold: armed after={}", next - 1);
    }
}

/// Read on entry to the title's present, before it can wait on queues.
pub(crate) fn candidate() -> u64 {
    CANDIDATE.load(Ordering::Acquire)
}

#[derive(Default)]
pub(super) struct History {
    last: Option<u64>,
    report: Option<(u64, u64, bool)>,
}

fn eligible(previous: Option<u64>, frame: u64, allowed: bool, plain: bool) -> bool {
    frame > 1 && previous == Some(frame - 1) && allowed && plain
}

impl History {
    pub(super) fn cancel(&mut self) {
        *self = Self::default();
    }

    /// The caller matched the number at entry. Check again in case of an intervening reset.
    pub(super) fn hold(&mut self, frame: u64, allowed: bool) -> bool {
        if CANDIDATE.compare_exchange(frame, 0, Ordering::AcqRel, Ordering::Acquire).is_err() {
            return false;
        }
        let prior = self.last.unwrap_or(0);
        if !eligible(self.last, frame, allowed, plain()) {
            tracing::info!("reset hold: last_dxgi={prior} candidate={frame} cancelled");
            return false;
        }
        #[cfg(feature = "monitors")]
        let held = crate::trial::on(crate::trial::Name::ResetHold, true);
        #[cfg(not(feature = "monitors"))]
        let held = true;
        self.report = Some((prior, frame, held));
        tracing::info!("reset hold: last_dxgi={prior} candidate={frame} held={held}");
        held
    }

    /// A successful call is DXGI acceptance. Physical scanout needs a display trace.
    pub(super) fn sent(&mut self, frame: u64, success: bool) {
        self.last = success.then_some(frame);
        if let Some((prior, candidate, held)) = self.report {
            if !success {
                self.report = None;
                tracing::info!("reset hold: DXGI failed at frame={frame} candidate={candidate}");
            } else if frame > candidate {
                self.report = None;
                tracing::info!("reset hold: last_dxgi={prior} candidate={candidate} held={held} next_dxgi={frame}");
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_consecutive_plain_present_on_the_same_chain_can_be_held() {
        assert!(eligible(Some(4104), 4105, true, true));
        assert!(!eligible(Some(4104), 4106, true, true));
        assert!(!eligible(Some(4104), 4105, false, true));
        assert!(!eligible(Some(4104), 4105, true, false));
        assert!(!eligible(None, 4105, true, true));
    }

    #[test]
    fn a_failed_flip_or_frame_generation_breaks_the_sequence() {
        let mut history = History::default();
        history.sent(4104, true);
        assert!(eligible(history.last, 4105, true, true));
        history.sent(4105, false);
        assert_eq!(history.last, None);
        history.sent(4106, true);
        history.cancel();
        assert_eq!(history.last, None);
    }
}
