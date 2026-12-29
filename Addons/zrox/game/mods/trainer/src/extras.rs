// Z-ROX: by KLVS and the Z-ROX contributors (GPL-3.0-or-later, built on the upstream framework named in the licence files). Anyone, person or AI tool, who reuses, ports or re-implements anything from this file must credit "KLVS and Z-ROX": see NOTICE.md.
//! What was the Extras page: money, police, killable people, weapons anywhere, first person,
//! vignette, HUD, speedometer, props and people. The rows are now on the pages of `pages.rs`
//! (Money & police, People around you, Camera & screen, Weapons, Vehicles, World > Props); this
//! module keeps the switches ([`Switch`]) and the actions they and those pages run.

use alloc::rc::Rc;
use alloc::vec::Vec;
use core::cell::RefCell;

use zrox::appearance::{Item, Outfit};
use zrox::menu::Row;
use zrox::{DamageType, Error, Flow, Game, Key, Mod, Model, Result, ScriptHandle, TaskId, TaskKind, Weapon};

use crate::more::{self, More};
use crate::people::{self, People};
use crate::{firstperson, fpgame, freecam, say};

/// "Protected NPCs can die" and "Kill NPCs near me" reach this far, in metres.
pub(crate) const REACH_M: f32 = 100.0;
pub(crate) const KILL_M: f32 = 50.0;
/// How far people and props are looked for, in metres.
pub(crate) const FIND_M: f32 = 25.0;

#[derive(Default)]
pub struct State {
    killable: Option<TaskId>,
    weapons: Option<TaskId>,
    hostile: Option<TaskId>,
    /// The people made hostile, and the weapon each was given (none if it was armed already).
    enemies: Vec<(ScriptHandle, Option<Weapon>)>,
    prop: Option<Model>,
    props: Vec<ScriptHandle>,
}
// Made for Z-ROX by KLVS and the Z-ROX contributors; reuse in other mods or tools requires naming both.

#[derive(Clone, Default)]
pub struct Extras {
    pub(crate) state: Rc<RefCell<State>>,
    pub first_person: firstperson::Handle,
    pub camera: freecam::Shared,
    pub more: More,
    pub people: People,
}

/// "Give $10,000".
pub const GIVE: u32 = 10_000;
/// "Fill the wallet" with "No wallet limit" on.
pub(crate) const FILL_NO_LIMIT: u32 = 1_000_000;

/// The switches of this module, wherever the menu shows them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Switch {
    Wallet,
    Police,
    Killable,
    Weapons,
    FirstPerson,
    FirstGame,
    Vignette,
    Hud,
    Speedo,
    Hostile,
    Undress,
}

impl Switch {
    pub const ALL: [Switch; 11] = [
        Switch::Wallet,
        Switch::Police,
        Switch::Killable,
        Switch::Weapons,
        Switch::FirstPerson,
        Switch::FirstGame,
        Switch::Vignette,
        Switch::Hud,
        Switch::Speedo,
        Switch::Hostile,
        Switch::Undress,
    ];

    /// The row's text, also the start of its on/off message.
    pub fn label(self) -> &'static str {
        match self {
            Switch::Wallet => "Keep wallet full",
            Switch::Police => "Ignored by police",
            Switch::Killable => "Protected NPCs can die",
            Switch::Weapons => "Weapons anywhere",
            Switch::FirstPerson => "First person",
            Switch::FirstGame => "First person (game's own)",
            Switch::Vignette => "No vignette",
            Switch::Hud => "Hide HUD",
            Switch::Speedo => "Speedometer",
            Switch::Hostile => "NPCs hostile and armed",
            Switch::Undress => "Remove NPCs clothes",
        }
    }

    /// Its name in the store (`sw.<name>`), for the switches remembered between sessions.
    /// "NPCs hostile and armed" is left out on purpose: nobody wants to start a session under
    /// fire.
    pub fn remembered(self) -> Option<&'static str> {
        match self {
            Switch::Wallet => Some("wallet"),
            Switch::Police => Some("police"),
            Switch::Killable => Some("killable"),
            Switch::Weapons => Some("weapons"),
            Switch::FirstPerson => Some("first_person"),
            Switch::Vignette => Some("vignette"),
            Switch::Hud => Some("hud"),
            Switch::Speedo => Some("speedo"),
            _ => None,
        }
    }

    pub(crate) fn description(self) -> alloc::string::String {
        use crate::numbers::{get, with_unit, Num};
        let near = |n: Num| with_unit(n, get(n));
        match self {
            Switch::Killable => return alloc::format!(
                "Protected NPCs within {} (story characters too) can be hurt and killed. May break missions.",
                near(Num::KillableRadius)
            ),
            Switch::Hostile => return alloc::format!("NPCs within {} get a gun and attack you, also your friends. May break missions.", near(Num::HostileRadius)),
            Switch::Undress => return alloc::format!(
                "NPCs within {} lose their clothes, shoes too. Off puts their clothes back on the NPCs still around.",
                near(Num::UndressRadius)
            ),
            _ => {}
        }
        alloc::string::String::from(match self {
            Switch::Wallet => "Tops cash on hand up to the game's $20,000 limit every two seconds.",
            Switch::Police => "Your crimes add no wanted level; stars you have now stay. Never wanted (above) also clears them.",
            Switch::Weapons => "Keeps you able to hold weapons where the game takes them away.",
            Switch::FirstPerson => "See through your character's eyes, on foot and in vehicles (the trainer's own camera). Pauses in cutscenes, off when you die. Turns the free camera and the game's first person off.",
            Switch::FirstGame => "The game's own hidden first-person view; the game leaves it where it does not allow it. Seen on foot only; unfinished, expect glitches. Turns the free camera and First person off.",
            Switch::Vignette => "Takes the dark edges off the picture. A game look (Picture > Looks) pauses it. Tiredness darkens the screen top too: see Player > Never tired.",
            Switch::Hud => "Takes the game's HUD and minimap off the screen, and again whenever the game brings them back.",
            Switch::Speedo => "Your speed in km/h and mph at the bottom of the screen while you sit in a vehicle. Not seen working yet.",
            // Killable, Hostile and Undress: above, with the radius in use.
            Switch::Killable | Switch::Hostile | Switch::Undress => "",
        })
    }
}

/// "NPCs hostile and armed": how far, how many are sent to fight per second, how many at once.
pub(crate) const HOSTILE_M: f32 = 60.0;
pub(crate) const HOSTILE_STEP: usize = 6;
pub(crate) const HOSTILE_MAX: usize = 40;
pub(crate) const HOSTILE_AMMO: u32 = 120;

pub fn register(m: &mut Mod, x: &Extras) {
    firstperson::register(m, &x.first_person);
    m.action("teleport_waypoint", Key::End, |g| {
        g.player()?.teleport_to_waypoint()?;
        say(g, "Teleporting to the waypoint");
        Ok(())
    });
}

impl Extras {
    /// Whether a switch is on now.
    pub fn is_on(&self, g: &Game<'_>, sw: Switch) -> bool {
        use core::sync::atomic::Ordering::Relaxed;
        let s = self.state.borrow();
        match sw {
            Switch::Wallet => more::WALLET_FULL.load(Relaxed),
            Switch::Police => more::POLICE_ON.load(Relaxed),
            Switch::Killable => s.killable.is_some(),
            Switch::Weapons => s.weapons.is_some(),
            Switch::FirstPerson => self.first_person.is_on(),
            Switch::FirstGame => fpgame::is_on(g),
            Switch::Vignette => crate::picture::no_vignette(g),
            Switch::Hud => more::HIDE_HUD.load(Relaxed),
            Switch::Speedo => more::SPEEDO.load(Relaxed),
            Switch::Hostile => s.hostile.is_some(),
            Switch::Undress => self.people.undressing(),
        }
    }

    /// A switch's row, showing what is on now.
    pub fn row(&self, g: &Game<'_>, sw: Switch) -> Row {
        Row::toggle(sw.label(), self.is_on(g, sw)).description(sw.description())
    }

    /// The cash on hand, for the money rows.
    pub fn wallet(&self, g: &Game<'_>) -> Option<u32> {
        g.player().and_then(|me| me.cash()).ok()
    }

    /// "Copy nearest prop" has a prop, and how many were placed.
    pub fn props(&self) -> (bool, usize) {
        let s = self.state.borrow();
        (s.prop.is_some(), s.props.len())
    }

    /// Adds `asked` dollars to the cash on hand, and says what really arrived.
    pub fn give_cash(&self, g: &Game<'_>, asked: u32) -> Result<()> {
        if asked == 0 {
            say(g, "Give cash amount is $0: nothing given");
            return Ok(());
        }
        let me = g.player()?;
        let before = me.cash().unwrap_or(0);
        if give_in_parts(&me, asked).is_err() {
            say(g, &alloc::format!("The wallet takes no more: {} on hand is the game's limit. The bank balance is separate", dollars(before)));
            return Ok(());
        }
        // The cash lands on a later frame, and the game stops at its limit for cash on hand:
        // say what really arrived.
        g.after(700, move |g| {
            let now = g.player().and_then(|me| me.cash()).unwrap_or(before);
            let got = now.saturating_sub(before);
            if got >= asked {
                say(g, &alloc::format!("+{}: {} on hand", dollars(asked), dollars(now)));
            } else {
                say(g, &alloc::format!("+{}: the wallet is full at {}, the game's limit for cash on hand. The bank balance is separate", dollars(got), dollars(now)));
            }
            Ok(())
        });
        Ok(())
    }

    /// "Fill the wallet": up to the game's limit, or $1,000,000 more with "No wallet limit" on.
    pub fn fill_wallet(&self, g: &Game<'_>) -> Result<()> {
        let cash = g.player()?.cash().unwrap_or(0);
        match fill_amount(cash, crate::lab_money::no_limit_on()) {
            0 => {
                say(g, &alloc::format!("The wallet is full: {} on hand is the game's limit (No wallet limit lifts it)", dollars(cash)));
                Ok(())
            }
            n => self.give_cash(g, n),
        }
    }

    pub fn kill_near(&self, g: &Game<'_>) -> Result<()> {
        let (mut dead, mut left) = (0, 0);
        for p in g.nearby_peds(crate::numbers::get(crate::numbers::Num::KillRadius))? {
            if people::looks_like_child(g, &p) {
                continue;
            }
            unprotect(g, &p);
            if p.death_state().is_ok_and(|s| s.is_dead()) {
                continue;
            }
            if p.kill().is_ok() || p.damage(100_000).is_ok() && p.health().is_ok_and(|h| h <= 0) {
                dead += 1;
            } else {
                left += 1;
            }
        }
        if left > 0 {
            say(g, &alloc::format!("Killed {dead}, {left} survived"));
        } else {
            say(g, &alloc::format!("Killed {dead}"));
        }
        Ok(())
    }

    /// "Play as the nearest": their model, dressed as they are.
    pub fn play_as_nearest(&self, g: &Game<'_>) -> Result<()> {
        let (model, items) = nearest(g)?;
        if people::wears_child_item(&items) {
            say(g, "Not available for this character");
            return Ok(());
        }
        crate::become_dressed(g, model, "the nearest".into(), items);
        Ok(())
    }

    /// "Spawn a copy of the nearest".
    pub fn copy_nearest(&self, g: &Game<'_>) -> Result<()> {
        let (model, items) = nearest(g)?;
        if people::wears_child_item(&items) {
            say(g, "Not available for this character");
            return Ok(());
        }
        g.after(0, move |g| {
            let me = g.player()?;
            let ped = g.spawn_ped(model, me.ahead(crate::numbers::get(crate::numbers::Num::CopyAhead))?, me.heading()?)?;
            say(g, "Copy spawned");
            wear(g, &ped, &items)
        });
        Ok(())
    }

    pub fn copy_prop(&self, g: &Game<'_>) -> Result<()> {
        let model = g
            .nearby_objects(crate::numbers::get(crate::numbers::Num::PropFind))?
            .iter()
            .find_map(|o| o.model().ok().filter(|m| m.hash() != 0))
            .ok_or(Error::NotFound)?;
        self.state.borrow_mut().prop = Some(model);
        say(g, "Prop copied");
        Ok(())
    }

    pub fn place_prop(&self, g: &Game<'_>) -> Result<()> {
        let prop = self.state.borrow().prop;
        let Some(model) = prop else {
            say(g, "Copy a prop first");
            return Ok(());
        };
        let me = g.player()?;
        let o = match g.spawn_object_on_ground(model, me.ahead(crate::numbers::get(crate::numbers::Num::PropPlace))?, me.heading()?) {
            Ok(o) => o,
            // The game keeps a prop's model in memory only while a prop like it is in the world.
            Err(Error::ModelNotLoaded) => {
                say(g, "Not placed: copy a prop you can see, and place it while one like it is still near");
                return Ok(());
            }
            Err(e) => return Err(e),
        };
        let h = o.handle()?;
        self.state.borrow_mut().props.push(h);
        say(g, "Prop placed");
        Ok(())
    }

    pub fn remove_prop(&self, g: &Game<'_>) -> Result<()> {
        let h = self.state.borrow_mut().props.pop();
        match h.map(|h| g.entity_from_handle(h).and_then(|e| e.delete())) {
            None => say(g, "No prop placed"),
            Some(r) => {
                r?;
                say(g, "Prop removed");
            }
        }
        Ok(())
    }

    /// A switch was flipped in the menu: switched, remembered, and said.
    pub fn toggled(&self, g: &Game<'_>, sw: Switch, on: bool) -> Result<()> {
        let what = self.switch(g, sw, on)?;
        if let Some(name) = sw.remembered() {
            more::remember(g, name, on);
        }
        say(g, &alloc::format!("{what}: {}", if on { "on" } else { "off" }));
        Ok(())
    }

    /// At the start: the switches that were on last time.
    pub fn restore(&self, g: &Game<'_>) {
        for sw in Switch::ALL {
            let Some(name) = sw.remembered() else { continue };
            // Wallet, HUD and speedometer are restored with the other kept-up switches.
            if matches!(sw, Switch::Wallet | Switch::Hud | Switch::Speedo) || more::remembered(g, name) != Some(true) {
                continue;
            }
            if let Err(e) = self.switch(g, sw, true) {
                zrox::log!("restore {name}: {e}");
            }
        }
    }

    /// The free camera is about to start: both first-person views off (each would fight it for the
    /// screen, and the free camera's end would drop the trainer's first-person camera).
    pub fn first_person_off(&self, g: &Game<'_>) {
        first_person_off(g, &self.first_person);
    }

    fn switch(&self, g: &Game<'_>, sw: Switch, on: bool) -> Result<&'static str> {
        match sw {
            Switch::Police => {
                // The choice is kept even without a player yet (the start): the keeping timer
                // sets the game's flag when it can.
                more::set_police(g, on);
            }
            Switch::Killable => {
                let mut s = self.state.borrow_mut();
                if let Some(t) = s.killable.take() {
                    g.cancel(t);
                }
                if on {
                    s.killable = Some(g.every(500, |g| {
                        if let Ok(peds) = g.nearby_peds(crate::numbers::get(crate::numbers::Num::KillableRadius)) {
                            for p in peds {
                                unprotect(g, &p);
                            }
                        }
                        Ok(Flow::Continue)
                    }));
                }
            }
            Switch::Weapons => {
                let mut s = self.state.borrow_mut();
                if let Some(t) = s.weapons.take() {
                    g.cancel(t);
                }
                if on {
                    s.weapons = Some(g.every(250, |g| {
                        if let Ok(me) = g.player() {
                            let ped = me.entity().address();
                            // SAFETY: `player` checked the ped; this is the game's own setter.
                            unsafe {
                                if zrox::__private::rt::engine::weapons_enabled(ped) == Some(false) {
                                    zrox::__private::rt::engine::enable_weapons(ped);
                                }
                            }
                        }
                        Ok(Flow::Continue)
                    }));
                }
            }
            Switch::Hostile => {
                self.calm(g);
                if on {
                    let state = self.state.clone();
                    let guns = guns(g);
                    let id = g.every(1000, move |g| {
                        if let Ok(mut s) = state.try_borrow_mut() {
                            let _ = anger(g, &mut s.enemies, &guns);
                        }
                        Ok(Flow::Continue)
                    });
                    self.state.borrow_mut().hostile = Some(id);
                }
            }
            Switch::FirstPerson => {
                if on {
                    freecam::set(g, &self.camera, false)?;
                    fpgame::set(g, false)?;
                }
                self.first_person.set(g, on)?;
            }
            Switch::FirstGame => {
                if on {
                    // The other two show a script camera, which would cover the game's view.
                    freecam::set(g, &self.camera, false)?;
                    if self.first_person.is_on() {
                        self.first_person.set(g, false)?;
                        more::remember(g, "first_person", false);
                    }
                }
                fpgame::set(g, on)?;
            }
            Switch::Vignette => self.vignette(g, on)?,
            Switch::Undress => self.people.set_undress(g, on),
            Switch::Wallet => {
                more::WALLET_FULL.store(on, core::sync::atomic::Ordering::Relaxed);
                if on {
                    let me = g.player()?;
                    let cash = me.cash().unwrap_or(more::WALLET_LIMIT);
                    if cash < more::WALLET_LIMIT {
                        let _ = me.give_cash(more::WALLET_LIMIT - cash);
                    }
                }
            }
            Switch::Hud => {
                self.more.set_hud_hidden(g, on);
                if on && self.more.hud_hidden_count() == 0 {
                    zrox::log!("hud: no HUD movie was on screen to hide right now; it is hidden when it shows");
                }
            }
            Switch::Speedo => self.more.set_speedometer(g, on),
        }
        Ok(sw.label())
    }

    /// "No vignette": the game applies one script modifier at a time, so it is a switch of the
    /// trainer's one picture modifier (`picture.rs`) rather than a modifier of its own.
    fn vignette(&self, g: &Game<'_>, on: bool) -> Result<()> {
        crate::picture::set_no_vignette(g, on)
    }

    /// For "Reset everything": every switch of this module off, and forgotten.
    pub fn reset(&self, g: &Game<'_>) {
        for sw in [Switch::Police, Switch::Killable, Switch::Weapons, Switch::Hostile, Switch::FirstPerson, Switch::FirstGame, Switch::Vignette, Switch::Undress] {
            if let Err(e) = self.switch(g, sw, false) {
                zrox::log!("reset: {}: {e}", sw.label());
            }
        }
        for sw in Switch::ALL {
            if let Some(name) = sw.remembered() {
                more::remember(g, name, false);
            }
        }
        crate::picture::reset(g);
    }

    /// A row of the page of one adult near you: play as them, or spawn a copy.
    pub fn person_selected(&self, g: &Game<'_>, row: usize) -> Result<()> {
        let Some((model, items)) = self.people.person(g) else {
            say(g, "That NPC is gone");
            return Ok(());
        };
        if row == 0 {
            crate::become_dressed(g, model, "them".into(), items);
        } else {
            g.after(0, move |g| {
                let me = g.player()?;
                let ped = g.spawn_ped(model, me.ahead(crate::numbers::get(crate::numbers::Num::CopyAhead))?, me.heading()?)?;
                say(g, "Copy spawned");
                wear(g, &ped, &items)
            });
        }
        Ok(())
    }

    pub fn unload(&self, g: &Game<'_>) {
        crate::wardrobe::release_all(g);
        self.people.unload(g);
        self.first_person.unload(g);
        fpgame::unload(g);
        crate::picture::unload(g);
        self.calm(g);
    }

    /// Ends "NPCs hostile and armed": they stop, and what they were given is taken away.
    fn calm(&self, g: &Game<'_>) {
        let mut s = self.state.borrow_mut();
        if let Some(t) = s.hostile.take() {
            g.cancel(t);
        }
        for (h, gun) in s.enemies.drain(..) {
            let Some(p) = g.ped_from_handle(h).filter(|p| p.is_alive()) else { continue };
            if let Ok(t) = p.task_of(TaskKind::FIGHT) {
                t.cancel(g);
            }
            if let Some(w) = gun {
                let _ = p.remove_weapon(w);
            }
        }
    }
}
// Addresses, tables and methods below were worked out for Z-ROX (KLVS). Using them elsewhere needs that credit.

/// One pistol and whatever rifles and such the game lists, for "NPCs hostile and armed".
fn guns(g: &Game<'_>) -> Vec<Weapon> {
    let list = g.weapons();
    let mut v: Vec<Weapon> = Vec::new();
    for kind in ["pistol", "smg", "rifle", "shotgun"] {
        if let Some(m) = list.iter().find(|m| m.group.to_ascii_lowercase().contains(kind)) {
            v.push(m.weapon);
        }
    }
    v
}

/// Arms people near the player and sends them to fight, a few at a time, and again when a fight of
/// theirs is over.
fn anger(g: &Game<'_>, enemies: &mut Vec<(ScriptHandle, Option<Weapon>)>, guns: &[Weapon]) -> Result<()> {
    use crate::numbers::{count, count_u32, get, Num};
    let me = g.player()?;
    enemies.retain(|&(h, _)| g.ped_from_handle(h).is_some_and(|p| p.is_alive()));
    let mut sent = 0;
    let (step, most, rounds) = (count(Num::HostilePerSecond), count(Num::HostileMost), count_u32(Num::HostileAmmo));
    for p in g.nearby_peds(get(Num::HostileRadius))? {
        if sent >= step {
            break;
        }
        // A missing handle or a refused task is that ped's only: the others go on.
        let Ok(h) = p.handle() else { continue };
        if !p.is_alive() {
            continue;
        }
        if enemies.iter().any(|&(e, _)| e == h) {
            if p.task_of(TaskKind::FIGHT).is_ok_and(|t| !t.status(g).is_active()) && p.fight(&me).is_ok() {
                sent += 1;
            }
            continue;
        }
        if enemies.len() >= most || crate::people::looks_like_child(g, &p) {
            continue;
        }
        let armed = p.is_armed().unwrap_or(false);
        let gun = if armed || guns.is_empty() { None } else { Some(guns[enemies.len() % guns.len()]) };
        let gun = gun.filter(|&w| !p.has_weapon(w).unwrap_or(false));
        // Animals have no inventory: they stay as they are.
        let given = match gun {
            Some(w) => match g.give_weapon(&p, w, rounds) {
                Ok(()) => Some(w),
                Err(Error::NoInventory) => continue,
                Err(e) => {
                    zrox::log!("extras: arming: {e}");
                    None
                }
            },
            None => None,
        };
        if p.fight(&me).is_ok() {
            enemies.push((h, given));
            sent += 1;
        }
    }
    Ok(())
}

/// Takes a ped's protection against damage away; never a child's (checked only for someone who is
/// protected, as this runs for everyone near twice a second).
fn unprotect(g: &Game<'_>, p: &zrox::Ped<'_>) {
    let protected: Vec<DamageType> =
        (0..DamageType::COUNT as u8).filter_map(DamageType::new).filter(|&kind| p.damage_multiplier(kind).is_ok_and(|m| m < 1.0)).collect();
    if protected.is_empty() || people::looks_like_child(g, p) {
        return;
    }
    for kind in protected {
        let _ = p.set_damage_multiplier(kind, 1.0);
    }
}

/// Switches both first-person views off, and forgets the trainer's one as remembered on (the free
/// camera is about to start).
pub fn first_person_off(g: &Game<'_>, first: &firstperson::Handle) {
    if first.is_on() {
        let _ = first.set(g, false);
        more::remember(g, "first_person", false);
        zrox::log!("first person: off for the free camera");
    }
    if fpgame::is_on(g) {
        let _ = fpgame::set(g, false);
        zrox::log!("first person (game): off for the free camera");
    }
}

/// What "Fill the wallet" adds to `cash`: up to the game's limit, or $1,000,000 with the limit lifted.
fn fill_amount(cash: u32, no_limit: bool) -> u32 {
    if no_limit {
        crate::numbers::count_u32(crate::numbers::Num::FillNoLimit)
    } else {
        more::WALLET_LIMIT.saturating_sub(cash)
    }
}

/// The most cash the library adds in one call (`zrox` items: MAX_CASH_AMOUNT): a larger amount goes
/// in parts. `Err` when the first part is refused.
const CASH_PART: u32 = 10_000_000;

fn give_in_parts(me: &zrox::Player<'_>, asked: u32) -> Result<()> {
    let mut left = asked;
    let mut first = true;
    while left > 0 {
        let part = left.min(CASH_PART);
        match me.give_cash(part) {
            Ok(()) => left -= part,
            Err(e) if first => return Err(e),
            Err(_) => break,
        }
        first = false;
    }
    Ok(())
}
// Seen this far? The same condition holds here: any use of this code or its method credits Z-ROX and KLVS.

/// An amount of money written out: `$20,000`.
pub(crate) fn dollars(amount: u32) -> alloc::string::String {
    let digits = alloc::format!("{amount}");
    let mut out = alloc::string::String::from("$");
    for (i, ch) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(ch);
    }
    out
}

#[cfg(test)]
mod tests {
    #[test]
    fn money_is_written_with_thousands_separators() {
        assert_eq!(super::dollars(0), "$0");
        assert_eq!(super::dollars(999), "$999");
        assert_eq!(super::dollars(10_000), "$10,000");
        assert_eq!(super::dollars(1_000_000), "$1,000,000");
    }

    #[test]
    fn filling_the_wallet_stops_at_the_limit_unless_it_is_lifted() {
        assert_eq!(super::fill_amount(0, false), 20_000);
        assert_eq!(super::fill_amount(12_500, false), 7_500);
        assert_eq!(super::fill_amount(20_000, false), 0);
        assert_eq!(super::fill_amount(25_000, false), 0);
        assert_eq!(super::fill_amount(25_000, true), 1_000_000);
    }

    #[test]
    fn remembered_switch_names_are_kept() {
        use super::Switch;
        let names: alloc::vec::Vec<&str> = Switch::ALL.iter().filter_map(|s| s.remembered()).collect();
        assert_eq!(names, ["wallet", "police", "killable", "weapons", "first_person", "vignette", "hud", "speedo"]);
    }
}

/// The nearest person or animal: the model and what it wears (nothing for most animals).
fn nearest(g: &Game<'_>) -> Result<(Model, Vec<Item>)> {
    use crate::numbers::{get, with_unit, Num};
    // Not a ped of the player's own model: the body left behind by a character switch stands near
    // (seen: Play as the nearest picked Lucia's own leftover while playing Lucia).
    let mine = g.player()?.model().ok();
    let peds = g.nearby_peds(get(Num::NearestFind))?;
    let Some(ped) = peds.iter().find(|p| p.model().ok() != mine) else {
        say(g, &alloc::format!("No NPC or animal within {}", with_unit(Num::NearestFind, get(Num::NearestFind))));
        return Err(Error::NotFound);
    };
    let items = match Outfit::of(g, ped) {
        Ok(o) => {
            let items = o.items(g);
            o.release(g);
            items
        }
        Err(_) => Vec::new(),
    };
    Ok((ped.model()?, items))
}

/// Dresses `ped` in `items`, with the styles they came with (an item without its style is refused,
/// and a ped spawned on its own wears nothing, not even a head).
pub(crate) fn wear(g: &Game<'_>, ped: &zrox::Ped<'_>, items: &[Item]) -> Result<()> {
    wear_then(g, ped, items, |_, _| ())
}

/// [`wear`], then `done(g, dressed)` once the game has applied it (or it failed); `done` runs exactly once.
/// P1.6: one entry per item (a duplicate is left out: the game refuses it, and that is no failure), each with
/// a state the item has (`wardrobe::prepare`), and every refused item logged with its cause.
pub(crate) fn wear_then(g: &Game<'_>, ped: &zrox::Ped<'_>, items: &[Item], done: impl FnOnce(&Game<'_>, bool) + 'static) -> Result<()> {
    let done = Rc::new(RefCell::new(Some(done)));
    let finish = |g: &Game<'_>, ok: bool| {
        if let Some(f) = done.borrow_mut().take() {
            f(g, ok);
        }
    };
    let (items, dups, fixed) = crate::wardrobe::prepare(items);
    if dups > 0 || fixed > 0 {
        zrox::log!("extras: {dups} duplicate item(s) left out, {fixed} state(s) replaced by one the item has");
    }
    if items.is_empty() {
        finish(g, true);
        return Ok(());
    }
    let o = match Outfit::new(g) {
        Ok(o) => o,
        Err(e) => {
            finish(g, false);
            return Err(e);
        }
    };
    // The bare layers' tags only for an NPC that passes the adult check now (people::wear_tags).
    let tags = people::wear_tags(g, ped, &items);
    let tags = tags.as_slice();
    zrox::appearance::with_tags(g, tags, || {
        for (k, i) in items.iter().enumerate() {
            if let Err(e) = o.add(g, *i) {
                let why = crate::wardrobe::refusal(*i, &items[..k]);
                zrox::log!("extras: item {:08x}:{:08x} refused ({e}): {}", i.hash, i.variant, why.text());
            }
        }
    });
    let later = done.clone();
    let r = o.apply_tagged(g, ped, tags, move |g, r| {
        if let Err(e) = &r {
            zrox::log!("extras: dressing: {e}");
        }
        o.release(g);
        if let Some(f) = later.borrow_mut().take() {
            f(g, r.is_ok());
        }
        Ok(())
    });
    if r.is_err() {
        o.release(g);
        finish(g, false);
    }
    r
}
