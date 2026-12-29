//! The F10 menu as it is drawn (docs/topics/ui.md "The menu"): `larp_hle::settings::menu` says what stands on it
//! ([`View`]), [`Scene::draw`] draws it and says where the mouse finds what ([`Hit`]). [`side`] is a menu of the same
//! parts at the side of the picture.

use crate::draw::Rect;
use crate::icon::Icon;
use crate::{Color, Draw};

mod emblem;
mod look;
pub mod side;
#[cfg(all(test, windows))]
mod tests;

/// What the player holds: which keys the bar and the hints show.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Device {
    #[default]
    Keyboard,
    Xbox,
    PlayStation,
}

/// A key or button drawn as a cap.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Cap {
    /// A keyboard's key by its name ("F", "Esc", "Tab", "←").
    Key(String),
    /// A pad's button; the scene draws the Xbox letter or the PlayStation sign by the [`Device`].
    Pad(PadKey),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PadKey {
    A,
    B,
    X,
    Y,
    Lb,
    Rb,
    Lt,
    Rt,
    View,
    Menu,
    /// The sticks pressed.
    Ls,
    Rs,
    LeftRight,
    UpDown,
    /// One way of the d-pad.
    Up,
    Down,
    Left,
    Right,
}

impl PadKey {
    /// What it is called in a sentence.
    pub fn name(self) -> &'static str {
        match self {
            PadKey::A => "A",
            PadKey::B => "B",
            PadKey::X => "X",
            PadKey::Y => "Y",
            PadKey::Lb => "LB",
            PadKey::Rb => "RB",
            PadKey::Lt => "LT",
            PadKey::Rt => "RT",
            PadKey::View => "View",
            PadKey::Menu => "Menu",
            PadKey::Ls => "left stick",
            PadKey::Rs => "right stick",
            PadKey::LeftRight | PadKey::UpDown => "D-pad",
            PadKey::Up => "D-pad up",
            PadKey::Down => "D-pad down",
            PadKey::Left => "D-pad left",
            PadKey::Right => "D-pad right",
        }
    }
}

/// A line's colour: what it means, not how it looks.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tone {
    #[default]
    Plain,
    Dim,
    /// Good, running, done.
    Good,
    /// Waits for something: a restart, a sign-in.
    Wait,
    /// A warning or a failure.
    Bad,
    /// In the accent's colour.
    Accent,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Tab {
    pub name: String,
    pub icon: Icon,
    /// Changes waiting on it: a dot beside its name.
    pub changed: bool,
}

/// What stands at a row's right end.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Control {
    #[default]
    None,
    /// The page's main button (Enter game): large, in the sunset's colours.
    Primary,
    /// Does something: its word ("Run", "Open", "Restart").
    Button(String),
    Switch(bool),
    /// One of `count` values, `at` from 0: the text between two arrows, dots under it.
    Choice { text: String, at: usize, count: usize },
    /// A value along a track, `share` 0 to 1.
    Slider { text: String, share: f32 },
    /// A binding's keys; `waiting`: the next key pressed becomes it.
    Keys { caps: Vec<Cap>, waiting: bool },
    /// Only told.
    Text(String, Tone),
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Row {
    /// A heading shown above this row: the rows until the next one are one section. Without a name only the gap.
    pub section: Option<String>,
    pub label: String,
    /// A second, smaller line under the label (an add-on's what and state); empty for none.
    pub sub: String,
    pub sub_tone: Tone,
    pub icon: Option<Icon>,
    /// A colour the row is about, shown in the icon's place.
    pub swatch: Option<Color>,
    /// Belongs to the row above it: set in from the others.
    pub under: bool,
    pub control: Control,
    /// A button before the control, beside what the row itself does ("Open menu", "Settings").
    pub button: Option<String>,
    /// What does the button's thing from the game, as caps before it: a key, or a pad's buttons held together.
    pub keys: Vec<Cap>,
    /// Its keys are a pad's, one combination of a few: two arrows go through them.
    pub steps: bool,
    /// Its value waits for Apply.
    pub changed: bool,
    /// Small words before the control ("restart", "now", "fixed"), if any.
    pub badge: Option<(String, Tone)>,
    /// Cannot be changed now (fixed by the environment, not on this card): dimmed, still selectable.
    pub off: bool,
}

/// The panel beside the list: what the picked row is.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct About {
    pub title: String,
    pub text: String,
    /// Label and value, one under the other ("Takes effect", "at once").
    pub facts: Vec<(String, String, Tone)>,
    /// A line in a box of its own (a warning, a refusal).
    pub warning: Option<String>,
}

/// A button of the bar at the foot, always in view. Its key works from everywhere on the page.
#[derive(Clone, Debug, PartialEq)]
pub struct Action {
    pub cap: Cap,
    pub label: String,
    /// Shown in a bubble when not 0 (changes waiting).
    pub count: usize,
    /// The one to press now: in the accent's colours.
    pub primary: bool,
    /// Dimmed and not to be clicked when false.
    pub on: bool,
}

/// What a key does, at the foot, told only.
#[derive(Clone, Debug, PartialEq)]
pub struct Hint {
    pub caps: Vec<Cap>,
    pub text: String,
}

/// A question over the menu.
#[derive(Clone, Debug, PartialEq)]
pub struct Dialog {
    pub title: String,
    pub text: String,
    pub buttons: Vec<String>,
    pub at: usize,
    /// The first button destroys something (ends the game, drops changes).
    pub danger: bool,
}

/// Every value of the picked row, opened as a list over it.
#[derive(Clone, Debug, PartialEq)]
pub struct Values {
    pub names: Vec<String>,
    /// The one under the cursor, and the one that is set.
    pub at: usize,
    pub set: usize,
}

/// The menu as it stands.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct View {
    pub tabs: Vec<Tab>,
    pub tab: usize,
    /// The page's name and a line about it; on a page under another, `crumb` is the one above ("Addons").
    pub title: String,
    pub subtitle: String,
    pub crumb: Option<String>,
    pub rows: Vec<Row>,
    pub cursor: usize,
    pub about: About,
    pub actions: Vec<Action>,
    pub hints: Vec<Hint>,
    pub dialog: Option<Dialog>,
    pub values: Option<Values>,
    pub device: Device,
    /// What just happened, told for a moment.
    pub note: Option<(String, Tone)>,
    /// Over the title's start screen: the ground is lighter at the right, so the game's own picture shows.
    pub at_start: bool,
}

/// What a click at a place of the picture is on.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Hot {
    Tab(usize),
    /// A row (picked by the pointer over it, done by a click on it).
    Row(usize),
    /// The arrows of a row's value.
    Less(usize),
    More(usize),
    /// The button before a row's control.
    Press(usize),
    /// A row's slider: a click or a drag sets it by the pointer's place between `x0` and `x1`.
    Track { row: usize, x0: f32, x1: f32 },
    Action(usize),
    Button(usize),
    /// A value of the opened list.
    Value(usize),
    /// The list's scroll bar: a click or a drag shows the part at the pointer's place between `y0` and `y1`.
    Bar { y0: f32, y1: f32 },
    /// The way back to the page above.
    Crumb,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hit {
    pub rect: Rect,
    pub what: Hot,
}

/// What the last [`Scene::draw`] gave.
pub struct Drawn {
    pub scene: Draw,
    /// The last one that has a point is the one on top.
    pub hits: Vec<Hit>,
    /// Something still moves: draw again at the next frame, though the view stays.
    pub moving: bool,
}

/// A menu's drawing ([`Scene::draw`], [`Scene::side`]), with what moves in it (how far the marker has come, how far the
/// list is scrolled). A new one opens: the menu fades in with its first draw.
#[derive(Default)]
pub struct Scene {
    /// Rows scrolled by hand (the wheel, the bar) until the cursor moves: the list's top in pixels of a unit.
    pub scrolled: Option<f32>,
    motion: look::Motion,
}

impl Scene {
    /// Draws `view` for a picture of `size`, `dt` seconds after the last time, the pointer at `pointer` (`None`: hidden,
    /// a pad or the keys drive the menu).
    pub fn draw(&mut self, view: &View, size: [u32; 2], dt: f32, pointer: Option<[f32; 2]>) -> Drawn {
        let drawn = look::draw(self, view, size, dt, pointer);
        // The page of letters ran full on the way: once more, on the new one.
        if drawn.scene.short() { look::draw(self, view, size, 0.0, pointer) } else { drawn }
    }

    /// The same for a menu at the side of the picture.
    pub fn side(&mut self, view: &side::View, size: [u32; 2], dt: f32, pointer: Option<[f32; 2]>) -> side::Drawn {
        let drawn = side::draw(self, view, size, dt, pointer);
        if drawn.scene.short() { side::draw(self, view, size, 0.0, pointer) } else { drawn }
    }

    /// The menu was closed: the next draw opens it anew.
    pub fn close(&mut self) {
        self.motion.begun = false;
        self.scrolled = None;
    }

    /// Scrolls the list by `rows` (the wheel), towards its end with more than 0.
    pub fn scroll(&mut self, rows: f32) {
        self.scrolled = Some(self.scrolled.unwrap_or(self.motion.top()) + rows * self.motion.pitch);
    }

    /// Scrolls the list so that the part at `share` of its length (0 to 1: the pointer's place on [`Hot::Bar`]) stands
    /// in the middle.
    pub fn scroll_to(&mut self, share: f32) {
        self.scrolled = Some(self.motion.part(share.clamp(0.0, 1.0)));
    }
}

/// The colour a tone is drawn in.
pub fn tone(t: Tone) -> Color {
    use crate::theme::*;
    match t {
        Tone::Plain => TEXT,
        Tone::Dim => FAINT,
        Tone::Good => GREEN,
        Tone::Wait => YELLOW,
        Tone::Bad => RED,
        Tone::Accent => PINK,
    }
}
