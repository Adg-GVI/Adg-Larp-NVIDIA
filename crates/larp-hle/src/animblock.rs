//! C3CRASH: a character's animation records that nobody takes, and the memory they wrote over (docs/topics/chapter3-play.md "Records
//! that nobody takes").
//!
//! The title's animation passes what each update found (which clip plays, how far, how fast) in blocks of records. A block has its
//! bytes in use and its room as 16-bit numbers, and its records lie at the end of the room, the newest first. `FUN_144da2e30(block,
//! bytes)` makes room for one more: it counts in 32 bits and stores 16. A block is emptied when its records are taken, so it stays
//! small. One that is never emptied grows: the clean-up before each growth drops what is there twice, but not clips (type 0x1a). For
//! the clip with number 0x555 (1365 of them are 65,520 bytes) a room of 0x100e0 bytes is made and stored as 0xe0, and the record is
//! written 65,296 bytes before the block: over whatever lies there. The crash dumps of 2026-12-29 hold that record, number 0x555, in
//! memory of something else, and the title falls there seconds later, each time somewhere else.
//!
//! Here a block never grows so far: at [`MOST`] bytes all clips but the newest [`KEEP`] are taken out with the title's own function,
//! which gives back what they hold, and its own clean-up closes the gaps. If that is not enough the block is emptied, as its taker
//! would have.
//!
//! What fills one (c3crash3): `FUN_14504e610`, which takes a clip's marks over from other nodes of the animation, for two blocks in
//! turn. The same four marks came again and again, more with each update: from 341 records to 1,280 in half a second. Which
//! character it is, and why its nodes go round, is not known.
//!
//! `c3crash blocks` (each five seconds in which one was large): the times a block passed [`LARGE`] and came to [`MOST`], and what was
//! dropped. `past_title`: the times a block, with what was dropped from it since it was last empty, passed [`TITLE_MOST`]: there the
//! title would have written over other memory. The first full ones are described: their records and the code that writes them.
//! `LARP_ANIM_BLOCKS=0`: the title's own.

use std::fmt::Write as _;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU32, AtomicU64, AtomicUsize, Ordering::Acquire, Ordering::Relaxed, Ordering::Release};

/// The build these offsets are of (blake3 of the title's executable).
const BUILD: &str = "b99f876b74d4a77f03af5f878223b27bd647b5c35a79d5decd9f716504239e93";

/// Makes room for so many bytes (`FUN_144da2e30(block, bytes)`), and its three calls: for a record, and for all of another block's.
const GROW: usize = 0x4da_2e30;
const CALLS: [(&str, usize, [u8; 5]); 3] = [
    ("a record's room", 0x4da_2dab, [0xE8, 0x80, 0x00, 0x00, 0x00]),
    ("a copied block's room", 0x4fb_2182, [0xE8, 0xA9, 0x0C, 0xDF, 0xFF]),
    ("a moved block's room", 0x504_eae0, [0xE8, 0x4B, 0x43, 0xD5, 0xFF]),
];
/// Takes one record out: gives back what it holds and sets its type to 0 (`FUN_144e4e790(record)`).
const REMOVE: usize = 0x4e4_e790;
/// Drops the records of type 0 and what is there twice, but clips (`FUN_145296600(block)`).
const TIDY: usize = 0x529_6600;
/// Empties a block as after its records were taken (`FUN_144dd1b90(block)`).
const EMPTY: usize = 0x4dd_1b90;
/// How each begins, compared before anything is used.
const HEADS: [(usize, [u8; 16]); 4] = [
    (GROW, [0x41, 0x56, 0x56, 0x57, 0x55, 0x53, 0x48, 0x83, 0xEC, 0x20, 0x0F, 0xB7, 0x69, 0x26, 0x0F, 0xB7]),
    (REMOVE, [0x56, 0x48, 0x83, 0xEC, 0x20, 0x0F, 0xB7, 0x41, 0x0C, 0xA9, 0x00, 0x10, 0x00, 0x00, 0x75, 0x1A]),
    (TIDY, [0x55, 0x41, 0x57, 0x41, 0x56, 0x41, 0x55, 0x41, 0x54, 0x56, 0x57, 0x53, 0x48, 0x83, 0xEC, 0x18]),
    (EMPTY, [0x56, 0x57, 0x53, 0x48, 0x83, 0xEC, 0x20, 0x48, 0x89, 0xCE, 0x48, 0x8B, 0x09, 0xE8, 0x7E, 0x00]),
];

/// In a block: its room (a pointer), how many records, the bytes in use, the room's bytes, and flags over the last record's number.
const ROOM: usize = 0x8;
const COUNT: usize = 0x24;
const USED: usize = 0x26;
const CAP: usize = 0x28;
const LAST: usize = 0x2a;
/// In a record: its name, its number and flags, its bytes and its type.
const NAME: usize = 0x8;
const NUMBER: usize = 0xc;
const BYTES: usize = 0xe;
const TYPE: usize = 0xf;
/// The type of a clip that plays.
const CLIP: u8 = 0x1a;

/// The bytes a block may hold. A room is made at least 0x100 larger than the last, so it stays under 0x10000 too.
const MOST: u32 = 0xf000;
/// If a block still comes past this after its clips were taken out (another full one is added to it), it is emptied. A room for this
/// many bytes is under 0xff00.
const LAST_ROOM: u32 = 0xfe00;
/// The title's largest room that its 16 bits hold: rooms grow from 0x4fe0 by 0x100. Clip 1365 needs 0xfff0 bytes.
const TITLE_MOST: u32 = 0xffe0;
/// The number of a full block's last record: from here [`Cuts`] is asked. A block that is emptied starts at 1 again.
const FULL_AT: u16 = (MOST / 0x30) as u16;
/// The clips that stay when one is full: the newest, more than a character plays at once.
const KEEP: u32 = 64;
/// From here a block is counted: 341 clips.
const LARGE: u32 = 0x4000;
/// The full ones described in a run.
const TOLD: u32 = 4;

static BASE: AtomicUsize = AtomicUsize::new(0);
static IMAGE: AtomicUsize = AtomicUsize::new(0);
/// Blocks that passed [`LARGE`] and those that came to [`MOST`]; clips dropped, blocks emptied, and the most bytes seen: since the last line.
static LARGE_SEEN: AtomicU32 = AtomicU32::new(0);
static FULL_SEEN: AtomicU32 = AtomicU32::new(0);
static DROPPED: AtomicU64 = AtomicU64::new(0);
static EMPTIED: AtomicU32 = AtomicU32::new(0);
static TOP: AtomicU32 = AtomicU32::new(0);
/// The full ones since the start.
static FULL_ALL: AtomicU32 = AtomicU32::new(0);
/// See `past_title` above: since the last line, and since the start. Blocks that did not fit in [`LAST_ROOM`]: none.
static PAST: AtomicU32 = AtomicU32::new(0);
static PAST_ALL: AtomicU32 = AtomicU32::new(0);
static NO_ROOM: AtomicU32 = AtomicU32::new(0);
static CUTS: Mutex<Cuts> = Mutex::new(Cuts(Vec::new()));

/// The blocks that were cut and not emptied since: address, number of the last record then, bytes taken out.
struct Cuts(Vec<(usize, u16, u32)>);

impl Cuts {
    fn cut(&mut self, block: usize, number: u16, bytes: u32) {
        if let Some(c) = self.0.iter_mut().find(|c| c.0 == block) {
            *c = (block, number, c.2 + bytes);
            return;
        }
        // (A block that is gone leaves its line here: the oldest goes.)
        if self.0.len() == 32 {
            self.0.remove(0);
        }
        self.0.push((block, number, bytes));
    }
    /// Whether the title's block would need a room past [`TITLE_MOST`] now, `now` being the bytes ours comes to. Once for each filling.
    fn past(&mut self, block: usize, number: u16, now: u32) -> bool {
        let Some(i) = self.0.iter().position(|c| c.0 == block) else { return false };
        let (_, then, bytes) = self.0[i];
        // (A smaller number: it was emptied, and this is another filling.)
        let past = number > then && now + bytes > TITLE_MOST;
        if past || number <= then {
            self.0.remove(i);
        }
        past
    }
}

/// The title's three functions on a block, or a test's.
struct Title<R: Fn(usize), T: Fn(usize), E: Fn(usize)> {
    remove: R,
    tidy: T,
    empty: E,
}

/// What [`make_room`] did.
#[derive(Debug, Default, PartialEq)]
struct Made {
    dropped: u64,
    bytes: u32,
    emptied: bool,
}

/// # Safety
/// `at` is readable for a `T`.
unsafe fn read<T: Copy>(at: usize) -> T {
    // SAFETY: the caller's.
    unsafe { (at as *const T).read_unaligned() }
}

/// The addresses of a block's records, the newest first.
///
/// # Safety
/// `block` is a block of the title's, and no other thread changes it.
unsafe fn records(block: usize) -> Vec<usize> {
    // SAFETY: the block's own numbers say where its records lie.
    unsafe {
        let (room, count, used, cap): (usize, u16, u16, u16) = (read(block + ROOM), read(block + COUNT), read(block + USED), read(block + CAP));
        let end = room + usize::from(cap);
        let mut at = end - usize::from(used);
        let mut all = Vec::with_capacity(count.into());
        for _ in 0..count {
            let bytes: u8 = read(at + BYTES);
            // (A record has 16 bytes before what it says. Anything else is no list of records: nothing more is read.)
            if bytes < 0x10 || at + usize::from(bytes) > end {
                break;
            }
            all.push(at);
            at += usize::from(bytes);
        }
        all
    }
}

/// Makes room for `add` bytes in a block that would come past [`MOST`].
///
/// # Safety
/// As [`records`]; the functions of `title` are for such a block.
unsafe fn make_room<R: Fn(usize), T: Fn(usize), E: Fn(usize)>(title: &Title<R, T, E>, block: usize, add: u32) -> Made {
    let mut made = Made::default();
    let mut clips = 0;
    // SAFETY: the caller's; a removed record keeps its bytes, so the addresses stay good until the clean-up.
    unsafe {
        for at in records(block) {
            if read::<u8>(at + TYPE) == CLIP {
                clips += 1;
                if clips > KEEP {
                    made.bytes += u32::from(read::<u8>(at + BYTES));
                    (title.remove)(at);
                    made.dropped += 1;
                }
            }
        }
        (title.tidy)(block);
        if u32::from(read::<u16>(block + USED)) + add > LAST_ROOM {
            (title.empty)(block);
            made.emptied = true;
        }
    }
    made
}

/// In place of [`GROW`] at its three calls.
extern "system" fn grow(block: usize, add: u32) {
    let base = BASE.load(Acquire);
    // SAFETY: a block of the title's, on the thread that writes to it, as the title's function would find it.
    let (used, number) = unsafe { (u32::from(read::<u16>(block + USED)), read::<u16>(block + LAST) & 0xfff) };
    if used + add >= LARGE || number >= FULL_AT {
        large(base, block, used, add, number);
    }
    // SAFETY: the title's function at the place whose bytes were compared, with the arguments of its call.
    unsafe { std::mem::transmute::<usize, extern "system" fn(usize, u32)>(base + GROW)(block, add) }
}

#[cold]
fn large(base: usize, block: usize, used: u32, add: u32, number: u16) {
    let now = used + add;
    if number >= FULL_AT && CUTS.lock().is_ok_and(|mut c| c.past(block, number, now)) {
        PAST.fetch_add(1, Relaxed);
        PAST_ALL.fetch_add(1, Relaxed);
    }
    if now < LARGE {
        return;
    }
    TOP.fetch_max(now, Relaxed);
    if used < LARGE {
        LARGE_SEEN.fetch_add(1, Relaxed);
    }
    if now <= MOST {
        return;
    }
    FULL_SEEN.fetch_add(1, Relaxed);
    if FULL_ALL.fetch_add(1, Relaxed) < TOLD {
        describe(base, block);
    }
    let call = |at: usize| {
        // SAFETY: a function of the title's of one pointer, whose first bytes were compared.
        move |what: usize| unsafe { std::mem::transmute::<usize, extern "system" fn(usize)>(base + at)(what) }
    };
    let title = Title { remove: call(REMOVE), tidy: call(TIDY), empty: call(EMPTY) };
    // SAFETY: the title is about to change this block on this thread; it calls the same functions on it in the same place.
    let made = unsafe { make_room(&title, block, add) };
    DROPPED.fetch_add(made.dropped, Relaxed);
    EMPTIED.fetch_add(u32::from(made.emptied), Relaxed);
    // SAFETY: as in `grow`.
    NO_ROOM.fetch_add(u32::from(u32::from(unsafe { read::<u16>(block + USED) }) + add > LAST_ROOM), Relaxed);
    if !made.emptied
        && let Ok(mut cuts) = CUTS.lock()
    {
        cuts.cut(block, number, made.bytes);
    }
}

/// Says what is in a full block and who writes to it.
fn describe(base: usize, block: usize) {
    use windows_sys::Win32::System::Diagnostics::Debug::RtlCaptureStackBackTrace;
    let image = IMAGE.load(Relaxed);
    let title = |at: usize| (base..base + image).contains(&at).then(|| at - base);
    let mut frames = [std::ptr::null_mut(); 32];
    // SAFETY: room for that many addresses.
    let n = unsafe { RtlCaptureStackBackTrace(1, frames.len() as u32, frames.as_mut_ptr(), std::ptr::null_mut()) } as usize;
    let mut stack = String::new();
    for at in frames[..n].iter().filter_map(|&f| title(f as usize)) {
        let _ = write!(stack, " +{at:#x}");
    }
    let (mut kinds, mut clips, mut some) = ([0u32; 256], std::collections::BTreeMap::<(u32, usize), u32>::new(), String::new());
    // SAFETY: as in `grow`.
    let (count, flags) = unsafe {
        for at in records(block) {
            let kind: u8 = read(at + TYPE);
            kinds[usize::from(kind)] += 1;
            if kind == CLIP {
                *clips.entry((read(at + NAME), read(at + 0x28))).or_default() += 1;
                if kinds[usize::from(CLIP)] <= 6 {
                    let _ = write!(some, " {}:{:.4}/{:.3}", read::<u16>(at + NUMBER) & 0xfff, read::<f32>(at + 0x18), read::<f32>(at + 0x1c));
                }
            }
        }
        (read::<u16>(block + COUNT), read::<u16>(block + LAST))
    };
    let mut by_kind = String::new();
    for (kind, n) in kinds.iter().enumerate().filter(|k| *k.1 > 0) {
        let _ = write!(by_kind, " {kind:#x}:{n}");
    }
    let mut by_clip = String::new();
    for ((name, clip), n) in clips.iter().take(6) {
        let _ = write!(by_clip, " {name:08x}@{clip:#x}:{n}");
    }
    tracing::info!(
        "c3crash full block {block:#x}: records={count} flags={:#x} by_type={by_kind} marks={} ={by_clip}; newest (number:phase/rate){some}; written by{stack}",
        flags >> 12,
        clips.len(),
    );
}

fn line() {
    let [large, full, emptied, top, past] = [&LARGE_SEEN, &FULL_SEEN, &EMPTIED, &TOP, &PAST].map(|n| n.swap(0, Relaxed));
    let dropped = DROPPED.swap(0, Relaxed);
    if large + full + past > 0 {
        tracing::info!(
            "c3crash blocks: large={large} full={full} clips_dropped={dropped} emptied={emptied} past_title={past} most_bytes={top} full_all={} past_title_all={} check={}",
            FULL_ALL.load(Relaxed),
            PAST_ALL.load(Relaxed),
            if NO_ROOM.load(Relaxed) == 0 { "ok" } else { "no room" },
        );
    }
}

/// Places the three calls.
///
/// # Safety
/// `base` is the mapped title image of `size` bytes, and no title code runs yet.
pub unsafe fn install(blake3_hex: &str, base: usize, size: usize) {
    if blake3_hex != BUILD {
        tracing::warn!("title patch: another build of the title: its blocks of animation records stay as they are");
        return;
    }
    if std::env::var("LARP_ANIM_BLOCKS").is_ok_and(|v| v.trim() == "0") {
        tracing::info!("title patch: the blocks of animation records may outgrow their 16 bits, as the title has it (LARP_ANIM_BLOCKS=0)");
        return;
    }
    for (at, head) in HEADS {
        // SAFETY: in the image.
        if unsafe { read::<[u8; 16]>(base + at) } != head {
            tracing::warn!("title patch: other code at title+{at:#x}: the blocks of animation records stay the title's");
            return;
        }
    }
    IMAGE.store(size, Relaxed);
    BASE.store(base, Release);
    for (what, at, call) in CALLS {
        // SAFETY: the call's bytes are compared; the hook has the signature of the function it named and lives as long as the
        // process; no title code runs yet.
        if let Err(e) = unsafe { larp_loader::call_site(base + at, &call, grow as *const () as usize) } {
            tracing::warn!("title patch: {what} at title+{at:#x} not placed: {e}; it stays the title's");
        }
    }
    tracing::info!(
        "title patch: a block of animation records holds {MOST:#x} bytes at most; past 0xffff the title writes over other memory (title+{GROW:#x}; LARP_ANIM_BLOCKS=0: its own)"
    );
    larp_gpu::threadset::each_step(line);
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    #[test]
    fn the_calls_name_the_function() {
        for (what, at, call) in CALLS {
            let to = (at + 5).wrapping_add_signed(i32::from_le_bytes(call[1..].try_into().unwrap()) as isize);
            assert_eq!((call[0], to), (0xE8, GROW), "{what}");
        }
    }

    /// The title's own block, with its rules for room (`FUN_144da2d90`, `FUN_144da2e30`), in memory of a test.
    struct Block {
        head: Box<[u8; 0x30]>,
        room: RefCell<Vec<u8>>,
        released: RefCell<Vec<u16>>,
        lost: bool,
        cuts: Cuts,
        past: Vec<u16>,
    }

    impl Block {
        fn new() -> Self {
            Block {
                head: Box::new([0; 0x30]),
                room: Vec::new().into(),
                released: Vec::new().into(),
                lost: false,
                cuts: Cuts(Vec::new()),
                past: Vec::new(),
            }
        }
        fn at(&self) -> usize {
            self.head.as_ptr() as usize
        }
        fn get(&self, at: usize) -> u16 {
            u16::from_le_bytes([self.head[at], self.head[at + 1]])
        }
        fn set(&mut self, at: usize, v: u16) {
            self.head[at..at + 2].copy_from_slice(&v.to_le_bytes());
        }
        fn put(&mut self, room: Vec<u8>) {
            let at = room.as_ptr() as u64;
            self.head[ROOM..ROOM + 8].copy_from_slice(&at.to_le_bytes());
            self.room = room.into();
        }
        /// The bytes of the live records, tightly packed at the end of a new room.
        fn tidy(&mut self) {
            // SAFETY: the test's own block.
            let all = unsafe { records(self.at()) };
            let mut live = Vec::new();
            let mut n = 0;
            for at in all {
                let (bytes, kind): (u8, u8) = unsafe { (read(at + BYTES), read(at + TYPE)) };
                if kind != 0 {
                    live.extend_from_slice(unsafe { std::slice::from_raw_parts(at as *const u8, bytes.into()) });
                    n += 1;
                }
            }
            if live.len() == usize::from(self.get(USED)) {
                return;
            }
            let cap = (live.len() & !0xff) + 0x100;
            let mut room = vec![0; cap - live.len()];
            room.extend_from_slice(&live);
            self.put(room);
            self.set(COUNT, n);
            self.set(USED, live.len() as u16);
            self.set(CAP, cap as u16);
        }
        /// `FUN_144da2fa0`: twice the room, later 0x100 more, in the sizes of the title's small blocks (`FUN_144da2fe0`).
        fn size(cap: u32, needed: u32) -> u32 {
            const SIZES: [u32; 27] = [
                0x8, 0x10, 0x20, 0x30, 0x38, 0x40, 0x50, 0x60, 0x80, 0xc0, 0x100, 0x1a0, 0x200, 0x260, 0x300, 0x400, 0x520, 0x660, 0x800,
                0xa30, 0xc00, 0x1000, 0x1800, 0x2000, 0x3000, 0x4000, 0x4fe0,
            ];
            let more = match cap {
                0 => 0x100,
                1..0x400 => cap * 2,
                _ => cap + 0x100,
            };
            let least = more.max(needed);
            SIZES.into_iter().find(|&s| least <= s).unwrap_or(least)
        }
        fn grow(&mut self, add: u32) {
            let (mut used, mut cap) = (u32::from(self.get(USED)), u32::from(self.get(CAP)));
            if used + add > cap && self.get(COUNT) > 0x40 {
                self.tidy();
                (used, cap) = (u32::from(self.get(USED)), u32::from(self.get(CAP)));
            }
            if used + add > cap {
                let new = Self::size(cap, used + add);
                let mut room = vec![0; (new - used) as usize];
                let old = self.room.borrow();
                room.extend_from_slice(&old[old.len() - used as usize..]);
                drop(old);
                self.put(room);
                self.set(CAP, new as u16);
                self.lost |= new > 0xffff;
            }
            self.lost |= used + add > 0xffff;
            self.set(USED, (used + add) as u16);
        }
        fn push(&mut self, kind: u8, bytes: u8, guard: bool) {
            let add = u32::from(bytes);
            let number = self.get(LAST);
            if guard && number >= FULL_AT && self.cuts.past(1, number, u32::from(self.get(USED)) + add) {
                self.past.push(number + 1);
            }
            if guard && u32::from(self.get(USED)) + add > MOST {
                let me = RefCell::new(self);
                let at = me.borrow().at();
                let title = Title {
                    remove: |r: usize| unsafe {
                        me.borrow().released.borrow_mut().push(read::<u16>(r + NUMBER));
                        ((r + TYPE) as *mut u8).write(0);
                    },
                    tidy: |_| me.borrow_mut().tidy(),
                    empty: |_| {
                        let mut b = me.borrow_mut();
                        b.set(COUNT, 0);
                        b.set(USED, 0);
                    },
                };
                // SAFETY: the test's own block and functions.
                let made = unsafe { make_room(&title, at, add) };
                let me = me.into_inner();
                if !made.emptied {
                    me.cuts.cut(1, number, made.bytes);
                }
                me.append(kind, bytes);
            } else {
                self.append(kind, bytes);
            }
        }
        fn append(&mut self, kind: u8, bytes: u8) {
            self.grow(bytes.into());
            if self.lost {
                return;
            }
            let number = (self.get(LAST) + 1) & 0xfff;
            self.set(LAST, number);
            self.set(COUNT, self.get(COUNT) + 1);
            let at = usize::from(self.get(CAP) - self.get(USED));
            let mut room = self.room.borrow_mut();
            room[at + NUMBER..at + NUMBER + 2].copy_from_slice(&number.to_le_bytes());
            room[at + BYTES] = bytes;
            room[at + TYPE] = kind;
        }
        fn numbers(&self) -> Vec<u16> {
            // SAFETY: the test's own block.
            unsafe { records(self.at()).iter().map(|&at| read(at + NUMBER)).collect() }
        }
    }

    /// The title alone loses its place at record 1365 of a block that nobody empties, the number in every crash dump.
    #[test]
    fn the_title_s_own_rules_lose_the_1365th_record() {
        let mut block = Block::new();
        while !block.lost {
            block.push(CLIP, 0x30, false);
        }
        assert_eq!(block.get(LAST), 0x554, "the last one that found its place");
    }

    #[test]
    fn a_block_that_nobody_empties_keeps_its_newest_clips() {
        let mut block = Block::new();
        for n in 1..=4000u16 {
            block.push(CLIP, 0x30, true);
            assert!(!block.lost, "record {n}");
            let now = block.numbers();
            assert_eq!(now[0], n, "the newest is first");
            assert_eq!(now.len(), usize::from(block.get(COUNT)));
            assert!(now.len() >= usize::from(n).min(KEEP as usize), "the newest are there");
            assert!(now.windows(2).all(|w| w[0] == w[1] + 1), "in order and without a gap");
        }
        // Each one that is gone was given back, once.
        let (mut gone, here) = (block.released.borrow().clone(), block.numbers().len());
        gone.sort_unstable();
        assert_eq!(gone, (1..=4000 - here as u16).collect::<Vec<_>>());
        assert_eq!(block.past[0], 0x555, "and the count names the record the title would have written over other memory");
    }

    /// A block that the title empties in time is no save of ours, however often it was full.
    #[test]
    fn a_block_emptied_in_time_is_not_counted() {
        let mut block = Block::new();
        for _ in 0..5 {
            for _ in 0..1364 {
                block.push(CLIP, 0x30, true);
            }
            for at in [COUNT, USED, LAST] {
                block.set(at, 0);
            }
        }
        assert_eq!(block.past, []);
        for _ in 0..1365 {
            block.push(CLIP, 0x30, true);
        }
        assert_eq!(block.past, [0x555]);
    }

    /// A full block added to one that was cut: the clips stay, nothing is emptied.
    #[test]
    fn a_full_block_added_to_a_cut_one_has_room() {
        assert!(KEEP * 0x30 + MOST <= LAST_ROOM && LAST_ROOM + 0x100 <= 0xffff);
    }

    /// Records of another type are not dropped one by one; when they alone fill a block it is emptied.
    #[test]
    fn a_block_full_of_other_records_is_emptied() {
        let mut block = Block::new();
        for n in 1..=4000u16 {
            block.push(0x04, 0x14, true);
            assert!(!block.lost, "record {n}");
        }
        assert!(block.released.borrow().is_empty());
        assert!(block.get(COUNT) > 0 && u32::from(block.get(USED)) <= LAST_ROOM);
    }
}
