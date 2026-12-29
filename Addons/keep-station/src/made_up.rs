//! For the tests: a made-up title with a radio manager, vehicles and stations in memory laid out as the title's are, and
//! functions that do to them what the title's do, as far as this add-on needs it. Nothing in it is the game's.

use std::cmp::Reverse;
use std::ffi::c_char;

use crate::title::{ANY, Game, PRIORITY, Request};

/// In whose name the player's picks are asked for, and a mission's.
pub const OWNER: u32 = 500;
pub const MISSION: u32 = 900;

/// Memory, all zero at first. It stays for the rest of the test program: nothing says when it was looked at last.
#[derive(Clone, Copy)]
pub struct Block(usize);

impl Block {
    pub fn new(len: usize) -> Block {
        Block(Box::leak(vec![0u64; len.div_ceil(8)].into_boxed_slice()).as_mut_ptr() as usize)
    }

    pub fn at(self) -> usize {
        self.0
    }

    fn put(self, at: usize, bytes: &[u8]) -> Block {
        // SAFETY: inside the block (the tests' offsets), which only its own test uses.
        unsafe { std::ptr::copy_nonoverlapping(bytes.as_ptr(), (self.0 + at) as *mut u8, bytes.len()) };
        self
    }

    pub fn u8(self, at: usize, value: u8) -> Block {
        self.put(at, &[value])
    }

    pub fn u32(self, at: usize, value: u32) -> Block {
        self.put(at, &value.to_le_bytes())
    }

    pub fn u64(self, at: usize, value: u64) -> Block {
        self.put(at, &value.to_le_bytes())
    }

    fn get_u32(self, at: usize) -> u32 {
        u32::from_le_bytes(copied(self.0 + at))
    }

    fn get_u64(self, at: usize) -> u64 {
        u64::from_le_bytes(copied(self.0 + at))
    }
}

pub fn copied<const N: usize>(at: usize) -> [u8; N] {
    let mut out = [0; N];
    assert!(larp_controls::host::os::read_memory(at, &mut out), "nothing at {at:#x}");
    out
}

/// The name of a station by its number.
pub fn named(number: usize) -> u32 {
    if number == World::ANY { ANY } else { 0x1001 + number as u32 }
}

/// A radio's queues, of stations and of its switch: where the count is (the address of the entries comes after it), how
/// long an entry is, and where in it the time is. The owner and the priority follow the time.
const QUEUES: [(usize, usize, usize); 2] = [(0x294, 0x18, 0x08), (0x2B4, 0x14, 0x04)];
/// Behind what the add-on reads of a radio: where the title's game clock is, and how often [`submit`] was called.
const CLOCK: usize = 0x3E8;
const SUBMITTED: usize = 0x3F0;
/// What the game clock goes on by in a frame.
const FRAME_MS: u32 = 16;

/// What is asked, when, by whom, and how much it counts.
type Entry = (u64, u32, u32, i32);

fn queue(radio: Block, which: usize) -> Vec<Entry> {
    let (count, size, time) = QUEUES[which];
    let first = radio.get_u64(count + 4) as usize;
    let read = |i: usize| {
        let e = Block(first + i * size);
        let what = if which == 0 { e.get_u64(0) } else { u64::from(e.get_u32(0)) };
        (what, e.get_u32(time), e.get_u32(time + 4), e.get_u32(time + 8) as i32)
    };
    (0..radio.get_u32(count) as usize).map(read).collect()
}

fn put_queue(radio: Block, which: usize, entries: &[Entry]) {
    let (count, size, time) = QUEUES[which];
    let first = radio.get_u64(count + 4) as usize;
    for (i, &(what, when, owner, priority)) in entries.iter().enumerate() {
        let e = Block(first + i * size);
        if which == 0 {
            e.u64(0, what);
        } else {
            e.u32(0, what as u32);
        }
        e.u32(time, when).u32(time + 4, owner).u32(time + 8, priority as u32);
    }
    radio.u32(count, entries.len() as u32);
}

/// As the title does it: one entry an owner, the highest priority first, then the newest.
fn ask(radio: Block, which: usize, what: u64, owner: u32, priority: i32) {
    let now = Block(radio.get_u64(CLOCK) as usize).get_u32(0);
    let mut entries = queue(radio, which);
    entries.retain(|e| e.2 != owner);
    entries.insert(0, (what, now, owner, priority));
    entries.sort_by_key(|e| Reverse((e.3, e.1)));
    put_queue(radio, which, &entries);
}

extern "system" fn radio_of(vehicle: usize, drives: u8, make: u8) -> usize {
    assert_eq!((drives, make), (1, 0), "only the driver's, and none is made");
    Block(vehicle).get_u64(World::RADIO) as usize
}

extern "system" fn has_radio(vehicle: usize) -> u8 {
    Block(vehicle).get_u32(World::HAS_RADIO) as u8
}

extern "system" fn station_of(manager: usize, name: u32) -> usize {
    assert_ne!(name, ANY, "that would be any station");
    let stations = |i: u32| Block(manager).get_u64(0x40 + 8 * i as usize) as usize;
    let is = |station: &usize| Block(Block(*station).get_u64(0x360) as usize).get_u32(8) == name;
    (0..Block(manager).get_u32(0x840)).map(stations).find(is).unwrap_or(0)
}

extern "system" fn submit(radio: usize, request: *const Request) -> u8 {
    // SAFETY: the caller's own request, there until this returns.
    let r = unsafe { *request };
    let radio = Block(radio);
    assert_eq!(r.priority, PRIORITY);
    if r.station != 0 {
        ask(radio, 0, r.station as u64, r.owner, r.priority);
    }
    if r.switch[0] != 0 {
        ask(radio, 1, r.switch[0] as u64, r.owner, r.priority);
    }
    radio.u32(SUBMITTED, radio.get_u32(SUBMITTED) + 1);
    1
}

extern "system" fn text_of(name: u32, or_empty: u8) -> *const c_char {
    assert_eq!(or_empty, 1);
    let text = match name {
        0x1002 => c"Made-up one",
        0x1003 => c"Made-up two",
        _ => c"",
    };
    text.as_ptr()
}

/// The title: what it calls, its manager, and the vehicles there are.
pub struct World {
    pub game: Game,
    pub manager: Block,
    clock: Block,
    stations: Vec<Block>,
    cars: Vec<Block>,
}

impl World {
    /// In a vehicle: its radio, and whether it has one.
    pub const RADIO: usize = 0xA0;
    pub const HAS_RADIO: usize = 0xA8;
    /// A station the wheel does not show, and the one that stands for any.
    pub const AWAY: usize = 4;
    pub const ANY: usize = 5;

    pub fn made() -> World {
        let (manager, clock) = (Block::new(0x1100), Block::new(8));
        clock.u32(0, 100);
        manager.u32(0xF54, OWNER);
        let station = |number: usize| {
            let (station, record) = (Block::new(0x400), Block::new(0x20));
            station.u32(0x08, number as u32).u64(0x360, record.at() as u64);
            record.u32(1, if number == World::AWAY { 0x10 } else { 0 }).u32(8, named(number));
            manager.u64(0x40 + 8 * number, station.at() as u64);
            station
        };
        let stations: Vec<Block> = (0..=World::ANY).map(station).collect();
        manager.u32(0x840, stations.len() as u32);
        let game = Game { clock_at: clock.at(), radio_of, has_radio, named: station_of, submit, text_of };
        World { game, manager, clock, stations, cars: Vec::new() }
    }

    /// Where a station is.
    pub fn station(&self, number: usize) -> usize {
        self.stations[number].at()
    }

    /// That station is the one of the podcasts.
    pub fn podcasts(&self, number: usize) {
        Block(self.stations[number].get_u64(0x360) as usize).u32(8, crate::title::PODCASTS);
    }

    /// Another vehicle, its radio on and on that station.
    pub fn vehicle(&mut self, id: u32, station: usize) -> Block {
        let (car, radio) = (Block::new(0x100), Block::new(0x400));
        car.u32(0x9C, id).u64(World::RADIO, radio.at() as u64).u32(World::HAS_RADIO, 1);
        radio.u64(0x1C0, self.station(station) as u64).u8(0x3D7, 1).u64(CLOCK, self.clock.at() as u64);
        for (count, size, _) in QUEUES {
            radio.u64(count + 4, Block::new(8 * size).at() as u64);
        }
        self.cars.push(car);
        car
    }

    pub fn radio(car: Block) -> Block {
        Block(car.get_u64(World::RADIO) as usize)
    }

    /// The player drives `car`, or is on foot.
    pub fn drive(&self, car: Option<Block>) {
        self.manager.u64(0xF90, car.map_or(0, Block::at) as u64).u8(0xFFF, u8::from(car.is_some()));
    }

    pub fn next_frame(&self) {
        self.clock.u32(0, self.clock.get_u32(0) + FRAME_MS);
    }

    /// The title starts its game clock from 0 again.
    pub fn starts_over(&self) {
        self.clock.u32(0, 0);
    }

    /// The radios' own update: each goes by the first of its queues. One nobody switches is on.
    pub fn radios_update(&self) {
        for radio in self.cars.iter().map(|c| World::radio(*c)).filter(|r| r.at() != 0) {
            if let Some(&(station, at, owner, priority)) = queue(radio, 0).first() {
                radio.u64(0x1D0, station).u32(0x1D8, at).u32(0x1DC, owner).u32(0x1E0, priority as u32).u64(0x1C0, station);
            }
            let (switch, at, owner, priority) = queue(radio, 1).first().copied().unwrap_or((1, 0, 0, 0));
            radio.u32(0x200, switch as u32).u32(0x204, at).u32(0x208, owner).u32(0x20C, priority as u32);
            radio.u8(0x3D7, u8::from(switch == 1));
        }
    }

    /// From now on that radio is as the test sets it.
    pub fn stand_still(&mut self, car: Block) {
        self.cars.retain(|c| c.at() != car.at());
    }

    /// Someone asks `car`'s radio for a station, or none, and to be on (1) or off (2).
    pub fn ask(&self, car: Block, station: Option<usize>, switch: u32, owner: u32, priority: i32) {
        if let Some(station) = station {
            ask(World::radio(car), 0, self.station(station) as u64, owner, priority);
        }
        ask(World::radio(car), 1, u64::from(switch), owner, priority);
    }

    pub fn take_back(car: Block, owner: u32) {
        for which in 0..2 {
            let mut entries = queue(World::radio(car), which);
            entries.retain(|e| e.2 != owner);
            put_queue(World::radio(car), which, &entries);
        }
    }

    /// The player picks a station on the wheel, or the radio off.
    pub fn pick(&self, car: Block, station: usize) {
        self.ask(car, Some(station), 1, OWNER, PRIORITY);
    }

    pub fn off(&self, car: Block) {
        self.ask(car, None, 2, OWNER, PRIORITY);
    }

    /// The name of the station a radio is on, and whether it is on.
    pub fn plays(&self, radio: Block) -> (u32, bool) {
        let on = radio.get_u64(0x1C0) as usize;
        let number = self.stations.iter().position(|s| s.at() == on).expect("a station");
        (named(number), copied::<1>(radio.at() + 0x3D7) == [1])
    }

    /// How often the add-on asked that radio for something.
    pub fn asked(radio: Block) -> u32 {
        radio.get_u32(SUBMITTED)
    }
}
