//! Optional monitor counters. The default installation registers no reporting callback.
use super::*;
use std::sync::atomic::AtomicU64;

pub(super) static SEEN: AtomicU64 = AtomicU64::new(0);
pub(super) static MISSED: AtomicU64 = AtomicU64::new(0);
pub(super) static REG_US: AtomicU64 = AtomicU64::new(0);

#[derive(Default)]
pub(super) struct Totals {
    pub approach: approach::Report,
    pub report: audit::Report,
    pub off: usize,
    pub tickets: BTreeMap<(u32, usize), usize>,
    pub submits: usize,
    pub trials: usize,
    pub discovery: usize,
    pub eligible: usize,
    pub expired: usize,
    pub busy: usize,
    pub day: usize,
    pub scheduled: usize,
    pub finished: usize,
    pub incomplete: usize,
    pub groups: usize,
    pub jobs: usize,
    pub expected: usize,
    pub changed: usize,
    pub failed: usize,
    pub worker_us: u64,
    pub us: u64,
    pub peak: u64,
}
static STATS: Mutex<Option<Totals>> = Mutex::new(None);
pub(super) fn add(f: impl FnOnce(&mut Totals)) {
    if !observing() {
        return;
    }
    if let Ok(mut stats) = STATS.lock() {
        f(stats.get_or_insert_with(Totals::default))
    }
}

pub(super) fn line() {
    static LAST: AtomicUsize = AtomicUsize::new(0);
    let Ok(tables) = TABLES.lock() else { return };
    let members = tables.values().map(|t| t.slots.len()).sum::<usize>();
    let parents = tables.values().map(|t| t.groups.len()).sum::<usize>();
    let known = tables.values().map(|t| t.known.len()).sum::<usize>();
    let Ok(pending) = PENDING.lock() else { return };
    let active = pending.len();
    let last = LAST.swap(active, Relaxed);
    drop(tables);
    let Some(s) = STATS.lock().ok().and_then(|mut t| t.take()) else {
        tracing::info!("C3HUNT LOD auto idle members={members} parents={parents} known={known}");
        return;
    };
    drop(pending);
    let checked = last + s.scheduled == active + s.finished
        && s.submits == s.trials + s.off + s.day
        && s.groups == s.tickets.values().sum::<usize>()
        && s.changed
            == s.tickets
                .iter()
                .map(|((_, n), times)| n * times)
                .sum::<usize>()
        && s.changed == s.expected
        && s.failed == 0
        && s.incomplete == 0
        && s.busy == 0;
    tracing::info!(
        "C3HUNT LOD auto registered={} missed={} reg_us={} members={members} parents={parents} known={known} submits={} on={} day={} discovery={} eligible={} expired={} scheduled={} finished={} active={} busy={} incomplete={} groups={} jobs={} expected={} changed={} failed={} checked={checked} plan_us={} peak_us={} worker_us={} off={}",
        SEEN.swap(0, Relaxed),
        MISSED.swap(0, Relaxed),
        REG_US.swap(0, Relaxed),
        s.submits,
        s.trials,
        s.day,
        s.discovery,
        s.eligible,
        s.expired,
        s.scheduled,
        s.finished,
        active,
        s.busy,
        s.incomplete,
        s.groups,
        s.jobs,
        s.expected,
        s.changed,
        s.failed,
        s.us,
        s.peak,
        s.worker_us,
        s.off
    );
    if !s.tickets.is_empty() {
        tracing::info!("C3HUNT LOD applied (ticket,rows):sets={:?}", s.tickets);
    }
    if s.trials != 0 {
        s.report.show(s.discovery, s.us);
        if approach::enabled() {
            s.approach.show(s.report.missing());
        }
    }
}

pub(super) struct Observation {
    begin: Instant,
    sky_us: u64,
    audit_us: u64,
    discovery_us: u64,
    approve_us: u64,
    before: usize,
    expired: usize,
    slice: audit::Slice,
    pub attempt: Option<Sample>,
    pub event: Option<Event>,
}

impl Observation {
    pub fn start(begin: Instant, table: &mut Table, cols: &Cols, key: u64) -> Self {
        let sky_us = begin.elapsed().as_micros() as u64;
        let slice = audit::scan(table, cols, key);
        let audit_us = begin.elapsed().as_micros() as u64;
        Self {
            begin,
            sky_us,
            audit_us,
            discovery_us: 0,
            approve_us: 0,
            before: 0,
            expired: 0,
            slice,
            attempt: None,
            event: None,
        }
    }
    pub fn discovered(&mut self, table: &Table) {
        self.discovery_us = self.begin.elapsed().as_micros() as u64;
        self.before = table.known.len();
    }
    pub fn approved(&mut self, table: &Table) {
        self.approve_us = self.begin.elapsed().as_micros() as u64;
        self.expired = self.before - table.known.len();
    }
    pub fn finish(self, table: &mut Table, eligible: usize, submitted: bool) {
        let us = self.begin.elapsed().as_micros() as u64;
        add(|s| {
            s.submits += 1;
            s.trials += 1;
            s.eligible += eligible;
            s.discovery += usize::from(self.attempt.is_some());
            if let Some(event) = self.event {
                s.approach.record(&mut table.history, event, self.begin);
            }
            s.report.push(
                self.slice,
                self.attempt,
                [
                    self.sky_us,
                    self.audit_us,
                    self.discovery_us,
                    self.approve_us,
                    us,
                ],
            );
            s.expired += self.expired;
            s.us += us;
            s.peak = s.peak.max(us);
            s.scheduled += usize::from(submitted);
            s.busy += usize::from(eligible > 0 && !submitted);
        });
    }
}
