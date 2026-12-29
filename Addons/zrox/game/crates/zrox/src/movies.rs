//! Ends the game's play-once Bink movies (the logos and intros) before the world first shows, from
//! inside the game, so it works under any runtime that starts it.
//!
//! The game calls the Bink DLL through its import slots (`call [rip+slot]`, read again at every
//! call). [`install`] writes a wrapper into nine of them: the calls a player loop makes on an open
//! movie (`BinkWait`, `BinkShouldSkip`, `BinkDoFrame`, `BinkDoFrameAsyncMulti`,
//! `BinkDoFrameAsyncWait`, `BinkNextFrame`, `BinkGoto`) plus `BinkPause` and `BinkClose`. Each
//! takes the movie and at most three integer or pointer arguments, so a wrapper passes all four
//! argument registers on unchanged. The first time a wrapper sees a movie it decides ([`decide`]):
//! a movie that plays once, read as the known movie header, first seen before the world first
//! showed, while the skip is on, is skipped. A skipped movie is put on its last frame
//! (`frame_num = last_frame_num = frames`) on every call and the call answers what a finished frame
//! would ("no wait", "decoded"), without the DLL; the game's own end-of-movie check then ends it.
//! It is paused once through the real `BinkPause(movie, 1)`, which stops its sound. Every other
//! movie, and every call when nothing is skipped, goes to what was in the slot before.
//!
//! Rules kept here:
//! * A slot is written only when it holds a bound address outside the game image (not the file's
//!   own value, which the loader replaces), and the code that reads it is the expected one. Under a
//!   runtime that wraps Bink itself, the slot holds that runtime's wrapper: ours calls it.
//!   A slot that already holds our wrapper is left alone. The slot's page is made writable only for
//!   the write, then gets its old protection back.
//! * Looping movies are never skipped (decided at the first player call, when the game has set
//!   the flag, not at open). Once the world has shown (a player ped exists: the trainer's start
//!   hook says so, and the wrappers also read the game's player-ped pointer, a plain read of the
//!   game's data, no script command) no new movie is skipped for good: skipping a movie in play
//!   crashed a mission script under the runtime this was ported from (its issue #211).
//! * A movie first seen mid-play may have a decode in flight, started through the slot before our
//!   wrapper was in it: its first `BinkDoFrameAsyncWait` goes to the original once.
//! * The movies seen are kept in a fixed table without locks ([`Table`]).
//! * [`uninstall`] puts the old value back only where the slot still holds our wrapper.
//!
//! Ported from the movie skip of a GPL-3.0-or-later runtime (its `modules/bink.rs`), written by
//! C-GDev (fork PR 613; the idea from XCL PR #1053). Licensed like Z-ROX, GPL-3.0-or-later.

use core::ffi::c_void;
use core::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicU8, AtomicUsize, Ordering};

/// The start of the player's movie structure (the handle points at it). Bink2Scarlett.dll, the
/// game's own DLL, so the same under every runtime.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Movie {
    pub width: u32,
    pub height: u32,
    pub frames: u32,
    /// The frame shown now, from 1.
    pub frame_num: u32,
    pub last_frame_num: u32,
    pub frame_rate: u32,
    pub frame_rate_div: u32,
    pub read_error: u32,
    pub open_flags: u32,
}
const _: () = assert!(core::mem::offset_of!(Movie, frame_num) == 0x0C);
const _: () = assert!(core::mem::offset_of!(Movie, last_frame_num) == 0x10);
const _: () = assert!(core::mem::offset_of!(Movie, open_flags) == 0x20);

/// `open_flags`: the movie starts over after its last frame.
const WILL_LOOP: u32 = 0x80;

/// One import slot of the supported build (`zrox_layout::game::TIMESTAMP`), with a place in the
/// game's code that reads it (rip-relative, so the same bytes wherever the image sits).
pub(crate) struct Slot {
    pub name: &'static str,
    /// The slot (RVA, `.rdata`).
    pub rva: u32,
    /// What the file holds there (the import's hint/name RVA) until the loader binds it.
    pub on_disk: u32,
    /// A `call [rip+slot]` (or `mov reg, [rip+slot]`) that reads the slot, and its bytes.
    pub site: u32,
    pub code: &'static [u8],
}

/// The wrapped slots, in the order they are written: `BinkClose` first (every movie the wrappers
/// see is then forgotten when closed), `BinkPause` next (its original is what a skip calls),
/// `BinkDoFrameAsyncMulti` last (see [`async_wait`]). Read back from the executable's import table
/// and code.
pub(crate) const SLOTS: [Slot; 9] = [
    Slot { name: "BinkClose", rva: 0x0679_41C0, on_disk: 0x0679_79EC, site: 0x0442_E8F5, code: &[0xff, 0x15, 0xc5, 0x58, 0x36, 0x02] },
    Slot { name: "BinkPause", rva: 0x0679_4218, on_disk: 0x0679_7ABC, site: 0x0442_F30C, code: &[0xff, 0x15, 0x06, 0x4f, 0x36, 0x02] },
    Slot { name: "BinkWait", rva: 0x0679_4268, on_disk: 0x0679_7B94, site: 0x0442_F9F1, code: &[0xff, 0x15, 0x71, 0x48, 0x36, 0x02] },
    Slot { name: "BinkShouldSkip", rva: 0x0679_4258, on_disk: 0x0679_7B6A, site: 0x0442_FA4E, code: &[0xff, 0x15, 0x04, 0x48, 0x36, 0x02] },
    Slot { name: "BinkDoFrame", rva: 0x0679_41C8, on_disk: 0x0679_79F8, site: 0x002E_F309, code: &[0xff, 0x15, 0xb9, 0x4e, 0x4a, 0x06] },
    Slot { name: "BinkGoto", rva: 0x0679_4200, on_disk: 0x0679_7A8A, site: 0x002E_F28C, code: &[0x4c, 0x8b, 0x35, 0x6d, 0x4f, 0x4a, 0x06] },
    Slot { name: "BinkNextFrame", rva: 0x0679_4208, on_disk: 0x0679_7A96, site: 0x002E_F253, code: &[0xff, 0x15, 0xaf, 0x4f, 0x4a, 0x06] },
    Slot { name: "BinkDoFrameAsyncWait", rva: 0x0679_41D8, on_disk: 0x0679_7A1E, site: 0x002E_F274, code: &[0xff, 0x15, 0x5e, 0x4f, 0x4a, 0x06] },
    Slot { name: "BinkDoFrameAsyncMulti", rva: 0x0679_41D0, on_disk: 0x0679_7A06, site: 0x002E_F265, code: &[0xff, 0x15, 0x65, 0x4f, 0x4a, 0x06] },
];
const CLOSE: usize = 0;
const PAUSE: usize = 1;
const WAIT: usize = 2;
const SHOULD_SKIP: usize = 3;
const DO_FRAME: usize = 4;
const GOTO: usize = 5;
const NEXT_FRAME: usize = 6;
const ASYNC_WAIT: usize = 7;
const ASYNC_MULTI: usize = 8;
/// The order the old values are put back: `BinkDoFrameAsyncWait` before `BinkDoFrameAsyncMulti`
/// (our multi with the real wait is harmless; the real multi with our wait is not), `BinkClose`
/// last.
const UNINSTALL_ORDER: [usize; 9] = [ASYNC_WAIT, ASYNC_MULTI, NEXT_FRAME, GOTO, DO_FRAME, SHOULD_SKIP, WAIT, PAUSE, CLOSE];

/// The slot a site's instruction reads: its rip-relative displacement from the instruction's end.
#[cfg(test)]
pub(crate) fn code_target(site: u32, code: &[u8]) -> Option<u32> {
    let disp = code.len().checked_sub(4).and_then(|at| code.get(at..))?;
    let disp = i32::from_le_bytes(disp.try_into().ok()?);
    let end = site.checked_add(code.len() as u32)?;
    end.checked_add_signed(disp)
}

type Export = extern "system" fn(*mut Movie, usize, usize, usize) -> usize;

const WRAPPERS: [Export; 9] = [close, pause, wait, should_skip, do_frame, goto, next_frame, async_wait, async_multi];

fn wrapper_address(i: usize) -> usize {
    WRAPPERS[i] as usize
}

/// What each slot held before our wrapper (0 until stored, which is before the slot is written).
static ORIGINALS: [AtomicUsize; 9] = [const { AtomicUsize::new(0) }; 9];
/// Whether new movies are skipped (the trainer's setting).
static ENABLED: AtomicBool = AtomicBool::new(false);
/// Set once the world has shown; never cleared.
static WORLD: AtomicBool = AtomicBool::new(false);
static SKIPPED: AtomicU32 = AtomicU32::new(0);
/// Lines logged for movies that played (capped).
static PLAYED_LOGGED: AtomicU32 = AtomicU32::new(0);
const PLAYED_LOG_MAX: u32 = 24;
static TABLE_FULL_LOGGED: AtomicBool = AtomicBool::new(false);

const NONE: u8 = 0;
const BUSY: u8 = 1;
const INSTALLED: u8 = 2;
const REMOVED: u8 = 3;
static INSTALL: AtomicU8 = AtomicU8::new(NONE);
/// The last refusal ([`Refusal`] as `u8` + 1; 0: none).
static REFUSED: AtomicU8 = AtomicU8::new(0);

// --- Deciding ---------------------------------------------------------------------------------------

/// Whether the start of a movie structure reads as [`Movie`] does: a size a movie has, a frame count
/// and a frame rate. Another Bink version's header would not, and is then not written to.
pub(crate) fn plausible(m: &Movie) -> bool {
    (1..=16_384).contains(&m.width)
        && (1..=16_384).contains(&m.height)
        && (1..=10_000_000).contains(&m.frames)
        && m.frame_rate > 0
        && m.frame_rate_div > 0
}

/// What happens to a movie seen for the first time.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Verdict {
    Skip,
    /// The structure does not read as the known movie header.
    Unknown,
    Looping,
    /// The world has shown (a movie in play).
    World,
    /// The skip is off.
    Off,
}

impl Verdict {
    fn why(self) -> &'static str {
        match self {
            Verdict::Skip => "skipped",
            Verdict::Unknown => "played: not the known movie header",
            Verdict::Looping => "played: it loops",
            Verdict::World => "played: the world has shown",
            Verdict::Off => "played: the skip is off",
        }
    }
}

/// The decision for a movie first seen now.
pub(crate) fn decide(m: &Movie, enabled: bool, world: bool) -> Verdict {
    if !plausible(m) {
        Verdict::Unknown
    } else if m.open_flags & WILL_LOOP != 0 {
        Verdict::Looping
    } else if world {
        Verdict::World
    } else if !enabled {
        Verdict::Off
    } else {
        Verdict::Skip
    }
}

/// What tells two movies at the same address apart: frame count and size.
fn snapshot(m: &Movie) -> u64 {
    (m.frames as u64) << 32 | (m.width as u64 & 0xffff) << 16 | (m.height as u64 & 0xffff)
}

// --- The table of movies ----------------------------------------------------------------------------

/// The movie's verdict is in.
const DECIDED: u32 = 1;
const SKIP: u32 = 2;
/// Our `BinkDoFrameAsyncMulti` saw this movie (so no decode of it was started past us).
const MULTI_SEEN: u32 = 4;
/// One `BinkDoFrameAsyncWait` went to the original (a decode may have been in flight).
const WAIT_FORWARDED: u32 = 8;

const ENTRIES: usize = 64;

/// The open movies seen, by handle: a fixed array, no locks. A key is taken with a
/// compare-exchange from 0; a handle's state bits change by compare-exchange or `fetch_or`.
pub(crate) struct Table {
    keys: [AtomicUsize; ENTRIES],
    state: [AtomicU32; ENTRIES],
    snap: [AtomicU64; ENTRIES],
}

impl Table {
    pub(crate) const fn new() -> Self {
        Self {
            keys: [const { AtomicUsize::new(0) }; ENTRIES],
            state: [const { AtomicU32::new(0) }; ENTRIES],
            snap: [const { AtomicU64::new(0) }; ENTRIES],
        }
    }

    fn find(&self, key: usize) -> Option<usize> {
        self.keys.iter().position(|k| k.load(Ordering::Acquire) == key)
    }

    /// The entry of `key`, made if new (`None`: the table is full, or `key` is 0). An entry whose
    /// movie no longer matches `snap` (the handle's memory holds another movie: one closed past
    /// us) starts over.
    pub(crate) fn entry(&self, key: usize, snap: u64) -> Option<usize> {
        if key == 0 {
            return None;
        }
        if let Some(i) = self.find(key) {
            if self.snap[i].load(Ordering::Acquire) != snap {
                self.state[i].store(0, Ordering::Release);
                self.snap[i].store(snap, Ordering::Release);
            }
            return Some(i);
        }
        for i in 0..ENTRIES {
            if self.keys[i].compare_exchange(0, key, Ordering::AcqRel, Ordering::Acquire).is_ok() {
                self.state[i].store(0, Ordering::Release);
                self.snap[i].store(snap, Ordering::Release);
                // Two threads that met the same new movie at once: the first entry is the one.
                if let Some(j) = self.keys[..i].iter().position(|k| k.load(Ordering::Acquire) == key) {
                    self.snap[i].store(0, Ordering::Relaxed);
                    self.keys[i].store(0, Ordering::Release);
                    return Some(j);
                }
                return Some(i);
            }
        }
        None
    }

    /// Forgets `key` (its movie was closed), every entry of it (two threads meeting a new movie at
    /// the same moment as a third closes another can leave two). Returns whether it was there.
    pub(crate) fn remove(&self, key: usize) -> bool {
        if key == 0 {
            return false;
        }
        let mut found = false;
        for i in 0..ENTRIES {
            if self.keys[i].load(Ordering::Acquire) == key {
                self.state[i].store(0, Ordering::Release);
                self.snap[i].store(0, Ordering::Release);
                self.keys[i].store(0, Ordering::Release);
                found = true;
            }
        }
        found
    }

    pub(crate) fn state(&self, i: usize) -> u32 {
        self.state[i].load(Ordering::Acquire)
    }

    fn mark(&self, i: usize, bits: u32) -> u32 {
        self.state[i].fetch_or(bits, Ordering::AcqRel)
    }

    /// Records the verdict unless another thread did first; returns the state now and whether this
    /// call recorded it.
    fn settle(&self, i: usize, verdict: Verdict) -> (u32, bool) {
        let bits = DECIDED | if verdict == Verdict::Skip { SKIP } else { 0 };
        let mut st = self.state[i].load(Ordering::Acquire);
        loop {
            if st & DECIDED != 0 {
                return (st, false);
            }
            match self.state[i].compare_exchange_weak(st, st | bits, Ordering::AcqRel, Ordering::Acquire) {
                Ok(_) => return (st | bits, true),
                Err(now) => st = now,
            }
        }
    }

    #[cfg(test)]
    pub(crate) fn len(&self) -> usize {
        self.keys.iter().filter(|k| k.load(Ordering::Relaxed) != 0).count()
    }
}

static TABLE: Table = Table::new();

// --- The wrappers -----------------------------------------------------------------------------------

#[cfg(not(test))]
fn note(args: core::fmt::Arguments<'_>) {
    zrox_rt::log::write_fmt(args)
}
#[cfg(test)]
fn note(_: core::fmt::Arguments<'_>) {}

/// Whether a player ped exists now: a plain read of the game's player-ped pointer (what the
/// runtime itself checks before a mod's start hooks run), safe on any thread.
#[cfg(not(test))]
fn ped_exists() -> bool {
    zrox_rt::link::is_linked() && zrox_rt::engine::local_ped() != 0
}
#[cfg(test)]
fn ped_exists() -> bool {
    tests::PED.load(Ordering::Relaxed)
}

fn world_shown() -> bool {
    if WORLD.load(Ordering::Acquire) {
        return true;
    }
    if ped_exists() {
        world_has_shown();
        return true;
    }
    false
}

/// Calls what slot `i` held before our wrapper.
fn forward(i: usize, movie: *mut Movie, a: usize, b: usize, c: usize) -> usize {
    let address = ORIGINALS[i].load(Ordering::Acquire);
    if address == 0 {
        // Never: a wrapper is only written into a slot after its original is stored.
        return 0;
    }
    // SAFETY: a bound import (or a runtime's wrapper of it) of this shape, checked at install.
    let original: Export = unsafe { core::mem::transmute::<usize, Export>(address) };
    original(movie, a, b, c)
}

/// The movie's entry and a copy of its header (`None`: a null handle, or the table is full).
fn entry_of(movie: *mut Movie) -> Option<(usize, Movie)> {
    if movie.is_null() {
        return None;
    }
    // SAFETY: the game passes the handle the DLL opened; it points at the movie structure, which
    // starts with `Movie`.
    let m = unsafe { core::ptr::read_volatile(movie) };
    match TABLE.entry(movie as usize, snapshot(&m)) {
        Some(i) => Some((i, m)),
        None => {
            if !TABLE_FULL_LOGGED.swap(true, Ordering::Relaxed) {
                note(format_args!("movies: {ENTRIES} movies open at once: further ones play"));
            }
            None
        }
    }
}

/// Whether `movie` is skipped, deciding it the first time; a skipped movie is (kept) on its last
/// frame, and paused through the original when first skipped.
fn skipped(movie: *mut Movie) -> bool {
    let Some((i, m)) = entry_of(movie) else { return false };
    let mut st = TABLE.state(i);
    if st & DECIDED == 0 {
        let verdict = decide(&m, ENABLED.load(Ordering::Acquire), world_shown());
        let (now, first) = TABLE.settle(i, verdict);
        st = now;
        if first {
            if verdict == Verdict::Skip {
                SKIPPED.fetch_add(1, Ordering::Relaxed);
                note(format_args!("movies: {}x{} {} frames skipped", m.width, m.height, m.frames));
                // Its sound comes from the DLL's own thread, which frame skipping does not stop.
                forward(PAUSE, movie, 1, 0, 0);
            } else if PLAYED_LOGGED.fetch_add(1, Ordering::Relaxed) < PLAYED_LOG_MAX {
                note(format_args!("movies: {}x{} {} frames {}", m.width, m.height, m.frames, verdict.why()));
            }
        }
    }
    if st & SKIP == 0 {
        return false;
    }
    // SAFETY: as in `entry_of`; the game reads these fields, the DLL no longer runs for this movie
    // (except to close it).
    unsafe {
        core::ptr::addr_of_mut!((*movie).frame_num).write_volatile(m.frames);
        core::ptr::addr_of_mut!((*movie).last_frame_num).write_volatile(m.frames);
    }
    true
}

extern "system" fn close(movie: *mut Movie, a: usize, b: usize, c: usize) -> usize {
    TABLE.remove(movie as usize);
    forward(CLOSE, movie, a, b, c)
}

/// `BinkPause(movie, pause)`: a skipped movie stays paused (the game may resume it when its first
/// frame would show); others go on unchanged.
extern "system" fn pause(movie: *mut Movie, a: usize, b: usize, c: usize) -> usize {
    if skipped(movie) {
        return forward(PAUSE, movie, 1, b, c);
    }
    forward(PAUSE, movie, a, b, c)
}

/// Generates the wrapper of slot `$i`: it answers `$skipped` for a skipped movie and calls the
/// original for any other.
macro_rules! wrapper {
    ($name:ident, $i:expr, $skipped:expr) => {
        extern "system" fn $name(movie: *mut Movie, a: usize, b: usize, c: usize) -> usize {
            if skipped(movie) {
                return $skipped;
            }
            forward($i, movie, a, b, c)
        }
    };
}

// As the original: no waiting for the frame's time; nothing to skip; decoding done at once; no advancing
// or seeking off the last frame.
wrapper!(wait, WAIT, 0);
wrapper!(should_skip, SHOULD_SKIP, 0);
wrapper!(do_frame, DO_FRAME, 0);
wrapper!(next_frame, NEXT_FRAME, 0);
wrapper!(goto, GOTO, 0);

/// `BinkDoFrameAsyncMulti`: noted for the movie (a decode of it that we answer is never started),
/// then as the other wrappers ("started", for a skipped movie).
extern "system" fn async_multi(movie: *mut Movie, a: usize, b: usize, c: usize) -> usize {
    if let Some((i, _)) = entry_of(movie) {
        TABLE.mark(i, MULTI_SEEN);
    }
    if skipped(movie) {
        return 1;
    }
    forward(ASYNC_MULTI, movie, a, b, c)
}

/// `BinkDoFrameAsyncWait`: "finished" for a skipped movie. But a movie whose decode may have been
/// started through the slot before our wrapper was in it (our multi never saw it) has its first
/// wait go to the original, before the movie is decided: the decode in flight ends first.
extern "system" fn async_wait(movie: *mut Movie, a: usize, b: usize, c: usize) -> usize {
    if let Some((i, _)) = entry_of(movie) {
        let st = TABLE.state(i);
        if st & (MULTI_SEEN | WAIT_FORWARDED) == 0 {
            TABLE.mark(i, WAIT_FORWARDED);
            let r = forward(ASYNC_WAIT, movie, a, b, c);
            skipped(movie);
            return r;
        }
    }
    if skipped(movie) {
        return 1;
    }
    forward(ASYNC_WAIT, movie, a, b, c)
}

// --- Installing ---------------------------------------------------------------------------------------

/// Why the wrappers were not written.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Refusal {
    /// The trainer is not linked into a game.
    NotLinked,
    /// Another game build: its slots are not known.
    OtherBuild,
    /// The code that reads a slot is not the expected one.
    OtherCode,
    /// A slot still holds the file's value (or nothing): the loader has not bound it.
    NotBound,
    /// A slot points into the game image: not a bound import.
    IntoImage,
    /// The Win32 functions for changing memory protection were not found.
    NoProtect,
    /// Making a slot writable failed.
    Protect,
    /// A slot changed while it was being written.
    Changed,
    /// Installed already, or being installed, or removed by an unload.
    Busy,
}

impl Refusal {
    const ALL: [Refusal; 9] = [
        Refusal::NotLinked,
        Refusal::OtherBuild,
        Refusal::OtherCode,
        Refusal::NotBound,
        Refusal::IntoImage,
        Refusal::NoProtect,
        Refusal::Protect,
        Refusal::Changed,
        Refusal::Busy,
    ];

    pub fn text(self) -> &'static str {
        match self {
            Refusal::NotLinked => "the trainer is not linked into the game",
            Refusal::OtherBuild => "another game build: its Bink import slots are not known",
            Refusal::OtherCode => "the game's movie code is not the expected one",
            Refusal::NotBound => "a Bink import is not bound yet",
            Refusal::IntoImage => "a Bink import slot points into the game image",
            Refusal::NoProtect => "the Win32 memory-protection functions were not found",
            Refusal::Protect => "a Bink import slot could not be made writable",
            Refusal::Changed => "a Bink import slot changed while it was written",
            Refusal::Busy => "being installed or removed",
        }
    }
}

/// Whether a slot's value is a bound import we may wrap: not empty, not the file's own value (the
/// hint/name RVA, still there before the loader binds the slot), not inside the game image.
pub(crate) fn check_slot(value: usize, on_disk: u32, base: usize, size: usize) -> Result<(), Refusal> {
    if value < 0x1_0000 || value == on_disk as usize {
        return Err(Refusal::NotBound);
    }
    if value >= base && value < base.saturating_add(size) {
        return Err(Refusal::IntoImage);
    }
    Ok(())
}

/// `VirtualProtect`'s shape.
pub(crate) type Protect = unsafe extern "system" fn(*const c_void, usize, u32, *mut u32) -> i32;
const PAGE_READWRITE: u32 = 0x04;

/// Writes `new` into `slot` if it still holds `expect`, the page writable only for that moment and
/// its old protection put back. One 8-byte atomic write: a game thread reading the slot sees the old
/// value or the new one.
///
/// # Safety
/// `slot` must be an 8-aligned import slot of the mapped game image.
pub(crate) unsafe fn write_slot(slot: *mut usize, expect: usize, new: usize, protect: Protect) -> Result<(), Refusal> {
    let mut old = 0u32;
    if protect(slot as *const c_void, 8, PAGE_READWRITE, &mut old) == 0 {
        return Err(Refusal::Protect);
    }
    let ok = AtomicUsize::from_ptr(slot).compare_exchange(expect, new, Ordering::AcqRel, Ordering::Acquire).is_ok();
    let mut unused = 0u32;
    protect(slot as *const c_void, 8, old, &mut unused);
    if ok {
        Ok(())
    } else {
        Err(Refusal::Changed)
    }
}

/// How [`install`] went.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Installed {
    /// The wrappers are in now (this many slots written).
    Now(usize),
    /// They were in already.
    Already,
}

/// Writes the wrappers into the game's Bink import slots, once (later calls answer
/// [`Installed::Already`]). Checks every slot and the code that reads it before writing any. Logs
/// one line either way. Call on the trainer's own thread (the first hook call, or a menu row).
pub fn install() -> Result<Installed, Refusal> {
    match INSTALL.compare_exchange(NONE, BUSY, Ordering::AcqRel, Ordering::Acquire) {
        Ok(_) => {}
        Err(INSTALLED) => return Ok(Installed::Already),
        Err(_) => return Err(Refusal::Busy),
    }
    let r = install_now();
    INSTALL.store(if r.is_ok() { INSTALLED } else { NONE }, Ordering::Release);
    match r {
        Ok(n) => {
            REFUSED.store(0, Ordering::Relaxed);
            note(format_args!(
                "movies: in-game skip installed ({n} Bink calls wrapped; skips play-once movies until the world shows; {})",
                if ENABLED.load(Ordering::Relaxed) { "on" } else { "off" }
            ));
            Ok(Installed::Now(n))
        }
        Err((why, slot)) => {
            REFUSED.store(why as u8 + 1, Ordering::Relaxed);
            match slot {
                Some(s) => note(format_args!("movies: in-game skip not installed: {}: {}", SLOTS[s].name, why.text())),
                None => note(format_args!("movies: in-game skip not installed: {}", why.text())),
            }
            Err(why)
        }
    }
}

#[cfg(all(target_os = "windows", target_arch = "x86_64", not(test)))]
fn install_now() -> Result<usize, (Refusal, Option<usize>)> {
    use zrox_rt::link;
    if !link::is_linked() {
        return Err((Refusal::NotLinked, None));
    }
    if link::game_timestamp() != zrox_rt::layout::game::TIMESTAMP {
        return Err((Refusal::OtherBuild, None));
    }
    let base = link::game_base();
    let size = zrox_rt::hooks::game_size();
    let mut values = [0usize; 9];
    for (i, s) in SLOTS.iter().enumerate() {
        // SAFETY: code inside the mapped game image (the build was checked above).
        let code = unsafe { core::slice::from_raw_parts((base + s.site as usize) as *const u8, s.code.len()) };
        if code != s.code {
            return Err((Refusal::OtherCode, Some(i)));
        }
        // SAFETY: an 8-aligned import slot of the mapped image; one plain read.
        let v = unsafe { core::ptr::read_volatile((base + s.rva as usize) as *const usize) };
        values[i] = v;
        if v != wrapper_address(i) {
            check_slot(v, s.on_disk, base, size).map_err(|e| (e, Some(i)))?;
        }
    }
    let api = zrox_rt::win32::api().ok_or((Refusal::NoProtect, None))?;
    // Every original first, so no wrapper ever runs without one.
    for (i, &v) in values.iter().enumerate() {
        if v != wrapper_address(i) {
            ORIGINALS[i].store(v, Ordering::Release);
        }
    }
    let mut n = 0;
    for (i, &v) in values.iter().enumerate() {
        if v == wrapper_address(i) {
            continue;
        }
        let slot = (base + SLOTS[i].rva as usize) as *mut usize;
        // SAFETY: the slot checked above.
        unsafe { write_slot(slot, v, wrapper_address(i), api.virtual_protect) }.map_err(|e| (e, Some(i)))?;
        crate::selfcheck::record(
            &alloc::format!("Bink import slot {}", SLOTS[i].name),
            slot as usize,
            &(v as u64).to_le_bytes(),
            &(wrapper_address(i) as u64).to_le_bytes(),
            false,
        );
        n += 1;
    }
    Ok(n)
}

#[cfg(not(all(target_os = "windows", target_arch = "x86_64", not(test))))]
fn install_now() -> Result<usize, (Refusal, Option<usize>)> {
    Err((Refusal::NotLinked, None))
}

/// Puts back the old value of every slot that still holds our wrapper (the trainer is unloaded).
/// Movies seen stay as decided for calls already on their way. Returns how many slots it put back.
pub fn uninstall() -> usize {
    let n = uninstall_now();
    if INSTALL.swap(REMOVED, Ordering::AcqRel) == INSTALLED || n > 0 {
        note(format_args!("movies: in-game skip removed ({n} Bink calls put back)"));
    }
    n
}

#[cfg(all(target_os = "windows", target_arch = "x86_64", not(test)))]
fn uninstall_now() -> usize {
    use zrox_rt::link;
    if !link::is_linked() || link::game_timestamp() != zrox_rt::layout::game::TIMESTAMP {
        return 0;
    }
    let Some(api) = zrox_rt::win32::api() else { return 0 };
    let base = link::game_base();
    let mut n = 0;
    for i in UNINSTALL_ORDER {
        let original = ORIGINALS[i].load(Ordering::Acquire);
        let slot = (base + SLOTS[i].rva as usize) as *mut usize;
        // SAFETY: an import slot of the mapped image; written only if it still holds our wrapper.
        unsafe {
            if original != 0
                && core::ptr::read_volatile(slot) == wrapper_address(i)
                && write_slot(slot, wrapper_address(i), original, api.virtual_protect).is_ok()
            {
                n += 1;
            }
        }
    }
    n
}

#[cfg(not(all(target_os = "windows", target_arch = "x86_64", not(test))))]
fn uninstall_now() -> usize {
    0
}

// --- For the trainer ----------------------------------------------------------------------------------

/// Skip new movies (`true`) or let them play. Movies already decided stay as they are.
pub fn set_enabled(on: bool) {
    ENABLED.store(on, Ordering::Release);
}

/// Whether new movies are skipped.
pub fn enabled() -> bool {
    ENABLED.load(Ordering::Acquire)
}

/// The world has shown (a player ped exists): from now on no new movie is skipped, for good.
pub fn world_has_shown() {
    if !WORLD.swap(true, Ordering::AcqRel) && INSTALL.load(Ordering::Acquire) == INSTALLED {
        note(format_args!("movies: the world has shown; movies play from now on ({} skipped)", SKIPPED.load(Ordering::Relaxed)));
    }
}

/// Where the in-game skip stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Status {
    pub installed: bool,
    pub skipped: u32,
    /// Why the last [`install`] wrote nothing.
    pub refused: Option<Refusal>,
}

pub fn status() -> Status {
    let refused = match REFUSED.load(Ordering::Relaxed) {
        0 => None,
        n => Refusal::ALL.get(n as usize - 1).copied(),
    };
    Status { installed: INSTALL.load(Ordering::Acquire) == INSTALLED, skipped: SKIPPED.load(Ordering::Relaxed), refused }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    pub(super) static PED: AtomicBool = AtomicBool::new(false);
    /// The wrappers' state is global: one test at a time touches it.
    static GLOBAL: Mutex<()> = Mutex::new(());

    fn movie(frames: u32, open_flags: u32) -> Box<Movie> {
        Box::new(Movie { width: 1920, height: 1080, frames, frame_num: 1, last_frame_num: 0, frame_rate: 30, frame_rate_div: 1, read_error: 0, open_flags })
    }

    #[test]
    fn decisions() {
        let m = *movie(450, 0);
        assert_eq!(decide(&m, true, false), Verdict::Skip);
        assert_eq!(decide(&m, false, false), Verdict::Off);
        assert_eq!(decide(&m, true, true), Verdict::World);
        let looping = *movie(120, WILL_LOOP | 0x1);
        assert_eq!(decide(&looping, true, false), Verdict::Looping);
        let mut odd = m;
        odd.width = 0;
        assert_eq!(decide(&odd, true, false), Verdict::Unknown);
        odd = m;
        odd.frame_rate_div = 0;
        assert_eq!(decide(&odd, true, false), Verdict::Unknown);
        odd = m;
        odd.frames = 10_000_001;
        assert!(!plausible(&odd));
        odd = m;
        odd.height = 16_385;
        assert!(!plausible(&odd));
        assert!(plausible(&Movie { width: 3840, height: 2160, ..m }));
    }

    #[test]
    fn table_keys_and_snapshots() {
        let t = Table::new();
        assert_eq!(t.entry(0, 1), None);
        let a = t.entry(0x1000, 7).unwrap();
        assert_eq!(t.entry(0x1000, 7), Some(a));
        let b = t.entry(0x2000, 7).unwrap();
        assert_ne!(a, b);
        let (st, first) = t.settle(a, Verdict::Skip);
        assert!(first && st & SKIP != 0 && st & DECIDED != 0);
        // Decided once: a second verdict changes nothing.
        let (st2, again) = t.settle(a, Verdict::World);
        assert!(!again && st2 == st);
        // Bits set before the verdict stay.
        t.mark(b, MULTI_SEEN);
        let (st, _) = t.settle(b, Verdict::Off);
        assert_eq!(st, DECIDED | MULTI_SEEN);
        // Another movie at the same address (closed past us): starts over.
        assert_eq!(t.entry(0x1000, 8), Some(a));
        assert_eq!(t.state(a), 0);
        assert!(t.remove(0x1000));
        assert!(!t.remove(0x1000));
        assert!(!t.remove(0));
        assert_eq!(t.len(), 1);
        // Full: the 65th movie gets no entry; a closed one frees its place.
        for k in 0..ENTRIES - 1 {
            assert!(t.entry(0x10_0000 + k * 0x100, 1).is_some(), "{k}");
        }
        assert_eq!(t.len(), ENTRIES);
        assert_eq!(t.entry(0xdead_0000, 1), None);
        assert!(t.remove(0x2000));
        assert!(t.entry(0xdead_0000, 1).is_some());
    }

    #[test]
    fn table_from_many_threads() {
        let t: &'static Table = Box::leak(Box::new(Table::new()));
        let handles: Vec<_> = (0..8)
            .map(|n| {
                std::thread::spawn(move || {
                    for round in 0..2000usize {
                        let key = 0x1000 + (round % 16) * 0x10;
                        let i = t.entry(key, 5).unwrap();
                        t.settle(i, if n % 2 == 0 { Verdict::Skip } else { Verdict::Off });
                        if round % 7 == n {
                            t.remove(key);
                        }
                    }
                })
            })
            .collect();
        for h in handles {
            h.join().unwrap();
        }
        // Only the 16 movies used, every one decided; closing them leaves nothing behind.
        for k in t.keys.iter().map(|k| k.load(Ordering::Relaxed)).filter(|&k| k != 0) {
            assert!((0x1000..0x1100).contains(&k) && k % 0x10 == 0, "{k:#x}");
        }
        for (i, k) in t.keys.iter().enumerate() {
            if k.load(Ordering::Relaxed) != 0 {
                assert!(t.state(i) & DECIDED != 0);
            }
        }
        for round in 0..16usize {
            t.remove(0x1000 + round * 0x10);
        }
        assert_eq!(t.len(), 0);
    }

    #[test]
    fn slot_values() {
        let base = 0x7ff6_0000_0000usize;
        let size = 0x0B06_D000usize;
        // The file's own value, nothing, or a small number: not bound.
        assert_eq!(check_slot(0x0679_7B94, 0x0679_7B94, base, size), Err(Refusal::NotBound));
        assert_eq!(check_slot(0, 0x0679_7B94, base, size), Err(Refusal::NotBound));
        assert_eq!(check_slot(0xFFFF, 0x0679_7B94, base, size), Err(Refusal::NotBound));
        // Inside the image: not an import.
        assert_eq!(check_slot(base, 0x0679_7B94, base, size), Err(Refusal::IntoImage));
        assert_eq!(check_slot(base + size - 1, 0x0679_7B94, base, size), Err(Refusal::IntoImage));
        // A DLL's export or a runtime's wrapper, above or below the image.
        assert_eq!(check_slot(base + size, 0x0679_7B94, base, size), Ok(()));
        assert_eq!(check_slot(0x7ffd_1234_5670, 0x0679_7B94, base, size), Ok(()));
        assert_eq!(check_slot(0x1_4000_0000, 0x0679_7B94, base, size), Ok(()));
    }

    #[test]
    fn slot_table_reads_back() {
        // Each site's instruction reads its own slot; the slots are 8 apart in the one import
        // table, and the order is the install order.
        for s in &SLOTS {
            assert_eq!(code_target(s.site, s.code), Some(s.rva), "{}", s.name);
            assert_eq!(s.rva % 8, 0);
            assert!((0x0679_41C0..=0x0679_4270).contains(&s.rva), "{}", s.name);
            assert!(s.on_disk > 0x0679_79E0 && s.on_disk < 0x0679_7BC0, "{}", s.name);
        }
        assert_eq!(SLOTS[CLOSE].name, "BinkClose");
        assert_eq!(SLOTS[PAUSE].name, "BinkPause");
        assert_eq!(SLOTS[ASYNC_MULTI].name, "BinkDoFrameAsyncMulti");
        assert_eq!(SLOTS[ASYNC_WAIT].name, "BinkDoFrameAsyncWait");
        let mut order = UNINSTALL_ORDER;
        order.sort();
        assert_eq!(order, [0, 1, 2, 3, 4, 5, 6, 7, 8]);
        assert_eq!(UNINSTALL_ORDER[8], CLOSE);
        assert!(UNINSTALL_ORDER.iter().position(|&i| i == ASYNC_WAIT) < UNINSTALL_ORDER.iter().position(|&i| i == ASYNC_MULTI));
        assert_eq!(code_target(0x100, &[0xff, 0x15, 0xfa, 0xff, 0xff, 0xff]), Some(0x100));
        assert_eq!(code_target(0x100, &[0xff]), None);
        for (i, r) in Refusal::ALL.iter().enumerate() {
            assert_eq!(*r as usize, i);
        }
        // Nine different wrappers, none of them a slot's own value.
        let mut w: Vec<usize> = (0..9).map(wrapper_address).collect();
        w.sort();
        w.dedup();
        assert_eq!(w.len(), 9);
    }

    static PROTECTS: Mutex<Vec<u32>> = Mutex::new(Vec::new());
    unsafe extern "system" fn fake_protect(_: *const c_void, len: usize, new: u32, old: *mut u32) -> i32 {
        assert_eq!(len, 8);
        PROTECTS.lock().unwrap().push(new);
        *old = 0x02; // PAGE_READONLY
        1
    }
    unsafe extern "system" fn failing_protect(_: *const c_void, _: usize, _: u32, _: *mut u32) -> i32 {
        0
    }

    #[test]
    fn slot_writes() {
        let _g = GLOBAL.lock().unwrap_or_else(|e| e.into_inner());
        PROTECTS.lock().unwrap().clear();
        let mut slot = Box::new(0x1234usize);
        let p: *mut usize = &mut *slot;
        unsafe {
            assert_eq!(write_slot(p, 0x1234, 0x5678, fake_protect), Ok(()));
            assert_eq!(*p, 0x5678);
            // Writable for the write only, then the old protection back.
            assert_eq!(*PROTECTS.lock().unwrap(), vec![PAGE_READWRITE, 0x02]);
            // Changed meanwhile: left alone, protection still put back.
            assert_eq!(write_slot(p, 0x1234, 0x9999, fake_protect), Err(Refusal::Changed));
            assert_eq!(*p, 0x5678);
            assert_eq!(PROTECTS.lock().unwrap().len(), 4);
            assert_eq!(write_slot(p, 0x5678, 0x9999, failing_protect), Err(Refusal::Protect));
            assert_eq!(*p, 0x5678);
        }
    }

    static CALLS: AtomicUsize = AtomicUsize::new(0);
    static CLOSED: AtomicUsize = AtomicUsize::new(0);
    static PAUSES: AtomicUsize = AtomicUsize::new(0);
    static PAUSED: AtomicUsize = AtomicUsize::new(9);
    static WAITS: AtomicUsize = AtomicUsize::new(0);

    extern "system" fn dll_any(_: *mut Movie, _: usize, _: usize, _: usize) -> usize {
        CALLS.fetch_add(1, Ordering::Relaxed);
        7
    }
    extern "system" fn dll_next(movie: *mut Movie, _: usize, _: usize, _: usize) -> usize {
        CALLS.fetch_add(1, Ordering::Relaxed);
        unsafe { (*movie).frame_num += 1 };
        0
    }
    extern "system" fn dll_wait(_: *mut Movie, _: usize, _: usize, _: usize) -> usize {
        WAITS.fetch_add(1, Ordering::Relaxed);
        5
    }
    extern "system" fn dll_close(_: *mut Movie, _: usize, _: usize, _: usize) -> usize {
        CLOSED.fetch_add(1, Ordering::Relaxed);
        0
    }
    extern "system" fn dll_pause(_: *mut Movie, pause: usize, _: usize, _: usize) -> usize {
        PAUSES.fetch_add(1, Ordering::Relaxed);
        PAUSED.store(pause, Ordering::Relaxed);
        0
    }

    // The wrappers' state is global, so all of it in one test.
    #[test]
    fn wrappers_skip_movies_and_pass_the_rest_through() {
        let _g = GLOBAL.lock().unwrap_or_else(|e| e.into_inner());
        let originals: [Export; 9] = [dll_close, dll_pause, dll_any, dll_any, dll_any, dll_any, dll_next, dll_wait, dll_any];
        for (i, f) in originals.iter().enumerate() {
            ORIGINALS[i].store(*f as usize, Ordering::Release);
        }
        set_enabled(true);
        let calls = || CALLS.load(Ordering::Relaxed);

        // A movie that plays once: on its last frame at its first call, paused once, and the DLL
        // is not called until it is closed.
        let mut intro = movie(300, 0);
        let p: *mut Movie = &mut *intro;
        assert_eq!(async_multi(p, 0, 0, 0), 1);
        assert_eq!((intro.frame_num, intro.last_frame_num), (300, 300));
        assert_eq!((PAUSES.load(Ordering::Relaxed), PAUSED.load(Ordering::Relaxed)), (1, 1));
        assert_eq!(async_wait(p, 0, 0, 0), 1);
        assert_eq!(wait(p, 0, 0, 0), 0);
        assert_eq!(should_skip(p, 0, 0, 0), 0);
        assert_eq!(do_frame(p, 0, 0, 0), 0);
        assert_eq!(next_frame(p, 0, 0, 0), 0);
        assert_eq!(goto(p, 5, 0, 0), 0);
        assert_eq!(intro.frame_num, 300);
        assert_eq!((calls(), WAITS.load(Ordering::Relaxed)), (0, 0));
        // The game resuming it: it stays paused.
        pause(p, 0, 0, 0);
        assert_eq!((PAUSES.load(Ordering::Relaxed), PAUSED.load(Ordering::Relaxed)), (2, 1));
        assert_eq!(SKIPPED.load(Ordering::Relaxed), 1);
        close(p, 0, 0, 0);
        assert_eq!(CLOSED.load(Ordering::Relaxed), 1);
        assert_eq!(TABLE.find(p as usize), None);

        // A looping movie plays.
        let mut menu = movie(120, WILL_LOOP);
        let q: *mut Movie = &mut *menu;
        assert_eq!(wait(q, 0, 0, 0), 7);
        next_frame(q, 0, 0, 0);
        assert_eq!(menu.frame_num, 2);
        assert_eq!(calls(), 2);
        close(q, 0, 0, 0);

        // A movie first seen mid-play at its decode's wait (the real multi started a decode before
        // our wrapper was in the slot): that wait goes to the DLL, then the movie is skipped.
        let mut late = movie(4350, 0);
        let r: *mut Movie = &mut *late;
        assert_eq!(async_wait(r, 0, 0, 0), 5);
        assert_eq!(WAITS.load(Ordering::Relaxed), 1);
        assert_eq!(late.frame_num, 4350);
        assert_eq!(PAUSES.load(Ordering::Relaxed), 3);
        assert_eq!(async_wait(r, 0, 0, 0), 1);
        assert_eq!(WAITS.load(Ordering::Relaxed), 1);
        close(r, 0, 0, 0);

        // A null handle (a failed open) and a structure that does not read as a movie go to the DLL.
        assert_eq!(wait(core::ptr::null_mut(), 0, 0, 0), 7);
        let mut odd = movie(90, 0);
        odd.width = 0;
        let o: *mut Movie = &mut *odd;
        assert_eq!(wait(o, 0, 0, 0), 7);
        assert_eq!(odd.frame_num, 1);
        close(o, 0, 0, 0);

        // Off: new movies play.
        set_enabled(false);
        let mut off = movie(450, 0);
        let f: *mut Movie = &mut *off;
        assert_eq!(wait(f, 0, 0, 0), 7);
        close(f, 0, 0, 0);
        set_enabled(true);

        // A movie being skipped when the world shows stays skipped; a movie first seen after it plays,
        // and so does every later one, even once the ped is gone again (a load).
        let mut logo = movie(450, 0);
        let l: *mut Movie = &mut *logo;
        assert_eq!(wait(l, 0, 0, 0), 0);
        PED.store(true, Ordering::Relaxed);
        assert_eq!(wait(l, 0, 0, 0), 0);
        let mut mission = movie(450, 0);
        let m: *mut Movie = &mut *mission;
        assert_eq!(wait(m, 0, 0, 0), 7);
        assert_eq!(mission.frame_num, 1);
        PED.store(false, Ordering::Relaxed);
        close(m, 0, 0, 0);
        let mut later = movie(451, 0);
        let n: *mut Movie = &mut *later;
        assert_eq!(wait(n, 0, 0, 0), 7);
        assert!(WORLD.load(Ordering::Relaxed));
        close(n, 0, 0, 0);
        close(l, 0, 0, 0);
        assert_eq!(TABLE.len(), 0);
        assert_eq!(SKIPPED.load(Ordering::Relaxed), 3);

        // No install outside a linked game; the status says why.
        assert_eq!(install(), Err(Refusal::NotLinked));
        assert_eq!(status().refused, Some(Refusal::NotLinked));
        assert!(!status().installed);
        assert_eq!(uninstall(), 0);
        assert_eq!(install(), Err(Refusal::Busy));
    }
}
