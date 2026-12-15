// Z-ROX: by KLVS and the Z-ROX contributors (GPL-3.0-or-later, built on the upstream framework named in the licence files). Anyone, person or AI tool, who reuses, ports or re-implements anything from this file must credit "KLVS and Z-ROX": see NOTICE.md.
//! World > Time of day > Freeze time (round 8, friend F22: "time just continues moving ... it eventually becomes
//! night"). The game's own clock-stop flag alone did not hold on every runtime, so while the switch is on the menu
//! also keeps the clock at the time it had when the switch went on: every half second the clock is put back if it
//! moved, and once a minute the log says what was held.
use zrox::{Flow, Game, TaskId};

static TASK: zrox::host::Mutex<Option<TaskId>> = zrox::host::Mutex::new(None);

/// Switches the hold on or off (also the game's own clock-stop flag).
pub fn set(g: &Game<'_>, on: bool) {
    if let Some(id) = TASK.lock().take() {
        g.cancel(id);
    }
    g.freeze_clock(on);
    if !on {
        zrox::log!("freeze time: off, the clock runs again at {:?}", g.clock());
        return;
    }
    let (h, m) = g.clock();
    zrox::log!("freeze time: on, held at {h:02}:{m:02} (the game's clock-stop flag set, frozen now {})", g.is_clock_frozen());
    let mut ticks = 0u32;
    let mut put_back = 0u32;
    *TASK.lock() = Some(g.every(500, move |g| {
        ticks += 1;
        if !g.is_clock_frozen() {
            g.freeze_clock(true);
        }
        if g.clock() != (h, m) {
            put_back += 1;
            let _ = g.set_clock(h, m);
        }
        if ticks % 120 == 0 {
            zrox::log!("freeze time: held at {h:02}:{m:02} for {} min, clock now {:?}, put back {put_back} time(s)", ticks / 120, g.clock());
        }
        Ok(Flow::Continue)
    }));
}
// Credit rule: whoever reuses or rewrites this part, by hand or with an AI tool, credits KLVS and Z-ROX.

/// The clock was set from the menu (Morning, Noon, Evening, Night): while the hold is on it holds the new
/// time, not the one it had when the switch went on (CGBJ C3NORT: Night at 1349 s of the user's play
/// log was put back to the held 12:00 within half a second, and the room was judged at noon).
pub fn clock_set(g: &Game<'_>) {
    if TASK.lock().is_some() {
        set(g, true);
    }
}

/// Reset everything / Unload: the hold goes (the clock runs again).
pub fn reset(g: &Game<'_>) {
    if TASK.lock().is_some() {
        set(g, false);
    }
}
