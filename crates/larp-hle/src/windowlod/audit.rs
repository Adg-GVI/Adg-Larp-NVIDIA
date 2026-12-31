//! Dev-only probes. Aggregate scalar evidence, never keep title addresses.
use super::{BTreeMap, Cols, Row, Sample, Stage, Table, capture, repair::MATCHES, rooms};
use std::sync::OnceLock;

const LIMIT: usize = 1024;

impl Sample {
    fn compare(table: &Table, r: &Row) -> Self {
        let stage = match table.slots.get(&r.slot) {
            None => Stage::Unregistered,
            Some(m) if m.owner != r.owner => Stage::Owner,
            Some(m) if m.parent != r.parent_instance => Stage::Parent,
            Some(m) if m.place != r.place => Stage::Place,
            Some(_) if r.child.count == 0 => Stage::ChildOut,
            Some(_) if r.parent.count == 0 => Stage::ParentOut,
            Some(_) => Stage::Same,
        };
        Self {
            ticket: r.child.ticket,
            parent: r.parent_instance,
            slots: table.groups.get(&r.parent_instance).map_or(0, Vec::len),
            dictionary: r.child.count,
            stage,
        }
    }
}

#[derive(Default)]
struct Counts {
    total: usize,
    dropped: usize,
    counts: BTreeMap<Sample, usize>,
}

impl Counts {
    fn push(&mut self, sample: Sample) {
        self.total += 1;
        if self.counts.len() >= LIMIT && !self.counts.contains_key(&sample) {
            self.dropped += 1;
        } else {
            *self.counts.entry(sample).or_default() += 1;
        }
    }
    fn checked(&self) -> bool {
        self.dropped == 0 && self.total == self.counts.values().sum::<usize>()
    }
    fn show(&self, label: &str) {
        // Bound the size of each log line. The key is the parent instance,
        // even for separate groups sharing a ticket in one report.
        let mut lines = String::new();
        for (r, times) in &self.counts {
            use std::fmt::Write;
            let _ = write!(
                lines,
                " {}@{:x}={:?}({}/{})x{}",
                r.ticket, r.parent, r.stage, r.slots, r.dictionary, times
            );
            if lines.len() >= 1700 {
                tracing::info!(
                    "C3HUNT LOD audit {label} ticket@parent=stage(reg/dict)xcount{lines}"
                );
                lines.clear();
            }
        }
        if !lines.is_empty() {
            tracing::info!("C3HUNT LOD audit {label} ticket@parent=stage(reg/dict)xcount{lines}");
        }
    }
}

#[derive(Default)]
pub(super) struct Slice {
    changes: super::repair::Changes,
    unbalanced: bool,
    scanned: usize,
    wraps: usize,
    other: usize,
    failed: usize,
    matched: usize,
    rows: [Sample; MATCHES],
    n: usize,
}

fn enabled() -> bool {
    static AUDIT: OnceLock<bool> = OnceLock::new();
    *AUDIT.get_or_init(|| std::env::var("LARP_LOD_AUDIT").as_deref() == Ok("1"))
}

pub(super) fn scan(table: &mut Table, cols: &Cols, key: u64) -> Slice {
    let mut slice = Slice::default();
    let probing = enabled();
    let strip = super::repair::scan(table, cols, key, |table, slot, columns| {
        if probing {
            // Report the pre-repair state. Only the optional audit walks assets.
            let (owner, c, k, radius) = columns;
            match capture(owner, slot, slot / rooms::BATCH, c, k, radius) {
                None => slice.failed += 1,
                Some(None) => slice.other += 1,
                Some(Some(r)) => {
                    slice.rows[slice.n] = Sample::compare(table, &r);
                    slice.n += 1;
                }
            }
        }
    });
    slice.changes = strip.changes;
    slice.unbalanced = strip.unbalanced;
    slice.scanned = strip.scanned;
    slice.wraps = strip.wraps;
    slice.matched = strip.matched;
    slice
}

#[derive(Default)]
pub(super) struct Report {
    changes: super::repair::Changes,
    unbalanced: usize,
    observed: Counts,
    attempts: Counts,
    scanned: usize,
    wraps: usize,
    other: usize,
    failed: usize,
    matched: usize,
    sum: [u64; 5],
    peak: [u64; 5],
    slowest: Option<Sample>,
}

impl Report {
    pub(super) fn missing(&self) -> usize {
        self.attempts
            .counts
            .iter()
            .filter(|(k, _)| k.stage == Stage::ChildOut)
            .map(|(_, n)| *n)
            .sum()
    }

    pub(super) fn push(&mut self, slice: Slice, attempt: Option<Sample>, stamps: [u64; 5]) {
        self.changes.record(slice.changes);
        self.unbalanced += usize::from(slice.unbalanced);
        self.scanned += slice.scanned;
        self.wraps += slice.wraps;
        self.other += slice.other;
        self.failed += slice.failed;
        self.matched += slice.matched;
        for &r in &slice.rows[..slice.n] {
            self.observed.push(r);
        }
        if let Some(sample) = attempt {
            self.attempts.push(sample);
            if stamps[2] - stamps[1] > self.peak[2] {
                self.slowest = Some(sample);
            }
        }
        let mut previous = 0;
        for (i, end) in stamps.into_iter().enumerate() {
            let us = end - previous;
            self.sum[i] += us;
            self.peak[i] = self.peak[i].max(us);
            previous = end;
        }
    }

    pub(super) fn show(&self, discovery: usize, total: u64) {
        let checked = self.sum.iter().sum::<u64>() == total
            && self.attempts.total == discovery
            && self.attempts.checked()
            && self.observed.checked()
            && self.unbalanced == 0
            && (!enabled() || self.matched == self.observed.total + self.other + self.failed);
        let changes = &self.changes;
        tracing::info!(
            "C3HUNT LOD repair matches={} kept={} other={} added={} replaced={} removed={} refused={} unbalanced={} checked={checked}",
            self.matched,
            changes.kept,
            changes.other,
            changes.added,
            changes.replaced,
            changes.removed,
            changes.refused,
            self.unbalanced
        );
        tracing::info!(
            "C3HUNT LOD stages sky/audit/discover/approve/publish us={:?} peak_us={:?} slow={:?} slots={} wraps={} matches={} other={} failed={} rows={} attempts={} dropped={} checked={checked}",
            self.sum,
            self.peak,
            self.slowest,
            self.scanned,
            self.wraps,
            self.matched,
            self.other,
            self.failed,
            self.observed.total,
            self.attempts.total,
            self.observed.dropped + self.attempts.dropped
        );
        if enabled() {
            self.attempts.show("discover");
            self.observed.show("rows");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::Member;
    use super::*;

    #[test]
    fn lodwatch_auto_audit_attributes_absent_recycled_and_current_rows() {
        let mut table = Table::default();
        let mut r = Row {
            parent_instance: 17,
            owner: 25,
            slot: 2,
            place: 45,
            ..Row::default()
        };
        r.child.ticket = 55;
        r.child.count = 2;
        r.parent.count = 4;
        let m = Member {
            owner: r.owner,
            place: r.place,
            parent: r.parent_instance,
            archetype: 90,
        };
        table.insert(1, Member { owner: 24, ..m });
        let missing = Sample::compare(&table, &r);
        assert_eq!(
            (missing.ticket, missing.slots, missing.dictionary),
            (55, 1, 2)
        );
        assert_eq!(missing.stage, Stage::Unregistered);
        for (member, reason) in [
            (Member { owner: 7, ..m }, Stage::Owner),
            (Member { parent: 8, ..m }, Stage::Parent),
            (Member { place: 9, ..m }, Stage::Place),
            (m, Stage::Same),
        ] {
            table.insert(r.slot, member);
            assert_eq!(Sample::compare(&table, &r).stage, reason);
        }
        r.parent.count = 0;
        assert_eq!(Sample::compare(&table, &r).stage, Stage::ParentOut);
        r.child.count = 0;
        assert_eq!(Sample::compare(&table, &r).stage, Stage::ChildOut);
    }

    #[test]
    fn lodwatch_auto_audit_checks_time_and_detects_capped_reports() {
        let mut report = Report::default();
        let sample = Sample {
            ticket: 2,
            ..Sample::default()
        };
        report.push(Slice::default(), Some(sample), [1, 5, 107, 120, 122]);
        report.push(Slice::default(), None, [2, 4, 4, 24, 25]);
        assert_eq!(report.sum, [3, 6, 102, 33, 3]);
        assert_eq!(report.peak, [2, 4, 102, 20, 2]);
        assert_eq!(report.slowest, Some(sample));
        assert!(report.attempts.checked());
        for i in 1..=LIMIT as u64 {
            report.attempts.push(Sample {
                parent: i,
                ..sample
            });
        }
        assert_eq!(report.attempts.dropped, 1);
        assert_eq!(report.attempts.counts.len(), LIMIT);
        assert!(!report.attempts.checked());
    }
}
