//! C3HUNT. One batch of already safe-to-drop descriptor references. Keep
//! driver destruction off the fence lander and the submission thread.
//! No worker takes a GPU registry, slot or queue lock.

use std::cell::Cell;
use std::collections::HashMap;
use std::sync::atomic::{
    AtomicBool, AtomicU64,
    Ordering::{Acquire, Relaxed, Release},
};
use std::sync::{
    Mutex,
    mpsc::{SyncSender, sync_channel},
};
use std::time::Instant;
use windows::Win32::Graphics::Direct3D12::ID3D12Resource;
use windows::core::Interface;

const MAX_REFS: usize = 8192;
const MAX_BYTES: u64 = 4 << 30;
static BUSY: AtomicBool = AtomicBool::new(false);
static STOP: AtomicBool = AtomicBool::new(false);
static FIRST: AtomicU64 = AtomicU64::new(0);
#[cfg(feature = "monitors")]
static SENT: AtomicU64 = AtomicU64::new(0);
#[cfg(feature = "monitors")]
static DONE: AtomicU64 = AtomicU64::new(0);
static WORKER: Mutex<Option<Worker>> = Mutex::new(None);

struct Worker {
    sender: SyncSender<Batch>,
    thread: std::thread::JoinHandle<()>,
}

struct Batch {
    #[cfg(feature = "monitors")]
    frame: u64,
    #[cfg(feature = "monitors")]
    present: u64,
    #[cfg(feature = "monitors")]
    since: Instant,
    resources: Vec<ID3D12Resource>,
    unique: HashMap<usize, u64>,
    bytes: u64,
}

fn fits(count: usize, total: u64, bytes: u64) -> bool {
    count < MAX_REFS && bytes != u64::MAX && bytes <= MAX_BYTES.saturating_sub(total)
}

thread_local! {
    // Empty outside the ready loop. Take it while querying the device so
    // even a reentrant callback uses ordinary retirement.
    static CURRENT: Cell<Option<Box<Batch>>> = const { Cell::new(None) };
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Mode {
    Off,
    Auto,
    On,
}

fn mode(value: Option<&std::ffi::OsStr>) -> Mode {
    match value {
        None => Mode::Auto,
        Some(v) if v == "1" => Mode::On,
        Some(_) => Mode::Off,
    }
}

fn setting() -> Mode {
    static MODE: std::sync::OnceLock<Mode> = std::sync::OnceLock::new();
    *MODE.get_or_init(|| mode(std::env::var_os("LARP_RESET_DROP").as_deref()))
}

pub(crate) fn arm() {
    if setting() != Mode::Off {
        FIRST.store(crate::frame::current().saturating_add(1), Relaxed);
    }
}

// A single descriptor can indirectly hold a whole heap. Deliberately
// leave room for a second copy of *all* live alias and streaming heaps
// (including layouts the title already gave back), on top of the full
// resource cap and the normal streamer reserve. Charge the greater of
// measured uses and respect the lower of both budgets, including any
// launch cap. A missed query must never be treated as free space.
fn room(
    mut f: crate::cardmem::Figures,
    current: [u64; 4],
    aliases: u64,
    streamed: [u64; 2],
) -> bool {
    let [budget, used, ..] = current;
    let [heaps, taken] = streamed;
    if taken > heaps || used == 0 || budget == 0 {
        return false;
    }
    f.budget = f.budget.min(budget);
    let need = u128::from(used.max(f.used))
        + u128::from(MAX_BYTES)
        + u128::from(aliases)
        + u128::from(heaps)
        + u128::from(f.reserve());
    need <= u128::from(f.target())
}

fn headroom() -> Option<bool> {
    let f = crate::cardmem::figures()?;
    let current = super::host()?.video_memory()?;
    let aliases = crate::hostmem::card_bytes(crate::hostmem::Pool::AliasPool);
    let streamed = crate::texheap::bytes()?;
    let allowed = room(f, current, aliases, streamed);
    #[cfg(feature = "monitors")]
    tracing::info!(
        allowed,
        budget = f.budget.min(current[0]),
        usage = f.used.max(current[1]),
        aliases,
        streamed = streamed[0],
        cap = MAX_BYTES,
        "C3HUNT reset drop: automatic budget gate"
    );
    Some(allowed)
}

fn eligible(first_plus_one: u64, frame: u64, ready: usize) -> bool {
    ready >= 256 && first_plus_one != 0 && frame.wrapping_sub(first_plus_one - 1) < 6
}

/// Only from the submission lock, before STARTED increments, with
/// ordinary slot age and fence requirements already met.
pub(crate) fn begin(frame: u64, ready: usize) -> bool {
    if !eligible(FIRST.load(Relaxed), frame, ready)
        || STOP.load(Acquire)
        || BUSY
            .compare_exchange(false, true, Acquire, Relaxed)
            .is_err()
    {
        return false;
    }
    if (setting() == Mode::Auto && headroom() != Some(true)) || STOP.load(Acquire) {
        BUSY.store(false, Release);
        return false;
    }
    CURRENT.set(Some(Box::new(Batch {
        #[cfg(feature = "monitors")]
        frame,
        #[cfg(feature = "monitors")]
        present: crate::queue::presented(),
        #[cfg(feature = "monitors")]
        since: Instant::now(),
        resources: Vec::with_capacity(ready.min(MAX_REFS)),
        unique: HashMap::new(),
        bytes: 0,
    })));
    true
}

/// The first accepted reference pins that COM identity until the entire
/// collection ends. Never cache an address after handing off the batch.
fn charge(
    unique: &mut HashMap<usize, u64>,
    total: &mut u64,
    count: usize,
    raw: usize,
    size: impl FnOnce() -> u64,
) -> Option<(u64, bool)> {
    if count >= MAX_REFS {
        return None;
    }
    if let Some(&known) = unique.get(&raw) {
        return Some((known, false));
    }
    let bytes = size();
    if bytes == 0 || !fits(count, *total, bytes) {
        return None;
    }
    unique.insert(raw, bytes);
    *total += bytes;
    Some((bytes, true))
}

/// Only the old reference removed by HostHeap::keep. A pending flight
/// takes the original retirement path, as does every failure to admit.
#[inline]
pub(crate) fn retire_slot(resource: ID3D12Resource) {
    // Avoid even instantiating the thread-local when the option is off.
    if !BUSY.load(Relaxed) {
        return super::retire(resource);
    }
    let Some(mut batch) = CURRENT.take() else {
        return super::retire(resource);
    };
    if super::started() > super::finished() {
        CURRENT.set(Some(batch));
        return super::retire(resource);
    }
    let raw = resource.as_raw() as usize;
    #[cfg(feature = "monitors")]
    let at = Instant::now();
    let count = batch.resources.len();
    let charged = charge(&mut batch.unique, &mut batch.bytes, count, raw, || {
        // SAFETY: this resource is still held by the reference just removed.
        super::host().map_or(u64::MAX, |host| unsafe {
            host.device
                .GetResourceAllocationInfo(0, &[resource.GetDesc()])
                .SizeInBytes
        })
    });
    #[cfg(feature = "monitors")]
    super::resetbegin::charged(raw, charged, at.elapsed().as_nanos() as u64);
    if charged.is_some() {
        batch.resources.push(resource);
        CURRENT.set(Some(batch));
    } else {
        CURRENT.set(Some(batch));
        super::retire(resource);
    }
}

pub(crate) fn finish() -> usize {
    CURRENT.take().map_or(0, |batch| (*batch).send())
}

impl Batch {
    // One consumer, no backlog. Never wait for the worker while submitting.
    fn send(self) -> usize {
        let n = self.resources.len();
        if n == 0 {
            BUSY.store(false, Release);
            return 0;
        }
        let mut active = WORKER.lock().unwrap_or_else(|e| e.into_inner());
        if !STOP.load(Acquire) {
            if active.is_none() {
                *active = start();
            }
            if let Some(worker) = active.as_ref() {
                #[cfg(feature = "monitors")]
                SENT.fetch_add(n as u64, Relaxed);
                match worker.sender.try_send(self) {
                    Ok(()) => return n,
                    Err(err) => {
                        #[cfg(feature = "monitors")]
                        SENT.fetch_sub(n as u64, Relaxed);
                        drop(active);
                        drop(err);
                        BUSY.store(false, Release);
                        tracing::warn!(n, "C3HUNT reset drop: send failed, dropped inline");
                        return 0;
                    }
                }
            }
        }
        drop(active);
        drop(self);
        BUSY.store(false, Release);
        0
    }

    fn drain(self) {
        #[cfg(feature = "monitors")]
        let first = Instant::now();
        #[cfg(feature = "monitors")]
        let n = self.resources.len();
        #[cfg(feature = "monitors")]
        let mut dropped = 0;
        for resource in self.resources {
            drop(resource);
            #[cfg(feature = "monitors")]
            {
                dropped += 1;
            }
        }
        #[cfg(not(feature = "monitors"))]
        BUSY.store(false, Release);
        #[cfg(feature = "monitors")]
        {
            let end = Instant::now();
            let done = DONE.fetch_add(dropped, Relaxed) + dropped;
            let sent = SENT.load(Relaxed);
            let queue = first.duration_since(self.since);
            let cost = end.duration_since(first);
            let age = end.duration_since(self.since);
            let after = crate::queue::presented();
            let check = age == queue + cost && done == sent && dropped == n as u64;
            BUSY.store(false, Release);
            if !check {
                tracing::warn!(
                    sent,
                    done,
                    dropped,
                    n,
                    "C3HUNT reset drop: accounting failed"
                );
                return;
            }
            tracing::info!(
                frame = self.frame,
                presented = self.present,
                through = after,
                peak_refs = n,
                unique = self.unique.len(),
                bytes = self.bytes,
                wake_us = queue.as_micros() as u64,
                worker_us = cost.as_micros() as u64,
                peak_age_us = age.as_micros() as u64,
                dropped,
                sent,
                done,
                pending = sent - done,
                "C3HUNT reset drop: drained check=ok"
            );
        }
    }
}

fn start() -> Option<Worker> {
    let (sender, receiver) = sync_channel::<Batch>(1);
    let thread = std::thread::Builder::new()
        .name("larp-reset-drop".into())
        .spawn(move || {
            super::keep_normal_priority();
            for batch in receiver {
                batch.drain();
            }
        });
    match thread {
        Ok(thread) => Some(Worker { sender, thread }),
        Err(error) => {
            tracing::warn!(%error, "C3HUNT reset drop: worker not started, dropping inline");
            None
        }
    }
}

/// Stop accepting batches before detaching the channel. The worker drains
/// accepted references and exits without another lock on the producer.
pub fn drain_reset_drops() {
    #[cfg(feature = "monitors")]
    crate::resetwarm::shutdown();
    STOP.store(true, Release);
    let until = Instant::now() + std::time::Duration::from_secs(2);
    // A producer can be finishing its bounded slot loop on another thread.
    // Once STOP is visible it will dispose of its local batch inline.
    while BUSY.load(Acquire) && Instant::now() < until {
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
    if BUSY.load(Acquire) {
        tracing::warn!("C3HUNT reset drop: shutdown found a batch still active");
    }
    let worker = WORKER.lock().unwrap_or_else(|e| e.into_inner()).take();
    let Some(Worker { sender, thread }) = worker else {
        return;
    };
    drop(sender);
    let joined = thread.join().is_ok();
    #[cfg(not(feature = "monitors"))]
    if !joined {
        tracing::warn!("C3HUNT reset drop: shutdown join failed");
    }
    #[cfg(feature = "monitors")]
    {
        let sent = SENT.load(Relaxed);
        let done = DONE.load(Relaxed);
        if !joined || sent != done {
            tracing::warn!(
                joined,
                sent,
                done,
                "C3HUNT reset drop: shutdown accounting failed"
            );
        } else {
            tracing::info!(sent, done, "C3HUNT reset drop: shutdown drained check=ok");
        }
    }
}

#[test]
fn resetdrop_automatic_mode_needs_room_for_retained_heaps() {
    use std::ffi::OsStr;
    assert_eq!(mode(None), Mode::Auto);
    assert_eq!(mode(Some(OsStr::new("0"))), Mode::Off);
    assert_eq!(mode(Some(OsStr::new("1"))), Mode::On);
    assert_eq!(mode(Some(OsStr::new("other"))), Mode::Off);
    const MB: u64 = 1 << 20;
    // c3hunt85: leave room for two old-size alias layouts and the whole streamer.
    let f = crate::cardmem::Figures {
        budget: 31419 * MB,
        system: 31419 * MB,
        used: 13752 * MB,
    };
    let current = [f.system, f.used, 0, 0];
    let aliases = 2 * 1496 * MB;
    let streamed = [3136 * MB, 3059 * MB];
    assert!(room(f, current, aliases, streamed));
    let edge = f.target() - f.reserve() - MAX_BYTES - aliases - streamed[0];
    assert!(room(f, [f.system, edge, 0, 0], aliases, streamed));
    assert!(!room(f, [f.system, edge + 1, 0, 0], aliases, streamed));
    assert!(!room(
        crate::cardmem::Figures {
            used: edge + 1,
            ..f
        },
        current,
        aliases,
        streamed
    ));
    assert!(!room(
        crate::cardmem::Figures {
            budget: 16 << 30,
            ..f
        },
        current,
        aliases,
        streamed
    ));
    assert!(!room(f, [16 << 30, f.used, 0, 0], aliases, streamed));
    assert!(!room(f, [0; 4], aliases, streamed));
    assert!(!room(f, current, u64::MAX, streamed));
    assert!(!room(f, current, aliases, [1, 2]));
}

#[test]
fn resetdrop_gates_and_pins_distinct_charges() {
    assert!(!eligible(0, 0, 256));
    assert!(!eligible(4, 2, 256));
    assert!(!eligible(4, 3, 255));
    assert!(eligible(4, 3, 256));
    assert!(eligible(4, 8, 256));
    assert!(!eligible(4, 9, 256));
    let mut keys = HashMap::new();
    let mut total = 0;
    let mut admit = |n, raw, size| charge(&mut keys, &mut total, n, raw, || size);
    assert_eq!(admit(0, 1, 0), None);
    assert_eq!(admit(0, 1, u64::MAX), None);
    assert_eq!(admit(0, 1, MAX_BYTES), Some((MAX_BYTES, true)));
    assert_eq!(admit(1, 2, 1), None);
    assert_eq!(
        charge(&mut keys, &mut total, 1, 1, || panic!()),
        Some((MAX_BYTES, false))
    );
    assert_eq!(
        charge(&mut keys, &mut total, MAX_REFS, 1, || panic!()),
        None
    );
    assert_eq!((keys.len(), total), (1, MAX_BYTES));
}

#[test]
fn resetdrop_bounds_each_batch_before_taking_ownership() {
    assert!(fits(MAX_REFS - 1, MAX_BYTES - 1, 1));
    assert!(!fits(MAX_REFS, 0, 0));
    assert!(!fits(0, MAX_BYTES, 1));
    assert!(!fits(0, 1, u64::MAX));
}
