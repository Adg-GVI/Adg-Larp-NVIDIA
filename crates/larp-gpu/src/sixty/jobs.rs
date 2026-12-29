//! C3CPU: every job of the title's workers by its function, and the
//! order of a frame's work (`LARP_SIXTY` 1 or 2).
//! `docs/topics/core3-sixty-line.md` "Jobs".
//!
//! The workers (`FUN_14221c1f0`) run every job through one call,
//! `call [job]` at title+0x221c29a, and nothing else takes from their queues
//! (`FUN_144d9d9f0` has no other caller), so the hook there ([`job`]) sees
//! them all: no sampling, nothing missed. A job's processor time is its
//! thread's own cycles, its wall the time between; what the workers use
//! beside their jobs (`loop`) is the queues, the wakes and the sleeps.
//!
//! `LARP_JOBS=<file>`: one bench pass (`LARP_JOBS_PASS`, 1) event by event,
//! 64 bytes each ([`Rec`]): every job with the jobs that wait for it, every
//! job put in a queue, every wait of the title's threads and every wake with
//! the job it came from, the ticks, presents and recording items. Beside it
//! `<file>.txt`, the threads. `probes/jobs.py` finds what the frame waits for.

use std::cell::{Cell, RefCell};
use std::fmt::Write as _;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering::Relaxed};
use std::sync::{Mutex, OnceLock};

use super::*;

/// The jobs by function: 4,096 places, found from the function's offset on.
struct Sum {
    function: AtomicU32,
    runs: AtomicU64,
    wall: AtomicU64,
    cycles: AtomicU64,
    /// The longest run's wall.
    most: AtomicU64,
}
const PLACES: usize = 4096;
type Sums = [Sum; PLACES];
const NO_SUMS: Sums = [const {
    Sum { function: AtomicU32::new(0), runs: AtomicU64::new(0), wall: AtomicU64::new(0), cycles: AtomicU64::new(0), most: AtomicU64::new(0) }
}; PLACES];
static SUMS: Sums = NO_SUMS;
/// The same jobs by what they run ([`inside`]).
static TASKS: Sums = NO_SUMS;
/// Runs that found no place in [`SUMS`] or [`TASKS`] (none as long as neither is full).
static NO_PLACE: AtomicU64 = AtomicU64::new(0);

/// The threads inside a job now and its function, for the samplers.
const THREADS: usize = 64;
static IN_JOB: [(AtomicU32, AtomicU32); THREADS] = [const { (AtomicU32::new(0), AtomicU32::new(0)) }; THREADS];

thread_local! {
    /// The job this thread runs (its address and function; 0: none).
    static NOW: Cell<(u64, u32)> = const { Cell::new((0, 0)) };
    /// This thread's place in [`IN_JOB`] (`THREADS`: none was free).
    static PLACE: Cell<Option<usize>> = const { Cell::new(None) };
    static EVENTS: RefCell<Events> = const { RefCell::new(Events { recs: Vec::new(), since: 0 }) };
}

/// The function of the job thread `tid` runs now.
pub(super) fn job_of(tid: u32) -> Option<u32> {
    IN_JOB.iter().find(|p| p.0.load(Relaxed) == tid).map(|p| p.1.load(Relaxed)).filter(|&f| f != 0)
}

fn my_place() -> Option<&'static (AtomicU32, AtomicU32)> {
    let i = PLACE.get().unwrap_or_else(|| {
        // SAFETY: plain query.
        let tid = unsafe { GetCurrentThreadId() };
        let i = IN_JOB.iter().position(|p| p.0.compare_exchange(0, tid, Relaxed, Relaxed).is_ok()).unwrap_or(THREADS);
        PLACE.set(Some(i));
        i
    });
    IN_JOB.get(i)
}

/// The functions that only run another, which their job names, and where: the words to go through from the job
/// (each an offset, the last one the function's), as the title's code reads them.
const WRAPPERS: [(u32, isize, &[usize]); 5] = [
    // A share of a parallel loop, and a task of the task graph: +0x18 their object.
    (0x0257_0310, 0, &[0x18, 0x30]),
    (0x0256_fa70, 0, &[0x18, 0xb0]),
    // A task whose job lies in it at +0x68 (`FUN_140063cd0`; tasks it goes on with count as the first).
    (0x04ea_a040, -0x68, &[0x50]),
    // The storage's and the sound's kind of queue.
    (0x048b_4600, 0, &[0x30]),
    (0x048b_4670, 0, &[0x48]),
];

/// A function that only runs one more, which its object names at +8 (`FUN_145129810`, a tenth of the jobs' time). A
/// share's and a task's object lies at the first multiple of 16 of the room before the word that names its function,
/// [`ROOM`] bytes of it (by the wrapper).
const CALLS_ON: u32 = 0x0512_9810;
const ROOM: [(u32, usize); 2] = [(0x0257_0310, 0x30), (0x0256_fa70, 0x90)];

/// What the job at `job` of `function` runs: the function its wrapper calls, else its own.
///
/// # Safety
/// `job` is a job about to run, `function` its function.
unsafe fn inside(job: usize, function: u32) -> u32 {
    let Some((_, by, way)) = WRAPPERS.iter().find(|w| w.0 == function) else { return function };
    let mut at = job.wrapping_add_signed(*by);
    let mut place = 0;
    for offset in *way {
        place = at.wrapping_add(*offset);
        // SAFETY: the words the wrapper itself reads first, in the same order.
        at = unsafe { (place as *const usize).read() };
        if at == 0 {
            return function;
        }
    }
    let title = TITLE[0].load(Relaxed);
    if at == title + CALLS_ON as usize
        && let Some((_, room)) = ROOM.iter().find(|r| r.0 == function)
    {
        // SAFETY: the word the function itself reads.
        at = unsafe { ((((place - room + 0xF) & !0xF) + 8) as *const usize).read() };
    }
    u32::try_from(at.wrapping_sub(title)).unwrap_or(CALLS_ON)
}

fn add(sums: &Sums, function: u32, wall: u64, cycles: u64) {
    let mut i = (function.wrapping_mul(0x9E37_79B1) >> 20) as usize % PLACES;
    for _ in 0..64 {
        let s = &sums[i];
        let held = s.function.load(Relaxed);
        if held == function || held == 0 && s.function.compare_exchange(0, function, Relaxed, Relaxed).map_or_else(|f| f == function, |_| true) {
            s.runs.fetch_add(1, Relaxed);
            s.wall.fetch_add(wall, Relaxed);
            s.cycles.fetch_add(cycles, Relaxed);
            s.most.fetch_max(wall, Relaxed);
            return;
        }
        i = (i + 1) % PLACES;
    }
    NO_PLACE.fetch_add(1, Relaxed);
}

/// A worker runs the job at `job` with `run`, which says whether the job is
/// done (0: it goes back into its queue). The job's words (the title's code,
/// `FUN_14221c1f0`): its function, +0xa how many jobs wait for it, +0xb its
/// pool, +0x10 those jobs.
///
/// # Safety
/// `job` is a job the worker loop took and has not run yet.
pub unsafe fn job(job: usize, run: impl FnOnce() -> u8) -> u8 {
    // SAFETY: the words the worker loop itself has just read; the job may be freed once it has run, so before.
    let (function, waiting, pool, next) = unsafe {
        let waiting = (job as *const u8).add(0xa).read();
        let mut next = [0u64; 3];
        for (i, n) in next.iter_mut().enumerate().take(usize::from(waiting)) {
            *n = (job as *const u64).add(2 + i).read();
        }
        ((job as *const usize).read(), waiting, (job as *const u8).add(0xb).read(), next)
    };
    let function = u32::try_from(function.wrapping_sub(TITLE[0].load(Relaxed))).unwrap_or(u32::MAX);
    // SAFETY: as above; read before the run, which may free it.
    let task = unsafe { inside(job, function) };
    let outer = NOW.replace((job as u64, function));
    let place = my_place();
    if let Some(p) = place {
        p.1.store(function, Relaxed);
    }
    let (began, had) = (tsc(), my_cycles());
    let done = run();
    let (has, ended) = (my_cycles(), tsc());
    if let Some(p) = place {
        p.1.store(outer.1, Relaxed);
    }
    NOW.set(outer);
    let cycles = has.saturating_sub(had);
    add(&SUMS, function, ended.wrapping_sub(began), cycles);
    add(&TASKS, task, ended.wrapping_sub(began), cycles);
    if recording() {
        let kind = JOB | u32::from(done == 0) << 8 | u32::from(waiting) << 16 | u32::from(pool) << 24;
        event(Rec {
            kind,
            thread: 0,
            function,
            cycles: u32::try_from(cycles).unwrap_or(u32::MAX),
            begin: began,
            end: ended,
            what: job as u64,
            more: if done == 0 { [0; 3] } else { next },
        });
    }
    done
}

/// The sums since the last look, the most processor time first: function, runs, wall, cycles, the longest.
fn taken(sums: &Sums) -> Vec<(u32, u64, u64, u64, u64)> {
    let mut rows: Vec<_> = sums
        .iter()
        .filter(|s| s.function.load(Relaxed) != 0)
        .map(|s| (s.function.load(Relaxed), s.runs.swap(0, Relaxed), s.wall.swap(0, Relaxed), s.cycles.swap(0, Relaxed), s.most.swap(0, Relaxed)))
        .filter(|r| r.1 > 0)
        .collect();
    rows.sort_unstable_by_key(|r| std::cmp::Reverse(r.3));
    rows
}

/// Every five seconds: the jobs by function, the most processor time first,
/// ms a frame; then the same by what they run ([`inside`]). `workers`: what the job threads used (the census), which the
/// jobs cannot pass; what is left of it is the loop's own.
pub(super) fn line(frames: f64, workers: f64, ms_of: impl Fn(u64) -> f64) {
    let (rows, tasks) = (taken(&SUMS), taken(&TASKS));
    if rows.is_empty() {
        return;
    }
    let sum = |rows: &[(u32, u64, u64, u64, u64)]| rows.iter().fold([0u64; 3], |a, r| [a[0] + r.1, a[1] + r.2, a[2] + r.3]);
    let all = sum(&rows);
    let cpu = ms_of(all[2]);
    let missed = NO_PLACE.swap(0, Relaxed);
    let top = |rows: &[(u32, u64, u64, u64, u64)]| {
        let mut top = String::new();
        for r in rows.iter().take(48) {
            // (`ms_of` is a frame's share: a run's own ms is that times the frames.)
            let _ = write!(
                top,
                "{}title@{:#x}:{:.2}/{:.2}/{:.1}/{:.2}",
                if top.is_empty() { "" } else { "," },
                0x1_4000_0000u64 + u64::from(r.0),
                ms_of(r.3),
                ms_of(r.2),
                r.1 as f64 / frames,
                ms_of(r.4) * frames,
            );
        }
        top
    };
    tracing::info!(
        "sixty jobs: functions={} runs={:.1} cpu={cpu:.1} wall={:.1} workers={workers:.1} loop={:.1} missed={missed} check={} \
         by_cpu(ms a frame/wall/runs/longest)={}",
        rows.len(),
        all[0] as f64 / frames,
        ms_of(all[1]),
        workers - cpu,
        // (A job that runs across the line counts whole in the window it ends in.)
        if missed == 0 && cpu <= workers * 1.03 + 1.0 { "ok" } else { "off" },
        top(&rows),
    );
    // (The two are added to one after the other: a run may lie between them at a look.)
    let same = (ms_of(sum(&tasks)[2]) - cpu).abs() <= cpu * 0.02 + 1.0;
    tracing::info!(
        "sixty tasks: functions={} cpu={:.1} check={} by_cpu(ms a frame/wall/runs/longest)={}",
        tasks.len(),
        ms_of(sum(&tasks)[2]),
        if same { "ok" } else { "off" },
        top(&tasks),
    );
}

/// An event of `LARP_JOBS`; `thread` is filled in by [`event`].
#[repr(C)]
#[derive(Clone, Copy)]
struct Rec {
    kind: u32,
    thread: u32,
    function: u32,
    cycles: u32,
    begin: u64,
    end: u64,
    what: u64,
    more: [u64; 3],
}
const JOB: u32 = 1;
/// A job put in a queue: `what` the job, `function` its function, `more[0]` the job that put it there.
const PUT: u32 = 2;
/// A wait of a title thread: `what` its handle, `more` the first four title frames above it ([`items::chain`]) and the job it is in.
const WAIT: u32 = 3;
/// A wake: `what` the event's or semaphore's handle, `function` and `more[0]` the job it came from.
const WAKE: u32 = 4;
const TICK: u32 = 5;
const PRESENT: u32 = 6;
/// A recording item: `function`, `what` its int and slot.
const ITEM: u32 = 7;

/// A thread's events not handed over yet.
struct Events {
    recs: Vec<Rec>,
    since: u64,
}
const AT_ONCE: usize = 1024;
/// Events kept at most (64 bytes each): 1.9 GB.
const MOST: u64 = 30_000_000;

static RECORDING: AtomicBool = AtomicBool::new(false);
static TAKEN: AtomicU64 = AtomicU64::new(0);
static LOST: AtomicU64 = AtomicU64::new(0);
static FULL: Mutex<Vec<Vec<Rec>>> = Mutex::new(Vec::new());

#[inline]
pub(super) fn recording() -> bool {
    RECORDING.load(Relaxed)
}

/// Whether `LARP_JOBS` asks for the events (the wakes' imports are served then).
pub fn asked() -> bool {
    on() > 0 && file().is_some()
}

fn file() -> Option<&'static str> {
    static FILE: OnceLock<Option<String>> = OnceLock::new();
    FILE.get_or_init(|| std::env::var("LARP_JOBS").ok().filter(|v| !v.is_empty())).as_deref()
}

fn event(mut rec: Rec) {
    // (A thread that ends has no buffer left: its last events are let go.)
    let _ = EVENTS.try_with(|e| {
        let Ok(mut e) = e.try_borrow_mut() else { return };
        // SAFETY: plain query.
        rec.thread = unsafe { GetCurrentThreadId() };
        if e.recs.is_empty() {
            e.since = rec.begin;
            e.recs.reserve(AT_ONCE);
        }
        e.recs.push(rec);
        // Full, or a tenth of a second old by the counter's rate.
        if e.recs.len() >= AT_ONCE || rec.begin.wrapping_sub(e.since) > HZ.load(Relaxed) / 10 {
            let recs = std::mem::take(&mut e.recs);
            if TAKEN.fetch_add(recs.len() as u64, Relaxed) < MOST {
                FULL.lock().unwrap_or_else(|p| p.into_inner()).push(recs);
            } else {
                LOST.fetch_add(recs.len() as u64, Relaxed);
            }
        }
    });
}

/// The title puts `job` in a queue (`FUN_144da41a0`).
pub fn put(job: usize) {
    if recording() && job != 0 {
        // SAFETY: a job about to be queued: its first word is its function.
        let function = unsafe { (job as *const usize).read() }.wrapping_sub(TITLE[0].load(Relaxed));
        let at = tsc();
        event(Rec {
            kind: PUT,
            thread: 0,
            function: u32::try_from(function).unwrap_or(u32::MAX),
            cycles: 0,
            begin: at,
            end: at,
            what: job as u64,
            more: [NOW.get().0, 0, 0],
        });
    }
}

/// The title signals `handle` (`SetEvent`, `ReleaseSemaphore`).
pub fn wakes(handle: usize) {
    if recording() {
        let (job, function) = NOW.get();
        let at = tsc();
        event(Rec { kind: WAKE, thread: 0, function, cycles: 0, begin: at, end: at, what: handle as u64, more: [job, 0, 0] });
    }
}

/// A wait of a title thread for `handle` begins: when, and from where.
#[inline]
pub(super) fn waits() -> Option<(u64, [u32; 4])> {
    recording().then(|| (tsc(), items::chain()))
}
pub(super) fn waited(began: Option<(u64, [u32; 4])>, handle: usize) {
    let Some((began, [a, b, c, d])) = began else { return };
    let (job, function) = NOW.get();
    let two = |a: u32, b: u32| u64::from(a) | u64::from(b) << 32;
    event(Rec { kind: WAIT, thread: 0, function, cycles: 0, begin: began, end: tsc(), what: handle as u64, more: [two(a, b), two(c, d), job] });
}

/// A stretch of a frame thread that took `us` until now.
fn stretch(kind: u32, us: u64, function: u32, cycles: u64, what: u64) {
    if recording() {
        let end = tsc();
        let begin = end.wrapping_sub((us as f64 * cycles_per_us()) as u64);
        event(Rec { kind, thread: 0, function, cycles: u32::try_from(cycles).unwrap_or(u32::MAX), begin, end, what, more: [0; 3] });
    }
}
pub(super) fn ticked(us: u64) {
    stretch(TICK, us, 0, 0, 0);
}
pub(super) fn presented(us: u64) {
    stretch(PRESENT, us, 0, 0, 0);
}
pub(super) fn recorded(us: u64, cycles: u64, key: ItemKey) {
    stretch(ITEM, us, key.0, cycles, u64::from(key.1) | u64::from(key.2) << 32);
}

/// The pass's events are over: the writer ends, and none are taken again.
static OVER: AtomicBool = AtomicBool::new(false);

/// A segment of the bench's pass `pass` begins (0: the benchmark is over),
/// `flown` or a travel: the events are taken in the flight of one pass.
pub(super) fn pass(pass: u32, flown: bool) {
    let Some(file) = file() else { return };
    static WANTED: OnceLock<u32> = OnceLock::new();
    let wanted = *WANTED.get_or_init(|| std::env::var("LARP_JOBS_PASS").ok().and_then(|v| v.trim().parse().ok()).unwrap_or(1));
    let on = pass == wanted && flown && !OVER.load(Relaxed);
    if on {
        static WRITER: std::sync::Once = std::sync::Once::new();
        WRITER.call_once(|| {
            let _ = std::thread::Builder::new().name("larp-sixty-jobs".into()).spawn(move || write(file));
        });
    }
    if RECORDING.swap(on, Relaxed) != on {
        tracing::info!(pass, file, "sixty jobs: events {}", if on { "begin" } else { "end" });
    }
    if pass == 0 || pass > wanted {
        OVER.store(true, Relaxed);
    }
}

/// The two clocks now: the processor's counter, as in the events, and the performance counter, as in a kernel trace.
fn clocks() -> (u64, i64) {
    let mut q = 0;
    // SAFETY: room for the counter.
    unsafe { windows_sys::Win32::System::Performance::QueryPerformanceCounter(&mut q) };
    (tsc(), q)
}

/// Writes what the threads hand over, until the pass is over.
fn write(file: &str) {
    use std::io::Write as _;
    let first = clocks();
    let mut out = match std::fs::File::create(file) {
        Ok(f) => std::io::BufWriter::with_capacity(4 << 20, f),
        Err(e) => {
            tracing::warn!("LARP_JOBS={file}: {e}");
            RECORDING.store(false, Relaxed);
            return;
        }
    };
    let mut wrote = 0u64;
    let mut after = 0;
    let mut failed = None;
    loop {
        std::thread::sleep(std::time::Duration::from_millis(50));
        let full = std::mem::take(&mut *FULL.lock().unwrap_or_else(|e| e.into_inner()));
        for recs in full {
            // SAFETY: plain words without padding (four u32, six u64).
            let bytes = unsafe { std::slice::from_raw_parts(recs.as_ptr().cast::<u8>(), std::mem::size_of_val(recs.as_slice())) };
            match out.write_all(bytes) {
                Ok(()) => wrote += recs.len() as u64,
                Err(e) => failed = Some(e),
            }
        }
        // (Half a second more for what is on its way.)
        after = if OVER.load(Relaxed) { after + 1 } else { 0 };
        if after > 10 || failed.is_some() {
            break;
        }
    }
    RECORDING.store(false, Relaxed);
    let flushed = out.flush();
    let last = clocks();
    let text = format!(
        "hz {}\nclock {} {}\nclock {} {}\ntitle {:#x} {:#x}\nevents {wrote}\nlost {}\n{}",
        HZ.load(Relaxed),
        first.0,
        first.1,
        last.0,
        last.1,
        TITLE[0].load(Relaxed),
        TITLE[1].load(Relaxed),
        LOST.load(Relaxed),
        places::threads(),
    );
    let said = std::fs::write(format!("{file}.txt"), text);
    match failed.map_or(flushed.and(said), Err) {
        Ok(()) => tracing::info!(file, wrote, lost = LOST.load(Relaxed), "sixty jobs: events written"),
        Err(e) => tracing::warn!("LARP_JOBS={file}: {e}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A job as the worker loop has it: its function, its counters, the jobs that wait for it.
    fn a_job(waiting: u8) -> [u64; 6] {
        let mut words = [0u64; 6];
        words[0] = TITLE[0].load(Relaxed) as u64 + 0x1234_5670 + u64::from(waiting);
        words[1] = u64::from(waiting) << 16 | 3 << 24;
        words[2..].copy_from_slice(&[11, 12, 13, 14]);
        words
    }

    fn sum_of(function: u32) -> Option<(u64, u64, u64)> {
        SUMS.iter().find(|s| s.function.load(Relaxed) == function).map(|s| (s.runs.load(Relaxed), s.wall.load(Relaxed), s.cycles.load(Relaxed)))
    }

    #[test]
    fn cpu_jobs_are_counted_by_function_and_seen_while_they_run() {
        let j = a_job(1);
        // SAFETY: a job of the loop's layout.
        let done = unsafe {
            job(j.as_ptr() as usize, || {
                let tid = GetCurrentThreadId();
                assert_eq!(job_of(tid), Some(0x1234_5671));
                assert_eq!(NOW.get().0, j.as_ptr() as u64);
                std::hint::black_box((0..200_000u64).fold(0, |a, b| a ^ b.wrapping_mul(3)));
                1
            })
        };
        assert_eq!(done, 1);
        // SAFETY: plain query.
        assert_eq!(job_of(unsafe { GetCurrentThreadId() }), None);
        let (runs, wall, cycles) = sum_of(0x1234_5671).expect("counted");
        assert_eq!(runs, 1);
        assert!(wall > 0 && cycles > 0, "wall {wall} cycles {cycles}");
    }

    #[test]
    fn cpu_jobs_a_job_that_is_not_done_says_so() {
        let j = a_job(2);
        for _ in 0..3 {
            // SAFETY: a job of the loop's layout.
            assert_eq!(unsafe { job(j.as_ptr() as usize, || 0) }, 0);
        }
        assert_eq!(sum_of(0x1234_5672).expect("counted").0, 3);
    }

    #[test]
    fn cpu_jobs_many_functions_find_their_places() {
        for f in 0..2_000u32 {
            add(&SUMS, 0x2000_0000 + f * 16, 1, 1);
            add(&SUMS, 0x2000_0000 + f * 16, 1, 1);
        }
        assert_eq!(NO_PLACE.load(Relaxed), 0);
        assert!((0..2_000u32).all(|f| sum_of(0x2000_0000 + f * 16).is_some_and(|s| s.0 == 2)));
    }

    #[test]
    fn cpu_jobs_a_share_that_only_calls_on_counts_as_what_it_calls() {
        let title = TITLE[0].load(Relaxed);
        for (wrapper, room) in ROOM {
            let way = WRAPPERS.iter().find(|w| w.0 == wrapper).expect("a wrapper").2;
            for shift in 0..2 {
                let mut object = [0usize; 64];
                let o = &raw mut object[shift] as usize;
                let (named, at) = (way[1] / 8 + shift, ((o + way[1] - room + 0xF) & !0xF) - o);
                object[named] = title + CALLS_ON as usize;
                object[shift + at / 8 + 1] = title + 0x0123_4560;
                let job = [0usize, 0, 0, o];
                // SAFETY: laid out as the wrapper reads it.
                let named_by = || unsafe { inside(job.as_ptr() as usize, wrapper) };
                assert_eq!(std::hint::black_box(&object).len(), 64);
                assert_eq!(named_by(), 0x0123_4560, "{wrapper:#x} {shift}");
                // SAFETY: the object above.
                unsafe { (o as *mut usize).add(named - shift).write_volatile(title + 0x0765_4320) };
                assert_eq!(named_by(), 0x0765_4320);
            }
        }
    }

    #[test]
    fn cpu_jobs_an_event_is_64_bytes() {
        assert_eq!(std::mem::size_of::<Rec>(), 64);
    }
}
