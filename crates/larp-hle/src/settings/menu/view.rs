//! C3MENU3: the menu's state as the [`View`] `larp_ui::menu` draws: the rows, what the picked one is, the buttons
//! and hints for the device in use, a question or a list of values over them.

use larp_addon::Run;
use larp_game::presets::PRESETS;
use larp_game::settings::{Page, Target, When};
use larp_ui::Icon;
use larp_ui::menu::{About, Action, Cap, Control, Device, Dialog, Hint, PadKey, Row, Tab, Tone, Values, View};

use super::super::{State, ours_status};
use super::openers::Opener;
use super::options::{
    addon_of, at_start, card_refuses, later, needs_restart, restarts, rumble_now, shown_pick, staged, switch_shown,
    switch_waits, switched, value_text, waiting, within,
};
use super::{ADDONS, Ask, CONTROLS, GAME, Item, PICTURE, QUALITY, controls, cursor, index, items, offered, preset, start, values};

const NAMES: [(&str, Icon); super::TABS] = [
    ("Game", Icon::Gamepad),
    ("Picture", Icon::Screen),
    ("Quality", Icon::Star),
    ("Addons", Icon::Puzzle),
    ("Controls", Icon::Keyboard),
];

/// Which page a drawing was of: what it says stands at a point counts for the same one only.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Place {
    tab: usize,
    page: Option<&'static str>,
    dialog: Option<Ask>,
    values: Option<Item>,
}

pub(super) fn place(s: &State) -> Place {
    Place {
        tab: s.menu.tab,
        page: s.menu.page.as_ref().map(|p| p.addon.info().id),
        dialog: s.menu.dialog.map(|d| d.0),
        values: s.menu.values.map(|v| v.0),
    }
}

type Fact = (String, String, Tone);

/// The most letters of a value on its row.
const BRIEF: usize = 28;

fn fact(name: &str, value: impl Into<String>, tone: Tone) -> Fact {
    (name.into(), value.into(), tone)
}

/// What the player holds.
fn device() -> Device {
    match (larp_controls::pad_in_use(), larp_controls::ds4()) {
        (false, _) => Device::Keyboard,
        (true, false) => Device::Xbox,
        (true, true) => Device::PlayStation,
    }
}

pub(super) fn view(s: &State) -> View {
    let items = items(s);
    let at = cursor(s, items.len());
    let picked = items.get(at).copied();
    let device = device();
    let (title, subtitle, crumb) = head(s);
    let rows = rows(s, &items);
    let mut about = picked.map_or_else(About::default, |item| about(s, item));
    if about.title.is_empty() {
        about.title = rows.get(at).map_or_else(String::new, |r| r.label.clone());
    }
    View {
        tabs: tabs(s),
        tab: s.menu.tab,
        title,
        subtitle,
        crumb,
        rows,
        cursor: at,
        about,
        actions: actions(s, device),
        hints: hints(s, picked, device),
        dialog: s.menu.dialog.map(|(ask, at)| dialog(s, ask, at)),
        values: s.menu.values.and_then(|(item, at)| values(s, item).map(|(names, set)| Values { names, at, set })),
        device,
        note: s.menu.note.as_ref().map(|(text, tone, _)| (text.clone(), *tone)),
        at_start: start::at_screen(),
    }
}

fn tabs(s: &State) -> Vec<Tab> {
    let on = |page: Page| s.menu.staged.iter().any(|&(o, _)| s.opts[o].def.page == page);
    let changed = |tab| match tab {
        PICTURE => on(Page::Picture),
        QUALITY => on(Page::Quality),
        ADDONS => !s.menu.switches.is_empty(),
        _ => false,
    };
    NAMES.iter().enumerate().map(|(i, &(name, icon))| Tab { name: name.into(), icon, changed: changed(i) }).collect()
}

/// The page's name, a line about it and the page above it.
fn head(s: &State) -> (String, String, Option<String>) {
    if let Some(p) = &s.menu.page {
        let info = p.addon.info();
        return (info.name.into(), info.line.into(), Some(NAMES[ADDONS].0.into()));
    }
    let line = match s.menu.tab {
        GAME if start::at_screen() && start::held() => "The pipelines are still being made.",
        GAME if start::at_screen() => "Everything is ready.",
        GAME => "The game goes on behind this menu.",
        PICTURE => "What each one does was read in the title's code.",
        QUALITY => "The game's own quality levels. A preset sets half of them together.",
        ADDONS => "What adds to the game. Each one can be switched off.",
        _ => "Keys and mouse count at once.",
    };
    (NAMES[s.menu.tab].0.into(), line.into(), None)
}

// ---------------------------------------------------------------------------------------------
// The rows

fn rows(s: &State, items: &[Item]) -> Vec<Row> {
    let made: Vec<(&'static str, Row)> = if s.menu.tab == CONTROLS {
        controls::rows(s.menu.capture.as_ref(), &s.menu.openers)
    } else {
        items.iter().map(|&item| row(s, item)).collect()
    };
    let mut last = "";
    let headed = made.into_iter().map(|(section, mut row)| {
        if !section.is_empty() && section != last {
            row.section = Some(section.into());
        }
        last = section;
        row
    });
    headed.collect()
}

fn button(label: &str, icon: Icon, word: &str) -> Row {
    Row { label: label.into(), icon: Some(icon), control: Control::Button(word.into()), ..Row::default() }
}

/// The row of `item` and the heading it stands under; none: `""`.
fn row(s: &State, item: Item) -> (&'static str, Row) {
    match item {
        Item::Enter | Item::Return => {
            let (label, sub) = match item {
                Item::Enter if start::setup_first() => ("Enter game", "The game's own setup comes first"),
                Item::Enter if start::held() => ("Enter game", "Starts by itself once the pipelines are made"),
                Item::Enter => ("Enter game", "Continue the story"),
                _ => ("Back to the game", ""),
            };
            ("", Row { label: label.into(), sub: sub.into(), icon: Some(Icon::Play), control: Control::Primary, ..Row::default() })
        }
        Item::Rumble => {
            let now = rumble_now();
            let control = Control::Slider { text: format!("{now} %"), share: now.min(100) as f32 / 100.0 };
            ("Controller", Row { label: "Controller rumble".into(), icon: Some(Icon::Gamepad), control, ..Row::default() })
        }
        Item::Restart => ("Leave", button("Restart the game", Icon::Restart, "Restart")),
        Item::Exit => ("Leave", button("Exit game", Icon::Power, "Exit")),
        Item::Preset => ("", preset_row(s)),
        Item::Option(o) => (s.opts[o].def.section(), option_row(s, o)),
        Item::Addon(_) => (addon_of(s, item).map_or("", |(a, _)| a.section()), addon_row(s, item)),
        Item::Switch => ("", addon_row(s, item)),
        Item::Own(i) => {
            let row = s.menu.page.as_ref().and_then(|p| p.rows.get(i)).map(|r| r.0.clone());
            ("", row.unwrap_or_default())
        }
        Item::Opens(at) => {
            let row = opener_of(s, at).map(|o| o.row("Opens with", controls::waits(s.menu.capture.as_ref(), at)));
            ("", row.unwrap_or_default())
        }
        Item::Function(..) | Item::Mouse(_) | Item::ResetKeys | Item::Told => ("", Row::default()),
    }
}

fn restart_badge() -> Option<(String, Tone)> {
    Some(("restart".into(), Tone::Wait))
}

/// What a default is, without the word: `default (native)` is `native`.
fn of_default(text: &str) -> &str {
    text.strip_prefix("default (").and_then(|t| t.strip_suffix(')')).unwrap_or(text)
}

/// A value as its row shows it: a default too long for a row is said beside the list.
fn brief(text: String) -> String {
    if text.starts_with("default (") && text.chars().count() > BRIEF { "default".into() } else { text }
}

fn option_row(s: &State, o: usize) -> Row {
    let opt = &s.opts[o];
    let changed = staged(s, o).is_some();
    let text = value_text(s, o);
    let off = opt.env.is_some();
    let control = match switched(s, o) {
        Some(on) => Control::Switch(on),
        // The environment's value need not be one of the menu's.
        None if off => Control::Text(text, Tone::Dim),
        None => Control::Choice { text: brief(text), at: index(within(s, o, shown_pick(s, o))), count: offered(s, o) + 1 },
    };
    let badge = if off {
        Some(("fixed".into(), Tone::Dim))
    } else if restarts(s, o) {
        restart_badge()
    } else {
        None
    };
    Row { label: opt.def.label.into(), control, changed, badge, off, ..Row::default() }
}

/// C3LIGHT: the quality levels together.
fn preset_row(s: &State) -> Row {
    let (names, at) = preset::values(s);
    let (changed, restart) = preset::waits(s);
    let control = Control::Choice { text: names[at].clone(), at, count: names.len() };
    Row { label: "Preset".into(), control, changed, badge: if restart { restart_badge() } else { None }, ..Row::default() }
}

/// What opens the menu of the add-on at place `at`.
fn opener_of(s: &State, at: usize) -> Option<&Opener> {
    s.menu.openers.iter().find(|o| o.at == at)
}

/// The word of the button on an add-on's row.
fn button_of(s: &State, item: Item) -> Option<&'static str> {
    let Item::Addon(_) = item else { return None };
    let id = addon_of(s, item)?.0.info().id;
    Some(s.menu.heard.iter().find(|h| h.id == id)?.button?.0)
}

fn addon_row(s: &State, item: Item) -> Row {
    let Some((addon, c)) = addon_of(s, item) else { return Row::default() };
    let info = addon.info();
    let on = switch_shown(s, info.id, &c);
    let said = s.menu.heard.iter().find(|h| h.id == info.id).and_then(|h| h.status.clone());
    let (sub, sub_tone) = match (&c.run, said) {
        (Run::Failed(why), _) => (format!("Not in this run: {why}"), Tone::Bad),
        // What it says comes first: the line is beside the list too.
        (_, Some((status, tone))) => (format!("{status} · {}", info.line), tone),
        (_, None) => (info.line.into(), Tone::Dim),
    };
    let badge = if c.fixed {
        Some(("fixed".into(), Tone::Dim))
    } else if switch_waits(s, addon, &c) {
        restart_badge()
    } else {
        None
    };
    Row {
        label: if item == Item::Switch { "Switched on".into() } else { info.name.into() },
        sub: if item == Item::Switch { String::new() } else { sub },
        sub_tone,
        icon: Some(info.icon),
        control: Control::Switch(on),
        button: button_of(s, item).map(Into::into),
        keys: match item {
            Item::Addon(at) => opener_of(s, at).map(|o| o.shown(device())).unwrap_or_default(),
            _ => Vec::new(),
        },
        changed: s.menu.switches.iter().any(|w| w.0 == info.id),
        badge,
        off: c.fixed,
        ..Row::default()
    }
}

// ---------------------------------------------------------------------------------------------
// The panel beside them

/// What `item` is; without a title it gets its row's label.
fn about(s: &State, item: Item) -> About {
    match item {
        Item::Preset => preset_about(s),
        Item::Option(o) => option_about(s, o),
        Item::Addon(_) | Item::Switch => addon_about(s, item),
        Item::Own(i) => s.menu.page.as_ref().and_then(|p| p.rows.get(i)).map(|r| r.1.clone()).unwrap_or_default(),
        Item::Enter if start::setup_first() => About {
            text: "Closes this menu. The game asks for its own setup first, and those answers are yours: press Space, or A \
                   on a controller, at its title screen."
                .into(),
            ..About::default()
        },
        Item::Enter => About {
            text: "Closes this menu and goes on from the title screen into the game by itself. Press anything to take over."
                .into(),
            warning: start::held()
                .then(|| "The pipelines are still being made. The game starts by itself once they are; their progress stays in view.".into()),
            ..About::default()
        },
        Item::Return => About { text: "Closes this menu, and the game's pause menu if it was opened from there.".into(), ..About::default() },
        Item::Rumble => About {
            text: "How strongly a controller rumbles, of what the game asks for.".into(),
            facts: vec![fact("Takes effect", "at once", Tone::Good), fact("In settings.ini", super::RUMBLE_KEY, Tone::Dim)],
            ..About::default()
        },
        Item::Restart => About { text: "Ends the game and starts it again. Changes waiting are applied first.".into(), ..About::default() },
        Item::Exit => About { text: "Ends the game, as closing its window does.".into(), ..About::default() },
        Item::Opens(at) => opener_of(s, at).map(Opener::about).unwrap_or_default(),
        Item::Function(..) | Item::Mouse(_) | Item::ResetKeys | Item::Told => controls::about(item),
    }
}

fn preset_about(s: &State) -> About {
    // What the default is goes by the run: its console, and with ray tracing off no shadows by rays (`Opt::ours`).
    let ours = if larp_gpu::nort::off() { "objects twice as far" } else { "sun and lamp shadows by rays, objects twice as far" };
    let mut facts = vec![fact("Default", format!("{}, with {ours}", crate::console::current().name()), Tone::Plain)];
    facts.extend(PRESETS.iter().map(|p| fact(p.name, p.about, Tone::Plain)));
    let (_, restart) = preset::waits(s);
    let (when, tone) = if restart { ("at the next start: the lamps' shadows are set once", Tone::Wait) } else { ("at once", Tone::Good) };
    facts.push(fact("Takes effect", when, tone));
    About {
        text: "Sets the picture's quality levels together, to those the game has for each console. Each level can still \
               be changed by itself. Resolution, upscaler, frame rate, motion blur and path tracing stay as you have them."
            .into(),
        facts,
        ..About::default()
    }
}

fn option_about(s: &State, o: usize) -> About {
    let opt = &s.opts[o];
    let def = opt.def;
    let mut facts = Vec::new();
    if let Some(by) = opt.fixed() {
        facts.push(fact("Fixed by", by, Tone::Bad));
        facts.push(fact("In settings.ini", format!("{}, not used now", opt.text(opt.wanted)), Tone::Dim));
    } else {
        match opt.when(s.live) {
            When::Now => facts.push(fact("Takes effect", "at once", Tone::Good)),
            When::Reset => facts.push(fact("Takes effect", "at once: the title makes its renderer's resources again", Tone::Good)),
            When::Start(why) => {
                facts.push(fact("Takes effect", "at the next start", Tone::Wait));
                facts.push(fact("Why then", why, Tone::Dim));
            }
        }
        if staged(s, o).is_some() {
            facts.push(fact("Applied now", opt.text(opt.wanted), Tone::Plain));
        }
        let default = opt.text(None);
        if shown_pick(s, o).is_some() || brief(default.clone()) != default {
            facts.push(fact("Default", of_default(&default), Tone::Plain));
        }
    }
    // This run: the value it still has, or what the layer says of the option.
    let running = if opt.wanted != opt.running && later(s, o) { opt.text(opt.running) } else { ours_status(def.target) };
    let running = running.strip_prefix("This run: ").map_or(running.as_str(), |r| r.trim_end_matches('.'));
    if !running.is_empty() {
        facts.push(fact("This run", running, Tone::Plain));
    }
    facts.push(fact("Key", def.key, Tone::Dim));
    let warning = if s.manager.is_none() && def.target.in_block() {
        Some("No hooks for this build: the title's settings are not changed.".to_owned())
    } else if def.target == Target::RayTracing {
        card_refuses(def.target, None, larp_gpu::nort::card_warning())
    } else {
        None
    };
    About { title: def.label.into(), text: def.about.into(), facts, warning }
}

fn addon_about(s: &State, item: Item) -> About {
    let Some((addon, c)) = addon_of(s, item) else { return About::default() };
    let info = addon.info();
    let mut facts = Vec::new();
    if c.fixed {
        facts.push(fact("Fixed by", c.why.clone(), Tone::Bad));
    } else if at_start(info, &c) {
        facts.push(fact("Its switch", "takes effect at the next start", Tone::Wait));
    } else {
        facts.push(fact("Its switch", "takes effect at once", Tone::Good));
    }
    let warning = match &c.run {
        Run::Failed(why) => Some(format!("Not in this run: {why}")),
        Run::In | Run::Off => {
            let running = c.running && c.run == Run::In;
            facts.push(fact("This run", if running { "on" } else { "off" }, if running { Tone::Good } else { Tone::Dim }));
            None
        }
    };
    if let Some((status, tone)) = s.menu.heard.iter().find(|h| h.id == info.id).and_then(|h| h.status.clone()) {
        facts.push(fact("Status", status, tone));
    }
    if let Some(o) = s.menu.openers.iter().find(|o| o.addon.info().id == info.id) {
        facts.push(fact("Opens with", o.words(), Tone::Plain));
    }
    facts.push(fact("Key", info.key(), Tone::Dim));
    About { title: info.name.into(), text: info.about.into(), facts, warning }
}

// ---------------------------------------------------------------------------------------------
// The foot

fn cap(device: Device, key: &str, pad: PadKey) -> Cap {
    if device == Device::Keyboard { Cap::Key(key.into()) } else { Cap::Pad(pad) }
}

/// Apply, Apply and restart, Undo: their places are what [`super::action`] is given.
fn actions(s: &State, device: Device) -> Vec<Action> {
    let n = waiting(s);
    let restarts = needs_restart(s);
    let of = |key, pad, label: &str, count, primary, on| Action { cap: cap(device, key, pad), label: label.into(), count, primary, on };
    vec![
        of("F", PadKey::X, "Apply", n, n > 0 && !restarts, n > 0),
        of("R", PadKey::Y, "Apply and restart", 0, restarts, restarts),
        of("Z", PadKey::View, "Undo", 0, false, n > 0),
    ]
}

fn hints(s: &State, picked: Option<Item>, device: Device) -> Vec<Hint> {
    let pad = device != Device::Keyboard;
    let hint = |caps: Vec<Cap>, text: &str| Hint { caps, text: text.into() };
    let keys = |keys: &[&str], pads: &[PadKey]| -> Vec<Cap> {
        if pad { pads.iter().map(|&p| Cap::Pad(p)).collect() } else { keys.iter().map(|k| Cap::Key((*k).into())).collect() }
    };
    let sideways = |text| hint(keys(&["←", "→"], &[PadKey::LeftRight]), text);
    let rows = |text| hint(keys(&["↑", "↓"], &[PadKey::UpDown]), text);
    let pick = |text| hint(keys(&["Enter"], &[PadKey::A]), text);
    let back = |text| hint(keys(&["Esc"], &[PadKey::B]), text);
    if s.menu.dialog.is_some() {
        return vec![sideways("Choose"), pick("Select"), back("Stay here")];
    }
    if s.menu.capture.is_some() {
        return vec![back("Keep the old key")];
    }
    if s.menu.values.is_some() {
        return vec![rows("Choose"), pick("Set"), back("Close the list")];
    }
    let opens = |item| addon_of(s, item).is_some_and(|(a, _)| s.menu.heard.iter().any(|h| h.id == a.info().id && h.page));
    let mut hints = vec![rows("Move")];
    match picked {
        Some(Item::Option(o)) if s.opts[o].env.is_some() => {}
        Some(Item::Option(o)) if switched(s, o).is_some() => hints.push(pick("On or off")),
        Some(Item::Preset | Item::Option(_) | Item::Rumble | Item::Mouse(_)) => hints.extend([sideways("Change"), pick("All values")]),
        Some(item @ Item::Addon(_)) if opens(item) => {
            hints.extend([sideways("Off or on"), pick("Settings")]);
            // (One that opens the page is Enter's.)
            if let Some(word) = button_of(s, item).filter(|w| *w != "Settings") {
                hints.push(hint(keys(&["M"], &[PadKey::Menu]), word));
            }
        }
        Some(Item::Addon(_) | Item::Switch) => hints.push(pick("On or off")),
        Some(Item::Own(_)) => hints.extend([sideways("Change"), pick("Select")]),
        Some(Item::Function(..) | Item::Opens(_)) => hints.push(pick("Change the key")),
        Some(_) => hints.push(pick("Select")),
        None => {}
    }
    hints.push(hint(keys(&["Q", "E"], &[PadKey::Lb, PadKey::Rb]), "Tabs"));
    hints.push(back(if s.menu.page.is_some() { "Back" } else { "Close" }));
    hints
}

fn dialog(s: &State, ask: Ask, at: usize) -> Dialog {
    let n = waiting(s);
    let changes = if n == 1 { "1 change waits".to_owned() } else { format!("{n} changes wait") };
    let (title, text, buttons): (&str, String, &[&str]) = match ask {
        Ask::Close(_) => {
            let restarts = s.menu.staged.iter().any(|&(o, _)| restarts(s, o));
            let more = if restarts { " Some of them take effect at the next start." } else { "" };
            ("Apply the changes?", format!("{changes} for Apply.{more}"), &["Apply", "Discard", "Stay"])
        }
        Ask::Restart if n > 0 => ("Restart the game?", format!("{changes}: applied first. The game ends and starts again."), &["Restart", "Stay"]),
        Ask::Restart => ("Restart the game?", "The game ends and starts again.".into(), &["Restart", "Stay"]),
        Ask::Exit if n > 0 => ("Exit the game?", format!("{changes} for Apply and would be lost."), &["Exit game", "Stay"]),
        Ask::Exit => ("Exit the game?", "It ends as when its window is closed.".into(), &["Exit game", "Stay"]),
        Ask::ResetKeys => ("Reset keys and mouse?", "Every key and mouse setting goes back to its default.".into(), &["Reset", "Stay"]),
    };
    let danger = !matches!(ask, Ask::Close(_));
    Dialog { title: title.into(), text, buttons: buttons.iter().map(|b| (*b).into()).collect(), at, danger }
}
