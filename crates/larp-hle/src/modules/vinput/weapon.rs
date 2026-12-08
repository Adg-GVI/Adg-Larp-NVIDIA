//! What the title's player holds, from its memory, for the left button
//! (C3ATTACK, [`super::kbm`] `Attack`): the title's pad has no one attack
//! button. Firing is RT (`INPUT_ATTACK`); unarmed and with a melee weapon
//! RT grapples (`INPUT_MELEE_GRAPPLE`, `..._AUTO_GRAB`) and the attack is X,
//! Square (`INPUT_MELEE_ATTACK`, tap light, hold heavy; B, read off the table
//! first, never attacked in the user's play: C3MELEEX): the control table
//! `data.rpf/data/control/common.rpf/3557263f88ce0394.zmt`, read as
//! (action, press mode, source) triples (docs/topics/controls.md "Left
//! button: attack").
//!
//! Read off the 1.0.2.1 executable (image base 0x140000000; rvas):
//!
//! - The ped's equipment part (+0x50e1520, given the ped's id): the same
//!   parts table as the vehicle's ([`super::vehicle`]), column [`COLUMN`];
//!   the part at `store[+0x190] + slot * store[+0x198]`.
//! - What a hand holds (+0x24ab371, in +0x24ab000, which reads both hands
//!   of a ped, the hands' index table at +0x670ec90 being 0, 1, 2, 3):
//!   `object = part[+0x88 + hand * 0x28]`; nothing there, or no
//!   `object[+0x20]`, or no `[object[+0x20]]+0x28`, is unarmed
//!   (`WEAPON_UNARMED`, the code's own fallback); else that pointer is the
//!   weapon's info, its name's hash at [`HASH`] (the title compares it with
//!   `WEAPON_UNARMED`'s, 0xa2719263, at +0x1466ca0).
//! - Melee or not: by the weapon's name, as the title's own weapon list
//!   names them (`packs.rpf/packs/base/data/weapons/weapon_metadata.rpf`,
//!   one folder a weapon): `weapon_unarmed` and `weapon_melee_*`. Any other
//!   weapon, and any reading that fails, is a gun: the left button stays RT,
//!   as it was before.
//!
//! The code it rests on is checked byte for byte first ([`SIGNATURES`]);
//! another build is left alone (the left button RT). Each change of what is
//! held is logged once with the raw values (`weapon in hand:` lines).

use super::vehicle::{plausible, Memory, ID, KIND, PLAYER, STORE, STRIDE, TABLE};

/// The equipment part's column of the parts table, and the store's fields.
const COLUMN: u32 = 0x19;
const STORE_BASE: usize = 0x190;
const STORE_SIZE: usize = 0x198;
/// The hands' objects: `part + HANDS + hand * HAND_SIZE`, hands 0 and 1.
const HANDS: usize = 0x88;
const HAND_SIZE: usize = 0x28;
const HELD: usize = 0x20;
const INFO: usize = 0x28;
pub(super) const HASH: usize = 0x20;
const KIND_PED: u8 = 3;
const ID_KIND: u32 = 0x3e_0000;
const ID_INDEX: u32 = 0x1_ffff;

/// The code the layout was read from (rva, bytes): the equipment part's
/// lookup (+0x50e1520..+0x50e156a), and the read of a hand's weapon hash
/// (+0x24ab371..+0x24ab393).
pub(super) const SIGNATURES: [(usize, &[u8]); 2] = [
    (
        0x50e1520,
        &[
            0x89, 0xc8, 0x25, 0x00, 0x00, 0x3e, 0x00, 0x3d, 0x00, 0x00, 0x06, 0x00, 0x75, 0x3a, 0x81, 0xe1, 0xff,
            0xff, 0x01, 0x00, 0x0f, 0xaf, 0x0d, 0x91, 0xd9, 0xad, 0x05, 0x48, 0x8b, 0x05, 0x96, 0xd9, 0xad, 0x05,
            0x83, 0xc1, 0x19, 0x0f, 0xb7, 0x04, 0x48, 0x48, 0x3d, 0xff, 0xff, 0x00, 0x00, 0x74, 0x17, 0x48, 0x8b,
            0x0d, 0x90, 0xd9, 0xad, 0x05, 0x48, 0x0f, 0xaf, 0x81, 0x98, 0x01, 0x00, 0x00, 0x48, 0x03, 0x81, 0x90,
            0x01, 0x00, 0x00, 0xc3, 0x31, 0xc0,
        ],
    ),
    (
        0x24ab371,
        &[
            0x48, 0x8b, 0x8c, 0xc5, 0x88, 0x00, 0x00, 0x00, 0x48, 0x85, 0xc9, 0x74, 0x33, 0x48, 0x8b, 0x41, 0x20,
            0x48, 0x85, 0xc0, 0x74, 0x2a, 0x48, 0x8b, 0x40, 0x28, 0x48, 0x85, 0xc0, 0x74, 0x21, 0x8b, 0x40, 0x20,
        ],
    ),
];

/// The title's hash of a name (joaat, lower case).
pub(super) const fn joaat(name: &str) -> u32 {
    let b = name.as_bytes();
    let mut h: u32 = 0;
    let mut i = 0;
    while i < b.len() {
        h = h.wrapping_add(b[i].to_ascii_lowercase() as u32);
        h = h.wrapping_add(h << 10);
        h ^= h >> 6;
        i += 1;
    }
    h = h.wrapping_add(h << 3);
    h ^= h >> 11;
    h.wrapping_add(h << 15)
}

/// `WEAPON_UNARMED`'s hash, as the title has it.
pub(super) const UNARMED: u32 = 0xa271_9263;

/// The player's weapons of the title's list (the animals', the vehicles' and
/// the causes of death are not held), for the log and for melee or not.
const NAMES: &[&str] = &[
    "weapon_unarmed",
    "weapon_melee_bat", "weapon_melee_baton", "weapon_melee_crowbar", "weapon_melee_hammer",
    "weapon_melee_knife", "weapon_melee_knife_folding", "weapon_melee_knife_spring", "weapon_melee_knuckle",
    "weapon_melee_machete", "weapon_melee_poolcue", "weapon_melee_sledgehammer",
    "weapon_autorifle_assault", "weapon_autorifle_battle", "weapon_autorifle_bullpup", "weapon_autorifle_carbine",
    "weapon_autorifle_special", "weapon_heavy_combatmg", "weapon_heavy_gpmg", "weapon_launched_compactgl",
    "weapon_launched_grenade", "weapon_launched_rpg", "weapon_launched_speargun", "weapon_pistol_civilian",
    "weapon_pistol_fiftycal", "weapon_pistol_military", "weapon_pistol_polymer", "weapon_pistol_service",
    "weapon_pistol_tactical", "weapon_proximity_mine", "weapon_revolver_civilian", "weapon_revolver_compact",
    "weapon_revolver_heavy", "weapon_revolver_long", "weapon_revolver_magnum", "weapon_shotgun_assault",
    "weapon_shotgun_auto", "weapon_shotgun_combat", "weapon_shotgun_double", "weapon_shotgun_pumpaction",
    "weapon_shotgun_sbs", "weapon_shotgun_semiauto", "weapon_smg_assault", "weapon_smg_combatpdw",
    "weapon_smg_compact", "weapon_smg_heavy", "weapon_smg_machine", "weapon_smg_micro", "weapon_smg_tactical",
    "weapon_sniper_country", "weapon_sniper_heavy", "weapon_sniper_hunter", "weapon_sniper_service",
    "weapon_special_flaregun", "weapon_special_stungun", "weapon_sports_american_football",
    "weapon_sports_basketball", "weapon_sports_fishingrod", "weapon_sports_flying_disc", "weapon_sports_golfclub",
    "weapon_sports_tennis_racket", "weapon_sports_volleyball", "weapon_tacrifle_carbine", "weapon_tacrifle_hunting",
    "weapon_tacrifle_marksman", "weapon_tacrifle_sporting", "weapon_thrown_bomb", "weapon_thrown_flashbang",
    "weapon_thrown_grenade", "weapon_thrown_item", "weapon_thrown_molotov", "weapon_tool_binoculars",
    "weapon_tool_camera", "weapon_tool_detector", "weapon_tool_flashlight", "weapon_tool_fuelcan",
];

/// A weapon's name, if it is one of [`NAMES`].
pub(super) fn name_of(hash: u32) -> Option<&'static str> {
    NAMES.iter().copied().find(|n| joaat(n) == hash)
}

/// What the player's hands hold, for the left button.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Hand {
    /// Nothing, or `WEAPON_UNARMED`.
    Unarmed,
    /// A `weapon_melee_*`.
    Melee(u32),
    /// Any other weapon.
    Gun(u32),
}

impl Hand {
    /// The left button attacks with the melee button (not RT).
    pub(super) fn melee(self) -> bool {
        matches!(self, Hand::Unarmed | Hand::Melee(_))
    }

    fn of(hash: u32) -> Hand {
        if hash == UNARMED || hash == 0 {
            return Hand::Unarmed;
        }
        match name_of(hash) {
            Some(n) if n.starts_with("weapon_melee_") => Hand::Melee(hash),
            _ => Hand::Gun(hash),
        }
    }
}

/// One reading: what the hands hold, or why there is no answer; and the
/// raw values (the part, each hand's hash, 0 for none).
pub(super) fn read(mem: &impl Memory, base: usize) -> (Result<Hand, &'static str>, u64, [u32; 2]) {
    let mut part_seen = 0;
    let mut hashes = [0u32; 2];
    let r = read_into(mem, base, &mut part_seen, &mut hashes);
    (r, part_seen, hashes)
}

fn read_into(mem: &impl Memory, base: usize, part_seen: &mut u64, hashes: &mut [u32; 2]) -> Result<Hand, &'static str> {
    let ped = mem.u64_at(base + PLAYER).ok_or("the player global cannot be read")?;
    if ped == 0 {
        return Err("no player");
    }
    if !plausible(ped) {
        return Err("the player pointer is not one");
    }
    let ped = ped as usize;
    let (Some(kind), Some(id)) = (mem.u8_at(ped + KIND), mem.u32_at(ped + ID)) else {
        return Err("the player cannot be read");
    };
    if kind != KIND_PED || id & ID_KIND != u32::from(KIND_PED) << 17 {
        return Err("the player is not a ped");
    }
    let (Some(stride), Some(table), Some(store)) =
        (mem.u32_at(base + STRIDE), mem.u64_at(base + TABLE), mem.u64_at(base + STORE))
    else {
        return Err("the parts globals cannot be read");
    };
    if !plausible(table) || !plausible(store) {
        return Err("no parts table");
    }
    let column = (id & ID_INDEX).wrapping_mul(stride).wrapping_add(COLUMN);
    let slot = mem.u16_at(table as usize + 2 * column as usize).ok_or("the parts table cannot be read")?;
    if slot == 0xffff {
        return Err("the player has no equipment part");
    }
    let (Some(first), Some(each)) = (mem.u64_at(store as usize + STORE_BASE), mem.u64_at(store as usize + STORE_SIZE))
    else {
        return Err("the parts store cannot be read");
    };
    if !((HANDS + 2 * HAND_SIZE) as u64..=1 << 20).contains(&each) {
        return Err("the parts store's size is not one");
    }
    let part = u64::from(slot).wrapping_mul(each).wrapping_add(first);
    *part_seen = part;
    if !plausible(part) {
        return Err("the part pointer is not one");
    }
    let mut hand = Hand::Unarmed;
    for (h, hash) in hashes.iter_mut().enumerate() {
        let object = mem.u64_at(part as usize + HANDS + h * HAND_SIZE).ok_or("the part cannot be read")?;
        let follow = |p: u64, at: usize| -> Result<u64, &'static str> {
            if p == 0 {
                return Ok(0);
            }
            if !plausible(p) {
                return Err("a hand's pointer is not one");
            }
            mem.u64_at(p as usize + at).ok_or("a hand cannot be read")
        };
        let held = follow(object, HELD)?;
        let info = follow(held, INFO)?;
        if info == 0 {
            continue;
        }
        if !plausible(info) {
            return Err("a weapon info pointer is not one");
        }
        *hash = mem.u32_at(info as usize + HASH).ok_or("a weapon info cannot be read")?;
        // A gun in either hand is a gun; else a melee weapon in either.
        hand = match (hand, Hand::of(*hash)) {
            (Hand::Gun(g), _) | (_, Hand::Gun(g)) => Hand::Gun(g),
            (Hand::Melee(m), _) | (_, Hand::Melee(m)) => Hand::Melee(m),
            _ => Hand::Unarmed,
        };
    }
    Ok(hand)
}

/// Whether the image's code is the code the layout was read from.
pub(super) fn same_build(mem: &impl Memory, base: usize, size: usize) -> bool {
    SIGNATURES.iter().all(|&(rva, bytes)| {
        let mut now = vec![0u8; bytes.len()];
        rva + bytes.len() <= size && mem.read(base + rva, &mut now) && now == bytes
    })
}

/// Reads now and then, and says what changed.
pub(super) struct Watcher {
    base: usize,
    last: Option<(Result<Hand, &'static str>, [u32; 2])>,
}

impl Watcher {
    /// The watcher for the image at `base` of `size` bytes, if it is the
    /// build it knows (and the vehicle's code is: the parts globals).
    pub(super) fn new(mem: &impl Memory, base: usize, size: usize) -> Option<Watcher> {
        if !same_build(mem, base, size) || !super::vehicle::same_build(mem, base, size) {
            tracing::warn!("weapon in hand: not read, the title's code is not 1.0.2.1's where it was read (the left button stays RT)");
            return None;
        }
        tracing::info!("weapon in hand: read (C3ATTACK: the left button attacks with the melee button unarmed or with a melee weapon, RT with any other)");
        Some(Watcher { base, last: None })
    }

    /// What the hands hold now (`None`: not known); logs each change.
    pub(super) fn step(&mut self, mem: &impl Memory) -> Option<Hand> {
        let (seen, part, hashes) = read(mem, self.base);
        if self.last.is_none_or(|(s, h)| (s, h) != (seen, hashes)) {
            let name = |h: u32| if h == 0 { "none" } else { name_of(h).unwrap_or("not in the list") };
            let what = match seen {
                Ok(Hand::Unarmed) => "unarmed",
                Ok(Hand::Melee(_)) => "a melee weapon",
                Ok(Hand::Gun(_)) => "a gun or other weapon",
                Err(why) => why,
            };
            tracing::info!(
                what,
                part = format_args!("{part:#x}"),
                hand0 = format_args!("{:#x}", hashes[0]),
                hand0_name = name(hashes[0]),
                hand1 = format_args!("{:#x}", hashes[1]),
                hand1_name = name(hashes[1]),
                left_button = match seen {
                    Ok(h) if h.melee() => "the melee button",
                    _ => "RT",
                },
                "weapon in hand"
            );
        }
        self.last = Some((seen, hashes));
        seen.ok()
    }
}

#[cfg(test)]
mod tests {
    use super::super::vehicle::tests_support::Fake;
    use super::*;

    const BASE: usize = 0x1_4000_0000;
    const SIZE: usize = 0xb06d000;
    const PED: usize = 0x2_0000_1000;
    const TAB: usize = 0x2_0010_0000;
    const STORE_AT: usize = 0x2_0020_0000;
    const PARTS: usize = 0x2_0030_0000;
    const OBJ: usize = 0x2_0050_0000;
    const HELD_AT: usize = 0x2_0051_0000;
    const INFO_AT: usize = 0x2_0052_0000;

    /// A player with index 5 (stride 0x50), equipment slot 2 of 0x400
    /// bytes, holding `hash` in hand 0 (0: nothing in the hand).
    fn world(hash: u32) -> Fake {
        let mut m = Fake::default();
        m.put(BASE + PLAYER, &(PED as u64).to_le_bytes());
        m.put(PED + KIND, &[3]);
        m.put(PED + ID, &(0x6_0000u32 | 5).to_le_bytes());
        m.put(BASE + STRIDE, &0x50u32.to_le_bytes());
        m.put(BASE + TABLE, &(TAB as u64).to_le_bytes());
        m.put(BASE + STORE, &(STORE_AT as u64).to_le_bytes());
        m.put(TAB + 2 * (5 * 0x50 + 0x19), &2u16.to_le_bytes());
        m.put(STORE_AT + 0x190, &(PARTS as u64).to_le_bytes());
        m.put(STORE_AT + 0x198, &0x400u64.to_le_bytes());
        let part = PARTS + 2 * 0x400;
        m.put(part + 0x88, &(if hash == 0 { 0 } else { OBJ as u64 }).to_le_bytes());
        m.put(part + 0x88 + 0x28, &0u64.to_le_bytes());
        m.put(OBJ + 0x20, &(HELD_AT as u64).to_le_bytes());
        m.put(HELD_AT + 0x28, &(INFO_AT as u64).to_le_bytes());
        m.put(INFO_AT + 0x20, &hash.to_le_bytes());
        m
    }

    #[test]
    fn the_hash_is_the_titles() {
        assert_eq!(joaat("WEAPON_UNARMED"), UNARMED);
        assert_eq!(joaat("weapon_unarmed"), UNARMED);
        // The title's input actions, as its control table has them.
        assert_eq!(joaat("INPUT_MELEE_ATTACK"), 0xb2f3_77e8);
        assert_eq!(joaat("INPUT_MELEE_GRAPPLE"), 0x2277_fae9);
    }

    #[test]
    fn unarmed_and_melee_weapons_attack_with_the_melee_button_and_guns_with_rt() {
        assert_eq!(read(&world(0), BASE).0, Ok(Hand::Unarmed));
        assert_eq!(read(&world(UNARMED), BASE).0, Ok(Hand::Unarmed));
        let bat = joaat("weapon_melee_bat");
        assert_eq!(read(&world(bat), BASE).0, Ok(Hand::Melee(bat)));
        let pistol = joaat("weapon_pistol_polymer");
        assert_eq!(read(&world(pistol), BASE).0, Ok(Hand::Gun(pistol)));
        // A weapon not in the list is a gun: the left button stays RT.
        assert_eq!(read(&world(0x1234_5678), BASE).0, Ok(Hand::Gun(0x1234_5678)));
        assert!(Hand::Unarmed.melee() && Hand::Melee(bat).melee() && !Hand::Gun(pistol).melee());
        let (_, part, hashes) = read(&world(pistol), BASE);
        assert_eq!((part, hashes), ((PARTS + 2 * 0x400) as u64, [pistol, 0]));
    }

    #[test]
    fn bad_memory_is_no_answer() {
        assert!(read(&Fake::default(), BASE).0.is_err());
        let mut m = world(UNARMED);
        m.put(TAB + 2 * (5 * 0x50 + 0x19), &0xffffu16.to_le_bytes());
        assert_eq!(read(&m, BASE).0, Err("the player has no equipment part"));
        let mut m = world(UNARMED);
        m.put(OBJ + 0x20, &((HELD_AT + 1) as u64).to_le_bytes());
        assert_eq!(read(&m, BASE).0, Err("a hand's pointer is not one"));
        let mut m = world(UNARMED);
        m.put(HELD_AT + 0x28, &0x7_0000_0000u64.to_le_bytes());
        assert_eq!(read(&m, BASE).0, Err("a weapon info cannot be read"));
    }

    #[test]
    fn the_signatures_are_the_executables() {
        use std::io::{Read, Seek, SeekFrom};
        let Ok(mut exe) = std::fs::File::open(r"E:\GTA 6\game_scarlett_master.exe") else { return };
        // .text: rva 0x1000 at file offset 0x400.
        for (rva, bytes) in SIGNATURES {
            let mut now = vec![0u8; bytes.len()];
            exe.seek(SeekFrom::Start((rva - 0x1000 + 0x400) as u64)).unwrap();
            exe.read_exact(&mut now).unwrap();
            assert_eq!(now, bytes, "{rva:#x}");
        }
        let _ = SIZE;
    }
}
