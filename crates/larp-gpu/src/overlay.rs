//! What the layer draws over the frame it presents (docs/topics/ui.md): the
//! F3 stats ([`stats`]), panels of text ([`panels`]: the pipelines' progress at
//! the top, the benchmark's line at the foot and its card and result in the
//! middle, each shown and hidden on its own), the menus ([`ui`] draws them
//! all) and the first person's gauges ([`canvas`]).
//!
//! C3MENU3: a panel says rows of text on a grid of columns ([`Panel`]);
//! how it looks is `panels`', in the one style of the interface. It is made
//! into a scene on the caller's thread once per change of what it says; a
//! present draws the scene there is.

pub mod canvas; // C3FPV
mod panels; // C3MENU3
mod pc;
mod sensors; // C3MENU3
pub mod stats; // C3MENU3
pub mod ui; // C3MENU3

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

/// The colour of a span of text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    Heading,
    Text,
    Dim,
    /// A value as it stands.
    Value,
    /// A value fixed elsewhere (by the environment).
    Fixed,
    /// "Takes effect at once".
    Now,
    /// "Takes effect at the next start".
    Later,
    /// A colour of its own (a frame rate's).
    Rgb([u8; 3]),
}

/// What a row is, which sets its height and its background.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Band {
    Plain,
    /// The panel's title row.
    Title,
    /// The row the cursor is on.
    Selected,
    /// A thin row with a line across.
    Rule,
    /// A bar graph across the row, oldest bar first, the newest against
    /// the right margin: each bar's height (255 the row's) and colour.
    /// Its spans are not drawn.
    Bars(Vec<(u8, Tone)>),
    /// A row of two lines' height whose first span is drawn at twice the
    /// size (each of its characters takes two columns); the other spans
    /// stand on its baseline.
    Head,
    /// A thin bar across the row, its height by `thick`: a dim track, the
    /// parts laid on it from the left (each's length in 65,535ths of the
    /// track, and its colour), and a light mark at `mark` (the same scale).
    /// One part alone is progress, in the interface's own colours. Its spans
    /// are not drawn.
    Meter { parts: Vec<(u16, [u8; 3])>, mark: Option<u16>, thick: u8 },
}

/// Text at a column of the panel's grid.
#[derive(Debug, Clone, PartialEq)]
pub struct Span {
    pub column: u16,
    pub text: String,
    pub tone: Tone,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    pub band: Band,
    pub spans: Vec<Span>,
}

/// A panel: rows of spans on a grid `columns` characters wide (a text that
/// does not fit before the next one is cut).
#[derive(Debug, Clone, PartialEq)]
pub struct Panel {
    pub columns: u16,
    pub rows: Vec<Row>,
}

/// A place a panel is drawn at, each with a panel of its own, in the order they
/// are drawn (a later one covers an earlier one): (ours, C3BENCHHUD) the
/// benchmark's card in the middle ([`show_card`]) and its progress in the middle
/// of the bottom ([`show_low`]), the middle (a benchmark's result, [`show`]),
/// and the middle of the top ([`show_at_top`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Place {
    Card = 0,
    Low = 1,
    Middle = 2,
    Top = 3,
}
const PLACES: [Place; 4] = [Place::Card, Place::Low, Place::Middle, Place::Top];

type Slots = [Option<Panel>; PLACES.len()];
static SLOTS: Mutex<Slots> = Mutex::new([const { None }; PLACES.len()]);

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Shows `panel` at `place` from the next present on, in place of the one shown
/// there; `None`: none.
fn put(place: Place, panel: Option<Panel>) {
    let mut slots = lock(&SLOTS);
    if slots[place as usize] != panel {
        slots[place as usize] = panel;
        draw(&slots);
    }
}

/// Makes the panels' scene for the picture there is and hands it over. Before the
/// first picture none can be made: the stats' thread makes it then ([`remake`]).
fn draw(slots: &Slots) {
    if slots.iter().all(Option::is_none) {
        ui::hide(ui::Layer::Panels);
        return;
    }
    stats::ready();
    let Some(size) = ui::picture() else { return };
    let mut scene = panels::scene(slots, size);
    if scene.short() {
        // The page of letters is full: a new one was begun for this.
        scene = panels::scene(slots, size);
    }
    ui::show(ui::Layer::Panels, Arc::new(scene));
}

/// The panels again, for a picture of another size.
fn remake() {
    draw(&lock(&SLOTS));
}

/// Shows `panel` in the middle from the next present on, in place of the
/// one shown there.
pub fn show(panel: Panel) {
    put(Place::Middle, Some(panel));
}

/// Shows no panel in the middle from the next present on.
pub fn hide() {
    put(Place::Middle, None);
}

/// Shows `panel` in the middle of the top from the next present on, in
/// place of the one shown there.
pub(crate) fn show_at_top(panel: Panel) {
    put(Place::Top, Some(panel));
}

/// Shows no panel at the top from the next present on.
pub(crate) fn hide_top() {
    put(Place::Top, None);
}

/// (ours, C3BENCHHUD) Shows `panel` in the middle of the bottom from the next present on.
pub(crate) fn show_low(panel: Panel) {
    put(Place::Low, Some(panel));
}

pub(crate) fn hide_low() {
    put(Place::Low, None);
}

/// (ours, C3BENCHHUD) Shows `panel` in the middle, under [`show`]'s, from the next present on.
pub(crate) fn show_card(panel: Panel) {
    put(Place::Card, Some(panel));
}

pub(crate) fn hide_card() {
    put(Place::Card, None);
}

/// Whether a panel shows in the middle (a benchmark's result).
pub(crate) fn middle_shown() -> bool {
    lock(&SLOTS)[Place::Middle as usize].is_some()
}

/// C3OVERLAP (the user, 2026-12-06: "make sure the f3 menu and mod menu are not overlapping
/// ... on any resolution settings"): where the open Z-ROX mod menu is drawn, as its runtime writes
/// it on the shared page (version 5): its left and right edge in the title's UI pixels, and the
/// UI's size. The UI covers the title's output (a menu movie's stage pixel is a UI pixel from the
/// top left, Z-ROX `mouse_menu.rs`), so the output's pixels are the UI's scaled by output over UI.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MenuSpan {
    pub left: u32,
    pub right: u32,
    pub ui: (u32, u32),
}

static MOD_MENU: Mutex<Option<MenuSpan>> = Mutex::new(None);

/// The open mod menu's span (`None`: closed), from the input poll.
pub fn set_mod_menu(span: Option<MenuSpan>) {
    *lock(&MOD_MENU) = span;
}

fn mod_menu() -> Option<MenuSpan> {
    *lock(&MOD_MENU)
}

/// The mod menu's columns in an output `width` pixels wide: from its left edge (down) to its right
/// edge (up).
fn menu_columns(span: MenuSpan, width: u32) -> (u32, u32) {
    let scale = |v: u32, up: bool| {
        let n = u64::from(v) * u64::from(width);
        let d = u64::from(span.ui.0.max(1));
        (if up { n.div_ceil(d) } else { n / d }).min(u64::from(width)) as u32
    };
    (scale(span.left, false), scale(span.right, true))
}

/// The stats' left edge and the share of their width they get, beside the mod menu's
/// columns `menu` (output pixels) in an output `width` wide; `wide` is their width at their
/// own size, `inset` its gap from the edges and from the menu. In its corner while the menu leaves
/// room before it; else just right of the menu; else on the side with more room, made smaller to
/// fit it (never under a quarter of its size: on an output too narrow for both, the panel keeps a
/// quarter and may still meet the menu).
fn beside_menu(width: u32, wide: u32, inset: u32, menu: Option<(u32, u32)>) -> (u32, f32) {
    let Some((left, right)) = menu else { return (inset, 1.0) };
    if inset + wide + inset <= left {
        return (inset, 1.0);
    }
    let after = width.saturating_sub(right);
    if inset + wide + inset <= after {
        return (right + inset, 1.0);
    }
    let (room, x) = if after >= left { (after.saturating_sub(2 * inset), right + inset) } else { (left.saturating_sub(2 * inset), inset) };
    // In eighths, so the panel is not drawn again for every pixel of difference.
    let share = ((room as f32 / wide.max(1) as f32 * 8.0).floor() / 8.0).clamp(0.25, 1.0);
    (x, share)
}

/// The gap the stats and the panels keep from the picture's edges, in a picture `height` high.
fn inset(height: u32) -> u32 {
    (height as f32 / 80.0).round() as u32
}

/// (C3OVERLAP, the user, 2026-12-06: "move the f3 menu down a bit, so the hud elements (health etc)
/// are showing") The stats start this share of the output's height down, under the title's
/// top HUD row (its weapon and ammunition reach about 16 % down at the top right, seen at 3440 x
/// 1440), and end above the minimap, which begins at the second share.
const CORNER_TOP: f32 = 0.16;
const MAP_TOP: f32 = 0.73;

/// The rows the stats may take in an output `height` high, with `inset` from its edges: their first
/// and the one after their last.
fn corner_rows(height: u32, inset: u32) -> (u32, u32) {
    let top = ((height as f32 * CORNER_TOP) as u32).max(inset);
    let foot = ((height as f32 * MAP_TOP) as u32).saturating_sub(inset / 2);
    (top, foot.max(top + 1))
}

/// (C3OVERLAP) Where the stats stand at their corner while shown: their right edge with the gap
/// they keep, its bottom edge, and the output's size, in the output's pixels.
static CORNER_EDGE: Mutex<Option<(u32, u32, u32, u32)>> = Mutex::new(None);

fn set_corner_edge(edge: Option<(u32, u32, u32, u32)>) {
    *lock(&CORNER_EDGE) = edge;
}

/// (C3OVERLAP, the user, 2026-12-06: "the trainer should be to the right of the f3 menu") Where the
/// stats cover the picture from its upper left corner, for the Z-ROX menu's page (version
/// 3 fields): their right edge with its gap and their bottom edge in 1/10000ths of the picture's width
/// and height (rounded up), and the picture's size; `None` while none is shown. The menu stands right
/// of it.
pub fn corner_covers() -> Option<((u32, u32), (u32, u32))> {
    let (right, bottom, width, height) = (*lock(&CORNER_EDGE))?;
    covers(right, bottom, width, height)
}

fn covers(right: u32, bottom: u32, width: u32, height: u32) -> Option<((u32, u32), (u32, u32))> {
    if width == 0 || height == 0 || right == 0 || bottom == 0 {
        return None;
    }
    let share = |v: u32, of: u32| (u64::from(v.min(of)) * 10_000).div_ceil(u64::from(of)) as u32;
    Some(((share(right, width), share(bottom, height)), (width, height)))
}

/// Whether a panel in the middle shows at its full size on an output.
#[cfg(test)]
pub(crate) fn fits_whole(panel: &Panel, width: u32, height: u32) -> bool {
    panels::fits(panel, [width, height]) >= 1.0
}

/// A panel in the middle as a person sees it (`larp_ui::soft::keep`).
#[cfg(test)]
pub(crate) fn keep_picture(name: &str, panel: &Panel) {
    let mut slots = Slots::default();
    slots[Place::Middle as usize] = Some(panel.clone());
    larp_ui::soft::keep(name, &panels::scene(&slots, [1920, 1080]));
}

#[cfg(test)]
mod overlap_tests {
    use super::{CORNER_TOP, MAP_TOP, MenuSpan, beside_menu, corner_rows, covers, inset, menu_columns};

    /// The stats stand under the title's top HUD row and end above its minimap, at every height.
    #[test]
    fn the_panel_stands_between_the_hud_row_and_the_minimap() {
        for height in [720, 1080, 1440, 1800, 2160] {
            let (top, foot) = corner_rows(height, inset(height));
            assert_eq!(top, (height as f32 * CORNER_TOP) as u32);
            assert!(foot < (height as f32 * MAP_TOP) as u32 && foot > top + height / 2, "{height}: {top} to {foot}");
        }
        assert_eq!(corner_rows(1, 0), (0, 1), "never empty");
    }

    /// The page's edges round up, so the menu never lands a pixel inside the panel's gap.
    #[test]
    fn the_pages_edges_round_up() {
        assert_eq!(covers(312, 646, 3440, 1440), Some(((907, 4487), (3440, 1440))));
        assert_eq!(covers(0, 646, 3440, 1440), None);
        assert_eq!(covers(312, 646, 0, 1440), None);
        assert_eq!(covers(5000, 2000, 3440, 1440), Some(((10_000, 10_000), (3440, 1440))));
    }

    /// The Z-ROX menu's panel: x 72 to 762 of the UI (Menu.hx at scale 1.5).
    fn menu(ui: (u32, u32)) -> MenuSpan {
        MenuSpan { left: 72, right: 762, ui }
    }

    /// (C3OVERLAP) Every display choice of F10 (16:9, 16:10, 21:9, 32:9 from 1280 to 5120 wide),
    /// with the UI the output's size or the title's fixed 3840 x 2160: the stats (one column and two)
    /// end up clear of the menu, at full size wherever the output has room beside it.
    #[test]
    fn the_panel_keeps_clear_of_the_mod_menu() {
        let outputs = [
            (1280, 720), (1600, 900), (1920, 1080), (2560, 1440), (3840, 2160), (1680, 1050), (1920, 1200), (2560, 1600),
            (2560, 1080), (3440, 1440), (3840, 1600), (4296, 1800), (5120, 2160), (3840, 1080), (5120, 1440),
        ];
        for (w, h) in outputs {
            for ui in [(w, h), (3840, 2160)] {
                let (left, right) = menu_columns(menu(ui), w);
                for panel in [396.0, 796.0].map(|units| (units * larp_ui::theme::unit([w, h])).ceil() as u32) {
                    let inset = 12;
                    let (x, share) = beside_menu(w, panel, inset, Some((left, right)));
                    let drawn = (panel as f32 * share) as u32;
                    let clear = x + drawn <= left || x >= right;
                    assert!(clear, "{w}x{h} ui {ui:?} panel {panel}: at {x}, {drawn} wide, menu {left}..{right}");
                    assert!(x + drawn <= w, "{w}x{h}: on the output");
                    if w - right >= panel + 2 * inset {
                        assert_eq!(share, 1.0, "{w}x{h} ui {ui:?} panel {panel}: room beside it");
                    }
                }
            }
        }
        // Closed: the corner.
        assert_eq!(beside_menu(1920, 432, 12, None), (12, 1.0));
        // The user's screen: the menu 72..762 of a 3440-wide UI; the panel right of it.
        assert_eq!(beside_menu(3440, 432, 12, Some(menu_columns(menu((3440, 1440)), 3440))), (774, 1.0));
    }
}
