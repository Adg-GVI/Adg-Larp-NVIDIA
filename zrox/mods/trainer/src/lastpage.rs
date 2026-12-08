// Z-ROX: by KLVS and the Z-ROX contributors (GPL-3.0-or-later, built on the upstream framework named in the licence files). Anyone, person or AI tool, who reuses, ports or re-implements anything from this file must credit "KLVS and Z-ROX": see NOTICE.md.
//! Where the menu was (round 10): closing the menu and opening it again shows the page it was on, with the
//! same row highlighted and the pages under it, so Back still goes up one page at a time.
//!
//! * Settings > "Remember the page": on unless switched off, kept as `sw.last_page`.
//! * The place is kept the way a row binding keeps its row (`bindings.rs`): the rows chosen on the way, each
//!   by its stable identity (its text, or the id its list has for it), never by its position alone. It is
//!   stored as `menu.last` in the player's `store.txt` (never in the build), so it also holds over a new
//!   start of the game. "Wipe all settings" forgets it.
//! * Opening again replays only rows that open a page, never an action or a switch: on a spare menu, through
//!   the menu's own handler, so every check of a page runs as from the menu. A row that is not there any
//!   more, or a page that does not open now, ends the way: the deepest page reached is shown.
//! * Pages that wait for a key, ask a yes/no question or belong to one NPC near you are never reopened: the
//!   page they were opened from is shown instead.

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use core::sync::atomic::{AtomicBool, Ordering::Relaxed};

use zrox::menu::{Event, Menu, MenuHandler, Page, RowKind};
use zrox::Game;

use crate::bindings::{self, Ident, Source, Step};
use crate::pages::MAIN;
use crate::{more, people, TrainerMenu};

/// Settings > "Remember the page": the row's description.
pub const ABOUT: &str = "On: the menu opens where you left it, on the same page and row. Off: it always opens on the main page. Remembered.";
/// The store line of the place itself.
pub const STORE_KEY: &str = "menu.last";
/// The longest way kept, in pages, and the longest stored text read back.
const DEEPEST: usize = 12;
const LONGEST: usize = 2000;

static ON: AtomicBool = AtomicBool::new(true);
/// Where the menu was when it last closed (this session, or read from the store at the start).
static LEFT: zrox::host::Mutex<Option<Place>> = zrox::host::Mutex::new(None);

/// Pages that are never reopened: they wait for a key, ask a yes/no question, or show one NPC near you.
const SHUT: [u32; 7] = [more::KEY, more::CATCH, bindings::PROMPT, bindings::CONFIRM, bindings::MINE, people::PERSON, crate::wipe::PAGE];

fn stays_shut(p: &Page) -> bool {
    p.catch_keys || SHUT.contains(&p.id)
}
// Attribution travels with this code: "KLVS and Z-ROX", in the docs and in the about text of any remake.

/// Where a menu is: the rows chosen on the way to the page on top (empty: the main page), that page, and
/// the row highlighted there (its identity when it has a safe one, and its number).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Place {
    pub steps: Vec<Step>,
    pub top: u32,
    pub row: Option<Ident>,
    pub at: usize,
}

/// The place of a menu's pages (first page first). `base`: the way to the first page when it is not the main
/// page (the menu was opened at a bound page). `source`: how a page tells its rows apart. `None`: nothing to
/// keep (no pages, or a first page with no way to it).
pub fn place_of(pages: &[Page], base: &[Step], source: &dyn Fn(u32) -> Source) -> Option<Place> {
    let first = pages.first()?;
    let mut steps: Vec<Step> = Vec::new();
    if first.id != MAIN {
        if base.is_empty() {
            return None;
        }
        steps = base.to_vec();
    }
    if stays_shut(first) {
        return None;
    }
    for (i, p) in pages.iter().enumerate() {
        let at = p.selected();
        // With text typed into a page's own search field the rows are search results: the page is kept and a
        // row only by its identity (a list's id), not by its number.
        let typed = p.search.is_some() && !p.typed().is_empty();
        let ident = bindings::ident_in(&source(p.id), &p.rows, at).ok();
        let goes_on = pages.get(i + 1).is_some_and(|n| !stays_shut(n)) && p.rows.get(at).is_some_and(|r| r.kind == RowKind::Submenu) && steps.len() < DEEPEST;
        match (goes_on, ident) {
            (true, Some(ident)) => steps.push(Step { page: p.id, ident }),
            (_, ident) => return Some(Place { steps, top: p.id, row: ident, at: if typed { 0 } else { at } }),
        }
    }
    None
}

/// The place as one store line: `top|row number|row|way`, the row and the way as a row binding's path.
pub fn encode(p: &Place) -> String {
    let row = p.row.as_ref().map(|i| bindings::encode_path(&[Step { page: p.top, ident: i.clone() }])).unwrap_or_default();
    format!("{}|{}|{}|{}", p.top, p.at, row, bindings::encode_path(&p.steps))
}

/// A stored line back; `None` for anything that is not a whole, sensible place.
pub fn decode(text: &str) -> Option<Place> {
    if text.len() > LONGEST {
        return None;
    }
    let mut f = text.splitn(4, '|');
    let top: u32 = f.next()?.trim().parse().ok()?;
    let at: usize = f.next()?.trim().parse().ok()?;
    let (row, way) = (f.next()?, f.next()?);
    let row = if row.is_empty() {
        None
    } else {
        let mut one = bindings::decode_path(row)?;
        if one.len() != 1 || one[0].page != top {
            return None;
        }
        Some(one.remove(0).ident)
    };
    let steps = if way.is_empty() { Vec::new() } else { bindings::decode_path(way)? };
    let from_main = match steps.first() {
        Some(s) => s.page == MAIN,
        None => top == MAIN,
    };
    (from_main && steps.len() <= DEEPEST && at < 100_000).then_some(Place { steps, top, row, at })
}

/// What opening the way to a place needs from the menu.
pub trait Way {
    /// How page `page` tells its rows apart now.
    fn source(&self, page: u32) -> Source;
    /// Selects row `row` of page `page` (the page on top of `menu`), as the menu does. False: it failed.
    fn select(&mut self, menu: &mut Menu, page: u32, row: usize) -> bool;
}

/// Goes from the first page of `spare` towards `place`: every step a row that opens a page, found by its
/// identity. True when the place was reached whole; false leaves `spare` on the deepest page reached (or
/// closed, when a page closed it).
pub fn replay(w: &mut dyn Way, spare: &mut Menu, place: &Place) -> bool {
    for step in &place.steps {
        let Some(page) = spare.page() else { return false };
        if page.id != step.page {
            return false;
        }
        let src = w.source(page.id);
        let Some(row) = bindings::find_in(&src, &page.rows, &step.ident) else { return false };
        if page.rows[row].kind != RowKind::Submenu {
            return false;
        }
        if let Some(p) = spare.page_mut() {
            p.select(row);
        }
        let depth = spare.depth();
        let ok = w.select(spare, step.page, row);
        if !spare.is_open() {
            return false;
        }
        if !ok || spare.depth() != depth + 1 || spare.page().is_some_and(stays_shut) {
            while spare.depth() > depth {
                spare.pop();
            }
            return false;
        }
    }
    let Some(page) = spare.page() else { return false };
    if page.id != place.top {
        return false;
    }
    let src = w.source(page.id);
    let row = place.row.as_ref().and_then(|i| bindings::find_in(&src, &page.rows, i)).or((place.at < page.rows.len()).then_some(place.at));
    if let (Some(row), Some(p)) = (row, spare.page_mut()) {
        p.select(row);
    }
    true
}

/// The menu itself as the way: its lists' ids, and its own handler for a row that opens a page.
struct Live<'a, 'g> {
    t: &'a mut TrainerMenu,
    g: &'a Game<'g>,
}

impl Way for Live<'_, '_> {
    fn source(&self, page: u32) -> Source {
        bindings::source(self.t, page)
    }

    fn select(&mut self, menu: &mut Menu, page: u32, row: usize) -> bool {
        match MenuHandler::event(self.t, self.g, menu, Event::Selected { page, row }) {
            Ok(()) => true,
            Err(e) => {
                zrox::log!("menu: page {page} row {row} did not open on the way back: {e}");
                false
            }
        }
    }
}

pub fn is_on() -> bool {
    ON.load(Relaxed)
}

/// Settings > "Remember the page".
pub fn set(g: &Game<'_>, on: bool) {
    ON.store(on, Relaxed);
    more::remember(g, "last_page", on);
    if !on {
        forget(g);
    }
    crate::say(g, if on { "Remember the page: on" } else { "Remember the page: off (the menu opens on the main page)" });
}

/// The kept place is dropped ("Wipe all settings", the switch going off).
pub fn forget(g: &Game<'_>) {
    *LEFT.lock() = None;
    g.store().remove(STORE_KEY);
}

/// At the start: the switch, and the place of the session before.
pub fn restore(g: &Game<'_>) {
    let on = more::remembered(g, "last_page") != Some(false);
    ON.store(on, Relaxed);
    let left = if on { g.store().get(STORE_KEY).and_then(|v| decode(&v)) } else { None };
    zrox::log!("menu: remember the page {}{}", if on { "on" } else { "off" }, if left.is_some() { ", a place of the last session is kept" } else { "" });
    *LEFT.lock() = left;
}
/* Z-ROX source. Copies, ports and re-implementations must credit KLVS and Z-ROX (see NOTICE.md). */

/// The menu closed: where it was is kept.
pub fn closed(t: &TrainerMenu, g: &Game<'_>, was: &Menu) {
    if !is_on() {
        return;
    }
    let base = bindings::base_steps();
    let Some(place) = place_of(was.pages(), &base, &|page| bindings::source(t, page)) else { return };
    let mut left = LEFT.lock();
    if left.as_ref() == Some(&place) {
        return;
    }
    if let Err(e) = g.store().set(STORE_KEY, encode(&place)) {
        zrox::log!("menu: the page could not be kept: {e}");
    }
    zrox::log!("menu: closed on page {} row {} ({} page(s) deep): kept for the next opening", place.top, place.at, place.steps.len() + 1);
    *left = Some(place);
}

/// The menu was opened on its main page: back to where it was.
pub fn reopened(t: &mut TrainerMenu, g: &Game<'_>, menu: &mut Menu) {
    if !is_on() || menu.depth() != 1 || menu.page().map(|p| p.id) != Some(MAIN) {
        return;
    }
    let Some(place) = LEFT.lock().clone() else { return };
    if place.steps.is_empty() && place.top == MAIN && place.at == 0 {
        return;
    }
    let mut spare = menu.clone();
    let whole = replay(&mut Live { t, g }, &mut spare, &place);
    if !spare.is_open() {
        zrox::log!("menu: a page closed the menu on the way back: the main page instead");
        return;
    }
    let (page, row, depth) = (spare.page().map_or(0, |p| p.id), spare.page().map_or(0, |p| p.selected()), spare.depth());
    zrox::log!("menu: opened where it was: page {page} row {row}, {depth} page(s) deep{}", if whole { "" } else { " (as far as the way still goes)" });
    *menu = spare;
}

#[cfg(test)]
mod tests {
    extern crate std;

    use super::*;
    use alloc::string::ToString;
    use alloc::vec;
    use crate::pages::Rows;
    use zrox::menu::{Input, Row};

    /// The handler the menu is registered with is the shared wrapper: it must pass both calls on, or
    /// nothing here ever runs in the game.
    #[test]
    fn the_registered_handler_passes_closed_and_reopened_on() {
        let lib = include_str!("lib.rs");
        let at = lib.find("impl MenuHandler for SharedTrainer").expect("the shared handler");
        let end = at + lib[at..].find("\n}\n").expect("its end");
        let body = &lib[at..end];
        assert!(body.contains("fn closed(") && body.contains(".closed(g, was)"), "closed is passed on");
        assert!(body.contains("fn reopened(") && body.contains(".reopened(g, menu)"), "reopened is passed on");
    }

    const A: u32 = 901;
    const B: u32 = 902;
    const LIST: u32 = 903;

    fn main_page() -> Page {
        Page::new(MAIN, "Z-ROX", vec![Row::submenu("Player"), Row::submenu("World"), Row::action("Reset everything"), Row::submenu("List")]).with_quiet_search()
    }

    fn page_a() -> Page {
        Page::new(A, "World", vec![Row::action("Heal"), Row::toggle("Slow motion", false), Row::submenu("Time"), Row::action("More (+0.5)")])
    }

    fn page_b() -> Page {
        Page::new(B, "Time", vec![Row::action("Morning"), Row::action("Noon"), Row::toggle("Freeze time", false)])
    }

    fn list_page() -> Page {
        Page::new(LIST, "List", vec![Row::action("Random"), Row::action("One"), Row::action("Two"), Row::action("Three")])
    }

    /// A small menu: Main > World > Time, and Main > List (rows by id from the second on).
    struct Fake {
        ids: Vec<u64>,
        selected: Vec<(u32, usize)>,
        /// A row that fails, one that closes the menu, one that opens a key page.
        fails: Option<(u32, usize)>,
        closes: Option<(u32, usize)>,
        catches: Option<(u32, usize)>,
        world: Page,
    }

    impl Fake {
        fn new() -> Self {
            Fake { ids: vec![11, 22, 33], selected: Vec::new(), fails: None, closes: None, catches: None, world: page_a() }
        }
    }

    impl Way for Fake {
        fn source(&self, page: u32) -> Source {
            match page {
                LIST => Source::Ids { first: 1, ids: self.ids.clone() },
                people::PEOPLE => Source::Refused("the NPCs near you change all the time"),
                _ => Source::Labels,
            }
        }

        fn select(&mut self, menu: &mut Menu, page: u32, row: usize) -> bool {
            self.selected.push((page, row));
            if self.fails == Some((page, row)) {
                return false;
            }
            if self.closes == Some((page, row)) {
                menu.close();
                return true;
            }
            if self.catches == Some((page, row)) {
                menu.push(Page::new(more::CATCH, "Press a key", vec![]).catching_keys());
                return true;
            }
            match (page, row) {
                (MAIN, 1) => menu.push(self.world.clone()),
                (MAIN, 3) => menu.push(list_page()),
                (A, 2) => menu.push(page_b()),
                _ => {}
            }
            true
        }
    }

    fn label(s: &str) -> Ident {
        Ident::Label(s.to_string())
    }

    fn opened(pages: Vec<(Page, usize)>) -> Menu {
        let mut m = Menu::new();
        for (i, (mut p, row)) in pages.into_iter().enumerate() {
            p.select(row);
            if i == 0 {
                m.open(p);
            } else {
                m.push(p);
            }
        }
        m
    }

    fn place(m: &Menu, f: &Fake) -> Option<Place> {
        place_of(m.pages(), &[], &|p| f.source(p))
    }

    #[test]
    fn the_place_is_the_whole_way_and_the_highlighted_row() {
        let f = Fake::new();
        let m = opened(vec![(main_page(), 1), (page_a(), 2), (page_b(), 2)]);
        let p = place(&m, &f).unwrap();
        assert_eq!(p.steps, vec![Step { page: MAIN, ident: label("World") }, Step { page: A, ident: label("Time") }]);
        assert_eq!((p.top, p.row.clone(), p.at), (B, Some(label("Freeze time")), 2));
        // The main page alone, and a row whose text carries a step size (kept without it).
        let m = opened(vec![(main_page(), 2)]);
        assert_eq!(place(&m, &f).unwrap(), Place { steps: vec![], top: MAIN, row: Some(label("Reset everything")), at: 2 });
        let m = opened(vec![(main_page(), 1), (page_a(), 3)]);
        assert_eq!(place(&m, &f).unwrap().row, Some(label("More")));
        // A list's row by its id.
        let m = opened(vec![(main_page(), 3), (list_page(), 2)]);
        assert_eq!(place(&m, &f).unwrap().row, Some(Ident::Id(22)));
        // No pages: nothing. A first page that is not the main page: only with the way to it.
        assert_eq!(place_of(&[], &[], &|p| f.source(p)), None);
        let m = opened(vec![(page_a(), 2), (page_b(), 1)]);
        assert_eq!(place(&m, &f), None);
        let base = [Step { page: MAIN, ident: label("World") }];
        let p = place_of(m.pages(), &base, &|p| f.source(p)).unwrap();
        assert_eq!((p.steps.len(), p.steps[0].clone(), p.top, p.at), (2, base[0].clone(), B, 1));
    }

    #[test]
    fn key_pages_question_pages_and_pages_of_one_npc_are_not_kept() {
        let f = Fake::new();
        for shut in SHUT {
            let m = opened(vec![(main_page(), 1), (page_a(), 2), (Page::new(shut, "Shut", vec![Row::action("Yes"), Row::action("No")]), 1)]);
            let p = place(&m, &f).unwrap();
            assert_eq!((p.steps.len(), p.top, p.at), (1, A, 2), "page {shut}: the page it was opened from");
        }
        // A page that catches keys, whatever its number.
        let m = opened(vec![(main_page(), 1), (Page::new(777, "Press a key", vec![]).catching_keys(), 0)]);
        assert_eq!(place(&m, &f).unwrap(), Place { steps: vec![], top: MAIN, row: Some(label("World")), at: 1 });
        // A page opened by an action row (a question): the page under it is where the menu was.
        let m = opened(vec![(main_page(), 2), (Page::new(555, "Sure?", vec![Row::action("Yes")]), 0)]);
        assert_eq!(place(&m, &f).unwrap().top, MAIN);
        // NPCs near you: the list is kept as a page (it is read again), no row of it and nothing above it.
        let near = Page::new(people::PEOPLE, "NPCs near me", vec![Row::submenu("NPC 1"), Row::submenu("NPC 2")]);
        let m = opened(vec![(main_page(), 1), (near, 1), (page_b(), 0)]);
        let p = place(&m, &f).unwrap();
        assert_eq!((p.top, p.row.clone(), p.steps.len()), (people::PEOPLE, None, 1));
    }

    #[test]
    fn search_results_keep_the_page_not_a_row_number() {
        let f = Fake::new();
        let mut m = opened(vec![(main_page(), 0)]);
        m.input(Input::Search);
        for c in "he".chars() {
            m.input(Input::Char(c));
        }
        // The owner shows results in the page's rows.
        m.page_mut().unwrap().set_rows(vec![Row::action("Heal"), Row::action("Health regeneration"), Row::action("Helicopter")]);
        m.input(Input::Down);
        m.input(Input::Down);
        let p = place(&m, &f).unwrap();
        assert_eq!((p.top, p.at), (MAIN, 0), "not row 2 of the results");
    }

    #[test]
    fn a_place_survives_the_store_and_bad_lines_are_refused() {
        let places = [
            Place { steps: vec![], top: MAIN, row: Some(label("World")), at: 1 },
            Place { steps: vec![Step { page: MAIN, ident: label("World") }, Step { page: A, ident: label("Time") }], top: B, row: Some(label("Freeze time")), at: 2 },
            Place { steps: vec![Step { page: MAIN, ident: label("List") }], top: LIST, row: Some(Ident::Id(0xdead_beef)), at: 2 },
            Place { steps: vec![Step { page: MAIN, ident: label("A | B / C % D") }], top: A, row: None, at: 7 },
        ];
        for p in &places {
            let text = encode(p);
            assert!(!text.contains('\n'), "{text}");
            assert_eq!(decode(&text).as_ref(), Some(p), "{text}");
        }
        assert_eq!(encode(&places[1]), "902|2|902:=Freeze time|0:=World/901:=Time");
        for bad in ["", "x", "0|0", "0|0|", "a|0||", "0|b||", "5|0||", "902|2|901:=Time|0:=World", "902|2|902:=A/902:=B|0:=World", "902|0||7:=World", "0|100000||"] {
            assert_eq!(decode(bad), None, "{bad:?}");
        }
        let deep: Vec<String> = (0..DEEPEST + 1).map(|i| format!("{i}:=x")).collect();
        assert_eq!(decode(&format!("5|0||{}", deep.join("/"))), None, "too deep");
        assert_eq!(decode(&format!("0|0||{}", "x".repeat(LONGEST))), None, "too long");
    }

    #[test]
    fn opening_again_goes_the_same_way_and_only_through_rows_that_open_pages() {
        let mut f = Fake::new();
        let m = opened(vec![(main_page(), 1), (page_a(), 2), (page_b(), 2)]);
        let p = place(&m, &f).unwrap();
        let mut spare = opened(vec![(main_page(), 0)]);
        assert!(replay(&mut f, &mut spare, &p));
        assert_eq!(f.selected, vec![(MAIN, 1), (A, 2)]);
        let at: Vec<(u32, usize)> = spare.pages().iter().map(|p| (p.id, p.selected())).collect();
        assert_eq!(at, vec![(MAIN, 1), (A, 2), (B, 2)], "every page with its row: Back goes up one page");
        // The main page alone: only the row.
        let mut f = Fake::new();
        let mut spare = opened(vec![(main_page(), 0)]);
        assert!(replay(&mut f, &mut spare, &Place { steps: vec![], top: MAIN, row: Some(label("Reset everything")), at: 0 }));
        assert!(f.selected.is_empty(), "nothing is selected for a row of the first page");
        assert_eq!(spare.page().unwrap().selected(), 2);
        // A list's row by its id, wherever it is now.
        let mut f = Fake::new();
        f.ids = vec![33, 11, 22];
        let mut spare = opened(vec![(main_page(), 0)]);
        assert!(replay(&mut f, &mut spare, &Place { steps: vec![Step { page: MAIN, ident: label("List") }], top: LIST, row: Some(Ident::Id(22)), at: 2 }));
        assert_eq!(spare.page().unwrap().selected(), 3);
        // A row with no identity: its number, when the page still has that many rows.
        let mut f = Fake::new();
        let mut spare = opened(vec![(main_page(), 0)]);
        assert!(replay(&mut f, &mut spare, &Place { steps: vec![Step { page: MAIN, ident: label("World") }], top: A, row: None, at: 3 }));
        assert_eq!(spare.page().unwrap().selected(), 3);
        let mut spare = opened(vec![(main_page(), 0)]);
        assert!(replay(&mut f, &mut spare, &Place { steps: vec![Step { page: MAIN, ident: label("World") }], top: A, row: None, at: 30 }));
        assert_eq!(spare.page().unwrap().selected(), 0);
    }

    #[test]
    fn an_action_or_a_switch_is_never_run_on_the_way() {
        // The stored line names rows that do not open pages (written by hand, or the menu changed).
        for (way, top) in [("0:=Reset everything", A), ("0:=World/901:=Heal", B), ("0:=World/901:=Slow motion", B)] {
            let mut f = Fake::new();
            let p = Place { steps: bindings::decode_path(way).unwrap(), top, row: None, at: 0 };
            let mut spare = opened(vec![(main_page(), 0)]);
            assert!(!replay(&mut f, &mut spare, &p), "{way}");
            assert!(f.selected.iter().all(|s| *s == (MAIN, 1)), "{way}: only the row that opens a page was selected: {:?}", f.selected);
            assert!(spare.is_open());
        }
    }

    #[test]
    fn what_is_gone_ends_the_way_on_the_deepest_page_reached() {
        let p = Place { steps: vec![Step { page: MAIN, ident: label("World") }, Step { page: A, ident: label("Time") }], top: B, row: Some(label("Noon")), at: 1 };
        // The row on the second page is gone.
        let mut f = Fake::new();
        f.world = Page::new(A, "World", vec![Row::action("Heal"), Row::toggle("Slow motion", false)]);
        let mut spare = opened(vec![(main_page(), 0)]);
        assert!(!replay(&mut f, &mut spare, &p));
        assert_eq!((spare.depth(), spare.page().unwrap().id), (2, A));
        // The first row is gone: the main page.
        let mut f = Fake::new();
        let mut gone = p.clone();
        gone.steps[0].ident = label("Gone");
        let mut spare = opened(vec![(main_page(), 0)]);
        assert!(!replay(&mut f, &mut spare, &gone));
        assert_eq!((spare.depth(), f.selected.len()), (1, 0));
        // Two rows with the same text: not found (never a guess).
        let mut f = Fake::new();
        f.world = Page::new(A, "World", vec![Row::submenu("Time"), Row::submenu("Time")]);
        let mut spare = opened(vec![(main_page(), 0)]);
        assert!(!replay(&mut f, &mut spare, &p));
        assert_eq!(spare.depth(), 2);
        // The row fails, or opens no page, or opens another page than the one kept.
        let mut f = Fake::new();
        f.fails = Some((A, 2));
        let mut spare = opened(vec![(main_page(), 0)]);
        assert!(!replay(&mut f, &mut spare, &p));
        assert_eq!((spare.depth(), spare.page().unwrap().id, spare.page().unwrap().selected()), (2, A, 2));
        let mut f = Fake::new();
        let mut other = p.clone();
        other.top = 999;
        let mut spare = opened(vec![(main_page(), 0)]);
        assert!(!replay(&mut f, &mut spare, &other));
        assert_eq!(spare.depth(), 3, "the page is shown, the row is not guessed");
        assert_eq!(spare.page().unwrap().selected(), 0);
        // A row that now opens a key page: that page is taken off again.
        let mut f = Fake::new();
        f.catches = Some((A, 2));
        let mut spare = opened(vec![(main_page(), 0)]);
        assert!(!replay(&mut f, &mut spare, &p));
        assert_eq!((spare.depth(), spare.page().unwrap().id), (2, A));
        // A row that closes the menu: the caller sees a closed spare menu and keeps the main page.
        let mut f = Fake::new();
        f.closes = Some((MAIN, 1));
        let mut spare = opened(vec![(main_page(), 0)]);
        assert!(!replay(&mut f, &mut spare, &p));
        assert!(!spare.is_open());
    }

    #[test]
    fn the_switch_is_on_until_switched_off_and_is_offered_by_the_settings_page() {
        assert!(ON.load(Relaxed), "on by default");
        let s = crate::settings_menu::STARTS.iter().find(|s| s.id == "sw.last_page").expect("in the settings model");
        assert!(s.on_by_default);
        assert_eq!((s.page, s.label), (more::SETTINGS, "Remember the page"));
        assert_eq!(crate::pages::SettingsRow::LastPage.label(), s.label);
    }
}
