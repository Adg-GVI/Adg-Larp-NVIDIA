//! CGBJ C3LMB, part `keep` of the cut `lmb`: what a zlib request made is
//! kept in memory and copied when the title asks for the same block again.
//! After larp-more-better's `inflate_cache.rs` (GPL-3.0-or-later); the code
//! is ours. `docs/topics/lmb-ports.md` "The cut `lmb`".
//!
//! The title streams its world out and in again as it goes, and the store on
//! disk (`super::store`) holds BCPack requests only, so every zlib request
//! was inflated each time. A block is known by its file (path, size and time)
//! and the request's place and sizes. Blocks go out oldest first, but one
//! asked for since it was looked at last stays for another turn.

use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Mutex, OnceLock};
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};

use super::store::FileId;
use super::{Request, ZLIB};

const SHARDS: usize = 16;
/// The largest block kept.
const MOST: u32 = 8 << 20;

/// A request's block: file (path, size, time), offset, sizes.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(super) struct Key([u64; 4], [u32; 2]);

struct Block {
    bytes: Arc<[u8]>,
    asked: bool,
}

#[derive(Default)]
struct Shard {
    blocks: HashMap<Key, Block>,
    order: VecDeque<Key>,
    bytes: usize,
}

struct Kept {
    shards: [Mutex<Shard>; SHARDS],
    /// A shard's most bytes.
    room: usize,
}

static ASKED: AtomicU64 = AtomicU64::new(0);
static HITS: AtomicU64 = AtomicU64::new(0);
static HIT_BYTES: AtomicU64 = AtomicU64::new(0);
static OUT: AtomicU64 = AtomicU64::new(0);

impl Kept {
    fn new(room: usize) -> Kept {
        Kept { shards: std::array::from_fn(|_| Mutex::default()), room: room / SHARDS }
    }

    fn shard(&self, key: &Key) -> std::sync::MutexGuard<'_, Shard> {
        let mix = (key.0[0] ^ key.0[3].rotate_left(17)).wrapping_mul(0x9E37_79B9_7F4A_7C15) >> 60;
        self.shards[mix as usize % SHARDS].lock().unwrap_or_else(|e| e.into_inner())
    }

    fn get(&self, key: &Key) -> Option<Arc<[u8]>> {
        let mut shard = self.shard(key);
        let block = shard.blocks.get_mut(key)?;
        block.asked = true;
        Some(block.bytes.clone())
    }

    /// Keeps `bytes`; how many blocks went out for them.
    fn put(&self, key: Key, bytes: &[u8]) -> u64 {
        if bytes.len() > self.room {
            return 0;
        }
        let bytes: Arc<[u8]> = bytes.into();
        let mut gone = Vec::new();
        let mut shard = self.shard(&key);
        if shard.blocks.contains_key(&key) {
            return 0;
        }
        while shard.bytes + bytes.len() > self.room {
            let Some(old) = shard.order.pop_front() else { break };
            if let Some(b) = shard.blocks.get_mut(&old)
                && std::mem::take(&mut b.asked)
            {
                shard.order.push_back(old);
                continue;
            }
            if let Some(b) = shard.blocks.remove(&old) {
                shard.bytes -= b.bytes.len();
                gone.push(b);
            }
        }
        shard.bytes += bytes.len();
        shard.order.push_back(key);
        shard.blocks.insert(key, Block { bytes, asked: false });
        drop(shard);
        // (Their memory is given back outside the lock.)
        gone.len() as u64
    }
}

/// How much is kept, by the machine's memory: 2 GB from 48 GB, 512 MB from
/// 24 GB, else nothing; `LARP_INFLATE_CACHE_MB` says otherwise.
fn budget(ram: u64, asked: Option<&str>) -> usize {
    const GB: u64 = 1 << 30;
    match asked.and_then(|t| t.trim().parse::<usize>().ok()) {
        Some(mb) => mb.min(16 << 10) << 20,
        // (A machine sold with 48 GB shows a little less.)
        None if ram >= 47 * GB => 2 << 30,
        None if ram >= 23 * GB => 512 << 20,
        None => 0,
    }
}

fn kept() -> Option<&'static Kept> {
    static KEPT: OnceLock<Option<Kept>> = OnceLock::new();
    KEPT.get_or_init(|| {
        let room = budget(larp_gpu::ram_total().unwrap_or(0), std::env::var("LARP_INFLATE_CACHE_MB").ok().as_deref());
        (room > 0).then(|| Kept::new(room))
    })
    .as_ref()
}

/// The block `request` makes, if it is one that is kept: zlib alone, from a
/// file.
pub(super) fn wanted(request: &Request, file: Option<&FileId>) -> Option<Key> {
    if request.options != ZLIB || !(1..=MOST).contains(&request.destination_size) || !crate::lmb::on(crate::lmb::Part::Keep) {
        return None;
    }
    let file = file?;
    kept()?;
    ASKED.fetch_add(1, Relaxed);
    Some(Key([file.path_hash, file.size, file.time, request.offset], [request.source_size, request.destination_size]))
}

/// Its bytes, if they are held.
pub(super) fn get(key: &Key) -> Option<Arc<[u8]>> {
    let bytes = kept()?.get(key)?;
    HITS.fetch_add(1, Relaxed);
    HIT_BYTES.fetch_add(bytes.len() as u64, Relaxed);
    Some(bytes)
}

/// Keeps the bytes just made.
pub(super) fn put(key: Key, bytes: &[u8]) {
    if let Some(kept) = kept() {
        OUT.fetch_add(kept.put(key, bytes), Relaxed);
    }
}

/// For the line: what was asked and found since the last, and what is held.
#[derive(Default)]
pub(crate) struct Report {
    pub asked: u64,
    pub hits: u64,
    pub hit_bytes: u64,
    pub out: u64,
    pub blocks: usize,
    pub bytes: usize,
    pub budget: usize,
}

pub(crate) fn report() -> Report {
    // (The hits first: a request asked between the two is in the next line.)
    let hits = HITS.swap(0, Relaxed);
    let mut r = Report { hits, asked: ASKED.swap(0, Relaxed), hit_bytes: HIT_BYTES.swap(0, Relaxed), out: OUT.swap(0, Relaxed), ..Report::default() };
    if let Some(kept) = kept() {
        r.budget = kept.room * SHARDS;
        for shard in &kept.shards {
            let shard = shard.lock().unwrap_or_else(|e| e.into_inner());
            r.blocks += shard.blocks.len();
            r.bytes += shard.bytes;
        }
    }
    r
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(n: u64) -> Key {
        // One file: the same shard for every offset of these.
        Key([7, 1, 1, n], [1, 1])
    }

    #[test]
    fn a_block_comes_back_as_it_was_and_only_for_its_request() {
        let kept = Kept::new(16 << 20);
        kept.put(key(1), &[1, 2, 3]);
        assert_eq!(kept.get(&key(1)).as_deref(), Some(&[1u8, 2, 3][..]));
        assert_eq!(kept.get(&key(2)).as_deref(), None);
        // Another size of the file is another file.
        assert!(kept.get(&Key([7, 2, 1, 1], [1, 1])).is_none());
    }

    #[test]
    fn the_room_is_kept_and_what_is_asked_for_stays() {
        let kept = Kept::new(SHARDS * 100);
        let same: Vec<Key> = {
            let at = |k: &Key| std::ptr::from_ref(&*kept.shard(k)) as usize;
            let first = at(&key(0));
            (0..4000).map(key).filter(|k| at(k) == first).take(4).collect()
        };
        assert_eq!(kept.put(same[0], &[0; 40]), 0);
        assert_eq!(kept.put(same[1], &[1; 40]), 0);
        assert!(kept.get(&same[0]).is_some());
        // The first was asked for since: the second goes.
        assert_eq!(kept.put(same[2], &[2; 40]), 1);
        assert!(kept.get(&same[0]).is_some() && kept.get(&same[1]).is_none() && kept.get(&same[2]).is_some());
        // All asked for: each has its turn, and the oldest goes; never over the room.
        assert_eq!(kept.put(same[3], &[3; 90]), 2);
        assert_eq!(kept.shard(&same[3]).bytes, 90);
        // One larger than a shard is not taken.
        assert_eq!(kept.put(key(99_999), &[0; 101]), 0);
    }

    #[test]
    fn the_budget_goes_by_the_memory() {
        assert_eq!(budget(96 << 30, None), 2 << 30);
        assert_eq!(budget(31 << 30, None), 512 << 20);
        assert_eq!(budget(16 << 30, None), 0);
        assert_eq!(budget(96 << 30, Some("0")), 0);
        assert_eq!(budget(16 << 30, Some("100")), 100 << 20);
    }
}
