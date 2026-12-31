//! C3HUNT. Account for the title's graphics pipeline jobs between reset tokens.
//! FUN_140b5a5d0 takes a free descriptor before submitting FUN_142479f10. That
//! worker builds one pipeline and returns the descriptor. Two different kinds
//! of jobs share this pool, so time only these particular call sites.

use super::{BASE, JOB, POOL, REUSE, Read, VERIFY, Verify, close, update};
use std::collections::{HashMap, HashSet};
use std::sync::atomic::Ordering::Relaxed;
use std::sync::{Arc, Condvar};
use std::thread::ThreadId;
use std::time::Instant;

pub(super) const TAKE: usize = 0x0f9_fbd0;
pub(super) const GIVE: usize = 0x069_9390;
pub(super) const ENTER: usize = 0x000_4b40;
pub(super) const LEAVE: usize = 0x4d9_dab0;
pub(super) const DECODE: usize = 0x511_89f0;
pub(super) const FILE_LOCK: usize = 0x75e_7600;

// C3HUNT: distinguish a first read still in flight from an existing copy the
// resident branch refused. A faster concurrent reader can publish first.
#[derive(Default)]
pub(super) struct Lookups {
    pub(super) pending: HashMap<Read, usize>,
    pub(super) owners: HashMap<Read, (ThreadId, Arc<Condvar>)>,
    pub(super) reserved: usize,
    pub(super) released: usize,
    pub(super) waits: usize,
    pub(super) joined: usize,
    pub(super) timeout: usize,
    pub(super) unavailable: usize,
    pub(super) nested: usize,
    pub(super) wait_ns: u64,
    pub(super) first: usize,
    pub(super) overlap: usize,
    pub(super) blocked: usize,
    pub(super) hit: usize,
    pub(super) completed: usize,
}

impl Lookups {
    pub(super) fn begin(&mut self, found: &Verify, key: Read) -> Option<Arc<[u8]>> {
        if let Some(data) = found.resident(key) {
            self.hit += 1;
            return Some(data);
        }
        let n = self.pending.entry(key).or_default();
        if found.copies.contains_key(&key) {
            self.blocked += 1;
        } else if *n != 0 {
            self.overlap += 1;
        } else {
            self.first += 1;
        }
        *n += 1;
        None
    }

    pub(super) fn end(&mut self, key: Read) {
        if let Some(n) = self.pending.get_mut(&key) {
            *n -= 1;
            if *n == 0 {
                self.pending.remove(&key);
            }
            self.completed += 1;
        }
    }

    pub(super) fn valid(&self, job: &Job) -> bool {
        self.pending.is_empty()
            && self.first + self.overlap + self.blocked == self.completed
            && self.completed == job.locks
            && self.hit == job.reused
            && self.owners.is_empty()
            && self.reserved == self.released
            && self.reserved <= self.first
            && self.waits == self.joined + self.timeout + self.unavailable
            && self.joined <= self.hit
            && self.wait_ns <= job.stages.saturating_sub(job.inside())
    }
}

#[derive(Default, Clone, Copy)]
pub(super) struct Job {
    pub(super) epoch: usize,
    pub(super) requests: usize,
    pub(super) reused: usize,
    pub(super) saved: u64,
    pub(super) wall: u64,
    pub(super) stages: u64,
    pub(super) calls: u8,
    pub(super) running: bool,
    pub(super) reads: [Option<Read>; 5],
    pub(super) locks: usize,
    pub(super) releases: usize,
    pub(super) acquired: Option<Instant>,
    pub(super) wait: u64,
    pub(super) held: u64,
    pub(super) unlock: u64,
    pub(super) decodes: usize,
    pub(super) decode: u64,
    pub(super) verify: u64,
    pub(super) bad: bool,
}

#[derive(Default)]
pub(super) struct Pool {
    pub(super) busy: HashSet<usize>,
    pub(super) first: usize,
    pub(super) batch: Batch,
}

#[derive(Default)]
pub(super) struct Batch {
    pub(super) taken: usize,
    pub(super) direct: usize,
    pub(super) get_ns: u64,
    pub(super) jobs: usize,
    pub(super) returned: usize,
    pub(super) distinct: HashSet<Read>,
    storage: HashMap<Read, usize>,
    pub(super) bytes: u64,
    pub(super) unique_bytes: u64,
    pub(super) largest: u32,
    pub(super) sum: Job,
    pub(super) verify: Verify,
    pub(super) lookups: Lookups,
}

impl Pool {
    pub(super) fn take(&mut self, descriptor: usize, elapsed: u64) {
        let b = &mut self.batch;
        b.get_ns += elapsed;
        if descriptor == 0 {
            b.direct += 1;
        } else {
            b.taken += 1;
            b.sum.bad |= !self.busy.insert(descriptor) || self.busy.len() > 32;
        }
    }

    pub(super) fn give(&mut self, descriptor: usize, job: Option<Job>) {
        let b = &mut self.batch;
        b.returned += 1;
        b.sum.bad |= !self.busy.remove(&descriptor);
        let Some(j) = job else { return };
        b.jobs += 1;
        let sum = &mut b.sum;
        sum.bad |= !j.valid() || j.reads.iter().flatten().count() != j.locks;
        sum.wall += j.wall;
        sum.requests += j.requests;
        sum.reused += j.reused;
        sum.saved += j.saved;
        sum.stages += j.stages;
        sum.locks += j.locks;
        sum.releases += j.releases;
        sum.wait += j.wait;
        sum.held += j.held;
        sum.unlock += j.unlock;
        sum.decodes += j.decodes;
        sum.decode += j.decode;
        sum.verify += j.verify;
        for read in j.reads.into_iter().flatten() {
            b.bytes += u64::from(read.len);
            b.largest = b.largest.max(read.len);
            if b.distinct.insert(read) {
                b.storage
                    .entry(Read { record: 0, ..read })
                    .or_insert(read.record);
                b.unique_bytes += u64::from(read.len);
            }
        }
    }
}

impl Batch {
    // Measure what the record discriminator cost without assuming identical
    // content across two records pointing at the same file range.
    fn aliases(&self) -> (usize, usize, usize) {
        let mut counts = (0, 0, 0);
        if self.storage.len() == self.distinct.len() {
            return counts;
        }
        for &key in &self.distinct {
            let Some(&record) = self.storage.get(&Read { record: 0, ..key }) else {
                continue;
            };
            if record == key.record {
                continue;
            }
            let first = self.verify.copies.get(&Read { record, ..key });
            match (first, self.verify.copies.get(&key)) {
                (Some(a), Some(b)) if a.as_ref() == b.as_ref() => counts.0 += 1,
                (Some(_), Some(_)) => counts.1 += 1,
                _ => counts.2 += 1,
            }
        }
        counts
    }
}

impl Job {
    pub(super) fn inside(&self) -> u64 {
        self.wait + self.held + self.unlock + self.decode
    }

    pub(super) fn valid(&self) -> bool {
        !self.bad
            && self.locks == self.releases
            && self.acquired.is_none()
            && self.requests == self.locks + self.reused
            && self.inside() <= self.stages
            && self.stages + self.verify <= self.wall
    }
}

/// The reset's own render thread measures the checkout wall time. Worker
/// durations overlap it and one another. Only compare like totals.
pub(crate) fn report(token: u64, reset: bool) {
    let Some(pool) = POOL.get() else { return };
    let mut p = pool.lock().unwrap_or_else(|e| e.into_inner());
    let busy = p.busy.len();
    let first = std::mem::replace(&mut p.first, busy);
    let b = close(&mut p);
    drop(p);
    if !reset {
        return;
    }
    let s = b.sum;
    let v = &b.verify;
    let l = &b.lookups;
    let reuse = REUSE.load(Relaxed);
    let verify = VERIFY.load(Relaxed);
    let (alias_equal, alias_different, alias_skipped) = b.aliases();
    if first + b.taken != b.returned + busy
        || b.jobs != b.returned
        || !s.valid()
        || b.storage.len() + alias_equal + alias_different + alias_skipped != b.distinct.len()
        || (verify && v.skipped == 0 && alias_skipped != 0)
        || b.distinct.len() > s.locks
        || b.unique_bytes > b.bytes
        || (verify && !v.valid(s.locks, b.distinct.len()))
        || (reuse && !l.valid(&s))
    {
        tracing::warn!(
            token,
            first,
            taken = b.taken,
            jobs = b.jobs,
            returned = b.returned,
            busy,
            requests = s.requests,
            reused = s.reused,
            locks = s.locks,
            releases = s.releases,
            kept = v.copies.len(),
            equal = v.equal,
            first_miss = l.first,
            overlap = l.overlap,
            blocked = l.blocked,
            pending = l.pending.len(),
            reserved = l.reserved,
            released = l.released,
            waits = l.waits,
            joined = l.joined,
            timeout = l.timeout,
            unavailable = l.unavailable,
            nested = l.nested,
            different = v.different,
            skipped = v.skipped,
            "C3HUNT pipeline jobs: accounting failed"
        );
        return;
    }
    tracing::info!(
        token,
        first,
        taken = b.taken,
        direct = b.direct,
        jobs = b.jobs,
        returned = b.returned,
        busy,
        take_us = b.get_ns / 1000,
        worker_us = s.wall / 1000,
        stages_us = s.stages / 1000,
        requests = s.requests,
        reused = s.reused,
        saved_bytes = s.saved,
        locks = s.locks,
        releases = s.releases,
        distinct = b.distinct.len(),
        decodes = s.decodes,
        storage_keys = b.storage.len(),
        record_aliases = b.distinct.len() - b.storage.len(),
        read_bytes = b.bytes,
        unique_bytes = b.unique_bytes,
        largest = b.largest,
        lock_wait_us = s.wait / 1000,
        read_held_us = s.held / 1000,
        unlock_us = s.unlock / 1000,
        decode_us = s.decode / 1000,
        stage_rest_us = (s.stages - s.inside()) / 1000,
        other_worker_us = (s.wall - s.stages - s.verify) / 1000,
        verify_us = s.verify / 1000,
        "C3HUNT pipeline jobs: 142479f10 workers, stage reads under 1475e7600, check=ok"
    );
    if verify {
        tracing::info!(
            token,
            locks = s.locks,
            kept = v.copies.len(),
            kept_bytes = v.bytes,
            equal = v.equal,
            first_miss = l.first,
            overlap = l.overlap,
            blocked = l.blocked,
            hit = l.hit,
            completed = l.completed,
            reserved = l.reserved,
            released = l.released,
            waits = l.waits,
            joined = l.joined,
            timeout = l.timeout,
            unavailable = l.unavailable,
            nested = l.nested,
            join_wait_us = l.wait_ns / 1000,
            different = v.different,
            skipped = v.skipped,
            compared_bytes = v.compared_bytes,
            alias_equal,
            alias_different,
            alias_skipped,
            verify_us = s.verify / 1000,
            "C3HUNT pipeline jobs: decoded bytes, accounting check=ok"
        );
        if v.different != 0 {
            tracing::warn!(
                token,
                different = v.different,
                "C3HUNT pipeline jobs: one key gave different decoded bytes"
            );
        }
    }
}

pub(super) fn ns(start: Instant) -> u64 {
    start.elapsed().as_nanos() as u64
}

pub(super) extern "system" fn take() -> usize {
    // SAFETY: FUN_140f9fbd0 returns a free descriptor or null for a synchronous build.
    let original = unsafe {
        std::mem::transmute::<usize, extern "system" fn() -> usize>(BASE.load(Relaxed) + TAKE)
    };
    let start = Instant::now();
    let descriptor = original();
    let elapsed = ns(start);
    if let Some(pool) = POOL.get() {
        pool.lock()
            .unwrap_or_else(|e| e.into_inner())
            .take(descriptor, elapsed);
    }
    descriptor
}

pub(super) extern "system" fn give(descriptor: usize) {
    // Remove it before the title publishes it for immediate reuse by a different thread.
    let job = JOB.take();
    if let Some(pool) = POOL.get() {
        pool.lock()
            .unwrap_or_else(|e| e.into_inner())
            .give(descriptor, job);
    }
    // SAFETY: FUN_140699390 receives the job itself and restores the pool's count.
    let original = unsafe {
        std::mem::transmute::<usize, extern "system" fn(usize)>(BASE.load(Relaxed) + GIVE)
    };
    original(descriptor);
}

pub(super) extern "system" fn enter(lock: usize) -> usize {
    // SAFETY: FUN_140004b40 takes the title's recursive lock.
    let original = unsafe {
        std::mem::transmute::<usize, extern "system" fn(usize) -> usize>(BASE.load(Relaxed) + ENTER)
    };
    let start = Instant::now();
    let result = original(lock);
    let now = Instant::now();
    update(|j| {
        j.bad |= j.acquired.replace(now).is_some() || lock != BASE.load(Relaxed) + FILE_LOCK;
        j.locks += 1;
        j.wait += now.duration_since(start).as_nanos() as u64;
    });
    result
}

pub(super) extern "system" fn leave(lock: usize) {
    // SAFETY: FUN_144d9dab0 takes the same lock, after the two seeks and read.
    let original = unsafe {
        std::mem::transmute::<usize, extern "system" fn(usize)>(BASE.load(Relaxed) + LEAVE)
    };
    let start = Instant::now();
    original(lock);
    update(|j| {
        j.unlock += ns(start);
        j.releases += 1;
        if let Some(acquired) = j.acquired.take() {
            j.held += start.duration_since(acquired).as_nanos() as u64;
        } else {
            j.bad = true;
        }
        j.bad |= lock != BASE.load(Relaxed) + FILE_LOCK;
    });
}

pub(super) extern "system" fn decode(src: usize, dst: usize) {
    // SAFETY: the 0xdce7 branch passes two addresses. The result is unused.
    let original = unsafe {
        std::mem::transmute::<usize, extern "system" fn(usize, usize)>(BASE.load(Relaxed) + DECODE)
    };
    let start = Instant::now();
    original(src, dst);
    update(|j| {
        j.decodes += 1;
        j.decode += ns(start);
    });
}

pub(super) fn stage_result(prior: Job, request: Option<Read>, reused: bool, elapsed: u64) {
    update(|j| {
        j.stages += elapsed;
        j.requests += usize::from(request.is_some());
        if reused {
            j.reused += 1;
            j.saved += request.map_or(0, |key| u64::from(key.len));
            j.bad |= j.locks != prior.locks || j.decodes != prior.decodes;
        }
        if j.locks != prior.locks {
            if prior.locks < j.reads.len()
                && let Some(key) = request
            {
                j.reads[prior.locks] = Some(key);
            } else {
                j.bad = true;
            }
            j.bad |= j.locks != prior.locks + 1 || j.acquired.is_some();
        }
        j.bad |= request.is_some() && !reused && j.locks == prior.locks;
    });
}

#[test]
fn psotimes_distinct_records_do_not_share_unverified_bytes() {
    let first = Read {
        record: 1,
        file: 2,
        handle: 3,
        offset: 4,
        len: 5,
        stage: 1,
    };
    let same = Read { record: 2, ..first };
    let different = Read { record: 3, ..first };
    let absent = Read { record: 4, ..first };
    let mut p = Pool::default();
    p.take(1, 0);
    p.give(
        1,
        Some(Job {
            reads: [Some(first), Some(same), Some(different), Some(absent), None],
            locks: 4,
            releases: 4,
            requests: 4,
            ..Job::default()
        }),
    );
    p.batch.verify.examine(first, b"AAAA");
    p.batch.verify.examine(same, b"AAAA");
    p.batch.verify.examine(different, b"BBBB");
    assert_eq!(p.batch.storage.len(), 1);
    assert_eq!(p.batch.aliases(), (1, 1, 1));
}
