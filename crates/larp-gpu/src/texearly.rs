//! C3DROPIT, the cut `tex`: a mip handle's host texture made ahead of the drain that records
//! its upload (`Host::mips_send`), on one thread of its own.
//! Ported from larpcity/larp #3092 by muffincobra (`LARP_TEX_EARLY`), GPL-3.0-or-later:
//! docs/topics/dropit-ports.md "Third: long frames while the city streams in".
//!
//! Without it the drain makes each texture the first time it records its upload, on the submit
//! thread, in the middle of recording a list. The storage threads that detile could make them,
//! but all of them would wait on the allocator's lock (`crate::texheap`) at once. One thread makes
//! them, at the usual priority (a drain may wait for the one it is making), and what is made ahead
//! of the drain is bounded: at most [`MOST`] textures (C3HUNT: [`MOST_WAS`] before) wait to be made, or, made, for their drain,
//! and at most [`MOST_BYTES`] of them. Past that, or with no thread, the drain makes the texture as
//! before. A making the host has no memory for is not kept: the drain tries again.
//!
//! Ours: the textures are given as their read lands, before it is detiled ([`give`]'s callers in
//! `crate::mips`), which is time the fork did not use. Only [`give`] looks at the cut. What was
//! given stays right whatever the cut does after: a texture's slot is closed by the one that needs
//! it, and one that is let go with no drain (its handle was released) is retired and counted off.
//! Made early, a texture is cut from `crate::texheap`'s heaps under the card's budget, and counted
//! with the streamed textures, exactly as the drain's are (docs/topics/card-memory.md).

use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU64, Ordering, Ordering::Relaxed};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Instant;

use windows::Win32::Graphics::Direct3D12::ID3D12Resource;

use crate::texcut::{self, Longest, N, nanos};
use crate::texevents::Hosted;

/// Textures that wait to be made early, or made early wait for their drain, at most.
///
/// C3HUNT: as many as [`MOST_BYTES`] holds of their usual 15 KB. With the reference's 256
/// ([`MOST_WAS`], `texroom=0` in a trial) the drains made 31 and 41 % of the textures that came in
/// the five seconds of a jump (`at_drain` of `at_drain` and `early`, c3hunt24 and c3hunt25), up to
/// 250 ms of the submitting thread (docs/topics/card-memory.md "Textures made ahead at a jump").
const MOST: u64 = 4096;
const MOST_WAS: u64 = 256;

/// Bytes of textures made early and waiting for their drain, at most, whatever their sizes.
const MOST_BYTES: u64 = 64 << 20;

/// What a [`Hosted`] keeps for making its texture early: the texture made early until the one that
/// needs it takes it, and where making it early stands.
#[derive(Default)]
pub(crate) struct Slot {
    early: Early<(ID3D12Resource, u64)>,
    track: Track,
}

/// [`MOST`], or what it was with `texroom=0` in a trial.
fn most() -> u64 {
    if crate::trial::on(crate::trial::Name::TexRoom, true) { MOST } else { MOST_WAS }
}

/// With `given` ones not dealt with yet, the one being made among them, whether the queue takes no
/// more. (It is made once, for [`MOST`]: this has it as it was with `texroom=0`.)
fn full(given: u64) -> bool {
    given > most()
}

/// Whether one more of `bytes` (`None`: not known, the drain's) may be made early beside those that
/// wait in `undrained`: if so, whether as many wait as did at most before, else why not.
fn let_in(undrained: &Undrained, bytes: Option<u64>) -> Result<bool, N> {
    undrained.room(bytes.ok_or(N::HeldBytes)?, most(), MOST_BYTES)?;
    Ok(undrained.get().0 >= MOST_WAS)
}

/// Textures made early and not drained yet.
static UNDRAINED: Undrained = Undrained::new();

/// Given and not dealt with yet.
static QUEUED: AtomicU64 = AtomicU64::new(0);

/// Textures given that wait to be made.
pub(crate) fn queued() -> u64 {
    QUEUED.load(Relaxed)
}

/// Textures made early that wait for their drain, and their bytes.
pub(crate) fn waiting() -> (u64, u64) {
    UNDRAINED.get()
}

/// With the cut on: has `hosted`'s host texture made ahead of the drain that records its upload,
/// on the thread that makes them. Each is given once.
pub(crate) fn give(hosted: &Arc<Hosted>) {
    if !texcut::on() || hosted.made().is_some() || hosted.unmade() || !hosted.early().track.give() {
        return;
    }
    static MAKER: OnceLock<Option<Ahead<Arc<Hosted>>>> = OnceLock::new();
    let maker = MAKER.get_or_init(|| Ahead::start("larp-mips-textures", MOST as usize, make));
    // (Counted before it is given: its thread may be done with it before `give` returns.)
    let before = QUEUED.fetch_add(1, Relaxed);
    let given = match maker {
        None => Given::Stopped,
        Some(_) if full(before) => Given::Full,
        Some(m) => m.give(hosted.clone()),
    };
    if given == Given::Queued {
        texcut::add(N::Given, 1);
    } else {
        QUEUED.fetch_sub(1, Relaxed);
        hosted.early().track.not_given();
        texcut::add(if given == Given::Full { N::Full } else { N::NoThread }, 1);
    }
}

/// One given is dealt with when this goes, whether its making returned or panicked.
struct Dealt;
impl Drop for Dealt {
    fn drop(&mut self) {
        QUEUED.fetch_sub(1, Relaxed);
    }
}

/// Makes the texture of one given to [`give`], on its thread.
fn make(hosted: Arc<Hosted>) {
    let _dealt = Dealt;
    let slot = hosted.early();
    // (The queue held one reference: one nothing else holds any more needs no texture.)
    if Arc::strong_count(&hosted) <= 1 {
        texcut::add(N::Unheld, 1);
        return slot.track.dealt_with();
    }
    // (Only this thread adds to the waiting: what it lets in stays within both bounds.)
    let past = match let_in(&UNDRAINED, hosted.bytes_estimate()) {
        Ok(past) => past,
        Err(why) => {
            texcut::add(why, 1);
            return slot.track.not_given();
        }
    };
    let began = Instant::now();
    match hosted.make_early() {
        MadeEarly::Made => {
            texcut::took(N::Made, N::MadeNs, Some(Longest::Early), nanos(began.elapsed()));
            texcut::add(N::MadePast, u64::from(past));
        }
        MadeEarly::NotMade => texcut::add(N::NotMade, 1),
        MadeEarly::Already => texcut::add(N::Already, 1),
    }
    slot.track.dealt_with();
}

/// [`Hosted::make_early`]'s making: the texture by `make`, counted as waiting under the slot's
/// lock, before a drain can take it.
pub(crate) fn make_counted(slot: &Slot, make: impl FnOnce() -> Option<(ID3D12Resource, u64)>) -> MadeEarly {
    make_into(&slot.early, &slot.track, &UNDRAINED, make, |(_, bytes)| *bytes)
}

/// The one that needs the texture takes what was made early in `slot`, if anything (waiting for a
/// making under way); none is made early from then on.
pub(crate) fn take(slot: &Slot) -> Option<(ID3D12Resource, u64)> {
    let (made, waited) = slot.early.close();
    if let Some(waited) = waited {
        texcut::took(N::Waits, N::WaitNs, Some(Longest::Wait), nanos(waited));
    }
    made
}

/// A drain recorded the first upload of `slot`'s texture: made early, it waits no more.
pub(crate) fn drained(slot: &Slot) {
    if slot.track.off(&UNDRAINED) {
        texcut::add(N::Drained, 1);
    }
}

/// `slot`'s texture is let go with its [`Hosted`]: one made early that had no drain is counted off,
/// and one nobody took is returned, to be retired as any.
pub(crate) fn let_go(slot: &Slot) -> Option<(ID3D12Resource, u64)> {
    if slot.track.untouched() {
        return None;
    }
    if slot.track.off(&UNDRAINED) {
        texcut::add(N::Dropped, 1);
    }
    slot.early.close().0
}

/// What [`Ahead::give`] did with a thing.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Given {
    /// It is done after what was given before it.
    Queued,
    /// As many as the queue holds wait already: not taken.
    Full,
    /// The thread is not running: not taken.
    Stopped,
}

/// Work given from any thread and done on one thread of its own, in the order given, with at most
/// a set number waiting.
struct Ahead<T> {
    to: std::sync::mpsc::SyncSender<T>,
    name: &'static str,
    /// It was said that the thread stopped.
    stop_said: AtomicBool,
}

impl<T: Send + 'static> Ahead<T> {
    /// The thread, named `name`, doing `work` with each thing given, at most `most` waiting;
    /// `None`, said once, if it could not be started. A panic in `work` is said once and counted,
    /// and the thread goes on to the next thing.
    fn start(name: &'static str, most: usize, work: impl Fn(T) + Send + 'static) -> Option<Ahead<T>> {
        let (to, from) = std::sync::mpsc::sync_channel::<T>(most);
        let run = move || {
            larp_tracy::thread_name(name);
            let mut panicked = false;
            while let Ok(thing) = from.recv() {
                if std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| work(thing))).is_err() {
                    texcut::add(N::Panicked, 1);
                    if !std::mem::replace(&mut panicked, true) {
                        tracing::error!("{name}: its work panicked; it goes on with the next (said once; counted)");
                    }
                }
            }
        };
        match std::thread::Builder::new().name(name.into()).spawn(run) {
            Ok(_) => Some(Ahead { to, name, stop_said: AtomicBool::new(false) }),
            Err(e) => {
                tracing::warn!(error = %e, "{name}: no thread of its own: the drains make every texture");
                None
            }
        }
    }

    /// `thing` is done after what was given before it, if it was taken.
    fn give(&self, thing: T) -> Given {
        match self.to.try_send(thing) {
            Ok(()) => Given::Queued,
            Err(std::sync::mpsc::TrySendError::Full(_)) => Given::Full,
            Err(std::sync::mpsc::TrySendError::Disconnected(_)) => {
                if !self.stop_said.swap(true, Relaxed) {
                    let name = self.name;
                    tracing::error!("{name}: its thread stopped: the drains make every texture from here on (said once)");
                }
                Given::Stopped
            }
        }
    }
}

/// A thing made early, ahead of the one that needs it: that one takes it ([`Early::close`]),
/// waiting for one being made, and from then on none is made early. A making that fails is not
/// kept.
struct Early<T>(Mutex<State<T>>);

enum State<T> {
    /// None yet; one may be made.
    Open,
    /// Made, for the one that needs it to take.
    Made(T),
    /// Taken, or none taken: none is made early.
    Closed,
}

impl<T> Default for Early<T> {
    fn default() -> Self {
        Early(Mutex::new(State::Open))
    }
}

impl<T> Early<T> {
    /// Makes it with `make`, unless it was made or closed. A `None` from `make` is not kept.
    fn make(&self, make: impl FnOnce() -> Option<T>) -> MadeEarly {
        // (Held while it is made: a `close` meanwhile waits for it.)
        let mut state = lock(&self.0);
        if !matches!(*state, State::Open) {
            return MadeEarly::Already;
        }
        match make() {
            Some(made) => {
                *state = State::Made(made);
                MadeEarly::Made
            }
            None => MadeEarly::NotMade,
        }
    }

    /// The one made early, if any, and how long this waited for a making under way (`None`: it did
    /// not wait); none is made early from now on.
    fn close(&self) -> (Option<T>, Option<std::time::Duration>) {
        let (mut state, waited) = match self.0.try_lock() {
            Ok(state) => (state, None),
            Err(std::sync::TryLockError::Poisoned(e)) => (e.into_inner(), None),
            Err(std::sync::TryLockError::WouldBlock) => {
                let _zone = larp_tracy::zone!("texture events: a drain waits for one made early");
                let began = Instant::now();
                let state = lock(&self.0);
                (state, Some(began.elapsed()))
            }
        };
        let made = match std::mem::replace(&mut *state, State::Closed) {
            State::Made(made) => Some(made),
            _ => None,
        };
        (made, waited)
    }
}

/// What a making early did.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum MadeEarly {
    /// Made it.
    Made,
    /// The host had no memory for it (not kept: the drain asks again).
    NotMade,
    /// It was made, or a drain is making it, already.
    Already,
}

/// Things made early and not drained yet, and their bytes.
struct Undrained {
    count: AtomicU64,
    bytes: AtomicU64,
}

impl Undrained {
    const fn new() -> Self {
        Undrained { count: AtomicU64::new(0), bytes: AtomicU64::new(0) }
    }

    fn get(&self) -> (u64, u64) {
        (self.count.load(Relaxed), self.bytes.load(Relaxed))
    }

    /// Whether one more of `bytes` keeps them within `most` things and `most_bytes` bytes; which
    /// bound it would pass, if not.
    fn room(&self, bytes: u64, most: u64, most_bytes: u64) -> Result<(), N> {
        let (count, now) = self.get();
        if count >= most {
            return Err(N::HeldCount);
        }
        if now.saturating_add(bytes) > most_bytes { Err(N::HeldBytes) } else { Ok(()) }
    }
}

/// Where making one thing early stands: not given (0), given, made early and not drained yet, and
/// dealt with; and its bytes. One made early is counted in an [`Undrained`] from its making on (under
/// its [`Early`]'s lock, before a drain can take it) until its drain, whichever thread gets there
/// first after.
#[derive(Default)]
struct Track(AtomicU8, AtomicU64);

const GIVEN: u8 = 1;
const WAITS: u8 = 2;
const DONE: u8 = 3;

impl Track {
    /// Given to be made early: `false` if it was before (and not handed back by
    /// [`Track::not_given`]).
    fn give(&self) -> bool {
        self.0.compare_exchange(0, GIVEN, Relaxed, Relaxed).is_ok()
    }

    /// Never given, or handed back.
    fn untouched(&self) -> bool {
        self.0.load(Relaxed) == 0
    }

    /// Not made early after all: the drain makes it.
    fn not_given(&self) {
        let _ = self.0.compare_exchange(GIVEN, 0, Relaxed, Relaxed);
    }

    /// Made early, of `bytes`. Called before what was made can be taken.
    fn made(&self, undrained: &Undrained, bytes: u64) {
        // (Its bytes before its state: a drain counts them off once it sees the state.)
        self.1.store(bytes, Relaxed);
        if self.0.compare_exchange(GIVEN, WAITS, Ordering::Release, Relaxed).is_ok() {
            undrained.count.fetch_add(1, Relaxed);
            undrained.bytes.fetch_add(bytes, Relaxed);
        }
    }

    /// What was given was dealt with, made early ([`Track::made`] counted it) or not.
    fn dealt_with(&self) {
        let _ = self.0.compare_exchange(GIVEN, DONE, Relaxed, Relaxed);
    }

    /// It had its drain, or is let go without one: whether it was waiting.
    fn off(&self, undrained: &Undrained) -> bool {
        if self.0.load(Relaxed) != WAITS || self.0.compare_exchange(WAITS, DONE, Ordering::Acquire, Relaxed).is_err() {
            return false;
        }
        undrained.count.fetch_sub(1, Relaxed);
        undrained.bytes.fetch_sub(self.1.load(Relaxed), Relaxed);
        true
    }
}

/// Makes a thing early into `early` with `make`, counting it, of the bytes `bytes` gives, in
/// `undrained` (`track`) under `early`'s lock, before one that needs it can take it.
fn make_into<T>(
    early: &Early<T>,
    track: &Track,
    undrained: &Undrained,
    make: impl FnOnce() -> Option<T>,
    bytes: impl FnOnce(&T) -> u64,
) -> MadeEarly {
    early.make(|| {
        let made = make()?;
        track.made(undrained, bytes(&made));
        Some(made)
    })
}

/// `mutex`'s lock, whether or not a thread panicked holding it.
fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|e| e.into_inner())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicU32;
    use std::sync::mpsc;
    use std::time::Duration;

    const TEN: Duration = Duration::from_secs(10);

    /// One of `bytes` made early waits in `undrained`.
    fn one_waits(undrained: &Undrained, bytes: u64) {
        Track(AtomicU8::new(GIVEN), AtomicU64::new(0)).made(undrained, bytes);
    }

    /// What threads give is done on the one thread, each giver's in the order it gave them, none
    /// lost.
    #[test]
    fn work_given_from_many_threads_is_done_on_one_in_each_givers_order() {
        let done: Arc<Mutex<Vec<(std::thread::ThreadId, usize, usize)>>> = Arc::default();
        let (finished, all_done) = mpsc::channel();
        let ahead = {
            let done = done.clone();
            Ahead::start("ahead-test", 8 * 500, move |(giver, n): (usize, usize)| {
                let mut done = done.lock().unwrap();
                done.push((std::thread::current().id(), giver, n));
                if done.len() == 8 * 500 {
                    finished.send(()).unwrap();
                }
            })
            .expect("a thread")
        };
        std::thread::scope(|s| {
            for giver in 0..8 {
                let ahead = &ahead;
                s.spawn(move || (0..500).for_each(|n| assert_eq!(ahead.give((giver, n)), Given::Queued)));
            }
        });
        all_done.recv_timeout(TEN).expect("all done");
        let done = done.lock().unwrap();
        assert!(done.iter().all(|&(t, _, _)| t == done[0].0), "all on one thread");
        for giver in 0..8 {
            let order: Vec<usize> = done.iter().filter(|d| d.1 == giver).map(|d| d.2).collect();
            assert_eq!(order, (0..500).collect::<Vec<_>>(), "giver {giver} in order");
        }
    }

    /// No more than the most given wait: past that a thing is not taken, and what was taken is
    /// still done; a panic in the work is not the thread's end.
    #[test]
    fn past_the_most_waiting_a_thing_is_not_taken() {
        let (go, wait) = mpsc::channel::<()>();
        let wait = Mutex::new(wait);
        let (done, all_done) = mpsc::channel();
        let ahead = Ahead::start("ahead-test-most", 2, move |n: u32| {
            wait.lock().unwrap_or_else(|e| e.into_inner()).recv().unwrap();
            done.send(n).unwrap();
            assert_ne!(n, 0, "the work panics");
        })
        .expect("a thread");
        let given: Vec<Given> = (0..8).map(|n| ahead.give(n)).collect();
        // One may be taken off the queue already: at most 3 in all.
        let queued = given.iter().filter(|&&g| g == Given::Queued).count();
        assert!((2..=3).contains(&queued), "{given:?}");
        assert!(given[queued..].iter().all(|&g| g == Given::Full), "{given:?}");
        (0..queued).for_each(|_| go.send(()).unwrap());
        let got: Vec<u32> = (0..queued).map(|_| all_done.recv_timeout(TEN).unwrap()).collect();
        assert_eq!(got, (0..queued as u32).collect::<Vec<_>>());
    }

    /// A making early that fails is not kept: it may be made again, and else the drain makes it.
    #[test]
    fn a_failed_making_early_is_not_kept() {
        let early = Early::default();
        assert_eq!(early.make(|| None), MadeEarly::NotMade);
        assert_eq!(early.make(|| Some(3)), MadeEarly::Made);
        assert_eq!(early.make(|| Some(4)), MadeEarly::Already);
        assert_eq!(early.close().0, Some(3));
        assert_eq!(early.close().0, None);
        assert_eq!(early.make(|| Some(1)), MadeEarly::Already, "none is made early once the drain asked");
    }

    /// A drain that takes one and is done with it before its maker says it dealt with it leaves
    /// none counted.
    #[test]
    fn a_drain_done_before_the_maker_says_so_leaves_none_counted() {
        let (early, track, undrained) = (Early::default(), Track::default(), Undrained::new());
        assert!(track.untouched() && track.give() && !track.give());
        assert_eq!(make_into(&early, &track, &undrained, || Some(5u32), |_| 10), MadeEarly::Made);
        assert_eq!(undrained.get(), (1, 10), "counted at its making");
        assert_eq!(early.close().0, Some(5));
        assert!(track.off(&undrained));
        track.dealt_with();
        assert!(!track.off(&undrained) && !track.give(), "counted off once, and not given again");
        assert_eq!(undrained.get(), (0, 0));
        // One that was not made is never counted.
        let (early, track) = (Early::<u32>::default(), Track::default());
        assert!(track.give());
        assert_eq!(make_into(&early, &track, &undrained, || None, |_| 1), MadeEarly::NotMade);
        track.dealt_with();
        assert!(!track.off(&undrained));
        assert_eq!(undrained.get(), (0, 0));
    }

    /// Only as many bytes as the bound holds are let in, whatever the sizes, with the bound on their
    /// number there is and the one there was; one larger than the bound never is.
    #[test]
    fn what_is_made_early_stays_within_both_bounds() {
        let sizes = [64 << 10, 1 << 20, 22 << 20, 256 << 10, 9 << 20];
        for most in [MOST_WAS, MOST] {
            let undrained = Undrained::new();
            let mut waiting = std::collections::VecDeque::new();
            let (mut held, mut top) = ([0; 2], 0);
            // (One in three steps drains one: twice as many steps as may wait reach their number.)
            for n in 0..1200 + 2 * most as usize {
                // (Large and small at first, then small ones alone, which the count bounds.)
                let bytes = if n < 600 { sizes[n % sizes.len()] } else { 4096 };
                match undrained.room(bytes, most, MOST_BYTES) {
                    Ok(()) => {
                        let track = Track::default();
                        assert!(track.give());
                        track.made(&undrained, bytes);
                        waiting.push_back(track);
                    }
                    Err(N::HeldBytes) => held[0] += 1,
                    Err(_) => held[1] += 1,
                }
                let (count, bytes) = undrained.get();
                assert!(count <= most && bytes <= MOST_BYTES, "{count} {bytes} after {n}");
                top = top.max(bytes);
                if n % 3 == 0
                    && let Some(track) = waiting.pop_front()
                {
                    assert!(track.off(&undrained));
                }
            }
            assert!(held[0] > 0 && held[1] > 0 && top > MOST_BYTES / 2, "{most}: {held:?} {top}");
            assert!(Undrained::new().room(MOST_BYTES + 1, most, MOST_BYTES).is_err());
            assert!(waiting.iter().all(|t| t.off(&undrained)));
            assert_eq!(undrained.get(), (0, 0));
        }
    }

    /// C3HUNT: a jump's textures wait in their thousands, small as they are; larger ones wait as few as before the bytes let in no more.
    #[test]
    fn a_jumps_textures_wait_in_their_thousands_within_the_bytes() {
        let waiting = |bytes: u64, most: u64| {
            let undrained = Undrained::new();
            let mut n = 0;
            while undrained.room(bytes, most, MOST_BYTES).is_ok() {
                one_waits(&undrained, bytes);
                n += 1;
            }
            n
        };
        let usual = 15 << 10;
        assert_eq!((waiting(usual, MOST), waiting(usual, MOST_WAS)), (4096, 256));
        for large in [1 << 20, 5 << 20] {
            assert_eq!(waiting(large, MOST), MOST_BYTES / large);
        }
    }

    /// C3HUNT: what is made ahead goes by [`MOST`], and is told of from [`MOST_WAS`] on; with `texroom=0` in a trial the bound and the
    /// queue are what they were.
    #[test]
    fn a_trial_has_the_old_bound_and_the_old_queue_again() {
        use crate::trial::{Name, tests::HERE};
        fn both<T>(ask: impl Fn() -> T) -> (T, T) {
            let now = ask();
            HERE.set(Some((Name::TexRoom, 0.0)));
            let was = ask();
            HERE.set(None);
            (now, was)
        }
        let (undrained, usual) = (Undrained::new(), 15 << 10);
        let asked = || both(|| let_in(&undrained, Some(usual)));
        (1..MOST_WAS).for_each(|_| one_waits(&undrained, usual));
        assert_eq!(asked(), (Ok(false), Ok(false)));
        one_waits(&undrained, usual);
        assert_eq!(asked(), (Ok(true), Err(N::HeldCount)));
        (MOST_WAS..MOST).for_each(|_| one_waits(&undrained, usual));
        assert_eq!(undrained.get().0, MOST);
        assert_eq!(asked(), (Err(N::HeldCount), Err(N::HeldCount)));
        assert_eq!(let_in(&Undrained::new(), None), Err(N::HeldBytes));
        // (One of the given is being made, the others stand in the queue.)
        assert_eq!([MOST_WAS, MOST_WAS + 1, MOST, MOST + 1].map(|n| both(|| full(n))), [(false, false), (false, true), (false, true), (true, true)]);
    }

    /// The whole way on the card, with the host device of the layer: a mip handle's texture given is
    /// made on the thread and counted, is the one the drain asks for, and waits no more after its
    /// drain; one let go before any is retired and counted off; with the cut off none is made early.
    /// By hand (it makes the layer's own device):
    /// `cargo test -p larp-gpu --lib -- --ignored a_texture_made_early`.
    #[test]
    #[ignore = "makes the layer's host device; run by hand"]
    fn a_texture_made_early_is_the_one_the_drain_takes() {
        use crate::texevents::{Maker, handle_shape};
        crate::nvprofile::LEAVE.store(true, Relaxed);
        crate::host::host().expect("a card");
        // BC7, 512 x 256, 10 levels; every texture here of that description.
        let mut desc = [0u32; 14];
        (desc[0], desc[4], desc[6], desc[7], desc[8], desc[9]) = (3, 512, 256, 1 | 10 << 16, 98, 1);
        let shape = handle_shape(&crate::resource::placed_desc_key(&desc), 0).expect("a shape");
        let hosted = || Hosted::for_handle(&shape).expect("described");
        let until = |what: &dyn Fn() -> bool| {
            let began = Instant::now();
            while !what() {
                assert!(began.elapsed() < TEN);
                std::thread::sleep(Duration::from_millis(1));
            }
        };
        texcut::tests::ON.set(Some(false));
        let off = hosted();
        give(&off);
        assert!(queued() == 0 && off.early().track.untouched());
        let plain = off.texture(Maker::Drain).expect("made by the drain").clone();
        let bytes = off.bytes().expect("its bytes");
        texcut::tests::ON.set(Some(true));
        assert_eq!(off.bytes_estimate(), Some(bytes), "the estimate is what it took");
        let kept = hosted();
        give(&kept);
        until(&|| queued() == 0);
        assert_eq!(waiting(), (1, bytes));
        let early = kept.made().expect("made before the drain asks").clone();
        assert_eq!(kept.bytes(), Some(bytes));
        // SAFETY: plain queries.
        assert_eq!(unsafe { early.GetDesc() }, unsafe { plain.GetDesc() });
        assert_eq!(kept.texture(Maker::Drain), Some(&early));
        kept.drained();
        assert_eq!(waiting(), (0, 0));
        give(&kept);
        assert_eq!(queued(), 0, "not given again");
        let gone = hosted();
        give(&gone);
        until(&|| queued() == 0);
        assert_eq!(waiting(), (1, bytes));
        drop(gone);
        assert_eq!(waiting(), (0, 0), "counted off with no drain");
        texcut::tests::ON.set(None);
    }

    /// A drain that asks while one is made early waits for that making and takes it: nothing is
    /// made twice.
    #[test]
    fn a_drain_asking_while_one_is_made_early_waits_for_it() {
        let early = Arc::new(Early::default());
        let makings = Arc::new(AtomicU32::new(0));
        let (started, has_started) = mpsc::channel();
        let (go, wait) = mpsc::channel::<()>();
        let maker = {
            let (early, makings) = (early.clone(), makings.clone());
            std::thread::spawn(move || {
                early.make(|| {
                    started.send(()).unwrap();
                    wait.recv().unwrap();
                    makings.fetch_add(1, Relaxed);
                    Some(5)
                })
            })
        };
        has_started.recv().unwrap();
        let drain = {
            let early = early.clone();
            std::thread::spawn(move || early.close())
        };
        std::thread::sleep(Duration::from_millis(50));
        assert!(!drain.is_finished(), "the drain waits for the making early");
        go.send(()).unwrap();
        assert_eq!(maker.join().unwrap(), MadeEarly::Made);
        let (made, waited) = drain.join().unwrap();
        assert_eq!(made, Some(5), "the drain took the one made early");
        assert!(waited.is_some_and(|w| w >= Duration::from_millis(30)), "its wait is timed: {waited:?}");
        assert_eq!(makings.load(Relaxed), 1);
    }
}
