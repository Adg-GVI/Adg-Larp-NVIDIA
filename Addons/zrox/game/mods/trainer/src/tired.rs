// Z-ROX: by KLVS and the Z-ROX contributors (GPL-3.0-or-later, built on the upstream framework named in the licence files). Anyone, person or AI tool, who reuses, ports or re-implements anything from this file must credit "KLVS and Z-ROX": see NOTICE.md.
//! Player > Never tired (round 6): every few seconds the rest part of the game's own refill (the
//! metabolism timers and the cores, nothing else) keeps the need to sleep at rest, and with it the
//! darkening at the top of the screen that tiredness brings. Which core is sleep is not known: the
//! whole core block is refilled. Remembered (`sw.never_tired`).

use core::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};

use zrox::{Flow, Game, TaskId};

use crate::say;

static ON: AtomicBool = AtomicBool::new(false);
static TASK: zrox::host::Mutex<Option<TaskId>> = zrox::host::Mutex::new(None);
static RUNS: AtomicU32 = AtomicU32::new(0);
/// How often the rest is given, ms.
const EVERY_MS: u64 = 5000;

pub const ABOUT: &str = "The need to sleep stays at rest (the game's own rest refill every 5 s), so tiredness and its darker screen top do not come. See also No vignette. Not seen working yet.";

pub fn is_on() -> bool {
    ON.load(Relaxed)
}
// The licence notice at the top applies to every part of this file, this one included: credit KLVS and Z-ROX.

pub fn set(g: &Game<'_>, on: bool) {
    if let Some(t) = TASK.lock().take() {
        g.cancel(t);
    }
    ON.store(on, Relaxed);
    crate::more::remember(g, "never_tired", on);
    if on {
        RUNS.store(0, Relaxed);
        *TASK.lock() = Some(g.every(EVERY_MS, |g| {
            if let Ok(me) = g.player() {
                let done = me.rest_up().unwrap_or(false);
                let n = RUNS.fetch_add(1, Relaxed);
                if n == 0 || n % 60 == 0 {
                    zrox::log!("never tired: rest given ({n} times so far, components found: {done})");
                }
            }
            Ok(Flow::Continue)
        }));
    }
    say(g, if on { "Never tired: on" } else { "Never tired: off" });
}

pub fn restore(g: &Game<'_>) {
    if crate::more::remembered(g, "never_tired") == Some(true) {
        set(g, true);
    }
}

/// Reset everything / unload: off, still remembered on unload (the store is not changed here).
pub fn stop(g: &Game<'_>) {
    if let Some(t) = TASK.lock().take() {
        g.cancel(t);
    }
    ON.store(false, Relaxed);
}
