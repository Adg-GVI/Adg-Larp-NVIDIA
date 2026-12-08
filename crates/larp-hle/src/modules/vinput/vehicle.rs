//! Which key map the player needs, from the title's own memory
//! (`VICTORY_VEHICLE_DETECT`, on unless `0`): on foot, or in a car, on a
//! motorbike, in a boat, a helicopter or a plane ([`super::kbm::MODES`]).
//!
//! Read off the 1.0.2.1 executable (image base 0x140000000; addresses
//! below are rvas), nothing of it seen at run time yet:
//!
//! - The player's ped: the global at [`PLAYER`]. 1,842 places in the code
//!   read it, most to compare an entity with it; its getters are a bare
//!   `mov rax, [rip+..]; ret` (+0x2ec830, +0x5389130); the one place that
//!   sets it (+0x56fad00, through the reference setter +0x5302dc0) is
//!   called where one ped takes over from another (+0x56faca0, +0x104bfc1:
//!   the old one is told first, +0xca4970). Entities keep their kind in a
//!   byte at [`KIND`] (2 vehicle, 3 ped, 4 object: 369 reads of the vehicle
//!   type below are behind `cmp byte [e+0x30], 2`; the player global is
//!   checked against 3) and their id at [`ID`]; an id's bits 17..21 are its
//!   kind again (`and 0x3e0000; cmp 0x60000` for peds, 407 times) and its
//!   low 17 bits its index.
//! - The ped's vehicle (+0x4dd7510, 1,163 calls, given the ped's id): the
//!   ped's part at column [`COLUMN`] of the parts table (+0x4dd7540, a leaf:
//!   slot = `u16 table[index * stride + 0x47]`, `table` at [`TABLE`],
//!   `stride` at [`STRIDE`]; 0xffff none; the part at `store[+0x470] + slot
//!   * store[+0x478]`, `store` at [`STORE`]); if its byte at [`FLAGS`] has
//!   [`IN_VEHICLE`], the vehicle is the pointer at [`VEHICLE`], else none.
//!   The same test and pointer are inlined all over (`test byte [p+0x10],
//!   0x20` then `[p+0x898]`), and 92 of the getter's callers read the
//!   vehicle type of what it returns at once.
//! - The vehicle type: the byte at [`TYPE`] of the vehicle. Its values are
//!   the title's parser enum (+0x6503180: hashes of `VEHICLE_TYPE_*` with
//!   their values, the names checked by hash): 0 car, 1 plane, 2 quad bike,
//!   3 draft, 5 helicopter, 6 blimp, 7 bike, 8 bicycle, 9 boat, 10 canoe,
//!   12 train; 4, 11, 13 and 14 have names we did not find. The switches
//!   on the byte (+0x1246c00, +0x1ce59e0, +0x4cea20) put 0, 2, 3, 7, 8
//!   together, 5 with 6, 9 with 10 and 11, 12 with 13 and 14, and leave 1
//!   alone; tests elsewhere: `0x62 >> type & 1` (plane, helicopter, blimp:
//!   aircraft), `type - 9 < 3` (the water ones).
//!
//! The three pieces of code it rests on are checked byte for byte in the
//! mapped image first ([`SIGNATURES`]); another build is left alone.
//!
//! Every pointer is read through the safe copy
//! ([`victory_gpu::read_title_memory`]), so a stale one fails the reading
//! and nothing else. Each change of what is read is logged once, with the
//! raw values (`vehicle detect:` lines), so one run says whether it holds.

/// The 1.0.2.1 layout (rvas into the image, offsets into objects).
pub(super) const PLAYER: usize = 0xab56e38;
pub(super) const STRIDE: usize = 0xabbeecc;
pub(super) const TABLE: usize = 0xabbeed8;
pub(super) const STORE: usize = 0xabbeee8;
const STORE_BASE: usize = 0x470;
const STORE_SIZE: usize = 0x478;
const COLUMN: u32 = 0x47;
pub(super) const KIND: usize = 0x30;
pub(super) const ID: usize = 0x9c;
pub(super) const FLAGS: usize = 0x10;
pub(super) const IN_VEHICLE: u8 = 0x20;
pub(super) const VEHICLE: usize = 0x898;
pub(super) const TYPE: usize = 0xfa;
const KIND_VEHICLE: u8 = 2;
const KIND_PED: u8 = 3;
const ID_KIND: u32 = 0x3e_0000;
const ID_INDEX: u32 = 0x1_ffff;

/// Code the layout was read from, as it is in 1.0.2.1 (rva, bytes): the
/// ped's vehicle and its parts lookup (+0x4dd7510..+0x4dd758b), a getter of
/// the player global, and a reader of the vehicle type. Their rip-relative
/// operands pin the globals and offsets above; none is relocated.
const SIGNATURES: [(usize, &[u8]); 3] = [
    (
        0x4dd7510,
        &[
            0x48, 0x83, 0xec, 0x28, 0xe8, 0x27, 0x00, 0x00, 0x00, 0x48, 0x85, 0xc0, 0x74, 0x0f, 0xf6, 0x40, 0x10,
            0x20, 0x74, 0x09, 0x48, 0x8b, 0x80, 0x98, 0x08, 0x00, 0x00, 0xeb, 0x02, 0x31, 0xc0, 0x48, 0x83, 0xc4,
            0x28, 0xc3, 0xcc, 0xcc, 0xcc, 0xcc, 0xcc, 0xcc, 0xcc, 0xcc, 0xcc, 0xcc, 0xcc, 0xcc, 0x89, 0xc8, 0x25,
            0x00, 0x00, 0x3e, 0x00, 0x3d, 0x00, 0x00, 0x06, 0x00, 0x75, 0x3a, 0x81, 0xe1, 0xff, 0xff, 0x01, 0x00,
            0x0f, 0xaf, 0x0d, 0x71, 0x79, 0xde, 0x05, 0x48, 0x8b, 0x05, 0x76, 0x79, 0xde, 0x05, 0x83, 0xc1, 0x47,
            0x0f, 0xb7, 0x04, 0x48, 0x48, 0x3d, 0xff, 0xff, 0x00, 0x00, 0x74, 0x17, 0x48, 0x8b, 0x0d, 0x70, 0x79,
            0xde, 0x05, 0x48, 0x0f, 0xaf, 0x81, 0x78, 0x04, 0x00, 0x00, 0x48, 0x03, 0x81, 0x70, 0x04, 0x00, 0x00,
            0xc3, 0x31, 0xc0, 0xc3,
        ],
    ),
    (0x2ec830, &[0x48, 0x8b, 0x05, 0x01, 0xa6, 0x86, 0x0a, 0xc3]),
    (
        0x80ee3,
        &[
            0xe8, 0x28, 0x66, 0xd5, 0x04, 0x48, 0x85, 0xc0, 0x0f, 0x84, 0x86, 0x00, 0x00, 0x00, 0x0f, 0xb6, 0x80,
            0xfa, 0x00, 0x00, 0x00, 0x31, 0xff, 0x83, 0xf8, 0x06, 0x77, 0x7a, 0xb9, 0x62,
        ],
    ),
];

/// Reads title memory; false if some byte could not be read.
pub(super) trait Memory {
    fn read(&self, at: usize, buf: &mut [u8]) -> bool;

    fn u8_at(&self, at: usize) -> Option<u8> {
        let mut b = [0u8; 1];
        self.read(at, &mut b).then_some(b[0])
    }
    fn u16_at(&self, at: usize) -> Option<u16> {
        let mut b = [0u8; 2];
        self.read(at, &mut b).then(|| u16::from_le_bytes(b))
    }
    fn u32_at(&self, at: usize) -> Option<u32> {
        let mut b = [0u8; 4];
        self.read(at, &mut b).then(|| u32::from_le_bytes(b))
    }
    fn u64_at(&self, at: usize) -> Option<u64> {
        let mut b = [0u8; 8];
        self.read(at, &mut b).then(|| u64::from_le_bytes(b))
    }
}

/// The key map for a vehicle type ([`super::kbm::MODES`]). The ones we
/// have no name for go with what the title groups them with: 4 with the
/// cars (`0x1d >> type & 1`: 0, 2, 3, 4), 11 with the boats, 13 and 14
/// with the train (driven like a car, if at all).
pub(super) fn mode_of(vehicle_type: u8) -> Option<usize> {
    Some(match vehicle_type {
        0 | 2 | 3 | 4 | 12..=14 => 1, // car, quad bike, draft, rail
        7 | 8 => 2,                   // bike, bicycle
        9..=11 => 3,                  // boat, canoe, the third water one
        5 | 6 => 4,                   // helicopter, blimp
        1 => 5,                       // plane
        _ => return None,
    })
}

/// What one reading saw, raw (0 for what it did not get to).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Raw {
    pub ped: u64,
    pub ped_kind: u8,
    pub ped_id: u32,
    pub part: u64,
    pub flags: u8,
    pub vehicle: u64,
    pub vehicle_kind: u8,
    pub vehicle_id: u32,
    /// The vehicle's first word (its class table), as an rva when it lies
    /// in the image.
    pub vtable: u64,
    pub vehicle_type: u8,
}

/// The outcome of one reading: the map's index, or why there is none.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Seen {
    Mode(usize),
    Miss(&'static str),
}

/// A plausible pointer to an object: user space, 8-aligned.
pub(super) fn plausible(p: u64) -> bool {
    (0x1_0000..1 << 47).contains(&p) && p % 8 == 0
}

/// One reading of the player's state; `base` and `size` the image's.
pub(super) fn read(mem: &impl Memory, base: usize, size: usize) -> (Seen, Raw) {
    let mut raw = Raw::default();
    let seen = read_into(mem, base, size, &mut raw);
    (seen, raw)
}

fn read_into(mem: &impl Memory, base: usize, size: usize, raw: &mut Raw) -> Seen {
    use Seen::{Miss, Mode};
    let Some(ped) = mem.u64_at(base + PLAYER) else { return Miss("the player global cannot be read") };
    raw.ped = ped;
    if ped == 0 {
        return Miss("no player");
    }
    if !plausible(ped) {
        return Miss("the player pointer is not one");
    }
    let ped = ped as usize;
    let (Some(kind), Some(id)) = (mem.u8_at(ped + KIND), mem.u32_at(ped + ID)) else {
        return Miss("the player cannot be read");
    };
    (raw.ped_kind, raw.ped_id) = (kind, id);
    if kind != KIND_PED || id & ID_KIND != u32::from(KIND_PED) << 17 {
        return Miss("the player is not a ped");
    }
    // The part (+0x4dd7540).
    let (Some(stride), Some(table), Some(store)) =
        (mem.u32_at(base + STRIDE), mem.u64_at(base + TABLE), mem.u64_at(base + STORE))
    else {
        return Miss("the parts globals cannot be read");
    };
    if !plausible(table) || !plausible(store) {
        return Miss("no parts table");
    }
    let column = (id & ID_INDEX).wrapping_mul(stride).wrapping_add(COLUMN);
    let Some(slot) = mem.u16_at(table as usize + 2 * column as usize) else { return Miss("the parts table cannot be read") };
    if slot == 0xffff {
        return Miss("the player has no vehicle part");
    }
    let (Some(first), Some(each)) = (mem.u64_at(store as usize + STORE_BASE), mem.u64_at(store as usize + STORE_SIZE))
    else {
        return Miss("the parts store cannot be read");
    };
    if !(VEHICLE as u64 + 8..=1 << 20).contains(&each) {
        return Miss("the parts store's size is not one");
    }
    let part = u64::from(slot).wrapping_mul(each).wrapping_add(first);
    raw.part = part;
    if !plausible(part) {
        return Miss("the part pointer is not one");
    }
    let part = part as usize;
    let (Some(flags), Some(vehicle)) = (mem.u8_at(part + FLAGS), mem.u64_at(part + VEHICLE)) else {
        return Miss("the part cannot be read");
    };
    (raw.flags, raw.vehicle) = (flags, vehicle);
    if flags & IN_VEHICLE == 0 || vehicle == 0 {
        return Mode(0);
    }
    if !plausible(vehicle) {
        return Miss("the vehicle pointer is not one");
    }
    let vehicle = vehicle as usize;
    let (Some(kind), Some(id), Some(vtable), Some(vehicle_type)) = (
        mem.u8_at(vehicle + KIND),
        mem.u32_at(vehicle + ID),
        mem.u64_at(vehicle),
        mem.u8_at(vehicle + TYPE),
    ) else {
        return Miss("the vehicle cannot be read");
    };
    raw.vehicle_kind = kind;
    raw.vehicle_id = id;
    raw.vtable = match vtable.checked_sub(base as u64) {
        Some(rva) if rva < size as u64 => rva,
        _ => vtable,
    };
    raw.vehicle_type = vehicle_type;
    if kind != KIND_VEHICLE {
        return Miss("the vehicle is not one");
    }
    match mode_of(vehicle_type) {
        Some(mode) => Mode(mode),
        None => Miss("the vehicle type is not known"),
    }
}

/// Whether the image's code is the code the layout was read from.
pub(super) fn same_build(mem: &impl Memory, base: usize, size: usize) -> bool {
    SIGNATURES.iter().all(|&(rva, bytes)| {
        let mut now = vec![0u8; bytes.len()];
        rva + bytes.len() <= size && mem.read(base + rva, &mut now) && now == bytes
    })
}

/// Reads now and then, and says what changed.
pub(super) struct Detector {
    base: usize,
    size: usize,
    last: Option<(Seen, Raw)>,
}

impl Detector {
    /// The detector for the image at `base` of `size` bytes, if it is the
    /// build it knows.
    pub(super) fn new(mem: &impl Memory, base: usize, size: usize) -> Option<Detector> {
        if !same_build(mem, base, size) {
            tracing::warn!("vehicle detect off: the title's code is not 1.0.2.1's where it was read");
            return None;
        }
        tracing::info!("vehicle detect on: the key map follows the title's player (VICTORY_VEHICLE_DETECT=0 turns it off)");
        Some(Detector { base, size, last: None })
    }

    /// The map wanted now, if a reading says; logs each change.
    pub(super) fn step(&mut self, mem: &impl Memory) -> Option<usize> {
        let (seen, raw) = read(mem, self.base, self.size);
        // Logged when the outcome changes, or the vehicle does.
        let key = |s: &Seen, r: &Raw| (*s, r.vehicle, r.vehicle_type);
        if self.last.as_ref().is_none_or(|(s, r)| key(s, r) != key(&seen, &raw)) {
            let what = match seen {
                Seen::Mode(m) => super::kbm::MODES[m],
                Seen::Miss(why) => why,
            };
            tracing::info!(
                what,
                ped = format_args!("{:#x}", raw.ped),
                ped_kind = raw.ped_kind,
                ped_id = format_args!("{:#x}", raw.ped_id),
                part = format_args!("{:#x}", raw.part),
                flags = format_args!("{:#x}", raw.flags),
                vehicle = format_args!("{:#x}", raw.vehicle),
                vehicle_kind = raw.vehicle_kind,
                vehicle_id = format_args!("{:#x}", raw.vehicle_id),
                vtable = format_args!("{:#x}", raw.vtable),
                vehicle_type = raw.vehicle_type,
                "vehicle detect"
            );
        }
        self.last = Some((seen, raw));
        match seen {
            Seen::Mode(m) => Some(m),
            Seen::Miss(_) => None,
        }
    }
}

/// Whether it is wanted (`VICTORY_VEHICLE_DETECT`: on unless `0`/`off`).
pub(super) fn on() -> bool {
    std::env::var("VICTORY_VEHICLE_DETECT").map_or(true, |v| {
        let v = v.trim();
        !(v == "0" || v.eq_ignore_ascii_case("off"))
    })
}

/// The title's memory, through the safe copy.
#[cfg(windows)]
pub(super) struct Title;

#[cfg(windows)]
impl Memory for Title {
    fn read(&self, at: usize, buf: &mut [u8]) -> bool {
        crate::modules::vinput::glue::read_title_memory(at, buf)
    }
}

/// The title image's base and size, from its mapped headers.
#[cfg(windows)]
pub(super) fn image() -> Option<(usize, usize)> {
    let base = crate::runtime::main_image()?;
    let pe = Title.u32_at(base + 0x3c)? as usize;
    let size = Title.u32_at(base + pe + 0x50)? as usize;
    Some((base, size))
}

/// Memory for the tests of this module and [`super::weapon`].
#[cfg(test)]
pub(super) mod tests_support {
    use super::Memory;
    use std::collections::BTreeMap;

    /// Bytes at addresses; the rest cannot be read.
    #[derive(Default)]
    pub(in super::super) struct Fake(BTreeMap<usize, u8>);

    impl Fake {
        pub(in super::super) fn put(&mut self, at: usize, bytes: &[u8]) {
            for (i, &b) in bytes.iter().enumerate() {
                self.0.insert(at + i, b);
            }
        }
    }

    impl Memory for Fake {
        fn read(&self, at: usize, buf: &mut [u8]) -> bool {
            for (i, b) in buf.iter_mut().enumerate() {
                match self.0.get(&(at + i)) {
                    Some(&v) => *b = v,
                    None => return false,
                }
            }
            true
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use super::tests_support::Fake;

    const BASE: usize = 0x1_4000_0000;
    const SIZE: usize = 0xb06d000;
    const PED: usize = 0x2_0000_1000;
    const TAB: usize = 0x2_0010_0000;
    const STORE_AT: usize = 0x2_0020_0000;
    const PARTS: usize = 0x2_0030_0000;
    const CAR: usize = 0x2_0040_0000;

    /// A player with index 5 (stride 0x50), part slot 3 of 0x900 bytes.
    fn world(in_vehicle: bool, vehicle_type: u8) -> Fake {
        let mut m = Fake::default();
        m.put(BASE + PLAYER, &(PED as u64).to_le_bytes());
        m.put(PED + KIND, &[3]);
        m.put(PED + ID, &(0x6_0000u32 | 5).to_le_bytes());
        m.put(BASE + STRIDE, &0x50u32.to_le_bytes());
        m.put(BASE + TABLE, &(TAB as u64).to_le_bytes());
        m.put(BASE + STORE, &(STORE_AT as u64).to_le_bytes());
        m.put(TAB + 2 * (5 * 0x50 + 0x47), &3u16.to_le_bytes());
        m.put(STORE_AT + 0x470, &(PARTS as u64).to_le_bytes());
        m.put(STORE_AT + 0x478, &0x900u64.to_le_bytes());
        let part = PARTS + 3 * 0x900;
        m.put(part + FLAGS, &[if in_vehicle { 0x21 } else { 0x01 }]);
        m.put(part + VEHICLE, &(CAR as u64).to_le_bytes());
        m.put(CAR, &((BASE + 0x6200000) as u64).to_le_bytes());
        m.put(CAR + KIND, &[2]);
        m.put(CAR + ID, &(0x4_0000u32 | 9).to_le_bytes());
        m.put(CAR + TYPE, &[vehicle_type]);
        m
    }

    #[test]
    fn on_foot_and_in_each_kind_of_vehicle() {
        let (seen, raw) = read(&world(false, 9), BASE, SIZE);
        assert_eq!(seen, Seen::Mode(0));
        assert_eq!(raw.part, (PARTS + 3 * 0x900) as u64);
        for (t, want) in [(0, "CAR"), (1, "PLANE"), (5, "HELICOPTER"), (6, "HELICOPTER"), (7, "MOTORBIKE"), (9, "BOAT"), (10, "BOAT"), (12, "CAR")] {
            let (seen, raw) = read(&world(true, t), BASE, SIZE);
            assert_eq!(seen, Seen::Mode(super::super::kbm::MODES.iter().position(|&m| m == want).unwrap()), "type {t}");
            assert_eq!((raw.vehicle, raw.vtable, raw.vehicle_type), (CAR as u64, 0x6200000, t));
        }
    }

    #[test]
    fn bad_memory_is_a_miss_not_a_mode() {
        // Nothing readable.
        assert!(matches!(read(&Fake::default(), BASE, SIZE).0, Seen::Miss(_)));
        // No player yet.
        let mut m = world(true, 0);
        m.put(BASE + PLAYER, &0u64.to_le_bytes());
        assert_eq!(read(&m, BASE, SIZE).0, Seen::Miss("no player"));
        // Not a ped.
        let mut m = world(true, 0);
        m.put(PED + KIND, &[2]);
        assert_eq!(read(&m, BASE, SIZE).0, Seen::Miss("the player is not a ped"));
        // A vehicle pointer to nothing readable.
        let mut m = world(true, 0);
        m.put(PARTS + 3 * 0x900 + VEHICLE, &0x7_0000_0000u64.to_le_bytes());
        assert_eq!(read(&m, BASE, SIZE).0, Seen::Miss("the vehicle cannot be read"));
        // A vehicle that is not one, and a type out of range.
        let mut m = world(true, 0);
        m.put(CAR + KIND, &[4]);
        assert_eq!(read(&m, BASE, SIZE).0, Seen::Miss("the vehicle is not one"));
        assert_eq!(read(&world(true, 15), BASE, SIZE).0, Seen::Miss("the vehicle type is not known"));
        // An odd pointer is not followed.
        let mut m = world(true, 0);
        m.put(BASE + PLAYER, &((PED + 1) as u64).to_le_bytes());
        assert_eq!(read(&m, BASE, SIZE).0, Seen::Miss("the player pointer is not one"));
        // No part.
        let mut m = world(true, 0);
        m.put(TAB + 2 * (5 * 0x50 + 0x47), &0xffffu16.to_le_bytes());
        assert_eq!(read(&m, BASE, SIZE).0, Seen::Miss("the player has no vehicle part"));
    }

    #[test]
    fn every_type_has_a_map() {
        for t in 0..15 {
            assert!(mode_of(t).is_some(), "{t}");
        }
        assert_eq!(mode_of(0xff), None);
    }

    #[test]
    fn the_signatures_are_the_executables() {
        // The executable itself, if it is here (read only).
        use std::io::{Read, Seek, SeekFrom};
        let Ok(mut exe) = std::fs::File::open(r"E:\GTA 6\game_scarlett_master.exe") else { return };
        // .text: rva 0x1000 at file offset 0x400.
        for (rva, bytes) in SIGNATURES {
            let mut now = vec![0u8; bytes.len()];
            exe.seek(SeekFrom::Start((rva - 0x1000 + 0x400) as u64)).unwrap();
            exe.read_exact(&mut now).unwrap();
            assert_eq!(now, bytes, "{rva:#x}");
        }
    }

    #[test]
    fn a_different_build_is_left_alone() {
        let mut m = Fake::default();
        for (rva, bytes) in SIGNATURES {
            m.put(BASE + rva, bytes);
        }
        assert!(same_build(&m, BASE, SIZE));
        m.put(BASE + SIGNATURES[1].0, &[0x90]);
        assert!(!same_build(&m, BASE, SIZE));
    }
}
