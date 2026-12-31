//! C3HUNT: what the host lists hold, for `crate::poolheld` (dev builds alone, feature `monitors`). A
//! child module of `host` for its private parts.

use std::sync::{Arc, Mutex, Weak};

use windows::core::Interface;

use super::{Deferred, FINISHED, HostList, LEASE_LIST, Named, Ordering, RETIRED, SMALL_LISTS, Step, heapspans};
use crate::poolheld::{By, Finder};
use crate::resource::HostTexture;
use crate::shadow::Shadow;

type Of<T> = Weak<Mutex<T>>;

/// A host list's parts that hold copies ([`super::Part`]), found wherever the list is.
struct Seat {
    deferred: Of<Deferred>,
    named: Of<super::FastMap<usize, Named>>,
    entries: Of<Vec<(Arc<HostTexture>, [u32; 6], u32)>>,
    away: Of<Vec<(Arc<HostTexture>, u32)>>,
    fills: Of<Vec<(super::ID3D12Resource, u64, Arc<Shadow>, u64, u64)>>,
    declared: Of<Vec<(Arc<Shadow>, usize, usize)>>,
    closed: Of<Vec<(Arc<Shadow>, usize, usize, Arc<Shadow>)>>,
    leases: Of<[Option<crate::allocators::Lease>; 3]>,
}
// SAFETY: as `HostList`: D3D12 objects are free-threaded, and each part is read under its lock.
unsafe impl Send for Seat {}

static SEATS: Mutex<Vec<Seat>> = Mutex::new(Vec::new());

/// `list` was made.
pub(super) fn made(list: &HostList) {
    let mut seats = SEATS.lock().unwrap_or_else(|e| e.into_inner());
    if seats.len().is_power_of_two() {
        seats.retain(|s| s.named.strong_count() > 0);
    }
    seats.push(Seat {
        deferred: Arc::downgrade(&list.deferred),
        named: Arc::downgrade(&list.named),
        entries: Arc::downgrade(&list.entries),
        away: Arc::downgrade(&list.away),
        fills: Arc::downgrade(&list.card_fills),
        declared: Arc::downgrade(&list.card_declared),
        closed: Arc::downgrade(&list.card_closed),
        leases: Arc::downgrade(&list.leases),
    });
}

fn deferred(finder: &mut Finder, by: By, d: &Deferred, note: &dyn Fn(&str) -> String) {
    for step in &d.copies {
        if let Step::Refresh(copy, ..) | Step::GpuWrite(copy, ..) | Step::Exact(copy, ..) = step {
            finder.buffer(by, copy, || note("a step"));
        }
    }
    for object in &d.kept {
        finder.resource(by, object.as_raw(), || note("an object kept"));
    }
    for copy in d.copies_held.values() {
        finder.buffer(by, copy, || note("a copy held"));
    }
    for set in &d.heap_held {
        set.pool_holds(finder);
    }
    for copy in d.wrote.values() {
        finder.texture(by, copy, || note("written"));
    }
    for (copy, ..) in &d.readbacks {
        finder.buffer(by, copy, || note("read back"));
    }
}

pub(crate) fn pool_holds(finder: &mut Finder) {
    // (The parts are taken with the table locked, looked at without.)
    let mut seats = Vec::new();
    if let Some(all) = finder.lock("the host lists", &SEATS) {
        for (n, s) in all.iter().enumerate() {
            seats.push((
                n,
                s.deferred.upgrade(),
                (s.named.upgrade(), s.entries.upgrade(), s.away.upgrade()),
                (s.fills.upgrade(), s.declared.upgrade(), s.closed.upgrade()),
                s.leases.upgrade(),
            ));
        }
    }
    let lists = seats.len();
    for (n, d, (named, entries, away), (fills, declared, closed), leases) in seats {
        let idle = leases.as_ref().and_then(|l| finder.lock("a list's leases", l).map(|l| l[LEASE_LIST].is_none()));
        let (names, card) = if idle == Some(true) { (By::IdleList, By::IdleListCard) } else { (By::ListNames, By::ListCard) };
        let note = |what: &str| format!("{what} of list {n} of {lists}");
        if let Some(d) = d.as_ref().and_then(|d| finder.lock("a list's work", d)) {
            deferred(finder, names, &d, &note);
        }
        if let Some(named) = named.as_ref().and_then(|d| finder.lock("a list's textures", d)) {
            named.values().for_each(|t| finder.texture(names, &t._copy, || note("named")));
        }
        if let Some(entries) = entries.as_ref().and_then(|d| finder.lock("a list's layouts", d)) {
            entries.iter().for_each(|t| finder.texture(names, &t.0, || note("a layout")));
        }
        if let Some(away) = away.as_ref().and_then(|d| finder.lock("a list's own textures", d)) {
            away.iter().for_each(|t| finder.texture(names, &t.0, || note("away")));
        }
        if let Some(fills) = fills.as_ref().and_then(|d| finder.lock("a list's fills", d)) {
            fills.iter().for_each(|f| finder.buffer(card, &f.2, || note("a fill")));
        }
        if let Some(declared) = declared.as_ref().and_then(|d| finder.lock("a list's declared ranges", d)) {
            declared.iter().for_each(|f| finder.buffer(card, &f.0, || note("declared")));
        }
        if let Some(closed) = closed.as_ref().and_then(|d| finder.lock("a list's closed ranges", d)) {
            for (to, _, _, from) in closed.iter() {
                finder.buffer(card, to, || note("closed"));
                finder.buffer(card, from, || note("closed, read"));
            }
        }
    }
    let finished = FINISHED.load(Ordering::Acquire);
    if let Some(small) = finder.lock("the small lists", &SMALL_LISTS) {
        for (i, (number, _, _, copies)) in small.iter().enumerate() {
            let by = if *number <= finished { By::SmallListDone } else { By::SmallListWaiting };
            for copy in copies {
                finder.buffer(by, copy, || format!("list {i} of {}, submission {number} of {finished}", small.len()));
            }
        }
    }
    if let Some(retired) = finder.lock("the retired objects", &RETIRED) {
        for (number, _, object) in retired.iter() {
            let note = || format!("submission {number} of {finished}");
            if let Some(r) = object.0.downcast_ref::<super::ID3D12Resource>() {
                finder.resource(By::Retired, r.as_raw(), note);
            } else if let Some(made) = object.0.downcast_ref::<crate::resource::Made>() {
                finder.texture(By::Retired, &made.0, note);
            } else if let Some(copy) = object.0.downcast_ref::<Arc<HostTexture>>() {
                finder.texture(By::Retired, copy, note);
            } else if let Some(copy) = object.0.downcast_ref::<Arc<Shadow>>() {
                finder.buffer(By::Retired, copy, note);
            }
        }
    }
}

impl heapspans::HeldSet {
    /// What its layers hold, each layer once however many sets have it.
    pub(crate) fn pool_holds(&self, finder: &mut Finder) {
        for layer in &self.layers {
            if finder.first(Arc::as_ptr(layer)) {
                layer.pool_holds(finder);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::Graphics::Direct3D12::*;

    /// The number behind ` <key>=` in `line`.
    fn told(line: &str, key: &str) -> Option<u64> {
        let at = line.find(&format!(" {key}="))? + key.len() + 2;
        line[at..].split(' ').next()?.parse().ok()
    }

    /// On the card: three buffers placed in a heap of a pool given back. One is held by a list that was
    /// given back, one by the test alone, one is let go: the line names the list, says of the second that
    /// nothing found holds it, and counts the two that live; with those let go the heap itself goes.
    #[test]
    fn what_holds_a_heap_of_a_pool_given_back_is_named_and_adds_up() {
        const PLACEMENT: u64 = u64::MAX - 7;
        const RANGE: (usize, usize) = (0x7000_0000_0000, 0x7000_0003_0000);
        let host = crate::host::host().expect("a host device");
        let list = host.new_list().expect("a list");
        let mut heap: Option<ID3D12Heap> = None;
        let desc = D3D12_HEAP_DESC {
            SizeInBytes: 2 << 20,
            Properties: D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_DEFAULT, ..Default::default() },
            ..Default::default()
        };
        // SAFETY: plain creation.
        unsafe { host.device.CreateHeap(&desc, &mut heap) }.expect("a heap");
        let heap = heap.expect("a heap");
        crate::poolheld::heap(&heap, PLACEMENT, RANGE, desc.SizeInBytes);
        let copies: Vec<Arc<Shadow>> = (0..3u64)
            .map(|i| {
                let at = RANGE.0 + (i as usize) * 0x1_0000;
                let buffer = host.uav_buffer_from(&heap, i << 16, 1 << 16).expect("a placed buffer");
                assert!(crate::poolheap::hold(at, &buffer, &heap));
                let copy = Arc::new(Shadow::pieces(buffer, at as u64, 1 << 16));
                crate::poolheld::buffer(&copy);
                copy
            })
            .collect();
        drop(heap);
        let [listed, kept, gone]: [Arc<Shadow>; 3] = copies.try_into().ok().expect("three");
        drop(gone);
        list.card_declared.lock().unwrap().push((listed.clone(), RANGE.0, RANGE.0 + 16));
        drop(listed);
        let lines = || crate::poolheld::lines(&|_, placement| placement == PLACEMENT, 2 << 20);

        // The list is open: it names the copy.
        let said = lines();
        assert_eq!((told(&said[0], "held_list_card"), told(&said[0], "held_copies")), (Some(1), Some(2)), "{said:#?}");

        // Given back.
        list.close();
        list.release();
        let said = lines();
        assert_eq!(told(&said[0], "held_idle_list_card"), Some(1), "{said:#?}");
        assert_eq!(told(&said[0], "held_only_idle_list_card"), Some(1), "{said:#?}");
        for (key, n) in [("held_heap_mb", 2), ("held_copies", 2), ("held_sum", 2), ("held_nowhere", 1), ("held_unseen", 1)] {
            assert_eq!(told(&said[0], key), Some(n), "{key}: {said:#?}");
        }
        for (key, n) in [("held_old_heaps", 1), ("held_old_mb", 2), ("held_account_mb", 2), ("held_old_copies", 2)] {
            assert_eq!(told(&said[1], key), Some(n), "{key}: {said:#?}");
        }

        // The one the test holds goes, then the list's: the heap with it.
        drop(kept);
        let said = lines();
        assert_eq!((told(&said[0], "held_copies"), told(&said[0], "held_unseen")), (Some(1), Some(0)), "{said:#?}");
        list.card_declared.lock().unwrap().clear();
        assert_eq!(told(&lines()[0], "held_old_heaps"), Some(0));
    }
}
