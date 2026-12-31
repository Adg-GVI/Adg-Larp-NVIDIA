//! C3HUNT. The second long frame after a render reset is in submit.begin.
//! Split that zone on the submitting thread. No clock reads outside the
//! reset window. Resource retirement here means releasing a COM reference,
//! not necessarily destroying the underlying resource or heap.

use std::cell::{Cell, RefCell};
use std::collections::HashSet;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::time::Instant;
use windows::Win32::Graphics::Direct3D12::ID3D12Resource;
use windows::core::Interface;

static FIRST: AtomicU64 = AtomicU64::new(0);

pub(crate) fn arm() {
    let enabled = [
        "LARP_RESET_TIMES",
        "LARP_RESET_JOIN",
        "LARP_RESET_BEGIN",
        "LARP_RESET_DROP",
    ]
    .iter()
    .any(|name| std::env::var(name).is_ok_and(|v| v == "1"));
    if enabled {
        FIRST.store(crate::frame::current().saturating_add(1), Relaxed);
    }
}

#[derive(Default)]
struct Counts {
    // Partition of Begin: descriptors, returning slots, queue setup,
    // texture object uploads and preparing the submission.
    part: [u64; 4],
    stated: usize,
    built: usize,
    made: usize,
    handles: usize,
    mirrors: usize,
    queued: usize,
    left: usize,
    ready: usize,
    pushed: usize,
    // Partition of the ready loop: registry, descriptor and push.
    ready_ns: [u64; 3],
    peak_ns: u64,
    peak_slot: u64,
    retired: usize,
    dropped: usize,
    deferred: usize,
    staged: usize,
    queried: usize,
    reused: usize,
    moved: usize,
    inline: usize,
    refused: usize,
    handoff_ns: u64,
    drop_ns: u64,
    enqueue_ns: u64,
    query_ns: u64,
    resources: HashSet<usize>,
    unknown: usize,
    bytes: u64,
    peak_drop_ns: u64,
    peak_drop: [u64; 5],
    heaps_before: Option<[u64; 2]>,
    heaps_after: Option<[u64; 2]>,
    bad: bool,
}

impl Counts {
    fn valid(&self, total: u64, loop_ns: u64) -> bool {
        !self.bad
            && self.part.iter().sum::<u64>() == total
            && self.built <= self.stated
            && self.mirrors <= self.handles
            && self.queued == self.left + self.ready
            && self.pushed == self.ready
            && self.ready_ns.iter().sum::<u64>() == loop_ns
            && loop_ns <= self.part[1]
            && self.retired == self.dropped + self.deferred + self.staged
            && self.staged == self.moved + self.inline
            && self.staged == self.queried + self.reused
            && self.refused <= self.dropped + self.deferred
            && self.handoff_ns + loop_ns <= self.part[1]
            && self.resources.len() <= self.retired
            && self.drop_ns + self.enqueue_ns + self.query_ns <= loop_ns
            && self.unknown <= self.resources.len()
    }
}

struct Sample {
    frame: u64,
    present: u64,
    first: u64,
    queue: usize,
    lists: usize,
    start: Instant,
    last: Instant,
    loop_start: Option<Instant>,
    slot_start: Option<Instant>,
    slot_last: Option<Instant>,
    loop_ns: u64,
    c: Counts,
}

thread_local! {
    static BEGIN: RefCell<Option<Sample>> = const { RefCell::new(None) };
    static IN_SLOTS: Cell<bool> = const { Cell::new(false) };
}

fn ns(from: Instant, to: Instant) -> u64 {
    to.duration_since(from).as_nanos() as u64
}

pub(super) fn start(queue: usize, lists: usize) -> bool {
    let Some(first) = FIRST.load(Relaxed).checked_sub(1) else {
        return false;
    };
    let frame = crate::frame::current();
    if frame.wrapping_sub(first) >= 6 {
        return false;
    }
    BEGIN.with_borrow_mut(|b| {
        if let Some(active) = b {
            active.c.bad = true;
            return false;
        }
        let present = crate::queue::presented();
        let start = Instant::now();
        *b = Some(Sample {
            frame,
            present,
            first,
            queue,
            lists,
            start,
            last: start,
            loop_start: None,
            slot_start: None,
            slot_last: None,
            loop_ns: 0,
            c: Counts::default(),
        });
        true
    })
}

pub(super) fn mark(index: usize) {
    BEGIN.with_borrow_mut(|b| {
        if let Some(s) = b {
            let now = Instant::now();
            s.c.part[index] += ns(s.last, now);
            s.last = now;
        }
    });
}

pub(crate) fn active() -> bool {
    BEGIN.with_borrow(Option::is_some)
}

pub(crate) fn waiting(stated: usize, built: usize, made: usize, handles: usize, mirrors: usize) {
    BEGIN.with_borrow_mut(|b| {
        if let Some(s) = b {
            s.c.stated = stated;
            s.c.built = built;
            s.c.made = made;
            s.c.handles = handles;
            s.c.mirrors = mirrors;
        }
    });
}

pub(crate) fn slots(queued: usize, left: usize, ready: usize) -> bool {
    BEGIN.with_borrow_mut(|b| {
        let Some(s) = b else { return false };
        if s.loop_start.is_some() {
            s.c.bad = true;
            return false;
        }
        s.c.queued = queued;
        s.c.left = left;
        s.c.ready = ready;
        if ready == 0 {
            return false;
        }
        if ready > 32 {
            s.c.heaps_before = crate::texheap::bytes();
        }
        let now = Instant::now();
        s.loop_start = Some(now);
        s.slot_start = Some(now);
        s.slot_last = Some(now);
        IN_SLOTS.set(true);
        true
    })
}

pub(crate) fn slot_end(slot: u64, phase: usize) {
    BEGIN.with_borrow_mut(|b| {
        let Some(s) = b else { return };
        let now = Instant::now();
        if let Some(last) = s.slot_last.replace(now) {
            s.c.ready_ns[phase] += ns(last, now);
        }
        if phase == 2 {
            s.c.pushed += 1;
            if let Some(start) = s.slot_start.replace(now) {
                let elapsed = ns(start, now);
                if elapsed > s.c.peak_ns {
                    s.c.peak_ns = elapsed;
                    s.c.peak_slot = slot;
                }
            }
        }
    });
}

pub(crate) fn done_slots(moved: usize, handoff_ns: u64) {
    IN_SLOTS.set(false);
    BEGIN.with_borrow_mut(|b| {
        if let Some(s) = b {
            s.c.moved = moved;
            s.c.inline = s.c.staged.saturating_sub(moved);
            s.c.handoff_ns = handoff_ns;
            if let (Some(first), Some(last)) = (s.loop_start, s.slot_last) {
                s.loop_ns = ns(first, last);
            }
            if s.c.heaps_before.is_some() {
                s.c.heaps_after = crate::texheap::bytes();
            }
        }
    });
}

pub(super) struct Retirement {
    raw: usize,
    bytes: u64,
    dims: [u64; 3],
    query_ns: u64,
    start: Instant,
}

pub(super) fn retiring(object: &dyn std::any::Any) -> Option<Retirement> {
    if !IN_SLOTS.get() {
        return None;
    }
    let resource = object.downcast_ref::<ID3D12Resource>()?;
    let host = super::host()?;
    let at = Instant::now();
    // SAFETY: the caller still owns the live resource and the device is live.
    let (desc, bytes) = unsafe {
        let desc = resource.GetDesc();
        (
            desc,
            host.device
                .GetResourceAllocationInfo(0, &[desc])
                .SizeInBytes,
        )
    };
    let start = Instant::now();
    Some(Retirement {
        raw: resource.as_raw() as usize,
        bytes,
        dims: [desc.Width, u64::from(desc.Height), desc.Format.0 as u64],
        query_ns: ns(at, start),
        start,
    })
}

/// Observe the real batch decision. Refusals still pass through retiring().
pub(super) fn charged(raw: usize, charge: Option<(u64, bool)>, ns: u64) {
    BEGIN.with_borrow_mut(|b| {
        let Some(s) = b else { return };
        let c = &mut s.c;
        c.query_ns += ns;
        if let Some((bytes, queried)) = charge {
            if c.resources.insert(raw) {
                c.bytes += bytes;
            }
            c.retired += 1;
            c.staged += 1;
            c.queried += usize::from(queried);
            c.reused += usize::from(!queried);
        } else {
            c.refused += 1;
        }
    });
}

pub(super) fn retired(r: Retirement, immediate: bool) {
    let elapsed = ns(r.start, Instant::now());
    BEGIN.with_borrow_mut(|b| {
        let Some(s) = b else { return };
        let c = &mut s.c;
        c.retired += 1;
        c.query_ns += r.query_ns;
        if c.resources.insert(r.raw) {
            if r.bytes == u64::MAX {
                c.unknown += 1;
            } else {
                c.bytes += r.bytes;
            }
        }
        if immediate {
            c.dropped += 1;
            c.drop_ns += elapsed;
            if elapsed > c.peak_drop_ns {
                c.peak_drop_ns = elapsed;
                c.peak_drop = [r.raw as u64, r.bytes, r.dims[0], r.dims[1], r.dims[2]];
            }
        } else {
            c.deferred += 1;
            c.enqueue_ns += elapsed;
        }
    });
}

pub(super) fn finish(submission: u64) {
    mark(3);
    let Some(s) = BEGIN.take() else { return };
    let total = ns(s.start, s.last);
    let c = s.c;
    if !c.valid(total, s.loop_ns) {
        tracing::warn!(
            submission,
            frame = s.frame,
            ready = c.ready,
            pushed = c.pushed,
            retired = c.retired,
            "C3HUNT reset begin: accounting failed"
        );
        return;
    }
    if total < 1_000_000 && c.ready < 64 {
        return;
    }
    tracing::info!(
        frame = s.frame,
        presented = s.present,
        reset = s.first,
        submission,
        queue = s.queue,
        lists = s.lists,
        total_us = total / 1000,
        waiting_us = c.part[0] / 1000,
        slots_us = c.part[1] / 1000,
        order_us = c.part[2] / 1000,
        objects_us = c.part[3] / 1000,
        stated = c.stated,
        built = c.built,
        made = c.made,
        handles = c.handles,
        mirrors = c.mirrors,
        queued = c.queued,
        left = c.left,
        ready = c.ready,
        pushed = c.pushed,
        registry_us = c.ready_ns[0] / 1000,
        views_us = c.ready_ns[1] / 1000,
        push_us = c.ready_ns[2] / 1000,
        slots_rest_us = (c.part[1] - s.loop_ns) / 1000,
        peak_slot = c.peak_slot,
        peak_slot_us = c.peak_ns / 1000,
        "C3HUNT reset begin: submit.begin check=ok"
    );
    if c.ready != 0 {
        tracing::info!(
            frame = s.frame, submission, retired = c.retired, immediate = c.dropped, deferred = c.deferred,
            staged = c.staged, moved = c.moved, inline = c.inline, refused = c.refused, handoff_us = c.handoff_ns/1000,
            queried = c.queried, reused = c.reused,
            drop_us = c.drop_ns/1000, enqueue_us = c.enqueue_ns/1000, query_us = c.query_ns/1000,
            unique = c.resources.len(), resource_bytes = c.bytes, unknown = c.unknown,
            peak_drop_us = c.peak_drop_ns/1000, peak_raw_bytes_width_height_format = ?c.peak_drop,
            allocator_heap_taken_before = ?c.heaps_before, allocator_heap_taken_after = ?c.heaps_after,
            "C3HUNT reset begin: slot retirements check=ok"
        );
    }
}

#[test]
fn resetbegin_checks_each_partition_and_nested_retirements() {
    let mut c = Counts {
        part: [4, 25, 2, 1],
        queued: 3,
        ready: 2,
        left: 1,
        pushed: 2,
        ready_ns: [2, 17, 1],
        retired: 2,
        dropped: 1,
        deferred: 1,
        drop_ns: 12,
        query_ns: 4,
        enqueue_ns: 2,
        ..Counts::default()
    };
    assert!(c.valid(32, 20));
    c.staged = 2;
    c.retired += 2;
    assert!(!c.valid(32, 20));
    c.moved = 2;
    assert!(!c.valid(32, 20));
    c.queried = 1;
    c.reused = 1;
    assert!(c.valid(32, 20));
    c.handoff_ns = 6;
    assert!(!c.valid(32, 20));
    c.handoff_ns = 0;
    assert!(!c.valid(33, 20));
    assert!(!c.valid(32, 19));
    c.queued = 2;
    assert!(!c.valid(32, 20));
    c.queued = 3;
    c.drop_ns = 21;
    assert!(!c.valid(32, 20));
    c.drop_ns = 12;
    c.deferred = 0;
    assert!(!c.valid(32, 20));
}
