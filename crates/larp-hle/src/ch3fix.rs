//! C3CH3: the faults of the user's play of 2026-12-24 (chapter 3, two hours), on the one build whose bytes these
//! are, placed before the title runs. `docs/topics/chapter3-play.md`.
//!
//! **The pool of instance data** ([`install`]'s first part). Every drawn entity has an entry of 0x30 bytes in one pool,
//! 20,000 of them (the title's `gameconfig`). `FUN_144f3fad0` takes one and has no answer to an empty pool: it writes
//! through null. The play ended there on several job threads at once (title+0x4f3fc13) with 11,763 buildings, 11,388
//! objects, 408 vehicles and 239 peds alive (its crash log): 23,798, where the crashes before it had at most 15,578.
//! Now 40,000: the lists that hand entries back two frames later (`FUN_1400b4480`) have room for 40,000 a frame, and an
//! entry is freed at most once between two hand-backs, so a pool of that size cannot run over them. The pool is the
//! last thing in its region (`FUN_140cc8170`), of which 10 MB lay unused in all three crash dumps read; the hook adds up
//! what comes before it and asks for no more than fits. The shaders' view of the pool takes its size from the same
//! count. An entity that finds the pool nearly empty gets the title's own default entry, as every entity has before its
//! first data, instead of the crash.
//!
//! **The sound's ring.** The title's audio thread (`FUN_141e95040`) mixes blocks of 256 samples (5.3 ms) into a ring of 4
//! blocks. It mixes one where one is free and then sleeps 4.33 ms less the mix's time, whatever the ring holds; where none is
//! free it sleeps 1 ms. Its output thread (`FUN_1443adc40`, `FUN_1443adf30`) takes 480 samples each 10 ms when the device asks.
//! With no more than those 480 there it copies nothing, and the device plays 10 ms of silence: a crackle. After a taking
//! as few as 320 samples are left, so one mix of 10 ms can be enough; in run c3ch3run1 mixes took up to 19 ms. Now 8
//! blocks (`LARP_SOUND_RING`), for which a mix must take 30 ms; the sound comes 21 ms later.
//!
//! **The sound mix on its own thread.** The audio thread (time-critical) gives each mix to a job worker, sleeps 2 ms, and
//! waits if a worker has begun it (`FUN_1443ae230`). Here the job workers run at normal priority under our recording
//! threads (the cuts `jobs`, `level`, `side`), so a worker put aside in mid-mix holds the sound up. The wait set to 0 is
//! the title's own other way: the audio thread mixes at once, itself.
//!
//! **The counters** (`c3ch3 sound`, every five seconds): each mix's time, the whole way round of the audio thread
//! (`soundloop.rs`), and at the output the periods the device asked for, those that went out silent, those it asked for while
//! the output's thread stood, and what the title threw away while it had no stream. At a silent period a WARN with the 60 ms
//! before it as parts that add up to them. In dev builds `soundwatch.rs` looks at both threads while they stand.
//!
//! **C3HUNT, to be tried by turns in a running game** (`larp_gpu::trial`; without a trial all is as above): `soundring=<4..12>`
//! the blocks the ring may hold, `soundfill=1` no sleep after a mix, so that an emptied ring fills at once, `soundwake=1` the
//! audio thread's sleep ends as the output has taken samples.

use std::cell::UnsafeCell;
use std::sync::Mutex;
use std::sync::atomic::{
    AtomicBool, AtomicU32, AtomicU64, AtomicUsize, Ordering::Acquire, Ordering::Relaxed, Ordering::Release,
};
use std::time::Instant;

use larp_gpu::trial;

use crate::soundloop::{MS, Parts, Step, Sums, Turns, ns_of};

/// The build these offsets are of (blake3 of the title's executable).
const BUILD: &str = "b99f876b74d4a77f03af5f878223b27bd647b5c35a79d5decd9f716504239e93";

/// The call that lays the regions out (`FUN_140cba630` of `FUN_140cc8170(sizes, bytes, count)`).
const LAYOUT: usize = 0xcb_a720;
const LAYOUT_CALL: [u8; 5] = [0xE8, 0x4B, 0xDA, 0x00, 0x00];
const LAYOUT_FN: usize = 0xcc_8170;
/// The bytes of the region the pool ends (`DAT_1477aeb18`).
const REGION: usize = 0x77a_eb18;
/// The one call that takes an entry for an entity (`FUN_144f3f640` of `FUN_144f3fad0(index)`).
const TAKE: usize = 0x4f3_f67d;
const TAKE_CALL: [u8; 5] = [0xE8, 0x4E, 0x04, 0x00, 0x00];
const TAKE_FN: usize = 0x4f3_fad0;
/// The pool (`atMemoryPool*`), and the index of the title's default entry.
const POOL: usize = 0x8f2_37c8;
const DEFAULT_ENTRY: usize = 0x6ba_7c30;
/// In an `atMemoryPool`: its head (17 bits the next free entry, 17 bits the entries in use, the rest a generation) and
/// its count.
const POOL_HEAD: usize = 0x18;
const POOL_COUNT: usize = 0x24;
/// An entry's bytes.
const ENTRY: u64 = 0x30;
/// The count asked for (the hand-back lists' room).
const ENTRIES_ASKED: u32 = 40_000;
/// The entries left for threads between their look at the pool and their taking one: more than the title has threads.
const SPARE: u32 = 128;

/// `mov dword [0x149ae9988], 2`: the milliseconds the audio thread leaves its mix to a job worker.
const MIX_WAIT: usize = 0x43a_64dd;
const MIX_WAIT_OLD: [u8; 10] = [0xC7, 0x05, 0xA1, 0x34, 0x74, 0x05, 0x02, 0x00, 0x00, 0x00];
const MIX_WAIT_NEW: [u8; 10] = [0xC7, 0x05, 0xA1, 0x34, 0x74, 0x05, 0x00, 0x00, 0x00, 0x00];
/// The setting it writes.
const MIX_WAIT_AT: usize = 0x9ae_9988;
/// The mix (`FUN_1406d8da0(mixer)`) on the audio thread (`FUN_1443ae230`) and on a job worker (`FUN_14537f810`).
const MIX: usize = 0x43a_e2f2;
const MIX_CALL: [u8; 5] = [0xE8, 0xA9, 0xAA, 0x32, 0xFC];
const WORKER_MIX: usize = 0x537_f82d;
const WORKER_MIX_CALL: [u8; 5] = [0xE8, 0x6E, 0x95, 0x35, 0xFB];
const MIX_FN: usize = 0x6d_8da0;
/// `mov dword [rcx + 0xe10], 4`: the blocks in the ring between the mix and the output (`FUN_141e7f580`; every size of the
/// ring and the silence it begins with come from this number).
const RING: usize = 0x1e7_f5bd;
const RING_OLD: [u8; 10] = [0xC7, 0x81, 0x10, 0x0E, 0x00, 0x00, 0x04, 0x00, 0x00, 0x00];
const TITLE_BLOCKS: u32 = 4;
const BLOCKS: u32 = 8;
/// A block of one channel: 256 samples of four bytes.
const BLOCK_BYTES: u32 = 0x400;
/// At the output: a channel's state asked for (`FUN_144d9fb90`), and its samples copied (`FUN_145267620`), each in the
/// output thread's function (`FUN_1443adf30`) and in its twin for an audio thread that puts out itself (`FUN_1443ae310`).
const ASK: usize = 0x43a_e037;
const ASK_CALL: [u8; 5] = [0xE8, 0x54, 0x1B, 0x9F, 0x00];
const ASK_TWIN: usize = 0x43a_e489;
const ASK_TWIN_CALL: [u8; 5] = [0xE8, 0x02, 0x17, 0x9F, 0x00];
const ASK_FN: usize = 0x4d9_fb90;
const COPY: usize = 0x43a_e067;
const COPY_CALL: [u8; 5] = [0xE8, 0xB4, 0x95, 0xEB, 0x00];
const COPY_TWIN: usize = 0x43a_e4b9;
const COPY_TWIN_CALL: [u8; 5] = [0xE8, 0x62, 0x91, 0xEB, 0x00];
/// In a channel's state: the bytes that wait in its ring.
const CHANNEL_USED: usize = 8;
const COPY_FN: usize = 0x526_7620;
/// A mix's 256 samples at 48 kHz.
const MIX_NS: u64 = 5_333_333;

// C3HUNT.
/// Where the audio thread's `Sleep` comes back to in its loop (`FUN_141e95040`; one for all of the loop's ways), and the output
/// thread's in its own (`FUN_1443adc40`): the output holds neither of its locks there.
const MIX_SLEEP: usize = 0x1e9_51bb;
const OUT_SLEEP: usize = 0x43a_ddeb;
/// The audio thread asks whether each stream's ring has 0x400 bytes free (`FUN_145594650(state)`).
const ROOM: usize = 0x1e9_5161;
const ROOM_CALL: [u8; 5] = [0xE8, 0xEA, 0xF4, 0x6F, 0x03];
const ROOM_FN: usize = 0x559_4650;
/// The output thread, without a stream, throws a period of samples away each 9 ms (`FUN_1443ae0f0(state)`).
const DRAIN: usize = 0x43a_ddaf;
const DRAIN_CALL: [u8; 5] = [0xE8, 0x3C, 0x03, 0x00, 0x00];
const DRAIN_FN: usize = 0x43a_e0f0;
const DRAIN_BYTES: u32 = 0x780;
/// The title's lock (`FUN_140004b40`, `FUN_144d9dab0`), which its thread may take twice; the state begins with it.
const LOCK_FN: usize = 0x4b40;
const UNLOCK_FN: usize = 0x4d9_dab0;
/// In the state: how many streams, and of each its channels: how many, and where.
const STREAMS: usize = 0x52c;
const STREAM: usize = 0x58;
const CHANNELS: usize = 0x564;
const CHANNELS_AT: usize = 0x568;
/// Before the state, in the mixer: someone has asked for a new stream, and one is being made.
const ANEW_ASKED: usize = 0x16;
const ANEW_MADE: usize = 0x15;
/// The most blocks a trial can ask for: with a trial the ring is made for as many.
const TRIAL_BLOCKS: u32 = 12;
/// The time before a silent period that its line takes apart, for a ring of 8 blocks.
const SPAN: u64 = 60 * MS;

static BASE: AtomicUsize = AtomicUsize::new(0);
/// The entries asked for (0: the title's own count).
static ASKED: AtomicU32 = AtomicU32::new(0);
/// The most entries in use since the start, and the entities given the default one for want of any (since the last line,
/// since the start).
static PEAK: AtomicU32 = AtomicU32::new(0);
static REFUSED: AtomicU64 = AtomicU64::new(0);
static REFUSED_ALL: AtomicU64 = AtomicU64::new(0);

static MIXES: AtomicU64 = AtomicU64::new(0);
static MIXES_NS: AtomicU64 = AtomicU64::new(0);
static MIX_TOP_NS: AtomicU64 = AtomicU64::new(0);
static MIXES_LONG: AtomicU64 = AtomicU64::new(0);
/// Of the longest mix, the time its thread did not run.
static MIX_TOP_OFF_NS: AtomicU64 = AtomicU64::new(0);
/// The windows after which the mix changes its place (0: never), and those since it did.
static TURN: AtomicU32 = AtomicU32::new(0);
static TURNED: AtomicU32 = AtomicU32::new(0);
/// The ring's blocks as it is made, and those this run uses of them without a trial.
static RING_BLOCKS: AtomicU32 = AtomicU32::new(TITLE_BLOCKS);
static OWN_BLOCKS: AtomicU32 = AtomicU32::new(TITLE_BLOCKS);
/// C3HUNT: the audio thread's way round, and the ids of it and of the output thread.
static LOOP: Turns = Turns::new();
static MIXER: AtomicU32 = AtomicU32::new(0);
static OUT_THREAD: AtomicU32 = AtomicU32::new(0);
/// A stream's ring had room this turn: a mix was made, and the sleep to come is the one after it. (Without a stream there is
/// always room, and what is mixed fills nothing: that sleep stays.)
static ROOMED: AtomicBool = AtomicBool::new(false);
/// The event the output sets once it has taken samples (0: a run without a trial).
static TAKEN: AtomicUsize = AtomicUsize::new(0);
/// The most mixes in a row without a sleep: what fills the longest ring from empty, and as much again for what the output
/// takes meanwhile. (Mixes that find room and fill nothing, without a stream, would leave this thread no end.)
const FILL_ROW: u32 = 2 * TRIAL_BLOCKS;
/// Those so far (the audio thread's own).
static FILL_NOW: AtomicU32 = AtomicU32::new(0);
/// Sleeps after a mix left out; sleeps the output ended, and of those the ones that ended 2 ms or more after their time: the
/// timer had not come by then, or the thread was woken in time and got no processor.
static FILLED: AtomicU64 = AtomicU64::new(0);
static WOKEN: AtomicU64 = AtomicU64::new(0);
static WOKEN_LATE: AtomicU64 = AtomicU64::new(0);
/// The first silent period since the last line.
static SILENCE: Mutex<Option<Silence>> = Mutex::new(None);
static OUTPUT: Output = Output::new();
/// The silent periods since the start.
static SILENT_ALL: AtomicU64 = AtomicU64::new(0);

/// The time before a silent period, taken apart as the next was asked for.
struct Silence {
    span: u64,
    parts: Parts,
    /// The device's periods missed in it.
    missed: bool,
}

/// What the output found in the ring, from its first channel (all have the same number of samples).
struct Output {
    /// A period asked for whose samples have not been copied.
    waiting: AtomicBool,
    /// The bytes that waited at the ask, and those the last period copied took.
    used: AtomicU32,
    need: AtomicU32,
    periods: AtomicU64,
    silent: AtomicU64,
    /// C3HUNT: silent with the title's own ring: one of 4 blocks is kept beside ours, with the same mixes and periods.
    silent_title: AtomicU64,
    title: AtomicU32,
    /// Periods that found no more than the title's whole ring beside what they took (31 ms).
    low: AtomicU64,
    /// The fewest bytes left after a copy.
    left: AtomicU32,
    /// C3HUNT: when the device last asked, and when that period began: its signals merge while the thread stands.
    asked: AtomicU64,
    tick: AtomicU64,
    /// Periods it asked for that the thread did not take, when it last came to that, and the longest time between two asks.
    missed: AtomicU64,
    missed_at: AtomicU64,
    gap_top: AtomicU64,
    /// Without a stream: why (an [`Away`], 0: there is one), the bytes thrown away, for how long, and the streams made anew:
    /// as the output's own wait ended, and as someone asked.
    away: AtomicU32,
    drained: AtomicU64,
    away_ns: AtomicU64,
    anew: [AtomicU64; 2],
}

/// Why the output has no stream.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(u32)]
enum Away {
    /// Its wait for the device passed 100 ms, or a call to it failed (`FUN_1443ade50`, `FUN_1443adf30`): a fault in play.
    Own = 1,
    /// Other code of the title asked for a new one (`FUN_1443ad600`: a device came or went, a setting; once in every start).
    Asked = 2,
    /// None is being made: the sound does not go this way.
    Off = 3,
}

/// The nanoseconds `bytes` of one channel last.
const fn lasts(bytes: u32) -> u64 {
    bytes as u64 * 1_000_000_000 / (4 * 48_000)
}

impl Output {
    const fn new() -> Self {
        Output {
            waiting: AtomicBool::new(false),
            used: AtomicU32::new(0),
            need: AtomicU32::new(480 * 4),
            periods: AtomicU64::new(0),
            silent: AtomicU64::new(0),
            silent_title: AtomicU64::new(0),
            title: AtomicU32::new((TITLE_BLOCKS - 1) * BLOCK_BYTES),
            low: AtomicU64::new(0),
            left: AtomicU32::new(u32::MAX),
            asked: AtomicU64::new(0),
            tick: AtomicU64::new(0),
            missed: AtomicU64::new(0),
            missed_at: AtomicU64::new(0),
            gap_top: AtomicU64::new(0),
            away: AtomicU32::new(0),
            drained: AtomicU64::new(0),
            away_ns: AtomicU64::new(0),
            anew: [const { AtomicU64::new(0) }; 2],
        }
    }

    /// The device asks for a period at `now`; `used` bytes wait. The period before it was silent if nothing was copied for
    /// it: then the time it was asked for, and when the last period missed until then was. (What this ask finds missed lies
    /// after the silent one.)
    fn ask(&self, used: u32, now: u64) -> Option<(u64, u64)> {
        let missed_at = self.missed_at.load(Relaxed);
        let need = self.need.load(Relaxed);
        self.periods.fetch_add(1, Relaxed);
        self.used.store(used, Relaxed);
        self.low.fetch_add(u64::from(used <= need.saturating_add(TITLE_BLOCKS * BLOCK_BYTES)), Relaxed);
        let before = self.asked.swap(now, Relaxed);
        let away = self.away.swap(0, Relaxed);
        if away != 0 {
            // (A new stream comes with a new ring, all but one of its blocks silence.)
            self.title.store((TITLE_BLOCKS - 1) * BLOCK_BYTES, Relaxed);
            self.tick.store(now, Relaxed);
            if before > 0 {
                self.away_ns.fetch_add(now.saturating_sub(before), Relaxed);
                if let Some(anew) = self.anew.get(away as usize - 1) {
                    anew.fetch_add(1, Relaxed);
                }
            }
        } else if before > 0 {
            self.gap_top.fetch_max(now.saturating_sub(before), Relaxed);
            self.periods_between(now, lasts(need).max(1));
        } else {
            self.tick.store(now, Relaxed);
        }
        if !self.title_takes(need) {
            self.silent_title.fetch_add(1, Relaxed);
        }
        let silent = self.waiting.swap(true, Relaxed);
        self.silent.fetch_add(u64::from(silent), Relaxed);
        silent.then_some((before, missed_at))
    }

    /// Which of the device's periods this ask is of, on a grid of `period` that the asks themselves set: an ask before its
    /// time moves it back at once, a late one forward by a 64th, so that two clocks may differ. What lies between was missed.
    /// A late ask alone misses nothing: the next one comes in its own time.
    fn periods_between(&self, now: u64, period: u64) {
        let tick = self.tick.load(Relaxed);
        let since = now.saturating_sub(tick);
        if since < period {
            return self.tick.store(now, Relaxed);
        }
        let n = since / period;
        self.tick.store(tick + n * period + since % period / 64, Relaxed);
        if n > 1 {
            self.missed.fetch_add(n - 1, Relaxed);
            self.missed_at.store(now, Relaxed);
        }
    }

    /// The title's own ring gives up `bytes`; false: it has no more than those.
    fn title_takes(&self, bytes: u32) -> bool {
        self.title.fetch_update(Relaxed, Relaxed, |waits| (waits > bytes).then(|| waits - bytes)).is_ok()
    }

    /// `size` bytes are copied for the period asked for.
    fn copy(&self, size: u32) {
        self.waiting.store(false, Relaxed);
        self.need.store(size, Relaxed);
        self.left.fetch_min(self.used.load(Relaxed).saturating_sub(size), Relaxed);
    }

    /// A block has been mixed.
    fn mixed(&self) {
        let _ = self.title.fetch_update(Relaxed, Relaxed, |waits| Some((waits + BLOCK_BYTES).min(TITLE_BLOCKS * BLOCK_BYTES)));
    }

    /// The output has no stream, for `why`; `thrown`: it throws a period of samples away.
    fn drain(&self, why: Away, thrown: bool) {
        if self.away.load(Relaxed) == 0 {
            self.away.store(why as u32, Relaxed);
        }
        if thrown {
            self.drained.fetch_add(u64::from(DRAIN_BYTES), Relaxed);
            self.title_takes(DRAIN_BYTES);
        }
    }
}

/// A window of the line `c3ch3 sound`, as far as its checks ask for it.
#[derive(Clone, Copy, Debug, Default)]
struct Window {
    ns: u64,
    mixes: u64,
    long: u64,
    periods: u64,
    silent: u64,
    missed: u64,
    /// The bytes a period takes.
    need: u32,
    /// From the last ask before the window to the last in it; `None`: there was none before.
    asked: Option<u64>,
    /// Without a stream: for how long, of streams that are back, the bytes thrown away, and the streams made anew.
    away: u64,
    drained: u64,
    anew: u64,
    /// The ring's size changed in it.
    turned: bool,
    /// The audio thread's turns, if it was there in the window before, and how long it is at the one it has not ended.
    turns: Option<Sums>,
    open: u64,
}

impl Window {
    /// The blocks mixed that no period took: the title threw them away.
    fn blocks_over(&self) -> f64 {
        self.mixes as f64 - self.periods.saturating_sub(self.silent) as f64 * f64::from(self.need) / f64::from(BLOCK_BYTES)
    }

    /// What does not add up: `parts` counts above what they are part of, or no period at all though samples were mixed;
    /// `periods` the periods taken and missed against the time between the asks; `blocks` the blocks no period took against
    /// those seen thrown away; `loop` the turns against the window, and their parts against the turns.
    fn check(&self) -> String {
        let mut bad = Vec::new();
        if self.silent > self.periods || self.long > self.mixes || (self.mixes >= 500 && self.periods == 0 && self.drained == 0) {
            bad.push("parts");
        }
        if let Some(asked) = self.asked {
            let due = asked.saturating_sub(self.away) as f64 / lasts(self.need).max(1) as f64;
            if ((self.periods + self.missed) as f64 - due).abs() > 2.0 {
                bad.push("periods");
            }
            // (The ring itself may be fuller or emptier than at the last line, and a new one begins with silence.)
            let room = if self.turned || self.anew > 0 { 34.0 } else { 10.0 };
            if (self.blocks_over() - self.drained as f64 / f64::from(BLOCK_BYTES)).abs() > room {
                bad.push("blocks");
            }
        }
        if let Some(t) = self.turns {
            let room = t.turn_top + self.open + 10 * MS;
            if t.all.abs_diff(self.ns) > room || (t.mix + t.slept + t.rest).abs_diff(t.all) > room {
                bad.push("loop");
            }
        }
        if bad.is_empty() { "ok".into() } else { bad.join("+") }
    }

    /// Who stood: `away` there was no stream, `output` its thread did not take the device's periods, `mixer` the audio thread
    /// did not come round for 20 ms, or the ring ran dry with neither of the others.
    fn stood(&self) -> String {
        let mut who = Vec::new();
        if self.drained > 0 || self.anew > 0 {
            who.push("away");
        }
        if self.missed > 0 {
            who.push("output");
        }
        if self.turns.is_some_and(|t| t.long > 0) || (self.silent > 0 && who.is_empty()) {
            who.push("mixer");
        }
        if who.is_empty() { "no".into() } else { who.join("+") }
    }
}

fn on(name: &str) -> bool {
    !std::env::var(name).is_ok_and(|v| v.trim() == "0")
}

/// The ring's blocks for `LARP_SOUND_RING`: 8 unless it says another number; 0, or less than the title's 4: the title's.
fn blocks(asked: Option<&str>) -> u32 {
    asked.and_then(|v| v.trim().parse::<u32>().ok()).unwrap_or(BLOCKS).clamp(TITLE_BLOCKS, 32)
}

/// The windows of 5 s between two changes of the mix's place, for `LARP_MIX_OWN=alternate:<seconds>`.
fn turn(asked: Option<&str>) -> u32 {
    asked.and_then(|v| v.trim().strip_prefix("alternate:")?.trim().parse::<u32>().ok()).map_or(0, |s| (s / 5).max(1))
}

/// The pool's count for a region of `region` bytes: at least the title's `was`, up to `asked`, no more than fits after
/// what the title puts before the pool (`FUN_140cc8170`: one block of `kib[0]`, two of `kib[1]`, a heap of `kib[2]`, each
/// block rounded up to 0x80 bytes; the pool starts on a whole entry and its end is rounded up too).
fn entries(region: u64, kib: [u32; 3], was: u32, asked: u32) -> u32 {
    let up = |bytes: u64| (bytes + 0x7F) & !0x7F;
    let bytes = |kib: u32| u64::from(kib) << 10;
    let before = up(bytes(kib[0])) + 2 * up(bytes(kib[1])) + bytes(kib[2]);
    let room = region.saturating_sub(before + ENTRY + 0x7F) / ENTRY;
    if was == 0 { 0 } else { was.max(asked.min(u32::try_from(room).unwrap_or(u32::MAX))) }
}

/// In place of the layout's call: the pool's count raised in the caller's copy of the sizes, then the layout.
extern "system" fn layout(sizes: *mut u32, bytes: usize, count: usize) {
    let base = BASE.load(Acquire);
    // SAFETY: the caller's copy of the eight sizes on its stack (dwords: the pool's count at 6, before it the two blocks
    // and after it the heap of its region), and the region's bytes, which the layout itself compares with.
    let (region, kib, was) = unsafe {
        (*((base + REGION) as *const u64), [*sizes.add(4), *sizes.add(5), *sizes.add(7)], *sizes.add(6))
    };
    let now = entries(region, kib, was, ASKED.load(Relaxed));
    if now > was {
        // SAFETY: as above.
        unsafe { sizes.add(6).write(now) };
    }
    tracing::info!(
        "c3ch3 instances: the title's pool of instance data has {was} entries, now {now} (its region {} KiB; \
         LARP_INSTANCE_POOL=0: its own)",
        region >> 10
    );
    // SAFETY: the function the call named, with its arguments.
    let original: extern "system" fn(*mut u32, usize, usize) = unsafe { std::mem::transmute(base + LAYOUT_FN) };
    original(sizes, bytes, count);
}

/// The entries in use by a pool's head.
fn in_use(head: u64) -> u32 {
    (head >> 17) as u32 & 0x1_FFFF
}

/// The pool's entries in use and its count; `None` before it is made.
///
/// # Safety
/// `base` is the title's image.
unsafe fn pool(base: usize) -> Option<(u32, u32)> {
    // SAFETY: the title's global, null or the pool, which lives as long as the world.
    unsafe {
        let pool = *((base + POOL) as *const usize);
        (pool != 0).then(|| {
            let head = (*((pool + POOL_HEAD) as *const AtomicU64)).load(Relaxed);
            (in_use(head), *((pool + POOL_COUNT) as *const u32))
        })
    }
}

/// In place of the taking of an entry: the title's, or its default entry when the pool is nearly empty.
extern "system" fn taken(index: *mut u32) -> *mut u8 {
    thread_local! {
        /// Where the caller writes the data of an entity without an entry of its own.
        static NOWHERE: UnsafeCell<[u64; 8]> = const { UnsafeCell::new([0; 8]) };
    }
    let base = BASE.load(Acquire);
    // SAFETY: the title's image.
    if let Some((used, count)) = unsafe { pool(base) } {
        if used > PEAK.load(Relaxed) {
            PEAK.fetch_max(used, Relaxed);
        }
        if used + SPARE >= count {
            REFUSED.fetch_add(1, Relaxed);
            // SAFETY: the caller's index, and the title's default one, which it never frees. The caller writes the
            // entry's 0x30 bytes at the address given and keeps only the index.
            unsafe { index.write(*((base + DEFAULT_ENTRY) as *const u32)) };
            return NOWHERE.with(|n| n.get().cast());
        }
    }
    // SAFETY: the function the call named, with its argument.
    let original: extern "system" fn(*mut u32) -> *mut u8 = unsafe { std::mem::transmute(base + TAKE_FN) };
    original(index)
}

/// The cycles the calling thread has run.
fn cycles() -> u64 {
    let mut c = 0;
    // SAFETY: the calling thread's own pseudo handle and an out parameter.
    unsafe {
        windows_sys::Win32::System::WindowsProgramming::QueryThreadCycleTime(
            windows_sys::Win32::System::Threading::GetCurrentThread(),
            &mut c,
        )
    };
    c
}

fn this_thread() -> u32 {
    // SAFETY: a plain query.
    unsafe { windows_sys::Win32::System::Threading::GetCurrentThreadId() }
}

/// Around a mix, on the audio thread or on a job worker.
extern "system" fn mixed(mixer: usize) {
    // SAFETY: the function the call named, with its argument.
    let original: extern "system" fn(usize) = unsafe { std::mem::transmute(BASE.load(Acquire) + MIX_FN) };
    // SAFETY: every processor the title runs on has the counter.
    let clock = || unsafe { std::arch::x86_64::_rdtsc() };
    // (On a job worker, `LARP_MIX_OWN=0`, it is no part of the audio thread's way round.)
    let own = MIXER.load(Relaxed) == this_thread();
    let (began, ran, at) = (Instant::now(), cycles(), clock());
    if own {
        LOOP.note(Step::Mixes, 0, ns_of(began));
    }
    original(mixer);
    let (ran, all) = (cycles().saturating_sub(ran), clock().saturating_sub(at));
    let ended = Instant::now();
    if own {
        LOOP.note(Step::Mixed, 0, ns_of(ended));
    }
    OUTPUT.mixed();
    let ns = ended.duration_since(began).as_nanos() as u64;
    MIXES.fetch_add(1, Relaxed);
    MIXES_NS.fetch_add(ns, Relaxed);
    MIXES_LONG.fetch_add(u64::from(ns > MIX_NS), Relaxed);
    if ns > MIX_TOP_NS.fetch_max(ns, Relaxed) {
        let off = all.saturating_sub(ran) as f64 / all.max(1) as f64;
        MIX_TOP_OFF_NS.store((ns as f64 * off) as u64, Relaxed);
    }
}

extern "system" fn asked(a: usize, b: usize, c: usize) -> usize {
    // SAFETY: the function the call named, with its arguments and answer.
    let original: extern "system" fn(usize, usize, usize) -> usize =
        unsafe { std::mem::transmute(BASE.load(Acquire) + ASK_FN) };
    let channel = original(a, b, c);
    // (Null: the stream has no such channel, so none is missed.)
    if c as u32 == 0 && channel != 0 {
        // SAFETY: the channel's state, whose count the caller reads next.
        let used = unsafe { (*((channel + CHANNEL_USED) as *const AtomicU32)).load(Relaxed) };
        if let Some((silent, missed_at)) = OUTPUT.ask(used, ns_of(Instant::now())) {
            keep(silent, missed_at);
        }
    }
    channel
}

/// The period asked for at `at` went out silent: the time before it, for the line; `missed_at`: when a period was last
/// missed by then. (On the output thread, which waits for nobody: where the line is just being written, that time is not
/// kept.)
fn keep(at: u64, missed_at: u64) {
    if let Ok(mut kept) = SILENCE.try_lock()
        && kept.is_none()
    {
        // (A longer ring runs dry later after the stop.)
        let span = SPAN + lasts(blocks_now().saturating_sub(BLOCKS) * BLOCK_BYTES);
        let from = at.saturating_sub(span);
        *kept = Some(Silence { span, parts: LOOP.between(from, at), missed: missed_at > from });
    }
}

/// The blocks the ring may hold now.
fn blocks_now() -> u32 {
    let made = RING_BLOCKS.load(Relaxed);
    trial::value(trial::Name::SoundRing).map_or(OWN_BLOCKS.load(Relaxed), |v| v as u32).clamp(TITLE_BLOCKS, made.max(TITLE_BLOCKS))
}

/// The most bytes that wait in any stream's first channel, under the title's lock (`then` too).
///
/// # Safety
/// `state` is the title's, the argument of the function hooked.
unsafe fn waiting<R>(state: usize, then: impl FnOnce(u32) -> R) -> R {
    let base = BASE.load(Acquire);
    // SAFETY: the title's lock at the state's start and its two functions, on a thread of the title's.
    let (lock, unlock): (extern "system" fn(usize) -> usize, extern "system" fn(usize)) =
        unsafe { (std::mem::transmute(base + LOCK_FN), std::mem::transmute(base + UNLOCK_FN)) };
    lock(state);
    // SAFETY: the streams' channels, which are remade under that lock only.
    let most = unsafe {
        let streams = (*((state + STREAMS) as *const u32)).min(2) as usize;
        (0..streams)
            .map(|i| state + i * STREAM)
            .filter(|s| *((s + CHANNELS) as *const u32) > 0)
            .map(|s| *((s + CHANNELS_AT) as *const usize))
            .filter(|&channel| channel != 0)
            .map(|channel| (*((channel + CHANNEL_USED) as *const AtomicU32)).load(Relaxed))
            .max()
            .unwrap_or(0)
    };
    let result = then(most);
    unlock(state);
    result
}

/// In place of the audio thread's question for room (a run with a trial alone): the title's answer, and no where the ring
/// holds what the trial lets it.
extern "system" fn room(state: usize) -> u32 {
    // SAFETY: the function the call named, with its argument; the caller looks at the answer's lowest byte.
    let original: extern "system" fn(usize) -> u32 = unsafe { std::mem::transmute(BASE.load(Acquire) + ROOM_FN) };
    let blocks = blocks_now();
    let mut there = original(state) as u8 != 0;
    if there && blocks < RING_BLOCKS.load(Relaxed) {
        // SAFETY: the caller's state.
        there = unsafe { waiting(state, |used| used + BLOCK_BYTES <= blocks * BLOCK_BYTES) };
    }
    // SAFETY: a count in the caller's state; one just remade is seen a turn later.
    let streams = unsafe { (*((state + STREAMS) as *const AtomicU32)).load(Relaxed) };
    ROOMED.store(there && streams > 0, Relaxed);
    u32::from(there)
}

/// Around the output's throwing away of a period of samples.
extern "system" fn drained(state: usize) {
    // SAFETY: two of the mixer's flags, before the state it holds.
    let flag = |before: usize| unsafe { *((state - before) as *const u8) } & 1 != 0;
    let why = match (flag(ANEW_MADE), flag(ANEW_ASKED)) {
        (false, _) => Away::Off,
        (true, true) => Away::Asked,
        (true, false) => Away::Own,
    };
    // SAFETY: the function the call named, with its argument; the caller's state.
    let original: extern "system" fn(usize) = unsafe { std::mem::transmute(BASE.load(Acquire) + DRAIN_FN) };
    let thrown = unsafe {
        waiting(state, |used| {
            original(state);
            used > DRAIN_BYTES
        })
    };
    OUTPUT.drain(why, thrown);
}

/// C3HUNT: the title's `Sleep(ms)` from `place` (`modules/waits.rs`), where that is one of the sound's two threads; false:
/// another's. Both are time-critical, and what times the title's other sleeps takes locks that threads of less hold.
#[inline]
pub(crate) fn sound_sleep(place: usize, ms: u32) -> bool {
    match place {
        MIX_SLEEP if BASE.load(Relaxed) != 0 => mixer_sleeps(ms),
        OUT_SLEEP if BASE.load(Relaxed) != 0 => output_sleeps(ms),
        _ => return false,
    }
    true
}

fn mixer_sleeps(ms: u32) {
    use windows_sys::Win32::System::Threading::{Sleep, WaitForSingleObject};
    let me = this_thread();
    if MIXER.load(Relaxed) != me {
        MIXER.store(me, Relaxed);
    }
    let after_mix = ROOMED.load(Relaxed);
    ROOMED.store(false, Relaxed);
    let began = ns_of(Instant::now());
    let row = if after_mix { FILL_NOW.load(Relaxed) + 1 } else { 0 };
    FILL_NOW.store(row % (FILL_ROW + 1), Relaxed);
    if after_mix && row <= FILL_ROW && trial::on(trial::Name::SoundFill, false) {
        // The loop asks for room at once: another mix, or none and 1 ms.
        LOOP.note(Step::Sleeps, 0, began);
        LOOP.note(Step::Woke, 0, began);
        FILLED.fetch_add(1, Relaxed);
        return;
    }
    LOOP.note(Step::Sleeps, ms, began);
    let taken = TAKEN.load(Relaxed);
    // SAFETY: the title's own wait, or as long a one on our event.
    let woken = unsafe {
        if taken != 0 && trial::on(trial::Name::SoundWake, false) {
            WaitForSingleObject(taken as _, ms) == windows_sys::Win32::Foundation::WAIT_OBJECT_0
        } else {
            Sleep(ms);
            false
        }
    };
    let back = ns_of(Instant::now());
    LOOP.note(Step::Woke, 0, back);
    if woken {
        WOKEN.fetch_add(1, Relaxed);
        WOKEN_LATE.fetch_add(u64::from(back >= began + (u64::from(ms) + 2) * MS), Relaxed);
    }
}

/// The output thread at its loop's end: the period's samples are out of the ring, and its locks free.
fn output_sleeps(ms: u32) {
    let me = this_thread();
    if OUT_THREAD.load(Relaxed) != me {
        OUT_THREAD.store(me, Relaxed);
    }
    let taken = TAKEN.load(Relaxed);
    // SAFETY: our event, never closed, and the title's own wait.
    unsafe {
        if taken != 0 && trial::on(trial::Name::SoundWake, false) {
            windows_sys::Win32::System::Threading::SetEvent(taken as _);
        }
        windows_sys::Win32::System::Threading::Sleep(ms);
    }
}

/// For the watch (`soundwatch.rs`): what each of the two threads is at.
#[cfg(feature = "monitors")]
pub(crate) mod watched {
    use super::{Acquire, LOOP, MIXER, OUT_THREAD, OUTPUT, Relaxed, lasts};
    use crate::soundloop::{Now, Parts};

    /// The audio thread's id (0: not seen yet), and what it is at.
    pub(crate) fn mixer() -> (u32, Option<Now>) {
        (MIXER.load(Relaxed), LOOP.now())
    }

    pub(crate) fn went_on(index: u64) -> Option<u64> {
        LOOP.went_on(index)
    }

    pub(crate) fn parts(from: u64, to: u64) -> Parts {
        LOOP.between(from, to)
    }

    /// The output thread's id (0: not seen yet), when the device last asked, and when it will again; `None`: it has not
    /// yet, or there is no stream.
    pub(crate) fn output() -> (u32, Option<(u64, u64)>) {
        let asked = OUTPUT.asked.load(Acquire);
        let there = asked > 0 && OUTPUT.away.load(Relaxed) == 0;
        (OUT_THREAD.load(Relaxed), there.then(|| (asked, asked + lasts(OUTPUT.need.load(Relaxed)))))
    }
}

extern "system" fn copied(a: usize, b: usize, c: usize, d: usize) {
    if d as u32 == 0 {
        OUTPUT.copy(c as u32);
    }
    // SAFETY: as above.
    let original: extern "system" fn(usize, usize, usize, usize) =
        unsafe { std::mem::transmute(BASE.load(Acquire) + COPY_FN) };
    original(a, b, c, d);
}

fn instances_line() {
    // SAFETY: the title's image, stored before the line was asked for.
    let Some((used, count)) = (unsafe { pool(BASE.load(Acquire)) }) else { return };
    let peak = PEAK.load(Relaxed);
    let refused = REFUSED.swap(0, Relaxed);
    let all = REFUSED_ALL.fetch_add(refused, Relaxed) + refused;
    tracing::info!(
        target: "larp_hle::dropit",
        "c3ch3 instances: in_use={used} peak={peak} of={count} refused={refused} refused_all={all} check={}",
        // (An entry is refused only close to the count, and none is in use past it.)
        if used <= count && (all == 0 || peak + SPARE >= count) { "ok" } else { "pool" },
    );
    if refused > 0 {
        tracing::warn!(
            "c3ch3 instances: {refused} entities got the title's default instance data in 5 s: its pool of {count} is full"
        );
    }
}

/// What the window before the line's ended with.
#[derive(Clone, Copy, Default)]
struct Before {
    at: u64,
    asked: u64,
    turns: u64,
    state: (u32, bool, bool),
    /// The line has said that no period is asked for.
    said: bool,
}

fn sound_line() {
    static BEFORE: Mutex<Option<Before>> = Mutex::new(None);
    let [mixes, ns, top, off, long, periods, silent, silent_title, low, missed, gap_top, drained, away] = [
        &MIXES,
        &MIXES_NS,
        &MIX_TOP_NS,
        &MIX_TOP_OFF_NS,
        &MIXES_LONG,
        &OUTPUT.periods,
        &OUTPUT.silent,
        &OUTPUT.silent_title,
        &OUTPUT.low,
        &OUTPUT.missed,
        &OUTPUT.gap_top,
        &OUTPUT.drained,
        &OUTPUT.away_ns,
    ]
    .map(|n| n.swap(0, Relaxed));
    let [filled, woken, woken_late, anew, anew_asked] =
        [&FILLED, &WOKEN, &WOKEN_LATE, &OUTPUT.anew[0], &OUTPUT.anew[1]].map(|n| n.swap(0, Relaxed));
    let turns = LOOP.take();
    let all = SILENT_ALL.fetch_add(silent, Relaxed) + silent;
    let left = OUTPUT.left.swap(u32::MAX, Relaxed);
    let xma = crate::modules::audio::counts();
    // SAFETY: the title's setting, which it reads at each mix.
    let wait = unsafe { &*((BASE.load(Acquire) + MIX_WAIT_AT) as *const AtomicU32) };
    let held = wait.load(Relaxed);
    let (now, asked) = (ns_of(Instant::now()), OUTPUT.asked.load(Relaxed));
    let state = (blocks_now(), trial::on(trial::Name::SoundFill, false), trial::on(trial::Name::SoundWake, false));
    let mut kept = BEFORE.lock().unwrap_or_else(|e| e.into_inner());
    let before = kept.unwrap_or_default();
    let none = mixes >= 500 && periods == 0 && asked > 0;
    let w = Window {
        ns: now.saturating_sub(before.at),
        mixes,
        long,
        periods,
        silent,
        missed,
        need: OUTPUT.need.load(Relaxed),
        asked: (before.asked > 0).then(|| asked.saturating_sub(before.asked)),
        away,
        drained,
        anew: anew + anew_asked,
        turned: kept.is_some() && state != before.state,
        turns: (before.turns > 0).then_some(turns),
        // (A turn begins as the thread wakes; the last one's parts so far are at most what it is at now and a turn.)
        open: LOOP.now().map_or(0, |at| now.saturating_sub(at.due)),
    };
    *kept = Some(Before { at: now, asked, turns: turns.turns, state, said: none });
    drop(kept);
    let us = |ns: u64| ns / 1000;
    let ms = |ns: u64| ns as f64 / MS as f64;
    let stood = w.stood();
    tracing::info!(
        target: "larp_hle::dropit",
        "c3ch3 sound: own={} blocks={} fill={} wake={} turned={} mixes={mixes} mix_us={:.0} mix_top_us={} mix_top_off_us={} \
         mixes_long={long} out_periods={periods} out_silent={silent} out_silent_all={all} out_silent_title={silent_title} \
         out_low={low} out_left_ms={} out_missed={missed} out_gap_top_us={} out_drained_blocks={:.1} out_away_ms={:.0} \
         out_anew={anew} out_anew_asked={anew_asked} loop_n={} loop_ms={:.0} loop_mix_ms={:.0} loop_ask_ms={:.0} \
         loop_sleep_ms={:.0} loop_rest_ms={:.1} loop_top_us={} loops_long={} sleep_over_top_us={} sleeps_late={} \
         wake_to_mix_top_us={} filled={filled} woken={woken} woken_late={woken_late} xma_reads={} xma_pass_top_us={} \
         xma_rest_top_us={} xma_lock_top_us={} xma_dry={} xma_dry_top_us={} stood={stood} check={}",
        u8::from(held == 0),
        state.0,
        u8::from(state.1),
        u8::from(state.2),
        u8::from(w.turned),
        us(ns) as f64 / mixes.max(1) as f64,
        us(top),
        us(off),
        if left == u32::MAX { "-".into() } else { format!("{:.1}", ms(lasts(left))) },
        us(gap_top),
        w.blocks_over(),
        ms(away),
        turns.turns,
        ms(turns.all),
        ms(turns.mix),
        ms(turns.asked),
        ms(turns.slept),
        ms(turns.rest),
        us(turns.turn_top),
        turns.long,
        us(turns.over_top),
        turns.late,
        us(turns.rest_top),
        xma.reads,
        xma.pass_us,
        xma.rest_us,
        xma.wait_us,
        xma.dry,
        xma.dry_us,
        w.check(),
    );
    if silent > 0 {
        let silence = SILENCE.lock().unwrap_or_else(|e| e.into_inner()).take();
        let how = silence.map_or_else(
            || "what came before is not kept".into(),
            |s| {
                let taken = if s.missed { "not all taken" } else { "all taken" };
                format!("the {:.0} ms before the first: {}; the device's periods in them {taken}", ms(s.span), s.parts)
            },
        );
        tracing::warn!(
            "c3ch3 sound: {silent} of {periods} periods of 10 ms went out silent in 5 s: the ring had run dry (a crackle); \
             stood: {stood}; {how}"
        );
    }
    // (Most runs make one stream anew 38 to 100 s in, and it is not heard as a fault: a run's first is none, whoever asked.)
    static ANEW_ALL: AtomicU64 = AtomicU64::new(0);
    if ANEW_ALL.fetch_add(anew + anew_asked, Relaxed) + anew + anew_asked > 1 && anew > 0 {
        tracing::warn!(
            "c3ch3 sound: the title made its sound's stream anew {anew} times in 5 s, {:.0} ms without sound: the output had \
             waited over 100 ms for the device, or a call to it had failed",
            ms(away)
        );
    }
    if none && !before.said {
        tracing::warn!("c3ch3 sound: the device asked for nothing in 5 s while {mixes} blocks were mixed: no sound goes out");
    }
    // (That a period nobody took is heard is not shown: release builds count it alone.)
    if cfg!(feature = "monitors") && missed > 0 && silent == 0 {
        tracing::warn!(
            "c3ch3 sound: {missed} periods of the device went by in 5 s and the title's output did not come for them, {:.1} ms \
             between two at the most",
            ms(gap_top)
        );
    }
    let turn = TURN.load(Relaxed);
    if turn > 0 && TURNED.fetch_add(1, Relaxed) + 1 >= turn {
        TURNED.store(0, Relaxed);
        wait.store(if held == 0 { u32::from(MIX_WAIT_OLD[6]) } else { 0 }, Relaxed);
    }
}

/// Places the hooks (`LARP_INSTANCE_POOL=0`: the pool's count is the title's, an empty one still no crash;
/// `LARP_SOUND_RING=<blocks>`: the sound's ring, 0 the title's; `LARP_MIX_OWN=0`: the mix goes to the job workers,
/// `alternate:<seconds>`: by turns). Call before the title runs.
pub fn install(blake3_hex: &str, base: usize) {
    if blake3_hex != BUILD {
        tracing::warn!("title patch: another build of the title: its instance pool and its sound mix stay as they are");
        return;
    }
    BASE.store(base, Release);
    ASKED.store(if on("LARP_INSTANCE_POOL") { ENTRIES_ASKED } else { 0 }, Relaxed);
    ns_of(Instant::now());
    let mut calls: Vec<(&str, usize, &[u8; 5], usize)> = vec![
        ("the instance pool's count", LAYOUT, &LAYOUT_CALL, layout as *const () as usize),
        ("the instance pool's entries", TAKE, &TAKE_CALL, taken as *const () as usize),
        ("the sound mix's time", MIX, &MIX_CALL, mixed as *const () as usize),
        ("the sound mix's time on a worker", WORKER_MIX, &WORKER_MIX_CALL, mixed as *const () as usize),
        ("the sound's periods", ASK, &ASK_CALL, asked as *const () as usize),
        ("the sound's samples", COPY, &COPY_CALL, copied as *const () as usize),
        ("the sound's periods on the audio thread", ASK_TWIN, &ASK_TWIN_CALL, asked as *const () as usize),
        ("the sound's samples on the audio thread", COPY_TWIN, &COPY_TWIN_CALL, copied as *const () as usize),
        ("the sound thrown away without a stream", DRAIN, &DRAIN_CALL, drained as *const () as usize),
    ];
    // C3HUNT: what a trial switches; without one the loop stays the title's.
    if trial::there() {
        calls.push(("the sound ring's room", ROOM, &ROOM_CALL, room as *const () as usize));
        // SAFETY: an unnamed event of our own, reset by the wait it ends.
        let event = unsafe { windows_sys::Win32::System::Threading::CreateEventW(std::ptr::null(), 0, 0, std::ptr::null()) };
        TAKEN.store(event as usize, Relaxed);
    }
    let mut roomed = false;
    for (what, at, call, hook) in calls {
        // SAFETY: the call's bytes are compared; each hook has the signature of the function the call named and lives as
        // long as the process; no title code runs yet.
        match unsafe { larp_loader::call_site(base + at, call, hook) } {
            Ok(()) => roomed |= at == ROOM,
            Err(e) => tracing::warn!("title patch: {what} at title+{at:#x} not placed: {e}; it stays the title's"),
        }
    }
    let own = blocks(std::env::var("LARP_SOUND_RING").ok().as_deref());
    let blocks = if roomed { own.max(TRIAL_BLOCKS) } else { own };
    if blocks != TITLE_BLOCKS {
        let mut new = RING_OLD;
        new[6] = blocks as u8;
        // SAFETY: the instruction's bytes are compared and only its number changes; no title code runs yet.
        match unsafe { larp_loader::patch(base + RING, &RING_OLD, &new) } {
            Ok(()) => {
                RING_BLOCKS.store(blocks, Relaxed);
                OWN_BLOCKS.store(own, Relaxed);
                tracing::info!(
                    "title patch: the sound's ring holds {own} blocks of 5.3 ms, the title's {TITLE_BLOCKS} (title+{RING:#x}; LARP_SOUND_RING=0: its own){}",
                    if roomed { format!("; made for {blocks}, so that a trial's soundring= can change it") } else { String::new() }
                );
            }
            Err(e) => tracing::warn!("title patch: the sound's ring at title+{RING:#x} not patched: {e}"),
        }
    }
    TURN.store(turn(std::env::var("LARP_MIX_OWN").ok().as_deref()), Relaxed);
    if on("LARP_MIX_OWN") {
        // SAFETY: the instruction's bytes are compared and only its number changes; no title code runs yet.
        match unsafe { larp_loader::patch(base + MIX_WAIT, &MIX_WAIT_OLD, &MIX_WAIT_NEW) } {
            Ok(()) => tracing::info!("title patch: the audio thread mixes the sound itself (title+{MIX_WAIT:#x}; LARP_MIX_OWN=0: a job worker)"),
            Err(e) => tracing::warn!("title patch: the sound mix's wait at title+{MIX_WAIT:#x} not patched: {e}"),
        }
    } else {
        tracing::info!("title patch: the sound mix goes to the job workers, as the title has it (LARP_MIX_OWN=0)");
    }
    larp_gpu::threadset::each_step(instances_line);
    larp_gpu::threadset::each_step(sound_line);
    #[cfg(feature = "monitors")]
    crate::soundwatch::start();
}

#[cfg(test)]
mod tests {
    use super::*;

    fn target(at: usize, call: &[u8; 5]) -> usize {
        assert_eq!(call[0], 0xE8);
        (at + 5).wrapping_add_signed(i32::from_le_bytes([call[1], call[2], call[3], call[4]]) as isize)
    }

    #[test]
    fn the_calls_name_the_functions_the_hooks_call() {
        assert_eq!(target(LAYOUT, &LAYOUT_CALL), LAYOUT_FN);
        assert_eq!(target(TAKE, &TAKE_CALL), TAKE_FN);
        assert_eq!(target(MIX, &MIX_CALL), MIX_FN);
        assert_eq!(target(WORKER_MIX, &WORKER_MIX_CALL), MIX_FN);
        assert_eq!([target(ASK, &ASK_CALL), target(ASK_TWIN, &ASK_TWIN_CALL)], [ASK_FN; 2]);
        assert_eq!([target(COPY, &COPY_CALL), target(COPY_TWIN, &COPY_TWIN_CALL)], [COPY_FN; 2]);
        assert_eq!((target(ROOM, &ROOM_CALL), target(DRAIN, &DRAIN_CALL)), (ROOM_FN, DRAIN_FN));
        // The wait's instruction writes the title's setting, and only its number differs.
        let at = i32::from_le_bytes([MIX_WAIT_OLD[2], MIX_WAIT_OLD[3], MIX_WAIT_OLD[4], MIX_WAIT_OLD[5]]);
        assert_eq!((MIX_WAIT + 10).wrapping_add_signed(at as isize), MIX_WAIT_AT);
        let differ: Vec<usize> = (0..10).filter(|&i| MIX_WAIT_OLD[i] != MIX_WAIT_NEW[i]).collect();
        assert_eq!(differ, [6]);
        assert_eq!(u32::from_le_bytes([RING_OLD[6], RING_OLD[7], RING_OLD[8], RING_OLD[9]]), TITLE_BLOCKS);
    }

    #[test]
    fn the_sound_switches_read_as_written() {
        assert_eq!([None, Some("0"), Some("6"), Some("x"), Some("99")].map(blocks), [8, 4, 6, 8, 32]);
        assert_eq!([None, Some("0"), Some("1"), Some("alternate:20"), Some("alternate:1")].map(turn), [0, 0, 0, 4, 1]);
    }

    /// What [`play`] ends with.
    struct Played {
        silent: u64,
        silent_title: u64,
        low: u64,
        left: f64,
        missed: u64,
        /// The time before each silent period.
        parts: Vec<Parts>,
    }

    /// The title's rule at both ends of the ring, written from its code, for 20 s with one mix of `long` ms in each second,
    /// every other 3.1 ms. `FUN_141e95040`: a block is mixed if one is free, and then it sleeps 4.333 ms less the mix's time,
    /// 0 to 5.333, cut to whole ms (title+0x1e9517d), else 1 ms; a sleep ends at the first whole millisecond past it.
    /// `FUN_1443adf30`: 480 samples each 10 ms, if more than those wait. `fill`: without the sleep after a mix.
    fn play(blocks: u32, long: f64, fill: bool) -> Played {
        const NEED: u32 = 480 * 4;
        let ns = |ms: f64| (ms * 1e6) as u64 + 100 * MS;
        let (out, turns) = (Output::new(), Turns::new());
        let (mut used, mut now, mut due, mut mixes) = ((blocks - 1) * BLOCK_BYTES, 0.0f64, 10.0f64, 0u32);
        let mut parts = Vec::new();
        let mut until = |to: f64, used: &mut u32| {
            while due <= to {
                if let Some((at, _)) = out.ask(*used, ns(due)) {
                    parts.push(turns.between(at - SPAN, at));
                }
                if *used > NEED {
                    out.copy(NEED);
                    *used -= NEED;
                }
                due += 10.0;
            }
        };
        while now < 20_000.0 {
            turns.note(Step::Woke, 0, ns(now));
            let room = blocks * BLOCK_BYTES - used >= BLOCK_BYTES;
            let mut asked = 1.0;
            if room {
                mixes += 1;
                let mix = if mixes.is_multiple_of(187) { long } else { 3.1 };
                turns.note(Step::Mixes, 0, ns(now));
                until(now + mix, &mut used);
                now += mix;
                used += BLOCK_BYTES;
                out.mixed();
                turns.note(Step::Mixed, 0, ns(now));
                asked = (4.333 - mix).clamp(0.0, 5.333).trunc();
            }
            if fill && room {
                asked = 0.0;
            }
            turns.note(Step::Sleeps, asked as u32, ns(now));
            if asked > 0.0 {
                let to = (now + asked).ceil();
                until(to, &mut used);
                now = to;
            }
        }
        Played {
            silent: out.silent.load(Relaxed),
            silent_title: out.silent_title.load(Relaxed),
            low: out.low.load(Relaxed),
            left: f64::from(out.left.load(Relaxed)) / 4.0 / 48.0,
            missed: out.missed.load(Relaxed),
            parts,
        }
    }

    /// The longest mixes of run c3ch3run1 empty the title's ring and not ours, and the counters tell both.
    #[test]
    fn a_long_mix_is_heard_with_the_titles_ring_and_not_with_ours() {
        let title = play(TITLE_BLOCKS, 19.2, false);
        assert!(title.silent >= 15 && title.silent_title == title.silent, "{} {}", title.silent, title.silent_title);
        let ours = play(BLOCKS, 19.2, false);
        // (Up to 10 ms left is the edge: the next period would have found no more than it takes.)
        assert!(ours.silent == 0 && ours.left > 10.0, "{} {}", ours.silent, ours.left);
        // Without a long mix neither is silent; with one longer than ours holds, ours is too.
        for blocks in [TITLE_BLOCKS, BLOCKS] {
            let calm = play(blocks, 3.1, false);
            assert_eq!((calm.silent, calm.silent_title, calm.missed), (0, 0, 0));
        }
        assert!(play(BLOCKS, 60.0, false).silent > 0);
        // C3HUNT: a stop of 45 ms is heard with 8 blocks and not with 12.
        assert!(play(BLOCKS, 45.0, false).silent > 15 && play(TRIAL_BLOCKS, 45.0, false).silent == 0);
    }

    /// C3HUNT: the ring of 4 kept beside ours goes silent as often as a real one with the same stops, and the periods that find
    /// ours low, which the line gave for it before, are several times as many. Without the sleep after a mix there are fewer.
    #[test]
    fn the_titles_ring_beside_ours_is_a_true_one() {
        for long in [19.2, 25.0, 35.0, 45.0] {
            let (real, ours, filled) = (play(TITLE_BLOCKS, long, false), play(BLOCKS, long, false), play(BLOCKS, long, true));
            assert!(ours.silent_title.abs_diff(real.silent) <= 3, "{long}: {} for {}", ours.silent_title, real.silent);
            assert!(ours.low > 3 * real.silent, "{long}: {} for {}", ours.low, real.silent);
            assert!(filled.low * 3 < ours.low && filled.silent <= ours.silent, "{long}: {} {}", filled.low, ours.low);
        }
    }

    /// C3HUNT: the time before a silent period adds up, and its longest stretch is the mix that emptied the ring.
    #[test]
    fn a_silent_period_s_parts_name_the_stop() {
        let played = play(BLOCKS, 60.0, false);
        assert_eq!(played.parts.len() as u64, played.silent);
        for parts in &played.parts {
            assert_eq!((parts.sum(), parts.unknown), (SPAN, 0), "{parts}");
            assert!(parts.longest.0 == Step::Mixes && parts.longest.1 > 25 * MS, "{parts}");
        }
    }

    /// Asks at these milliseconds; the periods missed.
    fn missed(at: &[f64]) -> u64 {
        let out = Output::new();
        for ms in at {
            out.ask(8 * BLOCK_BYTES, (ms * 1e6) as u64);
        }
        assert_eq!(out.periods.load(Relaxed), at.len() as u64);
        out.missed.load(Relaxed)
    }

    /// C3HUNT: only signals that merged are missed: a late ask is none, nor are two clocks that differ.
    #[test]
    fn the_device_s_periods_nobody_took_are_counted() {
        assert_eq!(missed(&[100.0, 110.1, 120.0, 129.9, 140.2, 150.0]), 0);
        // Late, and the next in its own time.
        assert_eq!(missed(&[100.0, 110.0, 128.0, 130.0, 140.0]), 0);
        // The signals of 120, 130 and 140 found the thread standing until 145: one is taken, two are not.
        assert_eq!(missed(&[100.0, 110.0, 145.0, 150.0, 160.0]), 2);
        for period in [9.999, 10.0, 10.001] {
            let asks: Vec<f64> = (0..60_000).map(|i| 100.0 + f64::from(i) * period + f64::from(i % 7) * 0.02).collect();
            assert_eq!(missed(&asks), 0, "{period}");
        }
    }

    /// C3HUNT: a stream made anew misses nothing: it is counted with who asked for it, and the time without one.
    #[test]
    fn a_stream_made_anew_is_told_from_an_output_that_stood() {
        let out = Output::new();
        // Before the first period: the title's own beginning.
        out.drain(Away::Own, false);
        out.ask(8 * BLOCK_BYTES, 100 * MS);
        assert_eq!(out.anew.each_ref().map(|n| n.load(Relaxed)), [0, 0]);
        for (why, at) in [(Away::Own, 300), (Away::Asked, 500), (Away::Off, 700)] {
            out.ask(8 * BLOCK_BYTES, (at - 160) * MS);
            for _ in 0..10 {
                out.drain(why, true);
            }
            // (The flags change while the stream is made: the first look counts.)
            out.drain(Away::Off, false);
            out.ask(8 * BLOCK_BYTES, at * MS);
        }
        assert_eq!(out.anew.each_ref().map(|n| n.load(Relaxed)), [1, 1]);
        assert_eq!((out.away_ns.load(Relaxed), out.drained.load(Relaxed)), (3 * 160 * MS, 30 * 0x780));
        // (140, 340 and 540 ms: 4 periods after the ask before each, none of them taken.)
        assert_eq!(out.missed.load(Relaxed), 3 * 3);
    }

    #[test]
    fn a_window_says_who_stood_and_what_does_not_add_up() {
        let turns = Sums { turns: 1000, all: 5000 * MS, mix: 2500 * MS, slept: 2400 * MS, rest: 100 * MS, turn_top: 8 * MS, ..Sums::default() };
        let calm = Window {
            ns: 5000 * MS,
            mixes: 938,
            periods: 500,
            need: 1920,
            asked: Some(5000 * MS),
            turns: Some(turns),
            ..Window::default()
        };
        assert_eq!((calm.stood(), calm.check()), ("no".into(), "ok".into()));
        // The audio thread stood in its sleep, 35 ms; two periods silent, and the ring still low at the line.
        let long = Sums { turn_top: 40 * MS, long: 1, late: 1, ..turns };
        let mixer = Window { mixes: 930, silent: 2, turns: Some(long), ..calm };
        assert_eq!((mixer.stood(), mixer.check()), ("mixer".into(), "ok".into()));
        // The output stood, alone and with the audio thread.
        let output = Window { periods: 497, missed: 3, mixes: 932, ..calm };
        assert_eq!((output.stood(), output.check()), ("output".into(), "ok".into()));
        assert_eq!(Window { turns: Some(long), ..output }.stood(), "output+mixer");
        // The stream was away for 160 ms, and the title threw 19 periods away.
        let away = Window { periods: 484, away: 160 * MS, anew: 1, drained: 19 * 0x780, mixes: 943, ..calm };
        assert_eq!((away.stood(), away.check()), ("away".into(), "ok".into()));
        // Missed and not counted, blocks gone and nobody saw them thrown away, turns that fill half of the window, no period.
        assert_eq!(Window { missed: 0, ..output }.check(), "periods");
        assert_eq!(Window { mixes: 970, ..calm }.check(), "blocks");
        assert_eq!(Window { turns: Some(Sums { all: 2500 * MS, ..turns }), ..calm }.check(), "loop");
        assert_eq!(Window { mixes: 938, need: 1920, ..Window::default() }.check(), "parts");
    }

    /// Held by the tests that put a made-up image at [`BASE`].
    static IMAGE: Mutex<()> = Mutex::new(());
    /// The title's lock, held or not, and what the stand-ins of its functions saw.
    static HELD: AtomicU32 = AtomicU32::new(0);
    static SEEN: Mutex<Vec<&str>> = Mutex::new(Vec::new());

    extern "system" fn lock(state: usize) -> usize {
        HELD.fetch_add(1, Relaxed);
        state
    }
    extern "system" fn unlock(_: usize) {
        HELD.fetch_sub(1, Relaxed);
    }
    /// The title's: 0x400 bytes free in a ring of 12 blocks. (Above the lowest byte the answer holds anything.)
    extern "system" fn title_room(state: usize) -> u32 {
        SEEN.lock().unwrap().push("room");
        // SAFETY: the test's state below.
        let used = unsafe { *((*((state + CHANNELS_AT) as *const usize) + CHANNEL_USED) as *const u32) };
        0xAB00 | u32::from(used + BLOCK_BYTES <= TRIAL_BLOCKS * BLOCK_BYTES)
    }
    extern "system" fn title_drain(_: usize) {
        SEEN.lock().unwrap().push(if HELD.load(Relaxed) > 0 { "drain, locked" } else { "drain" });
    }

    /// The hooks with stand-ins for the title's functions at their places in a made-up image: the ring's limit, what the output
    /// throws away and why, and the two threads' sleeps.
    #[test]
    fn the_hooks_ask_the_title_and_hold_its_lock() {
        use windows_sys::Win32::System::Memory::{MEM_COMMIT, MEM_RESERVE, PAGE_EXECUTE_READWRITE, VirtualAlloc};
        let _image = IMAGE.lock().unwrap_or_else(|e| e.into_inner());
        assert!(!sound_sleep(MIX_SLEEP, 0) && !sound_sleep(OUT_SLEEP, 0));
        // SAFETY: a range of the test's own; `jmp [rip]` and the address at each function's place.
        let base = unsafe {
            let base = VirtualAlloc(std::ptr::null(), 0x600_0000, MEM_RESERVE, PAGE_EXECUTE_READWRITE) as usize;
            assert_ne!(base, 0);
            for (at, to) in [
                (LOCK_FN, lock as *const () as usize),
                (UNLOCK_FN, unlock as *const () as usize),
                (ROOM_FN, title_room as *const () as usize),
                (DRAIN_FN, title_drain as *const () as usize),
            ] {
                assert!(!VirtualAlloc((base + at) as _, 16, MEM_COMMIT, PAGE_EXECUTE_READWRITE).is_null());
                ((base + at) as *mut [u8; 6]).write_unaligned([0xFF, 0x25, 0, 0, 0, 0]);
                ((base + at + 6) as *mut usize).write_unaligned(to);
            }
            base
        };
        // One stream of one channel, and the mixer's flags before its state.
        let channel = [0u64, 0];
        let mixer = vec![0u64; 0x100];
        let state = mixer.as_ptr() as usize + 0x40;
        let used = |bytes: u32| unsafe { ((channel.as_ptr() as usize + CHANNEL_USED) as *mut u32).write_volatile(bytes) };
        let flags = |made: u8, asked: u8| unsafe {
            ((state - ANEW_MADE) as *mut u8).write_volatile(made);
            ((state - ANEW_ASKED) as *mut u8).write_volatile(asked);
        };
        // SAFETY: inside the test's own state.
        unsafe {
            ((state + STREAMS) as *mut u32).write(1);
            ((state + CHANNELS) as *mut u32).write(1);
            ((state + CHANNELS_AT) as *mut usize).write(channel.as_ptr() as usize);
        }
        RING_BLOCKS.store(TRIAL_BLOCKS, Relaxed);
        OWN_BLOCKS.store(BLOCKS, Relaxed);
        BASE.store(base, Release);

        // Made for 12 blocks, the ring takes 8: the title finds room and the limit does not.
        for (blocks, there) in [(7, 1), (8, 0), (11, 0), (12, 0)] {
            used(blocks * BLOCK_BYTES);
            assert_eq!((room(state), HELD.load(Relaxed)), (there, 0), "{blocks}");
        }
        assert_eq!(std::mem::take(&mut *SEEN.lock().unwrap()), ["room"; 4]);

        // No stream: the reason is the one of the first look, and only a whole period thrown away counts.
        for (bytes, made, by_other) in [(DRAIN_BYTES, 1, 0), (DRAIN_BYTES + 1, 1, 1), (4 * DRAIN_BYTES, 0, 0)] {
            used(bytes);
            flags(made, by_other);
            drained(state);
        }
        assert_eq!(std::mem::take(&mut *SEEN.lock().unwrap()), ["drain, locked"; 3]);
        assert_eq!((OUTPUT.away.load(Relaxed), OUTPUT.drained.load(Relaxed)), (Away::Own as u32, 2 * u64::from(DRAIN_BYTES)));

        // The sleeps: the two threads' are kept here, any other's is not; the turn is noted.
        assert!(!sound_sleep(0x1234, 0));
        let began = Instant::now();
        assert!(sound_sleep(MIX_SLEEP, 20) && sound_sleep(OUT_SLEEP, 0));
        assert!(began.elapsed().as_millis() >= 19);
        assert_eq!([MIXER.load(Relaxed), OUT_THREAD.load(Relaxed)], [this_thread(); 2]);
        let now = LOOP.now().unwrap();
        assert_eq!((now.step, now.index), (Step::Woke, 1));
        BASE.store(0, Release);
    }

    /// The title's sizes (`gameconfig`: 16 MiB, 1 MiB, 18 MiB, 20,000 entries) and region, as in the crash dumps, where
    /// the pool begins at 0x2400000.
    #[test]
    fn the_pool_is_raised_only_into_room_there_is() {
        let kib = [0x4000, 0x400, 0x4800];
        assert_eq!(entries(0x2F0_0000, kib, 20_000, ENTRIES_ASKED), 40_000);
        assert_eq!(entries(0x2F0_0000, kib, 20_000, 0), 20_000);
        // No more than fits: the pool's end, rounded up, stays inside the region.
        for region in [0x240_0000 + 1_500_000, 0x240_0000 + 1_000_000, 0x24E_A600 + 0xAF] {
            let n = entries(region, kib, 20_000, ENTRIES_ASKED);
            assert!((20_000..40_000).contains(&n), "{n}");
            assert!(0x240_0000 + 0x2F + u64::from(n) * ENTRY + 0x7F <= region, "{n}");
        }
        // Never lowered, and no pool where the title makes none.
        assert_eq!(entries(0x100_0000, kib, 20_000, ENTRIES_ASKED), 20_000);
        assert_eq!(entries(0x2F0_0000, kib, 50_000, ENTRIES_ASKED), 50_000);
        assert_eq!(entries(0x2F0_0000, kib, 0, ENTRIES_ASKED), 0);
        // The hand-back lists' room, and the title's own limit of a pool.
        assert!(ENTRIES_ASKED <= 40_000 && u64::from(ENTRIES_ASKED) * ENTRY < 0x60_0000);
    }

    /// A stand-in for the image with the pool's globals, and the title's own taker written as it is.
    #[test]
    fn an_empty_pool_gives_the_default_entry_and_never_null() {
        #[repr(C)]
        struct Pool {
            flags: usize,
            memory: usize,
            items: usize,
            head: AtomicU64,
            stride: u32,
            count: u32,
        }
        assert_eq!((std::mem::offset_of!(Pool, head), std::mem::offset_of!(Pool, count)), (POOL_HEAD, POOL_COUNT));
        let made = Pool { flags: 0, memory: 0, items: 0, head: AtomicU64::new(0), stride: 0x30, count: 1000 };
        // Three in use, the fourth next, a generation above.
        let head = |used: u64, next: u64| 7u64 << 34 | used << 17 | next;
        assert_eq!((in_use(head(3, 4)), in_use(head(0x1_FFFF, 0x1_FFFF)), in_use(0)), (3, 0x1_FFFF, 0));

        // The globals lie far apart: the pages are only reserved, and the two that are read committed.
        use windows_sys::Win32::System::Memory::{
            MEM_COMMIT, MEM_RELEASE, MEM_RESERVE, PAGE_EXECUTE_READWRITE, PAGE_READWRITE, VirtualAlloc, VirtualFree,
        };
        let _image = IMAGE.lock().unwrap_or_else(|e| e.into_inner());
        // SAFETY: memory of ours, freed at the end; the code written is whole instructions.
        unsafe {
            let image = VirtualAlloc(std::ptr::null(), 0x900_0000, MEM_RESERVE, PAGE_READWRITE);
            assert!(!image.is_null());
            let base = image as usize;
            for at in [POOL, DEFAULT_ENTRY] {
                assert!(!VirtualAlloc((base + at) as *const _, 8, MEM_COMMIT, PAGE_READWRITE).is_null());
            }
            assert!(!VirtualAlloc((base + TAKE_FN) as *const _, 16, MEM_COMMIT, PAGE_EXECUTE_READWRITE).is_null());
            // The title's taker: `mov dword [rcx], 5; mov eax, 0x1234; ret`.
            let code = [0xC7u8, 0x01, 5, 0, 0, 0, 0xB8, 0x34, 0x12, 0, 0, 0xC3];
            std::ptr::copy_nonoverlapping(code.as_ptr(), (base + TAKE_FN) as *mut u8, code.len());
            *((base + DEFAULT_ENTRY) as *mut u32) = 77;
            BASE.store(base, Release);

            // No pool yet, then one with room: the title's own answer.
            let mut index = 0u32;
            assert_eq!((pool(base), taken(&mut index) as usize, index), (None, 0x1234, 5));
            *((base + POOL) as *mut usize) = &raw const made as usize;
            made.head.store(head(u64::from(1000 - SPARE - 1), 900), Relaxed);
            index = 0;
            assert_eq!((pool(base), taken(&mut index) as usize, index), (Some((871, 1000)), 0x1234, 5));
            assert_eq!((REFUSED.load(Relaxed), PEAK.load(Relaxed)), (0, 871));

            // Nearly empty, and empty (the free list's end): the default entry and somewhere to write.
            for used in [1000 - SPARE, 1000] {
                made.head.store(head(u64::from(used), 0x1_FFFF), Relaxed);
                index = 0;
                let at = taken(&mut index);
                assert!(!at.is_null() && at as usize != 0x1234 && index == 77);
                std::ptr::write_bytes(at, 0xFF, ENTRY as usize);
            }
            assert_eq!((REFUSED.load(Relaxed), PEAK.load(Relaxed)), (2, 1000));
            BASE.store(0, Release);
            VirtualFree(image, 0, MEM_RELEASE);
        }
    }
}
