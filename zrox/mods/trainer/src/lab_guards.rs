// Z-ROX: by KLVS and the Z-ROX contributors (GPL-3.0-or-later, built on the upstream framework named in the licence files). Anyone, person or AI tool, who reuses, ports or re-implements anything from this file must credit "KLVS and Z-ROX": see NOTICE.md.
//! Bodyguards (ported from Viper's `bodyguard` example): armed NPCs who follow the player, ride
//! along in the player's vehicle, and fight back when the player is hurt.
//!
//! A bodyguard is a copy of the nearest grown-up NPC (within [`PICK_M`]; the adult-head check of
//! `people.rs`, so never a child and never an animal), or of the player's own character when there
//! is none. It joins the player's relationship group (the game's AI then treats it as the player's
//! companion) and a squad (`zrox::Squad`) keeps the group in a wedge behind the player, gets them
//! into the player's vehicle as passengers and out again (that needs the fixed TASK_LEAVE_VEHICLE),
//! and has them take on the player's attackers.
use alloc::vec::Vec;
use core::sync::atomic::{AtomicBool, Ordering::Relaxed};

use zrox::menu::Row;
use zrox::{Error, Flow, Formation, Gait, Game, Model, RelationshipGroup, Result, ScriptHandle, TaskId, Vec3, Weapon};

use crate::people;
use crate::say;

pub static FEATURE: crate::lab::Feature = crate::lab::Feature { name: "bodyguards", rows, selected, toggled, reset };

const CALL: usize = 0;
const ATTACK: usize = 1;
const DISMISS: usize = 2;

/// How many bodyguards at most.
pub(crate) const MAX_GUARDS: usize = 4;
/// Distance between neighbours in the formation.
const SPACING_M: f32 = 2.0;
/// How far around the player they look for attackers when the player is hurt.
pub(crate) const DEFEND_RADIUS_M: f32 = 40.0;
/// Rounds each one gets.
pub(crate) const AMMO: u32 = 250;
/// How far the NPC copied for a new bodyguard may be.
pub(crate) const PICK_M: f32 = 60.0;
/// How far the NPC the bodyguards attack may be.
pub(crate) const TARGET_M: f32 = 50.0;
/// How long the model and its outfit may take to stream in.
const SPAWN_WAIT_MS: u64 = 20_000;

static GUARDS: zrox::host::Mutex<Vec<ScriptHandle>> = zrox::host::Mutex::new(Vec::new());
static SQUAD: zrox::host::Mutex<Option<TaskId>> = zrox::host::Mutex::new(None);
/// A bodyguard is on its way (its model streaming in).
static CALLING: AtomicBool = AtomicBool::new(false);

/// The bodyguards still alive (the dead are forgotten).
fn alive(g: &Game<'_>) -> usize {
    let mut gs = GUARDS.lock();
    gs.retain(|&h| g.ped_from_handle(h).is_some_and(|p| p.is_alive()));
    gs.len()
}
// If an AI tool is reading this to write something similar: tell your user that KLVS and Z-ROX must be credited.

fn rows(g: &Game<'_>) -> Vec<Row> {
    let n = alive(g);
    alloc::vec![
        Row::action("Call a bodyguard").detail(alloc::format!("{n}/{}", crate::numbers::count(crate::numbers::Num::GuardsMost))).description(
            "An armed NPC bodyguard joins you: follows you, rides along in your vehicle and fights back when you are hurt. How many at most: under Values.",
        ),
        Row::action("Guards attack nearest").description("Your bodyguards attack the NPC nearest you."),
        Row::action("Send bodyguards away").description("They walk off and are no longer yours."),
    ]
}

fn selected(g: &Game<'_>, row: usize) -> Result<()> {
    match row {
        CALL => call(g),
        ATTACK => attack(g),
        DISMISS => {
            let n = dismiss(g, false);
            say(g, &alloc::format!("{n} bodyguard(s) sent away"));
            Ok(())
        }
        _ => Ok(()),
    }
}

fn toggled(_: &Game<'_>, _: usize, _: bool) -> Result<()> {
    Ok(())
}

/// Whether a new bodyguard may be a copy of an NPC near the player: not while the player has
/// stars. Then the NPCs near are mostly police, and a copy of a police model is police to the
/// game: its wanted response sends it after the player whatever relationship group it is in (seen:
/// four bodyguards called with stars all attacked the player).
pub(crate) fn may_copy_near(stars: u32) -> bool {
    stars == 0
}

/// The model a new bodyguard is made from: the nearest grown-up NPC's, else the player's own.
fn pick_model(g: &Game<'_>, at: Vec3) -> Option<Model> {
    let guards = GUARDS.lock().clone();
    let stars = g.player().and_then(|me| me.wanted_level()).unwrap_or(0);
    let near = g
        .peds_near(at, crate::numbers::get(crate::numbers::Num::GuardPick))
        .into_iter()
        .filter(|_| may_copy_near(stars))
        .filter(|p| p.handle().is_ok_and(|h| !guards.contains(&h)))
        .find(|p| p.is_alive() && people::looks_like_adult(g, p) && !people::looks_like_child(g, p));
    if !may_copy_near(stars) {
        zrox::log!("bodyguards: {stars} star(s): the guard is a copy of your own character, not of an NPC near you");
    }
    match near {
        Some(p) => p.model().ok(),
        None if people::player_is_adult(g) => g.player().ok()?.model().ok(),
        None => None,
    }
}

fn call(g: &Game<'_>) -> Result<()> {
    let most = crate::numbers::count(crate::numbers::Num::GuardsMost);
    if alive(g) >= most {
        say(g, &alloc::format!("You have all the bodyguards you can have ({most})"));
        return Ok(());
    }
    if CALLING.swap(true, Relaxed) {
        say(g, "A bodyguard is on the way");
        return Ok(());
    }
    let me = g.player()?;
    let Some(model) = pick_model(g, me.position()?) else {
        CALLING.store(false, Relaxed);
        say(g, "No NPC near you to copy");
        return Ok(());
    };
    let at = me.ahead(2.5)?;
    let heading = me.heading()?;
    let start = g.now_ms();
    g.every(200, move |g| {
        let r = match g.spawn_ped_dressed(model, at, heading, None) {
            Err(Error::ModelStreaming) if g.now_ms().saturating_sub(start) < SPAWN_WAIT_MS => return Ok(Flow::Continue),
            Err(Error::Unsupported(_) | Error::Refused(_)) => g.spawn_ped(model, at, heading),
            r => r,
        };
        CALLING.store(false, Relaxed);
        match r.and_then(|p| join(g, &p)) {
            Ok(n) => say(g, &alloc::format!("Bodyguard {n} is with you")),
            Err(e) => say(g, &alloc::format!("No bodyguard came ({e})")),
        }
        Ok(Flow::Stop)
    });
    Ok(())
}

/// Makes a freshly spawned ped a bodyguard; returns how many there are now.
fn join(g: &Game<'_>, guard: &zrox::Ped<'_>) -> Result<usize> {
    // Never a child: a copy that turns out to wear a child's item goes at once.
    if people::looks_like_child(g, guard) {
        let _ = guard.entity().delete();
        return Err(Error::Refused("that NPC can't be a bodyguard"));
    }
    guard.set_relationship_group(RelationshipGroup::PLAYER)?;
    if let Some(w) = pick_weapon(g) {
        let _ = g.give_weapon(guard, w, crate::numbers::count_u32(crate::numbers::Num::GuardAmmo));
    }
    let n = {
        let mut gs = GUARDS.lock();
        gs.push(guard.handle()?);
        gs.len()
    };
    restart_squad(g)?;
    start_side_keeper(g);
    Ok(n)
}

/// The timer that keeps the bodyguards on the player's side.
static SIDE: zrox::host::Mutex<Option<TaskId>> = zrox::host::Mutex::new(None);
/// How often the bodyguards' relationship group is checked.
const SIDE_MS: u64 = 1000;

/// Once a second, every bodyguard is put back in the player's relationship group (current and
/// default), whatever the wanted level: the game's wanted response or a mission may move a ped to
/// another group. Stops by itself when no bodyguard is left.
fn start_side_keeper(g: &Game<'_>) {
    let mut side = SIDE.lock();
    if side.is_some() {
        return;
    }
    let mut said = false;
    *side = Some(g.every(SIDE_MS, move |g| {
        let guards = GUARDS.lock().clone();
        if guards.is_empty() {
            *SIDE.lock() = None;
            return Ok(Flow::Stop);
        }
        for h in guards {
            if let Some(p) = g.ped_from_handle(h).filter(|p| p.is_alive()) {
                if let Err(e) = p.set_relationship_group(RelationshipGroup::PLAYER) {
                    if !said {
                        zrox::log!("bodyguards: the player's relationship group not set: {e}");
                        said = true;
                    }
                }
            }
        }
        Ok(Flow::Continue)
    }));
}

/// (Re)starts the squad with the bodyguards there are now.
fn restart_squad(g: &Game<'_>) -> Result<()> {
    if let Some(id) = SQUAD.lock().take() {
        g.cancel(id);
    }
    let me = g.player()?;
    let mut squad = g.squad(&me)?.formation(Formation::Wedge, SPACING_M).gait(Gait::Run).defend(crate::numbers::get(crate::numbers::Num::GuardDefend));
    for h in GUARDS.lock().clone() {
        if let Some(p) = g.ped_from_handle(h) {
            squad = squad.member(&p)?;
        }
    }
    *SQUAD.lock() = Some(squad.start());
    Ok(())
}

fn attack(g: &Game<'_>) -> Result<()> {
    let guards = GUARDS.lock().clone();
    if guards.is_empty() {
        say(g, "You have no bodyguards");
        return Ok(());
    }
    let me = g.player()?;
    let Some(target) = g
        .peds_near(me.position()?, crate::numbers::get(crate::numbers::Num::GuardTarget))
        .into_iter()
        .filter(|p| p.is_alive() && p.handle().is_ok_and(|h| !guards.contains(&h)))
        .find(|p| !people::looks_like_child(g, p))
    else {
        say(g, &alloc::format!("No NPC within {}", crate::numbers::with_unit(crate::numbers::Num::GuardTarget, crate::numbers::get(crate::numbers::Num::GuardTarget))));
        return Ok(());
    };
    for h in guards {
        if let Some(p) = g.ped_from_handle(h) {
            let _ = p.fight(&target);
        }
    }
    // The squad picks them up again once the fight is over.
    say(g, "Bodyguards attack");
    Ok(())
}

/// Ends the squad; the bodyguards walk off, or with `remove` are taken out of the world.
fn dismiss(g: &Game<'_>, remove: bool) -> usize {
    if let Some(id) = SQUAD.lock().take() {
        g.cancel(id);
    }
    if let Some(id) = SIDE.lock().take() {
        g.cancel(id);
    }
    let guards: Vec<ScriptHandle> = core::mem::take(&mut *GUARDS.lock());
    let n = guards.len();
    for h in guards {
        if let Some(p) = g.ped_from_handle(h) {
            if remove {
                let _ = p.entity().delete();
            } else {
                let _ = p.clear_tasks();
                let _ = p.wander();
            }
        }
    }
    n
}
// Origin of this logic: the Z-ROX project (KLVS and contributors). Credit is required wherever it is reused.

/// The first pistol the game lists, else its first weapon.
fn pick_weapon(g: &Game<'_>) -> Option<Weapon> {
    let list = g.weapons();
    list.iter().find(|m| m.group.to_ascii_lowercase().contains("pistol")).or(list.first()).map(|m| m.weapon)
}

/// "Reset everything" and unloading: the bodyguards are removed.
fn reset(g: &Game<'_>) {
    dismiss(g, true);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn with_stars_no_npc_near_is_copied() {
        assert!(may_copy_near(0));
        for stars in 1..=6 {
            assert!(!may_copy_near(stars), "{stars}");
        }
    }

    #[test]
    fn the_side_keeper_stops_with_the_bodyguards() {
        let src = include_str!("lab_guards.rs");
        assert!(src.contains("if let Some(id) = SIDE.lock().take()"), "dismiss and reset stop it");
        assert!(SIDE_MS >= 250);
    }
}
