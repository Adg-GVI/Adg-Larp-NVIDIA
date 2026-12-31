//! C3HUNT: one complete group of first-far children and their actual parent.
use super::resident::{Materials, Resident, bytes, powered, resident};
use std::collections::BTreeMap;
use std::hash::{DefaultHasher, Hash, Hasher};

const MAX_MATERIALS: usize = 256;

pub(crate) fn identity(value: impl Hash) -> u64 {
    let mut h = DefaultHasher::new();
    value.hash(&mut h);
    h.finish()
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug, Default)]
pub(crate) struct Asset {
    pub(crate) ticket: u32,
    pub(crate) kind: u8,
    pub(crate) index: u8,
    pub(crate) item: u64,
    pub(crate) drawable: u64,
    pub(crate) count: u16,
}

impl Asset {
    pub(crate) fn capture(arch: usize) -> Option<Self> {
        let data = bytes::<45>(arch.checked_add(0x58)?)?;
        let mut asset = Self {
            ticket: u32::from_le_bytes(data[..4].try_into().ok()?),
            kind: data[0x2c],
            index: data[0x2a],
            ..Self::default()
        };
        if asset.kind & 15 == 11 {
            if let Some(r) = asset.current() {
                asset.item = identity(r.item);
                asset.drawable = identity(r.drawable);
                asset.count = r.dictionary;
            }
        }
        Some(asset)
    }

    pub(crate) fn current(self) -> Option<Resident> {
        resident(self.ticket, self.kind, self.index)
    }

    pub(crate) fn inspect(self) -> Option<Materials> {
        let r = self.current()?;
        if self.item != identity(r.item)
            || self.drawable != identity(r.drawable)
            || self.count != r.dictionary
        {
            return None;
        }
        let value = r.inspect()?;
        let after = self.current()?;
        (r.item == after.item && r.drawable == after.drawable && r.dictionary == after.dictionary)
            .then_some(value)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub(crate) struct Row {
    pub(crate) slot: usize,
    pub(crate) job: usize,
    pub(crate) owner: u64,
    pub(crate) parent_instance: u64,
    pub(crate) child: Asset,
    pub(crate) parent: Asset,
    pub(crate) pool: u16,
    pub(crate) place: i32,
    pub(crate) power: Option<bool>,
    pub(crate) distance: u16,
    pub(crate) class: u32,
    pub(crate) category: u32,
    pub(crate) radius: u32,
    pub(crate) centre: [u32; 3],
}

pub(crate) fn position(p: &[u8]) -> Option<[u32; 3]> {
    let mut at = [0; 3];
    for (i, dst) in at.iter_mut().enumerate() {
        let offset = 0x70 + 4 * i;
        let mut value = f32::from_le_bytes(p[offset..offset + 4].try_into().ok()?);
        if i < 2 {
            let tile = 0x7c + 2 * i;
            value += f32::from(i16::from_le_bytes(p[tile..tile + 2].try_into().ok()?)) * 32.0;
        }
        *dst = value.to_bits();
    }
    Some(at)
}

// None: unavailable checked snapshot. Some(None): another type of entity.
pub(crate) fn capture(
    owner: usize,
    slot: usize,
    job: usize,
    class: u32,
    category: u32,
    radius: u32,
) -> Option<Option<Row>> {
    let child = bytes::<0xc0>(owner)?;
    if child[0x30] != 1 || child[0x96..0x98] != [0x52, 0] {
        return Some(None);
    }
    let instance = usize::from_le_bytes(child[0x80..0x88].try_into().ok()?);
    if instance == 0 {
        return Some(None);
    }
    let parent = bytes::<0x98>(instance)?;
    if parent[0x30] != 1 || parent[0x96..0x98] != [0x53, 0] {
        return Some(None);
    }
    let child_asset = Asset::capture(usize::from_le_bytes(child[0x20..0x28].try_into().ok()?))?;
    let parent_asset = Asset::capture(usize::from_le_bytes(parent[0x20..0x28].try_into().ok()?))?;
    let place = i32::from_le_bytes(child[0xbc..0xc0].try_into().ok()?);
    Some(Some(Row {
        slot,
        job,
        owner: identity(owner),
        parent_instance: identity(instance),
        child: child_asset,
        parent: parent_asset,
        place,
        power: powered(place),
        pool: u16::from_le_bytes(child[0xa4..0xa6].try_into().ok()?) & 0x7fff,
        distance: class as u16,
        class,
        category,
        radius,
        centre: position(&parent)?,
    }))
}

pub(crate) fn complete(rows: &[Row]) -> bool {
    let Some(first) = rows.first() else {
        return false;
    };
    let n = usize::from(first.child.count);
    if n != rows.len() || n > 32 {
        return false;
    }
    let mut indices = 0u32;
    for (i, r) in rows.iter().enumerate() {
        if r.parent_instance != first.parent_instance
            || r.pool != first.pool
            || r.parent != first.parent
            || r.child.ticket != first.child.ticket
            || r.child.kind != first.child.kind
            || r.child.item != first.child.item
            || r.child.count != first.child.count
            || usize::from(r.child.index) >= n
            || rows[..i]
                .iter()
                .any(|o| o.owner == r.owner || o.slot == r.slot)
        {
            return false;
        }
        indices |= 1u32 << r.child.index;
    }
    indices.count_ones() as usize == n
}

#[derive(Default)]
pub(crate) struct Cache {
    pub(crate) keys: BTreeMap<Asset, Option<Materials>>,
    pub(crate) hits: usize,
    pub(crate) capped: usize,
}

impl Cache {
    pub(crate) fn check(&mut self, asset: Asset) -> Option<Materials> {
        if let Some(value) = self.keys.get(&asset) {
            self.hits += 1;
            return *value;
        }
        if self.keys.len() == MAX_MATERIALS {
            self.capped += 1;
            return None;
        }
        let value = asset.inspect();
        self.keys.insert(asset, value);
        value
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Status {
    Missing,
    Incomplete,
    Changed,
    Parent,
    NoRoom,
    NoPower,
    Eligible,
}

pub(crate) fn assess(rows: &[Row], cache: &mut Cache) -> (Status, usize, usize) {
    if rows
        .iter()
        .any(|r| r.child.count == 0 || r.parent.count == 0)
    {
        return (Status::Missing, 0, 0);
    }
    if !complete(rows) {
        return (Status::Incomplete, 0, 0);
    }
    let Some(parent) = cache.check(rows[0].parent) else {
        return (Status::Changed, 0, 0);
    };
    if parent.room != 0 || parent.plain == 0 {
        return (Status::Parent, 0, 0);
    }
    let (mut rooms, mut powered) = (0, 0);
    for row in rows {
        let Some(m) = cache.check(row.child) else {
            return (Status::Changed, 0, 0);
        };
        if m.room + m.plain == 0 {
            return (Status::NoRoom, 0, 0);
        }
        if m.room > 0 {
            rooms += 1;
            powered += usize::from(row.power == Some(true));
        }
    }
    let status = if rooms == 0 {
        Status::NoRoom
    } else if powered == 0 {
        Status::NoPower
    } else {
        Status::Eligible
    };
    (status, rooms, powered)
}

// FUN_144e91330 checks the archetype's attached bit before resolving its
// dictionary. A warm dictionary alone cannot justify drawing a detached
// owner. Check the current kind, child index and ticket even on cache hits.
fn current_key(header: &[u8], expected: Asset) -> Option<bool> {
    let arch = usize::from_le_bytes(header.get(0x20..0x28)?.try_into().ok()?);
    let data = bytes::<45>(arch.checked_add(0x58)?)?;
    Some(
        data[0x2c] & 15 == 11
            && data[0x2c] == expected.kind
            && data[0x2a] == expected.index
            && expected.index != u8::MAX
            && u32::from_le_bytes(data[..4].try_into().ok()?) == expected.ticket,
    )
}

pub(super) fn attached(owner: usize, row: &Row, check_parent: bool) -> bool {
    let Some(child) = bytes::<0xc0>(owner) else {
        return false;
    };
    let Some((member, parent, pool)) = super::metadata(owner, &child) else {
        return false;
    };
    if member.owner != row.owner
        || member.parent != row.parent_instance
        || member.place != row.place
        || pool != row.pool
        || current_key(&child, row.child) != Some(true)
    {
        return false;
    }
    !check_parent
        || bytes::<0x98>(parent).is_some_and(|p| {
            p[0x30] == 1 && p[0x96..0x98] == [0x53, 0] && current_key(&p, row.parent) == Some(true)
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::hint::black_box;

    #[test]
    fn lodwatch_auto_reattachment_requires_a_live_ticket_kind_and_index() {
        let mut arch = [0u8; 0x85];
        arch[0x58] = 9;
        arch[0x82] = 1;
        arch[0x84] = 43;
        let mut header = [0u8; 0x28];
        header[0x20..].copy_from_slice(&(arch.as_ptr() as usize).to_le_bytes());
        let attached = Asset {
            ticket: 9,
            index: 1,
            kind: 43,
            ..Default::default()
        };
        assert_eq!(current_key(&header, attached), Some(true));
        for (byte, bad) in [(0x58, 10), (0x82, 255), (0x84, 35)] {
            let prior = arch[byte];
            arch[byte] = bad;
            black_box(&arch);
            assert_eq!(current_key(&header, attached), Some(false));
            arch[byte] = prior;
        }
        black_box(&arch);
    }

    #[test]
    fn lodwatch_auto_rejects_missing_sibling_unpowered_rooms_and_lit_parents() {
        let mut rows = [0u8, 1].map(|index| Row {
            child: Asset {
                ticket: 7,
                kind: 43,
                item: 2,
                index,
                count: 2,
                ..Default::default()
            },
            parent: Asset {
                ticket: 2,
                kind: 43,
                item: 3,
                count: 1,
                ..Default::default()
            },
            parent_instance: 5,
            slot: usize::from(index),
            owner: 8 + u64::from(index),
            power: Some(true),
            ..Default::default()
        });
        let plain = Materials {
            count: 1,
            dictionary: 1,
            first: 1,
            room: 0,
            plain: 1,
        };
        let lit = Materials {
            room: 1,
            plain: 0,
            ..plain
        };
        let mut cache = Cache::default();
        cache.keys.insert(rows[0].parent, Some(plain));
        cache.keys.insert(rows[0].child, Some(lit));
        cache.keys.insert(rows[1].child, Some(plain));
        assert_eq!(assess(&rows, &mut cache).0, Status::Eligible);
        assert_eq!(assess(&rows[..1], &mut cache).0, Status::Incomplete);
        rows[0].power = None;
        assert_eq!(assess(&rows, &mut cache).0, Status::NoPower);
        rows[0].power = Some(true);
        cache.keys.insert(rows[0].parent, Some(lit));
        assert_eq!(assess(&rows, &mut cache).0, Status::Parent);
        rows[0].child.count = 0;
        assert_eq!(assess(&rows, &mut cache).0, Status::Missing);
    }
}
