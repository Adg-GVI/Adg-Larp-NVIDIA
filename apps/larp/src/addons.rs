//! C3MENU3: the add-ons of `Addons/`, named once (docs/topics/addons.md). Everything else about one, its switch, its
//! place in the F10 menu and what it puts into the title, is its own ([`larp_addon::Addon`]); the run calls [`start`]
//! before the title's file is prepared and [`install`] once it is mapped.

use std::path::{Path, PathBuf};

use larp_addon::{Addon, Title};

/// In this order they are put in and shown. A new one goes here and in `Cargo.toml`, nowhere else. The benchmark comes
/// after the mod menu: its hook stands in front of that one's. Those under one heading stand together.
static ADDONS: &[&dyn Addon] = &[
    &victory_zrox::ZRox,
    &larp_spotify::Spotify,
    &larp_keep_station::KeepStation, // C3LIGHT
    &larp_fpv::FirstPerson,
    &benchmark::Benchmark,
    #[cfg(feature = "dev")] // C3LIVE: no other build has it.
    &larp_live::Live,
    &larp_owned::ULTIMATE,
    &larp_owned::VINTAGE,
    &larp_owned::GTA_PLUS,
];

/// The title's folder in the data folder (`settings.ini`, the saves), by the id in the manifest beside `exe`.
fn title_data(data_dir: &Path, exe: &Path) -> PathBuf {
    let dir = exe.parent().unwrap_or(Path::new("."));
    let manifest = std::fs::read_to_string(dir.join("MicrosoftGame.config")).unwrap_or_default();
    data_dir.join(format!("{:08X}", larp_hle::runtime::Title::from_manifest(&manifest).id))
}

/// Decides each one's switch and links in what must be part of the title's file: `original` as it is then, `None`: as it
/// was. The build is known by `hash`, the file's own.
pub(crate) fn start(original: &[u8], hash: &str, cfg: &larp_core::Config, exe: &Path) -> Option<Vec<u8>> {
    let title_data = title_data(&cfg.data_dir, exe);
    let settings = std::fs::read_to_string(title_data.join("settings.ini")).unwrap_or_default();
    larp_addon::start(ADDONS, &settings, &cfg.data_dir);
    let folder = exe.parent().unwrap_or(Path::new("."));
    larp_addon::link(original, &Title { hash, base: 0, len: 0, folder, data: &cfg.data_dir, title_data: &title_data, cache: &cfg.cache_dir })
}

/// Puts them into the mapped title, after every hook of larp's own.
///
/// # Safety
/// The title is mapped at `base`, `len` bytes of it, and none of its code runs yet.
pub(crate) unsafe fn install(hash: &str, base: usize, len: usize, cfg: &larp_core::Config, exe: &Path) {
    let title_data = title_data(&cfg.data_dir, exe);
    let folder = exe.parent().unwrap_or(Path::new("."));
    // SAFETY: the caller's promise.
    unsafe { larp_addon::install(&Title { hash, base, len, folder, data: &cfg.data_dir, title_data: &title_data, cache: &cfg.cache_dir }) };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_settings_file_is_beside_the_titles_saves() {
        let exe = Path::new("E:\\no such game\\game_scarlett_master.exe");
        let id = larp_hle::runtime::Title::from_manifest("").id;
        let file = title_data(Path::new("E:\\data"), exe).join("settings.ini");
        assert_eq!(file, Path::new("E:\\data").join(format!("{id:08X}")).join("settings.ini"));
        assert_eq!(file, larp_addon::settings_file(Path::new("E:\\data"), id));
    }

    /// Each has a folder and a README of its own, words for the menu, and a key and variable no other has.
    #[test]
    fn every_addon_is_whole_and_itself() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let (mut keys, mut vars, mut folders, mut sections) = (Vec::new(), Vec::new(), Vec::new(), vec![""]);
        for addon in ADDONS {
            let i = addon.info();
            let folder = root.join("Addons").join(addon.folder());
            for file in ["Cargo.toml", "README.md", "src/lib.rs"] {
                assert!(folder.join(file).is_file(), "{}: no {file}", i.id);
            }
            assert!(i.id.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-'), "{}", i.id);
            assert!(!i.name.is_empty() && !i.about.is_empty(), "{}", i.id);
            assert!(!i.line.is_empty() && i.line.len() <= 80 && !i.line.ends_with('.'), "{}: {}", i.id, i.line);
            assert!(!keys.contains(&i.key()), "{}", i.key());
            assert!(i.env.is_none_or(|v| !vars.contains(&v)), "{:?}", i.env);
            keys.push(i.key());
            vars.extend(i.env);
            if !folders.contains(&addon.folder()) {
                folders.push(addon.folder());
            }
            if sections.last() != Some(&addon.section()) {
                assert!(!sections.contains(&addon.section()), "{}: its heading stands twice", i.id);
                sections.push(addon.section());
            }
        }
        let there = std::fs::read_dir(root.join("Addons")).unwrap().flatten().filter(|e| e.path().join("Cargo.toml").is_file());
        assert_eq!(there.count(), folders.len() + usize::from(!cfg!(feature = "dev")), "a folder that is not in the list");
        let at = |id| ADDONS.iter().position(|a| a.info().id == id).unwrap();
        assert!(at("zrox") < at("benchmark"), "the benchmark's hook goes in after the mod menu's");
    }

    /// C3LIVE: what tests and debugs the game is in the list of a dev build and of no other.
    #[test]
    fn the_live_line_is_a_dev_builds_alone() {
        assert_eq!(ADDONS.iter().any(|a| a.info().id == "live"), cfg!(feature = "dev"));
    }

    /// The build the add-ons are made for is the one larp's own hooks know.
    /// The keys that open their menus, as they come: each a key of its own, on nothing the Controls tab has.
    #[test]
    fn no_two_menus_open_with_one_key() {
        let mut keys = Vec::new();
        for addon in ADDONS {
            let Some(opens) = addon.opens() else { continue };
            let (key, name) = (u16::from(opens.default), addon.info().name);
            assert!(!larp_controls::bindings::reserved(key), "{name}");
            assert!(!larp_controls::bindings::used().iter().any(|(k, _)| *k == key), "{name}");
            assert!(!keys.contains(&key) && !opens.pad.is_empty(), "{name}");
            keys.push(key);
        }
        assert_eq!(keys.len(), 2);
    }

    #[test]
    fn the_build_is_the_same_everywhere() {
        assert_eq!(larp_addon::BUILD_1_0_2_1, larp_hle::mouselook::BUILD);
    }
}
