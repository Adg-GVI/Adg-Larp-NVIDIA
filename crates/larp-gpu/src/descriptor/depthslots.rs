//! C3HUNT: the single view slots of R16 depth arrays. In c3hunt52 each reset
//! left 9 released arrays and their twins (40.5 MiB) held only by 54 slots
//! below the persistent tables. The slots themselves belong to the title.
//! Remember direct writes, never infer ownership from a blank record.

use super::{SHADER_HEAPS, VIEWS, VIEW_TAG, View};
use crate::slotfree::Wait;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Mutex;

pub(super) fn tracks(view: &View) -> bool {
    match view {
        View::Shader(r, _) | View::Unordered(r, 0, _) => crate::resource::depth_array_with_twin(*r as crate::object::This),
        _ => false,
    }
}

/// Under VIEWS. The entry cannot be reused until ended has taken its handles.
pub(super) struct Writes {
    direct: BTreeMap<u32, BTreeSet<u64>>,
    ended: Vec<Ended>,
}

impl Writes {
    pub(super) const fn new() -> Self {
        Self { direct: BTreeMap::new(), ended: Vec::new() }
    }

    pub(super) fn wrote(&mut self, i: u32, handle: u64) {
        self.direct.entry(i).or_default().insert(handle);
    }

    pub(super) fn ended(&mut self, i: u32, generation: u32) {
        if let Some(handles) = self.direct.remove(&i) {
            self.ended.extend(handles.into_iter().map(|handle| Ended { handle, i, generation }));
        }
    }
}

#[derive(Clone, Copy)]
pub(super) struct Ended {
    pub(super) handle: u64,
    i: u32,
    generation: u32,
}

impl Ended {
    pub(super) fn matches(self, made: u64, words: [u32; 8]) -> bool {
        made == (u64::from(self.generation) << 32 | u64::from(self.i))
            && words == [VIEW_TAG, self.i, self.generation, 0, 0, 0, 0, 0]
    }
}

/// Poll the same submission boundary as a title slot return. No title free,
/// descriptor rewrite or hold of the original object. Do not take a slot
/// lock under VIEWS (a mirror takes those locks in the opposite order).
static PENDING: Mutex<Option<(Wait, Vec<Ended>)>> = Mutex::new(None);

pub(crate) fn second() {
    let Ok(mut pending) = PENDING.try_lock() else { return };
    if let Some((wait, slots)) = pending.as_mut() {
        if !wait.over(crate::frame::current(), crate::host::started(), crate::host::finished()) {
            return;
        }
        let Some((first_table, _)) = crate::tablefill::persistent_handles() else { return };
        let Some(cleared) = release(slots, first_table) else { return };
        tracing::info!(
            "C3HUNT ended depth arrays: depth_slots_ended={} depth_slots_cleared={cleared} depth_slots_skipped={} depth_slots_frames={}",
            slots.len(),
            slots.len() - cleared,
            crate::frame::current().saturating_sub(wait.frame),
        );
        *pending = None;
    }
    let Ok(mut views) = VIEWS.try_lock() else { return };
    if views.depth.ended.is_empty() {
        return;
    }
    let slots = std::mem::take(&mut views.depth.ended);
    drop(views);
    if crate::trial::on(crate::trial::Name::StaleSlots, true) {
        *pending = Some((Wait::from(crate::frame::current()), slots));
    }
}

fn release(slots: &[Ended], first_table: u64) -> Option<usize> {
    // Keep the registered heap alive across both the record read and the host write.
    let heaps = SHADER_HEAPS.try_read().ok()?;
    let &(_, _, at) = heaps.iter().find(|&&(start, end, _)| (start..end).contains(&first_table))?;
    // SAFETY: a registered heap, removed under the write lock at drop.
    let heap = unsafe { &*(at as *const super::Heap) };
    let Some(Some(host)) = heap.host.get().filter(|_| !heap.samplers()) else { return Some(0) };
    let mut cleared = 0;
    for &slot in slots {
        if slot.handle < first_table
            && let Some(index) = heap.index(slot.handle)
            && heap.handle(index) == Some(slot.handle)
            && host.let_go_depth(index, slot)
        {
            cleared += 1;
        }
    }
    Some(cleared)
}

#[test]
fn depthslots_only_direct_unchanged_writes_of_the_ended_generation() {
    let mut writes = Writes::new();
    writes.wrote(12, 0x200);
    writes.wrote(12, 0x200);
    writes.wrote(13, 0x220);
    writes.ended(12, 7);
    assert_eq!(writes.ended.len(), 1);
    let old = writes.ended[0];
    assert_eq!(old.handle, 0x200);
    let key = 7u64 << 32 | 12;
    let record = [VIEW_TAG, 12, 7, 0, 0, 0, 0, 0];
    assert!(old.matches(key, record));
    assert!(!old.matches(0, record));
    assert!(!old.matches(key + 1, record));
    assert!(!old.matches(key + (1 << 32), record));
    for i in 0..8 {
        let mut changed = record;
        changed[i] ^= 1;
        assert!(!old.matches(key, changed));
    }
    writes.wrote(12, 0x240);
    writes.ended(12, 8);
    assert_eq!(writes.ended.len(), 2);
    assert_eq!(writes.ended[1].handle, 0x240);
    assert!(!writes.ended[1].matches(key, record));
}

#[test]
fn depthslots_card_keeps_a_copy_a_rewrite_and_a_returned_slot() {
    use crate::object::This;
    use std::ptr::null;
    let iid = &crate::resource::PAGEABLE_IIDS[0];
    let texture = || {
        #[repr(align(8))]
        struct Desc([u32; 14]);
        let desc = Desc([3, 0, 0, 0, 128, 0, 128, 0x1_0003, 53, 1, 0, 0, 6, 0]);
        let props = [1u32, 0, 0, 1, 1];
        let mut object: This = null();
        crate::resource::create_committed(null(), props.as_ptr().cast(), 0, desc.0.as_ptr().cast(), 0, null(), iid, &mut object);
        assert!(!object.is_null());
        // A newly created title texture has no host side until its first use.
        // Without that use, device writes only queue slots for make_waiting.
        // Exercise real resident slots, including the UAV of the colour twin.
        assert!(matches!(crate::resource::host_side(object), Some((_, Some(_)))));
        object
    };
    let drop_texture = |object: This| {
        // SAFETY: the live title object's third method is Release.
        let left = unsafe {
            let method = (*object).table().add(2).read();
            std::mem::transmute::<*const (), extern "system" fn(This) -> u32>(method)(object)
        };
        assert_eq!(left, 0);
    };
    let desc = [0u32, 4096, 1, 0, 0, 0, 0, 0];
    let mut object: This = null();
    super::create_heap(null(), desc.as_ptr().cast(), iid, &mut object);
    assert!(!object.is_null());
    let heap = super::heap(object);
    let host = heap.host().expect("a host view heap on the card");
    let handle = |slot| heap.handle(slot).unwrap();
    let kept = || [0, 1, 2, 3, 4].map(|slot| host.keeps(slot));
    let srv = |slot, r| super::create_srv(null(), r, &[56, 5, 5768, 0, 0, 1, 0, 3, 0, 0], handle(slot));
    let old = texture();
    for slot in [0, 1, 2] {
        srv(slot, old);
    }
    super::copy_simple(null(), 1, handle(3), handle(0), super::VIEWS_KIND);
    super::create_uav(null(), old, null(), &[56, 5, 0, 0, 3, 0, 0, 0, 0, 0], handle(4));
    assert_eq!(kept(), [true; 5]);
    drop_texture(old);
    let slots: Vec<_> = VIEWS.lock().unwrap().depth.ended.iter().copied()
        .filter(|s| (handle(0)..handle(5)).contains(&s.handle)).collect();
    assert_eq!(slots.len(), 4, "a copy of the exact words was never a direct write");
    let next = texture();
    srv(1, next);
    {
        let _writing = super::writing(handle(2));
        // SAFETY: our own live slot. As slotfree::defer, clear only the tag.
        unsafe { (handle(2) as *mut u32).write_unaligned(0) };
    }
    let mut wait = Wait::from(30);
    assert!(!wait.over(32, 2, 2));
    assert!(!wait.over(33, 3, 2));
    assert_eq!(kept(), [true; 5]);
    assert!(wait.over(34, 4, 3));
    assert_eq!(release(&slots, handle(5)), Some(2));
    assert_eq!(kept(), [false, true, true, true, false]);
    assert_eq!(release(&slots, handle(5)), Some(0));
    assert!(matches!(super::view(handle(1)), Some(View::Shader(r, _)) if r == next as usize));
    drop_texture(next);
    super::release(object);
}
