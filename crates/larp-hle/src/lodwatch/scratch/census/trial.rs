//! C3HUNT: one deliberately selected, surveyed group. The raw addresses in a job
//! expire with the call. Only snapshots and numeric identity checks cross jobs.
use super::super::{Pack, pointer};
use super::{Asset, BTreeMap, Cache, Mutex, OnceLock, Relaxed, Row, bytes, complete, identity, rooms, sky};
use std::sync::atomic::{AtomicBool, AtomicU64};
use std::sync::{Arc, RwLock};
use std::time::Instant;

pub(crate) fn enabled() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var("LARP_LOD_PLAN").as_deref() == Ok("1"))
}

// One ticket cannot denote two parents, two input sources or two resident objects.
pub(super) struct Group {
    source: u64,
    rows: Vec<Row>,
    lit: u32,
    expired: AtomicBool,
    decision: Mutex<Option<(u64, Verdict)>>,
}
impl Group {
    pub(super) fn surveyed(source: u64, rows: &[Row], cache: &Cache) -> Option<Self> {
        if !complete(rows) {
            return None;
        }
        let mut lit = 0u32;
        for r in rows {
            let m = cache.keys.get(&r.child)?.as_ref()?;
            if m.room != 0 {
                lit |= 1u32 << r.child.index;
            }
            let radius = f32::from_bits(r.radius);
            if !(radius > 0.0 && radius < f32::from(r.distance)) {
                return None;
            }
        }
        (lit != 0).then(|| Self {
            source,
            rows: rows.to_vec(),
            lit,
            expired: AtomicBool::new(false),
            decision: Mutex::new(None),
        })
    }

    fn ticket(&self) -> u32 {
        self.rows[0].child.ticket
    }
}

#[derive(Default)]
struct Book {
    observed: u64,
    after: u64,
    groups: Vec<Arc<Group>>,
}
static BOOKS: RwLock<[Option<Book>; 2]> = RwLock::new([None, None]);

pub(super) fn publish(observed: u64, groups: Vec<Group>) {
    let Ok(mut books) = BOOKS.write() else { return };
    let after = crate::frame::current();
    if books[0].as_ref().is_some_and(|b| b.observed >= observed) {
        return;
    }
    // A reporter can publish two surveys at once. Neither switches a running frame.
    if books[0].as_ref().is_some_and(|b| b.after < after) {
        let latest = books[0].take();
        books[1] = latest;
    }
    books[0] = Some(Book {
        observed,
        after,
        groups: groups.into_iter().map(Arc::new).collect(),
    });
}

fn selected(frame: u64) -> u32 {
    // All jobs of the same host frame see one requested ticket, including toggles off.
    static CHOICE: AtomicU64 = AtomicU64::new(u64::MAX);
    let mut previous = CHOICE.load(Relaxed);
    loop {
        if previous != u64::MAX {
            let at = previous >> 24;
            if at == frame {
                return previous as u32 & 0x00ff_ffff;
            }
            if at > frame {
                return 0;
            }
        }
        let next = rooms::selected();
        match CHOICE.compare_exchange_weak(previous, frame << 24 | u64::from(next), Relaxed, Relaxed) {
            Ok(_) => return next,
            Err(was) => previous = was,
        }
    }
}

fn lookup(frame: u64, ticket: u32) -> Option<Arc<Group>> {
    let books = BOOKS.read().ok()?;
    let b = books.iter().flatten().find(|b| b.after < frame)?;
    if frame.saturating_sub(b.observed) > 600 {
        return None;
    }
    let mut matches = b.groups.iter().filter(|g| g.ticket() == ticket);
    let one = matches.next()?;
    (matches.next().is_none() && !one.expired.load(Relaxed)).then(|| one.clone())
}

fn key_matches(arch: usize, asset: Asset) -> bool {
    let Some(data) = arch.checked_add(0x58).and_then(bytes::<45>) else {
        return false;
    };
    data[..4] == asset.ticket.to_le_bytes() && data[0x2a] == asset.index && data[0x2c] == asset.kind
}

fn live(asset: Asset) -> Option<usize> {
    let now = asset.current()?;
    (identity(now.item) == asset.item && now.dictionary == asset.count && identity(now.drawable) == asset.drawable).then_some(now.item)
}

#[derive(Clone, Copy)]
struct Columns {
    owners: usize,
    class: usize,
    category: usize,
    radius: usize,
}

fn word(base: usize, slot: usize) -> Option<u32> {
    bytes(base.checked_add(4 * slot)?).map(u32::from_le_bytes)
}

fn same_column(r: &Row, owner: usize, class: u32, category: u32, radius: u32) -> bool {
    identity(owner) == r.owner && class == r.class && category == r.category && radius == r.radius
}

// No assumption that the table has remained resident since the census. Every
// out-of-job row and every pointee is checked by the OS. One parent and child
// dictionary per complete set; recheck every member's own drawable in it.
fn current(group: &Group, cols: Columns) -> Option<()> {
    let first = group.rows.first()?;
    let item = live(first.child)?;
    let list = pointer(item.checked_add(0x30)?)?;
    live(first.parent)?;
    for (i, r) in group.rows.iter().enumerate() {
        let owner = pointer(cols.owners.checked_add(r.slot * 8)?)?;
        if !same_column(
            r,
            owner,
            word(cols.class, r.slot)?,
            word(cols.category, r.slot)?,
            word(cols.radius, r.slot)?,
        ) {
            return None;
        }
        let entity = bytes::<0xc0>(owner)?;
        let parent = usize::from_le_bytes(entity[0x80..0x88].try_into().ok()?);
        let arch = usize::from_le_bytes(entity[0x20..0x28].try_into().ok()?);
        let pool = u16::from_le_bytes(entity[0xa4..0xa6].try_into().ok()?) & 0x7fff;
        let place = i32::from_le_bytes(entity[0xbc..0xc0].try_into().ok()?);
        if entity[0x30] != 1
            || entity[0x96..0x98] != [0x52, 0]
            || pool != r.pool
            || place != r.place
            || identity(parent) != r.parent_instance
            || !key_matches(arch, r.child)
            || identity(pointer(list.checked_add(8 * usize::from(r.child.index))?)?) != r.child.drawable
        {
            return None;
        }
        if i == 0 {
            let p = bytes::<0x98>(parent)?;
            if p[0x30] != 1
                || p[0x96..0x98] != [0x53, 0]
                || !key_matches(usize::from_le_bytes(p[0x20..0x28].try_into().ok()?), r.parent)
                || crate::windowlod::groups::position(&p)? != r.centre
            {
                return None;
            }
        }
    }
    Some(())
}

#[derive(Clone, Copy, PartialEq)]
enum Verdict {
    Yes,
    Day,
    Invalid,
    Dark,
}

fn inspect(group: &Group, cols: Columns) -> Verdict {
    if !sky().is_some_and(|(_, _, z)| z < 0.0) {
        return Verdict::Day;
    }
    if current(group, cols).is_none() {
        return Verdict::Invalid;
    }
    if !group
        .rows
        .iter()
        .any(|r| group.lit & (1u32 << r.child.index) != 0 && rooms::powered(r.place) == Some(true))
    {
        return Verdict::Dark;
    }
    Verdict::Yes
}

#[derive(Default)]
struct Counts {
    n: usize,
    edits: [u32; 32],
    jobs: usize,
    changed: usize,
    validation_us: u64,
    setup_us: u64,
    decisions: [usize; 4],
    refused: usize,
}
static COUNTS: Mutex<BTreeMap<(u64, u32), Counts>> = Mutex::new(BTreeMap::new());
fn count(frame: u64, ticket: u32, f: impl FnOnce(&mut Counts)) {
    if let Ok(mut all) = COUNTS.lock() {
        f(all.entry((frame, ticket)).or_default());
    }
}

fn approved(group: &Group, frame: u64, cols: Columns) -> bool {
    let Ok(mut decision) = group.decision.lock() else {
        return false;
    };
    if let Some((at, v)) = *decision {
        if at == frame {
            return v == Verdict::Yes;
        }
        if at > frame {
            return false;
        }
    }
    let began = Instant::now();
    let v = inspect(group, cols);
    let us = began.elapsed().as_micros() as u64;
    *decision = Some((frame, v));
    if v == Verdict::Invalid {
        group.expired.store(true, Relaxed);
    }
    count(frame, group.ticket(), |c| {
        c.n = group.rows.len();
        c.decisions[v as usize] += 1;
        c.validation_us += us;
    });
    v == Verdict::Yes
}

fn extended(l: f32, r: f32) -> f32 {
    r + (l - r) / 6.0
}

/// SAFETY: the unaltered arguments to the title's SIMD filter; synchronous consumption only.
pub(crate) unsafe fn run(original: Pack, frame: u64, job: usize, result: usize, source: usize, count_out: *mut i32, n: usize) -> bool {
    let ticket = selected(frame);
    if ticket == 0 || n == 0 || n > rooms::BATCH || super::super::super::TRIAL.load(Relaxed) {
        return false;
    }
    let Some(group) = lookup(frame, ticket) else {
        return false;
    };
    // SAFETY: caller-supplied job, input header and initialized source columns, as in rooms::run.
    let start = unsafe { ((job + 0x1ec) as *const u32).read_unaligned() as usize };
    if start > 65535 || start % 4 != 0 || unsafe { ((source + 0x28) as *const u8).read() } & 1 == 0 {
        return false;
    }
    let here = group.rows.iter().filter(|r| (start..start + n).contains(&r.slot));
    if here.clone().next().is_none() {
        return false;
    }
    // SAFETY: title's column header for this live dispatch.
    let column = |at: usize| unsafe { ((source + at) as *const usize).read_unaligned() };
    let cols = Columns {
        owners: column(0x50),
        class: column(0x70),
        category: column(0x78),
        radius: column(0xd8),
    };
    if identity(cols.owners) != group.source {
        return false;
    }
    let since = Instant::now();
    if !approved(&group, frame, cols) {
        return false;
    }
    let mut radii = rooms::Aligned([0f32; rooms::BATCH]);
    // SAFETY: exactly the live job's n elements copied into a disjoint local column.
    unsafe { std::ptr::copy_nonoverlapping((cols.radius + start * 4) as *const f32, radii.0.as_mut_ptr(), n) };
    let mut mask = 0u32;
    for r in here {
        let i = r.slot;
        // SAFETY: here includes only initialized row indices of this job.
        let (owner, class, category) = unsafe {
            (
                ((cols.owners + i * 8) as *const usize).read_unaligned(),
                ((cols.class + i * 4) as *const u32).read_unaligned(),
                ((cols.category + i * 4) as *const u32).read_unaligned(),
            )
        };
        let radius = &mut radii.0[i - start];
        if !same_column(r, owner, class, category, radius.to_bits()) {
            group.expired.store(true, Relaxed);
            count(frame, ticket, |c| c.refused += 1);
            return false;
        }
        *radius = extended(f32::from(r.distance), *radius);
        mask |= 1u32 << r.child.index;
    }
    let first = group.rows[0];
    let l = f32::from(first.distance);
    let r = f32::from_bits(first.radius);
    super::super::super::observe_geometry(l, r, extended(l, r));

    // SAFETY: the private slice and original job remain live for the complete original call.
    let done = unsafe { rooms::issue(original, job, result, source, count_out, start, &radii, since) };
    count(frame, ticket, |c| {
        if let Some(before) = done {
            c.changed += mask.count_ones() as usize;
            c.jobs += 1;
            c.setup_us += before;
            for (i, e) in c.edits.iter_mut().enumerate() {
                *e += (mask >> i) & 1;
            }
        } else {
            c.refused += 1;
        }
    });
    done.is_some()
}

#[derive(Default)]
struct Summary {
    frames: usize,
    sets: usize,
    partial: usize,
    repeats: usize,
    unbalanced: usize,
    jobs: usize,
    changed: usize,
    refused: usize,
    validation_us: u64,
    setup_us: u64,
    decisions: [usize; 4],
    mismatches: usize,
}
impl Summary {
    fn add(&mut self, c: Counts) {
        let counts = &c.edits[..c.n];
        let sets = counts.iter().min().copied().unwrap_or(0) as usize;
        let edits = counts.iter().map(|&v| v as usize).sum::<usize>();
        self.frames += 1;
        self.sets += sets;
        self.partial += edits - sets * c.n;
        self.repeats += sets.saturating_sub(1);
        self.unbalanced += usize::from(edits != sets * c.n || sets < c.decisions[0]);
        self.mismatches += usize::from(edits != c.changed || c.decisions.iter().sum::<usize>() != 1);
        self.jobs += c.jobs;
        self.changed += c.changed;
        self.refused += c.refused;
        self.validation_us += c.validation_us;
        self.setup_us += c.setup_us;
        for (sum, n) in self.decisions.iter_mut().zip(c.decisions) {
            *sum += n;
        }
    }
}

pub(crate) fn line() {
    let now = crate::frame::current();
    let requested = rooms::selected();
    let ready = lookup(now, requested);
    let size = ready.as_ref().map(|g| g.rows.len()).unwrap_or_default();
    let mut reports = BTreeMap::<(u32, usize), Summary>::new();
    if let Ok(mut counts) = COUNTS.lock() {
        let rest = counts.split_off(&(now.saturating_sub(2), 0));
        for ((_, ticket), c) in std::mem::replace(&mut *counts, rest) {
            reports.entry((ticket, c.n)).or_default().add(c);
        }
    }
    tracing::info!("C3HUNT LOD plan requested={requested} ready={size} finished={}", reports.len());
    for ((ticket, n), s) in reports {
        let checked = s.mismatches == 0 && s.changed == n * s.sets + s.partial && s.frames == s.decisions.iter().sum::<usize>();
        let complete = checked && s.unbalanced == 0 && s.refused == 0;
        tracing::info!(
            "C3HUNT LOD plan used={ticket} rows={n} frames={} on/day/invalid/dark={:?} changed={} jobs={} sets={} repeats={} partial={} unbalanced={} refused={} validation_us={} setup_us={} checked={checked} complete={complete}",
            s.frames,
            s.decisions,
            s.changed,
            s.jobs,
            s.sets,
            s.repeats,
            s.partial,
            s.unbalanced,
            s.refused,
            s.validation_us,
            s.setup_us
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn lodwatch_plan_detects_reused_slot_and_changed_flags() {
        let row = Row {
            owner: identity(12usize),
            class: 0x210000,
            category: 0x28000000,
            radius: 12.0f32.to_bits(),
            ..Row::default()
        };
        let ok = |o: usize, c: u32| same_column(&row, o, row.class, c, row.radius);
        assert!(ok(12, row.category));
        assert!(!ok(13, row.category));
        assert!(!ok(12, row.category ^ 0x80));
        assert_eq!(extended(1098.0, 337.86072), super::super::super::super::EXTENDED);
    }

    #[test]
    fn lodwatch_plan_distinguishes_repeated_and_partial_sets() {
        let mut s = Summary::default();
        for (b, sets, partial, unbalanced) in [(2, 2, 0, 0), (1, 3, 1, 1)] {
            let mut c = Counts {
                n: 2,
                changed: 2 + b as usize,
                decisions: [1, 0, 0, 0],
                ..Counts::default()
            };
            c.edits[0] = 2;
            c.edits[1] = b;
            s.add(c);
            assert_eq!((s.sets, s.partial, s.unbalanced, s.mismatches), (sets, partial, unbalanced, 0));
        }
    }
}
