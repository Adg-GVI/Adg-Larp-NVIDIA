//! CGBJ C3DEFER: the title's list calls translated off its recording
//! threads ([docs/topics/core3-sixty.md] "Translation off the title's
//! threads").
//!
//! The title's render thread hands a batch of recording items to its eight
//! recording threads and waits until the last one ends (title+0x1443c3d5d,
//! ~30 ms of a 40 ms frame in c3bench15); every list call of an item is a
//! call into larp, which translated it on the spot, so an item took the
//! title's own work plus larp's (larp 51 ms and NVIDIA's driver 17 ms of the
//! items' 145 ms a frame).
//!
//! With the cut `defer` on (`LARP_SIXTY_CUTS`, [`crate::sixty::CUT_DEFER`])
//! a title thread's list call copies what it names by pointer and queues the
//! rest, in call order, for a companion thread of larp's (`larp-rec-<n>`,
//! one per title thread that records), which translates it onto the host
//! list. The item ends after the title's own work; its translation runs
//! beside it on the companion.
//!
//! Order:
//! - One companion runs every queued call of one title thread, in its order:
//!   so the notes a title thread leaves for its next bind
//!   (`crate::tablefill`, [`thread_op`]) reach the bind.
//! - A list counts its calls queued and not run yet ([`Deferral`]). Whatever
//!   reads or records the list elsewhere first waits until none is left
//!   ([`drain`]): its submission, the methods that stay on the title's thread
//!   (they answer at once, cut the list at value waits or are rare), the
//!   ray-tracing hooks, DLSS, a call from a thread whose companion does not
//!   hold the list (a list handed between threads), the cut switched off.
//!   So one thread at a time records a list, in call order, and a list is
//!   whole when it is submitted.
//! - CGBJ C3HELP: a drain past its spins runs the companion's queue itself,
//!   in order, until its list's calls have run ([`help`]): it waits only for
//!   the call the companion runs now, not for a companion the processor
//!   took away (c3defer6: drains of 30-130 ms behind backlogs of 7,000-37,000
//!   calls, the companion running 23-80 % of the wait). Whoever runs the
//!   queue holds its [`Consumer`]; the fill note the calls run so far left
//!   (`crate::tablefill::note_swap`, the one state [`thread_op`] carries
//!   from call to call) goes with it.
//!
//! What a call names in title memory: arguments by pointer are copied at the
//! call (viewports, scissors, constants, buffer views, barriers and barrier
//! groups, the records of render target and depth handles, which the title
//! may write again at once); memory the card reads when it runs (tables,
//! root views, vertex data, indirect arguments) is read at translation,
//! which still comes before the submission (on the console the card reads it
//! later still).
use std::cell::{Cell, RefCell, UnsafeCell};
use std::mem::MaybeUninit;
use std::sync::atomic::{AtomicBool, AtomicPtr, AtomicU32, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Instant;

/// A title list's queued calls: those not run yet, the companion that holds
/// them (its number + 1; 0 none), and whether a thread waits for none to be
/// left.
#[derive(Default)]
pub(crate) struct Deferral {
    pending: AtomicU32,
    owner: AtomicU32,
    waiting: AtomicBool,
}

/// Whether the cut is on now (one load on the recording path).
#[inline]
pub(crate) fn on() -> bool {
    use crate::sixty::{CUT_DEFER, CUT_LONG, cut, defer_item};
    // CGBJ C3LONG: or the item this thread runs now ran long before.
    cut(CUT_DEFER) || cut(CUT_LONG) && defer_item()
}

thread_local! {
    /// This thread is a companion: it runs queued calls, and never queues or
    /// waits for its own.
    static COMPANION: Cell<bool> = const { Cell::new(false) };
    /// This title thread's queue to its companion (made at its first queued
    /// call).
    static PRODUCER: RefCell<Option<Producer>> = const { RefCell::new(None) };
}

/// Runs `f`, the rest of a title call on the list `d` belongs to: queued for
/// this thread's companion when the cut is on, else now (once the list's
/// queued calls have run).
pub(crate) fn call<F: FnOnce() + Send + 'static>(d: &'static Deferral, f: F) {
    if COMPANION.get() {
        f();
        return;
    }
    if !on() {
        drain(d, "cut off");
        f();
        return;
    }
    PRODUCER.with_borrow_mut(|p| {
        let p = p.get_or_insert_with(Producer::new);
        let me = p.companion.number + 1;
        if d.owner.load(Ordering::Relaxed) != me && d.pending.load(Ordering::Acquire) != 0 {
            HANDOFFS.fetch_add(1, Ordering::Relaxed);
            drain(d, "handed between threads");
        }
        d.owner.store(me, Ordering::Relaxed);
        d.pending.fetch_add(1, Ordering::AcqRel);
        QUEUED.fetch_add(1, Ordering::Relaxed);
        p.push(std::any::type_name::<F>(), move || {
            let ran = std::panic::catch_unwind(std::panic::AssertUnwindSafe(f));
            finished(d);
            if ran.is_err() {
                static ONCE: std::sync::Once = std::sync::Once::new();
                ONCE.call_once(|| tracing::error!("defer: a queued list call panicked on its companion (said once)"));
            }
        });
    });
}

/// Runs `f`, a note of this title thread's for its next list calls, in their
/// order: on its companion when the cut is on (and the thread has one), else
/// now.
pub(crate) fn thread_op<F: FnOnce() + Send + 'static>(f: F) {
    if COMPANION.get() || !on() {
        f();
        return;
    }
    PRODUCER.with_borrow_mut(|p| p.get_or_insert_with(Producer::new).push(std::any::type_name::<F>(), f));
}

/// Waits until every queued call of the list `d` has run (nothing on a
/// companion, which runs them itself). `why` names the wait in the line.
pub(crate) fn drain(d: &Deferral, why: &'static str) {
    if d.pending.load(Ordering::Acquire) == 0 || COMPANION.get() {
        return;
    }
    let started = Instant::now();
    for _ in 0..SPINS {
        std::hint::spin_loop();
        if d.pending.load(Ordering::Acquire) == 0 {
            waited(why, started);
            return;
        }
    }
    // Past the spins (CGBJ C3DEFER hitches): what the owning companion did
    // meanwhile ([`Slow`]).
    let seen = Seen::at(d);
    // CGBJ C3HELP: run its queue here.
    if let Some(c) = seen.companion.clone() {
        help(&c, d, 0);
    }
    loop {
        d.waiting.store(true, Ordering::SeqCst);
        let left = d.pending.load(Ordering::SeqCst);
        if left == 0 {
            break;
        }
        // SAFETY: a live 4-byte value and its comparand; the wait returns
        // when it changes, at a wake, or after a millisecond.
        unsafe {
            windows_sys::Win32::System::Threading::WaitOnAddress(
                std::ptr::from_ref(&d.pending).cast(),
                std::ptr::from_ref(&left).cast(),
                4,
                1,
            )
        };
    }
    waited(why, started);
    seen.done(why, started);
}

/// A queued call of the list `d` has run.
fn finished(d: &Deferral) {
    if d.pending.fetch_sub(1, Ordering::SeqCst) == 1 && d.waiting.load(Ordering::SeqCst) {
        d.waiting.store(false, Ordering::SeqCst);
        // SAFETY: the address of a live value.
        unsafe { windows_sys::Win32::System::Threading::WakeByAddressAll(std::ptr::from_ref(&d.pending).cast()) };
    }
}

/// Spins before a wait sleeps (a companion a few calls behind catches up in
/// microseconds).
const SPINS: u32 = 256;

// The queue: chunks of bytes, each entry a header (the function that runs
// it, its length) and the closure in place. One title thread writes, its
// companion reads.

/// Bytes in a chunk.
const CHUNK: usize = 1 << 18;
const HEADER: usize = 32;

#[repr(C, align(64))]
struct Chunk {
    /// Bytes written and readable.
    published: AtomicUsize,
    /// The chunk the writer went on in, once this one was full.
    next: AtomicPtr<Chunk>,
    bytes: UnsafeCell<[MaybeUninit<u8>; CHUNK]>,
}

fn new_chunk() -> *mut Chunk {
    let mut chunk = Box::<Chunk>::new_uninit();
    let at = chunk.as_mut_ptr();
    // SAFETY: the fields of a fresh allocation; the bytes stay uninitialised.
    unsafe {
        std::ptr::addr_of_mut!((*at).published).write(AtomicUsize::new(0));
        std::ptr::addr_of_mut!((*at).next).write(AtomicPtr::new(std::ptr::null_mut()));
        Box::into_raw(chunk.assume_init())
    }
}

/// Runs the closure of type `F` stored at `at` (read out: it runs once).
unsafe fn run_once<F: FnOnce()>(at: *mut u8) {
    // SAFETY: the caller's: `at` holds an `F` written by `Producer::push`.
    let f = unsafe { at.cast::<F>().read() };
    f();
}

struct Companion {
    number: u32,
    /// CGBJ C3DROPIT: the title thread whose calls it runs ([`companions`]).
    owner: u32,
    thread: OnceLock<std::thread::Thread>,
    sleeping: AtomicBool,
    /// CGBJ C3HELP: where its queue is read, held by whoever runs it, and
    /// the threads that wait to run it ([`help`]).
    consumer: Mutex<Consumer>,
    want: AtomicU32,
    /// Chunks read through, for the writer to use again.
    spare: Mutex<Vec<usize>>,
    /// Measurement (CGBJ C3DEFER hitches): its thread's handle (for its
    /// cycles), calls queued to it and run by it, the call it runs now (its
    /// name, the TSC at its start; 0 between calls).
    handle: AtomicUsize,
    pushed: AtomicU64,
    ran: AtomicU64,
    entry_name: AtomicUsize,
    entry_len: AtomicUsize,
    entry_at: AtomicU64,
}

impl Companion {
    fn wake(&self) {
        if self.sleeping.load(Ordering::SeqCst) {
            self.sleeping.store(false, Ordering::SeqCst);
            if let Some(t) = self.thread.get() {
                t.unpark();
            }
        }
    }
}

/// CGBJ C3HELP: where a companion's queue is read: the chunk (as a
/// number) and the offset of the next entry, and the fill note the calls
/// run so far left for the next ones (`crate::tablefill`). Its runner holds
/// it: the companion, or a draining thread ([`help`]).
struct Consumer {
    chunk: usize,
    off: usize,
    note: (u64, u64),
}

/// The companions made, for the line.
static COMPANIONS: AtomicU32 = AtomicU32::new(0);
/// Every companion, by number (for a drain's measurement).
static ALL: Mutex<Vec<Arc<Companion>>> = Mutex::new(Vec::new());

/// CGBJ C3DROPIT: of every companion its thread (0 until it runs), the title
/// thread whose calls it runs, and how many it has been given
/// (`crate::threadset`).
pub(crate) fn companions() -> Vec<(u32, u32, u64)> {
    let all = ALL.lock().unwrap_or_else(|e| e.into_inner());
    all.iter()
        .map(|c| {
            let handle = c.handle.load(Ordering::Relaxed);
            // SAFETY: the companion's own handle to its thread, never closed.
            let tid = if handle == 0 { 0 } else { unsafe { windows_sys::Win32::System::Threading::GetThreadId(handle as _) } };
            (tid, c.owner, c.pushed.load(Ordering::Relaxed))
        })
        .collect()
}

struct Producer {
    companion: Arc<Companion>,
    chunk: *mut Chunk,
    off: usize,
}

impl Producer {
    fn new() -> Self {
        let number = COMPANIONS.fetch_add(1, Ordering::Relaxed);
        let first = new_chunk();
        let companion = Arc::new(Companion {
            number,
            // SAFETY: no arguments.
            owner: unsafe { windows_sys::Win32::System::Threading::GetCurrentThreadId() },
            thread: OnceLock::new(),
            sleeping: AtomicBool::new(false),
            consumer: Mutex::new(Consumer { chunk: first as usize, off: 0, note: (0, 0) }),
            want: AtomicU32::new(0),
            spare: Mutex::new(Vec::new()),
            handle: AtomicUsize::new(0),
            pushed: AtomicU64::new(0),
            ran: AtomicU64::new(0),
            entry_name: AtomicUsize::new(0),
            entry_len: AtomicUsize::new(0),
            entry_at: AtomicU64::new(0),
        });
        ALL.lock().unwrap_or_else(|e| e.into_inner()).push(companion.clone());
        let theirs = companion.clone();
        let thread = std::thread::Builder::new()
            .name(format!("larp-rec-{number}"))
            .spawn(move || companion_main(&theirs))
            .expect("defer: a companion thread");
        let _ = companion.thread.set(thread.thread().clone());
        tracing::info!(companion = number, "defer: a title thread's list calls go to companion larp-rec-{number}");
        Producer { companion, chunk: first, off: 0 }
    }

    fn push<F: FnOnce() + Send + 'static>(&mut self, name: &'static str, f: F) {
        if align_of::<F>() > 16 || size_of::<F>() > CHUNK / 4 {
            // One boxed type for every big closure (a closure made here
            // would be a new type per `F`, and push itself again).
            let boxed: Box<dyn FnOnce() + Send> = Box::new(f);
            self.push_in_place(name, boxed);
        } else {
            self.push_in_place(name, f);
        }
    }

    /// [`Self::push`] for a closure stored in the chunk itself.
    fn push_in_place<F: FnOnce() + Send + 'static>(&mut self, name: &'static str, f: F) {
        let len = HEADER + size_of::<F>().next_multiple_of(HEADER);
        if self.off + len > CHUNK {
            let next = self.spare_chunk();
            // SAFETY: our chunk; the reader goes on to `next` once it has
            // read what was published here.
            unsafe { (*self.chunk).next.store(next, Ordering::SeqCst) };
            self.chunk = next;
            self.off = 0;
        }
        // SAFETY: `len` bytes from `off` are inside the chunk and not yet
        // published: only this writer touches them. The chunk's bytes are
        // 16-aligned (its fields before them take 16 bytes of a 64-aligned
        // struct), and so is every entry.
        unsafe {
            let at = (*self.chunk).bytes.get().cast::<u8>().add(self.off);
            at.cast::<unsafe fn(*mut u8)>().write(run_once::<F>);
            at.add(8).cast::<usize>().write(len);
            at.add(16).cast::<usize>().write(name.as_ptr() as usize);
            at.add(24).cast::<usize>().write(name.len());
            at.add(HEADER).cast::<F>().write(f);
        }
        self.off += len;
        self.companion.pushed.fetch_add(1, Ordering::Relaxed);
        // SAFETY: our chunk.
        unsafe { (*self.chunk).published.store(self.off, Ordering::SeqCst) };
        self.companion.wake();
    }

    /// A chunk read through by the companion, or a new one.
    fn spare_chunk(&self) -> *mut Chunk {
        let spare = self.companion.spare.lock().unwrap_or_else(|e| e.into_inner()).pop();
        match spare {
            Some(at) => {
                let chunk = at as *mut Chunk;
                // SAFETY: a chunk the companion has read through and given
                // back: nobody else holds it.
                unsafe {
                    (*chunk).published.store(0, Ordering::Relaxed);
                    (*chunk).next.store(std::ptr::null_mut(), Ordering::Relaxed);
                }
                chunk
            }
            None => new_chunk(),
        }
    }
}

/// Chunks a companion keeps for its writer; more are freed.
const SPARE_MOST: usize = 4;

fn companion_main(c: &Companion) {
    COMPANION.set(true);
    crate::sixty::companion_started();
    {
        use windows_sys::Win32::System::Threading::{GetCurrentThreadId, OpenThread, THREAD_QUERY_LIMITED_INFORMATION};
        // SAFETY: this thread's own id; the handle lives as long as the
        // process (a companion never ends).
        let h = unsafe { OpenThread(THREAD_QUERY_LIMITED_INFORMATION, 0, GetCurrentThreadId()) };
        c.handle.store(h as usize, Ordering::Relaxed);
    }
    let mut idle = 0u32;
    loop {
        let ran = run_held(c, &|| c.want.load(Ordering::SeqCst) != 0);
        // CGBJ C3HELP: a draining thread waits to run the queue: it takes
        // the queue once this thread has let it go.
        if c.want.load(Ordering::SeqCst) != 0 {
            while c.want.load(Ordering::SeqCst) != 0 {
                std::thread::yield_now();
            }
            idle = 0;
            continue;
        }
        if ran {
            idle = 0;
            continue;
        }
        idle += 1;
        if idle < SPINS {
            std::hint::spin_loop();
            continue;
        }
        c.sleeping.store(true, Ordering::SeqCst);
        if c.want.load(Ordering::SeqCst) != 0 || queued_now(c) {
            c.sleeping.store(false, Ordering::SeqCst);
            continue;
        }
        std::thread::park();
        c.sleeping.store(false, Ordering::SeqCst);
        idle = 0;
    }
}

/// Whether `c`'s queue holds an entry not run yet.
fn queued_now(c: &Companion) -> bool {
    let g = c.consumer.lock().unwrap_or_else(|e| e.into_inner());
    let chunk = g.chunk as *const Chunk;
    // SAFETY: the chunk the queue is read in; freed or given back only
    // under the consumer's lock.
    let (published, next) = unsafe { ((*chunk).published.load(Ordering::SeqCst), (*chunk).next.load(Ordering::SeqCst)) };
    g.off < published || !next.is_null()
}

/// Takes `c`'s queue on the calling thread and runs its entries in order
/// until none is published or `stop` (asked before each) says so, with the
/// queue's fill note as the thread's own meanwhile; whether any ran.
fn run_held(c: &Companion, stop: &dyn Fn() -> bool) -> bool {
    let mut g = c.consumer.lock().unwrap_or_else(|e| e.into_inner());
    let mine = crate::tablefill::note_swap(g.note);
    let ran = run_queue(c, &mut g, stop);
    g.note = crate::tablefill::note_swap(mine);
    ran
}

/// [`run_held`]'s loop over the entries, the queue held as `g`.
fn run_queue(c: &Companion, g: &mut Consumer, stop: &dyn Fn() -> bool) -> bool {
    let mut ran = false;
    loop {
        let chunk = g.chunk as *mut Chunk;
        // SAFETY: the chunk the writer published into; it is freed or given
        // back only by the queue's holder.
        let published = unsafe { (*chunk).published.load(Ordering::SeqCst) };
        if g.off < published {
            if stop() {
                return ran;
            }
            // SAFETY: a whole entry the writer published: its header, then
            // its closure, read and run once (the holder alone reads it).
            unsafe {
                let at = (*chunk).bytes.get().cast::<u8>().add(g.off);
                let run = at.cast::<unsafe fn(*mut u8)>().read();
                let len = at.add(8).cast::<usize>().read();
                let (name, name_len) = (at.add(16).cast::<usize>().read(), at.add(24).cast::<usize>().read());
                c.entry_name.store(name, Ordering::Relaxed);
                c.entry_len.store(name_len, Ordering::Relaxed);
                let t0 = tsc();
                c.entry_at.store(t0, Ordering::Relaxed);
                // (Past the entry before it runs: a closure that panics on
                // a helper is not run again.)
                g.off += len;
                run(at.add(HEADER));
                let t1 = tsc();
                c.entry_at.store(0, Ordering::Relaxed);
                c.ran.fetch_add(1, Ordering::Relaxed);
                slow_entry(name, name_len, t1.wrapping_sub(t0));
                crate::apitime::companion_call(name, name_len, t1.wrapping_sub(t0));
            }
            ran = true;
            continue;
        }
        // SAFETY: as above.
        let next = unsafe { (*chunk).next.load(Ordering::SeqCst) };
        if next.is_null() {
            return ran;
        }
        // The writer publishes all of a chunk before it links the next.
        // SAFETY: as above.
        if g.off < unsafe { (*chunk).published.load(Ordering::SeqCst) } {
            continue;
        }
        let mut spare = c.spare.lock().unwrap_or_else(|e| e.into_inner());
        if spare.len() < SPARE_MOST {
            spare.push(chunk as usize);
        } else {
            // SAFETY: read through; the writer has gone on.
            drop(unsafe { Box::from_raw(chunk) });
        }
        drop(spare);
        (g.chunk, g.off) = (next as usize, 0);
    }
}

/// CGBJ C3TRIM: the title thread closing the list `d`: when more than `keep`
/// of its calls are still queued, this thread runs its companion's queue
/// ([`help`]) until `keep` are left; the companion runs those while the
/// thread records its next list. So no list reaches its submission with
/// more than `keep` calls behind a companion the processor took away
/// (c3help1: submission drains of 30-90 ms behind about 5,000). `keep` 0
/// (the default, [`CLOSE_KEEP`]) runs every tail here: c3help2, ~50,000
/// calls a frame on the title threads, a third of the cut's gain kept and no
/// more frames over 100 ms than without the cut; `keep` 512 (c3trim1) left
/// the companions work that competes for a full processor (15.3-15.6 of 16
/// busy): 18 such frames against 4. Counts the calls queued at each close
/// by size ([`CLOSE_SIZES`]).
pub(crate) fn trim(d: &Deferral, keep: u32) {
    if COMPANION.get() {
        return;
    }
    let pending = d.pending.load(Ordering::Acquire);
    CLOSES[close_size(pending)].fetch_add(1, Ordering::Relaxed);
    if pending <= keep {
        return;
    }
    let Some(c) = PRODUCER.with_borrow(|p| p.as_ref().map(|p| p.companion.clone())) else {
        return;
    };
    // (A list handed in from another thread is the next drain's.)
    if d.owner.load(Ordering::Relaxed) != c.number + 1 {
        return;
    }
    TRIMS.fetch_add(1, Ordering::Relaxed);
    help(&c, d, keep);
}

/// The calls a list's close leaves queued for its companion
/// (`LARP_DEFER_CLOSE_KEEP`, default [`CLOSE_KEEP`]).
pub(crate) fn close_keep() -> u32 {
    static KEEP: OnceLock<u32> = OnceLock::new();
    *KEEP.get_or_init(|| {
        let keep = std::env::var("LARP_DEFER_CLOSE_KEEP").ok().and_then(|v| v.trim().parse().ok()).unwrap_or(CLOSE_KEEP);
        tracing::info!("defer: a list's close leaves {keep} of its calls to its companion (LARP_DEFER_CLOSE_KEEP)");
        keep
    })
}
const CLOSE_KEEP: u32 = 0;

/// Closes by the calls still queued: none, under 64, 256, 1,024, 4,096, more.
const CLOSE_SIZES: [&str; 6] = ["0", "lt64", "lt256", "lt1k", "lt4k", "4k+"];
static CLOSES: [AtomicU64; 6] = [const { AtomicU64::new(0) }; 6];
static TRIMS: AtomicU64 = AtomicU64::new(0);

fn close_size(pending: u32) -> usize {
    match pending {
        0 => 0,
        1..64 => 1,
        64..256 => 2,
        256..1024 => 3,
        1024..4096 => 4,
        _ => 5,
    }
}

/// CGBJ C3HELP: a drain of the list `d`, whose calls `c` holds, past its
/// spins: this thread takes `c`'s queue (once the call `c` runs now has
/// ended) and runs it in order until no more than `keep` of `d`'s calls are
/// left (none for a drain, [`trim`]'s for a close), as a companion (calls it
/// runs do not queue or wait). Then `c` goes on with what is left.
fn help(c: &Companion, d: &Deferral, keep: u32) {
    let started = Instant::now();
    c.want.fetch_add(1, Ordering::SeqCst);
    let before;
    let ran = {
        let mut g = c.consumer.lock().unwrap_or_else(|e| e.into_inner());
        c.want.fetch_sub(1, Ordering::SeqCst);
        HELP[2].fetch_add(started.elapsed().as_micros() as u64, Ordering::Relaxed);
        before = c.ran.load(Ordering::Relaxed);
        let was = COMPANION.replace(true);
        let mine = crate::tablefill::note_swap(g.note);
        run_queue(c, &mut g, &|| d.pending.load(Ordering::Acquire) <= keep);
        g.note = crate::tablefill::note_swap(mine);
        COMPANION.set(was);
        c.ran.load(Ordering::Relaxed) - before
    };
    c.wake();
    HELP[0].fetch_add(1, Ordering::Relaxed);
    HELP[1].fetch_add(ran, Ordering::Relaxed);
    HELP[3].fetch_add(started.elapsed().as_micros() as u64, Ordering::Relaxed);
}

/// CGBJ C3HELP: drains that ran the queue themselves, the calls they ran,
/// microseconds waiting for the queue and in all.
static HELP: [AtomicU64; 4] = [const { AtomicU64::new(0) }; 4];

// The line.

/// Calls queued, and lists handed between threads with calls queued.
static QUEUED: AtomicU64 = AtomicU64::new(0);
static HANDOFFS: AtomicU64 = AtomicU64::new(0);
/// Waits for a list's queue by why: the reason, waits, microseconds.
static WAITS: Mutex<Vec<(&'static str, u64, u64)>> = Mutex::new(Vec::new());

fn waited(why: &'static str, started: Instant) {
    let us = started.elapsed().as_micros() as u64;
    let mut waits = WAITS.lock().unwrap_or_else(|e| e.into_inner());
    match waits.iter_mut().find(|w| std::ptr::eq(w.0, why) || w.0 == why) {
        Some(w) => {
            w.1 += 1;
            w.2 += us;
        }
        None => waits.push((why, 1, us)),
    }
}

fn tsc() -> u64 {
    // SAFETY: rdtsc has no preconditions.
    unsafe { core::arch::x86_64::_rdtsc() }
}

/// A queued call's name (`std::any::type_name` of its closure), short: the
/// innermost function of larp's it was queued from.
pub(crate) fn short_name(name: &str) -> String {
    short(name)
}

fn short(name: &str) -> String {
    let wrappers = ["defer::call", "defer::thread_op", "defer_state", "defer_call", "{{closure}}"];
    let best = name
        .split(['<', '>', ',', ' '])
        .map(|t| t.trim_end_matches("::{{closure}}").trim_start_matches("larp_gpu::"))
        .filter(|t| t.contains("::") && !wrappers.iter().any(|w| t.ends_with(w)) && !t.starts_with("core::") && !t.starts_with("alloc::"))
        .last()
        .unwrap_or(name);
    best.replace("::{{closure}}", "")
}

/// A call that took over [`SLOW_ENTRY_US`] on its companion: summed by
/// name for the line (CGBJ C3DEFER hitches).
const SLOW_ENTRY_US: f64 = 2000.0;
static SLOW_ENTRIES: Mutex<Vec<(usize, usize, u64, u64, u64)>> = Mutex::new(Vec::new());

fn slow_entry(name: usize, len: usize, cycles: u64) {
    let per_us = crate::sixty::cycles_per_us();
    if per_us <= 0.0 || (cycles as f64) < SLOW_ENTRY_US * per_us {
        return;
    }
    let us = (cycles as f64 / per_us) as u64;
    if us >= 20_000 {
        tracing::info!("defer: slow call {} ms={:.1}", short(name_of(name, len)), us as f64 / 1e3);
    }
    let mut slow = SLOW_ENTRIES.lock().unwrap_or_else(|e| e.into_inner());
    match slow.iter_mut().find(|e| e.0 == name && e.1 == len) {
        Some(e) => {
            e.2 += 1;
            e.3 += us;
            e.4 = e.4.max(us);
        }
        None => slow.push((name, len, 1, us, us)),
    }
}

fn name_of(name: usize, len: usize) -> &'static str {
    if name == 0 {
        return "-";
    }
    // SAFETY: a `type_name` text (static) the producer wrote with its length.
    unsafe { std::str::from_utf8_unchecked(std::slice::from_raw_parts(name as *const u8, len)) }
}

fn cycles_of(handle: usize) -> u64 {
    let mut c = 0;
    if handle != 0 {
        // SAFETY: a thread handle with query rights.
        unsafe { windows_sys::Win32::System::WindowsProgramming::QueryThreadCycleTime(handle as _, &mut c) };
    }
    c
}

/// A drain past its spins: the owning companion at its start.
struct Seen {
    companion: Option<Arc<Companion>>,
    cycles: u64,
    ran: u64,
    backlog: u64,
    pending: u32,
    asleep: bool,
}

impl Seen {
    fn at(d: &Deferral) -> Self {
        let owner = d.owner.load(Ordering::Relaxed);
        let companion = owner.checked_sub(1).and_then(|n| ALL.lock().unwrap_or_else(|e| e.into_inner()).get(n as usize).cloned());
        let pending = d.pending.load(Ordering::Relaxed);
        match companion {
            Some(c) => {
                let ran = c.ran.load(Ordering::Relaxed);
                Seen {
                    cycles: cycles_of(c.handle.load(Ordering::Relaxed)),
                    ran,
                    backlog: c.pushed.load(Ordering::Relaxed).saturating_sub(ran),
                    pending,
                    asleep: c.sleeping.load(Ordering::Relaxed),
                    companion: Some(c),
                }
            }
            None => Seen { companion: None, cycles: 0, ran: 0, backlog: 0, pending, asleep: false },
        }
    }

    fn done(self, why: &'static str, started: Instant) {
        let wall_us = started.elapsed().as_micros() as u64;
        let per_us = crate::sixty::cycles_per_us();
        let (run_us, entries, entry, entry_us, number) = match &self.companion {
            Some(c) => {
                let cycles = cycles_of(c.handle.load(Ordering::Relaxed)).saturating_sub(self.cycles);
                let at = c.entry_at.load(Ordering::Relaxed);
                let entry_us = if at != 0 && per_us > 0.0 { (tsc().wrapping_sub(at) as f64 / per_us) as u64 } else { 0 };
                (
                    if per_us > 0.0 { Some((cycles as f64 / per_us) as u64) } else { None },
                    c.ran.load(Ordering::Relaxed).saturating_sub(self.ran),
                    name_of(c.entry_name.load(Ordering::Relaxed), c.entry_len.load(Ordering::Relaxed)),
                    entry_us,
                    c.number as i64,
                )
            }
            None => (None, 0, "-", 0, -1),
        };
        let mut s = SLOW.lock().unwrap_or_else(|e| e.into_inner());
        s.n += 1;
        s.wall_us += wall_us;
        s.run_us += run_us.unwrap_or(0);
        s.timed += u64::from(run_us.is_some());
        s.asleep += u64::from(self.asleep);
        if wall_us >= LONG_US {
            s.long_n += 1;
            s.long_wall_us += wall_us;
            s.long_run_us += run_us.unwrap_or(0);
            s.long_backlog += self.backlog;
        }
        if s.longest.as_ref().is_none_or(|l| wall_us > l.wall_us) {
            s.longest = Some(Longest { why, wall_us, run_us, backlog: self.backlog, pending: self.pending, asleep: self.asleep, entries });
        }
        drop(s);
        if wall_us >= LOG_US {
            let share = run_us.map_or("-".to_owned(), |r| format!("{:.2}", r as f64 / wall_us.max(1) as f64));
            tracing::info!(
                "defer: long drain why={why} ms={:.1} companion=larp-rec-{number} ran_ms={} share={share} pending={} backlog={} asleep={} entries_run={entries} now={} now_ms={:.1}",
                wall_us as f64 / 1e3,
                run_us.map_or("-".to_owned(), |r| format!("{:.1}", r as f64 / 1e3)),
                self.pending,
                self.backlog,
                u8::from(self.asleep),
                short(entry),
                entry_us as f64 / 1e3,
            );
        }
    }
}

/// Drains of 8 ms or more are counted apart; 30 ms or more get a line each.
const LONG_US: u64 = 8_000;
const LOG_US: u64 = 30_000;

struct Longest {
    why: &'static str,
    wall_us: u64,
    run_us: Option<u64>,
    backlog: u64,
    pending: u32,
    asleep: bool,
    entries: u64,
}

/// Drains past their spins since the last line: count, wall, the owning
/// companion's run time (cycles) in them, those it could be read for,
/// companions asleep at their start; the same for the long ones (with the
/// companions' calls queued and not run at their start); the longest.
#[derive(Default)]
struct Slow {
    n: u64,
    wall_us: u64,
    run_us: u64,
    timed: u64,
    asleep: u64,
    long_n: u64,
    long_wall_us: u64,
    long_run_us: u64,
    long_backlog: u64,
    longest: Option<Longest>,
}

static SLOW: Mutex<Slow> = Mutex::new(Slow {
    n: 0,
    wall_us: 0,
    run_us: 0,
    timed: 0,
    asleep: 0,
    long_n: 0,
    long_wall_us: 0,
    long_run_us: 0,
    long_backlog: 0,
    longest: None,
});

/// Every 5 s, per frame: calls queued, waits for a list's queue by why
/// (`defer: ...`); nothing while the cut has never been on.
pub(crate) fn line(frames: f64) {
    let queued = QUEUED.swap(0, Ordering::Relaxed);
    let handoffs = HANDOFFS.swap(0, Ordering::Relaxed);
    let mut waits = std::mem::take(&mut *WAITS.lock().unwrap_or_else(|e| e.into_inner()));
    let companions = COMPANIONS.load(Ordering::Relaxed);
    if companions == 0 || frames <= 0.0 {
        return;
    }
    waits.sort_by_key(|w| std::cmp::Reverse(w.2));
    let total_us: u64 = waits.iter().map(|w| w.2).sum();
    let by: Vec<String> = waits
        .iter()
        .map(|(why, n, us)| format!("{why}:{:.2}ms/{:.1}", *us as f64 / 1e3 / frames, *n as f64 / frames))
        .collect();
    let slow = std::mem::take(&mut *SLOW.lock().unwrap_or_else(|e| e.into_inner()));
    let share = |run: u64, wall: u64| if slow.timed == 0 { "-".to_owned() } else { format!("{:.2}", run as f64 / wall.max(1) as f64) };
    let longest = slow.longest.as_ref().map_or("none".to_owned(), |l| {
        format!(
            "{}:{:.1}ms/share {}/backlog {}/pending {}/asleep {}/run {}",
            l.why,
            l.wall_us as f64 / 1e3,
            l.run_us.map_or("-".to_owned(), |r| format!("{:.2}", r as f64 / l.wall_us.max(1) as f64)),
            l.backlog,
            l.pending,
            u8::from(l.asleep),
            l.entries
        )
    });
    let mut entries = std::mem::take(&mut *SLOW_ENTRIES.lock().unwrap_or_else(|e| e.into_inner()));
    entries.sort_by_key(|e| std::cmp::Reverse(e.3));
    let entries: Vec<String> = entries
        .iter()
        .take(4)
        .map(|&(name, len, n, us, most)| format!("{}:{:.2}ms/{}/most {:.1}", short(name_of(name, len)), us as f64 / 1e3 / frames, n, most as f64 / 1e3))
        .collect();
    // CGBJ C3HELP: drains that ran the queue, the calls they ran, ms
    // waiting for it and in all, a frame.
    let help: [u64; 4] = std::array::from_fn(|i| HELP[i].swap(0, Ordering::Relaxed));
    // CGBJ C3TRIM: closes a frame by the calls still queued, and those
    // that ran the queue down to the kept tail.
    let closes: Vec<String> = CLOSES
        .iter()
        .zip(CLOSE_SIZES)
        .map(|(n, name)| format!("{name}:{:.1}", n.swap(0, Ordering::Relaxed) as f64 / frames))
        .collect();
    // CGBJ C3LONG: items queued a frame, and the keys marked long.
    let (long_items, long_keys) = crate::sixty::long_line();
    tracing::info!(
        "defer: long_items={:.2} long_keys={long_keys} helped={:.2} helped_calls={:.0} help_wait_ms={:.2} help_ms={:.2} trims={:.2} closes={}",
        long_items as f64 / frames,
        help[0] as f64 / frames,
        help[1] as f64 / frames,
        help[2] as f64 / 1e3 / frames,
        help[3] as f64 / 1e3 / frames,
        TRIMS.swap(0, Ordering::Relaxed) as f64 / frames,
        closes.join(","),
    );
    tracing::info!(
        "defer: on={} queued={:.0} companions={companions} handoffs={:.2} wait_ms={:.2} waits={} | slow_n={:.2} slow_ms={:.2} slow_share={} slow_asleep={} long_n={} long_ms={:.1} long_share={} long_backlog={:.0} longest={longest} slow_calls={}",
        u8::from(on()),
        queued as f64 / frames,
        handoffs as f64 / frames,
        total_us as f64 / 1e3 / frames,
        if by.is_empty() { "none".to_owned() } else { by.join(",") },
        slow.n as f64 / frames,
        slow.wall_us as f64 / 1e3 / frames,
        share(slow.run_us, slow.wall_us),
        slow.asleep,
        slow.long_n,
        slow.long_wall_us as f64 / 1e3,
        share(slow.long_run_us, slow.long_wall_us),
        if slow.long_n > 0 { slow.long_backlog as f64 / slow.long_n as f64 } else { 0.0 },
        if entries.is_empty() { "none".to_owned() } else { entries.join(",") }
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::Ordering::Relaxed;

    fn deferral() -> &'static Deferral {
        Box::leak(Box::default())
    }

    /// Calls queued from one thread run in their order, across chunks and
    /// with closures too large to sit in place; a drain returns once all
    /// have run.
    #[test]
    fn queued_calls_run_in_order_and_drain_waits_for_them() {
        crate::sixty::test_cuts(crate::sixty::CUT_DEFER);
        let d = deferral();
        let seen = Arc::new(Mutex::new(Vec::new()));
        for i in 0..200_000u32 {
            let seen = seen.clone();
            if i % 1000 == 7 {
                // Past a quarter chunk: boxed.
                let big = [i; CHUNK / 8];
                call(d, move || seen.lock().unwrap().push(big[CHUNK / 8 - 1]));
            } else {
                let pad = [i as u8; 40];
                call(d, move || seen.lock().unwrap().push(i + u32::from(pad[0]) - u32::from(i as u8)));
            }
        }
        drain(d, "test");
        assert_eq!(d.pending.load(Relaxed), 0);
        let seen = seen.lock().unwrap();
        assert_eq!(seen.len(), 200_000);
        assert!(seen.iter().enumerate().all(|(i, &v)| v == i as u32));
    }

    /// A list another thread's companion holds calls for is drained before
    /// this thread queues its own: the calls of both run in order.
    #[test]
    fn a_list_handed_between_threads_keeps_its_order() {
        crate::sixty::test_cuts(crate::sixty::CUT_DEFER);
        let d = deferral();
        let seen = Arc::new(Mutex::new(Vec::new()));
        let theirs = seen.clone();
        std::thread::spawn(move || {
            for i in 0..50_000u32 {
                let seen = theirs.clone();
                call(d, move || seen.lock().unwrap().push(i));
            }
        })
        .join()
        .unwrap();
        for i in 50_000..60_000u32 {
            let seen = seen.clone();
            call(d, move || seen.lock().unwrap().push(i));
        }
        drain(d, "test");
        let seen = seen.lock().unwrap();
        assert!(seen.iter().enumerate().all(|(i, &v)| v == i as u32));
        assert_eq!(seen.len(), 60_000);
    }

    /// A thread's fill notes reach the bind after them in order with its
    /// list calls, whoever runs the queue (C3HELP: the note goes with it).
    #[test]
    fn a_thread_note_runs_between_its_list_calls() {
        crate::sixty::test_cuts(crate::sixty::CUT_DEFER);
        let d = deferral();
        let zero: &'static [u8; 16] = Box::leak(Box::new([0; 16]));
        let layout = zero.as_ptr() as u64;
        let seen = Arc::new(Mutex::new(Vec::new()));
        std::thread::spawn({
            let seen = seen.clone();
            move || {
                for i in 1..20_000u64 {
                    crate::tablefill::filled(i * 32, layout);
                    let seen = seen.clone();
                    call(d, move || seen.lock().unwrap().push(crate::tablefill::noted(i * 32).is_some()));
                    if i % 5000 == 0 {
                        drain(d, "test");
                    }
                }
                drain(d, "test");
            }
        })
        .join()
        .unwrap();
        let seen = seen.lock().unwrap();
        assert_eq!(seen.len(), 19_999);
        assert!(seen.iter().all(|&v| v));
    }

    /// C3HELP: a drain behind a companion held in one call runs the rest of
    /// the queue itself, in order, once that call ends.
    #[test]
    fn a_drain_runs_the_queue_behind_a_held_companion() {
        crate::sixty::test_cuts(crate::sixty::CUT_DEFER);
        let d = deferral();
        let seen = Arc::new(Mutex::new(Vec::new()));
        let gate = Arc::new(AtomicBool::new(false));
        let helped = std::thread::spawn({
            let (seen, gate) = (seen.clone(), gate.clone());
            move || {
                let held = gate.clone();
                call(d, move || {
                    while !held.load(Ordering::SeqCst) {
                        std::thread::sleep(std::time::Duration::from_millis(1));
                    }
                });
                for i in 0..10_000u32 {
                    let seen = seen.clone();
                    call(d, move || seen.lock().unwrap().push((i, COMPANION.get())));
                }
                let opener = std::thread::spawn(move || {
                    std::thread::sleep(std::time::Duration::from_millis(50));
                    gate.store(true, Ordering::SeqCst);
                });
                let before = HELP[1].load(Relaxed);
                drain(d, "test");
                opener.join().unwrap();
                HELP[1].load(Relaxed) - before
            }
        })
        .join()
        .unwrap();
        assert_eq!(d.pending.load(Relaxed), 0);
        let seen = seen.lock().unwrap();
        assert_eq!(seen.len(), 10_000);
        assert!(seen.iter().enumerate().all(|(i, &(v, as_companion))| v == i as u32 && as_companion));
        // (Other tests' drains add to the count too: at least this one's.)
        assert!(helped >= 9_000, "the drain ran {helped} of the calls");
    }

    /// C3TRIM: a close behind a held companion runs the queue down to the
    /// kept tail and leaves that to the companion; one under it runs none.
    #[test]
    fn a_close_runs_the_queue_down_to_the_kept_tail() {
        crate::sixty::test_cuts(crate::sixty::CUT_DEFER);
        let d = deferral();
        let seen = Arc::new(Mutex::new(Vec::new()));
        let gate = Arc::new(AtomicBool::new(false));
        let (left, small_left) = std::thread::spawn({
            let (seen, gate) = (seen.clone(), gate.clone());
            move || {
                let held = gate.clone();
                call(d, move || {
                    while !held.load(Ordering::SeqCst) {
                        std::thread::sleep(std::time::Duration::from_millis(1));
                    }
                });
                for i in 0..3_000u32 {
                    let seen = seen.clone();
                    call(d, move || seen.lock().unwrap().push(i));
                }
                let opener = std::thread::spawn({
                    let gate = gate.clone();
                    move || {
                        std::thread::sleep(std::time::Duration::from_millis(50));
                        gate.store(true, Ordering::SeqCst);
                    }
                });
                trim(d, 500);
                let left = d.pending.load(Relaxed);
                opener.join().unwrap();
                drain(d, "test");
                // A close with fewer queued than the tail does not run any.
                let small = deferral();
                let held = Arc::new(AtomicBool::new(false));
                let h = held.clone();
                call(small, move || {
                    while !h.load(Ordering::SeqCst) {
                        std::thread::sleep(std::time::Duration::from_millis(1));
                    }
                });
                for _ in 0..10 {
                    call(small, || {});
                }
                trim(small, 500);
                let small_left = small.pending.load(Relaxed);
                held.store(true, Ordering::SeqCst);
                drain(small, "test");
                (left, small_left)
            }
        })
        .join()
        .unwrap();
        assert!(left <= 500, "the close left {left} queued");
        assert_eq!(small_left, 11);
        assert_eq!(d.pending.load(Relaxed), 0);
        let seen = seen.lock().unwrap();
        assert!(seen.iter().enumerate().all(|(i, &v)| v == i as u32), "out of order");
        assert_eq!(seen.len(), 3_000);
    }
}
