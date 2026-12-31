//! C3HUNT. Reuse decoded shader bytes among the title's 142479f10 workers
//! from the render-size reset callback through the next render token.
//! See docs/topics/hle.md "What a frame reset costs".

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::sync::atomic::{
    AtomicBool, AtomicUsize,
    Ordering::{Acquire, Relaxed, Release},
};
use std::sync::{Arc, Condvar, Mutex, OnceLock};
#[cfg(not(feature = "monitors"))]
use std::thread::ThreadId;
use std::time::Duration;

#[cfg(feature = "monitors")]
#[path = "psotimes.rs"]
mod timing;
#[cfg(all(test, feature = "monitors"))]
use timing::Lookups;
#[cfg(feature = "monitors")]
pub(crate) use timing::report;
#[cfg(feature = "monitors")]
use timing::{
    Batch, DECODE, ENTER, GIVE, Job, LEAVE, Pool, TAKE, decode, enter, give, leave, ns,
    stage_result, take,
};

const BUILD: &str = "b99f876b74d4a77f03af5f878223b27bd647b5c35a79d5decd9f716504239e93";
const MAKE: usize = 0x247_9760;
const STAGE: usize = 0x086_f8e0;
static BASE: AtomicUsize = AtomicUsize::new(0);
static POOL: OnceLock<Mutex<Pool>> = OnceLock::new();
static VERIFY: AtomicBool = AtomicBool::new(false);
static REUSE: AtomicBool = AtomicBool::new(false);
static JOIN: AtomicBool = AtomicBool::new(false);
// Odd during a reset. A job that straddles the boundary cannot populate the next reset.
static RESET: AtomicUsize = AtomicUsize::new(0);

// C3HUNT. An explicit override wins, including in verification-only runs.
// Unknown values disable sharing. The title build and call sites must still match.
fn join_requested(value: Option<&std::ffi::OsStr>) -> bool {
    value.is_none_or(|v| v == "1")
}

fn join_enabled() -> bool {
    join_requested(std::env::var_os("LARP_RESET_JOIN").as_deref())
}

pub(crate) fn enabled() -> bool {
    let set = |name| std::env::var(name).is_ok_and(|v| v == "1");
    join_enabled()
        || (cfg!(feature = "monitors") && (set("LARP_RESET_TIMES") || set("LARP_RESET_REUSE")))
}

thread_local! {
    static ARMED: Cell<bool> = const { Cell::new(false) };
}

// A missing token hook or a callback on any other thread cannot arm reuse.
// Each token admits one reset. A repeated callback invalidates the first.
pub fn frame() {
    if !VERIFY.load(Relaxed) {
        return;
    }
    discard();
    ARMED.set(true);
}

pub fn sizes() {
    if !VERIFY.load(Relaxed) {
        return;
    }
    if !ARMED.with(|armed| open(&RESET, armed)) {
        discard();
    }
}

fn open(generation: &AtomicUsize, armed: &Cell<bool>) -> bool {
    let epoch = generation.load(Acquire);
    armed.replace(false)
        && epoch & 1 == 0
        && generation
            .compare_exchange(epoch, epoch + 1, Release, Relaxed)
            .is_ok()
}

fn discard() {
    if RESET.load(Acquire) & 1 == 0 {
        return;
    }
    let Some(pool) = POOL.get() else { return };
    let mut p = pool.lock().unwrap_or_else(|e| e.into_inner());
    let _batch = close(&mut p);
    drop(p);
}

fn close(p: &mut Pool) -> Batch {
    if RESET.load(Relaxed) & 1 != 0 {
        RESET.fetch_add(1, Release);
    }
    let b = std::mem::take(&mut p.batch);
    for (_, ready) in b.lookups.owners.values() {
        ready.notify_all();
    }
    b
}

fn call(at: usize, target: usize) -> [u8; 5] {
    let [a, b, c, d] = ((target as i32) - (at as i32 + 5)).to_le_bytes();
    [0xe8, a, b, c, d]
}

/// # Safety
/// The title is mapped at base and has not started yet.
pub unsafe fn install(hash: &str, base: usize) {
    if !hash.eq_ignore_ascii_case(BUILD) || !enabled() {
        return;
    }
    let stage = stage as *const () as usize;
    let sites = [
        #[cfg(feature = "monitors")]
        (0x0b5_abf5, TAKE, take as *const () as usize),
        (0x247_9f1c, MAKE, make as *const () as usize),
        #[cfg(feature = "monitors")]
        (0x247_9f24, GIVE, give as *const () as usize),
        (0x086_f14f, STAGE, stage),
        (0x086_f19d, STAGE, stage),
        (0x086_f1eb, STAGE, stage),
        (0x086_f239, STAGE, stage),
        (0x086_f287, STAGE, stage),
        #[cfg(feature = "monitors")]
        (0x086_f96a, ENTER, enter as *const () as usize),
        #[cfg(feature = "monitors")]
        (0x086_f9d3, LEAVE, leave as *const () as usize),
        #[cfg(feature = "monitors")]
        (0x086_fa1e, DECODE, decode as *const () as usize),
    ];
    BASE.store(base, Relaxed);
    for (at, target, hook) in sites {
        // SAFETY: the loader verifies the direct call and its exact destination.
        // Each wrapper forwards its arguments with the original Win64 ABI.
        if let Err(e) = unsafe { larp_loader::call_site(base + at, &call(at, target), hook) } {
            tracing::warn!(
                "C3HUNT pipeline jobs: optimization disabled, call at title+{at:#x}: {e}"
            );
            return;
        }
    }
    POOL.get_or_init(Default::default);
    let join = join_enabled();
    JOIN.store(join, Relaxed);
    let reuse = join || std::env::var("LARP_RESET_REUSE").is_ok_and(|v| v == "1");
    REUSE.store(reuse, Relaxed);
    VERIFY.store(
        reuse || std::env::var("LARP_RESET_VERIFY").is_ok_and(|v| v == "1"),
        Relaxed,
    );
    #[cfg(feature = "monitors")]
    tracing::info!(
        reuse,
        join,
        "C3HUNT pipeline jobs: timing 142479f10 and shader reads under 1475e7600"
    );
}

/// The title's two seeks and exact-length read in FUN_14086f8e0.
#[derive(Clone, Copy, Hash, Eq, PartialEq)]
struct Read {
    // All pointer-shaped fields are identities only and are never followed
    // after the call. A different shader record gets its own verification.
    record: usize,
    file: usize,
    handle: usize,
    offset: u64,
    len: u32,
    stage: u8,
}

impl Read {
    fn eligible(self) -> bool {
        self.record != 0
            && self.file != 0
            && self.handle != usize::MAX
            && (1..=5).contains(&self.stage)
            && (1..=PER_STAGE).contains(&(self.len as usize))
            && self.offset.checked_add(u64::from(self.len)).is_some()
    }
}

// Exact copies only for the current reset. Never keep a pointer to stage output.
const PER_STAGE: usize = 8 << 20;
const MAX_BYTES: usize = 96 << 20;

#[derive(Default)]
struct Verify {
    copies: HashMap<Read, Arc<[u8]>>,
    bytes: usize,
    #[cfg(feature = "monitors")]
    skipped: usize,
    #[cfg(feature = "monitors")]
    equal: usize,
    different: usize,
    #[cfg(feature = "monitors")]
    compared_bytes: u64,
}

impl Verify {
    fn examine(&mut self, key: Read, bytes: &[u8]) {
        if bytes.is_empty() || bytes.len() > PER_STAGE {
            #[cfg(feature = "monitors")]
            {
                self.skipped += 1;
            }
        } else if let Some(known) = self.copies.get(&key) {
            #[cfg(feature = "monitors")]
            {
                self.compared_bytes += bytes.len() as u64;
            }
            if known.as_ref() == bytes {
                #[cfg(feature = "monitors")]
                {
                    self.equal += 1;
                }
            } else {
                self.different += 1;
            }
        } else if self.bytes + bytes.len() <= MAX_BYTES && self.copies.len() < 65_536 {
            self.bytes += bytes.len();
            self.copies.insert(key, bytes.into());
        } else {
            #[cfg(feature = "monitors")]
            {
                self.skipped += 1;
            }
        }
    }

    #[cfg(feature = "monitors")]
    fn valid(&self, locks: usize, distinct: usize) -> bool {
        self.copies.len() + self.equal + self.different + self.skipped == locks
            && (self.skipped != 0 || self.copies.len() == distinct)
            && self.bytes <= MAX_BYTES
    }

    fn resident(&self, key: Read) -> Option<Arc<[u8]>> {
        if self.different != 0 || !key.eligible() {
            return None;
        }
        let data = self.copies.get(&key)?;
        // A decoded buffer beginning with the title's compression marker would enter
        // the decoder again, even through the resident branch at 0x14086f91f.
        if data.len() < 2 || data.len() > PER_STAGE || data.starts_with(&0xdce7u16.to_le_bytes()) {
            return None;
        }
        Some(Arc::clone(data))
    }
}

#[cfg(not(feature = "monitors"))]
#[derive(Default)]
struct Lookups {
    owners: HashMap<Read, (ThreadId, Arc<Condvar>)>,
}

#[cfg(not(feature = "monitors"))]
#[derive(Default)]
struct Batch {
    verify: Verify,
    lookups: Lookups,
}

#[cfg(not(feature = "monitors"))]
#[derive(Default)]
struct Pool {
    batch: Batch,
}

#[cfg(not(feature = "monitors"))]
#[derive(Default, Copy, Clone)]
struct Job {
    epoch: usize,
    calls: u8,
    running: bool,
    bad: bool,
}

thread_local! {
    static JOB: Cell<Option<Job>> = const { Cell::new(None) };
    // Keep the stage's bytes alive until 142479760 has submitted the entire stream.
    // This ownership is independent of the reset map, which another thread can drop.
    static PINS: RefCell<Vec<Arc<[u8]>>> = const { RefCell::new(Vec::new()) };
}

fn update(f: impl FnOnce(&mut Job)) {
    if let Some(mut job) = JOB.get() {
        f(&mut job);
        JOB.set(Some(job));
    }
}

extern "system" fn make(pipeline: usize) {
    // SAFETY: the original takes job[4], the pipeline. The worker next returns its descriptor.
    let original = unsafe {
        std::mem::transmute::<usize, extern "system" fn(usize)>(BASE.load(Relaxed) + MAKE)
    };
    let epoch = RESET.load(Acquire);
    if !cfg!(feature = "monitors") && epoch & 1 == 0 && JOB.get().is_none() {
        return original(pipeline);
    }
    let previous_job = JOB.get();
    JOB.set(Some(Job {
        bad: previous_job.is_some(),
        epoch,
        ..Job::default()
    }));
    let previous = PINS.replace(Vec::new());
    #[cfg(feature = "monitors")]
    let start = std::time::Instant::now();
    original(pipeline);
    #[cfg(feature = "monitors")]
    update(|j| j.wall = ns(start));
    #[cfg(not(feature = "monitors"))]
    JOB.set(previous_job);
    drop(PINS.replace(previous));
}

// The original accesses the three file fields only for a stage without resident
// bytecode. The stage record remains live for the duration of this call.
unsafe fn requested(shader: usize, index: u8, stage: u8) -> Option<Read> {
    if shader == 0 || index != 0 {
        return None;
    }
    let src = shader as *const u8;
    // SAFETY: the title tests the pointer at +8, then reads these same fields at
    // 0x14086f918 and 0x14086f96f..0x14086f9be on precisely this branch.
    unsafe {
        if src.add(8).cast::<usize>().read_unaligned() != 0 {
            return None;
        }
        Some(Read {
            record: shader,
            file: src.add(0x38).cast::<usize>().read_unaligned(),
            handle: src.add(0x30).cast::<usize>().read_unaligned(),
            offset: src.add(0x40).cast::<u64>().read_unaligned(),
            len: src.add(0x20).cast::<u32>().read_unaligned(),
            stage,
        })
    }
}

// C3HUNT. The caller retains the miss through the original call and capture.
// No title lock is held here. An unusable output still releases all waiters.
struct Miss<'a> {
    pool: &'a Mutex<Pool>,
    generation: &'a AtomicUsize,
    epoch: usize,
    key: Read,
    owner: bool,
}

impl Drop for Miss<'_> {
    fn drop(&mut self) {
        let mut p = self.pool.lock().unwrap_or_else(|e| e.into_inner());
        if self.epoch != self.generation.load(Relaxed) {
            return;
        }
        let l = &mut p.batch.lookups;
        #[cfg(feature = "monitors")]
        {
            l.end(self.key);
        }
        if self.owner
            && let Some((_, ready)) = l.owners.remove(&self.key)
        {
            #[cfg(feature = "monitors")]
            {
                l.released += 1;
            }
            drop(p);
            ready.notify_all();
        }
    }
}

enum Lookup<'a> {
    Hit(Arc<[u8]>),
    Read(Miss<'a>),
}

fn lookup<'a>(
    pool: &'a Mutex<Pool>,
    generation: &'a AtomicUsize,
    epoch: usize,
    key: Read,
    join: Option<Duration>,
) -> Option<Lookup<'a>> {
    if epoch & 1 == 0 {
        return None;
    }
    let mut p = pool.lock().ok()?;
    if epoch != generation.load(Relaxed) {
        return None;
    }
    #[cfg(feature = "monitors")]
    if p.batch.sum.bad {
        return None;
    }
    let mut owner = false;
    #[cfg(feature = "monitors")]
    let mut waited = None;
    if let Some(limit) = join
        && key.eligible()
        && p.batch.verify.different == 0
        && !p.batch.verify.copies.contains_key(&key)
    {
        let thread = std::thread::current().id();
        let l = &mut p.batch.lookups;
        // A leader never waits on another key, even if the title re-enters.
        if l.owners.values().any(|(id, _)| *id == thread) {
            #[cfg(feature = "monitors")]
            {
                l.nested += 1;
            }
        } else if let Some((_, ready)) = l.owners.get(&key) {
            let ready = Arc::clone(ready);
            #[cfg(feature = "monitors")]
            {
                l.waits += 1;
            }
            #[cfg(feature = "monitors")]
            let start = std::time::Instant::now();
            // Only wait on this particular owner. Spurious wakeups share one
            // deadline. The pool mutex is released for the entire sleep.
            let (guard, _result) = ready
                .wait_timeout_while(p, limit, |p| {
                    generation.load(Relaxed) == epoch
                        && p.batch
                            .lookups
                            .owners
                            .get(&key)
                            .is_some_and(|(_, active)| Arc::ptr_eq(active, &ready))
                })
                .ok()?;
            p = guard;
            if epoch != generation.load(Relaxed) {
                return None;
            }
            #[cfg(feature = "monitors")]
            {
                if p.batch.sum.bad {
                    return None;
                }
                p.batch.lookups.wait_ns += ns(start);
                waited = Some(_result.timed_out());
            }
        } else {
            l.owners.insert(key, (thread, Arc::new(Condvar::new())));
            #[cfg(feature = "monitors")]
            {
                l.reserved += 1;
            }
            owner = true;
        }
    }
    let b = &mut p.batch;
    #[cfg(feature = "monitors")]
    let l = &mut b.lookups;
    #[cfg(feature = "monitors")]
    let hit = l.begin(&b.verify, key);
    #[cfg(not(feature = "monitors"))]
    let hit = b.verify.resident(key);
    if let Some(data) = hit {
        #[cfg(feature = "monitors")]
        {
            l.joined += usize::from(waited.is_some());
        }
        return Some(Lookup::Hit(data));
    }
    #[cfg(feature = "monitors")]
    if let Some(timeout) = waited {
        l.timeout += usize::from(timeout);
        l.unavailable += usize::from(!timeout);
    }
    Some(Lookup::Read(Miss {
        pool,
        generation,
        epoch,
        key,
        owner,
    }))
}

// Only +8 (resident pointer) and +0x20 (u32 size) are read in this branch.
// Let the title itself set its storage/output pair and balance its TLS depth.
fn descriptor(data: &[u8]) -> [usize; 9] {
    let mut record = [0; 9];
    record[1] = data.as_ptr() as usize;
    record[4] = data.len();
    record
}

unsafe extern "system" fn stage(out: usize, shader: usize, storage: usize, index: u8) {
    type Stage = extern "system" fn(usize, usize, usize, u8);
    // SAFETY: the five calls pass the shader, its output, scratch and variant to FUN_14086f8e0.
    let original = unsafe { std::mem::transmute::<usize, Stage>(BASE.load(Relaxed) + STAGE) };
    let Some(prior) = JOB.get() else {
        return original(out, shader, storage, index);
    };
    if prior.bad || prior.running || prior.calls >= 5 {
        update(|j| j.bad = true);
        return original(out, shader, storage, index);
    }
    update(|j| {
        j.running = true;
        j.calls += 1;
    });
    #[cfg(feature = "monitors")]
    let start = std::time::Instant::now();
    // SAFETY: the title passes either null or the live record for this stage.
    let request = unsafe { requested(shader, index, prior.calls + 1) };
    let probe = request.filter(|_| REUSE.load(Relaxed)).and_then(|key| {
        let join = JOIN.load(Relaxed).then_some(Duration::from_millis(4));
        lookup(POOL.get()?, &RESET, prior.epoch, key, join)
    });
    let (hit, miss) = match probe {
        Some(Lookup::Hit(data)) => (Some(data), None),
        Some(Lookup::Read(guard)) => (None, Some(guard)),
        None => (None, None),
    };
    let reused = if let Some(data) = hit {
        let resident = descriptor(&data);
        PINS.with_borrow_mut(|pins| pins.push(data));
        original(out, resident.as_ptr() as usize, storage, 0);
        true
    } else {
        original(out, shader, storage, index);
        false
    };
    #[cfg(feature = "monitors")]
    stage_result(prior, request, reused, ns(start));
    update(|j| {
        j.running = false;
        if !reused
            && !j.bad
            && j.epoch & 1 != 0
            && let Some(key) = request
            && (!REUSE.load(Relaxed) || miss.is_some())
            && let Some(pool) = POOL.get()
        {
            #[cfg(feature = "monitors")]
            let checking = std::time::Instant::now();
            let mut p = pool.lock().unwrap_or_else(|e| e.into_inner());
            if RESET.load(Relaxed) == j.epoch {
                // SAFETY: the two-word output and scratch slot are live through
                // the later CreatePipelineState call in 142479760. Either the
                // file or decoded path stores its allocation in both locations.
                let ([ptr, len], scratch, after) = unsafe {
                    (
                        (out as *const [usize; 2]).read_unaligned(),
                        (storage as *const usize).read_unaligned(),
                        requested(shader, index, key.stage),
                    )
                };
                let bytes = if key.eligible()
                    && after == Some(key)
                    && ptr != 0
                    && ptr == scratch
                    && (2..=PER_STAGE).contains(&len)
                {
                    // SAFETY: the title just wrote these bytes and their length.
                    unsafe { std::slice::from_raw_parts(ptr as *const u8, len) }
                } else {
                    &[]
                };
                p.batch.verify.examine(key, bytes);
            }
            drop(p);
            #[cfg(feature = "monitors")]
            {
                j.verify += ns(checking);
            }
        }
    });
    drop(miss);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn joining_defaults_on_with_explicit_opt_out() {
        assert!(super::join_requested(None));
        assert!(super::join_requested(Some("1".as_ref())));
        assert!(!super::join_requested(Some("0".as_ref())));
        assert!(!super::join_requested(Some("invalid".as_ref())));
    }

    #[test]
    fn psotimes_reset_requires_prior_token_and_exactly_one_callback() {
        let armed = Cell::new(false);
        let epoch = AtomicUsize::new(0);
        assert!(!open(&epoch, &armed));
        armed.set(true);
        assert!(open(&epoch, &armed));
        assert!(!open(&epoch, &armed));
        assert_eq!(epoch.load(Relaxed), 1);
        epoch.store(2, Relaxed);
        assert!(!open(&epoch, &armed));
        armed.set(true);
        assert!(open(&epoch, &armed));
        assert_eq!(epoch.load(Relaxed), 3);
    }

    #[test]
    fn psotimes_only_index_zero_nonresident_stage_uses_file_abi() {
        let mut src = [0usize; 9];
        src[4] = 1234;
        src[6] = 812;
        src[7] = 613;
        src[8] = 14052;
        let addr = src.as_ptr() as usize;
        // SAFETY: this test record includes all fields through the final offset at +0x40.
        let key = unsafe { requested(addr, 0, 3) }.unwrap();
        assert!(
            key == Read {
                record: addr,
                file: 613,
                handle: 812,
                offset: 14052,
                len: 1234,
                stage: 3
            }
        );
        // SAFETY: same test record and a variant which must be left alone.
        assert!(unsafe { requested(addr, 1, 3) }.is_none());
        assert!(
            !Read {
                offset: u64::MAX,
                ..key
            }
            .eligible()
        );
        assert!(!Read { len: 0, ..key }.eligible());
    }

    #[test]
    fn psotimes_reservations_release_even_on_invalid_data_and_timeout() {
        let k = Read {
            record: 3,
            file: 4,
            handle: 2,
            offset: 100,
            len: 256,
            stage: 1,
        };
        let pool = Mutex::new(Pool::default());
        let generation = AtomicUsize::new(1);
        let read = |key| lookup(&pool, &generation, 1, key, Some(Duration::ZERO));
        let Some(Lookup::Read(owner)) = read(k) else {
            panic!()
        };
        assert!(owner.owner);
        assert!(matches!(
            read(k),
            Some(Lookup::Read(Miss { owner: false, .. }))
        ));
        std::thread::scope(|s| {
            s.spawn(|| {
                assert!(matches!(
                    read(k),
                    Some(Lookup::Read(Miss { owner: false, .. }))
                ))
            });
        });
        pool.lock().unwrap().batch.verify.examine(k, &[]);
        drop(owner);
        assert!(matches!(
            read(Read { len: u32::MAX, ..k }),
            Some(Lookup::Read(Miss { owner: false, .. }))
        ));
        let p = pool.lock().unwrap();
        let l = &p.batch.lookups;
        assert!(l.owners.is_empty());
        #[cfg(feature = "monitors")]
        assert_eq!(
            (l.reserved, l.released, l.nested, l.waits, l.timeout),
            (1, 1, 1, 1, 1)
        );
        #[cfg(feature = "monitors")]
        assert!(l.valid(&Job {
            locks: 4,
            stages: l.wait_ns,
            ..Job::default()
        }));
    }

    #[test]
    fn psotimes_new_epoch_owns_its_reservation() {
        let k = Read {
            record: 3,
            file: 4,
            handle: 2,
            offset: 100,
            len: 256,
            stage: 1,
        };
        let pool = Mutex::new(Pool::default());
        let generation = AtomicUsize::new(1);
        let read = |epoch| lookup(&pool, &generation, epoch, k, Some(Duration::ZERO));
        let old = read(1).unwrap();
        generation.store(3, Relaxed);
        pool.lock().unwrap().batch = Batch::default();
        let current = read(3).unwrap();
        drop(old);
        assert!(read(1).is_none());
        assert_eq!(pool.lock().unwrap().batch.lookups.owners.len(), 1);
        pool.lock().unwrap().batch.verify.examine(k, b"DXBC");
        drop(current);
        assert!(matches!(read(3), Some(Lookup::Hit(_))));
        let p = pool.lock().unwrap();
        assert!(p.batch.lookups.owners.is_empty());
        #[cfg(feature = "monitors")]
        assert!(p.batch.lookups.valid(&Job {
            locks: 1,
            reused: 1,
            ..Job::default()
        }));
    }

    #[cfg(feature = "monitors")]
    #[test]
    fn psotimes_overlapping_misses_and_blocked_hits_are_distinct() {
        let k = Read {
            record: 3,
            file: 4,
            handle: 2,
            offset: 100,
            len: 256,
            stage: 1,
        };
        let mut v = Verify::default();
        let mut l = Lookups::default();
        assert!(l.begin(&v, k).is_none());
        assert!(l.begin(&v, k).is_none());
        v.examine(k, &[1, 2]);
        l.end(k);
        assert!(l.begin(&v, k).is_some());
        v.examine(k, &[1, 2]);
        l.end(k);
        let marked = Read { stage: 2, ..k };
        v.examine(marked, &[0xe7, 0xdc]);
        assert!(l.begin(&v, marked).is_none());
        let sum = Job {
            locks: 3,
            reused: 1,
            ..Job::default()
        };
        assert!(!l.valid(&sum));
        l.end(marked);
        assert!(l.valid(&sum));
        assert_eq!((l.first, l.overlap, l.blocked, l.hit), (1, 1, 1, 1));
    }

    #[test]
    fn psotimes_resident_data_survives_the_reset_and_refuses_ambiguous_keys() {
        let k = Read {
            record: 3,
            file: 4,
            handle: 2,
            offset: 100,
            len: 256,
            stage: 1,
        };
        let mut v = Verify::default();
        v.examine(k, &[0x44, 0x58, 0x42, 0x43]);
        let pin = v.resident(k).unwrap();
        let desc = descriptor(&pin);
        assert_eq!((desc[1], desc[4]), (pin.as_ptr() as usize, 4));
        // SAFETY: this is the nine-word descriptor our original helper sees.
        assert!(unsafe { requested(desc.as_ptr() as usize, 0, 1) }.is_none());
        assert!(v.resident(Read { record: 7, ..k }).is_none());
        assert!(v.resident(Read { file: 8, ..k }).is_none());
        assert!(v.resident(Read { handle: 10, ..k }).is_none());
        assert!(v.resident(Read { len: 8, ..k }).is_none());
        assert!(v.resident(Read { stage: 2, ..k }).is_none());
        assert!(v.resident(Read { offset: 1, ..k }).is_none());
        let marked = Read { handle: 8, ..k };
        v.examine(marked, &[0xe7, 0xdc, 1, 0]);
        assert!(v.resident(marked).is_none());
        v.examine(k, &[0, 0, 1, 0]);
        assert!(v.resident(k).is_none());
        drop(v);
        assert_eq!(pin.as_ref(), b"DXBC");
        assert!(Verify::default().resident(k).is_none());
        #[cfg(feature = "monitors")]
        let j = Job {
            requests: 2,
            reused: 1,
            locks: 1,
            releases: 1,
            ..Job::default()
        };
        #[cfg(feature = "monitors")]
        assert!(j.valid() && !Job { reused: 2, ..j }.valid());
    }

    #[cfg(feature = "monitors")]
    #[test]
    fn psotimes_decoded_bytes_compare_length_content_and_budget() {
        let k = Read {
            record: 3,
            file: 4,
            handle: 2,
            offset: 100,
            len: 256,
            stage: 1,
        };
        let mut v = Verify::default();
        v.examine(k, &[1, 2]);
        v.examine(k, &[1, 2]);
        v.examine(k, &[1, 3]);
        v.examine(k, &[1]);
        v.examine(Read { stage: 2, ..k }, &[1, 3]);
        assert_eq!(
            (v.copies.len(), v.equal, v.different, v.bytes),
            (2, 1, 2, 4)
        );
        assert!(v.valid(5, 2) && !v.valid(4, 2));
        v.bytes = MAX_BYTES;
        v.examine(Read { stage: 3, ..k }, &[4]);
        v.examine(k, &[]);
        assert!(v.valid(7, 3) && v.skipped == 2);
    }

    #[cfg(feature = "monitors")]
    #[test]
    fn psotimes_accounts_for_reused_slots_and_rejects_bad_pairs() {
        assert_eq!(call(0x0b5_abf5, TAKE), [0xe8, 0xd6, 0x4f, 0x44, 0x00]);
        assert_eq!(call(0x247_9f1c, MAKE), [0xe8, 0x3f, 0xf8, 0xff, 0xff]);
        let mut p = Pool::default();
        let key = Some(Read {
            record: 3,
            file: 4,
            handle: 2,
            offset: 100,
            len: 256,
            stage: 1,
        });
        let j = Job {
            wall: 90,
            stages: 80,
            reads: [key, key, None, None, None],
            requests: 2,
            locks: 2,
            releases: 2,
            wait: 50,
            held: 20,
            unlock: 4,
            decode: 5,
            ..Job::default()
        };
        for _ in 0..2 {
            p.take(7, 42);
            p.give(7, Some(j));
        }
        assert!(p.batch.sum.valid() && p.busy.is_empty());
        assert_eq!(
            (p.batch.bytes, p.batch.unique_bytes, p.batch.largest),
            (1024, 256, 256)
        );
        assert_eq!(
            (
                p.batch.sum.locks,
                p.batch.distinct.len(),
                p.batch.jobs,
                p.batch.returned
            ),
            (4, 1, 2, 2)
        );
        p.give(7, Some(j));
        assert!(!p.batch.sum.valid());
        assert!(!Job { releases: 1, ..j }.valid());
        assert!(!Job { held: 22, ..j }.valid());
    }
}
