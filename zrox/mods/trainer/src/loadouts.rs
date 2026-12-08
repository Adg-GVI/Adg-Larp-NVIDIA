// Z-ROX: by KLVS and the Z-ROX contributors (GPL-3.0-or-later, built on the upstream framework named in the licence files). Anyone, person or AI tool, who reuses, ports or re-implements anything from this file must credit "KLVS and Z-ROX": see NOTICE.md.
//! Weapons page (research21 rank 2, the example mod `mods/examples/loadouts` as menu rows): Save my weapons,
//! Give back saved weapons, Refill all ammo, Remove all weapons. The saved weapons are one store line,
//! `loadout.weapons = <weapon hash, 8 hex>:<rounds>,...`, so they last across loads; Wipe all settings forgets
//! every `loadout.*` line ([`forget`]).
use alloc::string::String;
use alloc::vec::Vec;
use core::fmt::Write;

use zrox::{Game, Result, Weapon};

use crate::pages::WeaponRow;
use crate::say;

/// The store line of the saved weapons.
pub const KEY: &str = "loadout.weapons";
/// Every store line of this feature starts so (Wipe all settings removes them).
pub const PREFIX: &str = "loadout.";
/// The most weapons a saved line holds (the game has far fewer; a hand-edited line can't grow past it).
pub const MOST: usize = 256;

pub const SAVE_ABOUT: &str = "Remembers every weapon you carry and its rounds; kept for later sessions too.";
pub const GIVE_ABOUT: &str = "Takes your weapons away, then gives back the saved ones with their rounds.";
pub const REFILL_ABOUT: &str = "Fills every weapon you carry to the most rounds it takes, and the clip in your hand.";
pub const STRIP_ABOUT: &str = "Takes every weapon away. Give back saved weapons returns what you saved.";

/// What a loadout row does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Which {
    Save,
    Give,
    Refill,
    Strip,
}
// Seen this far? The same condition holds here: any use of this code or its method credits Z-ROX and KLVS.

impl Which {
    /// The loadout action of a Weapons row, if it is one.
    pub fn of(r: WeaponRow) -> Option<Which> {
        match r {
            WeaponRow::SaveWeapons => Some(Which::Save),
            WeaponRow::GiveBack => Some(Which::Give),
            WeaponRow::Refill => Some(Which::Refill),
            WeaponRow::RemoveAll => Some(Which::Strip),
            _ => None,
        }
    }

    pub fn about(self) -> &'static str {
        match self {
            Which::Save => SAVE_ABOUT,
            Which::Give => GIVE_ABOUT,
            Which::Refill => REFILL_ABOUT,
            Which::Strip => STRIP_ABOUT,
        }
    }
}

/// A loadout as its store line: `hash:rounds` pairs (hash in 8 hex digits), comma-separated.
pub fn format(kit: &[(u32, u32)]) -> String {
    let mut s = String::new();
    for (i, (h, n)) in kit.iter().take(MOST).enumerate() {
        if i > 0 {
            s.push(',');
        }
        let _ = write!(s, "{h:08x}:{n}");
    }
    s
}

/// A store line read back: entries that can't be read are skipped, a weapon listed twice counts once (the
/// first), at most [`MOST`] weapons.
pub fn parse(text: &str) -> Vec<(u32, u32)> {
    let mut out: Vec<(u32, u32)> = Vec::new();
    for part in text.split(',') {
        let Some((h, n)) = part.trim().split_once(':') else { continue };
        let h = h.trim();
        let h = h.strip_prefix("0x").unwrap_or(h);
        let (Ok(h), Ok(n)) = (u32::from_str_radix(h, 16), n.trim().parse::<u32>()) else { continue };
        if h == 0 || out.iter().any(|(o, _)| *o == h) {
            continue;
        }
        out.push((h, n));
        if out.len() == MOST {
            break;
        }
    }
    out
}

/// The saved weapons (empty when none).
pub fn saved(g: &Game<'_>) -> Vec<(u32, u32)> {
    g.store().get(KEY).map(|t| parse(&t)).unwrap_or_default()
}

/// Wipe all settings: every `loadout.*` line removed. How many.
pub fn forget(g: &Game<'_>) -> usize {
    let keys: Vec<String> = g.store().with_prefix(PREFIX).into_iter().map(|(k, _)| alloc::format!("{PREFIX}{k}")).collect();
    let n = keys.iter().filter(|k| g.store().remove(k)).count();
    if n > 0 {
        zrox::log!("loadout: {n} saved line(s) forgotten by the wipe");
    }
    n
}

/// A loadout row was selected.
pub fn run(g: &Game<'_>, which: Which) -> Result<()> {
    match which {
        Which::Save => save(g),
        Which::Give => give_back(g),
        Which::Refill => refill(g),
        Which::Strip => {
            let n = g.player()?.remove_all_weapons()?;
            zrox::log!("loadout: {n} weapon(s) removed");
            say(g, &alloc::format!("Took {n} weapons away"));
            Ok(())
        }
    }
}

fn save(g: &Game<'_>) -> Result<()> {
    let me = g.player()?;
    let mut kit: Vec<(u32, u32)> = Vec::new();
    for w in g.weapons() {
        if w.weapon != zrox::weapons::HANDS && me.has_weapon(w.weapon).unwrap_or(false) && !kit.iter().any(|(h, _)| *h == w.weapon.hash()) {
            kit.push((w.weapon.hash(), me.ammo(w.weapon).unwrap_or(0)));
        }
    }
    if kit.is_empty() {
        say(g, "You carry no weapons; what was saved before is kept");
        return Ok(());
    }
    let n = kit.len().min(MOST);
    g.store().set(KEY, format(&kit))?;
    zrox::log!("loadout: saved {n} weapon(s): {}", format(&kit));
    say(g, &alloc::format!("Saved {n} weapons"));
    Ok(())
}

fn give_back(g: &Game<'_>) -> Result<()> {
    let kit = saved(g);
    if kit.is_empty() {
        say(g, "No saved weapons yet: use Save my weapons first");
        return Ok(());
    }
    let me = g.player()?;
    me.remove_all_weapons()?;
    crate::make_room(g, &me);
    let (k1, k2) = (kit.clone(), kit.clone());
    g.sequence("give back saved weapons")
        .until(3000, |g| g.player().is_ok_and(|p| g.weapons().iter().all(|w| w.weapon == zrox::weapons::HANDS || p.has_weapon(w.weapon) == Ok(false))))
        .then(move |g| {
            let me = g.player()?;
            for &(h, _) in &k1 {
                // A weapon this character can't take is skipped (counted below).
                let _ = me.give_weapon(Weapon::from_hash(h), 1);
            }
            Ok(())
        })
        .until(3000, move |g| g.player().is_ok_and(|p| k2.iter().all(|&(h, _)| p.has_weapon(Weapon::from_hash(h)) == Ok(true))))
        .then(move |g| {
            // Ammo stays when weapons go: each weapon's rounds set to what was saved.
            let me = g.player()?;
            let mut back = 0;
            for &(h, rounds) in &kit {
                let w = Weapon::from_hash(h);
                if me.has_weapon(w) != Ok(true) {
                    continue;
                }
                back += 1;
                if me.ammo_type(w).is_ok_and(|t| t.is_some()) {
                    let _ = me.set_ammo(w, rounds);
                }
            }
            zrox::log!("loadout: gave back {back} of {} saved weapon(s)", kit.len());
            if back == kit.len() {
                say(g, &alloc::format!("Gave back {back} saved weapons"));
            } else {
                say(g, &alloc::format!("Gave back {back} of {} saved weapons", kit.len()));
            }
            Ok(())
        })
        .start();
    Ok(())
}
// Made for Z-ROX by KLVS and the Z-ROX contributors; reuse in other mods or tools requires naming both.

fn refill(g: &Game<'_>) -> Result<()> {
    let me = g.player()?;
    let mut n = 0;
    for w in g.weapons() {
        let w = w.weapon;
        if !me.has_weapon(w).unwrap_or(false) {
            continue;
        }
        if let (Ok(most), Ok(Some(_))) = (me.max_ammo(w), me.ammo_type(w)) {
            if me.set_ammo(w, most).is_ok() {
                n += 1;
            }
        }
    }
    if let Ok(Some(w)) = me.weapon_in_hand() {
        let _ = me.fill_clip(w);
    }
    zrox::log!("loadout: refilled {n} weapon(s)");
    say(g, &alloc::format!("Refilled {n} weapons"));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pages::Rows;

    #[test]
    fn the_store_line_reads_back_and_skips_what_it_cannot_read() {
        let kit = [(0x6370_1876, 250), (0x1B06_D571, 0), (0x0000_00AB, 9999)];
        let line = format(&kit);
        assert_eq!(line, "63701876:250,1b06d571:0,000000ab:9999");
        assert_eq!(parse(&line), kit);
        assert_eq!(parse(""), []);
        assert_eq!(parse(" 63701876 : 12 , junk, :5, 0x1b06d571:7, zz:1, 63701876:99, 0:3, 12:-1"), [(0x6370_1876, 12), (0x1B06_D571, 7)]);
        let many: Vec<(u32, u32)> = (1..=MOST as u32 + 20).map(|h| (h, h)).collect();
        assert_eq!(parse(&format(&many)).len(), MOST);
        let joined: String = (1..=MOST as u32 + 20).map(|h| alloc::format!("{h:x}:1,")).collect();
        assert_eq!(parse(&joined).len(), MOST);
        assert!(KEY.starts_with(PREFIX));
    }

    #[test]
    fn the_rows_come_last_on_weapons_and_say_npc_words_only() {
        let rows = [WeaponRow::SaveWeapons, WeaponRow::GiveBack, WeaponRow::Refill, WeaponRow::RemoveAll];
        // Round 9: Fun guns is appended after them; they stay right after Teleport gun.
        let first = WeaponRow::TeleportGun.index() + 1;
        for (i, r) in rows.iter().enumerate() {
            assert_eq!(r.index(), first + i, "appended after Teleport gun: {r:?}");
            assert!(Which::of(*r).is_some());
        }
        assert_eq!(WeaponRow::ALL.iter().filter(|r| Which::of(**r).is_some()).count(), 4);
        for r in rows {
            let w = Which::of(r).unwrap();
            for t in [r.label(), w.about()] {
                let low = t.to_ascii_lowercase();
                assert!(!low.contains("people") && !low.contains("adult") && !low.contains("child"), "{t}");
                assert!(crate::textfit::lines(t) < crate::textfit::DESC_LINES || t == r.label(), "{t}");
            }
            assert!(crate::textfit::label_width(r.label()) <= crate::textfit::LABEL_PX);
        }
        for toast in ["Gave back 123 of 456 saved weapons", "No saved weapons yet: use Save my weapons first", "You carry no weapons; what was saved before is kept"] {
            assert!(crate::textfit::toast_lines(toast) <= crate::textfit::TOAST_LINES, "{toast}");
        }
    }
}
