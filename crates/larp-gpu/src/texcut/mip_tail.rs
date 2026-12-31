//! C3HUNT: the submit thread's mip work in one linked benchmark interval.
//! Timings partition PartMips, including the independent audit of queued work.
use super::{Stage, nanos};
use crate::{mips::Op, texevents::Hosted};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Instant;
use windows::Win32::Graphics::Direct3D12::ID3D12Resource;

pub(crate) fn enabled() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var("LARP_BENCH_MIPS").as_deref() == Ok("1"))
}

#[repr(usize)]
pub(crate) enum Part {
    Take, Open, Search, Resolve, Record, Execute, Publish, Audit, Release,
}
const TIMES: usize = Part::Release as usize + 1;
const FIELDS: usize = TIMES + 12;
pub(crate) const HEADER: &str = ",mip_check,mip_take_ns,mip_open_ns,mip_search_ns,mip_resolve_ns,mip_record_ns,\
    mip_execute_ns,mip_publish_ns,mip_audit_ns,mip_release_ns,mip_lists,mip_ops,mip_resources,mip_search_steps,\
    mip_shows,mip_upload_regions,mip_copy_regions,mip_barriers,mip_at_drain_ns,mip_early_wait_ns,\
    mip_indexed,mip_saved_steps";

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Totals {
    counts: [u64; FIELDS],
    submissions: u64,
    errors: u64,
}

const EMPTY: Totals = Totals { counts: [0; FIELDS], submissions: 0, errors: 0 };
static TOTALS: Mutex<Totals> = Mutex::new(EMPTY);

pub(crate) fn snapshot() -> Totals {
    *TOTALS.lock().unwrap_or_else(|e| e.into_inner())
}

pub(crate) fn delta(before: Totals, now: Totals, submissions: u64, ns: u64) -> Result<[u64; FIELDS], &'static str> {
    if now.submissions.checked_sub(before.submissions) != Some(submissions) {
        return Err("partial");
    }
    if now.errors != before.errors {
        return Err("work");
    }
    let mut d = now.counts;
    for (n, base) in d.iter_mut().zip(before.counts) {
        *n = n.checked_sub(base).ok_or("reset")?;
    }
    if d[..TIMES].iter().copied().try_fold(0u64, u64::checked_add) != Some(ns) {
        return Err("sum");
    }
    Ok(d)
}

pub(crate) struct Probe {
    last: Option<Instant>,
    totals: Totals,
    searches: usize,
    misses: usize,
    steps: usize,
    nested: [u64; 2],
}

fn nested() -> [u64; 2] {
    [super::N::AtDrainNs, super::N::WaitNs].map(|n| super::COUNTS[n as usize].load(super::Relaxed))
}

impl Probe {
    pub(crate) fn begin(stage: &Stage) -> Self {
        let last = stage.1.filter(|_| enabled());
        Self {
            last, totals: EMPTY, searches: 0, misses: 0, steps: 0,
            nested: if last.is_some() { nested() } else { [0; 2] },
        }
    }

    pub(crate) fn end(&mut self, phase: Part) {
        if let Some(last) = &mut self.last {
            let now = Instant::now();
            self.totals.counts[phase as usize] += nanos(now - *last);
            *last = now;
        }
    }

    pub(crate) fn found(&mut self, index: Option<usize>, len: usize, indexed: bool) {
        self.searches += 1;
        self.misses += usize::from(index.is_none());
        let steps = index.map_or(len, |i| i + 1);
        if indexed {
            self.totals.counts[TIMES + 10] += 1;
            self.totals.counts[TIMES + 11] += steps as u64;
        } else {
            self.steps += steps;
        }
        self.end(Part::Search);
    }

    /// Validate the operations in their original order, while the owners are still held.
    pub(crate) fn audit(
        &mut self, ops: &[Op], resources: usize, buffers: &[ID3D12Resource],
        shows: &[(u64, Arc<Hosted>)], issued: [usize; 3], index_ok: impl FnOnce() -> bool,
    ) {
        if self.last.is_none() {
            return;
        }
        let [uploads, copies, barriers] = issued;
        let (mut up, mut cp, mut regions, mut levels, mut published) = (0, 0, 0, 0, 0);
        let mut valid = index_ok();
        for op in ops {
            match op {
                Op::Upload { buffer, copies, .. } => {
                    valid &= buffers.get(up) == Some(buffer);
                    up += 1;
                    regions += copies.len();
                }
                Op::Copy { subresources, .. } => {
                    cp += 1;
                    levels += subresources.len();
                }
                Op::Shows { handle, hosted } => {
                    valid &= shows.get(published).is_some_and(|(h, t)| h == handle && Arc::ptr_eq(t, hosted));
                    published += 1;
                }
            }
        }
        let c = self.totals.counts;
        valid &= c[TIMES + 10] <= self.searches as u64;
        valid &= up == buffers.len() && published == shows.len() && uploads == regions && copies == levels
            && self.searches == ops.len() + cp && self.misses == resources;
        self.totals.errors = u64::from(!valid);
        let work = [1, ops.len(), resources, self.steps, published, uploads, copies, barriers];
        self.totals.counts[TIMES..TIMES + 8].copy_from_slice(&work.map(|n| n as u64));
        self.end(Part::Audit);
    }

    /// Use the original final PartMips timestamp even when no work was queued.
    pub(crate) fn finish(mut self, stage: &Stage, phase: Part) {
        let (Some(last), Some(end)) = (self.last, stage.0) else { return };
        self.totals.counts[phase as usize] += nanos(end - last);
        for (i, n) in nested().into_iter().enumerate() {
            self.totals.counts[TIMES + 8 + i] = n.saturating_sub(self.nested[i]);
        }
        let mut total = TOTALS.lock().unwrap_or_else(|e| e.into_inner());
        total.submissions += 1;
        total.errors += self.totals.errors;
        for (sum, n) in total.counts.iter_mut().zip(self.totals.counts) {
            *sum += n;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bench_link_mips_uses_only_complete_checked_intervals() {
        assert_eq!(HEADER.matches(',').count(), FIELDS + 1);
        let mut end = EMPTY;
        end.submissions = 2;
        end.counts[Part::Search as usize] = 100;
        end.counts[Part::Resolve as usize] = 200;
        end.counts[TIMES] = 1;
        assert_eq!(delta(EMPTY, end, 2, 300), Ok(end.counts));
        assert_eq!(delta(EMPTY, end, 2, 301), Err("sum"));
        assert_eq!(delta(EMPTY, end, 1, 300), Err("partial"));
        let mut reset = end;
        reset.counts[TIMES] = 0;
        assert_eq!(delta(end, reset, 0, 0), Err("reset"));
        end.errors = 1;
        assert_eq!(delta(EMPTY, end, 2, 300), Err("work"));
        assert_eq!(delta(end, end, 0, 0), Ok(EMPTY.counts));
    }
}
