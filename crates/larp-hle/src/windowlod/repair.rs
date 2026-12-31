//! Owners can move to other column indices without a new registration.
//! Only repair private membership hints. Discovery still requires a full
//! resident dictionary, material evidence, and a live powered room.
use super::{Cols, Member, Table, bytes, metadata, pool_key, rooms};
pub(super) const MATCHES: usize = 8;

#[derive(Default)]
pub(super) struct Strip {
    pub changes: Changes,
    pub unbalanced: bool,
    pub scanned: usize,
    pub wraps: usize,
    pub matched: usize,
}

pub(super) fn scan(
    table: &mut Table,
    cols: &Cols,
    key: u64,
    mut visit: impl FnMut(&Table, usize, (usize, u32, u32, u32)),
) -> Strip {
    let mut slice = Strip::default();
    let before = table.slots.len();
    slice.changes.trim(table, cols.n, MATCHES);
    // Sample one strip at a time. This is coverage over time, not one
    // instantaneous census. Losing this source restarts its strip at 0.
    if table.scan >= cols.n {
        table.scan = 0;
    }
    while table.scan < cols.n && slice.scanned < rooms::BATCH && slice.matched < MATCHES {
        let slot = table.scan;
        table.scan += 1;
        slice.scanned += 1;
        let Some(columns) = cols.get(slot) else {
            slice.changes.remove(table, slot);
            continue;
        };
        slice.matched += 1;
        visit(table, slot, columns);
        slice.changes.reconcile(table, cols, key, slot, columns);
    }
    if table.scan == cols.n && cols.n != 0 {
        table.scan = 0;
        slice.wraps = 1;
    }
    slice.unbalanced = !slice
        .changes
        .checked(before, table.slots.len(), slice.matched);
    slice
}

#[derive(Default)]
pub(super) struct Changes {
    pub added: usize,
    pub removed: usize,
    pub replaced: usize,
    pub kept: usize,
    pub refused: usize,
    pub other: usize,
}

impl Changes {
    pub(super) fn remove(&mut self, table: &mut Table, slot: usize) {
        self.removed += usize::from(table.remove(slot));
    }

    fn apply(&mut self, table: &mut Table, slot: usize, member: Member) {
        if table.slots.contains_key(&slot) {
            self.replaced += 1;
        } else {
            self.added += 1;
        }
        table.insert(slot, member);
    }

    pub(super) fn reconcile(
        &mut self,
        table: &mut Table,
        cols: &Cols,
        key: u64,
        slot: usize,
        columns: (usize, u32, u32, u32),
    ) {
        let owner = columns.0;
        let Some(data) = bytes::<0xc0>(owner) else {
            self.refused += 1;
            self.remove(table, slot);
            return;
        };
        let Some((member, parent, pool)) = metadata(owner, &data) else {
            self.other += 1;
            self.remove(table, slot);
            return;
        };
        if table.slots.get(&slot) == Some(&member) {
            self.kept += 1;
            return;
        }
        // A missing or replaced slot must be in this source's pool and
        // point at an actual parent. Recheck all columns after checked copies.
        if pool_key(pool) != Some(key)
            || !bytes::<0x98>(parent).is_some_and(|p| p[0x30] == 1 && p[0x96..0x98] == [0x53, 0])
            || cols.get(slot) != Some(columns)
        {
            self.refused += 1;
            self.remove(table, slot);
            return;
        }
        self.apply(table, slot, member);
    }

    pub(super) fn trim(&mut self, table: &mut Table, n: usize, limit: usize) {
        // Shrinking a source can strand a slot beyond the rotating strip.
        for _ in 0..limit {
            let Some((&slot, _)) = table.slots.last_key_value() else {
                break;
            };
            if slot < n {
                break;
            }
            self.remove(table, slot);
        }
    }

    pub(super) fn checked(&self, before: usize, after: usize, matches: usize) -> bool {
        before + self.added == after + self.removed
            && self.added + self.replaced + self.kept + self.refused + self.other == matches
    }

    #[cfg(feature = "monitors")]
    pub(super) fn record(&mut self, slice: Self) {
        self.added += slice.added;
        self.removed += slice.removed;
        self.replaced += slice.replaced;
        self.kept += slice.kept;
        self.refused += slice.refused;
        self.other += slice.other;
    }
}

#[cfg(test)]
mod tests {
    use super::super::Row;
    use super::*;

    fn member(owner: u64, parent: u64) -> Member {
        Member {
            owner,
            parent,
            place: 2,
            archetype: 3,
        }
    }

    #[test]
    fn lodwatch_auto_repair_prunes_moved_slots_and_invalidates_both_groups() {
        let mut table = Table::default();
        let mut changes = Changes::default();
        table.insert(1, member(1, 10));
        table.insert(2, member(2, 10));
        table.insert(4, member(3, 20));
        for parent in [10, 20, 30] {
            table.known.insert(parent, vec![(Row::default(), true)]);
        }
        changes.remove(&mut table, 1);
        changes.apply(&mut table, 4, member(1, 10));
        changes.apply(&mut table, 7, member(3, 20));
        assert_eq!(table.groups[&10], vec![2, 4]);
        assert_eq!(table.groups[&20], vec![7]);
        assert_eq!(table.known.keys().copied().collect::<Vec<_>>(), vec![30]);
        assert!(changes.checked(3, table.slots.len(), 2));
        assert!(!changes.checked(3, table.slots.len(), 3));
        assert!(!changes.checked(4, table.slots.len(), 2));
    }

    #[test]
    fn lodwatch_auto_repair_limits_a_scan_and_cleans_the_tail() {
        let mut table = Table::default();
        let words = [0u32; rooms::BATCH + 1];
        let cols = Cols {
            n: words.len(),
            class: words.as_ptr() as usize,
            category: words.as_ptr() as usize,
            owners: 0, // A zero class can never pass the owner gate.
            radius: 0,
        };
        for slot in [0, rooms::BATCH, words.len()] {
            table.insert(slot, member(slot as u64, 5));
        }
        let _ = scan(&mut table, &cols, 0, |_, _, _| {});
        assert_eq!(table.groups[&5], vec![rooms::BATCH]);
        assert_eq!(table.scan, rooms::BATCH);
        let _ = scan(&mut table, &cols, 0, |_, _, _| {});
        assert!(table.groups.is_empty() && table.slots.is_empty());
        assert_eq!(table.scan, 0);
    }

    #[test]
    fn lodwatch_auto_repair_requires_a_typed_entity_parent_and_valid_pool() {
        let mut data = [0u8; 0xc0];
        data[0x30] = 1;
        data[0x96] = 0x52;
        assert!(metadata(5, &data).is_none());
        data[0x80] = 4;
        let (m, parent, pool) = metadata(5, &data).unwrap();
        assert_eq!((parent, pool), (4, 0));
        data[0x20] = 9;
        assert!(metadata(5, &data).unwrap().0 != m);
        data[0xa4..0xa6].copy_from_slice(&0x7ffeu16.to_le_bytes());
        assert!(metadata(5, &data).is_none());
        data[0xa4..0xa6].fill(0);
        data[0x96] = 0x53;
        assert!(metadata(5, &data).is_none());
    }
}
