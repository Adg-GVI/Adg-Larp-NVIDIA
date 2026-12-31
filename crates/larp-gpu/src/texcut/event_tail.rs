//! C3HUNT: the submit thread's event work in one linked benchmark interval.
//! PartEvents covers take (including any reads by the submit thread) and the host drain.
//! AtDrain and Wait are overlapping process counters sampled across those two parts.

use super::{COUNTS, N, Stage, mip_tail, nanos};
use crate::texevents::Drained;
use crate::descriptor::host::HostHeap;
use std::sync::{Mutex, atomic::Ordering::Relaxed};
use std::time::Instant;

const FIELDS: usize = 14;
pub(crate) const HEADER: &str = ",event_check,event_take_ns,event_drain_ns,event_at_drain_ns,event_early_wait_ns,\
    event_drains,event_lists,event_metadata_only,event_uploads,event_mirrors,event_unbind,\
    event_submit_mirrors,event_made,event_slot_wait_ns,event_mirror_ns";

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Totals {
    counts: [u64; FIELDS],
    submissions: u64,
}

const EMPTY: Totals = Totals { counts: [0; FIELDS], submissions: 0 };
static TOTALS: Mutex<Totals> = Mutex::new(EMPTY);

pub(crate) fn snapshot() -> Totals {
    *TOTALS.lock().unwrap_or_else(|e| e.into_inner())
}

pub(crate) fn delta(before: Totals, now: Totals, submissions: u64, ns: u64) -> Result<[u64; FIELDS], &'static str> {
    if now.submissions.checked_sub(before.submissions) != Some(submissions) {
        return Err("partial");
    }
    let mut d = now.counts;
    for (n, base) in d.iter_mut().zip(before.counts) {
        *n = n.checked_sub(base).ok_or("reset")?;
    }
    let [take, drain, _, _, drains, lists, metadata, uploads, mirrors, unbind,
        submit, made, wait, wall] = d;
    if take.checked_add(drain) != Some(ns) {
        return Err("sum");
    }
    if drains > submissions || lists.checked_add(metadata) != Some(drains)
        || lists > uploads || (lists == 0) != (uploads == 0)
        || metadata > mirrors.saturating_add(unbind)
        || (drains == 0 && (drain != 0 || mirrors != 0 || unbind != 0))
    {
        return Err("work");
    }
    if submit != mirrors || made > submit || wait > wall || wall > drain || (submit == 0 && wall != 0) {
        return Err("mirrors");
    }
    Ok(d)
}

pub(crate) struct Probe {
    start: Instant,
    taken: Option<Instant>,
    made: u64,
    waited: u64,
    work: [u64; 6],
    mirrors: [u64; 4],
}

impl Probe {
    pub(crate) fn begin(stage: &Stage) -> Option<Self> {
        stage.1.filter(|_| mip_tail::enabled())?;
        Some(Self {
            start: stage.0?,
            taken: None,
            made: COUNTS[N::AtDrainNs as usize].load(Relaxed),
            waited: COUNTS[N::WaitNs as usize].load(Relaxed),
            work: [0; 6],
            mirrors: [0; 4],
        })
    }

    /// One extra clock read only for a nonempty queue. A list is needed only for uploads.
    pub(crate) fn taken(&mut self, d: &Drained) {
        self.taken = Some(Instant::now());
        let list = !d.uploads.is_empty();
        let metadata = !list && (!d.mirrors.is_empty() || !d.unbind.is_empty());
        self.work = [
            1, u64::from(list), u64::from(metadata), d.uploads.len() as u64,
            d.mirrors.len() as u64, d.unbind.len() as u64,
        ];
    }

    pub(crate) fn mirrors(&mut self, handles: Vec<u64>) {
        if handles.is_empty() {
            return;
        }
        let start = Instant::now();
        let made = HostHeap::made_here();
        let waited = HostHeap::waited_here();
        let mut calls = 0;
        for handle in handles {
            crate::descriptor::mirror_now(handle);
            calls += 1;
        }
        self.mirrors = [calls, HostHeap::made_here() - made, HostHeap::waited_here() - waited, nanos(start.elapsed())];
    }

    pub(crate) fn finish(self, stage: &Stage) {
        let Some(end) = stage.0 else { return };
        let split = self.taken.unwrap_or(end);
        let made = COUNTS[N::AtDrainNs as usize].load(Relaxed).wrapping_sub(self.made);
        let waited = COUNTS[N::WaitNs as usize].load(Relaxed).wrapping_sub(self.waited);
        let times = [nanos(split - self.start), nanos(end - split), made, waited];
        let mut total = TOTALS.lock().unwrap_or_else(|e| e.into_inner());
        total.submissions += 1;
        for (sum, n) in total.counts.iter_mut().zip(times.into_iter().chain(self.work).chain(self.mirrors)) {
            *sum += n;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bench_link_events_checks_the_clock_and_queue_mix() {
        assert_eq!(HEADER.matches(',').count(), FIELDS + 1);
        let mut end = Totals { submissions: 3, counts: [110, 30, 7, 9, 2, 1, 1, 20, 2, 0, 2, 1, 0, 21] };
        assert_eq!(delta(EMPTY, end, 3, 140), Ok(end.counts));
        assert_eq!(delta(EMPTY, end, 2, 140), Err("partial"));
        assert_eq!(delta(EMPTY, end, 3, 141), Err("sum"));
        end.counts[8] = 0;
        assert_eq!(delta(EMPTY, end, 3, 140), Err("work"));
        end.counts[9] = 1;
        // The metadata drain is now unbind-only. A stale mirror tally must fail.
        assert_eq!(delta(EMPTY, end, 3, 140), Err("mirrors"));
        end.counts[10..].fill(0);
        assert_eq!(delta(EMPTY, end, 3, 140), Ok(end.counts));
        end.counts[7] = 0;
        assert_eq!(delta(EMPTY, end, 3, 140), Err("work"));
        end.counts = [0; FIELDS];
        end.counts[0] = 100;
        assert_eq!(delta(EMPTY, end, 3, 100), Ok(end.counts));
        end.counts[1] = 1;
        assert_eq!(delta(EMPTY, end, 3, 101), Err("work"));
    }

    #[test]
    fn bench_link_events_counts_every_mirror_once() {
        let mut end = Totals { submissions: 1, counts: [8, 92, 0, 0, 1, 0, 1, 0, 300, 0, 300, 260, 2, 90] };
        assert_eq!(delta(EMPTY, end, 1, 100), Ok(end.counts));
        for (index, bad) in [(10, 299), (11, 301), (12, 91), (13, 93)] {
            let saved = std::mem::replace(&mut end.counts[index], bad);
            assert_eq!(delta(EMPTY, end, 1, 100), Err("mirrors"));
            end.counts[index] = saved;
        }
    }
}
