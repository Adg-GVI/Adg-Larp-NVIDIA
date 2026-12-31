//! C3HUNT: resident room-light candidates, independently of position, L, radius or trial ticket.
//! No cull inputs change. The survey captures checked metadata, never a borrowed address.
//! The reporter resolves the current streamer slot again before inspecting the materials.
use super::{Layout, bytes, rooms, sky};
use crate::windowlod::groups::{Asset, Cache, Row, Status, assess, capture, complete, identity};
#[cfg(test)]
use super::Materials;
pub(super) mod trial;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::sync::{Mutex, OnceLock};

const MAX_ROWS: usize = 2048;

fn enabled() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var("LARP_LOD_CENSUS").as_deref() == Ok("1"))
}

struct Batch {
    frame: u64,
    source: u64,
    sky: Option<(u32, u32, f32)>,
    matched: usize,
    failed: usize,
    other: usize,
    overflow: usize,
    elapsed_us: u64,
    rows: Vec<Row>,
}

static PENDING: Mutex<Vec<Batch>> = Mutex::new(Vec::new());
static SKIPPED: AtomicUsize = AtomicUsize::new(0);
static BUDGET: AtomicUsize = AtomicUsize::new(0);

/// SAFETY: the title's initialized column slices at the start of this job, for n rows.
pub(super) unsafe fn observe(frame: u64, start: usize, n: usize, layout: Layout) {
    if frame == 0 || frame % 150 != 0 || !enabled() || start > 65535 {
        return;
    }
    let since = std::time::Instant::now();
    let mut batch = Batch {
        frame,
        source: identity(layout.owner.wrapping_sub(start * 8)),
        sky: None,
        matched: 0,
        failed: 0,
        other: 0,
        overflow: 0,
        elapsed_us: 0,
        rows: Vec::new(),
    };
    for i in 0..n {
        // SAFETY: the same initialization and stride as Layout::candidate on columns.
        let word = |at: usize| unsafe { ((at + i * 4) as *const u32).read_unaligned() };
        let class = word(layout.class);
        if class & 0x7f_0000 != 0x21_0000 || word(layout.category) & 0x3800_0000 != 0x2800_0000 {
            continue;
        }
        batch.matched += 1;
        if BUDGET.fetch_add(1, Relaxed) >= MAX_ROWS {
            batch.overflow += 1;
            continue;
        }
        // SAFETY: i is a live owner column index. Pointees use checked copies only.
        let owner = unsafe { ((layout.owner + 8 * i) as *const usize).read_unaligned() };
        match capture(owner, start + i, start, class, word(layout.category), word(layout.radius)) {
            Some(Some(row)) => batch.rows.push(row),
            Some(None) => batch.other += 1,
            None => batch.failed += 1,
        }
    }
    if batch.matched > 0 {
        batch.sky = sky();
        batch.elapsed_us = since.elapsed().as_micros() as u64;
        let mut pending = PENDING.lock().unwrap_or_else(|e| e.into_inner());
        if pending.len() < MAX_ROWS {
            pending.push(batch);
        } else {
            SKIPPED.fetch_add(1, Relaxed);
        }
    }
}

// One real parent at a time. Never combine unrelated occurrences of the same ticket.
// A repeated cull of an identical row is counted separately and cannot fill holes.
type Groups = BTreeMap<(u64, u64), Vec<Row>>;

fn unique(rows: &mut Vec<Row>) -> usize {
    let count = rows.len();
    rows.sort_by_key(|r| (r.slot, r.owner));
    rows.dedup();
    count - rows.len()
}

fn report(frame: u64, batches: Vec<Batch>, dropped: usize) {
    let since = std::time::Instant::now();
    let mut groups = Groups::new();
    let mut cache = Cache::default();
    let (mut matched, mut failed, mut overflow, mut other, mut identified, mut worker_us) = (0, 0, 0, 0, 0, 0);
    let sky = batches[0].sky;
    let mut same_sky = true;
    for batch in batches {
        same_sky &= batch.sky == sky;
        matched += batch.matched;
        failed += batch.failed;
        overflow += batch.overflow;
        other += batch.other;
        identified += batch.rows.len();
        worker_us += batch.elapsed_us;
        for row in batch.rows {
            groups.entry((batch.source, row.parent_instance)).or_default().push(row);
        }
    }
    let mut counts = [0usize; 7];
    let (mut repeated, mut unique_rows, mut eligible_rows, mut shown) = (0, 0, 0, 0);
    let mut jobs = BTreeSet::new();
    let mut tickets = BTreeSet::new();
    let mut plans = Vec::new();
    let mut instances = BTreeMap::<u32, BTreeSet<(u64, u64)>>::new();
    for (&(source, instance), rows) in &mut groups {
        for r in rows.iter() {
            instances.entry(r.child.ticket).or_default().insert((source, instance));
        }
        repeated += unique(rows);
        unique_rows += rows.len();
        let (status, rooms, powered) = assess(rows, &mut cache);
        counts[status as usize] += 1;
        if status != Status::Eligible {
            continue;
        }
        let first = rows[0];
        let ticket = first.child.ticket;
        if trial::enabled()
            && let Some(group) = trial::Group::surveyed(source, rows, &cache)
        {
            plans.push((ticket, group));
        }
        eligible_rows += rows.len();
        tickets.insert(ticket);
        for r in rows.iter() {
            jobs.insert((source, r.job));
        }
        if shown < 12 {
            shown += 1;
            let xyz = first.centre.map(f32::from_bits);
            let parent = (first.parent.ticket, first.parent.index, first.parent.item);
            let geometry = (first.distance, f32::from_bits(first.radius));
            tracing::info!(
                frame,
                source,
                instance,
                pool = first.pool,
                ticket,
                item = first.child.item,
                ?parent,
                ?xyz,
                ?geometry,
                rows = rows.len(),
                rooms,
                powered,
                "C3HUNT LOD census eligible"
            );
        }
    }
    let checked = matched == identified + other + overflow + failed
        && identified == unique_rows + repeated
        && groups.len() == counts.iter().sum::<usize>()
        && eligible_rows <= unique_rows
        && tickets.len() <= counts[Status::Eligible as usize];
    let night = same_sky && sky.is_some_and(|(_, _, z)| z < 0.0);
    if trial::enabled() {
        let safe = checked && night && dropped == 0 && overflow == 0 && failed == 0 && cache.capped == 0;
        let plans = plans
            .into_iter()
            .filter(|(ticket, _)| safe && instances[ticket].len() == 1)
            .map(|(_, g)| g)
            .collect();
        trial::publish(frame, plans);
    }
    let report_us = since.elapsed().as_micros();
    tracing::info!(
        "C3HUNT LOD census frame={frame} sky={sky:?} same_sky={same_sky} night={night} matched={matched} other={other} failed={failed} overflow={overflow} identified={identified} repeated={repeated} unique={unique_rows} groups={} missing/incomplete/changed/parent/noRoom/noPower/eligible={counts:?} tickets={} eligible_rows={eligible_rows} jobs={} shown={shown} inspected={} hits={} capped={} worker_us={worker_us} report_us={report_us} checked={checked}",
        groups.len(),
        tickets.len(),
        jobs.len(),
        cache.keys.len(),
        cache.hits,
        cache.capped
    );
}

pub(super) fn line() {
    if !enabled() {
        return;
    }
    let now = crate::frame::current();
    let mut ready = BTreeMap::<u64, Vec<Batch>>::new();
    {
        let mut pending = PENDING.lock().unwrap_or_else(|e| e.into_inner());
        BUDGET.store(0, Relaxed);
        for batch in std::mem::take(&mut *pending) {
            if batch.frame.saturating_add(2) < now {
                ready.entry(batch.frame).or_default().push(batch);
            } else {
                pending.push(batch);
            }
        }
    }
    let dropped = SKIPPED.swap(0, Relaxed);
    if dropped != 0 {
        tracing::info!(dropped, "C3HUNT LOD census overflow; skip this sample");
    }
    for (frame, batches) in ready {
        report(frame, batches, dropped)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pair() -> [Row; 2] {
        [0u8, 1].map(|index| Row {
            child: Asset {
                ticket: 1,
                index,
                item: 2,
                count: 2,
                ..Asset::default()
            },
            parent: Asset {
                ticket: 3,
                item: 4,
                count: 1,
                ..Asset::default()
            },
            parent_instance: 17,
            slot: index as usize,
            owner: 80 + u64::from(index),
            power: Some(true),
            ..Row::default()
        })
    }

    #[test]
    fn lodwatch_census_cannot_mix_instances_or_recycled_slots() {
        let [a, b] = pair();
        assert!(complete(&[a, b]));
        for wrong in [
            Row { parent_instance: 18, ..b },
            Row { pool: 99, ..b },
            Row {
                child: Asset { item: 42, ..b.child },
                ..b
            },
            Row { child: a.child, ..b },
            Row { owner: a.owner, ..b },
            Row { slot: a.slot, ..b },
        ] {
            assert!(!complete(&[a, wrong]));
        }
        let mut rows = vec![a, a];
        assert_eq!(unique(&mut rows), 1);
        assert!(!complete(&rows));
    }

    #[test]
    fn lodwatch_census_requires_lost_material_and_real_power() {
        let mut rows = pair();
        let plain = Materials {
            count: 1,
            dictionary: 1,
            first: 1,
            room: 0,
            plain: 1,
        };
        let room = Materials {
            room: 1,
            plain: 0,
            ..plain
        };
        let mut cache = Cache::default();
        cache.keys.insert(rows[0].parent, Some(plain));
        cache.keys.insert(rows[0].child, Some(room));
        cache.keys.insert(rows[1].child, Some(plain));
        assert_eq!(assess(&rows, &mut cache), (Status::Eligible, 1, 1));
        rows[0].power = None;
        assert_eq!(assess(&rows, &mut cache).0, Status::NoPower);
        cache.keys.insert(rows[0].parent, Some(room));
        assert_eq!(assess(&rows, &mut cache).0, Status::Parent);
    }
}
