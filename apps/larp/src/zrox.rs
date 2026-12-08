//! (ours, C3BENCH, C3MENU) The Z-ROX trainer linked into the title's executable before it is
//! prepared, as VIctory's run does (`apps/victory/src/run.rs` `mod_menu`, `crates/victory-zrox`):
//! it carries the mod menu (drawn by the title, F4) and the benchmark's flight
//! (`zrox/mods/trainer/src/bench.rs`, docs/topics/benchmark.md).
//!
//! Whether it is linked (`larp_hle::modmenu::wanted`): `VICTORY_ZROX` (`1` on, `0` off) wins, then a
//! benchmark asked for at launch (`VICTORY_BENCH`), then `mod_menu` in larp's `settings.ini` (the
//! F10 menu's Mods page writes it), else off (docs/topics/core3-additions.md "Mod menu (C3MENU)").
//! The file is read here, before larp's settings are loaded: the link has to be made before the
//! title's image is prepared.
//!
//! The settings linked in are core 3's (`zrox.toml` beside this file): the trainer's keys moved
//! off larp's own and our key map's (F3, F7, F10 larp's; F1, F6, F8, F9 ours).

use std::path::{Path, PathBuf};

/// The trainer's settings for core 3.
const CONFIG: &str = include_str!("../zrox.toml");

/// larp's `settings.ini` for the title beside `exe` (its manifest's id), as `run.rs` places it.
fn settings_path(data_dir: &Path, exe: &Path) -> PathBuf {
    let dir = exe.parent().unwrap_or(Path::new("."));
    let manifest = std::fs::read_to_string(dir.join("MicrosoftGame.config")).unwrap_or_default();
    larp_hle::modmenu::settings_file(data_dir, larp_hle::runtime::Title::from_manifest(&manifest).id)
}

/// `original` with the trainer linked in, or `None` to map it as it is (not asked for, another
/// build of the title, a larp.exe built without the trainer: said on stdout).
pub fn link(original: &[u8], data_dir: &Path, exe: &Path) -> Option<Vec<u8>> {
    use larp_hle::modmenu;
    let var = |name: &str| std::env::var(name).ok();
    let settings = settings_path(data_dir, exe);
    let file = std::fs::read_to_string(&settings).ok().and_then(|t| modmenu::file_value(&t));
    let wanted = modmenu::wanted(var("VICTORY_ZROX").as_deref(), var("VICTORY_BENCH").as_deref(), file.as_deref());
    for problem in &wanted.problems {
        println!("mod menu       {problem}");
    }
    let why = wanted.why.clone();
    modmenu::set_wanted(wanted.clone(), file.as_deref());
    if !wanted.link {
        println!("mod menu       off ({why}): the F10 menu's Mods page, or VICTORY_ZROX=1, links the Z-ROX trainer");
        modmenu::set_link(false, why);
        return None;
    }
    let Some(dll) = victory_zrox::trainer() else {
        println!("mod menu       not linked: this larp.exe was built without the trainer (its build warnings say why)");
        modmenu::set_link(false, "this larp.exe was built without the trainer");
        return None;
    };
    let linked = victory_zrox::link_with_config(original, dll, &victory_zrox::zrox_layout::game::SUPPORTED, CONFIG);
    match linked {
        Ok(linked) => {
            let r = &linked.report;
            println!(
                "mod menu       Z-ROX trainer linked ({why}; {} KiB at +{:#x}, hook at +{:#x}): F4, the Xbox button or RB + D-pad left",
                r.section_size >> 10,
                r.section_rva,
                r.hook_site
            );
            larp_hle::bench::set_trainer_linked();
            modmenu::set_link(true, why);
            Some(linked.bytes)
        }
        Err(e) => {
            println!("mod menu       not linked: {e}");
            modmenu::set_link(false, e);
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn core_threes_settings_read_and_keep_off_larps_keys() {
        let text = victory_zrox::config_text_of(CONFIG).expect("core 3's zrox.toml reads");
        for taken in ["\"F9\"", "\"F10\""] {
            assert!(!CONFIG.lines().any(|l| !l.trim_start().starts_with('#') && l.contains(taken)), "{taken} is larp's");
        }
        assert!(text.contains("F4"), "{text}");
        // larp-hle's `modmenu::tests` checks every key against our key map and larp's keys.
    }

    #[test]
    fn the_settings_file_is_beside_the_titles_saves() {
        let exe = Path::new("E:\\no such game\\game_scarlett_master.exe");
        let id = larp_hle::runtime::Title::from_manifest("").id;
        assert_eq!(settings_path(Path::new("E:\\data"), exe), Path::new("E:\\data").join(format!("{id:08X}")).join("settings.ini"));
    }
}
