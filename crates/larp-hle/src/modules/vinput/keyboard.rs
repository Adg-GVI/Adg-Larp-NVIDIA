//! The keyboard and mouse on core 3: `larp-controls` (from truekeys) put in the title, told which
//! device is played with, and asked which keys it has (docs/topics/controls.md, "Keyboard and
//! mouse"). What it does with the keys is its own; nothing here makes a pad of them.

use std::path::Path;
use std::sync::OnceLock;
use std::time::{Duration, Instant};

use larp_controls::bindings;

use super::glue;

/// Puts the keyboard, the mouse and the prompts' icons in the title at `base`, before it runs.
pub(super) fn install(base: usize) {
    let data = glue::settings::data_dir().unwrap_or_default();
    let exe = crate::runtime::image_path(base);
    let game = exe.as_deref().and_then(Path::parent).filter(|_| {
        let wanted = glyphs_wanted(std::env::var("VICTORY_KEY_GLYPHS").ok().as_deref());
        if !wanted {
            tracing::info!("prompts: the title's own button icons (VICTORY_KEY_GLYPHS)");
        }
        wanted
    });
    // The title asks for its icons as its start screen comes up.
    larp_controls::on_icons_asked(glue::menu::open_at_start);
    // SAFETY: the title's image, mapped and not running yet (`super::install`).
    unsafe { larp_controls::install(base, &data, game) };
}

/// Whether the prompts get icons of ours (`VICTORY_KEY_GLYPHS`; off: the title's own).
fn glyphs_wanted(value: Option<&str>) -> bool {
    !value.is_some_and(|v| matches!(v.trim().to_ascii_lowercase().as_str(), "0" | "off" | "no"))
}

/// Whether a pad's buttons are the DualShock 4's in the prompts: `VICTORY_PAD_GLYPHS` (`xbox`,
/// `ds4`), else whether a Sony pad has been seen (`gameinput::sony`).
pub(super) fn ds4(sony_seen: bool) -> bool {
    static WANTED: OnceLock<Option<bool>> = OnceLock::new();
    WANTED.get_or_init(|| pad_glyphs(&std::env::var("VICTORY_PAD_GLYPHS").unwrap_or_default())).unwrap_or(sony_seen)
}

fn pad_glyphs(value: &str) -> Option<bool> {
    match value.trim().to_ascii_lowercase().as_str() {
        "ds4" | "dualshock" | "ps4" | "ps" | "playstation" => Some(true),
        "xbox" => Some(false),
        _ => None,
    }
}

/// Movement of the mouse that takes the prompts back from a pad: so many counts within
/// [`MOVED_IN`]. A desk that shakes while the pad is played does not.
const MOVED: u32 = 40;
const MOVED_IN: Duration = Duration::from_millis(250);

/// Which device is played with: the one used last (C3PADSWITCH).
#[derive(Default)]
pub(super) struct InUse {
    keys_at: Option<Instant>,
    pad_at: Option<Instant>,
    /// The mouse's movement counted since.
    moved: Option<(Instant, u32)>,
    /// A pad is played with.
    pad: bool,
    /// Changes from the keys to a pad, for the log (every 30 s).
    to_pad: u64,
    logged_at: Option<Instant>,
}

impl InUse {
    /// A pad was used ([`super::gameinput`] says what counts).
    pub(super) fn pad_used(&mut self, now: Instant) {
        self.pad_at = Some(now);
    }

    /// One poll: whether a key is down, and what the mouse did (`larp_controls::mouse::take_used`).
    /// True while a pad is played with.
    pub(super) fn step(&mut self, key: bool, (moved, pressed): (u32, bool), now: Instant) -> bool {
        let all = match self.moved {
            Some((since, n)) if now.duration_since(since) < MOVED_IN => (since, n + moved),
            _ => (now, moved),
        };
        self.moved = (all.1 > 0).then_some(all);
        if key || pressed || all.1 >= MOVED {
            self.keys_at = Some(now);
        }
        self.pad = match (self.keys_at, self.pad_at) {
            (_, None) => false,
            (None, Some(_)) => true,
            (Some(k), Some(p)) => p > k,
        };
        self.pad
    }

    /// Says a change of device, the first twenty one by one, and counts them every 30 s.
    pub(super) fn log(&mut self, was: bool, cause: Option<&(usize, String)>, now: Instant) {
        if self.pad && !was {
            self.to_pad += 1;
            if self.to_pad <= 20 {
                let (slot, cause) = cause.map_or((0, "unknown"), |(s, c)| (*s, c.as_str()));
                tracing::info!(slot, cause, "input: a pad took over from the keys");
            }
        } else if was && !self.pad {
            tracing::debug!("input: the keyboard and mouse took over from the pad");
        }
        let since = *self.logged_at.get_or_insert(now);
        if now.duration_since(since) >= Duration::from_secs(30) {
            self.logged_at = Some(now);
            tracing::info!(to_pad = std::mem::take(&mut self.to_pad), "input (30 s): switches from the keys to a pad (C3PADSWITCH)");
        }
    }
}

/// The key of the title's "accept" (None: it is on the mouse).
pub(super) fn accept_key() -> Option<u8> {
    u8::try_from(bindings::accept_key()).ok().filter(|&vk| vk >= 0x08)
}

/// larp's own keys, taken whatever the bindings say.
const LARPS_KEYS: [(u8, &str); 5] = [
    (0x70, "the settings menu (F10)"),
    (0x72, "larp's stats"),
    (0x75, "the settings menu (F10)"),
    (0x76, "larp's frame capture"),
    (0x79, "the settings menu (F10)"),
];

/// Every key and mouse button in use with what it does in the game, larp's own first in their
/// lines: the trainer's Key bindings page warns with this before it takes one (`gameinput`
/// `publish_keys`, again whenever they change). The other add-ons' keys are among them (C3MENU3).
pub(super) fn taken_keys() -> Vec<(u8, String)> {
    let mut out: Vec<(u8, String)> = Vec::new();
    for (key, uses) in bindings::used() {
        // The wheel and the go-between keys have no virtual key of a keyboard.
        let Ok(vk) = u8::try_from(key) else { continue };
        let uses: Vec<String> = uses
            .into_iter()
            .map(|(what, group)| if group == 0 { what } else { format!("{what} ({})", bindings::GROUP_TITLES[group].to_lowercase()) })
            .collect();
        out.push((vk, uses.join("; ")));
    }
    let larps = LARPS_KEYS.map(|(vk, what)| (vk, what.to_owned()));
    // (Its own key the trainer knows.)
    let others = larp_addon::all().into_iter().filter(|(a, c)| c.running && a.info().id != "zrox");
    let menus = others.filter_map(|(a, _)| {
        let key = larp_addon::guarded(a, "its key", || a.opens()).flatten()?.key?;
        Some((key, format!("the menu of {}", a.info().name)))
    });
    for (vk, what) in larps.into_iter().chain(menus) {
        match out.iter_mut().find(|(k, _)| *k == vk) {
            Some((_, text)) => *text = format!("{what}; {text}"),
            None => out.push((vk, what)),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_glyph_switches() {
        for on in [None, Some(""), Some("1"), Some("solid")] {
            assert!(glyphs_wanted(on), "{on:?}");
        }
        for off in ["0", "off", " OFF ", "no"] {
            assert!(!glyphs_wanted(Some(off)), "{off}");
        }
        assert_eq!(pad_glyphs("DS4"), Some(true));
        assert_eq!(pad_glyphs("PlayStation "), Some(true));
        assert_eq!(pad_glyphs("xbox"), Some(false));
        assert_eq!(pad_glyphs("auto"), None);
    }

    #[test]
    fn the_device_used_last_is_played_with() {
        let start = Instant::now();
        let at = |ms: u64| start + Duration::from_millis(ms);
        let mut d = InUse::default();
        assert!(!d.step(false, (0, false), at(0)), "the keyboard to begin with");
        d.pad_used(at(10));
        assert!(d.step(false, (0, false), at(10)));
        // The mouse trembles, a count now and then: still the pad.
        for t in 0..500 {
            assert!(d.step(false, (u32::from(t % 8 == 0), false), at(20 + 4 * t)));
        }
        // A push of the mouse, a key, a click: the keyboard and mouse.
        assert!(!(0..10).map(|t| d.step(false, (8, false), at(3000 + 4 * t))).last().unwrap());
        d.pad_used(at(4000));
        assert!(d.step(false, (0, false), at(4000)));
        assert!(!d.step(true, (0, false), at(4010)));
        d.pad_used(at(4020));
        assert!(d.step(false, (0, false), at(4020)));
        assert!(!d.step(false, (0, true), at(4030)));
    }

    #[test]
    fn the_keys_say_what_they_do_in_the_game() {
        let keys = taken_keys();
        let of = |vk: u8| keys.iter().find(|(k, _)| *k == vk).map_or("", |(_, w)| w.as_str());
        assert!(of(b'F').contains("(on foot)"), "{keys:?}");
        assert!(of(0x79).starts_with("the settings menu"), "{keys:?}");
        assert!(keys.iter().all(|(_, w)| !w.is_empty() && !w.contains('\n')), "{keys:?}");
        // None of larp's keys does anything in the game by default.
        assert!(LARPS_KEYS.iter().all(|(vk, what)| of(*vk) == *what), "{keys:?}");
    }
}
