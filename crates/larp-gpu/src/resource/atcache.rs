// CGBJ C3DROPIT. SPDX-License-Identifier: GPL-3.0-or-later
//! The placed textures a thread found before (cut `locks`,
//! `crate::sixty::CUT_LOCKS`; docs/topics/dropit-ports.md "Lookups without a
//! shared lock (locks)"). After DropItLikeItsHot's `LARP_TEXTURE_AT_CACHE`
//! (`resource.rs`), from gamingwithhomie #1291 and larpcity/larp 1.2.6-rc.1.
//!
//! `super::texture_at` asks one table for every recording thread, under one
//! lock. What it answers for an address and a description never changes and
//! never ends (`super::PLACED_TEXTURES` keeps every resource for the run),
//! so a thread may keep what it found for good, whether the cut goes off in
//! between or not. Kept by the description as asked, filler words and all: a
//! hit is an ask the thread has made before, which the table's count of
//! filler twins has. An ask with no answer is not kept.
//!
//! One slot per hash, so a thread's memory is bounded and nothing is ever
//! walked or emptied.

use std::cell::RefCell;

use crate::bindcount::{self, N};

/// Slots of a thread's cache (72 bytes each), made at its first find.
const SLOTS: usize = 1024;

#[derive(Default)]
struct Cache(Vec<(u64, [u32; 14], usize)>);

fn slot(address: u64, desc: &[u32; 14]) -> usize {
    let mut h = address;
    for pair in desc.as_chunks::<2>().0 {
        h = (h ^ (u64::from(pair[0]) | u64::from(pair[1]) << 32)).wrapping_mul(0x9E37_79B9_7F4A_7C15);
        h ^= h >> 29;
    }
    h as usize % SLOTS
}

impl Cache {
    fn get(&self, address: u64, desc: &[u32; 14]) -> Option<usize> {
        let (a, d, texture) = self.0.get(slot(address, desc))?;
        (*texture != 0 && *a == address && d == desc).then_some(*texture)
    }

    fn put(&mut self, address: u64, desc: &[u32; 14], texture: usize) {
        if self.0.is_empty() {
            self.0.resize(SLOTS, (0, [0; 14], 0));
        }
        self.0[slot(address, desc)] = (address, *desc, texture);
    }
}

thread_local! {
    static CACHE: RefCell<Cache> = const { RefCell::new(Cache(Vec::new())) };
}

/// The texture `table` has for `desc` at `address`.
pub(super) fn texture(address: u64, desc: &[u32; 14], table: impl FnOnce(u64, &[u32; 14]) -> Option<usize>) -> Option<usize> {
    if let Some(texture) = CACHE.with_borrow(|c| c.get(address, desc)) {
        bindcount::add(N::TexturesKept, 1);
        bindcount::tick();
        return Some(texture);
    }
    // (The cache is not held: the table may make the texture.)
    let texture = table(address, desc)?;
    CACHE.with_borrow_mut(|c| c.put(address, desc, texture));
    bindcount::add(N::TexturesLocked, 1);
    bindcount::tick();
    Some(texture)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    /// The cache answers what the table would, for more textures than it has
    /// slots, with descriptions that differ in one word.
    #[test]
    fn atcache_answers_are_the_tables() {
        let mut seed = 0x0A7C_ACE5u64;
        let mut below = |n: u64| {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed % n
        };
        let (mut cache, mut table, mut hits) = (Cache::default(), HashMap::new(), 0);
        for _ in 0..200_000 {
            // Most asks of a few hundred, some of thousands.
            let k = if below(4) == 0 { below(6_000) } else { below(300) };
            let mut desc = [7u32; 14];
            desc[(k % 14) as usize] = (k / 14) as u32;
            let address = 0x10_0000 + (k % 5) * 0x1_0000;
            if let Some(texture) = cache.get(address, &desc) {
                assert_eq!(Some(&texture), table.get(&(address, desc)));
                hits += 1;
                continue;
            }
            let next = 0x1000 + 16 * table.len();
            let texture = *table.entry((address, desc)).or_insert(next);
            cache.put(address, &desc, texture);
        }
        assert!(hits > 100_000, "{hits} hits");
        assert_eq!(Cache::default().get(0, &[0; 14]), None, "nothing kept is no answer");
    }

    /// An ask with no answer is asked of the table again.
    #[test]
    fn atcache_keeps_no_refusal() {
        let mut asked = 0;
        for _ in 0..2 {
            assert_eq!(texture(0x77, &[3; 14], |_, _| { asked += 1; None }), None);
        }
        assert_eq!(asked, 2);
        assert_eq!(texture(0x77, &[3; 14], |_, _| Some(5)), Some(5));
        assert_eq!(texture(0x77, &[3; 14], |_, _| unreachable!()), Some(5));
    }
}
