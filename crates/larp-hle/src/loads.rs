//! CGBJ C3LMB: the threads that read the world in, awake on a full processor.
//!
//! Three of the title's threads carry a load: the one that hands reads to
//! DirectStorage and sees them end, the one that finishes them, and the
//! loader that takes a load from state to state. The title's code asks for
//! priority 0 or the default and its thread table then gives the first two
//! the idle priority and the loader one below normal: on the console they
//! have their own processors (the masks). Here every processor is taken by
//! threads above them, so a finished read waits to be seen and the next one
//! to be handed over, while our storage workers stand idle: roads and fronts
//! stay their far stand-ins for seconds after a landing or a fast drive. The
//! part `awake` of the cut `lmb` runs the three at normal, never above, and
//! gives them the title's own priority back where it is off.
//!
//! The line of the cut says how often the reading thread came round and for
//! how long it did not (`read_*`), how many of its eight batches were on
//! their way, and how long a load is in each of the loader's states
//! (`FUN_142593560`: 1 and 2 its memory, 3 and 4 its read, 6 and 7 the
//! unpacking, 10 what it depends on, 12 its making).
//! `docs/topics/lmb-ports.md` "The reading threads".

use std::collections::HashMap;
use std::ffi::c_void;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering::Relaxed};
use std::time::Instant;

use windows_sys::Win32::Foundation::{CloseHandle, FILETIME};
use windows_sys::Win32::System::Threading::{
    GetThreadId, GetThreadPriority, GetThreadTimes, OpenThread, SetThreadPriority, THREAD_PRIORITY_NORMAL,
    THREAD_QUERY_INFORMATION, THREAD_SET_INFORMATION,
};

/// What the title's threads begin with: FUN_142215ea0, given a block whose first word is the function the thread is for.
const BEGIN: usize = 0x221_5EA0;
/// Those functions: FUN_142a8b060 (makes the stream, then reads in FUN_142a8b840), FUN_142a8b700 (finishes what was
/// read) and 0x142592c40 (the loader).
const THREADS: [usize; 3] = [0x2A8_B060, 0x2A8_B700, 0x259_2C40];
/// `THREAD_PRIORITY_ERROR_RETURN`.
const NO_PRIORITY: i32 = i32::MAX;

#[derive(Clone, Copy)]
struct Kept {
    thread: usize,
    /// The title's own priority; `None` until the thread is first raised (the title sets it after the thread is made).
    own: Option<i32>,
    /// The processor time it had taken at the last line, in 100 ns.
    ran: u64,
}
static KEPT: Mutex<[Option<Kept>; 3]> = Mutex::new([None; 3]);
static BASE: AtomicUsize = AtomicUsize::new(0);

/// `start(loads)`: FUN_1454427b0, once a streaming step: hands the loader what is wanted, as many as may be open.
const START: usize = 0x544_27B0;
/// push rbp, r15, r14, r13, r12, rsi, rdi, rbx.
const START_BEGINS: [u8; 12] = [0x55, 0x41, 0x57, 0x41, 0x56, 0x41, 0x55, 0x41, 0x54, 0x56, 0x57, 0x53];
static START_OWN: AtomicUsize = AtomicUsize::new(0);
/// Of its object: the loads open (a copy the same step takes just before), and the lists of those wanted: how many
/// lists, where, how far apart, and each one's count.
const OPEN: usize = 0x1_6528;
const LISTS: usize = 0x1_670C;
const LISTS_AT: usize = 0x1_6710;
const LIST_BYTES: usize = 0x2CA8;
const LIST_COUNT: usize = 0x14;

/// `ended(stream)`: FUN_142a8bfc0, once a round of the reading thread, which waits 1 ms at most: takes the batches that
/// have ended.
const ENDED: usize = 0x2A8_BFC0;
/// push r15, r14, r13, r12, rsi, rdi, rbp, rbx.
const ENDED_BEGINS: [u8; 12] = [0x41, 0x57, 0x41, 0x56, 0x41, 0x55, 0x41, 0x54, 0x56, 0x57, 0x55, 0x53];
static ENDED_OWN: AtomicUsize = AtomicUsize::new(0);
/// Of its object: the batches on their way, of the title's [`BATCHES`].
const ON_THEIR_WAY: usize = 0x12_639C;
const BATCHES: u32 = 8;
/// A round later than this was kept waiting: it has 1 ms to sleep and its own work.
const LATE_US: u64 = 5_000;

/// `state(load, state)`: FUN_142591de0, all of it.
const STATE: usize = 0x259_1DE0;
const STATE_IS: [u8; 15] = [0x8B, 0x41, 0x08, 0x83, 0xE2, 0x1F, 0x83, 0xE0, 0xE0, 0x09, 0xD0, 0x89, 0x41, 0x08, 0xC3];
/// The state in which a load is made and waits for the frame that takes it.
const MADE: usize = 13;

/// Steps; loads open, wanted.
static SEEN: [AtomicU64; 3] = [const { AtomicU64::new(0) }; 3];
/// Rounds of the reading thread; microseconds between them: all, those over [`LATE_US`], the longest, with all batches
/// on their way; batches on their way times the microseconds.
static ROUNDS: [AtomicU64; 6] = [const { AtomicU64::new(0) }; 6];
/// The last round and the batches on their way then.
static ROUND: Mutex<Option<(Instant, u32)>> = Mutex::new(None);
/// Loads that left each state, and the microseconds they were in it.
static LEFT: [[AtomicU64; 2]; 32] = [const { [const { AtomicU64::new(0) }; 2] }; 32];
static SINCE: Mutex<Option<HashMap<u32, (u8, Instant)>>> = Mutex::new(None);

/// Which of [`THREADS`] a new thread is that begins at `start` with `block`.
///
/// # Safety
/// `block` is what the title gave the thread: for [`BEGIN`] a block of the title's.
unsafe fn which(base: usize, start: usize, block: usize) -> Option<usize> {
    if base == 0 || start != base + BEGIN || block == 0 {
        return None;
    }
    // SAFETY: the caller's.
    let entry = unsafe { (block as *const usize).read_unaligned() };
    THREADS.iter().position(|&t| base + t == entry)
}

/// The title made `thread` to run `start(block)`; not running yet, or its block still its own.
pub(crate) fn thread_made(thread: *mut c_void, start: usize, block: usize) {
    if thread.is_null() {
        return;
    }
    // SAFETY: the title's own block, just made.
    let Some(n) = (unsafe { which(BASE.load(Relaxed), start, block) }) else { return };
    // SAFETY: a handle the title just made; ours stays open, as the thread runs as long as the game.
    let own = unsafe { OpenThread(THREAD_SET_INFORMATION | THREAD_QUERY_INFORMATION, 0, GetThreadId(thread)) };
    if own.is_null() {
        return;
    }
    let was = KEPT.lock().unwrap_or_else(|e| e.into_inner())[n].replace(Kept { thread: own as usize, own: None, ran: 0 });
    if let Some(was) = was {
        // SAFETY: our own handle, used under the lock only.
        unsafe { CloseHandle(was.thread as _) };
    }
}

/// The priority a thread of the title's `own` has: at least normal while `on`.
fn level(own: i32, on: bool) -> i32 {
    if on { own.max(THREAD_PRIORITY_NORMAL) } else { own }
}

/// Every frame: the three threads as the part has them.
pub(crate) fn frame(on: bool) {
    static IS: AtomicU64 = AtomicU64::new(0);
    // (Off is what the title does; a thread made since the last change is caught within 64 frames.)
    static FRAMES: AtomicU64 = AtomicU64::new(0);
    let same = IS.swap(on.into(), Relaxed) == u64::from(on);
    if same && !FRAMES.fetch_add(1, Relaxed).is_multiple_of(64) {
        return;
    }
    for kept in KEPT.lock().unwrap_or_else(|e| e.into_inner()).iter_mut().flatten() {
        let thread = kept.thread as *mut c_void;
        // SAFETY: our own handle, with the rights to ask and to set.
        unsafe {
            let is = GetThreadPriority(thread);
            if is == NO_PRIORITY {
                continue;
            }
            // (First met: what the title gave it.)
            let own = match kept.own {
                Some(own) => own,
                None if on => *kept.own.insert(is),
                None => continue,
            };
            if is != level(own, on) {
                SetThreadPriority(thread, level(own, on));
            }
        }
    }
}

unsafe extern "C" fn start(streaming: *mut u8) {
    // SAFETY: the title's object, on the thread and in the step that own these fields.
    unsafe {
        let field = |at: usize| streaming.add(at).cast::<u32>().read_volatile();
        let lists = streaming.add(LISTS_AT).cast::<*const u8>().read_volatile();
        let n = if lists.is_null() { 0 } else { field(LISTS) as usize };
        let wanted = (0..n).map(|i| u64::from(lists.add(i * LIST_BYTES + LIST_COUNT).cast::<u32>().read_volatile())).sum::<u64>();
        for (seen, v) in SEEN.iter().zip([1, field(OPEN).into(), wanted]) {
            seen.fetch_add(v, Relaxed);
        }
        std::mem::transmute::<usize, unsafe extern "C" fn(*mut u8)>(START_OWN.load(Relaxed))(streaming);
    }
}

/// What a round adds to [`ROUNDS`], `us` after the one before it, which left `batches` on their way.
fn round(us: u64, batches: u32) -> [u64; 6] {
    [1, us, if us > LATE_US { us } else { 0 }, us, if batches >= BATCHES { us } else { 0 }, us * u64::from(batches)]
}

unsafe extern "C" fn ended(stream: *mut u8) {
    // SAFETY: the title's object, on the one thread that has it.
    let batches = unsafe {
        std::mem::transmute::<usize, unsafe extern "C" fn(*mut u8)>(ENDED_OWN.load(Relaxed))(stream);
        stream.add(ON_THEIR_WAY).cast::<u32>().read_volatile()
    };
    let now = Instant::now();
    let was = ROUND.lock().unwrap_or_else(|e| e.into_inner()).replace((now, batches));
    let Some((at, before)) = was else { return };
    let add = round(now.duration_since(at).as_micros() as u64, before);
    for (i, (sum, v)) in ROUNDS.iter().zip(add).enumerate() {
        if i == 3 {
            sum.fetch_max(v, Relaxed);
        } else {
            sum.fetch_add(v, Relaxed);
        }
    }
}

/// In place of FUN_142591de0.
unsafe extern "C" fn state(load: *mut u32, to: u32) {
    // SAFETY: the loader's own entry, on its thread.
    let (id, was) = unsafe {
        let at = load.add(2);
        let was = at.read();
        at.write(was & !0x1F | to & 0x1F);
        (load.read(), was & 0x1F)
    };
    let mut since = SINCE.lock().unwrap_or_else(|e| e.into_inner());
    let since = since.get_or_insert_default();
    let now = Instant::now();
    if let Some((state, at)) = since.remove(&id)
        && u32::from(state) == was
    {
        let us = now.duration_since(at).as_micros() as u64;
        for (n, v) in LEFT[was as usize].iter().zip([1, us]) {
            n.fetch_add(v, Relaxed);
        }
    }
    if (to & 0x1F) as usize != MADE {
        since.insert(id, ((to & 0x1F) as u8, now));
    } else {
        LEFT[MADE][0].fetch_add(1, Relaxed);
        crate::steps::add(crate::steps::MADE, 1);
    }
}

/// The three threads: the priority each has now, and the processor time each took since the last line.
fn threads() -> (String, String) {
    let mut kept = KEPT.lock().unwrap_or_else(|e| e.into_inner());
    let (at, ran): (Vec<String>, Vec<String>) = kept
        .iter_mut()
        .map(|kept| {
            let Some(kept) = kept else { return ("-".to_owned(), "-".to_owned()) };
            let thread = kept.thread as *mut c_void;
            let mut t = [FILETIME { dwLowDateTime: 0, dwHighDateTime: 0 }; 4];
            let [made, end, kernel, user] = &mut t;
            // SAFETY: our own handle, with the right to ask; places of ours.
            let (is, known) = unsafe { (GetThreadPriority(thread), GetThreadTimes(thread, made, end, kernel, user) != 0) };
            let ticks = |t: FILETIME| u64::from(t.dwHighDateTime) << 32 | u64::from(t.dwLowDateTime);
            let now = if known { ticks(t[2]) + ticks(t[3]) } else { kept.ran };
            let took = now - std::mem::replace(&mut kept.ran, now).min(now);
            (is.to_string(), format!("{:.0}", took as f64 / 1e4))
        })
        .unzip();
    (at.join(","), ran.join(","))
}

/// What was loaded since the last line.
pub(crate) fn said() -> String {
    let [steps, open, wanted] = std::array::from_fn(|i| SEEN[i].swap(0, Relaxed));
    let each = |n: u64| n as f64 / steps.max(1) as f64;
    let [rounds, all, late, longest, full, on_their_way] = std::array::from_fn(|i| ROUNDS[i].swap(0, Relaxed));
    let states: [[u64; 2]; MADE + 1] = std::array::from_fn(|i| [0, 1].map(|k| LEFT[i][k].swap(0, Relaxed)));
    let ms = (1..MADE)
        .filter(|&i| states[i][0] != 0)
        .map(|i| format!("{i}:{:.1}", states[i][1] as f64 / 1e3 / states[i][0] as f64))
        .collect::<Vec<_>>()
        .join(",");
    let (at, ran) = threads();
    format!(
        " read_prio={at} read_cpu_ms={ran} read_rounds={rounds} read_ms={:.0} read_late_ms={:.0} read_longest_ms={:.1} \
         read_full_ms={:.0} read_batches={:.2} load_steps={steps} loads_open={:.0} loads_wanted={:.0} loads_made={} \
         load_state_ms={ms}",
        all as f64 / 1e3,
        late as f64 / 1e3,
        longest as f64 / 1e3,
        full as f64 / 1e3,
        on_their_way as f64 / all.max(1) as f64,
        each(open),
        each(wanted),
        states[MADE][0],
    )
}

/// # Safety
/// `base` is the mapped image of the build whose places these are, and no
/// title code runs yet.
pub(crate) unsafe fn install(base: usize) {
    BASE.store(base, Relaxed);
    // (What follows only counts.)
    if !larp_gpu::sixty::cut_asked(larp_gpu::sixty::CUT_LMB) {
        return;
    }
    // SAFETY: the caller's; whole instructions without a relative operand, compared by `detour`; the functions' signatures.
    let put = unsafe {
        [
            larp_loader::detour(base + START, &START_BEGINS, &[], start as *const () as usize, &START_OWN),
            larp_loader::detour(base + ENDED, &ENDED_BEGINS, &[], ended as *const () as usize, &ENDED_OWN),
            // (`state` does all the function did.)
            larp_loader::replace(base + STATE, &STATE_IS, state as *const () as usize),
        ]
    };
    for e in put.into_iter().filter_map(Result::err) {
        tracing::warn!("a part of the loads is not counted: {e}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lmb_the_reading_threads_are_found_by_what_they_run() {
        let base = 0x1_4000_0000;
        for (n, at) in THREADS.into_iter().enumerate() {
            let block = [base + at, 0, 0];
            // SAFETY: a block of ours.
            let of = |start: usize| unsafe { which(base, start, block.as_ptr() as usize) };
            assert_eq!(of(base + BEGIN), Some(n));
            assert_eq!(of(base + BEGIN + 1), None);
        }
        let other = [base + 0x257_8290, 0, 0];
        // SAFETY: a block of ours.
        assert_eq!(unsafe { which(base, base + BEGIN, other.as_ptr() as usize) }, None);
        // SAFETY: nothing is read.
        assert_eq!(unsafe { which(base, base + BEGIN, 0) }, None);
    }

    #[test]
    fn lmb_the_reading_threads_are_never_above_normal_or_their_own() {
        // Idle, below normal, normal, above normal.
        assert_eq!([-15, -1, 0, 1].map(|own| level(own, true)), [0, 0, 0, 1]);
        assert_eq!([-15, -1, 0, 1].map(|own| level(own, false)), [-15, -1, 0, 1]);
    }

    #[test]
    fn lmb_a_reading_thread_has_its_own_priority_back() {
        let (end, wait) = std::sync::mpsc::channel::<()>();
        let thread = std::thread::spawn(move || wait.recv().is_err());
        let handle = std::os::windows::io::AsRawHandle::as_raw_handle(&thread);
        BASE.store(0x1_4000_0000, Relaxed);
        let block = [0x1_4000_0000 + THREADS[0], 0, 0];
        thread_made(handle, 0x1_4000_0000 + BEGIN, block.as_ptr() as usize);
        // SAFETY: the test's own thread.
        let is = || unsafe { GetThreadPriority(handle) };
        // (The title gives it its priority after it is made.)
        // SAFETY: as above; the idle priority.
        assert_ne!(unsafe { SetThreadPriority(handle, -15) }, 0);
        frame(true);
        assert_eq!(is(), 0);
        assert_eq!(threads().0.split(',').next(), Some("0"));
        frame(false);
        assert_eq!(is(), -15);
        frame(true);
        assert_eq!(is(), 0);
        drop(end);
        assert!(thread.join().is_ok_and(|ended| ended));
        BASE.store(0, Relaxed);
        *KEPT.lock().unwrap_or_else(|e| e.into_inner()) = [None; 3];
    }

    #[test]
    fn lmb_a_round_of_the_reading_thread_is_counted_once() {
        assert_eq!(round(1_000, 3), [1, 1_000, 0, 1_000, 0, 3_000]);
        assert_eq!(round(40_000, 8), [1, 40_000, 40_000, 40_000, 40_000, 320_000]);
    }

    #[test]
    fn lmb_a_state_is_written_as_the_title_writes_it() {
        let mut load = [7u32, 0, 0xFFF0_0FE3, 0];
        // SAFETY: a load's first words.
        unsafe { state(load.as_mut_ptr(), 0x24) };
        assert_eq!(load, [7, 0, 0xFFF0_0FE4, 0]);
    }
}
