//! C3MENU3: the keys that open the add-ons' own menus ([`larp_addon::Opens`]; docs/topics/addons.md "Keys"): shown
//! alike for every add-on, in the list as caps, on its page and in the Controls tab as a row that takes another key.

use larp_addon::{Addon, Opens, Run};
use larp_controls::bindings;
use larp_controls::config::key_name;
use larp_ui::menu::{About, Cap, Control, Device, Row, Tone};

/// An add-on in this run that has a menu of its own.
pub(super) struct Opener {
    /// Its place in `larp_addon::all`.
    pub(super) at: usize,
    pub(super) addon: &'static dyn Addon,
    pub(super) opens: Opens,
}

impl Opener {
    pub(super) fn name(&self) -> &'static str {
        self.addon.info().name
    }

    fn caps(&self) -> Vec<Cap> {
        let Some(key) = self.opens.key else { return Vec::new() };
        let held = self.opens.with.iter().map(|&k| k.to_owned());
        held.chain([key_name(key.into())]).map(Cap::Key).collect()
    }

    /// What opens it with `device`, for the list.
    pub(super) fn shown(&self, device: Device) -> Vec<Cap> {
        if device == Device::Keyboard { self.caps() } else { self.opens.pad.clone() }
    }

    /// The same in words: "F4, or RB + D-pad left".
    pub(super) fn words(&self) -> String {
        match (said(&self.caps()), said(&self.opens.pad)) {
            (key, pad) if pad.is_empty() => key,
            (key, pad) if key.is_empty() => pad,
            (key, pad) => format!("{key}, or {pad}"),
        }
    }

    pub(super) fn row(&self, label: &str, waiting: bool) -> Row {
        Row { label: label.into(), control: Control::Keys { caps: self.caps(), waiting }, ..Row::default() }
    }

    pub(super) fn about(&self) -> About {
        let mut facts = vec![("Default".into(), key_name(self.opens.default.into()), Tone::Plain)];
        if !self.opens.pad.is_empty() {
            facts.push(("On a controller".into(), said(&self.opens.pad), Tone::Plain));
        }
        facts.push(("Takes effect".into(), "at once".into(), Tone::Good));
        let use_of = |key: u8| function_on(key).map(|what| format!("{} is also {what}: give one of them another key.", key_name(key.into())));
        About {
            title: format!("Opens {}", self.name()),
            text: format!("Pick the row, then press the new key. Esc or the pad's B keeps the old one. {}", self.opens.more).trim_end().into(),
            facts,
            warning: self.opens.key.filter(|_| self.opens.with.is_empty()).and_then(use_of),
        }
    }
}

fn said(caps: &[Cap]) -> String {
    let word = |c: &Cap| match c {
        Cap::Key(name) => name.clone(),
        Cap::Pad(key) => key.name().into(),
    };
    caps.iter().map(word).collect::<Vec<_>>().join(" + ")
}

/// Every one of them now. Their own code: with none of the menu's locks held.
pub(super) fn look() -> Vec<Opener> {
    let running = larp_addon::all().into_iter().enumerate().filter(|(_, (_, c))| c.running && c.run == Run::In);
    let found = running.filter_map(|(at, (addon, _))| {
        let opens = larp_addon::guarded(addon, "its key", || addon.opens()).flatten()?;
        Some(Opener { at, addon, opens })
    });
    found.collect()
}

/// What a key does in the game by the Controls tab: `"Interact" (on foot)`.
fn function_on(key: u8) -> Option<String> {
    let (_, uses) = bindings::used().into_iter().find(|(k, _)| *k == u16::from(key))?;
    let (what, group) = uses.into_iter().next()?;
    Some(format!("\"{what}\" ({})", bindings::GROUP_TITLES[group].to_lowercase()))
}

/// The add-on whose menu `key` opens.
pub(super) fn opened_by(key: u8, openers: &[Opener]) -> Option<&Opener> {
    openers.iter().find(|o| o.opens.key == Some(key))
}

/// Why `key` cannot open the menu of the add-on at `at`, if it cannot.
pub(super) fn taken(key: u8, at: usize, openers: &[Opener]) -> Option<String> {
    let name = key_name(key.into());
    // The mouse's buttons; Backspace, Enter, Shift, Ctrl, Alt, Caps Lock, Space, Delete; the Windows and menu keys.
    if matches!(key, 0..=0x07 | 0x08 | 0x0D | 0x10..=0x12 | 0x14 | 0x20 | 0x2E | 0x5B..=0x5D | 0xA0..=0xA5) {
        return Some(format!("{name} cannot open a menu"));
    }
    if bindings::reserved(key.into()) {
        return Some(format!("{name} is larp's own"));
    }
    if let Some(other) = opened_by(key, openers).filter(|o| o.at != at) {
        return Some(format!("{name} opens {}", other.name()));
    }
    function_on(key).map(|what| format!("{name} is {what}"))
}
