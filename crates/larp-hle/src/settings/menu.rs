//! The F10 menu: what it does (docs/topics/controls.md "The F10 menu"). How it looks is `larp_ui::menu`.
//!
//! C3MENU3: the menu is a state here, changed by the pad and the keys ([`input`], at every poll of the input) and
//! by the mouse (`pointer`), and shown as a [`larp_ui::menu::View`] (`view`) that a thread of its own draws (`paint`).
//! While it is open, and until everything is let go after it closes, the title is given no input.
//!
//! - **Five tabs**: Game, Picture, Quality, Addons, Controls. An add-on's own page opens from its row.
//! - **A value picked waits for Apply** (the user, 2026-12-06; `options`): Apply, Apply and restart and Undo work from
//!   every page. Closing with changes waiting asks. The rumble, the keys and the mouse count at once.
//! - **What an add-on does runs on the drawing thread** ([`Job`]), without the menu's lock: it may call back into the
//!   layer, and a slow one holds up a picture of the menu, never the title's input.
//! - **The start** (`start`): the menu opens by itself at the title's start screen; Enter game closes it and presses A
//!   until the title has left that screen.

mod controls;
mod openers;
mod options;
mod paint;
mod pause;
mod pointer;
mod preset;
mod start;
mod view;

use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::time::{Duration, Instant};

use larp_addon::{Addon, Press, Run};
use larp_controls::config::key_name;
use larp_game::settings::{Page, SECTIONS};
use larp_ui::menu::{About, Control, Hit, Hot, Row, Tone};

use super::{Pick, State, state};
use controls::{Capture, Done, Of};
use openers::Opener;
use options::{
    apply, choose, discard, index, needs_restart, offered, pick, rumble_now, rumble_step, set_rumble, set_switch, shown_pick,
    switched, throw, waiting, within,
};
use pointer::Mouse;

pub(crate) use pointer::{script_pointer, window_message};
pub(crate) use pause::{leave_press, leave_tick, leaving};
pub(crate) use start::{start_press, start_screen, start_tick, title_left};

/// The menu's actions, as bits of what is held.
pub const UP: u32 = 1;
pub const DOWN: u32 = 2;
pub const LEFT: u32 = 4;
pub const RIGHT: u32 = 8;
pub const CONFIRM: u32 = 0x10;
pub const BACK: u32 = 0x20;
pub const PREV_PAGE: u32 = 0x40;
pub const NEXT_PAGE: u32 = 0x80;
pub const TOGGLE: u32 = 0x100;
/// Applies the changes waiting.
pub const APPLY: u32 = 0x200;
/// Applies them and starts the game again.
pub const RESTART: u32 = 0x400;
/// Drops them.
pub const UNDO: u32 = 0x800;
pub const PAGE_UP: u32 = 0x1000;
pub const PAGE_DOWN: u32 = 0x2000;
pub const HOME: u32 = 0x4000;
pub const END: u32 = 0x8000;
/// The button of the row picked in the list of add-ons.
pub const BUTTON: u32 = 0x1_0000;

const MOVES: u32 = UP | DOWN | PAGE_UP | PAGE_DOWN | HOME | END;
/// What repeats while it is held: after this, then this often.
const REPEATS: u32 = UP | DOWN | LEFT | RIGHT | PAGE_UP | PAGE_DOWN;
const REPEAT_AFTER: Duration = Duration::from_millis(350);
const REPEAT_EVERY: Duration = Duration::from_millis(90);
/// Rows of a Page Up or Page Down.
const LEAF: usize = 8;
/// Rows the wheel scrolls at each notch.
const NOTCH_ROWS: f32 = 2.0;
/// How long a note stands.
const NOTE_FOR: Duration = Duration::from_secs(6);
/// How often what can change by itself (a status, an add-on's rows) is looked at again.
const LOOK_EVERY: Duration = Duration::from_millis(250);

const GAME: usize = 0;
const PICTURE: usize = 1;
const QUALITY: usize = 2;
const ADDONS: usize = 3;
const CONTROLS: usize = 4;
const TABS: usize = 5;

/// (C3RUMBLE) `settings.ini`'s key for the pads' rumble strength, in section [`GAME_SECTION`]: a percentage of what the
/// title asks for (`VICTORY_RUMBLE`, which our input scales every pad's motors by).
pub(crate) const RUMBLE_KEY: &str = "rumble";
pub(crate) const GAME_SECTION: &str = "game";

/// A row of the page shown.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Item {
    /// At the title's start screen; elsewhere the way back into the game stands there.
    Enter,
    Return,
    Rumble,
    Restart,
    Exit,
    /// C3LIGHT: the quality levels together, over the Quality tab's options.
    Preset,
    /// An option, by its place in the state's.
    Option(usize),
    /// An add-on, by its place in `larp_addon::all`.
    Addon(usize),
    /// On an add-on's page: its switch, then its own rows.
    Switch,
    Own(usize),
    /// What opens an add-on's own menu, by the add-on's place in `larp_addon::all`.
    Opens(usize),
    /// A function of the controls: group and place in it.
    Function(usize, usize),
    Mouse(usize),
    ResetKeys,
    /// The controls are not ours: only told.
    Told,
}

/// Where the menu closes to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum To {
    /// What it was opened over.
    Back,
    /// From the title screen into the game (Enter game).
    Start,
    /// The game, out of its own pause menu too (Back to the game).
    Play,
}

/// A question over the menu.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Ask {
    /// Changes wait; where to once it is answered.
    Close(To),
    Restart,
    Exit,
    ResetKeys,
}

impl Ask {
    /// How many buttons the question has; the last one stays in the menu.
    fn buttons(self) -> usize {
        if matches!(self, Ask::Close { .. }) { 3 } else { 2 }
    }
}

/// An add-on's page, open.
struct Open {
    addon: &'static dyn Addon,
    rows: Vec<(Row, About)>,
    cursor: usize,
}

/// What an add-on said of itself last.
struct Heard {
    id: &'static str,
    status: Option<(String, Tone)>,
    /// It has a page of its own.
    page: bool,
    /// The button beside its switch: its word and the row of the page it presses (none: it opens the page).
    button: Option<(&'static str, Option<usize>)>,
}

/// What the held left button moves.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Drag {
    Track { row: usize, x0: f32, x1: f32 },
    Bar { y0: f32, y1: f32 },
}

#[derive(Default)]
pub(super) struct Menu {
    open: bool,
    /// Opened before (the first open by hand shows the Picture tab).
    opened: bool,
    /// Closed, and the title gets nothing until all is let go.
    swallow: bool,
    tab: usize,
    /// Per tab, the row picked.
    cursor: [usize; TABS],
    page: Option<Open>,
    heard: Vec<Heard>,
    /// The add-ons in this run with a menu of their own, and its key.
    openers: Vec<Opener>,
    /// The list of a row's values, opened: the row and the value under the cursor.
    values: Option<(Item, usize)>,
    dialog: Option<(Ask, usize)>,
    capture: Option<controls::Capture>,
    /// After a capture everything is kept from the menu and the title until let go.
    release: bool,
    /// What was held at the last poll, and the one that repeats, with when it does next.
    held: u32,
    repeat: Option<(u32, Instant)>,
    mouse: Mouse,
    /// The mouse drives the menu, not the keys or a pad.
    pointing: bool,
    drag: Option<Drag>,
    /// Values picked and not applied yet, by option.
    staged: Vec<(usize, Pick)>,
    /// The same for the add-ons' switches.
    switches: Vec<(&'static str, bool)>,
    note: Option<(String, Tone, Instant)>,
    /// When what can change by itself was looked at last.
    looked: Option<Instant>,
}

/// What is done on the drawing thread, without the menu's lock: calls into add-ons.
enum Job {
    Press { addon: &'static dyn Addon, row: usize, press: Press },
    Set { id: &'static str, on: bool },
    /// The add-on's own menu is to open with `key`.
    Key { addon: &'static dyn Addon, key: u8 },
    /// Ask the add-ons what the page shown says of them.
    Look,
}

impl Job {
    /// Whether `last`, not done yet, need not be done once this one is.
    fn replaces(&self, last: &Job) -> bool {
        match (self, last) {
            (Job::Look, Job::Look) => true,
            (Job::Press { row, press: Press::To(_), .. }, Job::Press { row: r, press: Press::To(_), .. }) => row == r,
            _ => false,
        }
    }
}

/// Whether the menu is open, for those without its lock.
static OPEN: AtomicBool = AtomicBool::new(false);

/// Whether the menu is open.
pub fn menu_open() -> bool {
    OPEN.load(Relaxed)
}

/// Opens the menu, from any thread. What is held then (the button that asked) does nothing in it until let go.
pub fn open_menu() {
    let mut guard = state();
    let Some(s) = guard.as_mut().filter(|s| !s.menu.open) else { return };
    s.menu.held = !0;
    println!("settings       menu: opened from the game");
    open(s);
}

/// Ends the game as closing its window does: the title is suspended first, as the console ends it. From any thread.
pub fn exit_game() {
    println!("settings       menu: exit game");
    #[cfg(not(test))]
    crate::modules::lifecycle::end_title("settings menu exit", Box::new(|| {}));
    #[cfg(test)]
    super::menu_tests::EXITED.store(true, Relaxed);
}

fn open(s: &mut State) {
    let m = &mut s.menu;
    m.open = true;
    m.swallow = false;
    if !m.opened {
        m.tab = if start::at_screen() { GAME } else { PICTURE };
    }
    m.opened = true;
    // Held now: no press in the menu.
    m.mouse = Mouse { at: None, left: true, right: true };
    m.pointing = false;
    pointer::wheel();
    OPEN.store(true, Relaxed);
    if m.tab == ADDONS {
        paint::job(Job::Look);
    }
    show(s);
}

/// Closes the menu; changes waiting stay as they are.
fn close(s: &mut State) {
    let m = &mut s.menu;
    m.open = false;
    m.swallow = true;
    m.page = None;
    m.values = None;
    m.dialog = None;
    m.capture = None;
    m.release = false;
    m.repeat = None;
    m.drag = None;
    m.note = None;
    OPEN.store(false, Relaxed);
    paint::hide();
}

/// The menu as it stands goes to the drawing thread.
fn show(s: &State) {
    let pointer = s.menu.mouse.at.filter(|_| s.menu.pointing);
    paint::show(view::view(s), view::place(s), pointer);
}

fn say(s: &mut State, note: impl Into<String>, tone: Tone) {
    s.menu.note = Some((note.into(), tone, Instant::now()));
}

/// The menu's share of a poll of the input: `held`, the actions held now, and whether anything at all is pressed. True
/// if the title is to get no input from this poll.
pub fn input(held: u32, anything: bool) -> bool {
    let mut guard = state();
    let Some(s) = guard.as_mut() else { return false };
    let mouse = if s.menu.open || s.menu.swallow { pointer::read() } else { Mouse::default() };
    step(s, held, anything, mouse, Instant::now())
}

fn step(s: &mut State, held: u32, anything: bool, mouse: Mouse, now: Instant) -> bool {
    let pressed = held & !s.menu.held;
    s.menu.held = held;
    if pressed & TOGGLE != 0 {
        if !s.menu.open {
            open(s);
            return true;
        }
        // Over a question it takes the question away, as B does.
        if s.menu.dialog.take().is_none() {
            leave(s, To::Back);
        }
        if s.menu.open {
            show(s);
        }
        return true;
    }
    if !s.menu.open {
        if s.menu.swallow && (anything || mouse.left || mouse.right) {
            return true;
        }
        s.menu.swallow = false;
        return false;
    }
    let mut act = pressed;
    match s.menu.repeat {
        _ if pressed & REPEATS != 0 => {
            let d = pressed & REPEATS;
            s.menu.repeat = Some((d & d.wrapping_neg(), now + REPEAT_AFTER));
        }
        Some((d, _)) if held & d == 0 => s.menu.repeat = None,
        Some((d, at)) if now >= at => {
            act |= d;
            s.menu.repeat = Some((d, now + REPEAT_EVERY));
        }
        _ => {}
    }
    let mut changed = act != 0;
    if act != 0 {
        s.menu.pointing = false;
        act_on(s, act);
    }
    if s.menu.open {
        changed |= mouse_on(s, mouse);
    }
    if s.menu.note.as_ref().is_some_and(|n| now.saturating_duration_since(n.2) >= NOTE_FOR) {
        s.menu.note = None;
        changed = true;
    }
    if s.menu.looked.is_none_or(|at| now.saturating_duration_since(at) >= LOOK_EVERY) {
        s.menu.looked = Some(now);
        changed = true;
        if s.menu.open && matches!(s.menu.tab, ADDONS | CONTROLS) {
            paint::job(Job::Look);
        }
    }
    if s.menu.open && changed {
        show(s);
    }
    true
}

// ---------------------------------------------------------------------------------------------
// The rows

/// The options of tab `tab` under their headings, by their place in the state's: not one given at the launch alone.
fn options_of(s: &State, tab: usize) -> Vec<usize> {
    let page = match tab {
        PICTURE => Page::Picture,
        QUALITY => Page::Quality,
        _ => return Vec::new(),
    };
    let mut list: Vec<usize> =
        (0..s.opts.len()).filter(|&i| s.opts[i].def.page == page && !s.opts[i].def.at_launch()).collect();
    list.sort_by_key(|&i| SECTIONS.iter().position(|h| *h == s.opts[i].def.section()));
    list
}

/// The rows of the page shown.
fn items(s: &State) -> Vec<Item> {
    match s.menu.tab {
        GAME => {
            let first = if start::at_screen() { Item::Enter } else { Item::Return };
            vec![first, Item::Rumble, Item::Restart, Item::Exit]
        }
        ADDONS => match &s.menu.page {
            Some(p) => {
                let id = p.addon.info().id;
                let opens = s.menu.openers.iter().filter(|o| o.addon.info().id == id).map(|o| Item::Opens(o.at));
                std::iter::once(Item::Switch).chain(opens).chain((0..p.rows.len()).map(Item::Own)).collect()
            }
            None => (0..larp_addon::all().len()).map(Item::Addon).collect(),
        },
        CONTROLS => controls::items(&s.menu.openers),
        tab => {
            let options = options_of(s, tab).into_iter().map(Item::Option);
            (tab == QUALITY).then_some(Item::Preset).into_iter().chain(options).collect()
        }
    }
}

/// Where the cursor is among `n` rows.
fn cursor(s: &State, n: usize) -> usize {
    let at = s.menu.page.as_ref().map_or(s.menu.cursor[s.menu.tab], |p| p.cursor);
    at.min(n.saturating_sub(1))
}

fn set_cursor(s: &mut State, at: usize) {
    match s.menu.page.as_mut() {
        Some(p) => p.cursor = at,
        None => s.menu.cursor[s.menu.tab] = at,
    }
}

// ---------------------------------------------------------------------------------------------
// What is pressed

fn act_on(s: &mut State, act: u32) {
    if let Some((ask, at)) = s.menu.dialog {
        let n = ask.buttons();
        if act & BACK != 0 {
            s.menu.dialog = None;
        } else if act & CONFIRM != 0 {
            answer(s, ask, at);
        } else if act & (LEFT | UP) != 0 {
            s.menu.dialog = Some((ask, (at + n - 1) % n));
        } else if act & (RIGHT | DOWN) != 0 {
            s.menu.dialog = Some((ask, (at + 1) % n));
        }
        return;
    }
    if act & (APPLY | RESTART | UNDO) != 0 {
        s.menu.values = None;
        action(s, if act & APPLY != 0 { 0 } else if act & RESTART != 0 { 1 } else { 2 });
        return;
    }
    if let Some((item, at)) = s.menu.values {
        let n = values(s, item).map_or(0, |v| v.0.len());
        if n == 0 || act & (BACK | PREV_PAGE | NEXT_PAGE) != 0 {
            s.menu.values = None;
        } else if act & CONFIRM != 0 {
            s.menu.values = None;
            pick_value(s, item, at);
        } else {
            let sideways = if act & LEFT != 0 { UP } else if act & RIGHT != 0 { DOWN } else { 0 };
            s.menu.values = Some((item, moved(act | sideways, at, n)));
        }
        return;
    }
    if act & BACK != 0 {
        if s.menu.page.take().is_none() {
            leave(s, To::Back);
        }
        return;
    }
    if act & (PREV_PAGE | NEXT_PAGE) != 0 {
        let tab = s.menu.tab + if act & PREV_PAGE != 0 { TABS - 1 } else { 1 };
        turn_to(s, tab % TABS);
        return;
    }
    let rows = items(s);
    let at = cursor(s, rows.len());
    let Some(&item) = rows.get(at) else { return };
    if act & MOVES != 0 {
        set_cursor(s, moved(act, at, rows.len()));
    } else if act & (LEFT | RIGHT) != 0 {
        turn(s, item, act & LEFT != 0);
    } else if act & CONFIRM != 0 {
        confirm(s, item);
    } else if act & BUTTON != 0 {
        press_button(s, item);
    }
}

/// Where `act` moves a cursor from `at` among `n`: up and down go round.
fn moved(act: u32, at: usize, n: usize) -> usize {
    match act & MOVES {
        a if a & UP != 0 => (at + n - 1) % n,
        a if a & DOWN != 0 => (at + 1) % n,
        a if a & PAGE_UP != 0 => at.saturating_sub(LEAF),
        a if a & PAGE_DOWN != 0 => (at + LEAF).min(n - 1),
        a if a & HOME != 0 => 0,
        a if a & END != 0 => n - 1,
        _ => at,
    }
}

fn turn_to(s: &mut State, tab: usize) {
    s.menu.tab = tab;
    s.menu.page = None;
    s.menu.values = None;
    s.menu.drag = None;
    if matches!(tab, ADDONS | CONTROLS) {
        paint::job(Job::Look);
    }
}

/// Left or right on a row: its value a step back or on, its switch off or on.
fn turn(s: &mut State, item: Item, back: bool) {
    match item {
        Item::Rumble => set_rumble(s, rumble_step(rumble_now(), if back { -1 } else { 1 })),
        Item::Preset => preset::turn(s, back),
        Item::Option(o) if switched(s, o).is_some() => throw(s, o, !back),
        Item::Option(o) => {
            let n = offered(s, o) + 1;
            let at = index(within(s, o, shown_pick(s, o)));
            choose(s, o, pick((at + if back { n - 1 } else { 1 }) % n));
        }
        Item::Addon(_) | Item::Switch => set_switch(s, item, Some(!back)),
        Item::Own(row) => own(s, row, if back { Press::Less } else { Press::More }),
        Item::Mouse(at) => tell(s, controls::turn_mouse(at, back)),
        _ => {}
    }
}

/// A, Enter, Space or a click on a row.
fn confirm(s: &mut State, item: Item) {
    match item {
        Item::Enter => leave(s, To::Start),
        Item::Return => leave(s, To::Play),
        Item::Restart => s.menu.dialog = Some((Ask::Restart, 0)),
        Item::Exit => s.menu.dialog = Some((Ask::Exit, 0)),
        Item::ResetKeys => s.menu.dialog = Some((Ask::ResetKeys, 0)),
        Item::Option(o) if let Some(by) = s.opts[o].fixed() => options::fixed(s, &by),
        Item::Option(o) if let Some(on) = switched(s, o) => throw(s, o, !on),
        Item::Addon(_) => {
            let Some((addon, c)) = options::addon_of(s, item) else { return };
            match s.menu.heard.iter().find(|h| h.id == addon.info().id) {
                Some(h) if h.page => open_page(s, addon),
                // Not asked yet whether it has a page.
                None if c.run == Run::In => paint::job(Job::Look),
                _ => set_switch(s, item, None),
            }
        }
        Item::Switch => set_switch(s, item, None),
        Item::Own(row) => own(s, row, Press::Do),
        Item::Function(group, at) => s.menu.capture = Some(Capture::new(Of::Function(group, at))),
        Item::Opens(at) if controls::have_keys() => s.menu.capture = Some(Capture::new(Of::Opens(at))),
        Item::Opens(_) => say(s, "Keys are not changed here with larp's own input (VICTORY_INPUT=larp).", Tone::Dim),
        Item::Mouse(at) if let Some(told) = controls::flip_mouse(at) => tell(s, told),
        Item::Preset | Item::Option(_) | Item::Rumble | Item::Mouse(_) => {
            if let Some((_, set)) = values(s, item) {
                s.menu.values = Some((item, set));
            }
        }
        Item::Told => {}
    }
}

fn open_page(s: &mut State, addon: &'static dyn Addon) {
    s.menu.page = Some(Open { addon, rows: Vec::new(), cursor: 0 });
    paint::job(Job::Look);
}

/// The button beside the switch of the add-on on row `item`.
fn press_button(s: &mut State, item: Item) {
    if !matches!(item, Item::Addon(_)) {
        return;
    }
    let Some((addon, _)) = options::addon_of(s, item) else { return };
    match s.menu.heard.iter().find(|h| h.id == addon.info().id).and_then(|h| h.button) {
        Some((_, Some(row))) => paint::job(Job::Press { addon, row, press: Press::Do }),
        Some((_, None)) => open_page(s, addon),
        None => {}
    }
}

/// Every value of a row that has a list of them, and the one set.
fn values(s: &State, item: Item) -> Option<(Vec<String>, usize)> {
    match item {
        Item::Preset => Some(preset::values(s)),
        Item::Option(o) => {
            let names = (0..=offered(s, o)).map(|i| s.opts[o].text(pick(i))).collect();
            Some((names, index(within(s, o, shown_pick(s, o)))))
        }
        Item::Rumble => Some(((0..=10).map(|t| format!("{} %", t * 10)).collect(), (rumble_now() as usize + 5) / 10)),
        Item::Mouse(at) => controls::mouse_values(at),
        _ => None,
    }
}

fn pick_value(s: &mut State, item: Item, at: usize) {
    match item {
        Item::Preset => preset::choose(s, at),
        Item::Option(o) => choose(s, o, pick(at)),
        Item::Rumble => set_rumble(s, at as u32 * 10),
        Item::Mouse(i) => tell(s, controls::set_mouse(i, at)),
        _ => {}
    }
}

fn tell(s: &mut State, told: Result<String, String>) {
    match told {
        Ok(text) => say(s, text, Tone::Good),
        Err(text) => say(s, text, Tone::Bad),
    }
}

/// The way out. With changes waiting it asks first.
fn leave(s: &mut State, to: To) {
    s.menu.values = None;
    if waiting(s) > 0 {
        s.menu.dialog = Some((Ask::Close(to), 0));
        return;
    }
    close(s);
    match to {
        To::Back => {}
        To::Start => start::ask(),
        To::Play => pause::ask(),
    }
}

/// Button `button` of the question `ask`.
fn answer(s: &mut State, ask: Ask, button: usize) {
    s.menu.dialog = None;
    if button + 1 >= ask.buttons() {
        return;
    }
    match ask {
        Ask::Close(to) => {
            if button == 0 {
                let (note, good) = apply(s);
                if !good {
                    say(s, note, Tone::Bad);
                    return;
                }
            } else {
                discard(s);
                println!("settings       menu: closed, the changes not applied dropped");
            }
            leave(s, to);
        }
        Ask::Restart => restart(s),
        Ask::Exit => {
            close(s);
            exit_game();
        }
        Ask::ResetKeys => tell(s, controls::reset()),
    }
}

/// The bar's buttons, always there: Apply, Apply and restart, Undo.
fn action(s: &mut State, which: usize) {
    match which {
        0 if waiting(s) > 0 => {
            let (note, good) = apply(s);
            say(s, note, if good { Tone::Good } else { Tone::Bad });
        }
        0 => say(s, "Nothing to apply.", Tone::Dim),
        1 if needs_restart(s) => s.menu.dialog = Some((Ask::Restart, 0)),
        1 => say(s, "Nothing waits for a restart.", Tone::Dim),
        _ if waiting(s) > 0 => {
            discard(s);
            say(s, "Changes dropped.", Tone::Plain);
        }
        _ => say(s, "Nothing to undo.", Tone::Dim),
    }
}

/// Applies what waits, then the game ends and starts again with the same command line (it reads the file at its start).
fn restart(s: &mut State) {
    if waiting(s) > 0 {
        let (note, good) = apply(s);
        if !good {
            say(s, note, Tone::Bad);
            return;
        }
    }
    println!("settings       menu: restart");
    close(s);
    #[cfg(not(test))]
    crate::modules::lifecycle::restart_from_menu();
    #[cfg(test)]
    super::menu_tests::RESTARTED.store(true, Relaxed);
}

// ---------------------------------------------------------------------------------------------
// The add-ons, on the drawing thread

/// A press on row `row` of the add-on's page: the drawing thread gives it to the add-on.
fn own(s: &State, row: usize, press: Press) {
    if let Some(p) = &s.menu.page {
        paint::job(Job::Press { addon: p.addon, row, press });
    }
}

/// The drawing thread's part: what the menu asked of add-ons, then, while the Addons tab is open, what they say of
/// themselves. The menu's lock is held around none of their code.
fn work(jobs: Vec<Job>) {
    for job in jobs {
        match job {
            Job::Press { addon, row, press } => {
                let told = larp_addon::guarded(addon, "a press on its page", || addon.press(row, press)).flatten();
                let closes = larp_addon::take_close();
                let mut guard = state();
                let Some(s) = guard.as_mut().filter(|s| s.menu.open) else { continue };
                if let Some(told) = told {
                    say(s, told, Tone::Plain);
                }
                if closes {
                    println!("settings       menu: closed by {}", addon.info().name);
                    close(s);
                    pause::ask();
                }
            }
            Job::Set { id, on } => larp_addon::set(id, on),
            Job::Key { addon, key } => {
                let done = larp_addon::guarded(addon, "its new key", || addon.set_key(key));
                let name = addon.info().name;
                let (told, tone) = match done.unwrap_or_else(|| Err("it failed".into())) {
                    Ok(()) => (format!("{name}: {}.", key_name(key.into())), Tone::Good),
                    Err(e) => (format!("{name}: not changed ({e})."), Tone::Bad),
                };
                tracing::info!(id = addon.info().id, "add-on: its key: {told}");
                larp_addon::keys_changed();
                if let Some(s) = state().as_mut().filter(|s| s.menu.open) {
                    say(s, told, tone);
                }
            }
            Job::Look => {}
        }
    }
    let page = {
        let guard = state();
        let Some(s) = guard.as_ref().filter(|s| s.menu.open && matches!(s.menu.tab, ADDONS | CONTROLS)) else { return };
        // (The Controls tab shows no more of them than the keys that open their menus.)
        (s.menu.tab == ADDONS).then(|| s.menu.page.as_ref().map(|p| p.addon.info().id))
    };
    let openers = openers::look();
    let Some(page) = page else {
        if let Some(s) = state().as_mut().filter(|s| s.menu.open) {
            s.menu.openers = openers;
            show(s);
        }
        return;
    };
    let mut rows = Vec::new();
    let mut heard = Vec::new();
    for (addon, c) in larp_addon::all() {
        // One that is not in this run is asked nothing.
        if c.run != Run::In {
            continue;
        }
        let id = addon.info().id;
        let status = larp_addon::guarded(addon, "its status", || addon.status()).flatten();
        let own = larp_addon::guarded(addon, "its page", || addon.rows()).unwrap_or_default();
        let button = (c.running && !own.is_empty()).then(|| addon.button());
        heard.push(Heard { id, status, page: !own.is_empty(), button });
        if page == Some(id) {
            rows = own;
        }
    }
    let mut guard = state();
    let Some(s) = guard.as_mut().filter(|s| s.menu.open && s.menu.tab == ADDONS) else { return };
    s.menu.heard = heard;
    let lead = |s: &State| items(s).iter().take_while(|i| !matches!(i, Item::Own(_))).count();
    let before = lead(s);
    s.menu.openers = openers;
    if let Some(p) = s.menu.page.as_mut().filter(|p| page == Some(p.addon.info().id)) {
        let was = std::mem::replace(&mut p.rows, rows);
        // The cursor stays on its row where others came or went above it.
        if let Some(at) = p.cursor.checked_sub(before).filter(|&at| at < was.len()) {
            let now = same_row(&was, at, &p.rows);
            let after = lead(s);
            set_cursor(s, now.map_or(0, |at| after + at));
        }
    }
    show(s);
}

/// Where row `at` of an add-on's page is among its rows of now: under the same heading by the same name. One that is gone
/// was done: the nearest above it that only tells how something stands.
pub(crate) fn same_row(was: &[(Row, About)], at: usize, now: &[(Row, About)]) -> Option<usize> {
    let heading = |rows: &[(Row, About)], at: usize| rows[..=at].iter().rev().find_map(|r| r.0.section.clone());
    let find = |at: usize| (0..now.len()).find(|&i| now[i].0.label == was[at].0.label && heading(now, i) == heading(was, at));
    let tells = |at: &usize| matches!(was[*at].0.control, Control::Text(..));
    find(at).or_else(|| (0..at).rev().filter(tells).find_map(find))
}

// ---------------------------------------------------------------------------------------------
// A row waits for a key

/// Whether the menu waits for a key to bind, or for everything to be let go after one.
pub(crate) fn capturing() -> bool {
    menu_open() && state().as_ref().is_some_and(|s| s.menu.capture.is_some() || s.menu.release)
}

/// A poll while [`capturing`]: `down`, the keys and mouse buttons down; `cancel`, the pad's B.
pub(crate) fn capture(down: &[u8], cancel: bool) {
    let mut guard = state();
    let Some(s) = guard.as_mut() else { return };
    // What is held now is no press of the menu's when it gets its polls again.
    s.menu.held = !0;
    (s.menu.mouse.left, s.menu.mouse.right) = (true, true);
    if s.menu.release {
        s.menu.release = !down.is_empty() || cancel;
        return;
    }
    let Menu { capture: Some(capture), openers, .. } = &mut s.menu else { return };
    let Some(done) = capture.step(down, cancel, openers) else { return };
    s.menu.capture = None;
    s.menu.release = true;
    match done {
        Done::Told(told, tone) => say(s, told, tone),
        // The add-on's own code: on the drawing thread.
        Done::Key(addon, key) => paint::job(Job::Key { addon, key }),
    }
    show(s);
}

// ---------------------------------------------------------------------------------------------
// The mouse

/// The pointer's share of a poll. True when what the menu shows may have changed by it.
fn mouse_on(s: &mut State, mouse: Mouse) -> bool {
    let was = std::mem::replace(&mut s.menu.mouse, mouse);
    let wheel = pointer::wheel();
    let Some(at) = mouse.at else {
        s.menu.drag = None;
        return false;
    };
    // Seen first, or back in the window: not a move.
    let moves = was.at.is_some_and(|p| p != at);
    let (left, right) = (mouse.left && !was.left, mouse.right && !was.right);
    if !(moves || left || right || wheel != 0.0) {
        if !mouse.left {
            s.menu.drag = None;
        }
        return false;
    }
    s.menu.pointing = true;
    if moves {
        paint::point(at);
    }
    if !mouse.left {
        s.menu.drag = None;
    }
    if let Some(drag) = s.menu.drag {
        dragged(s, drag, at);
        return true;
    }
    if right {
        act_on(s, BACK);
        return true;
    }
    if wheel != 0.0 {
        turned(s, wheel);
        return true;
    }
    let hit = paint::hit(at, view::place(s));
    let mut changed = false;
    if moves && let Some(hit) = hit {
        changed = hover(s, hit.what);
    }
    if left {
        click(s, hit, at);
        changed = true;
    }
    changed
}

/// The wheel turned by `notches`, down positive: the list goes, or the cursor of an opened list of values.
fn turned(s: &mut State, notches: f32) {
    match s.menu.values {
        Some((item, at)) => {
            let last = values(s, item).map_or(0, |v| v.0.len().saturating_sub(1));
            let to = (at as f32 + notches).round().clamp(0.0, last as f32) as usize;
            s.menu.values = Some((item, to));
        }
        None if s.menu.dialog.is_none() => paint::scroll(notches * NOTCH_ROWS),
        None => {}
    }
}

/// The pointer came over `what`: whether something else is picked by it.
fn hover(s: &mut State, what: Hot) -> bool {
    match (what, s.menu.dialog, s.menu.values) {
        (Hot::Button(b), Some((ask, at)), _) if b < ask.buttons() && b != at => s.menu.dialog = Some((ask, b)),
        (Hot::Value(v), None, Some((item, at))) if v != at => s.menu.values = Some((item, v)),
        (Hot::Row(r) | Hot::Less(r) | Hot::More(r) | Hot::Press(r) | Hot::Track { row: r, .. }, None, None) => {
            let n = items(s).len();
            if r >= n || r == cursor(s, n) {
                return false;
            }
            set_cursor(s, r);
        }
        _ => return false,
    }
    true
}

/// The left button came down at `at`, on `hit` or on nothing.
fn click(s: &mut State, hit: Option<Hit>, at: [f32; 2]) {
    let what = hit.map(|h| h.what);
    if let Some((ask, _)) = s.menu.dialog {
        if let Some(Hot::Button(b)) = what {
            answer(s, ask, b);
        }
        return;
    }
    if let Some((item, _)) = s.menu.values.take() {
        // Beside the list it only closes.
        if let Some(Hot::Value(v)) = what {
            pick_value(s, item, v);
        }
        return;
    }
    let row = match what {
        Some(Hot::Row(r) | Hot::Less(r) | Hot::More(r) | Hot::Press(r) | Hot::Track { row: r, .. }) => r,
        Some(Hot::Tab(tab)) if tab < TABS => return turn_to(s, tab),
        Some(Hot::Action(a)) => return action(s, a),
        Some(Hot::Crumb) => return s.menu.page = None,
        Some(Hot::Bar { y0, y1 }) => {
            let drag = Drag::Bar { y0, y1 };
            s.menu.drag = Some(drag);
            return dragged(s, drag, at);
        }
        _ => return,
    };
    let Some(&item) = items(s).get(row) else { return };
    set_cursor(s, row);
    match hit.map(|h| (h.what, h.rect)) {
        Some((Hot::Less(_), _)) => turn(s, item, true),
        Some((Hot::More(_), _)) => turn(s, item, false),
        Some((Hot::Press(_), _)) => press_button(s, item),
        Some((Hot::Track { x0, x1, .. }, _)) => {
            let drag = Drag::Track { row, x0, x1 };
            s.menu.drag = Some(drag);
            dragged(s, drag, at);
        }
        // An add-on's row opens its page: its switch, at the row's right end, is thrown there.
        Some((_, r)) if matches!(item, Item::Addon(_)) && at[0] > r.x1 - SWITCH_WIDE * r.h() => set_switch(s, item, None),
        _ => confirm(s, item),
    }
}

/// How wide the switch at the end of an add-on's row is taken to be, in the row's heights.
const SWITCH_WIDE: f32 = 1.8;

/// Where `v` is between `from` and `to`, 0 to 1.
fn share(v: f32, from: f32, to: f32) -> f32 {
    if to > from { ((v - from) / (to - from)).clamp(0.0, 1.0) } else { 0.0 }
}

/// The pointer is at `at` with the left button on `drag`.
fn dragged(s: &mut State, drag: Drag, at: [f32; 2]) {
    let (row, to) = match drag {
        Drag::Bar { y0, y1 } => return paint::scroll_to(share(at[1], y0, y1)),
        Drag::Track { row, x0, x1 } => (row, share(at[0], x0, x1)),
    };
    let Some(&item) = items(s).get(row) else { return };
    if let Item::Own(row) = item {
        own(s, row, Press::To(to));
    } else if let Some((names, set)) = values(s, item) {
        let v = (to * (names.len() - 1) as f32).round() as usize;
        if v != set {
            pick_value(s, item, v);
        }
    }
}

/// What the tests (`super::menu_tests`) see and do.
#[cfg(test)]
pub(super) mod seen {
    use super::*;

    pub(crate) use super::controls::{Capture, Got, Of};
    pub(crate) use super::options::{card_refuses, rumble_step};
    pub(crate) use super::paint::{put_hits, scrolls};
    pub(crate) use super::pause::ASKED as LEFT_PAUSE;
    pub(crate) use super::pointer::MOUSE;
    pub(crate) use super::same_row;
    pub(crate) use super::start::{End, Presses, Signs, start_due};

    pub(crate) const PAGES: [usize; TABS] = [GAME, PICTURE, QUALITY, ADDONS, CONTROLS];

    /// Does what waits for the drawing thread.
    pub(crate) fn settle() {
        work(super::paint::take_jobs());
    }

    /// No menu and no pointer, whatever the test before left.
    pub(crate) fn reset() {
        *state() = None;
        OPEN.store(false, Relaxed);
        *MOUSE.lock().unwrap_or_else(|e| e.into_inner()) = Mouse::default();
        super::paint::take_jobs();
        pointer::wheel();
        scrolls();
    }

    /// The menu as it was last given to the drawing thread, the thread's work done first.
    pub(crate) fn view() -> larp_ui::menu::View {
        settle();
        super::paint::left().expect("the menu is open")
    }

    /// The control of the row called `label`.
    pub(crate) fn control(label: &str) -> Control {
        let v = view();
        let row = v.rows.iter().find(|r| r.label == label);
        row.unwrap_or_else(|| panic!("no row {label} among {:?}", v.rows.iter().map(|r| &r.label).collect::<Vec<_>>())).control.clone()
    }

    /// Puts the cursor onto the row called `label`.
    pub(crate) fn go_to(label: &str) {
        let at = view().rows.iter().position(|r| r.label == label).expect("the row");
        let mut guard = state();
        let s = guard.as_mut().unwrap();
        set_cursor(s, at);
        show(s);
    }
}
