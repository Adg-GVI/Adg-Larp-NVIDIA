//! C3MENU, C3MENU3: the Controls tab: every function's key per group and the mouse's settings
//! (`larp_controls::bindings`, docs/topics/controls.md "Keyboard and mouse"). They count at once and are kept in
//! `controls.txt`; nothing here waits for Apply.

use larp_controls::bindings;
use larp_controls::config::key_name;
use larp_addon::Addon;
use larp_ui::menu::{About, Cap, Control, Row, Tone};

use super::Item;
use super::openers::{self, Opener};

/// Whether the page's keys are in use (larp's own input has none of them).
pub(super) fn have_keys() -> bool {
    crate::modules::vinput::ours()
}

pub(super) fn items(openers: &[Opener]) -> Vec<Item> {
    if !have_keys() {
        return vec![Item::Told];
    }
    let functions = (0..bindings::GROUP_TITLES.len())
        .flat_map(|g| (0..bindings::functions(g).len()).map(move |at| Item::Function(g, at)));
    let mouse = (0..bindings::mouse_settings().len()).map(Item::Mouse);
    let menus = openers.iter().map(|o| Item::Opens(o.at));
    functions.chain(menus).chain(mouse).chain([Item::ResetKeys]).collect()
}

/// The page's rows, each with its heading.
pub(super) fn rows(capture: Option<&Capture>, openers: &[Opener]) -> Vec<(&'static str, Row)> {
    if !have_keys() {
        let row = Row { label: "These keys are not in use".into(), control: told("VICTORY_INPUT=larp"), ..Row::default() };
        return vec![("Keys", row)];
    }
    let mut rows = Vec::new();
    for (g, title) in bindings::GROUP_TITLES.into_iter().enumerate() {
        for (at, f) in bindings::functions(g).into_iter().enumerate() {
            let waiting = capture.is_some_and(|c| c.of == Of::Function(g, at));
            let control = Control::Keys { caps: vec![Cap::Key(key_name(f.key))], waiting };
            rows.push((title, Row { label: f.name, control, ..Row::default() }));
        }
    }
    for o in openers {
        rows.push(("The add-ons' menus", o.row(o.name(), waits(capture, o.at))));
    }
    for (at, (name, value)) in bindings::mouse_settings().into_iter().enumerate() {
        rows.push(("Mouse", Row { label: name.into(), control: control(at, value), ..Row::default() }));
    }
    let reset = Control::Button("Reset".into());
    rows.push(("Defaults", Row { label: "Reset keys and mouse".into(), control: reset, ..Row::default() }));
    rows
}

/// Whether `capture` waits for the key that opens the add-on at `at`.
pub(super) fn waits(capture: Option<&Capture>, at: usize) -> bool {
    capture.is_some_and(|c| c.of == Of::Opens(at))
}

fn told(text: &str) -> Control {
    Control::Text(text.into(), Tone::Dim)
}

/// Whether mouse setting `at` is off or on.
fn is_switch(at: usize) -> bool {
    bindings::mouse_values(at) == ["off", "on"]
}

/// Where `value` stands among mouse setting `at`'s: a number between two of them (the file has it) at the one below.
fn place(at: usize, value: &str) -> usize {
    let values = bindings::mouse_values(at);
    let number = |v: &str| v.parse::<f32>().ok();
    values.iter().position(|v| *v == value).unwrap_or_else(|| {
        let v = number(value).unwrap_or(0.0);
        values.iter().rposition(|x| number(x).is_some_and(|x| x <= v)).unwrap_or(0)
    })
}

fn control(at: usize, value: String) -> Control {
    let values = bindings::mouse_values(at);
    let set = place(at, &value);
    match values.len() {
        2 if is_switch(at) => Control::Switch(set == 1),
        // A choice among a few, or along the numbers.
        n @ 0..=5 => Control::Choice { text: value, at: set, count: n },
        n => Control::Slider { text: value, share: set as f32 / (n - 1) as f32 },
    }
}

/// Mouse setting `at`'s values and the one it has; `None` for a switch, which has no list.
pub(super) fn mouse_values(at: usize) -> Option<(Vec<String>, usize)> {
    let (_, value) = bindings::mouse_settings().into_iter().nth(at).filter(|_| !is_switch(at))?;
    Some((bindings::mouse_values(at).iter().map(|v| (*v).to_owned()).collect(), place(at, &value)))
}

/// Mouse setting `at` a step back or on.
pub(super) fn turn_mouse(at: usize, back: bool) -> Result<String, String> {
    if is_switch(at) { set_mouse(at, usize::from(!back)) } else { said(at, bindings::change_mouse(at, back)) }
}

/// The switch of mouse setting `at` over; `None` for one that is none.
pub(super) fn flip_mouse(at: usize) -> Option<Result<String, String>> {
    is_switch(at).then(|| said(at, bindings::change_mouse(at, false)))
}

/// Mouse setting `at` on value `to` of its list.
pub(super) fn set_mouse(at: usize, to: usize) -> Result<String, String> {
    said(at, bindings::set_mouse(at, to))
}

fn said(at: usize, done: Result<String, String>) -> Result<String, String> {
    let settings = bindings::mouse_settings();
    let name = settings.get(at).map_or("", |m| m.0);
    done.map(|value| format!("{name}: {value}.")).map_err(|e| format!("{name}: not changed ({e})."))
}

/// Every key and the mouse back to the defaults.
pub(super) fn reset() -> Result<String, String> {
    match bindings::reset() {
        Ok(()) => Ok("Keys and mouse are back to their defaults (the old controls.txt is controls.bak).".into()),
        Err(e) => Err(format!("Not reset: {e}")),
    }
}

/// What the picked row is.
pub(super) fn about(item: Item) -> About {
    let text = |text: &str| About { text: text.into(), ..About::default() };
    match item {
        Item::Function(group, at) => {
            let f = bindings::functions(group).into_iter().nth(at);
            let default = f.map_or_else(String::new, |f| key_name(f.default));
            About {
                facts: vec![("Default".into(), default, Tone::Plain), at_once()],
                ..text("Pick the row, then press the new key or mouse button. Esc or the pad's B keeps the old one.")
            }
        }
        Item::Mouse(_) => About { facts: vec![at_once()], ..text("How the mouse moves the view and the pointer.") },
        Item::ResetKeys => text("Every key and every mouse setting goes back to its default. The old file is kept as controls.bak."),
        _ => text("The game is played with larp's own input (VICTORY_INPUT=larp). Its keys are in its bindings.ini."),
    }
}

fn at_once() -> (String, String, Tone) {
    ("Takes effect".into(), "at once, kept in controls.txt".into(), Tone::Good)
}

/// What a key is asked for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Of {
    /// A function: its group and place in it.
    Function(usize, usize),
    /// The menu of the add-on at this place in `larp_addon::all`.
    Opens(usize),
}

/// How a wait for a key ended.
pub(super) enum Done {
    Told(String, Tone),
    /// This add-on is to open with this key.
    Key(&'static dyn Addon, u8),
}

/// Waiting for a key.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Capture {
    of: Of,
    /// What was down at the first look (the Enter that asked): it binds nothing until let go.
    held: Option<Vec<u8>>,
}

/// What a capture's poll gives.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Got {
    Waiting,
    Cancelled,
    /// F10: the menu's key.
    Refused(u8),
    Key(u8),
}

const VK_ESCAPE: u8 = 0x1B;
const VK_F10: u8 = 0x79;

impl Capture {
    pub(crate) fn new(of: Of) -> Capture {
        Capture { of, held: None }
    }

    /// The keys down now (virtual keys, mouse buttons among them) and the pad's B.
    pub(crate) fn look(&mut self, down: &[u8], cancel: bool) -> Got {
        let Some(held) = self.held.as_mut() else {
            self.held = Some(down.to_vec());
            return if cancel { Got::Cancelled } else { Got::Waiting };
        };
        held.retain(|k| down.contains(k));
        match down.iter().copied().find(|k| !held.contains(k)) {
            Some(VK_ESCAPE) => Got::Cancelled,
            Some(VK_F10) => Got::Refused(VK_F10),
            Some(k) => Got::Key(k),
            None if cancel => Got::Cancelled,
            None => Got::Waiting,
        }
    }

    /// A poll: once it is over, what came of it. A function's key is bound by then, an add-on's only looked at: it is
    /// the add-on's to take.
    pub(super) fn step(&mut self, down: &[u8], cancel: bool, openers: &[Opener]) -> Option<Done> {
        let got = self.look(down, cancel);
        let opener = |at| openers.iter().find(|o| o.at == at);
        let name = match self.of {
            Of::Function(group, at) => bindings::functions(group).into_iter().nth(at).map_or_else(String::new, |f| f.name),
            Of::Opens(at) => opener(at).map_or("", Opener::name).into(),
        };
        let refused = |why: String| Done::Told(format!("{name}: not changed ({why})."), Tone::Bad);
        Some(match got {
            Got::Waiting => return None,
            Got::Cancelled => Done::Told(format!("{name}: not changed."), Tone::Dim),
            Got::Refused(_) => refused("F10 opens this menu".into()),
            Got::Key(vk) => match self.of {
                Of::Function(group, at) => match openers::opened_by(vk, openers) {
                    Some(o) => refused(format!("{} opens {}", key_name(vk.into()), o.name())),
                    None => match bindings::bind(group, at, vk.into()) {
                        Ok(note) => Done::Told(format!("{name}: {note}."), Tone::Good),
                        Err(e) => refused(e),
                    },
                },
                Of::Opens(at) => match (openers::taken(vk, at, openers), opener(at)) {
                    (None, Some(o)) => Done::Key(o.addon, vk),
                    (why, _) => refused(why.unwrap_or_else(|| "it is not in this run".into())),
                },
            },
        })
    }
}
