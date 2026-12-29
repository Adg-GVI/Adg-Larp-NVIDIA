//! What is read of the title's radios, and what is asked of them (docs/topics/keep-station.md "In the title's code").
//!
//! What is read is copied out through the system, so that an object that is gone meanwhile costs a frame and not the game.

use std::ffi::c_char;

use larp_controls::host::os::read_memory;

/// A function of the title: where it starts, and its first bytes: whole instructions with nothing relative in them.
pub type Place = (usize, &'static [u8]);

/// `FUN_140ad8590(manager)`: the radio manager's update, the first call of the audio's update each frame. The radios' own
/// comes later in the same one, so what is asked after this counts at once.
pub const UPDATE: Place = (0xAD_8590, &[0x41, 0x57, 0x41, 0x56, 0x56, 0x57, 0x55, 0x53, 0x48, 0x83, 0xEC, 0x68]);
/// `FUN_140643e10(vehicle, drives, make)`: the vehicle's radio, if the player drives it.
const RADIO_OF: Place = (0x64_3E10, &[0x48, 0x83, 0xEC, 0x28, 0x48, 0x85, 0xC9, 0x75, 0x07]);
/// `FUN_145123680(vehicle)`: whether the vehicle has a radio.
const HAS_RADIO: Place = (0x512_3680, &[0x48, 0x83, 0xEC, 0x28, 0x48, 0x85, 0xC9, 0x74, 0x33]);
/// `FUN_1409c9040(manager, name)`: the station of a name. `Addons/spotify` hooks it, for its own: the same bytes as there.
const NAMED: Place = (0x9C_9040, &[0x56, 0x48, 0x83, 0xEC, 0x20, 0x81, 0xFA, 0x68, 0x35, 0xE2, 0xEB]);
/// `FUN_1414e4fc0(radio, request)`: what the wheel's own request ends in.
const SUBMIT: Place = (
    0x14E_4FC0,
    &[0x41, 0x57, 0x41, 0x56, 0x41, 0x55, 0x41, 0x54, 0x56, 0x57, 0x55, 0x53, 0x48, 0x81, 0xEC, 0x08, 0x01, 0x00, 0x00],
);
/// `FUN_1410fbf80(id, empty if missing)`: the title's text of an id, with a lock of its own.
const TEXT_OF: Place = (0x10F_BF80, &[0x48, 0x83, 0xEC, 0x28, 0x41, 0x89, 0xD0, 0x89, 0xCA]);

/// Every function that is hooked or called, and what it is.
pub const PLACES: [(&str, Place); 6] = [
    ("the radio manager's update", UPDATE),
    ("the radio of a vehicle", RADIO_OF),
    ("whether a vehicle has a radio", HAS_RADIO),
    ("the station of a name", NAMED),
    ("a request to a radio", SUBMIT),
    ("the text of a name", TEXT_OF),
];

/// The title's game clock in milliseconds, which every request is stamped with.
const CLOCK: usize = 0xABB_EF40;
/// The name the title takes for "any station".
pub const ANY: u32 = 0xEBE2_3568;
/// The station podcasts play on. After the last episode the title switches it off in the player's own name (script `gamemodes`).
pub const PODCASTS: u32 = 0x4854_8C26;
/// How much the wheel's requests count; the missions' as much, and the newer of two wins.
pub const PRIORITY: i32 = 8;

/// A vehicle's id.
const VEHICLE_ID: usize = 0x9C;
/// In a station: its number and its record; in the record its name and what the wheel does with it.
const NUMBER: usize = 0x08;
const RECORD: usize = 0x360;

/// The longest text that is read.
const LONGEST: usize = 64;

fn copy<const N: usize>(at: usize) -> Option<[u8; N]> {
    let mut out = [0; N];
    read_memory(at, &mut out).then_some(out)
}

fn part<const N: usize>(of: &[u8], at: usize) -> [u8; N] {
    std::array::from_fn(|i| of[at + i])
}

fn u32_in(of: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(part(of, at))
}

fn i32_in(of: &[u8], at: usize) -> i32 {
    i32::from_le_bytes(part(of, at))
}

fn usize_in(of: &[u8], at: usize) -> usize {
    usize::from_le_bytes(part(of, at))
}

/// The radio manager's part on the player.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Player {
    /// The vehicle they are in; 0: they are on foot.
    pub vehicle: usize,
    pub drives: bool,
    /// Whose requests their own picks are.
    pub owner: u32,
    /// A station the title would play in place of the one that is asked for; 0: none.
    pub stored: usize,
}

impl Player {
    pub fn at(manager: usize) -> Option<Player> {
        const FROM: usize = 0xF50;
        let b: [u8; 0xB0] = copy(manager.wrapping_add(FROM))?;
        Some(Player {
            vehicle: usize_in(&b, 0xF90 - FROM),
            drives: b[0xFFF - FROM] == 1,
            owner: u32_in(&b, 0xF54 - FROM),
            stored: usize_in(&b, 0xF68 - FROM),
        })
    }

    /// The id of their vehicle, which no other has while this one is there.
    pub fn vehicle_id(&self) -> Option<u32> {
        copy(self.vehicle.wrapping_add(VEHICLE_ID)).map(u32::from_le_bytes)
    }
}

/// A station.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Station {
    /// The hash of its name, the same in every session; the title's text of that id is what the player reads.
    pub name: u32,
    pub number: u16,
    /// The wheel does not show it, or shows it locked.
    pub away: bool,
}

impl Station {
    /// The station at an address; 0 is none.
    pub fn at(station: usize) -> Option<Station> {
        if station == 0 {
            return None;
        }
        let number = u16::from_le_bytes(copy(station.wrapping_add(NUMBER))?);
        let record = usize::from_le_bytes(copy(station.wrapping_add(RECORD))?);
        let b: [u8; 12] = copy(record)?;
        let flags = u32_in(&b, 1);
        Some(Station { name: u32_in(&b, 8), number, away: flags & 0x30 == 0x10 || flags & 0x0C == 0x04 })
    }
}

/// Who asked for what a radio goes by, and when (`at`: by the title's game clock, in milliseconds).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct By {
    pub at: u32,
    pub owner: u32,
    pub priority: i32,
}

/// A vehicle's radio.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Radio {
    /// The station it is on, and whether it is on.
    pub plays: usize,
    pub on: bool,
    /// The station asked for that counts now.
    pub station: usize,
    pub station_by: By,
    /// The same for its switch: 1 on, 2 off.
    pub switch: u32,
    pub switch_by: By,
}

impl Radio {
    pub fn at(radio: usize) -> Option<Radio> {
        const FROM: usize = 0x1C0;
        let b: [u8; 0x220] = copy(radio.wrapping_add(FROM))?;
        let by = |at: usize| By { at: u32_in(&b, at - FROM), owner: u32_in(&b, at + 4 - FROM), priority: i32_in(&b, at + 8 - FROM) };
        Some(Radio {
            plays: usize_in(&b, 0),
            on: b[0x3D7 - FROM] != 0,
            station: usize_in(&b, 0x1D0 - FROM),
            station_by: by(0x1D8),
            switch: u32_in(&b, 0x200 - FROM),
            switch_by: by(0x204),
        })
    }
}

/// One who asks something of a radio and has not taken it back.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Asks {
    /// Of its switch: 1 on, 2 off. (Of its station: nothing to go by, half an address.)
    pub what: u32,
    pub owner: u32,
    pub priority: i32,
}

/// All who ask for a station on `radio`, and all who want it on or off; those that count most come first.
pub fn asked(radio: usize) -> Option<[Vec<Asks>; 2]> {
    const FROM: usize = 0x294;
    let b: [u8; 0x2C] = copy(radio.wrapping_add(FROM))?;
    let queue = |at: usize, size: usize, owner: usize| -> Vec<Asks> {
        let (count, first) = (u32_in(&b, at - FROM), usize_in(&b, at + 4 - FROM));
        let read = |i: usize| {
            let e: [u8; 0x14] = copy(first.wrapping_add(i * size))?;
            Some(Asks { what: u32_in(&e, 0), owner: u32_in(&e, owner), priority: i32_in(&e, owner + 4) })
        };
        (0..count.min(16) as usize).map_while(read).collect()
    };
    Some([queue(0x294, 0x18, 0x0C), queue(0x2B4, 0x14, 0x08)])
}

/// What a request asks of the radio's switch.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Turn {
    On,
    Off,
    /// As whoever has it wants it.
    Leave,
}

/// A request to a radio, as the title's own functions build it.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Request {
    pub station: usize,
    none: [u64; 3],
    pub switch: [i32; 2],
    pub priority: i32,
    pub owner: u32,
    more: [i32; 2],
    flags: u8,
    rest: [u8; 7],
}

const _: () = assert!(size_of::<Request>() == 0x40);

impl Request {
    /// What the wheel asks for with `station` on it (0: none, the radio off), in the player's name.
    pub fn new(station: usize, turn: Turn, owner: u32) -> Request {
        let switch = match turn {
            Turn::On => 1,
            Turn::Off => 2,
            Turn::Leave => 0,
        };
        let more = if turn == Turn::Off { -1 } else { 0 };
        Request { station, none: [0; 3], switch: [switch; 2], priority: PRIORITY, owner, more: [more; 2], flags: 0x25, rest: [0; 7] }
    }
}

type RadioOf = extern "system" fn(usize, u8, u8) -> usize;
type HasRadio = extern "system" fn(usize) -> u8;
type Named = extern "system" fn(usize, u32) -> usize;
type Submit = extern "system" fn(usize, *const Request) -> u8;
type TextOf = extern "system" fn(u32, u8) -> *const c_char;

/// The title's functions that are called. All of them only on the thread that updates its audio, after its own update.
#[derive(Clone, Copy)]
pub struct Game {
    /// Where its game clock is.
    pub clock_at: usize,
    pub radio_of: RadioOf,
    pub has_radio: HasRadio,
    pub named: Named,
    pub submit: Submit,
    pub text_of: TextOf,
}

impl Game {
    /// # Safety
    /// The title is mapped at `base` and has the code of [`PLACES`].
    pub unsafe fn at(base: usize) -> Game {
        // SAFETY: the functions at these places have these signatures, and they stay as long as the process.
        unsafe {
            Game {
                clock_at: base + CLOCK,
                radio_of: std::mem::transmute::<usize, RadioOf>(base + RADIO_OF.0),
                has_radio: std::mem::transmute::<usize, HasRadio>(base + HAS_RADIO.0),
                named: std::mem::transmute::<usize, Named>(base + NAMED.0),
                submit: std::mem::transmute::<usize, Submit>(base + SUBMIT.0),
                text_of: std::mem::transmute::<usize, TextOf>(base + TEXT_OF.0),
            }
        }
    }

    /// The title's game clock now, in milliseconds.
    pub fn clock(&self) -> Option<u32> {
        copy(self.clock_at).map(u32::from_le_bytes)
    }

    /// The title's words for a station's name; empty: it has none, or none yet.
    pub fn words(&self, name: u32) -> String {
        words_at((self.text_of)(name, 1) as usize)
    }
}

/// The zero-ended text at `at`, in one line.
fn words_at(at: usize) -> String {
    let bytes: Vec<u8> = (0..LONGEST).map_while(|i| copy::<1>(at.wrapping_add(i))).map(|[b]| b).take_while(|b| *b != 0).collect();
    let text = String::from_utf8_lossy(&bytes);
    let text: String = text.chars().filter(|c| !c.is_control() && *c != char::REPLACEMENT_CHARACTER).collect();
    text.trim().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::made_up::{self, Block};

    fn bytes(r: &Request) -> [u8; 0x40] {
        made_up::copied(std::ptr::from_ref(r) as usize)
    }

    /// The bytes the wheel's three requests have, as its script and `FUN_141976f80` make them.
    #[test]
    fn a_request_is_the_wheels_byte_for_byte() {
        let mut on = [0u8; 0x40];
        on[..8].copy_from_slice(&0x1122_3344_5566_7788u64.to_le_bytes());
        (on[0x20], on[0x24], on[0x28]) = (1, 1, 8);
        on[0x2C..0x30].copy_from_slice(&0xA1B2_C3D4u32.to_le_bytes());
        on[0x38] = 0x25;
        assert_eq!(bytes(&Request::new(0x1122_3344_5566_7788, Turn::On, 0xA1B2_C3D4)), on);

        let mut off = [0u8; 0x40];
        (off[0x20], off[0x24], off[0x28], off[0x2C], off[0x38]) = (2, 2, 8, 9, 0x25);
        off[0x30..0x38].fill(0xFF);
        assert_eq!(bytes(&Request::new(0, Turn::Off, 9)), off);

        let left = Request::new(0x5000, Turn::Leave, 9);
        assert_eq!((left.station, left.switch, left.more, left.priority), (0x5000, [0, 0], [0, 0], PRIORITY));
    }

    #[test]
    fn a_manager_is_read_where_the_title_writes_it() {
        let m = Block::new(0x1100);
        m.u64(0xF90, 0x7_0000).u64(0xF98, 1).u64(0xF60, 2).u64(0xF68, 0x9_0000).u32(0xF54, 77).u32(0xF50, 3).u8(0xFFF, 1).u8(0xFFE, 9);
        assert_eq!(Player::at(m.at()), Some(Player { vehicle: 0x7_0000, drives: true, owner: 77, stored: 0x9_0000 }));
        m.u8(0xFFF, 0);
        assert!(!Player::at(m.at()).unwrap().drives);
        assert_eq!(Player::at(0), None);
    }

    #[test]
    fn a_station_is_read_with_what_the_wheel_does_with_it() {
        let (s, record) = (Block::new(0x400), Block::new(0x20));
        s.u32(0x08, 0xFFFF_001F).u64(0x360, record.at() as u64);
        record.u32(8, 0xABCD_0123);
        for (flags, away) in [(0x00, false), (0x10, true), (0x20, false), (0x30, false), (0x04, true), (0x08, false), (0x0C, false), (0x14, true)] {
            record.u32(1, flags).u32(8, 0xABCD_0123);
            assert_eq!(Station::at(s.at()), Some(Station { name: 0xABCD_0123, number: 31, away }), "{flags:#x}");
        }
        s.u64(0x360, 0);
        assert_eq!((Station::at(s.at()), Station::at(0)), (None, None));
    }

    #[test]
    fn a_radio_is_read_where_the_title_writes_it() {
        let r = Block::new(0x400);
        r.u64(0x1C0, 0x11).u64(0x1D0, 0x22).u32(0x1D8, 3).u32(0x1DC, 4).u32(0x1E0, 5).u32(0x200, 2).u32(0x204, 6).u32(0x208, 7);
        r.u32(0x20C, 10).u8(0x3D7, 1).u8(0x3DF, 1);
        let (station_by, switch_by) = (By { at: 3, owner: 4, priority: 5 }, By { at: 6, owner: 7, priority: 10 });
        assert_eq!(Radio::at(r.at()), Some(Radio { plays: 0x11, on: true, station: 0x22, station_by, switch: 2, switch_by }));
        assert_eq!(Radio::at(0), None);
    }

    /// Both queues, each with entries of its own size; a queue that is not there is empty, and one that cannot be is cut short.
    #[test]
    fn all_who_ask_are_found() {
        let (r, stations, switches) = (Block::new(0x400), Block::new(0x30), Block::new(0x28));
        r.u32(0x294, 2).u64(0x298, stations.at() as u64).u32(0x2B4, 2).u64(0x2B8, switches.at() as u64);
        stations.u64(0, 0x55).u32(0x0C, 1).u32(0x10, 8).u64(0x18, 0x66).u32(0x24, 2).u32(0x28, 4);
        switches.u32(0, 2).u32(0x08, 3).u32(0x0C, 10).u32(0x14, 1).u32(0x1C, 4).u32(0x20, 8);
        let asks = |what, owner, priority| Asks { what, owner, priority };
        assert_eq!(asked(r.at()), Some([vec![asks(0x55, 1, 8), asks(0x66, 2, 4)], vec![asks(2, 3, 10), asks(1, 4, 8)]]));
        r.u32(0x294, 0).u32(0x2B4, u32::MAX).u64(0x2B8, 0);
        assert_eq!(asked(r.at()), Some([vec![], vec![]]));
    }

    #[test]
    fn words_are_one_line_and_never_read_past_their_end() {
        let b = Block::new(0x80);
        assert_eq!((words_at(0), words_at(b.at())), (String::new(), String::new()));
        for (i, c) in b" Made\n Up\xFF\0after".iter().enumerate() {
            b.u8(i, *c);
        }
        assert_eq!(words_at(b.at()), "Made Up");
        for i in 0..0x80 {
            b.u8(i, b'a');
        }
        assert_eq!(words_at(b.at()).len(), LONGEST);
    }

    /// Every place is where the title's file has the code it is for.
    #[test]
    fn the_title_has_the_code_at_every_place() {
        let Some(exe) = larp_testkit::title() else {
            println!("skipped: no title here");
            return;
        };
        let exe = std::fs::read(exe).unwrap();
        let at = |at: usize| u32_in(&exe, at) as usize;
        let pe = at(0x3C);
        let (count, first) = (at(pe + 4) >> 16, pe + 24 + (at(pe + 20) & 0xFFFF));
        for (what, (rva, code)) in PLACES {
            let section = (0..count).map(|i| first + 40 * i).find(|s| (at(s + 12)..at(s + 12) + at(s + 16)).contains(&rva));
            let file = section.map(|s| at(s + 20) + rva - at(s + 12)).expect("in a section");
            assert_eq!(&exe[file..file + code.len()], code, "{what}: title+{rva:#x}");
        }
    }
}
