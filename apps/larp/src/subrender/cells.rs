//! CGBJ C3DROPIT: the added recording threads' lookups (`track_cell`,
//! `shadow_view`) from a table of each thread's own first (part of the cut
//! `locks`). From DropItLikeItsHot's `LARP_CELL_CACHE`
//! (github.com/RicerBoy/DropItLikeItsHot, `apps/larp/src/subrender.rs`, by
//! DriifterSelf), GPL-3.0-or-later. `docs/topics/dropit-ports.md`.
//!
//! Every texture state and shadow view such a thread touches asked one lock
//! for all of them. What a lookup finds never changes: a record's cells and a
//! view are made once and never freed, and a record's clearing zeroes its
//! cells in place, so a thread's table cannot go stale. Theirs also splits
//! the maps behind the tables over 64 locks, chosen at the start; here the
//! one map stays behind both states of the cut, so the cut can switch while
//! the title runs, and a miss costs what every lookup did.

use std::cell::RefCell;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};

use larp_hle::sixty::{CUT_LOCKS, cut_asked};
use larp_hle::threadset::{Held, each_step};

use super::Cells;

/// A thread's places for records' cells and for shadow views.
const RECORDS: usize = 2048;
const VIEWS: usize = 512;

/// A thread's table: each key at one place, the newer taking it.
struct Table<K, V> {
    slots: Vec<Option<(K, V)>>,
    /// Lookups and misses not counted yet (counted [`TALLY`] at a time).
    asked: u64,
    missed: u64,
}

/// Lookups a thread makes between its additions to the counters.
const TALLY: u64 = 1024;

impl<K: Copy + PartialEq, V: Copy> Table<K, V> {
    const fn new() -> Self {
        Table { slots: Vec::new(), asked: 0, missed: 0 }
    }

    /// The value of `key`, whose mixed bits are `h`, from its place among
    /// `len` (a power of two), else from `find`.
    fn get(&mut self, len: usize, h: usize, key: K, counts: &[AtomicU64; 2], find: impl FnOnce(K) -> V) -> V {
        if self.slots.is_empty() {
            self.slots.resize(len, None);
        }
        self.asked += 1;
        if self.asked >= TALLY {
            counts[0].fetch_add(std::mem::take(&mut self.asked), Relaxed);
            counts[1].fetch_add(std::mem::take(&mut self.missed), Relaxed);
        }
        let slot = &mut self.slots[h & (len - 1)];
        if let Some((k, v)) = slot
            && *k == key
        {
            return *v;
        }
        self.missed += 1;
        let v = find(key);
        *slot = Some((key, v));
        v
    }
}

/// A shadow view's key: its row, its thread, its target.
type ViewKey = (usize, usize, usize);

thread_local! {
    static MY_RECORDS: RefCell<Table<usize, Cells>> = const { RefCell::new(Table::new()) };
    static MY_VIEWS: RefCell<Table<ViewKey, usize>> = const { RefCell::new(Table::new()) };
}

/// Lookups and misses since the last line: the records', the views'.
static RECORD_COUNTS: [AtomicU64; 2] = [const { AtomicU64::new(0) }; 2];
static VIEW_COUNTS: [AtomicU64; 2] = [const { AtomicU64::new(0) }; 2];

/// Mixes an address, so that records a power of two apart do not meet at one
/// place.
fn mixed(x: usize) -> usize {
    let h = (x >> 4).wrapping_mul(0x9E37_79B9_7F4A_7C15);
    h ^ (h >> 32) ^ (h >> 16)
}

/// Record `entry`'s cells: this thread's own note of them, else `find`'s.
pub(super) fn record(entry: usize, find: fn(usize) -> Cells) -> Cells {
    MY_RECORDS
        .try_with(|mine| mine.borrow_mut().get(RECORDS, mixed(entry), entry, &RECORD_COUNTS, find))
        .unwrap_or_else(|_| find(entry))
}

/// The shadow view for `key`: this thread's own note of it, else `find`'s.
pub(super) fn view(key: ViewKey, find: fn(ViewKey) -> usize) -> usize {
    let h = mixed(key.0) ^ mixed((key.1 << 8 | key.2) << 4);
    MY_VIEWS.try_with(|mine| mine.borrow_mut().get(VIEWS, h, key, &VIEW_COUNTS, find)).unwrap_or_else(|_| find(key))
}

/// Has the line written, if the run asks for the cut in some pass.
pub(super) fn start() {
    if cut_asked(CUT_LOCKS) {
        each_step(line);
    }
}

fn line() {
    static HELD: Held = Held::new();
    let on = HELD.over(CUT_LOCKS);
    // (The misses first: a thread adds its lookups before them.)
    let [records, views] = [&RECORD_COUNTS, &VIEW_COUNTS].map(|c| {
        let missed = c[1].swap(0, Relaxed);
        (c[0].swap(0, Relaxed), missed)
    });
    let (asked, missed) = (records.0 + views.0, records.1 + views.1);
    tracing::info!(
        target: "larp_hle::dropit",
        "c3dropit cells: on={on} records={} record_misses={} views={} view_misses={} without_lock_pct={:.1} check={}",
        records.0,
        records.1,
        views.0,
        views.1,
        if asked == 0 { 0.0 } else { asked.saturating_sub(missed) as f64 * 100.0 / asked as f64 },
        if missed <= asked { "ok" } else { "off" },
    );
}

#[cfg(test)]
mod tests {
    use super::super::{cells_of, view_of};
    use super::*;

    /// A record's cells are the map's own on every thread, and a clearing in
    /// the map is seen through a thread's table.
    #[test]
    fn a_records_cells_are_the_maps_own() {
        let entry = 0x1000_2040;
        let a = record(entry, cells_of);
        assert!(std::ptr::eq(a, record(entry, cells_of)));
        assert!(std::ptr::eq(a, cells_of(entry)));
        a[3].store(0xDEAD_BEEF, Relaxed);
        super::super::track_made(entry, 0);
        assert_eq!(record(entry, cells_of)[3].load(Relaxed), 0);
        let there = std::thread::spawn(move || std::ptr::from_ref(record(entry, cells_of)) as usize).join().unwrap();
        assert_eq!(there, std::ptr::from_ref(a) as usize);
    }

    /// Records that meet at one place each keep their own cells.
    #[test]
    fn records_at_one_place_keep_their_own() {
        let first = 0x2000_0000;
        let other = (1..).map(|i| first + i * 16).find(|&x| (mixed(x) ^ mixed(first)) & (RECORDS - 1) == 0).unwrap();
        let (a, b) = (record(first, cells_of), record(other, cells_of));
        assert!(!std::ptr::eq(a, b));
        assert!(std::ptr::eq(record(first, cells_of), a));
        assert!(std::ptr::eq(record(other, cells_of), b));
    }

    #[test]
    fn views_are_told_apart_by_row_thread_and_target() {
        let keys = [(0x5000, 5, 0), (0x5000, 6, 0), (0x5000, 5, 1), (0x5010, 5, 0)];
        let views = keys.map(|k| view(k, view_of));
        for (i, v) in views.iter().enumerate() {
            assert_eq!(*v, view(keys[i], view_of));
            assert_eq!(*v, view_of(keys[i]));
            assert!(views[..i].iter().all(|w| w != v));
        }
    }

    /// Records 4 KiB apart spread over the places.
    #[test]
    fn records_a_page_apart_spread() {
        let places: std::collections::HashSet<usize> =
            (0..64).map(|i| mixed(0x1_0000_0000 + i * 4096) & (RECORDS - 1)).collect();
        assert!(places.len() >= 56, "{}", places.len());
    }
}
