//! A trainer menu in the style of the game's own menus: a vertical list with a title, a subtitle
//! with the position ("3/25"), one highlighted row, toggles with a check box, submenus marked "›",
//! and an optional search field at the top of a page.
//!
//! This module is only the menu's state: it turns key presses into [`Input`], keeps the pages,
//! selection, scrolling and search text, reports what the player chose as [`Event`]s, and
//! describes what to show as a [`View`]. Drawing the view is separate.

use alloc::string::String;
use alloc::vec::Vec;
use core::sync::atomic::{AtomicBool, Ordering::Relaxed};

use zrox_rt::keys::{Chord, Key};

use crate::{Game, Result};

/// A mod's menu, registered with [`Mod::menu`](crate::Mod::menu). Z-ROX opens and closes the menu
/// with its key, feeds it the player's key presses while it is open, and shows it on screen.
pub trait MenuHandler {
    /// The first page, when the player opens the menu.
    fn open(&mut self, g: &Game<'_>) -> Result<Page>;
    /// Reacts to what the player chose: run something, [`Menu::push`] a page, update rows after a
    /// search, or [`Menu::close`].
    fn event(&mut self, g: &Game<'_>, menu: &mut Menu, event: Event) -> Result<()>;
    /// The player closed the menu (its key, or Back on the first page; a row that closes it too):
    /// `was` is the menu as it stood, every page with its highlighted row. Not called for a text
    /// prompt, nor when the mod is unloaded.
    fn closed(&mut self, _g: &Game<'_>, _was: &Menu) -> Result<()> {
        Ok(())
    }
    /// The menu was just opened on [`MenuHandler::open`]'s page: the handler may put the player
    /// back where the menu was ([`MenuHandler::closed`]) by pushing pages. It must leave the menu open.
    fn reopened(&mut self, _g: &Game<'_>, _menu: &mut Menu) -> Result<()> {
        Ok(())
    }
}

/// What the player did in the menu.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Input {
    /// Point at a row within the currently visible list.
    Hover(usize),
    /// Select a row within the currently visible list.
    Click(usize),
    Up,
    Down,
    PageUp,
    PageDown,
    Select,
    /// Back one page (closes the menu on the first page).
    Back,
    /// A character typed into the page's search field.
    Char(char),
    /// Deletes the last character of the search field, or goes back if it is empty.
    Erase,
    /// Starts a search on the page (the Caps Lock key): from then on typed characters go to it.
    /// Given again while the search is on, it ends it.
    Search,
    /// Starts a search on the page like [`Input::Search`], but never ends one (`/`, F3, D-pad right,
    /// a click on the menu's banner): while a search is on it does nothing.
    StartSearch,
    /// A click on the page bar: back one page, except while a search is on (the bar shows it then).
    BarClick,
    /// A key, with the modifiers held, pressed on a page that catches keys ([`Page::catching_keys`]).
    Key(Chord),
    /// Controller buttons (XInput bits: one, or several held together) pressed on such a page.
    PadButton(u16),
}

impl Input {
    /// The menu input for a key press, if the key means one. Letters, digits, space, `-` (Minus or
    /// NumpadSubtract), `.` (Period or NumpadDecimal) and `,` type into the search field.
    pub fn from_key(key: Key, shift: bool) -> Option<Input> {
        Some(match key {
            Key::Up | Key::Numpad8 => Input::Up,
            Key::Down | Key::Numpad2 => Input::Down,
            Key::PageUp => Input::PageUp,
            Key::PageDown => Input::PageDown,
            Key::Enter | Key::Numpad5 => Input::Select,
            Key::Escape | Key::Numpad0 => Input::Back,
            Key::Backspace => Input::Erase,
            Key::CapsLock => Input::Search,
            Key::Slash | Key::F3 => Input::StartSearch,
            Key::Space => Input::Char(' '),
            Key::Minus if shift => Input::Char('_'),
            Key::Minus | Key::NumpadSubtract => Input::Char('-'),
            Key::Period | Key::NumpadDecimal => Input::Char('.'),
            Key::Comma => Input::Char(','),
            k if k == BIND_KEY => Input::Key(Chord::new(k)),
            k => {
                let vk = k.vk();
                match vk {
                    b'0'..=b'9' => Input::Char(vk as char),
                    b'A'..=b'Z' => Input::Char(if shift { vk as char } else { vk.to_ascii_lowercase() as char }),
                    _ => return None,
                }
            }
        })
    }
}

/// What a row does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RowKind {
    /// Selecting it runs something.
    Action,
    /// Selecting it opens another page.
    Submenu,
    /// An on/off setting, shown with a check box.
    Toggle(bool),
}

/// One row of a page.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row {
    pub label: String,
    /// Shown on the right of the row (e.g. a vehicle's make).
    pub detail: String,
    pub kind: RowKind,
    /// Shown under the list while the row is highlighted.
    pub description: String,
}

impl Row {
    pub fn action(label: impl Into<String>) -> Self {
        Self::new(label, RowKind::Action)
    }
    pub fn submenu(label: impl Into<String>) -> Self {
        Self::new(label, RowKind::Submenu)
    }
    pub fn toggle(label: impl Into<String>, on: bool) -> Self {
        Self::new(label, RowKind::Toggle(on))
    }
    fn new(label: impl Into<String>, kind: RowKind) -> Self {
        Self {
            label: label.into(),
            detail: String::new(),
            kind,
            description: String::new(),
        }
    }
    pub fn detail(mut self, detail: impl Into<String>) -> Self {
        self.detail = detail.into();
        self
    }
    pub fn description(mut self, description: impl Into<String>) -> Self {
        self.description = description.into();
        self
    }
}

/// Whether typing starts a search at once on every page. Off, a search starts with [`Input::Search`]
/// (the Caps Lock key): letters are also how a player on the keyboard moves, and the menu can be open
/// while they do.
static TYPE_TO_SEARCH: AtomicBool = AtomicBool::new(false);
/// Whether the game keeps its controls while the menu is open (all but the menu's own buttons).
/// Off, nothing reaches the game while the menu is open.
static GAME_KEEPS_CONTROLS: AtomicBool = AtomicBool::new(false);

/// Lets the game keep its controls while the menu is open (`true`), or holds every game action back
/// so keys and buttons only drive the menu (`false`, the default).
pub fn set_game_keeps_controls(keeps: bool) {
    GAME_KEEPS_CONTROLS.store(keeps, Relaxed);
}

pub fn game_keeps_controls() -> bool {
    GAME_KEEPS_CONTROLS.load(Relaxed)
}

/// Whether the menu leaves the mouse alone (keyboard and controller only): it never touches the
/// cursor, its clip or capture, or the window's mouse messages.
static MOUSE_UNUSED: AtomicBool = AtomicBool::new(false);

/// The menu leaves the mouse alone (`true`) or takes it while it is open (`false`, the default).
/// Switched on while the menu has the cursor, the cursor is given back at the next step.
pub fn set_mouse_unused(unused: bool) {
    MOUSE_UNUSED.store(unused, Relaxed);
}

pub fn mouse_unused() -> bool {
    MOUSE_UNUSED.load(Relaxed)
}

/// Whether the menu is on screen, and whether it is taking text (for code outside the menu).
static ON_SCREEN: AtomicBool = AtomicBool::new(false);
static TYPING: AtomicBool = AtomicBool::new(false);

/// Switches "typing starts a search at once" on or off (off by default: Caps Lock starts one). Search
/// lists and text prompts always take text.
pub fn set_type_to_search(on: bool) {
    TYPE_TO_SEARCH.store(on, Relaxed);
}

pub fn type_to_search() -> bool {
    TYPE_TO_SEARCH.load(Relaxed)
}

/// Whether this mod's menu (or a text prompt of it) is on screen right now.
pub fn on_screen() -> bool {
    ON_SCREEN.load(Relaxed)
}

/// Whether the menu is taking typed text right now: a search with text in it, or a text prompt.
pub fn typing() -> bool {
    TYPING.load(Relaxed)
}

pub(crate) fn publish(open: bool, typing: bool) {
    ON_SCREEN.store(open, Relaxed);
    TYPING.store(open && typing, Relaxed);
}

/// A page: a titled list of rows. Every page can be searched: after [`Input::Search`] (Caps Lock), typing
/// shows only the rows that match (the menu does that itself), unless the page has a search field
/// of its own ([`Page::with_search`]), whose text goes to the owner as [`Event::Search`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Page {
    /// Identifies the page to the code that owns the menu.
    pub id: u32,
    pub title: String,
    /// Every row of the page. The row numbers in events are positions in this list, also while
    /// typed text hides some of them.
    pub rows: Vec<Row>,
    /// `Some` for a page with a search field of its own (the text typed so far).
    pub search: Option<String>,
    /// Shows the search field while it is still empty (a text prompt, a list made to be searched).
    /// Other pages show their title until something is typed.
    pub show_empty_search: bool,
    /// The page catches the next key or controller button whole ([`Event::Key`],
    /// [`Event::PadButton`]) instead of reading it as a menu press; Escape still goes back.
    pub catch_keys: bool,
    /// Shown as a panel in the middle of the screen (round 7: the in-game Settings).
    pub centred: bool,
    /// What was typed on a page without a search field: only the rows matching it are on show.
    filter: String,
    /// A search was started on this page and takes what is typed.
    searching: bool,
    /// The highlighted row and the first one on screen, as positions among the rows on show.
    selected: usize,
    top: usize,
}

impl Page {
    pub fn new(id: u32, title: impl Into<String>, rows: Vec<Row>) -> Self {
        Self {
            id,
            title: title.into(),
            rows,
            search: None,
            show_empty_search: false,
            catch_keys: false,
            centred: false,
            filter: String::new(),
            searching: false,
            selected: 0,
            top: 0,
        }
    }

    /// Gives the page a search field of its own: the owner gets what is typed as [`Event::Search`]
    /// and sets the rows. The field shows from the start.
    pub fn with_search(mut self) -> Self {
        self.search = Some(String::new());
        self.show_empty_search = true;
        self
    }

    /// Shows the page as a panel in the middle of the screen instead of at the left.
    pub fn centred(mut self) -> Self {
        self.centred = true;
        self
    }

    /// Makes the page catch the next key or controller button (a "press a key" page).
    pub fn catching_keys(mut self) -> Self {
        self.catch_keys = true;
        self
    }

    /// Like [`Page::with_search`], but the page shows its title until something is typed.
    pub fn with_quiet_search(mut self) -> Self {
        self.search = Some(String::new());
        self.show_empty_search = false;
        self
    }

    /// Replaces the rows (e.g. after the search changed), keeping the selection in range.
    pub fn set_rows(&mut self, rows: Vec<Row>) {
        self.rows = rows;
        self.fit();
    }

    /// The rows on show, as positions in `rows`: all of them, or the ones matching the typed text
    /// (every typed word must be in the row's label or detail; capitals don't matter).
    fn shown(&self) -> Vec<usize> {
        if self.filter.is_empty() || self.search.is_some() {
            return (0..self.rows.len()).collect();
        }
        let words: Vec<String> = self.filter.split_whitespace().map(str::to_lowercase).collect();
        self.rows
            .iter()
            .enumerate()
            .filter(|(_, r)| {
                let (label, detail) = (r.label.to_lowercase(), r.detail.to_lowercase());
                words.iter().all(|w| label.contains(w.as_str()) || detail.contains(w.as_str()))
            })
            .map(|(i, _)| i)
            .collect()
    }

    /// Keeps the selection in range, scrolls so it is visible and the window is as full as the
    /// rows on show allow.
    fn fit(&mut self) {
        let n = self.shown().len();
        self.selected = self.selected.min(n.saturating_sub(1));
        self.top = self.first(n);
    }

    /// The first row on screen of `n` on show, by [`Page::fit`]'s rule. C3MENU3: asked again whenever the
    /// window matters, since its height can change under a page that stands ([`set_visible_rows`]).
    fn first(&self, n: usize) -> usize {
        let (visible, selected) = (visible_rows(), self.selected.min(n.saturating_sub(1)));
        let top = if selected < self.top {
            selected
        } else if selected >= self.top + visible {
            selected + 1 - visible
        } else {
            self.top
        };
        top.min(n.saturating_sub(visible))
    }

    /// The highlighted row, as a position in `rows` (0 on an empty page).
    pub fn selected(&self) -> usize {
        self.shown().get(self.selected).copied().unwrap_or(0)
    }

    /// Highlights row `row` of `rows`. Typed text that hides the row is cleared.
    pub fn select(&mut self, row: usize) {
        if !self.shown().contains(&row) {
            self.filter.clear();
            self.searching = false;
        }
        if let Some(at) = self.shown().iter().position(|&i| i == row) {
            self.selected = at;
        }
        self.fit();
    }

    /// The text typed on this page so far: its own search field's, or the menu's filter.
    pub fn typed(&self) -> &str {
        self.search.as_deref().unwrap_or(&self.filter)
    }

    /// Clears what was typed and ends the search (the owner of a page with its own search field
    /// sets the rows).
    pub fn clear_typed(&mut self) {
        self.searching = false;
        self.filter.clear();
        if let Some(s) = &mut self.search {
            s.clear();
        }
        self.selected = 0;
        self.top = 0;
    }

    /// Whether the page is taking text: a prompt or search list, a search that was started, or
    /// text that has been typed.
    pub fn typing(&self) -> bool {
        (self.search.is_some() && self.show_empty_search) || self.searching || !self.typed().is_empty()
    }
}

/// What the player chose.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Event {
    /// Selected an action or submenu row (`page` id, row index). For a submenu the owner pushes the
    /// next page with [`Menu::push`].
    Selected { page: u32, row: usize },
    /// Flipped a toggle row; the row already shows the new state.
    Toggled { page: u32, row: usize, on: bool },
    /// The search text of a page changed; the owner updates its rows with [`Page::set_rows`].
    Search { page: u32, text: String },
    /// A key was pressed on a page that catches keys: the key with the modifiers held with it.
    Key { page: u32, key: Chord },
    /// Controller buttons were pressed on a page that catches keys: one XInput bit, or the bits
    /// of the buttons held together.
    PadButton { page: u32, button: u16 },
    /// The menu was closed.
    Closed,
}

/// How many rows a page shows at once in the menu's movie; more scroll.
pub const VISIBLE_ROWS: usize = 10;
/// C3MENU3: how many it shows now: as many as a host that draws the menu has room for (host_view.rs),
/// the movie's ten otherwise.
#[cfg_attr(test, allow(dead_code))]
static VISIBLE_NOW: core::sync::atomic::AtomicUsize = core::sync::atomic::AtomicUsize::new(VISIBLE_ROWS);

// Unit tests run in parallel: each has its own, so that one that changes it does not move another's page.
#[cfg(test)]
std::thread_local! {
    static T_VISIBLE: core::cell::Cell<usize> = const { core::cell::Cell::new(VISIBLE_ROWS) };
}

pub fn visible_rows() -> usize {
    #[cfg(test)]
    return T_VISIBLE.with(|c| c.get());
    #[cfg(not(test))]
    VISIBLE_NOW.load(Relaxed)
}

pub(crate) fn set_visible_rows(rows: usize) {
    let rows = rows.max(1);
    #[cfg(test)]
    T_VISIBLE.with(|c| c.set(rows));
    #[cfg(not(test))]
    VISIBLE_NOW.store(rows, Relaxed);
}

/// The longest search text.
pub const MAX_SEARCH: usize = 40;
/// The key that asks to give the highlighted row a key of its own: it comes to the menu's owner
/// as [`Event::Key`] on any page, with the row still highlighted (on a page that catches keys it
/// is just the key caught). While the menu is open the controller's Y does the same.
pub const BIND_KEY: Key = Key::Insert;

/// The menu: a stack of pages, open or closed.
#[derive(Clone, Debug, Default)]
pub struct Menu {
    pages: Vec<Page>,
    /// The pages the menu had when it last closed, until [`Menu::take_left`] takes them.
    left: Vec<Page>,
}

impl Menu {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn is_open(&self) -> bool {
        !self.pages.is_empty()
    }

    /// How many pages are open, one on top of the other (0: the menu is closed).
    pub fn depth(&self) -> usize {
        self.pages.len()
    }

    /// The open pages, the first page first and the page on show last (each with its selected
    /// row: the one that opened the page above it).
    pub fn pages(&self) -> &[Page] {
        &self.pages
    }

    /// Opens the menu on `page`, closing whatever was open.
    pub fn open(&mut self, page: Page) {
        self.pages.clear();
        self.pages.push(page);
    }

    pub fn close(&mut self) {
        if !self.pages.is_empty() {
            self.left = core::mem::take(&mut self.pages);
        }
    }

    /// The menu as it stood when it last closed (every page with its highlighted row), once:
    /// `None` when it was not closed since the last call.
    pub fn take_left(&mut self) -> Option<Menu> {
        (!self.left.is_empty()).then(|| Menu { pages: core::mem::take(&mut self.left), left: Vec::new() })
    }

    /// Opens a page on top of the current one. Text typed to filter the current page is cleared, so
    /// coming back shows the whole page again, on the row that was chosen.
    pub fn push(&mut self, page: Page) {
        if let Some(under) = self.pages.last_mut() {
            if under.search.is_none() && (under.searching || !under.filter.is_empty()) {
                let row = under.selected();
                under.filter.clear();
                under.searching = false;
                under.select(row);
            }
        }
        self.pages.push(page);
    }

    /// Goes back to the page under the current one (the first page stays).
    pub fn pop(&mut self) {
        if self.pages.len() > 1 {
            self.pages.pop();
        }
    }

    /// The page being shown.
    pub fn page(&self) -> Option<&Page> {
        self.pages.last()
    }

    pub fn page_mut(&mut self) -> Option<&mut Page> {
        self.pages.last_mut()
    }

    /// The page with this id wherever it is in the stack (the nearest to the top), to bring a page
    /// under the one on show up to date.
    pub fn find_page_mut(&mut self, id: u32) -> Option<&mut Page> {
        self.pages.iter_mut().rev().find(|p| p.id == id)
    }

    /// Applies one input.
    pub fn input(&mut self, input: Input) -> Option<Event> {
        let page = self.pages.last_mut()?;
        let shown = page.shown();
        let n = shown.len();
        page.selected = page.selected.min(n.saturating_sub(1));
        page.top = page.first(n);
        let input = match input {
            Input::Hover(row) | Input::Click(row) => {
                if row >= visible_rows() || page.top + row >= n { return None; }
                page.selected = page.top + row;
                if matches!(input, Input::Hover(_)) { return None; }
                Input::Select
            }
            // The search key again ends the search it started, like Escape.
            Input::Search if page.searching => Input::Back,
            // The other ways to start a search leave a search that is on alone (typed keys go to it).
            Input::StartSearch if page.searching => return None,
            Input::StartSearch => Input::Search,
            // The bar shows the search while one is on: a click there stays.
            Input::BarClick if page.searching => return None,
            Input::BarClick => Input::Back,
            other => other,
        };
        match input {
            Input::Key(key) => return (page.catch_keys || key.key == BIND_KEY).then_some(Event::Key { page: page.id, key }),
            Input::PadButton(button) => return page.catch_keys.then_some(Event::PadButton { page: page.id, button }),
            Input::Up if n > 0 => page.selected = (page.selected + n - 1) % n,
            Input::Down if n > 0 => page.selected = (page.selected + 1) % n,
            Input::PageUp => page.selected = page.selected.saturating_sub(visible_rows()),
            Input::PageDown if n > 0 => page.selected = (page.selected + visible_rows()).min(n - 1),
            Input::Select if n > 0 => {
                let (id, row) = (page.id, shown[page.selected]);
                let r = &mut page.rows[row];
                return Some(match r.kind {
                    RowKind::Toggle(on) => {
                        r.kind = RowKind::Toggle(!on);
                        Event::Toggled { page: id, row, on: !on }
                    }
                    RowKind::Action | RowKind::Submenu => Event::Selected { page: id, row },
                });
            }
            Input::Search => {
                // A search list or text prompt is taking text already.
                if !(page.search.is_some() && page.show_empty_search) && !page.catch_keys {
                    page.searching = true;
                }
                return None;
            }
            Input::Char(c) => {
                let own = page.search.is_some();
                if !(own && page.show_empty_search) && !page.searching {
                    if !type_to_search() {
                        return None;
                    }
                    page.searching = true;
                }
                let text = match page.search.as_mut() {
                    Some(search) => search,
                    None => &mut page.filter,
                };
                if text.chars().count() >= MAX_SEARCH || (c == ' ' && text.is_empty()) {
                    return None;
                }
                text.push(c);
                let text = text.clone();
                page.selected = 0;
                page.top = 0;
                return own.then(|| Event::Search { page: page.id, text });
            }
            Input::Erase if page.search.is_none() && !page.filter.is_empty() => {
                page.filter.pop();
                page.selected = 0;
                page.top = 0;
                return None;
            }
            Input::Erase if page.search.as_ref().is_some_and(|s| !s.is_empty()) => {
                let search = page.search.as_mut()?;
                search.pop();
                page.selected = 0;
                page.top = 0;
                return Some(Event::Search { page: page.id, text: search.clone() });
            }
            // Nothing left to erase in a started search: Backspace ends it; so does Escape, which also
            // takes the typed text away. The page stays.
            Input::Erase if page.searching => {
                page.searching = false;
                return None;
            }
            Input::Back if page.searching => {
                let had = !page.typed().is_empty();
                let own = page.search.is_some();
                page.clear_typed();
                return (own && had).then(|| Event::Search { page: page.id, text: String::new() });
            }
            Input::Back | Input::Erase => {
                if self.pages.len() > 1 {
                    self.pages.pop();
                    return None;
                }
                // The first page: the menu closes (and keeps where it was, see `take_left`).
                self.close();
                return Some(Event::Closed);
            }
            _ => return None,
        }
        page.fit();
        None
    }

    /// What to draw, or `None` while the menu is closed.
    pub fn view(&self) -> Option<View> {
        let page = self.pages.last()?;
        let shown = page.shown();
        let n = shown.len();
        let selected = page.selected.min(n.saturating_sub(1));
        let top = page.first(n);
        let end = (top + visible_rows()).min(n);
        let rows: Vec<Row> = shown[top..end].iter().map(|&i| page.rows[i].clone()).collect();
        // The search field shows once there is text in it; a prompt or search list shows it empty too.
        let typed = page.typed();
        let search = (!typed.is_empty() || page.searching || (page.search.is_some() && page.show_empty_search)).then(|| String::from(typed));
        Some(View {
            title: page.title.clone(),
            search,
            highlighted: (!rows.is_empty()).then(|| selected - top),
            position: if n == 0 { 0 } else { selected + 1 },
            count: n,
            description: shown.get(selected).map(|&i| page.rows[i].description.clone()).unwrap_or_default(),
            rows,
            centred: page.centred,
        })
    }
}

/// What the menu shows right now.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct View {
    pub title: String,
    /// The search field's text, for a page with one.
    pub search: Option<String>,
    /// The visible rows (at most [`visible_rows`]).
    pub rows: Vec<Row>,
    /// Which of `rows` is highlighted.
    pub highlighted: Option<usize>,
    /// The highlighted row's position in the whole page (1-based; 0 when empty) and the row count,
    /// for the "3/25" counter.
    pub position: usize,
    pub count: usize,
    /// The highlighted row's description.
    pub description: String,
    /// The page on top is shown as a centred panel.
    pub centred: bool,
}

#[cfg(test)]
mod tests {
    use super::*;
    use alloc::format;
    use alloc::vec;

    fn rows(n: usize) -> Vec<Row> {
        (0..n).map(|i| Row::action(format!("row {i}"))).collect()
    }

    /// C3MENU3: the menu moves from the movie's ten rows to a host's twelve and back while a page stands: the
    /// picked row stays in view, and a click takes the row it is on.
    #[test]
    fn the_window_can_grow_and_shrink_under_a_page() {
        let mut m = Menu::new();
        m.open(Page::new(1, "Page", rows(14)));
        for _ in 0..13 {
            m.input(Input::Down);
        }
        let seen = |m: &Menu| m.view().map(|v| (v.rows[0].label.clone(), v.rows.len(), v.highlighted)).unwrap();
        assert_eq!(seen(&m), ("row 4".into(), 10, Some(9)));
        set_visible_rows(12);
        assert_eq!(seen(&m), ("row 2".into(), 12, Some(11)), "as full as the rows allow");
        assert_eq!(m.input(Input::Click(0)), Some(Event::Selected { page: 1, row: 2 }), "the row on show, not the one before");
        assert_eq!(m.input(Input::Hover(11)), None);
        assert_eq!(seen(&m), ("row 2".into(), 12, Some(11)));
        assert_eq!(m.input(Input::Click(12)), None, "no thirteenth");
        set_visible_rows(10);
        assert_eq!(seen(&m), ("row 4".into(), 10, Some(9)), "the picked row is still in view");
        m.input(Input::PageUp);
        assert_eq!(m.view().unwrap().position, 4);
    }

    #[test]
    fn keys_map_to_inputs() {
        assert_eq!(Input::from_key(Key::Down, false), Some(Input::Down));
        assert_eq!(Input::from_key(Key::Numpad5, false), Some(Input::Select));
        assert_eq!(Input::from_key(Key::B, false), Some(Input::Char('b')));
        assert_eq!(Input::from_key(Key::B, true), Some(Input::Char('B')));
        assert_eq!(Input::from_key(Key::D9, false), Some(Input::Char('9')));
        assert_eq!(Input::from_key(Key::F5, false), None);
        assert_eq!(Input::from_key(Key::CapsLock, false), Some(Input::Search));
        assert_eq!(Input::from_key(Key::Tab, false), None, "Tab is the game's map: not the menu's");
        assert_eq!(Input::from_key(Key::Slash, false), Some(Input::StartSearch));
        assert_eq!(Input::from_key(Key::F3, false), Some(Input::StartSearch));
        assert_eq!(Input::from_key(Key::F3, true), Some(Input::StartSearch));
        assert_eq!(Key::Slash.vk(), 0xBF, "VK_OEM_2");
    }

    #[test]
    fn other_search_keys_start_a_search_and_never_end_one() {
        let mut m = Menu::new();
        m.open(Page::new(1, "Main", rows(12)).with_quiet_search());
        assert_eq!(m.input(Input::StartSearch), None);
        assert_eq!(m.view().unwrap().search.as_deref(), Some(""), "the empty search field shows");
        assert_eq!(m.input(Input::Char('1')), Some(Event::Search { page: 1, text: "1".into() }));
        // While it is on, `/`, F3, the pad and the banner do nothing: typed keys go to the search.
        assert_eq!(m.input(Input::StartSearch), None);
        assert_eq!(m.view().unwrap().search.as_deref(), Some("1"));
        assert_eq!(m.input(Input::Char('0')), Some(Event::Search { page: 1, text: "10".into() }));
        // A click on the bar (showing the search) stays on the page with the search.
        assert_eq!(m.input(Input::BarClick), None);
        assert_eq!((m.depth(), m.view().unwrap().search.as_deref()), (1, Some("10")));
        // Caps Lock still ends it, like Escape.
        assert_eq!(m.input(Input::Search), Some(Event::Search { page: 1, text: String::new() }));
        assert_eq!(m.view().unwrap().search, None);
        // No search on: the bar goes back (on the first page it closes the menu).
        m.push(Page::new(2, "Weapons", rows(3)));
        assert_eq!(m.input(Input::BarClick), None);
        assert_eq!(m.page().unwrap().id, 1);
        assert_eq!(m.input(Input::BarClick), Some(Event::Closed));
    }

    #[test]
    fn start_search_leaves_search_lists_and_key_pages_alone() {
        let mut m = Menu::new();
        m.open(Page::new(1, "Main", rows(3)));
        m.push(Page::new(2, "Spawn vehicle", rows(30)).with_search());
        assert_eq!(m.input(Input::StartSearch), None);
        assert_eq!(m.input(Input::Char('b')), Some(Event::Search { page: 2, text: "b".into() }), "it takes text anyway");
        m.push(Page::new(3, "Press a key", rows(1)).catching_keys());
        assert_eq!(m.input(Input::StartSearch), None);
        assert_eq!(m.view().unwrap().search, None, "a page that catches keys gets no search");
        // A plain page: the search filters it.
        m.open(Page::new(4, "List", rows(25)));
        m.input(Input::StartSearch);
        m.input(Input::Char('2'));
        m.input(Input::Char('4'));
        assert_eq!(m.view().unwrap().count, 1);
    }

    #[test]
    fn mouse_hover_and_click_use_visible_rows_after_scrolling() {
        let mut menu = Menu::new();
        menu.open(Page::new(7, "Main", rows(25)));
        menu.input(Input::PageDown);
        assert_eq!(menu.page().unwrap().top, 1);
        assert_eq!(menu.input(Input::Hover(2)), None);
        assert_eq!(menu.page().unwrap().selected(), 3);
        assert_eq!(menu.input(Input::Click(2)), Some(Event::Selected { page: 7, row: 3 }));
        assert_eq!(menu.input(Input::Click(10)), None);
    }

    #[test]
    fn mouse_click_toggles_exact_row_and_ignores_empty_space() {
        let mut menu = Menu::new();
        menu.open(Page::new(2, "Player", vec![Row::action("Heal"), Row::toggle("Infinite stamina", false)]));
        assert_eq!(menu.input(Input::Click(1)), Some(Event::Toggled { page: 2, row: 1, on: true }));
        assert_eq!(menu.input(Input::Click(1)), Some(Event::Toggled { page: 2, row: 1, on: false }));
        assert_eq!(menu.input(Input::Click(2)), None);
    }

    #[test]
    fn moving_wraps_and_scrolls() {
        let mut m = Menu::new();
        m.open(Page::new(1, "Main", rows(25)));
        assert_eq!(m.input(Input::Up), None);
        let v = m.view().unwrap();
        assert_eq!((v.position, v.count, v.highlighted), (25, 25, Some(9)), "wrapped to the last row");
        assert_eq!(v.rows[0].label, "row 15");
        m.input(Input::Down);
        let v = m.view().unwrap();
        assert_eq!((v.position, v.highlighted, v.rows[0].label.as_str()), (1, Some(0), "row 0"));
        m.input(Input::PageDown);
        m.input(Input::PageDown);
        let v = m.view().unwrap();
        assert_eq!((v.position, v.highlighted), (21, Some(9)));
        m.input(Input::PageDown);
        assert_eq!(m.view().unwrap().position, 25, "page down stops at the end");
    }

    #[test]
    fn select_toggle_and_submenu() {
        let mut m = Menu::new();
        m.open(Page::new(1, "Main", vec![Row::submenu("Spawn vehicle"), Row::toggle("Invincible", false)]));
        assert_eq!(m.input(Input::Select), Some(Event::Selected { page: 1, row: 0 }));
        m.input(Input::Down);
        assert_eq!(m.input(Input::Select), Some(Event::Toggled { page: 1, row: 1, on: true }));
        assert_eq!(m.view().unwrap().rows[1].kind, RowKind::Toggle(true));
        assert_eq!(m.input(Input::Select), Some(Event::Toggled { page: 1, row: 1, on: false }));
    }

    #[test]
    fn search_typing_and_erasing() {
        let mut m = Menu::new();
        m.open(Page::new(1, "Main", rows(3)));
        m.push(Page::new(2, "Spawn vehicle", rows(30)).with_search());
        m.input(Input::Down);
        m.input(Input::Down);
        assert_eq!(m.input(Input::Char(' ')), None, "no leading space");
        assert_eq!(m.input(Input::Char('b')), Some(Event::Search { page: 2, text: "b".into() }));
        assert_eq!(m.view().unwrap().position, 1, "typing returns to the first match");
        assert_eq!(m.input(Input::Char('a')), Some(Event::Search { page: 2, text: "ba".into() }));
        m.page_mut().unwrap().set_rows(rows(2));
        assert_eq!(m.view().unwrap().search.as_deref(), Some("ba"));
        assert_eq!(m.input(Input::Erase), Some(Event::Search { page: 2, text: "b".into() }));
        assert_eq!(m.input(Input::Erase), Some(Event::Search { page: 2, text: String::new() }));
        assert_eq!(m.input(Input::Erase), None, "empty search: back to the first page");
        assert_eq!(m.page().unwrap().id, 1);
        assert_eq!(m.input(Input::Search), None, "Caps Lock starts a search on the first page");
        assert_eq!(m.input(Input::Char('x')), None, "the first page filters by itself: no event");
        assert_eq!(m.view().unwrap().count, 0, "no row has an x");
        assert_eq!(m.input(Input::Back), None, "Escape ends the search and stays on the page");
        assert_eq!(m.view().unwrap().count, 3);
        assert_eq!(m.input(Input::Back), Some(Event::Closed));
        assert!(!m.is_open() && m.view().is_none());
    }

    #[test]
    fn typing_filters_any_page_and_events_keep_the_row_numbers() {
        let mut m = Menu::new();
        m.open(Page::new(1, "Player", vec![
            Row::action("Heal"),
            Row::toggle("Invincible", false),
            Row::toggle("Infinite ammo", false),
            Row::toggle("Infinite stamina", false).detail("sprint"),
            Row::submenu("Body shape"),
        ]));
        assert_eq!(m.view().unwrap().search, None, "the title shows until a search starts");
        assert_eq!(m.input(Input::Search), None);
        assert_eq!(m.view().unwrap().search.as_deref(), Some(""), "the empty search field shows once Caps Lock was pressed");
        assert_eq!(m.input(Input::Char('I')), None);
        assert_eq!(m.input(Input::Char('n')), None);
        assert_eq!(m.input(Input::Char('f')), None);
        let v = m.view().unwrap();
        assert_eq!((v.search.as_deref(), v.count, v.position), (Some("Inf"), 2, 1));
        assert_eq!(v.rows[0].label, "Infinite ammo");
        m.input(Input::Down);
        assert_eq!(m.page().unwrap().selected(), 3);
        assert_eq!(m.input(Input::Select), Some(Event::Toggled { page: 1, row: 3, on: true }));
        assert_eq!(m.page().unwrap().rows[3].kind, RowKind::Toggle(true));
        m.input(Input::Down);
        assert_eq!(m.view().unwrap().position, 1, "wraps within the rows on show");
        assert_eq!(m.input(Input::Erase), None);
        assert_eq!(m.view().unwrap().count, 3, "in: Invincible and the two Infinite rows");
        for _ in 0..2 {
            m.input(Input::Erase);
        }
        let v = m.view().unwrap();
        assert_eq!((v.search.as_deref(), v.count), (Some(""), 5), "all text erased: still searching");
        assert_eq!(m.input(Input::Erase), None, "one more Backspace ends the search, the page stays");
        let v = m.view().unwrap();
        assert_eq!((v.search, v.count), (None, 5));
        // a word in the detail matches too; two words must both match
        m.input(Input::Search);
        for c in "sprint inf".chars() {
            m.input(Input::Char(c));
        }
        assert_eq!(m.view().unwrap().count, 1);
        assert_eq!(m.input(Input::Select), Some(Event::Toggled { page: 1, row: 3, on: false }));
    }

    #[test]
    fn opening_a_page_from_a_filtered_one_clears_the_filter_and_keeps_the_row() {
        let mut m = Menu::new();
        m.open(Page::new(1, "Player", rows(12)));
        m.input(Input::Search);
        for c in "row 11".chars() {
            m.input(Input::Char(c));
        }
        assert_eq!(m.input(Input::Select), Some(Event::Selected { page: 1, row: 11 }));
        m.push(Page::new(2, "Sub", rows(2)));
        assert_eq!(m.input(Input::Back), None);
        let v = m.view().unwrap();
        assert_eq!((v.search, v.count, v.position), (None, 12, 12));
        assert_eq!(m.input(Input::Erase), Some(Event::Closed), "nothing typed: Backspace goes back");
    }

    #[test]
    fn type_to_search_can_be_switched_off_and_select_finds_hidden_rows() {
        let mut m = Menu::new();
        m.open(Page::new(1, "Main", rows(30)));
        set_type_to_search(false);
        assert_eq!(m.input(Input::Char('9')), None);
        assert_eq!(m.view().unwrap().count, 30, "without Caps Lock, and with the switch off, typing does nothing");
        set_type_to_search(true);
        m.input(Input::Char('9'));
        set_type_to_search(false);
        assert_eq!(m.view().unwrap().count, 3, "with the switch on, typing starts the search by itself");
        m.page_mut().unwrap().select(4);
        let v = m.view().unwrap();
        assert_eq!((v.search, v.position, v.count), (None, 5, 30));
        m.page_mut().unwrap().select(25);
        let v = m.view().unwrap();
        assert_eq!((v.position, v.highlighted), (26, Some(9)));
    }

    #[test]
    fn quiet_search_shows_the_title_until_typed_and_still_tells_the_owner() {
        let mut m = Menu::new();
        m.open(Page::new(1, "Main", rows(3)).with_quiet_search());
        assert!(!m.page().unwrap().typing());
        assert_eq!(m.view().unwrap().search, None);
        assert_eq!(m.input(Input::Search), None);
        assert!(m.page().unwrap().typing());
        assert_eq!(m.input(Input::Char('a')), Some(Event::Search { page: 1, text: "a".into() }));
        assert_eq!(m.input(Input::Back), Some(Event::Search { page: 1, text: String::new() }), "Escape ends it and tells the owner");
        assert!(!m.page().unwrap().typing());
        // Caps Lock a second time ends the search too.
        m.input(Input::Search);
        assert_eq!(m.input(Input::Char('b')), Some(Event::Search { page: 1, text: "b".into() }));
        assert_eq!(m.input(Input::Search), Some(Event::Search { page: 1, text: String::new() }));
        assert!(!m.page().unwrap().typing());
        assert_eq!(m.view().unwrap().search, None);
        m.input(Input::Search);
        assert_eq!(m.input(Input::Char('a')), Some(Event::Search { page: 1, text: "a".into() }));
        assert!(m.page().unwrap().typing());
        assert_eq!(m.view().unwrap().search.as_deref(), Some("a"));
        m.page_mut().unwrap().clear_typed();
        assert_eq!(m.view().unwrap().search, None);
    }

    #[test]
    fn a_page_can_catch_the_next_key_or_controller_button() {
        let mut m = Menu::new();
        m.open(Page::new(1, "Keys", rows(3)));
        assert_eq!(m.input(Input::Key(Chord::new(Key::F7))), None, "an ordinary page doesn't catch keys");
        m.push(Page::new(2, "Press a key", rows(1)).catching_keys());
        let combo = Chord::new(Key::F7).ctrl();
        assert_eq!(m.input(Input::Key(combo)), Some(Event::Key { page: 2, key: combo }));
        assert_eq!(m.input(Input::PadButton(0x80)), Some(Event::PadButton { page: 2, button: 0x80 }));
        assert_eq!(m.input(Input::Back), None);
        assert_eq!(m.page().unwrap().id, 1);
    }

    #[test]
    fn the_bind_key_reaches_the_owner_on_every_page_with_the_row_highlighted() {
        let bind = Chord::new(BIND_KEY);
        assert_eq!(Input::from_key(BIND_KEY, false), Some(Input::Key(bind)));
        let mut m = Menu::new();
        m.open(Page::new(1, "Main", rows(3)));
        m.input(Input::Down);
        assert_eq!(m.input(Input::Key(bind)), Some(Event::Key { page: 1, key: bind }));
        assert_eq!(m.input(Input::Key(Chord::new(Key::F7))), None, "other keys still only on pages that catch keys");
        assert_eq!(m.page().unwrap().selected(), 1);
        m.push(Page::new(2, "Sub", rows(2)));
        assert_eq!(m.pages().iter().map(|p| p.id).collect::<Vec<_>>(), [1, 2]);
        assert_eq!(m.pages()[0].selected(), 1, "the row that opened the page above");
        assert_eq!(m.view().unwrap().count, 2, "the bind key moved nothing");
    }

    #[test]
    fn empty_pages_and_shrinking_rows() {
        let mut m = Menu::new();
        m.open(Page::new(1, "Spawn vehicle", rows(20)).with_search());
        for _ in 0..15 {
            m.input(Input::Down);
        }
        m.page_mut().unwrap().set_rows(rows(4));
        let v = m.view().unwrap();
        assert_eq!((v.position, v.count, v.highlighted), (4, 4, Some(3)));
        m.page_mut().unwrap().set_rows(Vec::new());
        let v = m.view().unwrap();
        assert_eq!((v.position, v.count, v.highlighted), (0, 0, None));
        assert_eq!(m.input(Input::Select), None);
        assert_eq!(m.input(Input::Down), None);
    }

    #[test]
    fn description_follows_the_highlight() {
        let mut m = Menu::new();
        m.open(Page::new(1, "Main", vec![Row::action("a").description("first"), Row::action("b")]));
        assert_eq!(m.view().unwrap().description, "first");
        m.input(Input::Down);
        assert_eq!(m.view().unwrap().description, "");
    }

    #[test]
    fn closed_menu_ignores_all_inputs() {
        let mut m = Menu::new();
        m.open(Page::new(1, "Main", rows(3)));
        m.push(Page::new(2, "Sub", rows(3)));
        m.close();
        assert!(!m.is_open());
        assert_eq!(m.input(Input::Erase), None);
        assert_eq!(m.input(Input::Back), None);
        assert_eq!(m.input(Input::Select), None);
        assert_eq!(m.input(Input::Down), None);
        assert!(!m.is_open() && m.view().is_none());
    }

    /// Round 10: a closed menu keeps where it was, once, for the handler's `closed`.
    #[test]
    fn a_closed_menu_keeps_where_it_was() {
        let mut m = Menu::new();
        assert!(m.take_left().is_none(), "never open: nothing");
        m.open(Page::new(1, "Main", rows(5)));
        m.input(Input::Down);
        m.input(Input::Down);
        m.push(Page::new(2, "Sub", rows(4)));
        m.input(Input::Down);
        m.close();
        let was = m.take_left().expect("closed: the pages");
        assert_eq!(was.depth(), 2);
        assert_eq!((was.pages()[0].id, was.pages()[0].selected()), (1, 2));
        assert_eq!((was.pages()[1].id, was.pages()[1].selected()), (2, 1));
        assert!(m.take_left().is_none(), "once");
        // Back on the first page closes the same way; Back on a page above only goes back.
        m.open(Page::new(1, "Main", rows(5)));
        m.push(Page::new(2, "Sub", rows(4)));
        assert_eq!(m.input(Input::Back), None);
        assert!(m.is_open() && m.take_left().is_none());
        m.input(Input::Down);
        assert_eq!(m.input(Input::Back), Some(Event::Closed));
        let was = m.take_left().expect("closed by Back");
        assert_eq!((was.depth(), was.pages()[0].selected()), (1, 1));
        // Closing a closed menu forgets nothing and adds nothing; opening does not count as closing.
        m.open(Page::new(1, "Main", rows(5)));
        m.close();
        m.close();
        m.open(Page::new(3, "Other", rows(2)));
        assert_eq!(m.take_left().map(|w| w.pages()[0].id), Some(1));
        m.open(Page::new(4, "Again", rows(2)));
        assert!(m.take_left().is_none(), "open over an open menu is no close");
    }
}
