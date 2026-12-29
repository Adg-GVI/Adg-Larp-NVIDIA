//! C3MENU3: Spotify's own station of the car radio (build 1.0.2.1), beside the game's, which stay as they are. The
//! title's own code makes it, from a record of ours without a single track: so it streams nothing and is silent, and the
//! title sorts it, saves it and frees it as it does its own. It is there from the start, hidden until Spotify can be used.
//! What was found where: docs/topics/spotify.md "The station" and "In the title".

use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicUsize, Ordering};

use crate::radio;
use crate::title::{COUNTS, Detour, PUSH8, addr, count, peek};

/// Its name in the game, joaat("RADIO_SPOTIFY"): the id of its text too. Never to change: saves and stored cars hold it.
pub const NAME: u32 = 0xBBE3_AF73;
/// The key of its picture, which no other has.
pub const PICTURE: u64 = 0x7701_C078_BBE3_AF73;
/// Its place on the wheel: after the game's last (23000), so before its first.
const ORDER: u32 = 24_000;

/// The record ours is copied from: a hidden station of the game's, without tracks.
const PATTERN: u32 = 0x6355_D3DA;
const PATTERN_FLAGS: u32 = 0xAAAA_A010;
const KIND: u8 = 0x10;
/// A record's flags, two bits each (1: yes): these say hidden.
const HIDDEN: u32 = 0x30;
const HIDDEN_YES: u32 = 0x10;
const LOCKED: u32 = 0xC;
const LOCKED_YES: u32 = 4;
/// A record: its flags, its name, its order, its genre, whether it always streams, how many lists of tracks.
const FLAGS_AT: usize = 1;
const NAME_AT: usize = 8;
const ORDER_AT: usize = 0xC;
const GENRE_AT: usize = 0x14;
const STREAMS_AT: usize = 0x34;
const LISTS_AT: usize = 0x3C;
const RECORD: usize = 0x50;

/// The stations' manager: the stations, how many, and whether they are to be sorted again.
const MANAGER: usize = 0xAB5_CDF8;
const TABLE_AT: usize = 0x40;
const COUNT_AT: usize = 0x840;
const SORT_AT: usize = 0x978;
/// The table has room for 256, and a number in it is one byte.
const ROOM: u32 = 250;
/// A station: its clock's number in the mixer, its record, its stream's place, and how loud it is (the title's own three
/// figures: over all radios, that by the setting, the loudest one).
const NUMBER_AT: usize = 8;
/// How many songs of the game's are on it: none by itself, but some missions put one on whatever station is on.
const SONGS_AT: usize = 0x14;
const RECORD_AT: usize = 0x360;
const SLOT_AT: usize = 0x61C;
const LOUD_AT: usize = 0x634;
const STATION: usize = 0x660;
/// A radio: its station, its state (2: plays), whether it is on, and its function that says whether it can be heard.
const RADIO_STATION_AT: usize = 0x1C0;
const RADIO_STATE_AT: usize = 0x38C;
const RADIO_ON_AT: usize = 0x3D7;
const RADIO_PLAYS: usize = 0x68;

/// "Any station", in place of a name.
const RANDOM: u32 = 0xEBE2_3568;

/// The title makes its stations from their list: once, before a script runs.
pub static FILL: Detour = Detour::new(0x198_4310, PUSH8);
/// What the wheel shows for a station's name: its text and its picture.
pub static ROW: Detour = Detour::relative(0x4C0_7E20, &[0x48, 0x8B, 0x05, 0xD1, 0x4F, 0xF5, 0x05], &[3]);
/// A station of a genre, for a vehicle or a place that has one.
pub static ANY: Detour = Detour::new(0x195_F6C0, &[0x41, 0x57, 0x41, 0x56, 0x56, 0x57, 0x55, 0x53, 0x48, 0x83, 0xEC, 0x38]);
/// An image of the UI takes the key of its picture: the texture is fetched, and the image is drawn once that is there.
pub static FETCH: Detour = Detour::new(0x13B_89A0, PUSH3);
/// How large the texture of a key is, 0 without one: the image's size, and one of size 0 is never drawn.
pub static MEASURE: Detour = Detour::new(0x15B_E960, &[0x56, 0x48, 0x83, 0xEC, 0x20]);
/// The station of a name.
pub static NAMED: Detour = Detour::new(0x9C_9040, &[0x56, 0x48, 0x83, 0xEC, 0x20, 0x81, 0xFA, 0x68, 0x35, 0xE2, 0xEB]);

/// push rsi, rdi, rbx; sub rsp, 0x20
const PUSH3: &[u8] = &[0x56, 0x57, 0x53, 0x48, 0x83, 0xEC, 0x20];

const ALLOCATE: usize = 0x4F9_7130;
const MAKE: usize = 0x198_4410;
const NEXT: usize = 0x243_3A50;
/// How loud a radio's own sound is, and the user's setting 1 (the music).
const VOLUME: usize = 0x245_C0A0;
const SETTING: usize = 0x53A_58C0;
/// The radio the player listens to: one of their own that is on, else their vehicle's; 0: none.
const LISTENS_TO: usize = 0x4FD_4560;

/// The functions called here, and how each begins.
pub const CALLED: [(usize, &[u8]); 6] = [
    (ALLOCATE, &[0xBA, 0x10, 0x00, 0x00, 0x00, 0xE9]),
    (MAKE, &[0x41, 0x56, 0x56, 0x57, 0x53, 0x48, 0x83, 0xEC, 0x38]),
    (NEXT, &[0x56, 0x48, 0x83, 0xEC, 0x20, 0x48, 0x89, 0xCE]),
    (VOLUME, &[0x41, 0x57, 0x41, 0x56, 0x41, 0x55, 0x41, 0x54, 0x56, 0x57, 0x53, 0x48, 0x83, 0xEC, 0x40]),
    (SETTING, &[0x89, 0xC8, 0x48, 0x8D, 0x15]),
    (LISTENS_TO, &[0x56, 0x48, 0x83, 0xEC, 0x20, 0x48, 0x89, 0xCE]),
];

/// Each hook with what it is for and ours in its place.
pub fn hooks() -> [(&'static str, &'static Detour, usize); 6] {
    [
        ("the stations", &FILL, fill as *const () as usize),
        ("a station's name and picture", &ROW, row as *const () as usize),
        ("a station of a genre", &ANY, any as *const () as usize),
        ("a station by its name", &NAMED, named as *const () as usize),
        ("the texture of an image", &FETCH, fetch as *const () as usize),
        ("the size of an image", &MEASURE, measure as *const () as usize),
    ]
}

/// Our record and the station made from it; 0: none yet.
static OURS: AtomicUsize = AtomicUsize::new(0);
static MADE: AtomicUsize = AtomicUsize::new(0);
/// The name of one of the game's on the wheel, and the key of its picture; 0: none yet.
static OTHER: AtomicU32 = AtomicU32::new(0);
static OTHERS_PICTURE: AtomicU64 = AtomicU64::new(0);
/// It is to be on the wheel.
static WANTED: AtomicBool = AtomicBool::new(false);
static FAILED: AtomicBool = AtomicBool::new(false);

/// Whether `station` is ours.
pub fn is(station: usize) -> bool {
    station != 0 && station == MADE.load(Ordering::Acquire)
}

/// A mission has put a song of the game's on our station: until it is over the station is the game's, and Spotify waits.
pub fn has_the_games_song() -> bool {
    match MADE.load(Ordering::Acquire) {
        0 => false,
        ours => peek::<u32>(ours + SONGS_AT).unwrap_or(0) != 0,
    }
}

/// The game has its stations, and ours could not be made.
pub fn failed() -> bool {
    FAILED.load(Ordering::Relaxed)
}

fn manager() -> Option<usize> {
    peek::<usize>(addr(MANAGER)).filter(|&m| m != 0)
}

/// The game's stations with their records, in the order of the wheel; empty before it has them.
fn table(manager: usize) -> Vec<(usize, usize)> {
    let count = peek::<u32>(manager + COUNT_AT).unwrap_or(0).min(256) as usize;
    let station = |i| peek::<usize>(manager + TABLE_AT + 8 * i).filter(|&s| s != 0);
    let with_record = |s| Some((s, peek::<usize>(s + RECORD_AT).filter(|&r| r != 0)?));
    (0..count).filter_map(station).filter_map(with_record).collect()
}

/// Each station's number, name, order and whether it is on the wheel, once the game has them.
pub fn all() -> Vec<(u16, u32, u32, bool)> {
    let of = |(station, record): (usize, usize)| {
        Some((peek(station + NUMBER_AT)?, peek(record + NAME_AT)?, peek(record + ORDER_AT)?, shown(record)?))
    };
    manager().map_or_else(Vec::new, |m| table(m).into_iter().filter_map(of).collect())
}

/// Whether the station of a record is on the wheel.
fn shown(record: usize) -> Option<bool> {
    let flags = peek::<u32>(record + FLAGS_AT)?;
    Some(flags & HIDDEN != HIDDEN_YES && flags & LOCKED != LOCKED_YES)
}

extern "C" fn fill(manager: usize, list: usize) {
    // SAFETY: the title's own call, handed on; then its table is filled and nobody uses it yet.
    let made = unsafe {
        let was: extern "C" fn(usize, usize) = std::mem::transmute(FILL.was());
        was(manager, list);
        add(manager)
    };
    match made {
        Ok(count) => tracing::info!("spotify: our station is made: {count} in the game's table, order {ORDER}"),
        Err(why) => {
            FAILED.store(true, Ordering::Relaxed);
            tracing::error!("spotify: no station of its own: {why}");
        }
    }
    put_on_wheel();
}

/// Puts our station at the end of the table, as the title's own code does with each of its own; how many there are then.
///
/// # Safety
/// `manager` is the title's, on the thread that has just filled its table.
unsafe fn add(manager: usize) -> Result<u32, String> {
    let count = peek::<u32>(manager + COUNT_AT).unwrap_or(0);
    if count == 0 || count > ROOM {
        return Err(format!("the game has {count}"));
    }
    let records: Vec<usize> = table(manager).into_iter().map(|(_, record)| record).collect();
    let name = |record: &usize| peek::<u32>(record + NAME_AT);
    if records.iter().any(|r| name(r) == Some(NAME)) {
        return Err("one has its name".into());
    }
    if let Some(other) = records.iter().filter(|&&r| shown(r) == Some(true)).find_map(name) {
        OTHER.store(other, Ordering::Release);
    }
    let pattern = records.iter().find(|r| name(r) == Some(PATTERN)).ok_or("the one it is made like is not there")?;
    let bytes = peek::<[u8; RECORD]>(*pattern).ok_or("the one it is made like cannot be read")?;
    let ours = match OURS.load(Ordering::Acquire) {
        0 => record(bytes)?,
        made => made,
    };
    // SAFETY: the title's allocator, which it frees a station with, and its constructor on that memory; the record is never
    // freed; the table has room.
    unsafe {
        let allocate: extern "C" fn(usize) -> usize = std::mem::transmute(addr(ALLOCATE));
        let make: extern "C" fn(usize, usize) -> usize = std::mem::transmute(addr(MAKE));
        let station = allocate(STATION);
        if station == 0 {
            return Err("no memory".into());
        }
        make(station, ours);
        ((manager + TABLE_AT + 8 * count as usize) as *mut usize).write(station);
        ((manager + COUNT_AT) as *mut u32).write(count + 1);
        MADE.store(station, Ordering::Release);
    }
    OURS.store(ours, Ordering::Release);
    Ok(count + 1)
}

/// Our record, hidden, from the bytes of the one it is made like.
fn record(mut bytes: [u8; RECORD]) -> Result<usize, String> {
    #[repr(C, align(16))]
    struct Record([u8; RECORD]);
    let at = |i: usize| u32::from_le_bytes(std::array::from_fn(|b| bytes[i + b]));
    if (bytes[0], at(FLAGS_AT), at(LISTS_AT)) != (KIND, PATTERN_FLAGS, 0) {
        return Err(format!("the one it is made like is another: {:#x} {:#x} {}", bytes[0], at(FLAGS_AT), at(LISTS_AT)));
    }
    // No genre: a vehicle that has a taste, or a shop, never finds it.
    for (at, value) in [(NAME_AT, NAME), (ORDER_AT, ORDER), (GENRE_AT, u32::MAX)] {
        bytes[at..at + 4].copy_from_slice(&value.to_le_bytes());
    }
    bytes[STREAMS_AT] = 0;
    // (The title writes into it: lock and hide are its flags.)
    Ok(Box::into_raw(Box::new(Record(bytes))) as usize)
}

/// On the wheel, or not; at once, as the title's scripts do it.
pub fn show(on: bool) {
    WANTED.store(on, Ordering::Relaxed);
    put_on_wheel();
}

fn put_on_wheel() {
    let (ours, on) = (OURS.load(Ordering::Acquire), WANTED.load(Ordering::Relaxed));
    let Some(flags) = peek::<u32>(ours + FLAGS_AT) else {
        return;
    };
    let new = flags & !HIDDEN | if on { 0 } else { HIDDEN_YES };
    if new == flags {
        return;
    }
    // SAFETY: our own record, in one line of the cache; the title's byte, which it looks at each frame.
    unsafe {
        ((ours + FLAGS_AT) as *mut u32).write_unaligned(new);
        if let Some(manager) = manager() {
            ((manager + SORT_AT) as *mut u8).write_volatile(1);
        }
    }
    tracing::info!("spotify: the station is {}", if on { "on the wheel" } else { "off the wheel" });
}

/// The row of the wheel's list for a station: its name, its text, its picture, 0.
extern "C" fn row(name: u32, out: *mut u32) {
    // SAFETY: the title's own call; it gives room for a row of its list.
    unsafe {
        let was: extern "C" fn(u32, *mut u32) = std::mem::transmute(ROW.was());
        if name == NAME && !out.is_null() {
            let mut theirs = [0u32; 6];
            was(other(), theirs.as_mut_ptr());
            OTHERS_PICTURE.store(u64::from(theirs[2]) | u64::from(theirs[3]) << 32, Ordering::Release);
            for (i, v) in [NAME, NAME, PICTURE as u32, (PICTURE >> 32) as u32, 0].into_iter().enumerate() {
                out.add(i).write_unaligned(v);
            }
            count(&COUNTS.rows);
            return;
        }
        was(name, out);
    }
}

/// What the title picked by chance, asked again where that is ours: nobody's radio is on Spotify unless somebody tuned it.
fn another(manager: usize, pick: impl Fn() -> usize) -> usize {
    for _ in 0..8 {
        let station = pick();
        if !is(station) {
            return station;
        }
        count(&COUNTS.passed);
    }
    // SAFETY: the title's own step to the next on the wheel.
    let next: extern "C" fn(usize, usize) -> usize = unsafe { std::mem::transmute(addr(NEXT)) };
    next(manager, MADE.load(Ordering::Acquire))
}

extern "C" fn any(manager: usize, genre: usize) -> usize {
    // SAFETY: the title's own call, handed on.
    let was: extern "C" fn(usize, usize) -> usize = unsafe { std::mem::transmute(ANY.was()) };
    another(manager, || was(manager, genre))
}

extern "C" fn named(manager: usize, name: u32) -> usize {
    // SAFETY: the title's own call, handed on.
    let was: extern "C" fn(usize, u32) -> usize = unsafe { std::mem::transmute(NAMED.was()) };
    if name == RANDOM { another(manager, || was(manager, name)) } else { was(manager, name) }
}

// ---- how loud

/// C3NIGHT: how loud Spotify is against the radio's own figure. Spotify's songs come at about -14 LUFS, the game's stations
/// are heard at -22 to -23 with the figure at 0.29 (measured in a car): this makes Spotify as loud (docs/topics/spotify.md "Loudness").
pub(crate) const SONG: f32 = 1.2;

/// How loud the player's radio was at the last look, and the setting (bits of an `f32`), for the log.
static WAS_LOUD: AtomicU32 = AtomicU32::new(0);
static WAS_SET: AtomicU32 = AtomicU32::new(0);
/// Whether a song of the game's was on our station at the last look, and how many there were.
static THEIRS: AtomicBool = AtomicBool::new(false);
static SONGS: AtomicU32 = AtomicU32::new(0);

/// How loud the music is to be for a radio's own loudness and the setting.
fn loudness(volume: f32, setting: f32) -> f32 {
    let l = volume * setting * SONG;
    if l.is_finite() { l.clamp(0.0, 1.0) } else { 0.0 }
}

/// Whether the player's radio is on our station, and how loud; on a thread that runs scripts.
pub fn look() {
    static LAST: AtomicU64 = AtomicU64::new(0);
    static SAID: AtomicU64 = AtomicU64::new(0);
    static SAW: AtomicU64 = AtomicU64::new(u64::MAX);
    let now = radio::clock();
    if MADE.load(Ordering::Acquire) == 0 || now - LAST.load(Ordering::Relaxed).min(now) < 5 {
        return;
    }
    LAST.store(now, Ordering::Relaxed);
    let Some(manager) = manager() else { return };
    let theirs = has_the_games_song();
    if THEIRS.swap(theirs, Ordering::Relaxed) != theirs {
        if theirs {
            SONGS.fetch_add(1, Ordering::Relaxed);
        }
        tracing::info!("spotify: a song of the game's {}", if theirs { "is on our station: Spotify waits" } else { "is over" });
    }
    let ours = WANTED.load(Ordering::Relaxed) && !theirs;
    // SAFETY: the title's functions as its own commands call them, on their thread; the radio is read before the title can
    // end it.
    let (on, plays, station, state, loud) = unsafe {
        let listens_to: extern "C" fn(usize) -> usize = std::mem::transmute(addr(LISTENS_TO));
        let radio = listens_to(manager);
        if radio == 0 {
            (false, false, 0, 0, None)
        } else {
            let on = ((radio + RADIO_ON_AT) as *const u8).read() != 0;
            let functions = (radio as *const usize).read();
            let plays: extern "C" fn(usize) -> u8 = std::mem::transmute(((functions + RADIO_PLAYS) as *const usize).read());
            let plays = on && plays(radio) != 0;
            let station = ((radio + RADIO_STATION_AT) as *const usize).read();
            let loud = (plays && ours && is(station)).then(|| {
                let volume: extern "C" fn(usize) -> f32 = std::mem::transmute(addr(VOLUME));
                let setting: extern "C" fn(u32) -> f32 = std::mem::transmute(addr(SETTING));
                (volume(radio), setting(1))
            });
            (on, plays, station, ((radio + RADIO_STATE_AT) as *const u32).read(), loud)
        }
    };
    let number = peek::<u16>(station + NUMBER_AT).unwrap_or(u16::MAX);
    let saw = u64::from(number)
        | u64::from(state & 0xFF) << 16
        | u64::from(on) << 24
        | u64::from(plays) << 25
        | u64::from(is(station)) << 26;
    if SAW.swap(saw, Ordering::Relaxed) != saw && SAID.fetch_add(1, Ordering::Relaxed) < 100 {
        let slot = peek::<i32>(station + SLOT_AT).unwrap_or(-1);
        tracing::info!(
            "spotify: the player's radio: on {on}, plays {plays}, ours {}, state {state}, slot {slot}, number {number}",
            is(station)
        );
    }
    if let Some((volume, setting)) = loud {
        WAS_LOUD.store(volume.to_bits(), Ordering::Relaxed);
        WAS_SET.store(setting.to_bits(), Ordering::Relaxed);
    } else {
        SINCE.store(0, Ordering::Relaxed);
    }
    radio::tuned(loud.map(|(volume, setting)| loudness(heard_at(volume, now), setting)));
}

/// Since when the player listens (ms); 0: not now.
static SINCE: AtomicU64 = AtomicU64::new(0);

/// A radio's figure in a car (every look of the play of 2026-12-27).
const IN_A_CAR: f32 = 0.29;

/// A radio's loudness, or that of a car's where the title never gave one within 3 s of listening: then it is not told where
/// we look, and music at the setting's loudness is better than none.
fn heard_at(volume: f32, now: u64) -> f32 {
    /// Whether there ever was one.
    static EVER: AtomicBool = AtomicBool::new(false);
    static SAID: AtomicBool = AtomicBool::new(false);
    if volume > 0.0 {
        EVER.store(true, Ordering::Relaxed);
    }
    let since = SINCE.compare_exchange(0, now, Ordering::Relaxed, Ordering::Relaxed).unwrap_or_else(|s| s);
    if EVER.load(Ordering::Relaxed) || since == 0 || now - since.min(now) < 3000 {
        return volume;
    }
    if !SAID.swap(true, Ordering::Relaxed) {
        tracing::warn!("spotify: the player's radio has no loudness ({volume}): the music goes by the setting alone");
    }
    IN_A_CAR
}

/// The figures behind the loudness, for the log: the radio's and the setting, and the title's own three of the station; and
/// how many songs of the game's it had.
pub fn figures() -> String {
    let f = |a: &AtomicU32| f32::from_bits(a.load(Ordering::Relaxed));
    let station = MADE.load(Ordering::Acquire);
    let own = peek::<[f32; 3]>(station + LOUD_AT).unwrap_or_default();
    let songs = SONGS.load(Ordering::Relaxed);
    let (loud, set) = (f(&WAS_LOUD), f(&WAS_SET));
    format!("radio {loud:.3} x {set:.3}, station {:.3} {:.3} {:.3}, {songs} of the game's songs", own[0], own[1], own[2])
}

/// Our name is in no block of the game's: it gets the one of a station of the game's, and then the text of our name, which
/// is ours ([`crate::title`]), is asked for.
/// The name of one of the game's stations on the wheel; 0: none yet.
pub fn other() -> u32 {
    OTHER.load(Ordering::Acquire)
}

/// No texture has our picture's key, and an image is drawn only once its texture is there and has a size: ours goes by the
/// texture of another station's picture. The image itself is then asked for by our key, and is ours ([`crate::title`]).
fn texture_of(key: u64) -> u64 {
    match OTHERS_PICTURE.load(Ordering::Acquire) {
        theirs if key == PICTURE && theirs != 0 => theirs,
        _ => key,
    }
}

extern "C" fn fetch(holder: usize, key: u64) -> u8 {
    // SAFETY: the title's own call, handed on; for our picture with a key of its own, which it also lets go by.
    unsafe {
        let was: extern "C" fn(usize, u64) -> u8 = std::mem::transmute(FETCH.was());
        was(holder, texture_of(key))
    }
}

extern "C" fn measure(size: *mut [f32; 2], key: u64) -> usize {
    // SAFETY: as above; it writes the size, both 0 without a texture.
    unsafe {
        let was: extern "C" fn(*mut [f32; 2], u64) -> usize = std::mem::transmute(MEASURE.was());
        let answer = was(size, texture_of(key));
        if key == PICTURE && size.read_unaligned() != [0.0; 2] {
            count(&COUNTS.pictures);
        }
        answer
    }
}

/// For tests: a game with three stations and a radio, in place of the title's functions that are hooked or called here.
#[cfg(test)]
pub mod made_up {
    use super::*;

    pub const LAST: u32 = 0xACBC_6409;
    const WKTT: u32 = 0x8AA1_5692;
    /// The block its name's text is in, and its picture.
    pub const BLOCK: u64 = 7;
    pub const LASTS_PICTURE: u64 = 0x1234_5678_9ABC_DEF0;
    /// What the radio's own sound and the setting are.
    pub const LOUD: f32 = 0.5;
    pub const SET: f32 = 0.8;
    static RADIO: AtomicUsize = AtomicUsize::new(0);
    static TURN: AtomicUsize = AtomicUsize::new(0);

    fn zeros(size: usize) -> usize {
        Box::leak(vec![0u64; size.div_ceil(8)].into_boxed_slice()).as_ptr() as usize
    }

    fn put<T>(at: usize, value: T) {
        // SAFETY: memory of this module's own.
        unsafe { (at as *mut T).write_unaligned(value) }
    }

    extern "C" fn allocate(size: usize) -> usize {
        assert_eq!(size, STATION);
        zeros(size)
    }

    extern "C" fn make(station: usize, record: usize) -> usize {
        put(station + NUMBER_AT, u16::MAX);
        put(station + RECORD_AT, record);
        put(station + SLOT_AT, -1i32);
        station
    }

    extern "C" fn fill(manager: usize, _: usize) {
        for (i, (name, order, flags)) in
            [(LAST, 23_000, 0xAAAA_A000u32), (WKTT, 22_000, 0xAAAA_A001), (PATTERN, 22_000, PATTERN_FLAGS)]
                .into_iter()
                .enumerate()
        {
            let record = zeros(RECORD);
            put(record, KIND);
            put(record + FLAGS_AT, flags);
            put(record + NAME_AT, name);
            put(record + ORDER_AT, order);
            put(manager + TABLE_AT + 8 * i, make(zeros(STATION), record));
            put(manager + COUNT_AT, i as u32 + 1);
        }
    }

    extern "C" fn row(name: u32, out: *mut u32) {
        if name == LAST {
            put(out as usize, [LAST, LAST]);
            put(out as usize + 8, LASTS_PICTURE);
        } else {
            put(out as usize + 4, 0xA4CB_4487u32);
        }
    }

    /// The text of an id, and the block it is in.
    extern "C" fn text(_: *mut u64, id: u32, _: u32, whose: *mut u64) -> usize {
        put(whose as usize, if id == LAST { BLOCK } else { u64::MAX });
        usize::from(id == LAST)
    }

    extern "C" fn fetch(holder: usize, key: u64) -> u8 {
        put(holder + 8, key);
        1
    }

    extern "C" fn measure(size: *mut [f32; 2], key: u64) -> usize {
        put(size as usize, if key == LASTS_PICTURE { [256.0f32, 192.0] } else { [0.0; 2] });
        0
    }

    /// Goes round the stations on the wheel, for want of chance.
    extern "C" fn pick(manager: usize, _: usize) -> usize {
        let on: Vec<usize> = table(manager)
            .into_iter()
            .filter(|(_, r)| peek::<u32>(r + FLAGS_AT).unwrap() & HIDDEN == 0)
            .map(|(s, _)| s)
            .collect();
        on[TURN.fetch_add(1, Ordering::Relaxed) % on.len()]
    }

    extern "C" fn by_name(manager: usize, name: u32) -> usize {
        if name == RANDOM { pick(manager, 0) } else { find(manager, name) }
    }

    fn find(manager: usize, name: u32) -> usize {
        table(manager).into_iter().find(|(_, r)| peek::<u32>(r + NAME_AT) == Some(name)).map_or(0, |(s, _)| s)
    }

    extern "C" fn yes(_: usize) -> u8 {
        1
    }
    extern "C" fn volume(radio: usize) -> f32 {
        assert_eq!(radio, RADIO.load(Ordering::Relaxed));
        LOUD
    }
    extern "C" fn setting(which: u32) -> f32 {
        assert_eq!(which, 1);
        SET
    }
    extern "C" fn listens_to(_: usize) -> usize {
        RADIO.load(Ordering::Relaxed)
    }

    /// Makes the functions in the image at `base` do that: behind the first instructions, which stand there, what they
    /// pushed is taken back and ours is jumped to.
    ///
    /// # Safety
    /// `base` is memory of the test's own with the heads in it.
    pub unsafe fn functions(base: usize) {
        const FOUR: &[u8] = &[0; 4];
        const POP_RSI: &[u8] = &[0x48, 0x83, 0xC4, 0x20, 0x5E];
        const POP3: &[u8] = &[0x48, 0x83, 0xC4, 0x20, 0x5B, 0x5F, 0x5E];
        const POP8: &[u8] = &[0x5B, 0x5D, 0x5F, 0x5E, 0x41, 0x5C, 0x41, 0x5D, 0x41, 0x5E, 0x41, 0x5F];
        let called = |rva: usize| rva + CALLED.iter().find(|c| c.0 == rva).unwrap().1.len();
        let hooked = |d: &Detour| d.at() - addr(0) + d.head().len();
        let all: [(usize, &[u8], usize); 13] = [
            (called(ALLOCATE), FOUR, allocate as *const () as usize),
            (called(MAKE), &[0x48, 0x83, 0xC4, 0x38, 0x5B, 0x5F, 0x5E, 0x41, 0x5E], make as *const () as usize),
            (called(NEXT), POP_RSI, pick as *const () as usize),
            (
                called(VOLUME),
                &[0x48, 0x83, 0xC4, 0x40, 0x5B, 0x5F, 0x5E, 0x41, 0x5C, 0x41, 0x5D, 0x41, 0x5E, 0x41, 0x5F],
                volume as *const () as usize,
            ),
            (called(SETTING), FOUR, setting as *const () as usize),
            (called(LISTENS_TO), POP_RSI, listens_to as *const () as usize),
            (hooked(&FILL), POP8, fill as *const () as usize),
            (hooked(&crate::title::TEXT), POP8, text as *const () as usize),
            (hooked(&ROW), &[], row as *const () as usize),
            (
                hooked(&ANY),
                &[0x48, 0x83, 0xC4, 0x38, 0x5B, 0x5D, 0x5F, 0x5E, 0x41, 0x5E, 0x41, 0x5F],
                pick as *const () as usize,
            ),
            (hooked(&NAMED), POP_RSI, by_name as *const () as usize),
            (hooked(&FETCH), POP3, fetch as *const () as usize),
            (hooked(&MEASURE), POP_RSI, measure as *const () as usize),
        ];
        for (rva, back, ours) in all {
            // mov rax, ours; jmp rax
            let code: Vec<u8> = [back, &[0x48, 0xB8], &ours.to_le_bytes(), &[0xFF, 0xE0]].concat();
            // SAFETY: by contract.
            unsafe { std::ptr::copy_nonoverlapping(code.as_ptr(), (base + rva) as *mut u8, code.len()) };
        }
    }

    /// The game fills its table, with the hooks in.
    pub fn starts() {
        let manager = zeros(0x1008);
        put(addr(MANAGER), manager);
        // SAFETY: the made-up function under our hook.
        let fill: extern "C" fn(usize, usize) = unsafe { std::mem::transmute(FILL.at()) };
        fill(manager, 0);
        let functions = zeros(0x100);
        put(functions + RADIO_PLAYS, yes as *const () as usize);
        let radio = zeros(0x400);
        put(radio, functions);
        put(radio + RADIO_ON_AT, 1u8);
        RADIO.store(radio, Ordering::Relaxed);
    }

    /// The player's radio goes to the station of a name.
    pub fn tune(name: u32) {
        // SAFETY: as above.
        let named: extern "C" fn(usize, u32) -> usize = unsafe { std::mem::transmute(NAMED.at()) };
        let station = named(manager().unwrap(), name);
        assert_ne!(station, 0, "{name:x}");
        put(RADIO.load(Ordering::Relaxed) + RADIO_STATION_AT, station);
    }

    /// A mission puts so many songs of the game's on our station.
    pub fn songs(count: u32) {
        put(MADE.load(Ordering::Relaxed) + SONGS_AT, count);
    }

    /// The names chance gives in ten tries each way.
    pub fn by_chance() -> Vec<u32> {
        let manager = manager().unwrap();
        // SAFETY: as above.
        let (any, named): (extern "C" fn(usize, usize) -> usize, extern "C" fn(usize, u32) -> usize) =
            unsafe { (std::mem::transmute(ANY.at()), std::mem::transmute(NAMED.at())) };
        let found = (0..10).flat_map(|_| [any(manager, 1), named(manager, RANDOM)]);
        found.map(|s| peek::<u32>(peek::<usize>(s + RECORD_AT).unwrap() + NAME_AT).unwrap()).collect()
    }

    /// What the wheel is given for a name.
    pub fn shown_as(name: u32) -> [u32; 5] {
        let mut out = [0; 5];
        // SAFETY: as above.
        let row: extern "C" fn(u32, *mut u32) = unsafe { std::mem::transmute(ROW.at()) };
        row(name, out.as_mut_ptr());
        out
    }

    /// Whether the wheel is given a text for an id, and the block it is given with it.
    pub fn text_of(id: u32) -> (bool, u64) {
        let (mut asked, mut whose) = (u64::MAX, u64::MAX);
        // SAFETY: as above.
        let text: extern "C" fn(*mut u64, u32, u32, *mut u64) -> usize =
            unsafe { std::mem::transmute(crate::title::TEXT.at()) };
        (text(&mut asked, id, 0, &mut whose) != 0, whose)
    }

    /// How large an image is, given the key of its picture.
    pub fn size_of(key: u64) -> [f32; 2] {
        let mut size = [1.0; 2];
        // SAFETY: as above.
        let measure: extern "C" fn(*mut [f32; 2], u64) -> usize = unsafe { std::mem::transmute(MEASURE.at()) };
        measure(&mut size, key);
        size
    }

    /// The key an image fetches its texture by, given that of its picture.
    pub fn fetched_by(key: u64) -> u64 {
        let holder = zeros(0x10);
        // SAFETY: as above.
        let fetch: extern "C" fn(usize, u64) -> u8 = unsafe { std::mem::transmute(FETCH.at()) };
        assert_eq!(fetch(holder, key), 1);
        peek(holder + 8).unwrap()
    }

    /// Whether the title was asked to sort its table since the last look.
    pub fn sorts() -> bool {
        let at = manager().unwrap() + SORT_AT;
        let sorts = peek::<u8>(at) == Some(1);
        put(at, 0u8);
        sorts
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The title's hash of a name.
    fn joaat(name: &str) -> u32 {
        let mut h = 0u32;
        for b in name.bytes() {
            h = h.wrapping_add(u32::from(b.to_ascii_lowercase()));
            h = h.wrapping_add(h << 10);
            h ^= h >> 6;
        }
        h = h.wrapping_add(h << 3);
        h ^= h >> 11;
        h.wrapping_add(h << 15)
    }

    #[test]
    fn its_names_are_the_titles_hashes_of_ours() {
        assert_eq!((joaat("RADIO_SPOTIFY"), joaat("random")), (NAME, RANDOM));
        assert_eq!(PICTURE as u32, NAME);
        assert!(![0, RANDOM, joaat("OFF"), PATTERN].contains(&NAME));
        let lines =
            ["LARP_SPOTIFY_ARTIST_1", "LARP_SPOTIFY_TITLE_1", "LARP_SPOTIFY_ARTIST_2", "LARP_SPOTIFY_TITLE_2"].map(joaat);
        assert_eq!(crate::title::LINE_IDS.as_flattened(), lines);
    }

    fn pattern() -> [u8; RECORD] {
        let mut b = [0u8; RECORD];
        b[0] = KIND;
        b[FLAGS_AT..FLAGS_AT + 4].copy_from_slice(&PATTERN_FLAGS.to_le_bytes());
        b[NAME_AT..NAME_AT + 4].copy_from_slice(&PATTERN.to_le_bytes());
        b[GENRE_AT..GENRE_AT + 4].copy_from_slice(&0x5228_6504u32.to_le_bytes());
        b[0x18] = 7;
        b
    }

    #[test]
    fn our_record_is_the_patterns_with_a_name_a_place_and_no_genre() {
        let ours = record(pattern()).unwrap();
        let at = |i| peek::<u32>(ours + i).unwrap();
        assert_eq!([at(NAME_AT), at(ORDER_AT), at(GENRE_AT), at(LISTS_AT)], [NAME, ORDER, u32::MAX, 0]);
        assert_eq!((at(FLAGS_AT), at(0x18), ours % 16), (PATTERN_FLAGS, 7, 0), "hidden, and the rest as it was");
        let mut other = pattern();
        other[LISTS_AT] = 1;
        assert!(record(other).unwrap_err().contains("another"), "one with tracks would play them");
    }

    #[test]
    fn it_is_as_loud_as_the_game_would_play_a_song() {
        // In a car the stations' figure is 0.29: 9 dB down from Spotify's own, where the game's are heard.
        assert!((20.0 * loudness(IN_A_CAR, 1.0).log10() + 9.2).abs() < 0.2, "{}", loudness(IN_A_CAR, 1.0));
        assert!((loudness(0.5, 0.5) - SONG / 4.0).abs() < 1e-6);
        assert_eq!((loudness(9.0, 1.0), loudness(-1.0, 1.0), loudness(f32::NAN, 1.0)), (1.0, 0.0, 0.0));
        assert_eq!((heard_at(0.0, 5000), heard_at(0.0, 7000)), (0.0, 0.0), "it may fade in");
        SINCE.store(0, Ordering::Relaxed);
        assert_eq!((heard_at(0.0, 20_000), heard_at(0.0, 22_000)), (0.0, 0.0), "each time anew");
        assert_eq!((heard_at(0.0, 23_000), heard_at(0.3, 23_010), heard_at(0.0, 40_000)), (IN_A_CAR, 0.3, 0.0));
    }
}
