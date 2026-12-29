//! The Z-ROX mod menu in VIctory.
//!
//! `Addons/zrox/game/` holds the Z-ROX trainer's source (GPL-3.0-or-later): the runtime that runs inside the
//! title, the SDK, the game's layout tables and the trainer itself. The build script builds the
//! trainer for the title (a freestanding x86-64 Windows DLL with no imports); [`link`] links it
//! into the title's executable before the loader maps it, as Z-ROX's own patcher does into a copy
//! of the file ([`patch`]). The trainer then runs first whenever the title's cheat-input handler
//! runs, and reaches the OS only through the title's own imports, which VIctory binds as usual.
//!
//! The menu opens with its key (F4 until the player sets another), the controller's Xbox button (counted by `gameinput`, see its
//! `menu_share`) or RB + D-pad left. The layer's side, its switch and its page: [`addon`].

mod addon;
pub mod patch;
pub mod pe;

pub use addon::ZRox;
use zrox_rt::config::Config;

/// The trainer DLL this build carries: `None` when the build script could not build it (it said
/// why in a build warning; `Addons/zrox/game/README.md`).
pub fn trainer() -> Option<&'static [u8]> {
    #[cfg(zrox_trainer)]
    return Some(include_bytes!(env!("ZROX_TRAINER_PATH")));
    #[cfg(not(zrox_trainer))]
    None
}

/// The trainer's settings as linked in, its keys off larp's own and our key map's; a `zrox.toml`
/// next to the title's executable overrides them.
pub const CONFIG: &str = include_str!("../zrox.toml");

/// An executable with the trainer linked in.
pub struct Linked {
    pub bytes: Vec<u8>,
    pub report: patch::Report,
}

/// `exe` with the trainer and its settings linked in, or why not (another build of the title, an
/// executable that already carries Z-ROX, a larp.exe built without the trainer).
pub fn link(exe: &[u8]) -> Result<Linked, String> {
    let dll = trainer().ok_or(
        "this larp.exe was built without the trainer (its build warnings say why; Addons/zrox/game/README.md)",
    )?;
    link_with(exe, dll, &zrox_layout::game::SUPPORTED)
}

/// [`link`] with another DLL and build description (tests).
pub fn link_with(exe: &[u8], dll: &[u8], build: &zrox_layout::Build) -> Result<Linked, String> {
    let config = config_text()?;
    let inputs = [patch::ModInput {
        name: "zrox-trainer".into(),
        dll,
        config,
    }];
    let (bytes, report) = patch::patch_mods(exe, &inputs, build).map_err(|e| e.0)?;
    Ok(Linked { bytes, report })
}

/// [`CONFIG`], checked and normalized as the patcher embeds it.
pub fn config_text() -> Result<String, String> {
    let (cfg, problems) = Config::parse(CONFIG);
    if let Some(p) = problems.first() {
        return Err(format!("built-in settings: {p}"));
    }
    patch::config_text(&cfg).map_err(|e| e.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_built_in_settings_are_valid() {
        let text = config_text().unwrap();
        assert!(text.contains("F4"), "{text}");
        for taken in ["\"F9\"", "\"F10\"", "\"F8\""] {
            assert!(!text.contains(taken), "{taken} is larp's or an add-on's: {text}");
        }
        // larp-hle's `settings::menu_tests` checks every key against our key map.
    }
}
