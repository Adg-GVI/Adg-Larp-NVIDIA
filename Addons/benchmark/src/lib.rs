//! The built-in benchmark (docs/topics/benchmark.md): the same flight through chosen spots of the game in
//! every run. It is part of every larp.exe and needs no mod: an add-on ([`Benchmark`],
//! docs/topics/addons.md) whose one hook ([`install`]) is placed before the game starts, and it does
//! nothing until a benchmark is asked for (`VICTORY_BENCH`, set at launch or by its page in the F10
//! menu, `page.rs`).
//!
//! What is here:
//! - `bench.rs`: the plan, the flight and the world held for it; `spots.rs` and `routes.rs`: where it
//!   flies (the mod menu's Teleport > Benchmark spots page takes `spots.rs` in too); `stand.rs`: the
//!   camera kept out of vehicles; `population.rs`: the world without people and traffic (`who.rs`: a log of who is left);
//! - `camera.rs`, `game.rs`, `command.rs`, `addresses.rs`, `math.rs`: the game as it is called. Ported
//!   from Z-ROX's findings (GPL-3.0-or-later): whoever reuses them credits "KLVS and Z-ROX".
//!
//! **Where it runs:** in front of a small job of the game's (its pad cheats' handler), which its worker
//! threads run about 30 times a second in all. One thread at a time does the benchmark's step: the one
//! that did the last, or whichever comes when that one has stayed away [`HOME_AWAY_MS`]. With the mod
//! menu linked in, its own hook sits on the same job: ours goes in front and passes on to it
//! (`larp_loader::chain`).
//!
//! **What it says** goes to the host line by line (`say!`): the marks the host times by
//! (`larp-gpu` `benchrun.rs`) and the log.

mod addon;
mod addresses;
mod bench;
mod camera;
mod command;
mod game;
mod math;
mod page;
mod population;
mod routes;
mod spots;
mod stand;
mod who;

pub use addon::Benchmark;

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use larp_loader::chain;

/// The game's thread that did the last step may stay away this long before another takes over.
const HOME_AWAY_MS: u64 = 33;

/// Where the lines go.
static SAY: OnceLock<fn(&str)> = OnceLock::new();

pub(crate) fn say_line(line: &str) {
    if let Some(say) = SAY.get() {
        say(line);
    }
}

/// A line for the host and the log.
macro_rules! say {
    ($($t:tt)*) => { $crate::say_line(&format!($($t)*)) };
}
pub(crate) use say;

/// A variable's text, if it is set and not blank.
pub(crate) fn env(name: &str) -> Option<String> {
    std::env::var(name).ok().map(|v| v.trim().to_owned()).filter(|v| !v.is_empty())
}

/// Whether a switch is on (set, and not `0`).
pub(crate) fn env_on(name: &str) -> bool {
    env(name).is_some_and(|v| v != "0")
}

/// The benchmark and the thread it runs on.
struct Runner {
    game: game::Game,
    bench: bench::Runs,
    home: std::thread::ThreadId,
    seen: Instant,
}

static RUNNER: Mutex<Option<Runner>> = Mutex::new(None);
/// What the hook passes on to: the game's handler, or the mod menu's hook before it.
static NEXT: AtomicUsize = AtomicUsize::new(0);
/// A step that panicked ends the benchmark for this session.
static BROKEN: AtomicBool = AtomicBool::new(false);

unsafe extern "system" fn hook() {
    if !BROKEN.load(Ordering::Relaxed) && catch_unwind(step).is_err() {
        BROKEN.store(true, Ordering::Relaxed);
        say!("bench: aborted by a fault of its own (the log says where)");
    }
    // SAFETY: set before the hook was placed: the handler, or the hook that was there.
    unsafe {
        let next: extern "system" fn() = std::mem::transmute(NEXT.load(Ordering::Acquire));
        next();
    }
}

fn step() {
    // (Another thread is in it, or a call of ours has come back here: not now.)
    let Ok(mut slot) = RUNNER.try_lock() else { return };
    let me = std::thread::current().id();
    let r = slot.get_or_insert_with(|| Runner { game: game::Game::new(), bench: bench::Runs::default(), home: me, seen: Instant::now() });
    if r.home != me {
        if r.seen.elapsed() < Duration::from_millis(HOME_AWAY_MS) {
            return;
        }
        r.home = me;
    }
    r.seen = Instant::now();
    let Runner { game, bench, .. } = r;
    let _ = catch_unwind(AssertUnwindSafe(|| {
        game.step();
        bench.step(game);
    }))
    .map_err(|_| {
        BROKEN.store(true, Ordering::Relaxed);
        say!("bench: note a fault of its own ends the benchmark for this session (the log says where)");
        if catch_unwind(AssertUnwindSafe(|| bench.abort(game))).is_err() {
            say!("bench: aborted by a fault of its own");
        }
    });
}

/// Puts the benchmark in the game mapped at `base`, before any of its code runs; its lines go to
/// `say`. An error says why there is none in this run.
///
/// # Safety
/// `base` is the game's mapped image, and no thread runs its code yet.
unsafe fn install(base: usize, say: fn(&str)) -> Result<(), String> {
    // SAFETY: a mapped image, by contract.
    if !unsafe { addresses::known_build(base) } {
        return Err("not a build of the game it knows".into());
    }
    game::set_base(base);
    let _ = SAY.set(say);
    // SAFETY: the known build's function. Where the mod menu's jump stands at its start, that jump's
    // target is passed on to and the jump aimed at us; else its first whole instructions are moved.
    unsafe {
        chain::attach_linked(
            base + addresses::STEP as usize,
            &addresses::STEP_ENTRY,
            &[],
            hook as *const () as usize,
            &NEXT,
            addon::INFO.id,
        )
    }
    .map_err(|e| e.to_string())
}
