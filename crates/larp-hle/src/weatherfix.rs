//! C3TU: a weather that a script asked for no longer stays for good. `docs/topics/title-update.md`, "The weather".
//!
//! The title's weather follows its region's cycle unless one is **forced**. A script forces one at once or after a fade
//! (the **pending** weather), and gives it back with `CLEAR_WEATHER_OVERRIDE`. Three states have no way out of them in
//! the title's own code (1.0.2.1), or none that looks right:
//!
//! 1. **Cleared during its fade.** `FUN_143eb8510` returns when nothing is forced *yet*; the fade goes on, and at its end
//!    the weather is forced with nobody left to clear it. A player who walks out of such a place within its fade
//!    (`voiceinfield`: 5 and 7 s) keeps that weather. The title's own release of a mission's environment
//!    (`FUN_143346330`) has the missing case: a fade that is pending gets a return after it (`FUN_142372260`).
//! 2. **The region changed on the way back.** The return ends in `FUN_142370c10(type, 0)`, which does nothing if the
//!    region's cycle does not have that weather. The story changes the region (`gamemodes` `1643D2`); a return of 100 s
//!    begun before that ends in the forced weather.
//! 3. **Cleared again and again.** With a forced weather that the cycle does not have, each clear picks another weather at
//!    random and begins a fade of 45 s anew: the sky changes with every call and arrives nowhere.
//!
//! A script that ends does not give its weather back either (`FUN_1419035d0` gives back the clock's pause and much else).
//! A mission's environment does, when it leaves; what is still held [`LEFT`] after its script ended is given back
//! here, the title's way.
//!
//! **Where.** Seven calls get ours in their place: the clear, the two sets and the freeze in their natives' handlers (on
//! the script's thread, under the natives' lock), a script's end, the pending weather's step (only while there is one) and
//! a call beside it that every frame has. [`line`] counts what each did; a count that stays 0 means that the title never
//! needed it.

use std::sync::atomic::{AtomicBool, AtomicI32, AtomicU32, AtomicU64, AtomicUsize, Ordering::Acquire, Ordering::Relaxed, Ordering::Release};
use std::time::Instant;

/// In the handler of `CLEAR_WEATHER_OVERRIDE`: the call of `FUN_143eb8510()`.
const CLEAR: usize = 0x3e8_348a;
const CLEAR_CALL: [u8; 5] = [0xE8, 0x81, 0x50, 0x03, 0x00];
const CLEAR_FN: usize = 0x3eb_8510;
/// Of `SET_WEATHER_TYPE`: `FUN_143e950f0(type, now, force, fade, seconds, flags, reset)`.
const SET: usize = 0x3e9_212a;
const SET_CALL: [u8; 5] = [0xE8, 0xC1, 0x2F, 0x00, 0x00];
const SET_FN: usize = 0x3e9_50f0;
/// Of `SET_WEATHER_TYPE_OVERTIME`: `FUN_143e951a0(type, seconds, seconds of the return)`.
const OVERTIME: usize = 0x3e9_209d;
const OVERTIME_CALL: [u8; 5] = [0xE8, 0xFE, 0x30, 0x00, 0x00];
const OVERTIME_FN: usize = 0x3e9_51a0;
/// Of native `247EEB5028B53208`: the weather's step held (`FUN_143e95250(held)`).
const FREEZE: usize = 0x3e9_1fe7;
const FREEZE_CALL: [u8; 5] = [0xE8, 0x64, 0x32, 0x00, 0x00];
const FREEZE_FN: usize = 0x3e9_5250;
/// The one call of the pending weather's step (`FUN_142371b40(allowed)`, in `FUN_1405ddda0`, in each frame that has one).
const STEP: usize = 0x5d_e426;
const STEP_CALL: [u8; 5] = [0xE8, 0x15, 0x37, 0xD9, 0x01];
const STEP_FN: usize = 0x237_1b40;
/// Beside it (`FUN_1405dcc40`, once a frame): the call of `FUN_1405dd900()`, whatever the weather does.
const FRAME: usize = 0x5d_ccb9;
const FRAME_CALL: [u8; 5] = [0xE8, 0x42, 0x0C, 0x00, 0x00];
const FRAME_FN: usize = 0x5d_d900;
/// In a script thread's end (`FUN_1419035d0`): its last call, `FUN_141f67d60(thread)`.
const END: usize = 0x190_37e0;
const END_CALL: [u8; 5] = [0xE8, 0x7B, 0x45, 0x66, 0x00];
const END_FN: usize = 0x1f6_7d60;

/// The running script's thread, or null (`FUN_140a54d90()`).
const THREAD_FN: usize = 0xa5_4d90;
/// The title's own steps: a fade begun (`type, seconds, forced at its end`), a return after it (`seconds`), a weather
/// forced (`type, flags`), the cycle joined (`type, or any`), whether the region's cycle has a weather
/// (`type, *place, *offset`).
const FADE_FN: usize = 0x237_0eb0;
const RETURN_FN: usize = 0x237_2260;
const FORCE_FN: usize = 0x237_1e60;
const JOIN_FN: usize = 0x237_0c10;
/// The missions' environments: their table (groups, count, entries), and the title's own search of it for one that is in
/// use besides `except` (`groups, entries, except`; null: none), as each one's release asks.
const ENVIRONMENTS: usize = 0x856_e340;
const IN_USE_FN: usize = 0x334_6a50;
const HAS_FN: usize = 0x237_0a60;

/// The forced weather (-1: none), the pending one (-1: none), whether it is forced at its fade's end, whether a return
/// follows, and whether the weather is held.
const FORCED: usize = 0xab4_61cc;
const PENDING: usize = 0xab4_61b0;
const FORCES: usize = 0xab4_61c5;
const RETURNS: usize = 0xab4_61c6;
const HELD: usize = 0xab4_61d0;

/// A return's time (ms): what the title's scripts give nearly everywhere.
const RETURN: u32 = 100_000;
static RETURN_MS: AtomicU32 = AtomicU32::new(RETURN);
/// The flag of a weather forced at the end of a fade (`FUN_142371b40`).
const AFTER_FADE: u32 = 2;
/// How long after its script's end a weather may stay forced, for the mission's environment to give it back first.
const LEFT: u64 = 120_000;
static LEFT_MS: AtomicU64 = AtomicU64::new(LEFT);

static BASE: AtomicUsize = AtomicUsize::new(0);
/// Ours is on (a test run switches it).
static ON: AtomicBool = AtomicBool::new(true);

/// The script thread whose weather is forced or fading in, the weather, and when that thread ended (ms, 0: it runs).
static OWNER: AtomicUsize = AtomicUsize::new(0);
static OWNED: AtomicI32 = AtomicI32::new(-1);
static LEFT_AT: AtomicU64 = AtomicU64::new(0);
/// The same for the weather's step held.
static HOLDER: AtomicUsize = AtomicUsize::new(0);
static HOLD_LEFT_AT: AtomicU64 = AtomicU64::new(0);

/// What ours did since the start.
static RETURNED: AtomicU32 = AtomicU32::new(0);
static REJOINED: AtomicU32 = AtomicU32::new(0);
static AGAIN: AtomicU32 = AtomicU32::new(0);
static GIVEN_BACK: AtomicU32 = AtomicU32::new(0);
static SAID: AtomicU64 = AtomicU64::new(0);

/// The weather's state, as the title holds it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct State {
    forced: i32,
    pending: i32,
    forces: bool,
    returns: bool,
}

/// What a script's clear needs.
#[derive(Debug, PartialEq, Eq)]
enum Clear {
    /// The title's own.
    Titles,
    /// Its weather still fades in: a return after the fade.
    Return,
    /// It is on its way back already: nothing.
    Under,
}

/// `has`: the region's cycle has the forced weather.
fn clear_needs(s: State, has: impl FnOnce(i32) -> bool) -> Clear {
    if s.forced < 0 {
        if s.pending >= 0 && s.forces && !s.returns { Clear::Return } else { Clear::Titles }
    } else if s.pending >= 0 && !s.forces && !has(s.forced) {
        Clear::Under
    } else {
        Clear::Titles
    }
}

/// The pending weather's step ended a return without joining the cycle: the weather it had faded to.
fn return_lost(before: State, after: State) -> Option<i32> {
    (before.pending >= 0 && !before.forces && after.pending < 0 && after.forced >= 0).then_some(before.pending)
}

/// Whether a weather forced by a script that ended is still that script's, with nothing under way that ends it.
fn still_owned(s: State, owned: i32) -> bool {
    owned >= 0
        && ((s.forced == owned && (s.pending < 0 || (s.forces && !s.returns)))
            || (s.forced < 0 && s.pending == owned && s.forces && !s.returns))
}

fn title<F: Copy>(rva: usize) -> F {
    const { assert!(size_of::<F>() == size_of::<usize>()) };
    let at = BASE.load(Acquire) + rva;
    // SAFETY: every caller names a function of the one build these offsets are of, with its signature.
    unsafe { std::mem::transmute_copy(&at) }
}

fn read<T: Copy>(rva: usize) -> T {
    // SAFETY: the title's own weather state, in its image.
    unsafe { ((BASE.load(Acquire) + rva) as *const T).read_volatile() }
}

fn state() -> State {
    State { forced: read(FORCED), pending: read(PENDING), forces: read::<u8>(FORCES) != 0, returns: read::<u8>(RETURNS) != 0 }
}

fn cycle_has(weather: i32) -> bool {
    let (mut place, mut offset) = (0i32, 0u32);
    title::<extern "system" fn(i32, *mut i32, *mut u32) -> u8>(HAS_FN)(weather, &mut place, &mut offset) != 0
}

/// Milliseconds since the first call, never 0.
fn now() -> u64 {
    static START: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();
    START.get_or_init(Instant::now).elapsed().as_millis() as u64 + 1
}

fn disown() {
    OWNER.store(0, Relaxed);
    OWNED.store(-1, Relaxed);
    LEFT_AT.store(0, Relaxed);
}

/// The running script's thread holds what is forced or fading in now.
fn own() {
    let s = state();
    let weather = if s.pending >= 0 && s.forces { s.pending } else { s.forced };
    OWNED.store(weather, Relaxed);
    LEFT_AT.store(0, Relaxed);
    OWNER.store(if weather < 0 { 0 } else { title::<extern "system" fn() -> usize>(THREAD_FN)() }, Relaxed);
}

/// The fade that is pending gets a return after it.
fn return_after() {
    title::<extern "system" fn(f32)>(RETURN_FN)(RETURN_MS.load(Relaxed) as f32 / 1000.0);
}

extern "system" fn clear() {
    let needs = if ON.load(Relaxed) { clear_needs(state(), cycle_has) } else { Clear::Titles };
    match needs {
        Clear::Titles => title::<extern "system" fn()>(CLEAR_FN)(),
        Clear::Return => {
            return_after();
            RETURNED.fetch_add(1, Relaxed);
        }
        Clear::Under => {
            AGAIN.fetch_add(1, Relaxed);
        }
    }
    disown();
}

extern "system" fn set(weather: u32, now: u8, force: u8, fade: u8, seconds: f32, flags: u8, reset: u8) {
    title::<extern "system" fn(u32, u8, u8, u8, f32, u8, u8)>(SET_FN)(weather, now, force, fade, seconds, flags, reset);
    own();
}

extern "system" fn overtime(weather: u32, seconds: f32, back: f32) {
    title::<extern "system" fn(u32, f32, f32)>(OVERTIME_FN)(weather, seconds, back);
    // It gives itself back.
    disown();
}

extern "system" fn freeze(held: u8) {
    title::<extern "system" fn(u8)>(FREEZE_FN)(held);
    HOLD_LEFT_AT.store(0, Relaxed);
    HOLDER.store(if held == 0 { 0 } else { title::<extern "system" fn() -> usize>(THREAD_FN)() }, Relaxed);
}

extern "system" fn ended(thread: usize) -> usize {
    if thread != 0 {
        for (holder, at) in [(&OWNER, &LEFT_AT), (&HOLDER, &HOLD_LEFT_AT)] {
            if holder.compare_exchange(thread, 0, Relaxed, Relaxed).is_ok() {
                at.store(now(), Relaxed);
            }
        }
    }
    title::<extern "system" fn(usize) -> usize>(END_FN)(thread)
}

/// Once a frame, whether a weather is pending or not (the pending weather's step is called for one only).
extern "system" fn frame() {
    title::<extern "system" fn()>(FRAME_FN)();
    trial::jobs();
    if ON.load(Relaxed) {
        given_back();
    }
}

extern "system" fn pending_step(allowed: u8) -> usize {
    let before = state();
    let done = title::<extern "system" fn(u8) -> usize>(STEP_FN)(allowed);
    if ON.load(Relaxed) {
        if let Some(weather) = return_lost(before, state()) {
            // The sky shows `weather`; from there into the region's cycle, as the title's own clear does it.
            title::<extern "system" fn(u32, u32)>(FORCE_FN)(weather as u32, AFTER_FADE);
            title::<extern "system" fn(i32, u8)>(JOIN_FN)(weather, 1);
            REJOINED.fetch_add(1, Relaxed);
        }
    }
    done
}

/// Whether a mission's environment is in use. Its release gives back whatever weather is forced then, and it may have
/// asked for the same weather as a script before it.
fn environment() -> bool {
    let table: usize = read(ENVIRONMENTS);
    if table == 0 {
        return false;
    }
    // SAFETY: the title's own table, made once at its start.
    let (groups, entries) = unsafe { ((table as *const u32).read_volatile(), ((table + 8) as *const usize).read_volatile()) };
    title::<extern "system" fn(u32, usize, i32) -> usize>(IN_USE_FN)(groups, entries, 0) != 0
}

/// Whether `at` (a script's end) is [`LEFT`] past and no mission's environment is there to give back; then it is taken.
/// With one there, it is asked again in 5 s.
fn due(at: &AtomicU64) -> bool {
    let (left, wait, now) = (at.load(Relaxed), LEFT_MS.load(Relaxed), now());
    if left == 0 || now.saturating_sub(left) < wait {
        return false;
    }
    let next = if environment() { (now + 5_000).saturating_sub(wait) } else { 0 };
    at.compare_exchange(left, next, Relaxed, Relaxed).is_ok() && next == 0
}

fn given_back() {
    if due(&HOLD_LEFT_AT) && read::<u8>(HELD) != 0 {
        title::<extern "system" fn(u8)>(FREEZE_FN)(0);
        GIVEN_BACK.fetch_add(1, Relaxed);
    }
    if due(&LEFT_AT) {
        let (s, owned) = (state(), OWNED.swap(-1, Relaxed));
        if still_owned(s, owned) {
            // As `FUN_143346330` releases a mission's environment.
            if s.pending < 0 {
                title::<extern "system" fn(i32, f32, u8)>(FADE_FN)(owned, 2.5, 1);
            }
            return_after();
            GIVEN_BACK.fetch_add(1, Relaxed);
        }
    }
}

/// The counters, when one has moved.
fn line() {
    let counts = [&RETURNED, &REJOINED, &AGAIN, &GIVEN_BACK].map(|n| n.load(Relaxed));
    let sum = counts.iter().map(|&n| u64::from(n)).sum::<u64>();
    if SAID.swap(sum, Relaxed) == sum {
        return;
    }
    let ([returned, rejoined, again, given], s) = (counts, state());
    tracing::info!(
        "title update weather: cleared_in_fade={returned} region_changed={rejoined} cleared_again={again} \
         left_by_scripts={given} forced={} pending={} held={}",
        s.forced,
        s.pending,
        read::<u8>(HELD)
    );
}

/// Places the hooks (`LARP_TITLE_UPDATE=0` or `LARP_WEATHER_STUCK=0`: none).
///
/// # Safety
/// `base` is the title's mapped image of [`crate::mouselook::BUILD`], none of whose code runs yet.
pub unsafe fn install(base: usize) {
    if [std::env::var("LARP_TITLE_UPDATE"), std::env::var("LARP_WEATHER_STUCK")].iter().flatten().any(|v| v.trim() == "0") {
        tracing::info!("title update: a script's weather stays as the title keeps it");
        return;
    }
    BASE.store(base, Release);
    let calls: [(&str, usize, &[u8; 5], usize); 7] = [
        ("the weather's clear", CLEAR, &CLEAR_CALL, clear as *const () as usize),
        ("a weather set", SET, &SET_CALL, set as *const () as usize),
        ("a weather set for a time", OVERTIME, &OVERTIME_CALL, overtime as *const () as usize),
        ("the weather held", FREEZE, &FREEZE_CALL, freeze as *const () as usize),
        ("a script's end", END, &END_CALL, ended as *const () as usize),
        ("the pending weather's step", STEP, &STEP_CALL, pending_step as *const () as usize),
        ("the weather's frame", FRAME, &FRAME_CALL, frame as *const () as usize),
    ];
    let mut placed = 0;
    for (what, at, call, hook) in calls {
        // SAFETY: the call's bytes are compared; each hook has the signature of the function the call named and lives as
        // long as the process; no title code runs yet.
        match unsafe { larp_loader::call_site(base + at, call, hook) } {
            Ok(()) => placed += 1,
            Err(e) => tracing::warn!("title update: {what} at title+{at:#x} not hooked: {e}; it stays the title's"),
        }
    }
    larp_gpu::threadset::each_step(line);
    tracing::info!("title update: a script's weather goes back to the region's cycle ({placed} of 7 hooks; LARP_WEATHER_STUCK=0: the title's own)");
    trial::start();
}

/// A trial of the three states with the title's own natives (`LARP_WEATHER_TRIAL=<seconds after the world stands>`), each
/// first with ours off, then on. It changes the weather of the run it is in.
mod trial {
    use super::*;
    use crate::scriptfix::Call;
    use std::sync::{Mutex, mpsc};
    use std::time::Duration;

    const SET_NATIVE: usize = 0x3e9_20d0;
    const OVERTIME_NATIVE: usize = 0x3e9_2070;
    const CLEAR_NATIVE: usize = 0x3e8_3470;
    /// The region and its cycle, set by their names (`A1AFF1EBFAAD1345`) and by their places in the title's table, which
    /// it keeps at [`REGION`].
    const REGION_NATIVE: usize = 0x3e9_1ed0;
    const REGION_FN: usize = 0x237_07d0;
    const REGION: usize = 0xab4_6548;
    /// Nothing forced, nothing pending, at once (`FUN_142370e70()`).
    const NATURAL_FN: usize = 0x237_0e70;
    /// A weather's index from its name's hash.
    const INDEX_FN: usize = 0x1cd_5210;
    /// Weathers the scripts ask for, and the regions the story sets (`gamemodes` `1643D2`).
    const WEATHERS: [u32; 8] =
        [0x614A_1F91, 0xCF3A_0F21, 0xD61B_DE01, 0x57F5_3C65, 0x6563_BA05, 0x9033_FF87, 0x320D_0951, 0x7C1C_4A13];
    const REGIONS: [(u32, u32); 5] = [
        (0x6C51_F409, 0xB0F3_4E0C),
        (0x91F6_D955, 0xE402_EEEA),
        (0x6A4F_DBC9, 0x6F9D_6D8A),
        (0x6A4F_DBC9, 0x011C_FBC6),
        (0x3EAC_282A, 0xD74C_17E3),
    ];

    type Job = Box<dyn FnOnce() + Send>;
    static RUNS: AtomicBool = AtomicBool::new(false);
    static JOBS: Mutex<Vec<Job>> = Mutex::new(Vec::new());

    /// The jobs that wait, on the title's thread.
    pub fn jobs() {
        if RUNS.load(Relaxed) {
            let waiting = std::mem::take(&mut *JOBS.lock().unwrap_or_else(|e| e.into_inner()));
            waiting.into_iter().for_each(|job| job());
        }
    }

    /// `f`'s answer from the title's own thread, in the weather's frame.
    fn there<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> T {
        let (to, from) = mpsc::channel();
        JOBS.lock().unwrap_or_else(|e| e.into_inner()).push(Box::new(move || {
            let _ = to.send(f());
        }));
        from.recv().expect("the job runs once")
    }

    fn native(rva: usize, args: &[u64]) -> u32 {
        let mut args = args.to_vec();
        there(move || {
            let mut result = 0u64;
            let mut call = Call { args: args.as_mut_ptr(), results: &mut result, argc: args.len() as u32, retc: 1 };
            title::<extern "system" fn(*mut Call)>(rva)(&mut call);
            result as u32
        })
    }

    fn has(weather: i32) -> bool {
        there(move || cycle_has(weather))
    }

    fn region() -> (u32, u32) {
        (read(REGION), read(REGION + 4))
    }

    fn slot(v: f32) -> u64 {
        u64::from(v.to_bits())
    }

    fn sleep(s: f32) {
        std::thread::sleep(Duration::from_secs_f32(s));
    }

    fn say(what: &str) {
        let s = state();
        tracing::info!(
            "title update weather trial: ours={} {what}: forced={} pending={} forces={} returns={}",
            u8::from(ON.load(Relaxed)),
            s.forced,
            s.pending,
            u8::from(s.forces),
            u8::from(s.returns)
        );
    }

    /// The region's own weather again, whatever is under way; then ours on or off.
    fn begin(ours: bool) {
        there(|| title::<extern "system" fn()>(NATURAL_FN)());
        sleep(1.0);
        ON.store(ours, Relaxed);
    }

    /// A clear during the fade: forced for good, or given back.
    fn cleared_in_fade(ours: bool) {
        begin(ours);
        native(SET_NATIVE, &[u64::from(WEATHERS[0]), 1, 1, 1, slot(5.0), 0, 1]);
        sleep(2.0);
        native(CLEAR_NATIVE, &[]);
        say("cleared 2 s into a fade of 5 s");
        sleep(5.0);
        say("5 s later");
        sleep(10.0);
        say("15 s later");
    }

    /// A return whose weather the region no longer has at its end.
    fn region_changed(ours: bool) {
        begin(ours);
        let was = region();
        native(OVERTIME_NATIVE, &[u64::from(WEATHERS[0]), slot(1.0), slot(8.0)]);
        sleep(3.0);
        let to = state().pending;
        let without = to >= 0
            && REGIONS.iter().any(|r| {
                native(REGION_NATIVE, &[u64::from(r.0), u64::from(r.1)]);
                region() != was && !has(to)
            });
        say(&format!("on its way back; the region {was:?} -> {:?}, {} that weather", region(), if without { "without" } else { "with" }));
        sleep(8.0);
        say("8 s later");
        sleep(47.0);
        say("55 s later");
        there(move || title::<extern "system" fn(u32, u32)>(REGION_FN)(was.0, was.1));
    }

    /// Five clears of a weather that the cycle does not have: the weathers they fade to.
    fn cleared_again(ours: bool) {
        begin(ours);
        let index = |w: u32| there(move || title::<extern "system" fn(u32) -> i32>(INDEX_FN)(w));
        let Some(weather) = WEATHERS.into_iter().find(|&w| index(w) >= 0 && !has(index(w))) else {
            say("the cycle has every weather tried");
            return;
        };
        native(SET_NATIVE, &[u64::from(weather), 1, 1, 0, 0, 0, 1]);
        let mut to = Vec::new();
        for _ in 0..5 {
            native(CLEAR_NATIVE, &[]);
            sleep(1.0);
            to.push(state().pending);
        }
        say(&format!("cleared five times, fading to {to:?}"));
    }

    /// A weather that its script left: as if that script had ended now.
    fn left(ours: bool) {
        begin(ours);
        native(SET_NATIVE, &[u64::from(WEATHERS[0]), 1, 1, 0, 0, 0, 1]);
        LEFT_AT.store(now(), Relaxed);
        sleep(2.0);
        say(&format!("its script ended 2 s ago, a mission's environment in use: {}", there(environment)));
        sleep(6.0);
        say("8 s ago");
        sleep(13.0);
        say("21 s ago");
        LEFT_AT.store(0, Relaxed);
    }

    pub fn start() {
        let Some(after) = std::env::var("LARP_WEATHER_TRIAL").ok().and_then(|v| v.trim().parse::<f32>().ok()) else { return };
        RUNS.store(true, Relaxed);
        std::thread::spawn(move || {
            // The world stands when the clock's minute has gone on by one three times (a load sets it once).
            let minute = || read::<u32>(crate::gametime::WORLD_HOUR + 4);
            let (mut last, mut steps) = (minute(), 0);
            while steps < 3 {
                sleep(0.25);
                let now = minute();
                if now != last {
                    steps = if now == (last + 1) % 60 { steps + 1 } else { 0 };
                    last = now;
                }
            }
            tracing::info!("title update weather trial: the clock moves; region {:?}", region());
            sleep(after);
            there(|| ());
            say("the title's thread answers");
            RETURN_MS.store(8_000, Relaxed);
            LEFT_MS.store(4_000, Relaxed);
            for trial in [cleared_in_fade, cleared_again, left, region_changed] {
                trial(false);
                trial(true);
            }
            begin(true);
            RETURN_MS.store(RETURN, Relaxed);
            LEFT_MS.store(LEFT, Relaxed);
            tracing::info!("title update weather trial: done");
        });
    }
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_calls_name_the_functions_the_hooks_call() {
        for (at, call, to) in [
            (CLEAR, CLEAR_CALL, CLEAR_FN),
            (SET, SET_CALL, SET_FN),
            (OVERTIME, OVERTIME_CALL, OVERTIME_FN),
            (FREEZE, FREEZE_CALL, FREEZE_FN),
            (STEP, STEP_CALL, STEP_FN),
            (FRAME, FRAME_CALL, FRAME_FN),
            (END, END_CALL, END_FN),
        ] {
            assert_eq!(call[0], 0xE8);
            let rel = i32::from_le_bytes([call[1], call[2], call[3], call[4]]);
            assert_eq!((at + 5).wrapping_add_signed(rel as isize), to, "{at:x}");
        }
    }

    /// The title's weather by its own code: `FUN_143e950f0`, `FUN_143e951a0`, `FUN_143eb8510`, `FUN_142370c10`,
    /// `FUN_142371b40`, in seconds, with the region's cycle a list of weathers. `ours` adds the hooks.
    struct Sky {
        ours: bool,
        s: State,
        left: f32,
        back: f32,
        cycle: Vec<i32>,
        next: usize,
    }

    const NONE: State = State { forced: -1, pending: -1, forces: true, returns: false };

    impl Sky {
        fn new(ours: bool, cycle: &[i32]) -> Self {
            Sky { ours, s: NONE, left: 0.0, back: 0.0, cycle: cycle.to_vec(), next: 0 }
        }

        fn fade(&mut self, to: i32, seconds: f32, forces: bool) {
            (self.s.pending, self.s.forces, self.left) = (to, forces, seconds);
        }

        fn any(&mut self) -> i32 {
            self.next += 1;
            self.cycle[self.next % self.cycle.len()]
        }

        fn join(&mut self, weather: i32, any: bool) {
            self.s.returns = false;
            if self.cycle.contains(&weather) {
                self.s = NONE;
            } else if any {
                let to = self.any();
                self.fade(to, 45.0, false);
            }
        }

        fn set(&mut self, weather: i32, seconds: f32) {
            self.s.returns = false;
            if seconds > 0.0 { self.fade(weather, seconds, true) } else { self.s = State { forced: weather, ..NONE } }
        }

        fn overtime(&mut self, weather: i32, seconds: f32, back: f32) {
            self.fade(weather, seconds, true);
            (self.s.returns, self.back) = (true, back);
        }

        fn clear(&mut self) {
            let cycle = self.cycle.clone();
            let needs = if self.ours { clear_needs(self.s, |w| cycle.contains(&w)) } else { Clear::Titles };
            match needs {
                Clear::Titles if self.s.forced >= 0 => self.join(self.s.forced, true),
                Clear::Titles | Clear::Under => {}
                Clear::Return => (self.s.returns, self.back) = (true, RETURN as f32 / 1000.0),
            }
        }

        fn run(&mut self, seconds: f32) {
            for _ in 0..(seconds * 30.0) as u32 {
                let before = self.s;
                self.left -= 1.0 / 30.0;
                if self.s.pending >= 0 && self.left <= 0.0 {
                    let to = self.s.pending;
                    if self.s.forces { self.s.forced = to } else { self.join(to, false) }
                    self.s.pending = -1;
                    if before.returns {
                        let to = self.any();
                        self.fade(to, self.back, false);
                        self.s.returns = false;
                    }
                }
                if self.ours && let Some(to) = return_lost(before, self.s) {
                    self.s.forced = to;
                    self.join(to, true);
                }
            }
        }
    }

    /// `voiceinfield`: a fade of 7 s begun on the way in, a clear on the way out 3 s later.
    #[test]
    fn a_weather_cleared_in_its_fade_does_not_stay() {
        let forced_after = |ours| {
            let mut sky = Sky::new(ours, &[1, 2, 3]);
            sky.set(9, 7.0);
            sky.run(3.0);
            sky.clear();
            sky.run(600.0);
            sky.s.forced
        };
        assert_eq!([forced_after(false), forced_after(true)], [9, -1]);
    }

    /// A mission's usual end (2 s, a return of 100 s) and the story's change of region within it.
    #[test]
    fn a_return_ends_in_the_new_region_too() {
        let forced_after = |ours, moved: bool| {
            let mut sky = Sky::new(ours, &[1, 2, 3]);
            sky.overtime(9, 2.0, 100.0);
            sky.run(30.0);
            if moved {
                sky.cycle = vec![5, 6];
            }
            sky.run(600.0);
            sky.s.forced
        };
        assert_eq!([forced_after(false, false), forced_after(true, false)], [-1, -1]);
        assert!(forced_after(false, true) >= 0);
        assert_eq!(forced_after(true, true), -1);
    }

    /// A clear on every frame of a weather the cycle does not have.
    #[test]
    fn clears_again_and_again_arrive() {
        let play = |ours| {
            let mut sky = Sky::new(ours, &[1, 2, 3]);
            sky.set(9, 0.0);
            let mut changes = 0;
            for _ in 0..1800 {
                let was = sky.s.pending;
                sky.clear();
                changes += u32::from(sky.s.pending != was);
                sky.run(1.0 / 30.0);
            }
            (changes, sky.s.forced)
        };
        let ((titles, stuck), (ours, free)) = (play(false), play(true));
        assert!(titles > 1000 && stuck == 9, "{titles} {stuck}");
        assert!(ours <= 2 && free == -1, "{ours} {free}");
    }

    /// Where the title's own clear works, it is the title's.
    #[test]
    fn the_titles_own_clear_stays_where_it_works() {
        let s = |forced, pending, forces, returns| State { forced, pending, forces, returns };
        assert_eq!(clear_needs(s(4, -1, true, false), |_| true), Clear::Titles);
        assert_eq!(clear_needs(s(4, -1, true, false), |_| false), Clear::Titles);
        assert_eq!(clear_needs(s(-1, -1, true, false), |_| true), Clear::Titles);
        // `OVERTIME` before a clear, as most missions end: its return stands.
        assert_eq!(clear_needs(s(-1, 4, true, true), |_| true), Clear::Titles);
        assert_eq!(clear_needs(s(5, 4, true, true), |_| true), Clear::Titles);
        assert_eq!(clear_needs(s(-1, 4, true, false), |_| true), Clear::Return);
        assert_eq!(clear_needs(s(5, 4, false, false), |_| true), Clear::Titles);
        assert_eq!(clear_needs(s(5, 4, false, false), |_| false), Clear::Under);
    }

    /// A weather is given back only while it is the ended script's and nothing under way ends it.
    #[test]
    fn a_left_weather_is_told_from_anothers() {
        let s = |forced, pending, forces, returns| State { forced, pending, forces, returns };
        assert!(still_owned(s(4, -1, true, false), 4));
        assert!(still_owned(s(-1, 4, true, false), 4));
        for other in [s(5, -1, true, false), s(-1, -1, true, false), s(4, 2, false, false), s(-1, 4, true, true), s(-1, 5, true, false)] {
            assert!(!still_owned(other, 4), "{other:?}");
        }
        assert!(!still_owned(s(-1, -1, true, false), -1));
    }
}
