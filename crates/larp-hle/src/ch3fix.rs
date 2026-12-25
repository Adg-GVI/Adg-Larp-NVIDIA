//! CGBJ C3CH3: the faults of the user's play of 2026-12-24 (chapter 3, two hours), on the one build whose bytes these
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
//! **The sound's ring.** The title's audio thread mixes blocks of 256 samples (5.3 ms) into a ring of 4 blocks, whenever
//! one is free; its output thread (`FUN_1443adc40`, `FUN_1443adf30`) takes 480 samples each 10 ms when the device asks.
//! With no more than those 480 there it copies nothing, and the device plays 10 ms of silence: a crackle. After a taking
//! as few as 320 samples are left, so one mix of 10 ms can be enough; in run c3ch3run1 mixes took up to 19 ms. Now 8
//! blocks (`LARP_SOUND_RING`), for which a mix must take 30 ms; the sound comes 21 ms later.
//!
//! **The sound mix on its own thread.** The audio thread (time-critical) gives each mix to a job worker, sleeps 2 ms, and
//! waits if a worker has begun it (`FUN_1443ae230`). Here the job workers run at normal priority under our recording
//! threads (the cuts `jobs`, `level`, `side`), so a worker put aside in mid-mix holds the sound up. The wait set to 0 is
//! the title's own other way: the audio thread mixes at once, itself.
//!
//! **The counters** (`c3ch3 sound`, every five seconds): each mix's time, and at the output the periods the device asked
//! for, those that went out silent, and those that would have with the title's 4 blocks.

use std::cell::UnsafeCell;
use std::sync::atomic::{
    AtomicBool, AtomicU32, AtomicU64, AtomicUsize, Ordering::Acquire, Ordering::Relaxed, Ordering::Release,
};
use std::time::Instant;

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
/// The ring's blocks.
static RING_BLOCKS: AtomicU32 = AtomicU32::new(TITLE_BLOCKS);
static OUTPUT: Output = Output::new();
/// The silent periods since the start.
static SILENT_ALL: AtomicU64 = AtomicU64::new(0);

/// What the output found in the ring, from its first channel (all have the same number of samples).
struct Output {
    /// A period asked for whose samples have not been copied.
    waiting: AtomicBool,
    /// The bytes that waited at the ask.
    used: AtomicU32,
    periods: AtomicU64,
    silent: AtomicU64,
    /// Silent with the title's own ring, which is always the added blocks emptier.
    silent_title: AtomicU64,
    /// The fewest bytes left after a copy.
    left: AtomicU32,
}

impl Output {
    const fn new() -> Self {
        Output {
            waiting: AtomicBool::new(false),
            used: AtomicU32::new(0),
            periods: AtomicU64::new(0),
            silent: AtomicU64::new(0),
            silent_title: AtomicU64::new(0),
            left: AtomicU32::new(u32::MAX),
        }
    }

    /// The device asks for a period; `used` bytes wait. The period before it was silent if nothing was copied for it.
    fn ask(&self, used: u32) {
        self.periods.fetch_add(1, Relaxed);
        self.used.store(used, Relaxed);
        if self.waiting.swap(true, Relaxed) {
            self.silent.fetch_add(1, Relaxed);
            self.silent_title.fetch_add(1, Relaxed);
        }
    }

    /// `size` bytes are copied for the period asked for, from a ring of `blocks`.
    fn copy(&self, size: u32, blocks: u32) {
        self.waiting.store(false, Relaxed);
        let used = self.used.load(Relaxed);
        let added = blocks.saturating_sub(TITLE_BLOCKS) * BLOCK_BYTES;
        self.silent_title.fetch_add(u64::from(used <= size.saturating_add(added)), Relaxed);
        self.left.fetch_min(used.saturating_sub(size), Relaxed);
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

/// Around a mix, on the audio thread or on a job worker.
extern "system" fn mixed(mixer: usize) {
    // SAFETY: the function the call named, with its argument.
    let original: extern "system" fn(usize) = unsafe { std::mem::transmute(BASE.load(Acquire) + MIX_FN) };
    // SAFETY: every processor the title runs on has the counter.
    let clock = || unsafe { std::arch::x86_64::_rdtsc() };
    let (began, ran, at) = (Instant::now(), cycles(), clock());
    original(mixer);
    let (ran, all) = (cycles().saturating_sub(ran), clock().saturating_sub(at));
    let ns = began.elapsed().as_nanos() as u64;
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
        OUTPUT.ask(unsafe { (*((channel + CHANNEL_USED) as *const AtomicU32)).load(Relaxed) });
    }
    channel
}

extern "system" fn copied(a: usize, b: usize, c: usize, d: usize) {
    if d as u32 == 0 {
        OUTPUT.copy(c as u32, RING_BLOCKS.load(Relaxed));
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

fn sound_line() {
    let [mixes, ns, top, off, long, periods, silent, silent_title] = [
        &MIXES,
        &MIXES_NS,
        &MIX_TOP_NS,
        &MIX_TOP_OFF_NS,
        &MIXES_LONG,
        &OUTPUT.periods,
        &OUTPUT.silent,
        &OUTPUT.silent_title,
    ]
    .map(|n| n.swap(0, Relaxed));
    let all = SILENT_ALL.fetch_add(silent, Relaxed) + silent;
    let left = OUTPUT.left.swap(u32::MAX, Relaxed);
    let xma = crate::modules::audio::counts();
    // SAFETY: the title's setting, which it reads at each mix.
    let wait = unsafe { &*((BASE.load(Acquire) + MIX_WAIT_AT) as *const AtomicU32) };
    let held = wait.load(Relaxed);
    tracing::info!(
        target: "larp_hle::dropit",
        "c3ch3 sound: own={} blocks={} mixes={mixes} mix_us={:.0} mix_top_us={} mix_top_off_us={} mixes_long={long} \
         out_periods={periods} out_silent={silent} out_silent_all={all} out_silent_title={silent_title} out_left_ms={} \
         xma_reads={} xma_pass_top_us={} xma_rest_top_us={} xma_lock_top_us={} check={}",
        u8::from(held == 0),
        RING_BLOCKS.load(Relaxed),
        ns as f64 / 1e3 / mixes.max(1) as f64,
        top / 1000,
        off / 1000,
        if left == u32::MAX { "-".into() } else { format!("{:.1}", f64::from(left) / 4.0 / 48.0) },
        xma.reads,
        xma.pass_us,
        xma.rest_us,
        xma.wait_us,
        // (Periods are asked for while anything is mixed; a silent one is said at the next ask.)
        if silent <= silent_title && silent <= periods && long <= mixes && (mixes < 500 || periods > 0) { "ok" } else { "parts" },
    );
    if silent > 0 {
        tracing::warn!("c3ch3 sound: {silent} of {periods} periods of 10 ms went out silent in 5 s: the ring had run dry (a crackle)");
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
    let calls: [(&str, usize, &[u8; 5], usize); 8] = [
        ("the instance pool's count", LAYOUT, &LAYOUT_CALL, layout as *const () as usize),
        ("the instance pool's entries", TAKE, &TAKE_CALL, taken as *const () as usize),
        ("the sound mix's time", MIX, &MIX_CALL, mixed as *const () as usize),
        ("the sound mix's time on a worker", WORKER_MIX, &WORKER_MIX_CALL, mixed as *const () as usize),
        ("the sound's periods", ASK, &ASK_CALL, asked as *const () as usize),
        ("the sound's samples", COPY, &COPY_CALL, copied as *const () as usize),
        ("the sound's periods on the audio thread", ASK_TWIN, &ASK_TWIN_CALL, asked as *const () as usize),
        ("the sound's samples on the audio thread", COPY_TWIN, &COPY_TWIN_CALL, copied as *const () as usize),
    ];
    for (what, at, call, hook) in calls {
        // SAFETY: the call's bytes are compared; each hook has the signature of the function the call named and lives as
        // long as the process; no title code runs yet.
        if let Err(e) = unsafe { larp_loader::call_site(base + at, call, hook) } {
            tracing::warn!("title patch: {what} at title+{at:#x} not placed: {e}; it stays the title's");
        }
    }
    let blocks = blocks(std::env::var("LARP_SOUND_RING").ok().as_deref());
    if blocks != TITLE_BLOCKS {
        let mut new = RING_OLD;
        new[6] = blocks as u8;
        // SAFETY: the instruction's bytes are compared and only its number changes; no title code runs yet.
        match unsafe { larp_loader::patch(base + RING, &RING_OLD, &new) } {
            Ok(()) => {
                RING_BLOCKS.store(blocks, Relaxed);
                tracing::info!(
                    "title patch: the sound's ring holds {blocks} blocks of 5.3 ms, the title's {TITLE_BLOCKS} (title+{RING:#x}; LARP_SOUND_RING=0: its own)"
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

    /// The title's rule at both ends of the ring, written from its code (`FUN_141e95040`: a block is mixed whenever one
    /// is free, else 1 ms of sleep; `FUN_1443adf30`: 480 samples each 10 ms, if more than those wait), for 20 s with one
    /// mix of `long` ms in each second, every other 3.1 ms. Gives the silent periods, those the title's ring would have
    /// had, and the fewest ms left.
    fn play(blocks: u32, long: f64) -> (u64, u64, f64) {
        const NEED: u32 = 480 * 4;
        let out = Output::new();
        let (mut used, mut now, mut due, mut mixes) = ((blocks - 1) * BLOCK_BYTES, 0.0f64, 10.0f64, 0u32);
        while now < 20_000.0 {
            let full = blocks * BLOCK_BYTES - used < BLOCK_BYTES;
            mixes += u32::from(!full);
            now += if full { 1.0 } else if mixes % 187 == 0 { long } else { 3.1 };
            while due <= now {
                out.ask(used);
                if used > NEED {
                    out.copy(NEED, blocks);
                    used -= NEED;
                }
                due += 10.0;
            }
            used += if full { 0 } else { BLOCK_BYTES };
        }
        let left = out.left.load(Relaxed);
        (out.silent.load(Relaxed), out.silent_title.load(Relaxed), f64::from(left) / 4.0 / 48.0)
    }

    /// The longest mixes of run c3ch3run1 empty the title's ring and not ours, and the counters tell both.
    #[test]
    fn a_long_mix_is_heard_with_the_titles_ring_and_not_with_ours() {
        let (silent, title, _) = play(TITLE_BLOCKS, 19.2);
        assert!(silent >= 15 && title == silent, "{silent} {title}");
        let (silent, title, left) = play(BLOCKS, 19.2);
        assert!(silent == 0 && title >= 15 && left > 5.0, "{silent} {title} {left}");
        // Without a long mix neither is silent; with one longer than ours holds, ours is too.
        for blocks in [TITLE_BLOCKS, BLOCKS] {
            assert_eq!((play(blocks, 3.1).0, play(blocks, 3.1).1), (0, 0));
        }
        assert!(play(BLOCKS, 60.0).0 > 0);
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
            VirtualFree(image, 0, MEM_RELEASE);
        }
    }
}
