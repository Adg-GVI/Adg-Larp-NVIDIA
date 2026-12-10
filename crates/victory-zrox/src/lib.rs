//! The Z-ROX mod menu in VIctory.
//!
//! `mods/zrox/` holds the Z-ROX trainer's source (GPL-3.0-or-later): the runtime that runs inside the
//! title, the SDK, the game's layout tables and the trainer itself. The build script builds the
//! trainer for the title (a freestanding x86-64 Windows DLL with no imports); [`link`] links it
//! into the title's executable before the loader maps it, as Z-ROX's own patcher does into a copy
//! of the file ([`patch`]). The trainer then runs first whenever the title's cheat-input handler
//! runs, and reaches the OS only through the title's own imports, which VIctory binds as usual.
//!
//! The menu opens with F4, the controller's Xbox button (counted by `gameinput`, see its
//! `menu_share`) or RB + D-pad left. `VICTORY_ZROX=0` leaves the title as it is.

pub mod patch;
pub mod pe;

use zrox_rt::config::Config;

/// The trainer DLL this build carries: `None` when the build script could not build it (it said
/// why in a build warning; `mods/zrox/README.md`).
pub fn trainer() -> Option<&'static [u8]> {
    #[cfg(zrox_trainer)]
    return Some(include_bytes!(env!("ZROX_TRAINER_PATH")));
    #[cfg(not(zrox_trainer))]
    None
}

/// The trainer's settings as linked in; a `zrox.toml` next to the title's executable overrides
/// them.
pub const CONFIG: &str = include_str!("../zrox.toml");

/// Whether to link the menu into the title: on unless `VICTORY_ZROX=0`.
pub fn on() -> bool {
    on_for(
        std::env::var_os("VICTORY_ZROX")
            .as_deref()
            .and_then(|v| v.to_str()),
    )
}

fn on_for(value: Option<&str>) -> bool {
    value.is_none_or(|v| v.trim() != "0")
}

/// An executable with the trainer linked in.
pub struct Linked {
    pub bytes: Vec<u8>,
    pub report: patch::Report,
}

/// `exe` with the trainer and its settings linked in, or why not (another build of the title, an
/// executable that already carries Z-ROX, a victory.exe built without the trainer).
pub fn link(exe: &[u8]) -> Result<Linked, String> {
    let dll = trainer().ok_or(
        "this victory.exe was built without the trainer (its build warnings say why; mods/zrox/README.md)",
    )?;
    link_with(exe, dll, &zrox_layout::game::SUPPORTED)
}

/// [`link`] with another DLL and build description (tests).
pub fn link_with(exe: &[u8], dll: &[u8], build: &zrox_layout::Build) -> Result<Linked, String> {
    link_with_config(exe, dll, build, CONFIG)
}

/// The game's layout tables (core 3's link names the supported build through this).
pub use zrox_layout;

/// [`link_with`] with other settings (`zrox.toml` text): core 3's, whose keys keep off larp's
/// (`core3/apps/larp/zrox.toml`).
pub fn link_with_config(exe: &[u8], dll: &[u8], build: &zrox_layout::Build, settings: &str) -> Result<Linked, String> {
    let config = config_text_of(settings)?;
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
    config_text_of(CONFIG)
}

/// `settings` (`zrox.toml` text), checked and normalized as the patcher embeds it.
pub fn config_text_of(settings: &str) -> Result<String, String> {
    let (cfg, problems) = Config::parse(settings);
    if let Some(p) = problems.first() {
        return Err(format!("built-in settings: {p}"));
    }
    patch::config_text(&cfg).map_err(|e| e.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn on_unless_zero() {
        assert!(on_for(None));
        assert!(on_for(Some("1")));
        assert!(!on_for(Some("0")));
        assert!(!on_for(Some(" 0 ")));
    }

    #[test]
    fn the_built_in_settings_are_valid() {
        let text = config_text().unwrap();
        assert!(text.contains("F4"), "{text}");
        // Kept off the keys VIctory's keyboard-and-mouse play uses itself.
        assert!(
            !text.contains("\"F8\"") && !text.contains("\"F9\""),
            "{text}"
        );
    }
}
