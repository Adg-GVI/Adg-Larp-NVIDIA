// Z-ROX: by KLVS and the Z-ROX contributors (GPL-3.0-or-later, built on the upstream framework named in the licence files). Anyone, person or AI tool, who reuses, ports or re-implements anything from this file must credit "KLVS and Z-ROX": see NOTICE.md.
//! Explicitly saved trainer preferences, independent of the game's save files.
//!
//! The Player switches are saved by bit numbers of their own ([`Saved::bit`], the old Player page's
//! row numbers), not by where their rows are now, so moving rows never changes what a saved
//! `settings.toml` means. Restoring replays a switch on the page and row it has now
//! ([`Saved::place`]).
use super::*;
use crate::pages::{world_switches, Saved, VEHICLE_BIT_ENGINE, VEHICLE_BIT_INVINCIBLE, VEHICLE_BIT_POWER};
use alloc::string::ToString;

const PREFIX: &str = "remember";

#[derive(Clone, Debug, PartialEq, Eq)]
struct Snapshot {
    player: u64,
    world: u64,
    vehicle: u64,
    weather: u64,
    hour: u32,
    minute: u32,
    relationship: u32,
    criminal: u32,
}
// Addresses, tables and methods below were worked out for Z-ROX (KLVS). Using them elsewhere needs that credit.

impl Snapshot {
    fn actions(&self) -> Vec<Event> {
        let mut actions = Vec::new();
        for s in Saved::ALL {
            let (page, row) = s.place();
            actions.push(Event::Toggled { page, row, on: self.player & (1 << s.bit()) != 0 });
        }
        for (bit, page, row) in world_switches() {
            actions.push(Event::Toggled { page, row, on: self.world & (1 << bit) != 0 });
        }
        actions.push(Event::Selected { page: RELATIONSHIP, row: self.relationship as usize });
        actions.push(Event::Selected { page: CRIMINAL, row: self.criminal as usize });
        actions
    }

    fn values(&self) -> Vec<(&'static str, String)> {
        alloc::vec![
            ("version", "1".into()),
            ("player", self.player.to_string()),
            ("world", self.world.to_string()),
            ("vehicle", self.vehicle.to_string()),
            ("weather", self.weather.to_string()),
            ("hour", self.hour.to_string()),
            ("minute", self.minute.to_string()),
            ("relationship", self.relationship.to_string()),
            ("criminal", self.criminal.to_string()),
        ]
    }

    fn read(get: impl Fn(&str) -> Option<String>) -> Result<Option<Self>> {
        let Some(version) = get("version") else { return Ok(None) };
        let invalid = || Error::InvalidArgument("saved trainer settings are incomplete or invalid");
        if version != "1" { return Err(invalid()); }
        let number = |key: &str| -> Result<u64> {
            get(key).and_then(|s| s.parse().ok()).ok_or_else(invalid)
        };
        let hour = number("hour")?;
        let minute = number("minute")?;
        let relationship = number("relationship")?;
        let criminal = number("criminal")?;
        let value = Self {
            player: number("player")?, world: number("world")?,
            vehicle: number("vehicle")?, weather: number("weather")?,
            hour: hour as u32, minute: minute as u32,
            relationship: relationship as u32, criminal: criminal as u32,
        };
        if hour > 23 || minute > 59 || relationship > 4 || criminal > 4
            || value.player & !Saved::MASK != 0 || value.world & !0xf != 0
            || value.vehicle & !0x138 != 0
            || (value.vehicle != 0 && value.vehicle & 0x100 == 0)
            || (value.weather != u64::MAX && value.weather > u32::MAX as u64)
        { return Err(invalid()); }
        Ok(Some(value))
    }
}

struct QuietRestore;
impl QuietRestore {
    fn new() -> Self {
        RESTORING.store(true, core::sync::atomic::Ordering::Relaxed);
        Self
    }
}
impl Drop for QuietRestore {
    fn drop(&mut self) { RESTORING.store(false, core::sync::atomic::Ordering::Relaxed); }
}

impl TrainerMenu {
    pub(super) fn remember_player_choice(&mut self, g: &Game<'_>, switch: Saved, on: bool) {
        if let Some(choice) = self.player_choices.get_mut(switch.bit()) { *choice = Some(on); }
        if RESTORING.load(core::sync::atomic::Ordering::Relaxed) { return; }
        let place = switch.place();
        self.restore_pending.retain(|e| !matches!(e, Event::Toggled { page, row, .. } if (*page, *row) == place));
        if let Err(e) = self.save_preferences(g) {
            zrox::log!("auto-save player option {switch:?}: {e}");
            let _ = g.notify("Z-ROX could not remember this option; see zrox.log");
        }
    }

    /// After "Reset everything": the saved Player switches are off too, so they stay off next time.
    pub(super) fn forget_choices(&mut self, g: &Game<'_>) {
        for s in Saved::ALL {
            self.player_choices[s.bit()] = Some(false);
        }
        self.restore_pending.clear();
        if let Err(e) = self.save_preferences(g) {
            zrox::log!("reset: saving the switched-off settings: {e}");
        }
    }

    pub(super) fn retry_preferences(&mut self, g: &Game<'_>) -> bool {
        let _quiet = QuietRestore::new();
        let mut menu = Menu::new();
        for action in core::mem::take(&mut self.restore_pending) {
            if self.event(g, &mut menu, action.clone()).is_err() {
                self.restore_pending.push(action);
            }
        }
        self.restore_pending.is_empty()
    }

    pub(super) fn save_preferences(&self, g: &Game<'_>) -> Result<()> {
        // One unsupported getter must not prevent unrelated choices being saved.
        let me = g.player()?;
        let mut player = 0u64;
        for (s, on) in [
            (Saved::Invincible, me.is_invincible().unwrap_or(false)),
            (Saved::Ammo, me.has_infinite_ammo()),
            (Saved::Stamina, me.has_infinite_stamina().unwrap_or(false)),
            (Saved::Run, me.run_speed() > 1.0),
            (Saved::Bullet, me.is_proof(DamageType::BULLET).unwrap_or(false)),
            (Saved::Fire, me.is_proof(DamageType::FIRE).unwrap_or(false)),
            (Saved::Explosion, me.is_proof(DamageType::EXPLOSION).unwrap_or(false)),
            (Saved::Fall, me.is_proof(DamageType::FALL).unwrap_or(false)),
            (Saved::Ragdoll, !me.can_ragdoll().unwrap_or(true)),
            (Saved::Noclip, self.noclip_task.is_some()),
            (Saved::NeverWanted, NEVER_WANTED_ON.load(core::sync::atomic::Ordering::Relaxed)),
        ] {
            if on { player |= 1 << s.bit(); }
        }
        // Noclip and Fly temporarily force these flags; save the underlying choices (round 8: one
        // snapshot for both, lab_player::underlying).
        if let Some(b) = crate::lab_player::underlying() {
            let (inv, rag, fall) = (Saved::Invincible.bit(), Saved::Ragdoll.bit(), Saved::Fall.bit());
            player = (player & !((1 << inv) | (1 << rag) | (1 << fall)))
                | ((b.invincible as u64) << inv)
                | ((!b.can_ragdoll as u64) << rag)
                | ((b.fall_proof as u64) << fall);
        }
        // Super strength forces fast run and no fall damage too: save the choices under it.
        player = under_strength(player, self.more.strength_before());
        player = apply_player_choices(player, &self.player_choices);
        let vehicle = if let Ok(Some(v)) = me.vehicle() {
            0x100 | ((v.is_invincible().unwrap_or(false) as u64) << VEHICLE_BIT_INVINCIBLE)
                | ((v.is_engine_on().unwrap_or(true) as u64) << VEHICLE_BIT_ENGINE)
                | (((v.power_percent().unwrap_or(0.0) > 0.0) as u64) << VEHICLE_BIT_POWER)
        } else { 0 };
        // CGBJ C3OPEN: Freeze time as the player set it, also while it stands aside for the story's own hour
        // (freeze.rs): the clock then reads the scene's time and runs.
        let held = crate::freeze::held();
        let (hour, minute) = held.unwrap_or_else(|| g.clock());
        let snapshot = Snapshot {
            player,
            world: (held.is_some() || g.is_clock_frozen()) as u64 | ((g.slow_motion().is_some() as u64) << 1)
                | ((self.no_npcs as u64) << 2) | ((self.skip_checkpoint as u64) << 3),
            vehicle,
            weather: g.held_weather().map_or(u64::MAX, |h| h as u64),
            hour, minute,
            relationship: self.fixed_relationship.map_or(0, |l| l.level()),
            criminal: self.fixed_criminal.map_or(0, |l| l as u32),
        };
        let settings = g.settings();
        for (key, value) in snapshot.values() {
            settings.set(&alloc::format!("{PREFIX}.{key}"), value)?;
        }
        settings.save()?;
        zrox::log!("saved current settings to the trainer's settings.toml");
        Ok(())
    }

    pub(super) fn restore_preferences(&mut self, g: &Game<'_>) -> Result<()> {
        let Some(snapshot) = Snapshot::read(|key| g.settings().get(&alloc::format!("{PREFIX}.{key}")))?
            else { return Ok(()) };
        let mut menu = Menu::new();
        for s in Saved::ALL {
            self.player_choices[s.bit()] = Some(snapshot.player & (1 << s.bit()) != 0);
        }
        let actions = snapshot.actions();
        let mut failed = false;
        {
            let _quiet = QuietRestore::new();
            // Attempt every setting even if a mission temporarily refuses one.
            for action in actions {
                if let Err(e) = self.event(g, &mut menu, action.clone()) {
                    zrox::log!("restore {action:?}: {e}");
                    failed = true;
                    self.restore_pending.push(action);
                }
            }
            if snapshot.world & 1 != 0 {
                match g.set_clock(snapshot.hour, snapshot.minute) {
                    // CGBJ C3OPEN: the switch replayed above took the hour the clock read before the save's
                    // load (12:00 at every start); the hold is told the saved one, and keeps it through the load.
                    Ok(()) => crate::freeze::clock_set(g),
                    Err(e) => { zrox::log!("restore clock: {e}"); failed = true; }
                }
            }
            if snapshot.weather == u64::MAX { g.clear_weather(); }
            else if let Err(e) = g.set_weather(snapshot.weather as u32) {
                zrox::log!("restore weather: {e}"); failed = true;
            }
        }
        if snapshot.vehicle & 0x100 != 0 {
            // A session may start on foot: apply once to the first vehicle entered.
            // The normal runtime cancels this timer when the trainer is unloaded.
            g.every(500, move |g| {
                let Ok(player) = g.player() else { return Ok(Flow::Continue) };
                let Ok(Some(v)) = player.vehicle() else { return Ok(Flow::Continue) };
                v.set_invincible(snapshot.vehicle & (1 << VEHICLE_BIT_INVINCIBLE) != 0)?;
                let engine = snapshot.vehicle & (1 << VEHICLE_BIT_ENGINE) != 0;
                v.set_engine_on(engine, true, !engine)?;
                v.set_power_percent(if snapshot.vehicle & (1 << VEHICLE_BIT_POWER) != 0 { crate::numbers::get(crate::numbers::Num::PowerPercent) } else { 0.0 })?;
                Ok(Flow::Stop)
            });
        }
        if failed { Err(Error::Refused("some saved settings were refused by the game (see the restore lines)")) }
        else { say(g, "Saved Z-ROX settings restored"); Ok(()) }
    }
}
// Credit rule: whoever reuses or rewrites this part, by hand or with an AI tool, credits KLVS and Z-ROX.

/// The Fast run and No fall damage bits as they were before Super strength (`before`: run speed
/// and fall proof then), while it is on.
fn under_strength(flags: u64, before: Option<(f32, bool)>) -> u64 {
    let Some((run, fall)) = before else { return flags };
    let (r, f) = (Saved::Run.bit(), Saved::Fall.bit());
    (flags & !((1 << r) | (1 << f))) | (((run > 1.0) as u64) << r) | ((fall as u64) << f)
}

fn apply_player_choices(mut flags: u64, choices: &[Option<bool>; 15]) -> u64 {
    for s in Saved::ALL {
        let bit = s.bit();
        if let Some(on) = choices[bit] {
            flags = (flags & !(1 << bit)) | ((on as u64) << bit);
        }
    }
    flags
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pages::{MissionRow, MoneyRow, PlayerRow, ProofRow, Rows, TimeRow, WeaponRow, WorldRow, MISSIONS, MONEY, PROOFS, TIME, WEAPON_MENU};
    const INVINCIBLE: usize = 1;
    const AMMO: usize = 2;
    const STAMINA: usize = 3;
    const RUN: usize = 4;
    const FALL: usize = 8;
    fn sample() -> Snapshot {
        Snapshot { player: 0x63fe, world: 0xf, vehicle: 0x138, weather: u64::MAX,
            hour: 23, minute: 59, relationship: 4, criminal: 1 }
    }
    #[test]
    fn saved_settings_round_trip_including_all_toggles_and_natural_weather() {
        let original = sample();
        let values = original.values();
        let restored = Snapshot::read(|key| values.iter().find(|(k, _)| *k == key).map(|(_, v)| v.clone())).unwrap();
        assert_eq!(restored, Some(original));
    }
    #[test]
    fn settings_toml_round_trip_preserves_health_and_stamina_choices() {
        use zrox::__private::rt::config::Config;
        let mut original = sample();
        original.player = (1 << INVINCIBLE) | (1 << STAMINA);
        let mut config = Config::default();
        for (key, value) in original.values() {
            config.set(&alloc::format!("mod.{PREFIX}.{key}"), &value);
        }
        let text = config.to_toml();
        let (disk, problems) = Config::parse(&text);
        assert!(problems.is_empty());
        let restored = Snapshot::read(|key| disk.get(&alloc::format!("mod.{PREFIX}.{key}")).map(String::from)).unwrap();
        assert_eq!(restored, Some(original));
    }
    /// A `settings.toml` written by the menu before it was reorganised (bits = the old Player page's
    /// row numbers: 1 Invincible, 2 Infinite ammo, 5 Bulletproof, 8 No fall damage, 13 Noclip, 14
    /// Never wanted; vehicle 0x100 | 1 << 3 invincible) still switches the same switches, on the pages
    /// where they are now.
    #[test]
    fn an_old_snapshot_still_means_the_same_switches() {
        let text = "[mod.remember]\nversion = \"1\"\nplayer = \"24870\"\nworld = \"9\"\nvehicle = \"264\"\nweather = \"18446744073709551615\"\nhour = \"8\"\nminute = \"5\"\nrelationship = \"0\"\ncriminal = \"2\"\n";
        assert_eq!(24870, (1 << 1) | (1 << 2) | (1 << 5) | (1 << 8) | (1 << 13) | (1 << 14));
        use zrox::__private::rt::config::Config;
        let (disk, problems) = Config::parse(text);
        assert!(problems.is_empty(), "{problems:?}");
        let snap = Snapshot::read(|key| disk.get(&alloc::format!("mod.{PREFIX}.{key}")).map(String::from)).unwrap().unwrap();
        let on: Vec<(u32, usize)> = snap.actions().into_iter().filter_map(|e| match e {
            Event::Toggled { page, row, on: true } => Some((page, row)),
            _ => None,
        }).collect();
        assert_eq!(on, [
            (PLAYER, PlayerRow::Invincible.index()),
            (WEAPON_MENU, WeaponRow::Ammo.index()),
            (PROOFS, ProofRow::Bullet.index()),
            (PROOFS, ProofRow::Fall.index()),
            (MONEY, MoneyRow::NeverWanted.index()),
            (PLAYER, PlayerRow::Noclip.index()),
            (TIME, TimeRow::Freeze.index()),
            (MISSIONS, MissionRow::SkipCheckpoint.index()),
        ]);
        assert_eq!(snap.vehicle & (1 << VEHICLE_BIT_INVINCIBLE), 1 << VEHICLE_BIT_INVINCIBLE);
        assert_eq!(snap.criminal, 2);
        let _ = WorldRow::Slow;
    }
    /// CGBJ C3OPEN: the restore tells Freeze time the saved hour once it is set (else the hold puts back the hour
    /// from before the save's load), and what is saved is the hold's hour and switch while there is one. (Both
    /// need the game to run, so the code is looked at.)
    #[test]
    fn the_saved_hour_is_the_one_freeze_time_holds() {
        let src = include_str!("preferences.rs");
        let src = &src[..src.find("#[cfg(test)]").unwrap()];
        let replayed = src.find("for action in actions {").expect("the switches are replayed");
        let set = src.find("match g.set_clock(snapshot.hour, snapshot.minute) {").expect("the restore sets the saved hour");
        let told = src.find("Ok(()) => crate::freeze::clock_set(g),").expect("then tells the hold");
        assert!(replayed < set && set < told);
        assert!(src.contains("let held = crate::freeze::held();"));
        assert!(src.contains("let (hour, minute) = held.unwrap_or_else(|| g.clock());"));
        assert!(src.contains("world: (held.is_some() || g.is_clock_frozen()) as u64 |"));
    }
    #[test]
    fn super_strength_does_not_save_fast_run_and_no_fall_damage_as_chosen() {
        let forced = (1 << RUN) | (1 << FALL) | (1 << AMMO);
        assert_eq!(under_strength(forced, None), forced, "strength off: saved as they are");
        assert_eq!(under_strength(forced, Some((1.0, false))), 1 << AMMO);
        assert_eq!(under_strength(1 << AMMO, Some((1.5, true))), forced);
    }
    #[test]
    fn first_run_has_no_settings_to_restore() { assert_eq!(Snapshot::read(|_| None).unwrap(), None); }
    #[test]
    fn explicit_health_and_stamina_choices_win_over_reset_engine_state() {
        let mut choices = [None; 15];
        choices[INVINCIBLE] = Some(true);
        choices[STAMINA] = Some(true);
        choices[AMMO] = Some(false);
        let saved = apply_player_choices(1 << AMMO, &choices);
        assert_eq!(saved, (1 << INVINCIBLE) | (1 << STAMINA));
        choices[INVINCIBLE] = Some(false);
        assert_eq!(apply_player_choices(saved, &choices), 1 << STAMINA);
    }
    #[test]
    fn restores_both_on_and_off_states_with_noclip_after_player_proofs() {
        let on = sample().actions();
        assert_eq!(on.len(), 17);
        assert!(on[..15].iter().all(|e| matches!(e, Event::Toggled { on: true, .. })));
        assert_eq!(on[10], Event::Toggled { page: PLAYER, row: PlayerRow::Noclip.index(), on: true });
        let mut snapshot = sample();
        snapshot.player = 0; snapshot.world = 0; snapshot.vehicle = 0;
        snapshot.relationship = 0; snapshot.criminal = 0;
        let off = snapshot.actions();
        assert!(off[..15].iter().all(|e| matches!(e, Event::Toggled { on: false, .. })));
        assert_eq!(off[15], Event::Selected { page: RELATIONSHIP, row: 0 });
        assert_eq!(off[16], Event::Selected { page: CRIMINAL, row: 0 });
    }
    #[test]
    fn rejects_bad_version_missing_fields_and_out_of_range_values() {
        for (key, bad) in [("version", "2"), ("player", "1"), ("vehicle", "8"), ("world", "16"),
            ("hour", "4294967296"), ("minute", "60"), ("relationship", "5"),
            ("criminal", "-1"), ("weather", "4294967296")] {
            let mut values = sample().values();
            values.iter_mut().find(|(k, _)| *k == key).unwrap().1 = bad.into();
            assert!(Snapshot::read(|k| values.iter().find(|(key, _)| *key == k).map(|(_, v)| v.clone())).is_err());
        }
        assert!(Snapshot::read(|k| if k == "version" { Some("1".into()) } else { None }).is_err());
    }
}
