//! CGBJ C3DROPIT: a title buffer's copy made before its first use (cut
//! `ahead`): what `crate::bufahead`'s worker makes, and how [`lookup`] takes
//! it up.
//!
//! The table of title buffers knows nothing of a copy made ahead: it lies
//! with `crate::bufahead` until a buffer's first use, whose [`lookup`] would
//! make a copy now, takes it from there and stores it as one it had made
//! itself, its first upload with it. So the worker writes neither the table
//! nor the uploads, and what it lets go was never in the table: no list,
//! view or submission can have named it, and no card can have written it.

use super::*;

/// The copy a title buffer has none of yet: the table's entry as it was read,
/// and what [`lookup`] would make for it.
pub(crate) struct Wanted {
    key: (u64, usize),
    seen: Seen,
    plan: Plan,
}

impl Seen {
    /// The name of the making of its copy (`crate::onemaker`); `start`: the
    /// title buffer's.
    pub(super) fn making(&self, start: u64) -> crate::onemaker::Key {
        (start, self.end, self.object.as_ref().map_or(0, |o| Arc::as_ptr(o) as usize), self.in_class)
    }
}

impl Wanted {
    pub(crate) fn key(&self) -> (u64, usize) {
        self.key
    }

    /// The bytes its copy takes.
    pub(crate) fn size(&self) -> u64 {
        (self.seen.end - self.key.0).next_multiple_of(1 << 16)
    }

    /// Makes it, as [`lookup`] would, with no lock held. `None` where another
    /// thread is making it, or the host could not.
    pub(crate) fn make(&self) -> Option<Arc<Shadow>> {
        let (start, len) = (self.key.0, self.seen.end - self.key.0);
        let crate::onemaker::Turn::Make(_maker) = crate::onemaker::turn(self.seen.making(start), true) else {
            return None;
        };
        let copy = match &self.plan {
            Plan::Uploaded(object) => Shadow::uploaded_copy(object.clone())?,
            Plan::Owned => Shadow::owned_copy(start, len, false)?,
            Plan::Fed(..) => return None,
            Plan::Mirrored => mirrored(start, len)?,
        };
        Some(Arc::new(copy))
    }

    /// Whether `other`, of the same title buffer, wants the same copy.
    pub(crate) fn same(&self, other: &Wanted) -> bool {
        self.seen.taken == other.seen.taken && self.seen.making(self.key.0) == other.seen.making(self.key.0)
    }

    /// Whether its title buffer is there as it was, with no copy still.
    pub(crate) fn still(&self) -> bool {
        buffers().get(&self.key).is_some_and(|e| e.shadow.is_none() && self.seen.holds(e))
    }

    /// Whether `copy`, made for this, is what an ask that read `seen` would
    /// make by `plan`.
    fn is(&self, copy: &Shadow, seen: &Seen, plan: &Plan) -> bool {
        let start = self.key.0;
        self.seen.taken == seen.taken
            && self.seen.making(start) == seen.making(start)
            && copy.len == seen.end - start
            && match plan {
                Plan::Uploaded(_) => copy.uploaded.is_some(),
                Plan::Owned => {
                    let (at, len) = (start as usize, copy.len as usize);
                    copy.owned
                        && copy.uploaded.is_none()
                        && copy.taken == crate::regions::in_taken(at, len)
                        && copy.readback.is_none()
                        && crate::copyback::readbacks::of(at, len).is_none()
                }
                Plan::Fed(..) => false,
                Plan::Mirrored => !copy.owned,
            }
    }
}

/// What an ask for `[address, address + len)` would make, where one made
/// ahead of it is the same: nothing where there is a copy, nor for what no
/// registered buffer holds (a window: an ask of one is noted as its use), the
/// fed heap, a piece's address, a buffer of the alias pool (`crate::poolheap`
/// may place its copy) or a readback object (made for its copy-back).
pub(crate) fn wanted(address: u64, len: u64) -> Option<Wanted> {
    let end = address.checked_add(len.max(1))?;
    if crate::pieces::holds(address, len) {
        return None;
    }
    let (key, seen) = {
        let map = buffers();
        let key = holding(&map, address, end)?;
        let entry = &map[&key];
        if entry.shadow.is_some() {
            return None;
        }
        (key, Seen::of(entry))
    };
    let (start, size) = (key.0 as usize, (seen.end - key.0) as usize);
    let plan = match &seen.object {
        Some(object) if seen.in_class => Plan::Uploaded(object.clone()),
        _ if crate::regions::owned(start, size) => {
            if crate::regions::pool_range_of(start).is_some() || crate::copyback::readbacks::of(start, size).is_some() {
                return None;
            }
            Plan::Owned
        }
        _ if crate::regions::in_graphics_heap(start, start + size) && crate::heapfeed::feeding(key.0, size as u64) => return None,
        _ => Plan::Mirrored,
    };
    Some(Wanted { key, seen, plan })
}

/// The copy made ahead for title buffer `key`, which read `seen` and would be
/// made by `plan`, with cut `ahead`: the caller's, as if it had made it.
pub(super) fn ready(key: (u64, usize), seen: &Seen, plan: &Plan) -> Option<Arc<Shadow>> {
    if !crate::bufahead::on() {
        return None;
    }
    crate::bufahead::hand_out(key, |wanted, copy| wanted.is(copy, seen, plan))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ported::testcard::{Card, buffer_desc};
    use windows::Win32::Graphics::Direct3D12::*;

    const LEN: u64 = 64 << 10;
    /// One test at a time: the copies made ahead are one table for all.
    static ALONE: Mutex<()> = Mutex::new(());

    /// A buffer in the card's memory, zeroed as [`Shadow::owned_copy`]'s.
    fn card_buffer(card: &Card) -> ID3D12Resource {
        let heap = D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_DEFAULT, ..Default::default() };
        let mut made: Option<ID3D12Resource> = None;
        // SAFETY: plain creation.
        unsafe {
            card.device.CreateCommittedResource(
                &heap,
                D3D12_HEAP_FLAG_NONE,
                &buffer_desc(LEN, D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS),
                D3D12_RESOURCE_STATE_COMMON,
                None,
                &mut made,
            )
        }
        .expect("a buffer");
        made.expect("a buffer")
    }

    /// A taken buffer's copy over `buffer`, as [`Shadow::owned_copy`] shapes
    /// it (that one asks the layer's host, which a test does not start).
    fn taken_copy(buffer: ID3D12Resource, start: u64, slab: Option<crate::copyslab::Slab>) -> Arc<Shadow> {
        // SAFETY: a live buffer.
        let gpu = unsafe { buffer.GetGPUVirtualAddress() };
        let mut shadow = Shadow::new(buffer, std::ptr::null_mut(), gpu, start, LEN);
        *shadow.watched.get_mut() = NOT_WATCHED;
        (shadow.owned, shadow.taken, shadow.slab) = (true, true, slab);
        for (live, n) in [(&OWNED_LIVE[0], 1), (&OWNED_LIVE[1], LEN), (&TAKEN_LIVE[0], 1), (&TAKEN_LIVE[1], LEN)] {
            live.fetch_add(n, Ordering::Relaxed);
        }
        Arc::new(shadow)
    }

    /// The order that lost the card's bytes: a copy of memory the GPU owns,
    /// the only holder of what the card writes there, is made ahead, handed
    /// out, written by the card and let go by everything but the table; then
    /// the looks come, long after. It stays, with the bytes. One made ahead
    /// that nothing asked for goes at the same look, never having been in the
    /// table.
    #[test]
    fn a_copy_made_ahead_and_used_is_never_let_go() {
        let _alone = ALONE.lock().unwrap_or_else(|e| e.into_inner());
        let mut card = Card::new();
        crate::bufahead::test_on(true);
        let (used, idle) = (0x7a31_0000_0000u64, 0x7a32_0000_0000u64);
        let before = crate::bufahead::counts();
        for start in [used, idle] {
            assert!(crate::regions::take(start as usize, LEN as usize));
            insert(1, start, LEN, Registered::Taken(false));
            // Made ahead, as the worker does.
            let wanted = wanted(start + 256, 1024).expect("no copy yet");
            assert!(matches!(wanted.plan, Plan::Owned) && wanted.size() == LEN && wanted.still());
            crate::bufahead::put(wanted, taken_copy(card_buffer(&card), start, None), 10);
        }
        let at = |start: u64| buffers()[&(start, 1)].shadow.clone();
        assert!(at(used).is_none(), "the table has it at its first use");
        // Handed out.
        let copy = find(used + 256, 1024).expect("the copy made ahead");
        assert!(at(used).is_some_and(|s| Arc::ptr_eq(&s, &copy)));
        assert!(wanted(used, 16).is_none(), "it has its copy");
        // Written by the card.
        let (from, data, _) = card.shared(LEN);
        // SAFETY: the mapping of `from`; copies between live buffers.
        unsafe {
            std::slice::from_raw_parts_mut(data, LEN as usize).fill(0xa7);
            card.list.CopyBufferRegion(&copy.buffer, 0, &from, 0, LEN);
        }
        card.run();
        // Nothing but the table names it any more.
        let was = Arc::as_ptr(&copy);
        drop(copy);
        // Looks, right after and long after.
        for frame in [11, 14, 400, 10_000] {
            crate::bufahead::look(frame, true);
        }
        crate::bufahead::look(10_001, false);
        let copy = find(used + 256, 1024).expect("its copy");
        assert!(std::ptr::eq(Arc::as_ptr(&copy), was), "the same copy");
        let (back, bytes, _) = card.shared(LEN);
        // SAFETY: as above.
        let bytes = unsafe {
            card.list.CopyBufferRegion(&back, 0, &copy.buffer, 0, LEN);
            card.run();
            std::slice::from_raw_parts(bytes, LEN as usize)
        };
        assert!(bytes.iter().all(|&b| b == 0xa7), "with what the card wrote");
        // The other one went, and is wanted again.
        assert!(at(idle).is_none() && wanted(idle, 16).is_some());
        let now = crate::bufahead::counts();
        assert_eq!((now.made - before.made, now.used - before.used, now.unused - before.unused), (2, 1, 1));
        assert_eq!((now.waiting, now.named), (before.waiting, 0));
        // A copy made for a buffer that is another by now is not taken up.
        crate::bufahead::put(wanted(idle, 16).expect("wanted"), taken_copy(card_buffer(&card), idle, None), 10_001);
        insert(1, idle, LEN, Registered::Taken(false));
        let seen = Seen { end: idle + LEN / 2, taken: true, object: None, in_class: false };
        assert!(ready((idle, 1), &seen, &Plan::Owned).is_none());
        assert_eq!(crate::bufahead::counts().waiting, before.waiting, "and goes");
        drop(copy);
        for start in [used, idle] {
            assert!(let_go_taken(start));
            assert!(crate::regions::untake(start as usize));
        }
        crate::bufahead::test_on(false);
    }

    /// A copy over a standing piece that held another one, with none of the
    /// title's bytes to go up: its zeros wait for the next submission before
    /// anything can find it, whole, and the card reads zeros after them.
    #[test]
    fn a_copy_over_a_used_piece_is_cleared_first() {
        let _alone = ALONE.lock().unwrap_or_else(|e| e.into_inner());
        let mut card = Card::new();
        crate::bufahead::test_on(true);
        let start = 0x7a33_0000_0000u64;
        let (buffer, slab) = crate::copyslab::tests::used_card_piece(&card.device);
        let (from, data, _) = card.shared(LEN);
        // SAFETY: the mapping of `from`; a copy between live buffers.
        unsafe {
            std::slice::from_raw_parts_mut(data, LEN as usize).fill(0xee);
            card.list.CopyBufferRegion(&buffer, 0, &from, 0, LEN);
        }
        card.run();
        assert!(crate::regions::take(start as usize, LEN as usize));
        insert(1, start, LEN, Registered::Taken(false));
        crate::bufahead::put(wanted(start, 16).expect("no copy yet"), taken_copy(buffer, start, Some(slab)), 10);
        let copy = find(start, 16).expect("the copy made ahead");
        assert!(owned_sends_waiting());
        let sends: Vec<OwnedSend> = owned_sends(0).into_iter().filter(|s| Arc::ptr_eq(&s.copy, &copy)).collect();
        assert_eq!(sends.len(), 1);
        assert_eq!((sends[0].offset, sends[0].len, sends[0].own_buffer()), (0, LEN, true));
        let (back, bytes, _) = card.shared(LEN);
        // SAFETY: as above.
        let bytes = unsafe {
            std::slice::from_raw_parts_mut(bytes, LEN as usize).fill(0x11);
            card.list.CopyBufferRegion(&copy.buffer, 0, &sends[0].upload, 0, LEN);
            card.run();
            card.list.CopyBufferRegion(&back, 0, &copy.buffer, 0, LEN);
            card.run();
            std::slice::from_raw_parts(bytes, LEN as usize)
        };
        assert!(bytes.iter().all(|&b| b == 0));
        drop((sends, copy));
        assert!(let_go_taken(start));
        assert!(crate::regions::untake(start as usize));
        crate::bufahead::test_on(false);
    }
}
