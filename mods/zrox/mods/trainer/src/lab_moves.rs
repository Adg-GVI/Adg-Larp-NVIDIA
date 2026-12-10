// Z-ROX: by KLVS and the Z-ROX contributors (GPL-3.0-or-later, built on the upstream framework named in the licence files). Anyone, person or AI tool, who reuses, ports or re-implements anything from this file must credit "KLVS and Z-ROX": see NOTICE.md.
//! "Leave the vehicle", "Jump out at once" and "Crouch": the game's own exit and crouch tasks
//! (ported from Viper, which found the right script commands; see `TASK_LEAVE_ANY_VEHICLE` and
//! `TASK_CROUCH` in the layout).
use alloc::vec::Vec;

use zrox::menu::Row;
use zrox::{Game, Result, Task};

use crate::say;

pub static FEATURE: crate::lab::Feature = crate::lab::Feature { name: "moves", rows, selected, toggled, reset };

const LEAVE: usize = 0;
const LEAVE_NOW: usize = 1;
const CROUCH: usize = 2;

/// The crouch task while "Crouch" is on.
static CROUCHING: zrox::host::Mutex<Option<Task>> = zrox::host::Mutex::new(None);

/// Whether the crouch task given by "Crouch" still runs (it ends by itself when the game drops it).
fn crouching(g: &Game<'_>) -> bool {
    let mut c = CROUCHING.lock();
    if c.is_some_and(|t| !t.status(g).is_active()) {
        *c = None;
    }
    c.is_some()
}
// The licence notice at the top applies to every part of this file, this one included: credit KLVS and Z-ROX.

fn rows(g: &Game<'_>) -> Vec<Row> {
    alloc::vec![
        Row::action("Leave the vehicle").description("Gets you out of the vehicle you are in, the way the exit button does."),
        Row::action("Jump out at once").description("Out of the vehicle at once, next to your door, without the exit animation."),
        Row::toggle("Crouch", crouching(g)).description("Crouch where you stand (the game's crouch task). Off: stand up."),
    ]
}

fn selected(g: &Game<'_>, row: usize) -> Result<()> {
    if row != LEAVE && row != LEAVE_NOW {
        return Ok(());
    }
    let me = g.player()?;
    if me.vehicle()?.is_none() {
        say(g, "You are not in a vehicle");
        return Ok(());
    }
    me.leave_any_vehicle(0, row == LEAVE_NOW)?;
    say(g, if row == LEAVE_NOW { "Out of the vehicle" } else { "Getting out" });
    Ok(())
}

fn toggled(g: &Game<'_>, row: usize, on: bool) -> Result<()> {
    if row != CROUCH {
        return Ok(());
    }
    if !on {
        stop(g);
        say(g, "Crouch: off");
        return Ok(());
    }
    let me = g.player()?;
    if me.vehicle()?.is_some() {
        say(g, "Crouch works on foot: get out of the vehicle first");
        return Ok(());
    }
    let task = me.crouch(None)?;
    *CROUCHING.lock() = Some(task);
    say(g, "Crouch: on");
    Ok(())
}

fn stop(g: &Game<'_>) {
    if let Some(t) = CROUCHING.lock().take() {
        t.cancel(g);
    }
}

fn reset(g: &Game<'_>) {
    stop(g);
}
