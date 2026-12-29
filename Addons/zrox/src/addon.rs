//! C3MENU3: the Z-ROX trainer as an add-on of the layer (docs/topics/addons.md, trainer.md): linked into the title's
//! executable before it is prepared, its place in the F10 menu's Addons tab.
//!
//! It carries the mod menu, which has a key of its own in the game ([`Addon::opens`]). Off unless asked for: `VICTORY_ZROX`, `addon_zrox` in
//! `settings.ini`, or `mod_menu` there, which older versions wrote. The benchmark is apart from it (`Addons/benchmark`).

use std::path::Path;
use std::sync::Mutex;

use larp_addon::{About, Addon, Cap, Control, Icon, Info, Opens, PadKey, Press, Row, Title, Tone};
use larp_hle::modules::vinput;
use zrox_rt::config::Config;
use zrox_rt::keys::{Chord, Key, parse_binding};

/// The key older versions kept the choice under.
const OLD_KEY: &str = "mod_menu";

static INFO: Info = Info {
    id: "zrox",
    name: "Z-ROX mod menu",
    line: "Trainer: player, vehicles, weapons, money, teleport, world, camera",
    about: "The Z-ROX trainer's own menu, drawn by the game over the picture. It is made part of the game's program as it \
            starts, so its switch counts from the next start. Its hotkeys are off until you set them in its Settings.",
    icon: Icon::Wrench,
    // (Linking is not inert: its hook runs whenever the title looks at its pad cheats, and it learns outfits every 5 s.)
    on: false,
    env: Some("VICTORY_ZROX"),
    live: false,
    // (The linker checks every place it touches itself, and names what differs.)
    builds: &[],
};

/// Where it was linked in, once it was.
static LINKED: Mutex<Option<String>> = Mutex::new(None);

/// The key that opens the menu as the trainer will read it at its start; it runs a minute into the start.
static AT_START: Mutex<Option<Option<Chord>>> = Mutex::new(None);

/// That key: of the built-in settings, a `zrox.toml` beside the title's executable and what the trainer saved, the later
/// ones counting.
fn key_at_start(folder: &Path) -> Option<Chord> {
    let files = [folder.join("zrox.toml"), folder.join("mods/zrox-trainer/settings.toml")];
    let texts = files.into_iter().filter_map(|f| std::fs::read(f).ok()).map(|b| String::from_utf8_lossy(&b).into_owned());
    let keys = [crate::CONFIG.to_owned()].into_iter().chain(texts);
    keys.filter_map(|text| parse_binding(Config::parse(&text).0.get("keys.menu")?).ok()).last().flatten()
}

/// The key that opens the menu now.
fn key_now() -> Option<Chord> {
    match vinput::mod_menu_key() {
        Some(word) => Chord::from_word(word),
        None => AT_START.lock().unwrap_or_else(|e| e.into_inner()).unwrap_or(Some(Chord::new(DEFAULT_KEY))),
    }
}

/// The built-in settings' (a test holds them to it).
const DEFAULT_KEY: Key = Key::F4;

fn linked() -> Option<String> {
    LINKED.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

pub struct ZRox;

impl Addon for ZRox {
    fn info(&self) -> &'static Info {
        &INFO
    }

    fn before(&self, settings: &str, _: &Path) -> Option<bool> {
        larp_addon::switch(larp_addon::value_in(settings, OLD_KEY)?).ok().flatten()
    }

    fn link(&self, file: &[u8], title: &Title<'_>) -> Result<Option<Vec<u8>>, String> {
        let done = match crate::trainer() {
            Some(dll) => crate::link_with(file, dll, &zrox_layout::game::SUPPORTED),
            None => Err("this larp.exe was built without the trainer (its build warnings say why)".into()),
        };
        let done = done.inspect_err(|e| println!("mod menu       not linked: {e}"))?;
        let r = &done.report;
        let at = format!("{} KiB at +{:#x}, hook at +{:#x}", r.section_size >> 10, r.section_rva, r.hook_site);
        let why = larp_addon::choice(INFO.id).map_or_else(String::new, |c| c.why);
        let key = key_at_start(title.folder);
        *AT_START.lock().unwrap_or_else(|e| e.into_inner()) = Some(key);
        let key = key.map_or_else(|| "no key".into(), |k| k.to_string());
        println!("mod menu       Z-ROX trainer linked ({why}; {at}): {key}, the Xbox button or RB + D-pad left");
        *LINKED.lock().unwrap_or_else(|e| e.into_inner()) = Some(at);
        Ok(Some(done.bytes))
    }

    /// (All of it is in the title's file by now.)
    unsafe fn install(&self, _: &Title<'_>) -> Result<(), String> {
        Ok(())
    }

    fn parts(&self) -> Option<String> {
        linked().map(|at| format!("the trainer linked, {at}"))
    }

    fn status(&self) -> Option<(String, Tone)> {
        linked().map(|_| ("In the game".into(), Tone::Good))
    }

    fn opens(&self) -> Option<Opens> {
        let chord = key_now();
        let held = |c: Chord| {
            [(c.ctrl, Key::Ctrl), (c.shift, Key::Shift), (c.alt, Key::Alt)]
                .into_iter()
                .filter_map(move |(on, key)| (on && c.key != key).then_some(key.name()))
                .collect()
        };
        Some(Opens {
            key: chord.map(|c| c.key.vk()),
            with: chord.map(held).unwrap_or_default(),
            default: DEFAULT_KEY.vk(),
            pad: vec![Cap::Pad(PadKey::Rb), Cap::Pad(PadKey::Left)],
            more: "The Xbox button opens it too, unless Windows keeps that one for its Game Bar (Windows' Settings, Gaming).",
        })
    }

    /// The trainer takes it at its next step and saves it with its own settings.
    fn set_key(&self, key: u8) -> Result<(), String> {
        if linked().is_none() {
            return Err("it is not in this run".into());
        }
        if Key::from_vk(key).is_none() {
            return Err("the mod menu does not know that key".into());
        }
        if vinput::set_mod_menu_key(key) { Ok(()) } else { Err("there is no way to the trainer in this run".into()) }
    }

    fn button(&self) -> (&'static str, Option<usize>) {
        ("Open menu", Some(0))
    }

    fn rows(&self) -> Vec<(Row, About)> {
        let ready = linked().is_some();
        vec![
            (
                Row {
                    label: "Open the mod menu".into(),
                    sub: if ready { "Closes this menu and opens the trainer's".into() } else { "Not in this run".into() },
                    icon: Some(Icon::Wrench),
                    control: Control::Button("Open".into()),
                    off: !ready,
                    ..Row::default()
                },
                About {
                    title: "Open the mod menu".into(),
                    text: "Leaves this menu and opens Z-ROX's own. In it: arrows or D-pad to move, Enter or A to pick, \
                           Esc or B to go back."
                        .into(),
                    ..About::default()
                },
            ),
            (
                Row {
                    label: "Its hotkeys".into(),
                    control: Control::Text("Set in the mod menu".into(), Tone::Dim),
                    ..Row::default()
                },
                About {
                    title: "Its hotkeys".into(),
                    text: "Spawn a vehicle, give weapons, clear the wanted level and the rest have no key until you give them one in \
                           the mod menu: Settings, Key bindings. It warns when the key is one the game or the Controls tab uses."
                        .into(),
                    ..About::default()
                },
            ),
        ]
    }

    fn press(&self, row: usize, press: Press) -> Option<String> {
        if row != 0 || press != Press::Do {
            return None;
        }
        if linked().is_none() {
            return Some("Not in this run: switch it on and start the game again.".into());
        }
        if !vinput::ours() {
            return Some("Not from here with larp's own input (VICTORY_INPUT=larp): press its key in the game.".into());
        }
        vinput::open_mod_menu();
        larp_addon::close_menu();
        tracing::info!("mod menu: asked for from the settings menu");
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_old_keys_choice_counts_until_the_new_one_is_made() {
        let on = |settings: &str| {
            let (c, _) = larp_addon::look(&ZRox, settings, Path::new("."));
            (c.on, c.why)
        };
        // (Under a variable of the shell's own the file has no say.)
        if std::env::var_os("VICTORY_ZROX").is_some() {
            return;
        }
        assert_eq!(on(""), (false, "the default".into()));
        assert!(on("[mods]\nmod_menu = on\n").0);
        assert!(!on("mod_menu = perhaps\n").0);
        assert_eq!(on("mod_menu = on\n[addons]\naddon_zrox = off\n"), (false, "settings.ini addon_zrox".into()));
    }

    #[test]
    fn its_key_is_the_one_the_trainer_will_read() {
        let folder = std::env::temp_dir().join(format!("larp-zrox-key-{}", std::process::id()));
        let saved = folder.join("mods/zrox-trainer");
        std::fs::create_dir_all(&saved).unwrap();
        assert_eq!(key_at_start(&folder), Some(Chord::new(DEFAULT_KEY)), "the built-in one");
        std::fs::write(folder.join("zrox.toml"), "[keys]\nmenu = \"F8\"\n").unwrap();
        assert_eq!(key_at_start(&folder), Some(Chord::new(Key::F8)));
        std::fs::write(saved.join("settings.toml"), "# Saved\n[keys]\nmenu = \"Shift+K\"\n[mod.remember]\nhour = \"13\"\n").unwrap();
        assert_eq!(key_at_start(&folder), Some(Chord::new(Key::K).shift()), "what was saved counts last");
        std::fs::write(saved.join("settings.toml"), "[keys]\nmenu = \"none\"\n").unwrap();
        assert_eq!(key_at_start(&folder), None);
        std::fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn a_keys_word_is_the_same_on_both_sides() {
        assert_eq!((Chord::WORD_CTRL, Chord::WORD_SHIFT, Chord::WORD_ALT), (vinput::CTRL, vinput::SHIFT, vinput::ALT));
        for chord in [Chord::new(Key::F4), Chord::new(Key::K).shift().ctrl(), Chord::new(Key::Numpad0).alt()] {
            assert_eq!(Chord::from_word(chord.word()), Some(chord));
        }
        assert_eq!((Chord::from_word(0), Chord::from_word(0xFF)), (None, None));
        assert!(Key::ALL.iter().all(|&k| Key::from_vk(k.vk()) == Some(k)));
        // Not in this run: nothing is asked of a trainer that is not there.
        assert!(ZRox.set_key(Key::K.vk()).is_err());
    }

    #[test]
    fn its_page_opens_it_only_in_a_run_that_has_it() {
        let rows = ZRox.rows();
        assert!(rows[0].0.off && rows.iter().all(|(r, a)| !r.label.is_empty() && !a.text.is_empty()));
        assert!(ZRox.press(0, Press::Do).is_some_and(|t| t.starts_with("Not in this run")));
        assert_eq!(ZRox.press(1, Press::Do), None);
        assert!(!larp_addon::take_close(), "nothing to go to");
    }
}
