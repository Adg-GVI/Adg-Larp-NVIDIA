//! C3HUNT: retain complete powered room groups at night, only while the
//! title has both levels attached. No streaming requests or saved pointers.
//! See docs/topics/lmb-ports.md "Far windows at night".
#[cfg(feature = "monitors")]
mod approach;
#[cfg(feature = "monitors")]
mod audit;
pub(crate) mod columns;
pub(crate) mod groups;
mod repair;
#[cfg(feature = "monitors")]
mod report;
pub(crate) mod resident;
mod sample;

use self::columns as rooms;
use columns::Pack;
use groups::{Cache, Row, Status, assess, capture, identity};
use resident::{BASE, bytes, pointer, powered, sky};
use sample::{Sample, Stage};
use std::collections::BTreeMap;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed};
use std::time::Instant;

#[cfg(feature = "monitors")]
use approach::Event;
#[cfg(not(feature = "monitors"))]
type Event = ();

#[cfg(feature = "monitors")]
static REPORT: AtomicBool = AtomicBool::new(false);
#[cfg(feature = "monitors")]
static TRIAL: AtomicBool = AtomicBool::new(false);

fn observing() -> bool {
    #[cfg(feature = "monitors")]
    return REPORT.load(Relaxed);
    #[cfg(not(feature = "monitors"))]
    false
}

#[cfg(any(feature = "monitors", test))]
fn requested(trial: bool, value: Option<f32>) -> bool {
    value.map_or(!trial, |v| v == 1.0)
}

fn enabled() -> bool {
    #[cfg(feature = "monitors")]
    {
        let value = larp_gpu::trial::value(larp_gpu::trial::Name::LodRooms);
        requested(TRIAL.load(Relaxed), value)
    }
    #[cfg(not(feature = "monitors"))]
    true
}

type Register = unsafe extern "C" fn(usize, u32);
type Submit = unsafe extern "C" fn(usize, usize, usize, u32);
static REGISTER: AtomicUsize = AtomicUsize::new(0);
static SUBMIT: AtomicUsize = AtomicUsize::new(0);
static PACK: AtomicUsize = AtomicUsize::new(0);
static ACTIVE: AtomicBool = AtomicBool::new(false);

// Groups with membership changes start over. Even a reused slot with a different
// parent invalidates its old group. Only the live source's own slots can confer eligibility.
#[derive(Clone, Copy, PartialEq, Eq)]
struct Member {
    owner: u64,
    parent: u64,
    place: i32,
    archetype: u64,
}
#[derive(Default)]
struct Table {
    #[cfg(feature = "monitors")]
    history: approach::History,
    slots: BTreeMap<usize, Member>,
    groups: BTreeMap<u64, Vec<usize>>,
    known: BTreeMap<u64, Vec<(Row, bool)>>,
    cursor: u64,
    scan: usize,
}
impl Table {
    fn insert(&mut self, slot: usize, member: Member) {
        if self.slots.get(&slot) == Some(&member) {
            return;
        }
        self.remove(slot);
        self.slots.insert(slot, member);
        #[cfg(feature = "monitors")]
        self.history.invalidate(member.parent);
        self.known.remove(&member.parent);
        self.groups.entry(member.parent).or_default().push(slot);
    }

    fn remove(&mut self, slot: usize) -> bool {
        let Some(old) = self.slots.remove(&slot) else {
            return false;
        };
        #[cfg(feature = "monitors")]
        self.history.invalidate(old.parent);
        self.known.remove(&old.parent);
        if let Some(members) = self.groups.get_mut(&old.parent) {
            members.retain(|&s| s != slot);
            if members.is_empty() {
                self.groups.remove(&old.parent);
            }
        }
        true
    }

    fn next(&mut self) -> Option<u64> {
        use std::ops::Bound::{Excluded, Unbounded};
        let key = self
            .groups
            .range((Excluded(self.cursor), Unbounded))
            .next()
            .or_else(|| self.groups.first_key_value())?
            .0;
        self.cursor = *key;
        Some(*key)
    }
}
static TABLES: Mutex<BTreeMap<u64, Table>> = Mutex::new(BTreeMap::new());
fn metadata(owner: usize, data: &[u8; 0xc0]) -> Option<(Member, usize, u16)> {
    let parent = usize::from_le_bytes(data[0x80..0x88].try_into().ok()?);
    let pool = u16::from_le_bytes(data[0xa4..0xa6].try_into().ok()?) & 0x7fff;
    if data[0x30] != 1 || data[0x96..0x98] != [0x52, 0] || parent == 0 || pool >> 1 == 0x3fff {
        return None;
    }
    let member = Member {
        owner: identity(owner),
        parent: identity(parent),
        archetype: identity(&data[0x20..0x28]),
        place: i32::from_le_bytes(data[0xbc..0xc0].try_into().ok()?),
    };
    Some((member, parent, pool))
}

fn pool_key(pool: u16) -> Option<u64> {
    // Pool lookup from FUN_140068c00. Every indirect load goes through the OS.
    let base = BASE.load(Relaxed);
    let table = pointer(base + 0x098e_6400 + 8 * usize::from(pool & 1))?;
    let header = bytes::<12>(table)?;
    let at = usize::from_le_bytes(header[..8].try_into().ok()?);
    let stride = u32::from_le_bytes(header[8..].try_into().ok()?) as usize;
    let source = at.checked_add(stride.checked_mul(usize::from(pool >> 1))?)?;
    Some(identity(source))
}

fn register_member(owner: usize, slot: usize) -> Option<()> {
    if slot >= 65535 {
        return None;
    }
    let (member, _, pool) = metadata(owner, &bytes::<0xc0>(owner)?)?;
    let key = pool_key(pool)?;
    let mut tables = TABLES.lock().ok()?;
    if tables.len() >= 64 && !tables.contains_key(&key) {
        return None;
    }
    tables.entry(key).or_default().insert(slot, member);
    Some(())
}
unsafe extern "C" fn register(owner: usize, slot: u32) {
    // SAFETY: this call's entity header. FUN_140068c00 reads pool before kind/group.
    let matched = ACTIVE.load(Relaxed)
        && owner != 0
        && unsafe {
            ((owner + 0xa4) as *const u16).read_unaligned() & 0x7ffe != 0x7ffe
                && ((owner + 0x30) as *const u8).read() == 1
                && ((owner + 0x96) as *const u16).read_unaligned() == 0x52
        };
    if matched {
        #[cfg(feature = "monitors")]
        let start = observing().then(Instant::now);
        let _registered = register_member(owner, slot as usize);
        #[cfg(feature = "monitors")]
        if let Some(start) = start {
            report::SEEN.fetch_add(1, Relaxed);
            if _registered.is_none() {
                report::MISSED.fetch_add(1, Relaxed);
            }
            report::REG_US.fetch_add(start.elapsed().as_micros() as u64, Relaxed);
        }
    }
    // SAFETY: detour supplied a matching trampoline.
    unsafe { std::mem::transmute::<usize, Register>(REGISTER.load(Relaxed))(owner, slot) }
}

// These addresses are call-local. Only the four columns read by the title itself.
struct Cols {
    n: usize,
    owners: usize,
    class: usize,
    category: usize,
    radius: usize,
}
impl Cols {
    unsafe fn new(src: usize, n: usize) -> Self {
        // SAFETY: active column source of FUN_1406ed3b0 or FUN_144f2ea90.
        let col = |i: usize| unsafe { ((src + i) as *const usize).read_unaligned() };
        Self {
            n,
            owners: col(0x50),
            class: col(0x70),
            category: col(0x78),
            radius: col(0xd8),
        }
    }
    fn get(&self, slot: usize) -> Option<(usize, u32, u32, u32)> {
        if slot >= self.n {
            return None;
        }
        // SAFETY: in bounds of this dispatch's own column arrays.
        let word = |p: usize| unsafe { ((p + 4 * slot) as *const u32).read_unaligned() };
        let class = word(self.class);
        let cat = word(self.category);
        if class & 0x7f_0000 != 0x21_0000 || cat & 0x3800_0000 != 0x2800_0000 {
            return None;
        }
        // SAFETY: initialized owner of the same slot.
        Some((
            unsafe { ((self.owners + 8 * slot) as *const usize).read_unaligned() },
            class,
            cat,
            word(self.radius),
        ))
    }
    fn matches(&self, r: &Row) -> bool {
        self.get(r.slot).is_some_and(|(o, c, k, radius)| {
            identity(o) == r.owner && c == r.class && k == r.category && radius == r.radius
        })
    }
}
fn discover(
    table: &Table,
    cols: &Cols,
    sample: &mut Sample,
    _event: &mut Option<Event>,
) -> Option<Vec<(Row, bool)>> {
    let parent = sample.parent;
    let list = table.groups.get(&parent)?;
    sample.slots = list.len();
    if list.is_empty() || list.len() > 32 {
        return None;
    }
    let mut rows = Vec::with_capacity(list.len());
    for &slot in list {
        sample.stage = Stage::Membership;
        let member = table.slots.get(&slot)?;
        sample.stage = Stage::Columns;
        let (o, c, k, radius) = cols.get(slot)?;
        if identity(o) != member.owner {
            sample.stage = Stage::Owner;
            return None;
        }
        sample.stage = Stage::Capture;
        let captured = capture(o, slot, slot / rooms::BATCH, c, k, radius)?;
        sample.stage = Stage::Type;
        let row = captured?;
        sample.identify(&row);
        if row.child.count == 0 {
            sample.stage = Stage::ChildOut;
            #[cfg(feature = "monitors")]
            if observing() && approach::enabled() {
                *_event = Some(approach::out(row, table, cols, list));
            }
            return None;
        }
        if row.parent.count == 0 {
            sample.stage = Stage::ParentOut;
            return None;
        }
        if row.place != member.place {
            sample.stage = Stage::Place;
            return None;
        }
        if row.parent_instance != parent {
            sample.stage = Stage::Parent;
            return None;
        }
        if !(f32::from_bits(radius) > 0.0 && f32::from_bits(radius) < f32::from(row.distance)) {
            sample.stage = Stage::Radius;
            return None;
        }
        rows.push(row);
    }
    let mut cache = Cache::default();
    let assessment = assess(&rows, &mut cache);
    #[cfg(feature = "monitors")]
    if observing() && approach::enabled() {
        *_event = Some(approach::loaded(&rows, assessment));
    }
    sample.stage = assessment.0.into();
    if sample.stage != Stage::Accepted {
        return None;
    }
    rows.into_iter()
        .map(|r| Some((r, cache.keys.get(&r.child)?.as_ref()?.room > 0)))
        .collect()
}

fn live(rows: &[(Row, bool)], cols: &Cols) -> bool {
    if rows.is_empty()
        || rows.len() > 32
        || !rows.iter().enumerate().all(|(i, (r, _))| {
            cols.get(r.slot).is_some_and(|(o, c, k, radius)| {
                c == r.class
                    && k == r.category
                    && radius == r.radius
                    && groups::attached(o, r, i == 0)
            })
        })
    {
        return false;
    }
    let first = rows[0].0;
    let Some(child) = first.child.current() else {
        return false;
    };
    let Some(parent) = first.parent.current() else {
        return false;
    };
    if first.parent.item != identity(parent.item)
        || first.parent.drawable != identity(parent.drawable)
        || first.parent.count != parent.dictionary
        || first.child.item != identity(child.item)
        || usize::from(child.dictionary) != rows.len()
    {
        return false;
    }
    let Some(at) = child.item.checked_add(0x30).and_then(pointer) else {
        return false;
    };
    // The title can replace a drawable without replacing the dictionary.
    // One checked copy of the exact pointer vector; only hashes survive this check.
    use windows_sys::Win32::System::{
        Diagnostics::Debug::ReadProcessMemory, Threading::GetCurrentProcess,
    };
    let mut list = [0usize; 32];
    let size = rows.len() * 8;
    let mut n = 0;
    // SAFETY: checked OS copy, bounded destination; no returned pointer is followed.
    let ok = unsafe {
        ReadProcessMemory(
            GetCurrentProcess(),
            at as *const _,
            list.as_mut_ptr().cast(),
            size,
            &mut n,
        )
    };
    ok != 0
        && n == size
        && rows.iter().all(|(r, _)| {
            list[..rows.len()]
                .get(r.child.index as usize)
                .is_some_and(|&v| identity(v) == r.child.drawable)
        })
        && pointer(child.slot_at) == Some(child.item)
        && pointer(parent.slot_at) == Some(parent.item)
}

// Descriptor batches have fixed starts. A table with unfinished work is never
// overwritten. A worker consumes its own batch exactly once, including failures.
#[derive(Default)]
struct Plan {
    batches: BTreeMap<usize, Vec<Row>>,
    #[cfg(feature = "monitors")]
    tickets: Vec<(u32, usize)>,
    count: usize,
    total: usize,
    groups: usize,
    jobs: usize,
    calls: usize,
    changed: usize,
    us: u64,
    failed: usize,
}
impl Plan {
    fn append(&mut self, rows: &[(Row, bool)]) {
        #[cfg(feature = "monitors")]
        if observing() {
            self.tickets.push((rows[0].0.child.ticket, rows.len()));
        }
        for &(row, _) in rows {
            let at = row.slot / rooms::BATCH * rooms::BATCH;
            self.batches.entry(at).or_default().push(row);
        }
        self.total += rows.len();
        self.groups += 1;
        self.jobs = self.batches.len();
    }
    #[cfg(any(feature = "monitors", test))]
    fn checked(&self) -> bool {
        self.failed == 0
            && self.changed == self.total
            && self.calls == self.jobs
            && self.batches.is_empty()
    }
}
static PENDING: Mutex<BTreeMap<u64, Plan>> = Mutex::new(BTreeMap::new());
static ACTIVE_JOBS: AtomicUsize = AtomicUsize::new(0);

fn publish(key: u64, plan: Plan) -> bool {
    if let Ok(mut pending) = PENDING.lock() {
        if let std::collections::btree_map::Entry::Vacant(slot) = pending.entry(key) {
            slot.insert(plan);
            ACTIVE_JOBS.fetch_add(1, Relaxed);
            return true;
        }
    }
    false
}

fn prepare(table: &mut Table, key: u64, cols: &Cols) {
    // Registration stays current during an opt-in comparison. Never scan
    // or approve from a previous submission when daylight or stock is selected.
    let on = enabled();
    #[cfg(feature = "monitors")]
    let begin = observing().then(Instant::now);
    if !on || !sky().is_some_and(|(_, _, z)| z < 0.0) {
        #[cfg(feature = "monitors")]
        if observing() {
            table.history.clear();
            report::add(|s| {
                s.submits += 1;
                s.off += usize::from(!on);
                s.day += usize::from(on);
            });
        }
        return;
    }
    #[cfg(feature = "monitors")]
    let mut observation = begin.map(|time| report::Observation::start(time, table, cols, key));
    if !observing() {
        repair::scan(table, cols, key, |_, _, _| {});
    }
    // One new group per submission. Approval always checks the whole group.
    if let Some(parent) = table.next() {
        if !table.known.contains_key(&parent) {
            let mut sample = Sample {
                parent,
                ..Default::default()
            };
            let mut event = None;
            if let Some(rows) = discover(table, cols, &mut sample, &mut event) {
                table.known.insert(parent, rows);
            }
            #[cfg(feature = "monitors")]
            if let Some(ref mut obs) = observation {
                obs.attempt = Some(sample);
                obs.event = event;
            }
        }
    }
    #[cfg(feature = "monitors")]
    if let Some(ref mut obs) = observation {
        obs.discovered(table);
    }
    let mut plan = Plan {
        count: cols.n,
        ..Default::default()
    };
    table.known.retain(|_, rows| {
        if !live(rows, cols) {
            return false;
        }
        if rows
            .iter()
            .any(|(r, lit)| *lit && powered(r.place) == Some(true))
        {
            plan.append(rows);
        }
        true
    });
    let _eligible = plan.groups;
    #[cfg(feature = "monitors")]
    if let Some(ref mut obs) = observation {
        obs.approved(table);
    }
    let _submitted = plan.jobs > 0 && publish(key, plan);
    #[cfg(feature = "monitors")]
    if let Some(obs) = observation {
        obs.finish(table, _eligible, _submitted);
    }
}

unsafe extern "C" fn submit(queue: usize, node: usize, src: usize, flags: u32) {
    let key = identity(src);
    if ACTIVE.load(Relaxed) {
        if let Ok(mut tables) = TABLES.lock() {
            if let Some(table) = tables.get_mut(&key) {
                // SAFETY: FUN_1406ed3b0 only queues active masks, nonempty
                // sources and up to 320 consecutive rows at a time.
                unsafe {
                    let i = ((node + 0x32) as *const i16).read_unaligned();
                    if i >= 0 {
                        let masks = ((queue + 0x10) as *const usize).read_unaligned();
                        let n = ((src + 0x4c) as *const u16).read_unaligned() as usize;
                        if ((masks + i as usize * 8) as *const u64).read_unaligned() != 0
                            && n != 0
                            && ((src + 0x28) as *const u8).read() & 1 != 0
                        {
                            prepare(table, key, &Cols::new(src, n));
                        }
                    }
                }
            }
        }
    }
    // SAFETY: detour supplied a matching trampoline. No locks across the original.
    unsafe { std::mem::transmute::<usize, Submit>(SUBMIT.load(Relaxed))(queue, node, src, flags) }
}

fn finish(key: u64, done: Option<u64>, edits: usize) {
    let Ok(mut pending) = PENDING.lock() else {
        return;
    };
    let Some(plan) = pending.get_mut(&key) else {
        return;
    };
    plan.calls += 1;
    if let Some(us) = done {
        plan.us += us;
        plan.changed += edits;
    } else {
        plan.failed += 1;
    }
    if plan.calls == plan.jobs {
        #[cfg(feature = "monitors")]
        report::add(|s| {
            s.finished += 1;
            s.incomplete += usize::from(!plan.checked());
            if plan.checked() {
                for &ticket in &plan.tickets {
                    *s.tickets.entry(ticket).or_default() += 1;
                }
            }
            s.groups += plan.groups;
            s.jobs += plan.calls;
            s.expected += plan.total;
            s.changed += plan.changed;
            s.failed += plan.failed;
            s.worker_us += plan.us;
        });
        pending.remove(&key);
        ACTIVE_JOBS.fetch_sub(1, Relaxed);
    }
}

unsafe extern "C" fn pack(job: usize, result: usize, src: usize, count: *mut i32) {
    // SAFETY: FUN_144f2b980 passes initialized headers and the number of input rows.
    let original = unsafe { std::mem::transmute::<usize, Pack>(PACK.load(Relaxed)) };
    if ACTIVE_JOBS.load(Relaxed) != 0 {
        let since = observing().then(Instant::now);
        let key = identity(src);
        // SAFETY: current job's start, as in FUN_144f2ea90.
        let start = unsafe { ((job + 0x1ec) as *const u32).read_unaligned() as usize };
        let batch = PENDING.lock().ok().and_then(|mut p| {
            let plan = p.get_mut(&key)?;
            Some((plan.count, plan.batches.remove(&start)?))
        });
        if let Some((total, rows)) = batch {
            // SAFETY: title's in-flight batch and count. Validate the range
            // and identities before copying the private slice.
            let done = unsafe {
                let n = count.read_unaligned() as usize;
                let end = total.min(start + rooms::BATCH);
                if n == end - start
                    && ((src + 0x4c) as *const u16).read_unaligned() as usize == total
                    && ((src + 0x28) as *const u8).read() & 1 != 0
                {
                    let cols = Cols::new(src, total);
                    if rows
                        .iter()
                        .all(|r| (start..end).contains(&r.slot) && cols.matches(r))
                    {
                        let mut radii = rooms::Aligned([0f32; rooms::BATCH]);
                        std::ptr::copy_nonoverlapping(
                            (cols.radius + start * 4) as *const f32,
                            radii.0.as_mut_ptr(),
                            n,
                        );
                        for r in &rows {
                            let radius = &mut radii.0[r.slot - start];
                            *radius += (f32::from(r.distance) - *radius) / 6.0;
                        }
                        rooms::issue(original, job, result, src, count, start, &radii, since)
                    } else {
                        None
                    }
                } else {
                    None
                }
            };
            finish(key, done, rows.len());
            if done.is_some() {
                return;
            }
        }
    }
    // SAFETY: unchanged arguments; no private dispatch ran.
    unsafe { original(job, result, src, count) }
}

/// # Safety
/// The mapped image has this hash and no title code is running.
pub(crate) unsafe fn install(hash: &str, base: usize, _trial: bool) {
    if larp_game::hooks::hooks(hash).is_none() {
        return;
    }
    #[cfg(feature = "monitors")]
    {
        TRIAL.store(_trial, Relaxed);
        REPORT.store(
            _trial || std::env::var("LARP_LOD_REPORT").as_deref() == Ok("1"),
            Relaxed,
        );
    }
    BASE.store(base, Relaxed);
    // SAFETY: checked image. PUSH R15/R14/R13 at the first two sites;
    // PUSH RBP/R15/R14 at the packing function. No relative operands.
    let ok = unsafe {
        let prefix = &[0x41, 0x57, 0x41, 0x56, 0x41, 0x55];
        larp_loader::detour(
            base + 0x006_8c00,
            prefix,
            &[],
            register as Register as usize,
            &REGISTER,
        )
        .is_ok()
            && larp_loader::detour(
                base + 0x06e_d3b0,
                prefix,
                &[],
                submit as Submit as usize,
                &SUBMIT,
            )
            .is_ok()
            && larp_loader::detour(
                base + 0x04f2_ea90,
                &[0x55, 0x41, 0x57, 0x41, 0x56],
                &[],
                pack as Pack as usize,
                &PACK,
            )
            .is_ok()
    };
    if ok {
        ACTIVE.store(true, Relaxed);
        #[cfg(feature = "monitors")]
        if observing() {
            larp_gpu::threadset::each_step(report::line);
            tracing::info!("C3HUNT LOD auto watching registration and submission");
        }
    } else {
        tracing::warn!("C3HUNT LOD auto unavailable");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn lodwatch_auto_default_uses_resident_rooms_and_honours_explicit_stock() {
        let _: unsafe fn(&str, usize, bool) = install;
        assert!(requested(false, None));
        assert!(!requested(true, None));
        for mode in [false, true] {
            assert!(requested(mode, Some(1.0)));
            for v in [0.0, -1.0, 0.5, 2.0, f32::NAN] {
                assert!(!requested(mode, Some(v)));
            }
        }
        #[cfg(not(feature = "monitors"))]
        assert!(!observing());
    }

    #[test]
    fn lodwatch_auto_registration_removes_recycled_slots() {
        let mut table = Table::default();
        let m = Member {
            owner: 1,
            parent: 3,
            place: 4,
            archetype: 6,
        };
        table.insert(3, m);
        table.insert(3, m);
        table.insert(6, Member { parent: 5, ..m });
        table.known.insert(3, vec![(Row::default(), true)]);
        assert_eq!(table.groups[&3], vec![3]);
        assert_eq!(
            [table.next(), table.next(), table.next()],
            [Some(3), Some(5), Some(3)]
        );
        table.insert(
            3,
            Member {
                owner: 2,
                parent: 5,
                ..m
            },
        );
        assert!(table.known.is_empty() && !table.groups.contains_key(&3));
        assert_eq!(table.groups[&5], vec![6, 3]);
    }

    #[test]
    fn lodwatch_auto_requires_each_expected_batch_and_row() {
        let members = [0, 319, 320, 640].map(|slot| {
            (
                Row {
                    slot,
                    ..Row::default()
                },
                true,
            )
        });
        let mut plan = Plan {
            count: 641,
            ..Default::default()
        };
        plan.append(&members[..2]);
        plan.append(&members[2..]);
        assert_eq!((plan.groups, plan.jobs, plan.total), (2, 3, 4));
        for start in [640, 0, 320] {
            assert!(!plan.checked());
            plan.changed += plan.batches.remove(&start).unwrap().len();
            plan.calls += 1;
        }
        assert!(plan.checked());
        plan.failed += 1;
        assert!(!plan.checked());
    }

    #[test]
    fn lodwatch_auto_verifies_columns_without_chasing_a_stored_pointer() {
        let owner = 100usize;
        let class = 0x210400u32;
        let category = 0x28000000u32;
        let radius = 1f32.to_bits();
        let cols = Cols {
            n: 1,
            owners: std::ptr::addr_of!(owner) as usize,
            class: std::ptr::addr_of!(class) as usize,
            category: std::ptr::addr_of!(category) as usize,
            radius: std::ptr::addr_of!(radius) as usize,
        };
        let row = Row {
            owner: identity(owner),
            class,
            category,
            radius,
            ..Row::default()
        };
        assert!(cols.matches(&row));
        for changed in [
            Row {
                owner: identity(200usize),
                ..row
            },
            Row { class: 0, ..row },
            Row { slot: 1, ..row },
            Row { radius: 0, ..row },
        ] {
            assert!(!cols.matches(&changed));
        }
    }
}
