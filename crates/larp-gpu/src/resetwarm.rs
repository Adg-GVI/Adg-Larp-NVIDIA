//! C3HUNT dev trial. Speculatively create *new* committed depth textures during
//! a reset, for exact requests in the following render token. Only the two
//! previous tokens' successful descriptions are remembered. No resource,
//! title address or title object survives the batch in this module.
use std::sync::atomic::{
    AtomicBool, AtomicU8,
    Ordering::{Acquire, Release},
};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};
use windows::Win32::Graphics::Direct3D12::*;
use windows::core::Interface;

const CAP: u64 = 64 << 20;
const MAX_KEYS: usize = 64;
const MAX_EACH: usize = 96;
const MAX_COUNT: usize = 256;
const MIN_REPEAT: usize = 8;
const PROFILE_CAP: u64 = 128 << 20;
const PROFILE_COUNT: usize = 288;
const UNKNOWN: u8 = u8::MAX;
static QUALITY: AtomicU8 = AtomicU8::new(UNKNOWN);

// A hint about likely demand, never an identity key. Each hit still needs
// a new object for this device, epoch, complete descriptor and clear.
pub fn local_quality(value: Option<f64>) {
    let level = value
        .filter(|x| (0.0..=3.0).contains(x) && x.fract() == 0.0)
        .map_or(UNKNOWN, |x| x as u8);
    QUALITY.store(level, Release);
}

#[derive(Clone, Copy, PartialEq, Debug)]
struct Key {
    // Identity only. Creation always obtains the live device separately.
    device: usize,
    desc: D3D12_RESOURCE_DESC1,
    clear: [u32; 5],
}

#[derive(Clone, Copy, Debug)]
struct Entry {
    key: Key,
    bytes: u64,
    n: usize,
}

#[derive(Clone, Default)]
struct History {
    entries: Vec<Entry>,
    overflow: bool,
}

impl History {
    fn add(&mut self, key: Key, bytes: u64) {
        if let Some(e) = self.entries.iter_mut().find(|e| e.key.desc == key.desc) {
            // Same descriptor with different clear words, device or charge
            // is not a stable prediction, even when a subset matched.
            if e.key != key || e.bytes != bytes {
                e.bytes = 0;
            }
            e.n += 1;
        } else if self.entries.len() < MAX_KEYS {
            self.entries.push(Entry { key, bytes, n: 1 });
        } else {
            self.overflow = true;
        }
    }
}

#[derive(Default)]
struct Pair {
    old: History,
    recent: History,
}

impl Pair {
    fn push(&mut self, next: History) {
        self.old = std::mem::replace(&mut self.recent, next);
    }

    fn mature(&self) -> bool {
        !self.old.entries.is_empty()
            && !self.recent.entries.is_empty()
            && !self.old.overflow
            && !self.recent.overflow
    }
}

#[derive(Default)]
struct Predictions {
    general: Pair,
    levels: [Pair; 4],
}

impl Predictions {
    fn push(&mut self, quality: u8, next: History) {
        if let Some(level) = self.levels.get_mut(quality as usize) {
            level.push(next.clone());
        }
        self.general.push(next);
    }

    fn choose(&self, quality: u8) -> (&Pair, bool) {
        match self.levels.get(quality as usize).filter(|p| p.mature()) {
            Some(p) => (p, true),
            None => (&self.general, false),
        }
    }
}

fn plan(old: &History, recent: &History, cap: u64, limit: usize) -> Vec<Entry> {
    if old.overflow || recent.overflow {
        return vec![];
    }
    let mut both = Vec::new();
    for r in &recent.entries {
        let Some(p) = old
            .entries
            .iter()
            .find(|p| p.key == r.key && p.bytes == r.bytes)
        else {
            continue;
        };
        let n = p.n.min(r.n).min(MAX_EACH);
        if n >= MIN_REPEAT && (1..=cap).contains(&r.bytes) {
            both.push(Entry { n, ..*r });
        }
    }
    both.sort_unstable_by_key(|e| e.bytes);
    let (mut bytes, mut count) = (cap, limit);
    both.retain_mut(|e| {
        e.n = e.n.min(count).min((bytes / e.bytes) as usize);
        if e.n < MIN_REPEAT {
            return false;
        }
        bytes -= e.bytes * e.n as u64;
        count -= e.n;
        true
    });
    both
}

#[derive(Default)]
struct Data {
    observed: History,
    ready: Vec<(Key, ID3D12Resource)>,
    open: bool,
    closed: bool,
    timed_out: bool,
    requests: usize,
    hits: usize,
    misses: usize,
    successes: usize,
    hit_bytes: u64,
    ready_at_token: usize,
    consume_at_us: u64,
    shapes: usize,
    unstable: usize,
    overflow: bool,
}

struct Batch {
    quality: u8,
    matched: bool,
    cap: u64,
    limit: usize,
    epoch: u64,
    start: Instant,
    tick: u64,
    plan: Vec<Entry>,
    data: Mutex<Data>,
    finish: Condvar,
}

impl Batch {
    fn data(&self) -> std::sync::MutexGuard<'_, Data> {
        self.data.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn end(&self) -> History {
        let mut d = self.data();
        d.closed = true;
        d.shapes = d.observed.entries.len();
        d.unstable = d.observed.entries.iter().filter(|e| e.bytes == 0).count();
        d.overflow = d.observed.overflow;
        self.finish.notify_one();
        if d.timed_out || !d.open || d.requests != d.successes {
            return History::default();
        }
        std::mem::take(&mut d.observed)
    }
}

struct State {
    history: Predictions,
    active: Option<Arc<Batch>>,
    worker: Option<std::thread::JoinHandle<()>>,
}

static STATE: Mutex<Option<State>> = Mutex::new(None);
static TAKING: AtomicBool = AtomicBool::new(false);
static ENABLED: AtomicBool = AtomicBool::new(false);
static STOP: AtomicBool = AtomicBool::new(false);

fn headroom(cap: u64) -> bool {
    crate::cardmem::figures()
        .is_some_and(|f| f.used.saturating_add(cap + f.reserve()) <= f.target())
}

/// Called only by the explicit reset span measurement.
pub(crate) fn sizes(epoch: u64) {
    let quality = match std::env::var("LARP_RESET_PREWARM").as_deref() {
        Ok("1") => UNKNOWN,
        Ok("2") => QUALITY.load(Acquire),
        _ => return,
    };
    ENABLED.store(true, Release);
    let memory = headroom(CAP);
    let extra = quality != UNKNOWN && headroom(PROFILE_CAP);
    let mut guard = STATE.lock().unwrap_or_else(|e| e.into_inner());
    let state = guard.get_or_insert_with(|| State {
        history: Predictions::default(),
        active: None,
        worker: None,
    });
    if STOP.load(Acquire) {
        return;
    }
    if let Some(stale) = state.active.take() {
        TAKING.store(false, Release);
        stale.end();
        state.history = Predictions::default();
    }
    if state.worker.as_ref().is_some_and(|w| !w.is_finished()) {
        return;
    }
    // A completed worker has already released all unused COM references.
    drop(state.worker.take());
    let (history, matched) = state.history.choose(quality);
    let (cap, limit) = if matched && extra {
        (PROFILE_CAP, PROFILE_COUNT)
    } else {
        (CAP, MAX_COUNT)
    };
    let plan = if memory {
        plan(&history.old, &history.recent, cap, limit)
    } else {
        Vec::new()
    };
    let batch = Arc::new(Batch {
        quality,
        matched,
        cap,
        limit,
        epoch,
        start: Instant::now(),
        tick: crate::frame::current(),
        plan,
        data: Mutex::new(Data::default()),
        finish: Condvar::new(),
    });
    let work = batch.clone();
    match std::thread::Builder::new()
        .name("larp-reset-warm".into())
        .spawn(move || worker(work))
    {
        Ok(handle) => {
            state.worker = Some(handle);
            state.active = Some(batch);
        }
        Err(error) => tracing::warn!(%error,"C3HUNT reset warm: worker unavailable"),
    }
}

/// First post opens the single consumer token, second closes it.
pub(crate) fn token(following: bool) {
    if !ENABLED.load(Acquire) {
        return;
    }
    let mut guard = STATE.lock().unwrap_or_else(|e| e.into_inner());
    let Some(s) = guard.as_mut() else { return };
    if following {
        TAKING.store(false, Release);
        if let Some(batch) = s.active.take() {
            let history = batch.end();
            if batch.quality == UNKNOWN || batch.quality == QUALITY.load(Acquire) {
                s.history.push(batch.quality, history);
            } else {
                // A concurrent settings apply makes the source level ambiguous.
                s.history = Predictions::default();
            }
        }
    } else if let Some(batch) = &s.active {
        let mut d = batch.data();
        if !d.closed {
            d.open = true;
            d.ready_at_token = d.ready.len();
            d.consume_at_us = batch.start.elapsed().as_micros() as u64;
            TAKING.store(true, Release);
        }
    }
}

/// Only shutdown waits for a running worker, outside all pool/host locks.
pub(crate) fn shutdown() {
    STOP.store(true, Release);
    let worker = {
        let mut guard = STATE.lock().unwrap_or_else(|e| e.into_inner());
        let Some(s) = guard.as_mut() else { return };
        TAKING.store(false, Release);
        if let Some(batch) = s.active.take() {
            batch.end();
        }
        s.worker.take()
    };
    if let Some(w) = worker
        && w.join().is_err()
    {
        tracing::warn!("C3HUNT reset warm: shutdown worker failed");
    }
}

pub(crate) struct Request {
    batch: Arc<Batch>,
    key: Key,
}

/// Only after the alias-pool/streamed path has been ruled out. The gate
/// fixes all creation arguments outside Key: default heap properties, no
/// heap flags, COMMON layout, no protected session, empty cast list.
pub(crate) fn request(
    epoch: u64,
    device: &ID3D12Device10,
    desc: &D3D12_RESOURCE_DESC1,
    state: u32,
    clear: Option<[u32; 5]>,
) -> Option<Request> {
    if !TAKING.load(Acquire)
        || state != D3D12_BARRIER_LAYOUT_COMMON.0 as u32
        || desc.Dimension != D3D12_RESOURCE_DIMENSION_TEXTURE2D
        || desc.MipLevels != 1
        || desc.Flags != D3D12_RESOURCE_FLAG_ALLOW_DEPTH_STENCIL
        || desc.SampleDesc.Count != 1
        || desc.SampleDesc.Quality != 0
        || desc.Layout != D3D12_TEXTURE_LAYOUT_UNKNOWN
        || desc.Alignment != 0
    {
        return None;
    }
    let key = Key {
        device: device.as_raw() as usize,
        desc: *desc,
        clear: clear?,
    };
    let batch = STATE
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .as_ref()?
        .active
        .clone()?;
    (batch.epoch == epoch).then_some(Request { batch, key })
}

impl Request {
    pub(crate) fn take(&self) -> Option<ID3D12Resource> {
        let mut d = self.batch.data();
        if !d.open || d.closed {
            return None;
        }
        d.requests += 1;
        if let Some(i) = d.ready.iter().rposition(|(key, _)| *key == self.key) {
            d.hits += 1;
            d.hit_bytes += self
                .batch
                .plan
                .iter()
                .find(|e| e.key == self.key)
                .map_or(0, |e| e.bytes);
            return Some(d.ready.swap_remove(i).1);
        }
        d.misses += 1;
        None
    }

    pub(crate) fn observed(&self, bytes: u64) {
        let mut d = self.batch.data();
        if d.open && !d.closed {
            d.successes += 1;
            d.observed.add(self.key, bytes);
        }
    }
}

fn make(key: Key) -> Option<ID3D12Resource> {
    let host = crate::host::host()?;
    let device = host.device10()?;
    if device.as_raw() as usize != key.device {
        return None;
    }
    let heap = D3D12_HEAP_PROPERTIES {
        Type: D3D12_HEAP_TYPE_DEFAULT,
        ..Default::default()
    };
    let mut resource: Option<ID3D12Resource> = None;
    // SAFETY: the live device owns no title addresses. The description
    // and all five clear words are owned copies from successful calls.
    unsafe {
        device
            .CreateCommittedResource3(
                &heap,
                D3D12_HEAP_FLAG_NONE,
                &key.desc,
                D3D12_BARRIER_LAYOUT_COMMON,
                Some(std::ptr::from_ref(&key.clear).cast()),
                None::<&ID3D12ProtectedResourceSession>,
                None,
                &mut resource,
            )
            .ok()?;
    }
    resource
}

fn worker(batch: Arc<Batch>) {
    crate::host::keep_normal_priority();
    let planned = batch.plan.iter().map(|e| e.n).sum::<usize>();
    let planned_bytes = batch.plan.iter().map(|e| e.bytes * e.n as u64).sum::<u64>();
    let (mut made, mut failed, mut late, mut bytes, mut driver_ns) =
        (0usize, 0usize, 0usize, 0u64, 0u64);
    let mut late_bytes = 0;
    'work: for entry in &batch.plan {
        if !headroom(batch.cap) {
            break;
        }
        for _ in 0..entry.n {
            {
                let d = batch.data();
                if d.open || d.closed {
                    break 'work;
                }
            }
            let at = Instant::now();
            let made_now = make(entry.key);
            driver_ns += at.elapsed().as_nanos() as u64;
            let Some(resource) = made_now else {
                failed += 1;
                break 'work;
            };
            made += 1;
            bytes += entry.bytes;
            let mut d = batch.data();
            if d.open || d.closed {
                late += 1;
                late_bytes += entry.bytes;
                drop(d);
                drop(resource);
                break 'work;
            }
            d.ready.push((entry.key, resource));
        }
    }
    let finish_at = batch.start.elapsed().as_micros() as u64;
    let (mut d, _) = batch
        .finish
        .wait_timeout_while(batch.data(), Duration::from_secs(5), |d| !d.closed)
        .unwrap_or_else(|e| e.into_inner());
    if !d.closed {
        d.timed_out = true;
        d.closed = true;
    }
    let unused = std::mem::take(&mut d.ready);
    let remaining = unused.len();
    let unused_bytes = unused
        .iter()
        .map(|(key, _)| {
            batch
                .plan
                .iter()
                .find(|e| e.key == *key)
                .map_or(0, |e| e.bytes)
        })
        .sum::<u64>();
    let (shapes, unstable, overflow) = (d.shapes, d.unstable, d.overflow);
    let (hits, requests, misses, successes, hit_bytes, ready, consume_at, timeout) = (
        d.hits,
        d.requests,
        d.misses,
        d.successes,
        d.hit_bytes,
        d.ready_at_token,
        d.consume_at_us,
        d.timed_out,
    );
    drop(d);
    let at = Instant::now();
    drop(unused);
    let release_us = at.elapsed().as_micros() as u64;
    if planned > batch.limit
        || planned_bytes > batch.cap
        || made + failed > planned
        || made != remaining + hits + late
        || requests != hits + misses
        || successes != requests
        || bytes > planned_bytes
        || bytes != hit_bytes + unused_bytes + late_bytes
        || ready != hits + remaining
        || timeout
        || failed != 0
    {
        tracing::warn!(
            tick = batch.tick,
            planned,
            made,
            failed,
            requests,
            hits,
            misses,
            remaining,
            late,
            timeout,
            successes,
            "C3HUNT reset warm: observation incomplete"
        );
        return;
    }
    tracing::info!(
        tick = batch.tick,
        quality = batch.quality,
        matched = batch.matched,
        cap = batch.cap,
        shapes,
        unstable,
        overflow,
        planned,
        planned_bytes,
        made,
        bytes,
        ready,
        consume_at_us = consume_at,
        finish_at_us = finish_at,
        driver_us = driver_ns / 1000,
        requests,
        hits,
        misses,
        hit_bytes,
        unused = remaining,
        unused_bytes,
        late,
        late_bytes,
        release_us,
        "C3HUNT reset warm: check=ok"
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    fn plan(old: &History, recent: &History) -> Vec<Entry> {
        super::plan(old, recent, CAP, MAX_COUNT)
    }

    #[test]
    fn resetwarm_quality_history_uses_two_matching_levels_before_expanding() {
        let mut history = Predictions::default();
        let mut low = History::default();
        let mut high = History::default();
        let mut key = Key {
            device: 7,
            desc: Default::default(),
            clear: [3; 5],
        };
        for _ in 0..MAX_EACH {
            low.add(key, 1 << 20);
        }
        key.desc.Width = 100;
        for _ in 0..MAX_EACH {
            high.add(key, 1 << 20);
        }
        history.push(0, low.clone());
        history.push(2, high.clone());
        assert!(!history.choose(0).1);
        assert!(!history.choose(2).1);
        history.push(0, low);
        assert!(!history.choose(2).1);
        history.push(2, high);
        let (p, matched) = history.choose(2);
        assert!(matched);
        let jobs = super::plan(&p.old, &p.recent, PROFILE_CAP, PROFILE_COUNT);
        assert_eq!((jobs.len(), jobs[0].key, jobs[0].n), (1, key, MAX_EACH));
        let (general, matched) = history.choose(UNKNOWN);
        assert!(!matched);
        assert!(plan(&general.old, &general.recent).is_empty());
        history.push(2, History::default());
        assert!(!history.choose(2).1);
    }
    #[test]
    fn resetwarm_bounds_even_small_shapes_and_fails_closed() {
        let mut h = History::default();
        for width in 0..MAX_KEYS {
            let mut desc = D3D12_RESOURCE_DESC1::default();
            desc.Width = width as u64;
            let key = Key {
                device: 1,
                desc,
                clear: [0; 5],
            };
            for _ in 0..MAX_EACH + 5 {
                h.add(key, 65536);
            }
        }
        let p = plan(&h, &h);
        assert_eq!(p.iter().map(|e| e.n).sum::<usize>(), MAX_COUNT);
        assert!(p.iter().all(|e| e.n <= MAX_EACH));
        h.overflow = true;
        assert!(plan(&h, &h).is_empty());
    }
    #[test]
    fn resetwarm_requires_two_stable_successful_histories() {
        let key = Key {
            device: 7,
            desc: Default::default(),
            clear: [3; 5],
        };
        let mut old = History::default();
        let mut recent = History::default();
        for _ in 0..100 {
            old.add(key, 1 << 20);
        }
        assert!(plan(&old, &recent).is_empty());
        for _ in 0..100 {
            recent.add(key, 1 << 20);
        }
        assert_eq!(plan(&old, &recent)[0].n, 64);
        recent.entries[0].key.device = 8;
        assert!(plan(&old, &recent).is_empty());
        recent.entries[0].key.device = 7;
        recent.entries[0].key.desc.MipLevels = 2;
        assert!(plan(&old, &recent).is_empty());
        recent.entries[0].key.desc.MipLevels = 0;
        recent.add(
            Key {
                clear: [4; 5],
                ..key
            },
            1 << 20,
        );
        assert!(plan(&old, &recent).is_empty());
    }
}
