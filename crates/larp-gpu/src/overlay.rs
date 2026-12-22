//! Panels of text the layer draws over the frame it presents: the settings
//! menu (`larp_hle::settings`) in the middle, the performance panel
//! ([`perf`]) in the top left corner, and the pipelines' progress
//! (`crate::pipeline`) in the middle of the top, each shown and hidden on
//! its own.
//! Drawn on the host side, at the output size, after the title's frame is
//! copied into the swap chain's buffer.
//!
//! A panel is opaque. It is drawn into pixels on the processor once per
//! change of its content, into an upload buffer of its own, and each
//! present while it shows copies that buffer into the back buffer
//! (`CopyTextureRegion`), on either path a picture reaches the swap chain
//! by (`Host::present`, and frame generation's own presents). With none
//! shown, the present reads one flag and nothing else is done; nothing runs
//! on the recording threads.

pub mod canvas; // CGBJ C3FPV
mod font;
mod pc;
pub mod perf;

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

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
    /// A colour of its own (the performance panel's memory pools).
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
    /// A thin bar across the row, `thick` pixels high before scaling, a
    /// pixel below the row's top: a dim track, the parts laid on it from
    /// the left (each's length in 65,535ths of the track, and its colour),
    /// and a light mark across the row's height at `mark` (the same
    /// scale). The row is three pixels higher than the bar. Its spans are
    /// not drawn.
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

/// A panel: rows of spans on a grid `columns` characters wide (what is
/// past the edge is cut).
#[derive(Debug, Clone, PartialEq)]
pub struct Panel {
    pub columns: u16,
    pub rows: Vec<Row>,
}

/// A place a panel is drawn at, each with a panel of its own: the middle
/// of the output (the menu's, [`show`]), its top left corner
/// ([`show_in_corner`]), the middle of its top ([`show_at_top`]), and
/// (ours, C3BENCHHUD) the benchmark's progress in the middle of its bottom
/// ([`show_low`]) and its card in the middle ([`show_card`]), under the menu's.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Place {
    Middle = 0,
    Corner = 1,
    Top = 2,
    Low = 3,
    Card = 4,
}

/// In the order they are drawn: a later one covers an earlier one.
const PLACES: [Place; 5] = [Place::Card, Place::Low, Place::Middle, Place::Corner, Place::Top];

/// A place's panel: whether it shows, and the panel with its number (one
/// more at each show, over all places).
struct Slot {
    shown: AtomicBool,
    panel: Mutex<Option<(u64, Panel)>>,
}

static SLOTS: [Slot; PLACES.len()] = [const { Slot { shown: AtomicBool::new(false), panel: Mutex::new(None) } }; PLACES.len()];
/// Whether any panel shows: the one thing the present reads while none does.
static SHOWN: AtomicBool = AtomicBool::new(false);
/// Held while a place's flag and [`SHOWN`] change together, so that one
/// place hiding does not clear [`SHOWN`] while the other is being shown.
static CHANGING: Mutex<()> = Mutex::new(());
static NUMBER: AtomicU64 = AtomicU64::new(0);

fn put(place: Place, panel: Panel) {
    let slot = &SLOTS[place as usize];
    let number = NUMBER.fetch_add(1, Ordering::Relaxed) + 1;
    *slot.panel.lock().unwrap_or_else(|e| e.into_inner()) = Some((number, panel));
    let _changing = CHANGING.lock().unwrap_or_else(|e| e.into_inner());
    slot.shown.store(true, Ordering::Release);
    SHOWN.store(true, Ordering::Release);
}

fn take_away(place: Place) {
    let _changing = CHANGING.lock().unwrap_or_else(|e| e.into_inner());
    SLOTS[place as usize].shown.store(false, Ordering::Release);
    SHOWN.store(SLOTS.iter().any(|s| s.shown.load(Ordering::Acquire)), Ordering::Release);
}

/// Shows `panel` in the middle from the next present on, in place of the
/// one shown there.
pub fn show(panel: Panel) {
    put(Place::Middle, panel);
}

/// Shows no panel in the middle from the next present on.
pub fn hide() {
    take_away(Place::Middle);
}

/// Shows `panel` in the top left corner from the next present on, in place
/// of the one shown there.
pub(crate) fn show_in_corner(panel: Panel) {
    put(Place::Corner, panel);
}

/// Shows no panel in the corner from the next present on.
pub(crate) fn hide_corner() {
    set_corner_edge(None);
    take_away(Place::Corner);
}

/// Shows `panel` in the middle of the top from the next present on, in
/// place of the one shown there.
pub(crate) fn show_at_top(panel: Panel) {
    put(Place::Top, panel);
}

/// Shows no panel at the top from the next present on.
pub(crate) fn hide_top() {
    take_away(Place::Top);
}

/// (ours, C3BENCHHUD) Shows `panel` in the middle of the bottom from the next present on.
pub(crate) fn show_low(panel: Panel) {
    put(Place::Low, panel);
}

pub(crate) fn hide_low() {
    take_away(Place::Low);
}

/// (ours, C3BENCHHUD) Shows `panel` in the middle, under the menu's, from the next present on.
pub(crate) fn show_card(panel: Panel) {
    put(Place::Card, panel);
}

pub(crate) fn hide_card() {
    take_away(Place::Card);
}

/// Whether a panel shows in the middle (the settings menu, a benchmark's result).
pub(crate) fn middle_shown() -> bool {
    SLOTS[Place::Middle as usize].shown.load(Ordering::Acquire)
}

/// CGBJ C3OVERLAP (the user, 2026-12-06: "make sure the f3 menu and mod menu are not overlapping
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
    *MOD_MENU.lock().unwrap_or_else(|e| e.into_inner()) = span;
}

fn mod_menu() -> Option<MenuSpan> {
    *MOD_MENU.lock().unwrap_or_else(|e| e.into_inner())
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

/// The corner panel's left edge and the share of its size it is drawn at, beside the mod menu's
/// columns `menu` (output pixels) in an output `width` wide; `wide` is the panel's width at its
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

/// (C3OVERLAP, the user, 2026-12-06: "move the f3 menu down a bit, so the hud elements (health etc)
/// are showing") The corner's panel starts this share of the output's height down, under the title's
/// top HUD row (its weapon and ammunition reach about 16 % down at the top right, seen at 3440 x
/// 1440), and well above the minimap (from about 73 %).
const CORNER_TOP: f32 = 0.16;

/// The corner panel's top edge in an output `height` high for a panel `high` with `inset` from the
/// edges: [`CORNER_TOP`] down, or as far down as it still fits.
fn corner_top(height: u32, high: u32, inset: u32) -> u32 {
    let want = ((height as f32 * CORNER_TOP) as u32).max(inset);
    want.min(height.saturating_sub(high + inset)).max(inset.min(height.saturating_sub(high)))
}

/// (C3OVERLAP) Where the corner's panel stands at its corner while shown: its right edge with the gap
/// it keeps, its bottom edge, and the output's size, in the output's pixels.
static CORNER_EDGE: Mutex<Option<(u32, u32, u32, u32)>> = Mutex::new(None);

fn set_corner_edge(edge: Option<(u32, u32, u32, u32)>) {
    *CORNER_EDGE.lock().unwrap_or_else(|e| e.into_inner()) = edge;
}

/// (C3OVERLAP, the user, 2026-12-06: "the trainer should be to the right of the f3 menu") Where the
/// corner's panel covers the picture from its upper left corner, for the Z-ROX menu's page (version
/// 3 fields): its right edge with its gap and its bottom edge in 1/10000ths of the picture's width
/// and height (rounded up), and the picture's size; `None` while none is shown. The menu stands right
/// of it.
pub fn corner_covers() -> Option<((u32, u32), (u32, u32))> {
    let (right, bottom, width, height) = (*CORNER_EDGE.lock().unwrap_or_else(|e| e.into_inner()))?;
    covers(right, bottom, width, height)
}

fn covers(right: u32, bottom: u32, width: u32, height: u32) -> Option<((u32, u32), (u32, u32))> {
    if width == 0 || height == 0 || right == 0 || bottom == 0 {
        return None;
    }
    let share = |v: u32, of: u32| (u64::from(v.min(of)) * 10_000).div_ceil(u64::from(of)) as u32;
    Some(((share(right, width), share(bottom, height)), (width, height)))
}

/// Whether a panel is to be drawn.
pub(crate) fn shown() -> bool {
    SHOWN.load(Ordering::Acquire)
}

/// A cell of the grid before scaling: the smoothed glyph (10 x 18) and a
/// pixel of space on either side and below it.
const CELL_W: u32 = 12;
const GLYPH_H: u32 = 18;
/// Rows' heights before scaling, and the panel's margin.
const ROW_H: u32 = 26;
const TITLE_H: u32 = 34;
const RULE_H: u32 = 12;
const MARGIN: u32 = 20;

/// How a panel is drawn: the scale of its pixels, and its spacing before
/// scaling.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Look {
    /// Pixels of the picture for one before scaling; need not be whole.
    scale: f32,
    /// Around the rows, and between the panel's sides and its text.
    margin: u32,
    /// A plain row's height.
    row: u32,
    /// A line around the panel.
    border: bool,
}

impl Look {
    /// The settings menu's, at a whole scale.
    fn menu(scale: u32) -> Look {
        Look { scale: scale as f32, margin: MARGIN, row: ROW_H, border: true }
    }

    /// The corner panel's: closer set, with no line around it.
    fn corner(scale: f32) -> Look {
        Look { scale, margin: 12, row: 22, border: false }
    }

    /// A length before scaling, in the picture's pixels.
    fn px(&self, v: u32) -> u32 {
        (v as f32 * self.scale).round() as u32
    }
}

const BACKGROUND: [u8; 3] = [16, 18, 24];
const BORDER: [u8; 3] = [58, 74, 102];
const TITLE_BAND: [u8; 3] = [26, 32, 46];
const SELECTED_BAND: [u8; 3] = [36, 54, 86];
const RULE: [u8; 3] = [46, 54, 70];
const MARK: [u8; 3] = [238, 241, 246];

fn tone(tone: Tone) -> [u8; 3] {
    match tone {
        Tone::Heading => [238, 241, 246],
        Tone::Text => [214, 220, 230],
        Tone::Dim => [128, 138, 152],
        Tone::Value => [146, 210, 255],
        Tone::Fixed => [228, 182, 100],
        Tone::Now => [132, 204, 148],
        Tone::Later => [212, 170, 112],
        Tone::Rgb(colour) => colour,
    }
}

fn row_height(band: &Band, look: &Look) -> u32 {
    match band {
        Band::Title => TITLE_H,
        Band::Rule => RULE_H,
        Band::Bars(_) | Band::Head => 2 * look.row,
        Band::Meter { thick, .. } => u32::from(*thick) + 3,
        Band::Plain | Band::Selected => look.row,
    }
}

/// Where the first row starts before scaling: a title row against the
/// border, any other a margin below it.
fn top(panel: &Panel, look: &Look) -> u32 {
    if panel.rows.first().is_some_and(|r| r.band == Band::Title) { 1 } else { look.margin }
}

/// The panel's size in pixels before scaling.
fn size(panel: &Panel, look: &Look) -> (u32, u32) {
    let width = 2 * look.margin + u32::from(panel.columns) * CELL_W;
    let height = top(panel, look) + look.margin + panel.rows.iter().map(|r| row_height(&r.band, look)).sum::<u32>();
    (width, height)
}

/// The largest whole scale at which the menu's panel fits the output, from
/// one for each 1080 rows of it; 0 if it does not fit at 1.
fn scale(panel: &Panel, width: u32, height: u32) -> u32 {
    let (w, h) = size(panel, &Look::menu(1));
    let mut s = (height / 1080).max(1);
    while s > 0 && (w * s > width || h * s > height) {
        s -= 1;
    }
    s
}

/// (ours, C3BENCHHUD) The look a panel in the middle is drawn with: at [`scale`], or smaller where
/// it does not fit at 1 (the benchmark's result over ten spots on a 720-row output), down to half.
fn middle_look(panel: &Panel, width: u32, height: u32) -> Option<Look> {
    let s = scale(panel, width, height);
    if s > 0 {
        return Some(Look::menu(s));
    }
    let (w, h) = size(panel, &Look::menu(1));
    let fits = (width as f32 / w as f32).min(height as f32 / h as f32);
    (fits >= 0.5).then(|| Look { scale: fits, ..Look::menu(1) })
}

/// (ours, C3PCINFO) The corner's panel at `scale`, or as much smaller as an output `height` high
/// needs to hold it with `inset` above and below (in eighths, down to half): a small output at a
/// large DPI shows it smaller rather than not at all.
fn corner_look(panel: &Panel, scale: f32, inset: u32, height: u32) -> Look {
    let (_, h) = size(panel, &Look::corner(1.0));
    let fits = (height as f32 / (h + 2 * inset) as f32 * 8.0).floor() / 8.0;
    Look::corner(scale.min(fits.max(0.5)))
}

/// Whether a panel in the middle shows at its full size on an output.
#[cfg(test)]
pub(crate) fn fits_whole(panel: &Panel, width: u32, height: u32) -> bool {
    scale(panel, width, height) > 0
}

/// A panel drawn: `width` x `height` pixels, RGB, rows top to bottom.
pub(crate) struct Picture {
    pub(crate) width: u32,
    pub(crate) height: u32,
    pub(crate) pixels: Vec<[u8; 3]>,
}

/// Draws `panel` as `look` has it. An edge is its place before scaling
/// times the look's scale, rounded to a pixel. A glyph's pixels are laid
/// over the picture by how much of each of the picture's they cover, so
/// text keeps its shape at a scale that is not whole; at a whole scale
/// every pixel is covered wholly or not at all.
fn raster(panel: &Panel, look: Look) -> Picture {
    let (w, h) = size(panel, &look);
    let px = |v: u32| look.px(v);
    let (width, height) = (px(w).max(1), px(h).max(1));
    let one = px(1).max(1);
    let mut pixels = vec![BACKGROUND; (width * height) as usize];
    let mut fill = |x0: u32, y0: u32, x1: u32, y1: u32, colour: [u8; 3]| {
        let (x0, x1) = (x0.min(width), x1.min(width));
        for y in y0..y1.min(height) {
            let row = (y * width) as usize;
            if x0 < x1 {
                pixels[row + x0 as usize..row + x1 as usize].fill(colour);
            }
        }
    };
    if look.border {
        fill(0, 0, width, one, BORDER);
        fill(0, height - one, width, height, BORDER);
        fill(0, 0, one, height, BORDER);
        fill(width - one, 0, width, height, BORDER);
    }
    let mut y = top(panel, &look);
    // Text, drawn once the bands are down: column, top before scaling, the
    // glyphs' size (1, or 2 for a head row's first span), text, colour.
    let mut texts: Vec<(u32, u32, u32, &str, [u8; 3])> = Vec::new();
    for row in &panel.rows {
        let rh = row_height(&row.band, &look);
        let (y0, y1) = (px(y), px(y + rh));
        match &row.band {
            Band::Title => fill(one, y0, width - one, y1, TITLE_BAND),
            Band::Selected => fill(px(look.margin / 2), y0, width - px(look.margin / 2), y1, SELECTED_BAND),
            Band::Rule => {
                let line = px(y + rh / 2);
                fill(px(look.margin), line, width - px(look.margin), line + one, RULE);
            }
            Band::Bars(bars) => {
                // A baseline, and the bars standing on it in slots of three
                // (two of bar, one of gap) before scaling.
                let (left, right) = (look.margin, w - look.margin);
                let base = y + rh - 1;
                fill(px(left), px(base), px(right), y1, RULE);
                let shown = bars.len().min(((right - left) / 3) as usize);
                let mut x = right - shown as u32 * 3;
                for &(tall, tone_of) in &bars[bars.len() - shown..] {
                    let bar = (u32::from(tall) * (rh - 2) / 255).max(u32::from(tall > 0));
                    fill(px(x), px(base - bar), px(x + 2), px(base), tone(tone_of));
                    x += 3;
                }
                y += rh;
                continue;
            }
            Band::Meter { parts, mark, thick } => {
                let (left, right) = (px(look.margin), px(w - look.margin));
                let (top, bottom) = (px(y + 1), px(y + 1 + u32::from(*thick)));
                let bottom = bottom.max(top + 1);
                fill(left, top, right, bottom, RULE);
                let along = |at: u64| left + (at * u64::from(right - left) / u64::from(u16::MAX)) as u32;
                let mut at = 0u64;
                for &(len, colour) in parts {
                    let next = (at + u64::from(len)).min(u64::from(u16::MAX));
                    fill(along(at), top, along(next), bottom, colour);
                    at = next;
                }
                if let Some(mark) = mark {
                    let x = along(u64::from(*mark)).min(right - one);
                    fill(x, y0, x + one, y1, MARK);
                }
                y += rh;
                continue;
            }
            Band::Plain | Band::Head => {}
        }
        // Glyphs sit in the middle of their row. In a head row the first
        // span's are twice the size and the others stand on its baseline (a
        // glyph's is 14 of its 18 rows down).
        let head = row.band == Band::Head;
        let first = y + rh.saturating_sub(GLYPH_H * if head { 2 } else { 1 }) / 2;
        for (n, span) in row.spans.iter().enumerate() {
            let (big, at) = match (head, n) {
                (true, 0) => (2, first),
                (true, _) => (1, first + 14),
                (false, _) => (1, first),
            };
            texts.push((u32::from(span.column), at, big, span.text.as_str(), tone(span.tone)));
        }
        y += rh;
    }
    for (column, top, big, text, colour) in texts {
        for (i, c) in text.chars().enumerate() {
            let column = column + i as u32 * big;
            if column + big > u32::from(panel.columns) {
                break;
            }
            if c == ' ' {
                continue;
            }
            let glyph = font::glyph(c);
            let left = look.margin + column * CELL_W + big;
            // The picture's pixels for one of the glyph's.
            let k = look.scale * big as f32;
            let (x0, y0) = (px(left), px(top));
            let x1 = px(left + glyph[0].len() as u32 * big).min(width);
            let y1 = px(top + GLYPH_H * big).min(height);
            for y in y0..y1 {
                let (v0, v1) = ((y - y0) as f32 / k, (y + 1 - y0) as f32 / k);
                for x in x0..x1 {
                    let (u0, u1) = ((x - x0) as f32 / k, (x + 1 - x0) as f32 / k);
                    let mut cover = 0.0f32;
                    for gy in (v0 as usize)..glyph.len().min(v1.ceil() as usize) {
                        let tall = v1.min(gy as f32 + 1.0) - v0.max(gy as f32);
                        for gx in (u0 as usize)..glyph[gy].len().min(u1.ceil() as usize) {
                            if glyph[gy][gx] {
                                cover += tall * (u1.min(gx as f32 + 1.0) - u0.max(gx as f32));
                            }
                        }
                    }
                    let cover = (cover / ((u1 - u0) * (v1 - v0))).clamp(0.0, 1.0);
                    if cover > 0.0 {
                        let at = (y * width + x) as usize;
                        let under = pixels[at];
                        pixels[at] = std::array::from_fn(|n| {
                            (f32::from(under[n]) + (f32::from(colour[n]) - f32::from(under[n])) * cover).round() as u8
                        });
                    }
                }
            }
        }
    }
    Picture {
        width,
        height,
        pixels,
    }
}

/// How a back buffer's texel is laid out.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Texel {
    Rgba8,
    Bgra8,
    Rgb10a2,
    /// Four half floats; the colours are made linear.
    Rgba16f,
}

impl Texel {
    pub(crate) fn bytes(self) -> usize {
        if self == Texel::Rgba16f { 8 } else { 4 }
    }
}

/// An f32 in [0, 1] as an IEEE half (normal values and zero only).
fn half(v: f32) -> u16 {
    if v <= 0.0 {
        return 0;
    }
    let bits = v.to_bits();
    let exp = ((bits >> 23) & 0xFF) as i32 - 127 + 15;
    if exp <= 0 {
        return 0;
    }
    ((exp as u16) << 10) | ((bits >> 13) & 0x3FF) as u16
}

/// Writes `picture` into `to`, rows `pitch` bytes apart, as `texel`s.
/// The colours are display values: stored as they are in the eight- and
/// ten-bit formats (which the title's frame fills with display values),
/// made linear for the float one.
///
/// # Safety
/// `to` must be writable for `pitch * picture.height` bytes, and `pitch`
/// at least `picture.width * texel.bytes()`.
pub(crate) unsafe fn encode(picture: &Picture, texel: Texel, to: *mut u8, pitch: usize) {
    let linear = |v: u8| {
        let c = f32::from(v) / 255.0;
        if c <= 0.04045 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    };
    for y in 0..picture.height as usize {
        let row = &picture.pixels[y * picture.width as usize..(y + 1) * picture.width as usize];
        // SAFETY: inside the caller's rows.
        let out = unsafe { to.add(y * pitch) };
        for (x, &[r, g, b]) in row.iter().enumerate() {
            // SAFETY: as above; `x` is below the width.
            unsafe {
                match texel {
                    Texel::Rgba8 => out
                        .add(4 * x)
                        .cast::<[u8; 4]>()
                        .write_unaligned([r, g, b, 255]),
                    Texel::Bgra8 => out
                        .add(4 * x)
                        .cast::<[u8; 4]>()
                        .write_unaligned([b, g, r, 255]),
                    Texel::Rgb10a2 => {
                        let ten = |v: u8| u32::from(v) * 1023 / 255;
                        let v = ten(r) | ten(g) << 10 | ten(b) << 20 | 3 << 30;
                        out.add(4 * x).cast::<u32>().write_unaligned(v);
                    }
                    Texel::Rgba16f => {
                        let v = [half(linear(r)), half(linear(g)), half(linear(b)), half(1.0)];
                        out.add(8 * x).cast::<[u16; 4]>().write_unaligned(v);
                    }
                }
            }
        }
    }
}

/// The panel to draw at `place`: its number, its picture and the look it
/// was drawn with (`look_of` gives it, or none if the panel does not fit),
/// unless it is the one numbered `drawn`. Drawn outside the place's lock,
/// which [`show`] takes.
fn picture(place: Place, drawn: u64, look_of: impl FnOnce(&Panel) -> Option<Look>) -> Option<(u64, Picture, Look)> {
    let (number, panel) = {
        let panel = SLOTS[place as usize].panel.lock().unwrap_or_else(|e| e.into_inner());
        let (number, panel) = panel.as_ref()?;
        if *number == drawn {
            return None;
        }
        (*number, panel.clone())
    };
    let look = look_of(&panel)?;
    Some((number, raster(&panel, look), look))
}

pub(crate) use copy::record;

/// The copy of the drawn panel into the back buffer (D3D12).
mod copy {
    use std::sync::Mutex;

    use windows::Win32::Graphics::Direct3D12::*;
    use windows::Win32::Graphics::Dxgi::Common::*;

    use super::{
        Look, PLACES, Panel, Place, SLOTS, Texel, beside_menu, corner_look, corner_top, encode, menu_columns, middle_look, mod_menu, picture, set_corner_edge, size,
    };

    /// A place's drawn panel: an upload buffer laid out as a texture of the
    /// back buffer's format, for one output, and the number of the panel in
    /// it. A changed panel is drawn into a new buffer; the one before lives
    /// on with the lists that copy from it.
    struct Drawn {
        output: (u32, u32, i32),
        buffer: Option<(ID3D12Resource, D3D12_PLACED_SUBRESOURCE_FOOTPRINT)>,
        number: u64,
        /// How far the picture stands in from the output's edges (the
        /// corner's panel).
        inset: u32,
        /// (C3OVERLAP) The share of its size the corner's panel was drawn at.
        share: f32,
    }

    /// Between the corner's panel and the output's edges, before scaling.
    const CORNER_INSET: u32 = 16;

    /// The scale the corner's panel is drawn at: the monitor's scale for
    /// text (its DPI over 96) times how much the picture is stretched into
    /// the window, so that the panel is as large on the screen as the
    /// system's setting asks of text. At 96 DPI it is 3/4: the font's lines
    /// are 18 pixels, a little above the system's own text. In eighths, so
    /// that the panel's edges fall the same from one drawing to the next.
    fn corner_scale(back_height: u32) -> f32 {
        const AT_96_DPI: f32 = 0.75;
        let (dpi, client_height) = crate::host::shown_dpi().unwrap_or((96, back_height));
        let stretch = if client_height > 0 { back_height as f32 / client_height as f32 } else { 1.0 };
        ((dpi as f32 / 96.0 * AT_96_DPI * stretch * 8.0).round() / 8.0).clamp(0.5, 4.0)
    }

    static DRAWN: [Mutex<Option<Drawn>>; PLACES.len()] = [const { Mutex::new(None) }; PLACES.len()];

    fn texel(format: DXGI_FORMAT) -> Option<Texel> {
        Some(match format {
            DXGI_FORMAT_R8G8B8A8_UNORM => Texel::Rgba8,
            DXGI_FORMAT_B8G8R8A8_UNORM => Texel::Bgra8,
            DXGI_FORMAT_R10G10B10A2_UNORM => Texel::Rgb10a2,
            DXGI_FORMAT_R16G16B16A16_FLOAT => Texel::Rgba16f,
            _ => return None,
        })
    }

    /// Records into `list` the copies of the panels shown into `back` (in
    /// the copy-destination state, `width` x `height` of `format`), drawing
    /// a panel first if it changed. Returns the buffers copied from, which
    /// the caller keeps until the list has run; `None` if nothing was
    /// recorded.
    pub(crate) fn record(
        host: &crate::host::Host,
        list: &ID3D12GraphicsCommandList,
        back: &ID3D12Resource,
        format: DXGI_FORMAT,
        width: u32,
        height: u32,
    ) -> Option<Vec<ID3D12Resource>> {
        let texel = texel(format)?;
        if !SLOTS[Place::Corner as usize].shown.load(std::sync::atomic::Ordering::Acquire) {
            set_corner_edge(None);
        }
        let buffers: Vec<ID3D12Resource> = PLACES
            .iter()
            .filter(|&&place| SLOTS[place as usize].shown.load(std::sync::atomic::Ordering::Acquire))
            .filter_map(|&place| record_one(host, list, back, format, texel, width, height, place))
            .collect();
        (!buffers.is_empty()).then_some(buffers)
    }

    /// [`record`] for the panel at `place`.
    #[allow(clippy::too_many_arguments)]
    fn record_one(
        host: &crate::host::Host,
        list: &ID3D12GraphicsCommandList,
        back: &ID3D12Resource,
        format: DXGI_FORMAT,
        texel: Texel,
        width: u32,
        height: u32,
        place: Place,
    ) -> Option<ID3D12Resource> {
        let mut drawn = DRAWN[place as usize].lock().unwrap_or_else(|e| e.into_inner());
        let output = (width, height, format.0);
        if drawn.as_ref().is_some_and(|d| d.output != output) {
            *drawn = None;
        }
        let d = drawn.get_or_insert_with(|| Drawn { output, buffer: None, number: 0, inset: 0, share: 1.0 });
        // (C3OVERLAP) The corner's panel keeps clear of the open mod menu: where it goes, and the
        // share of its size that fits there (a new share draws it again).
        let menu = mod_menu().map(|m| menu_columns(m, width));
        // The corner's home edge: its right edge at full size with the gap it keeps (`home_right`).
        let (beside, share, home_right) = match place {
            Place::Corner => {
                let look = Look::corner(corner_scale(height));
                let columns = SLOTS[place as usize].panel.lock().unwrap_or_else(|e| e.into_inner()).as_ref().map(|(_, p)| p.columns);
                let inset = look.px(CORNER_INSET);
                match columns {
                    Some(c) => {
                        let wide = look.px(2 * look.margin + u32::from(c) * super::CELL_W);
                        let (x, share) = beside_menu(width, wide, inset, menu);
                        (x, share, inset + wide + inset)
                    }
                    None => (inset, 1.0, 0),
                }
            }
            _ => (0, 1.0, 0),
        };
        let redraw = if share != d.share { u64::MAX } else { d.number };
        let look_of = |panel: &Panel| match place {
            Place::Middle | Place::Card => middle_look(panel, width, height),
            Place::Corner | Place::Top | Place::Low => {
                let look = if place == Place::Corner {
                    corner_look(panel, corner_scale(height) * share, CORNER_INSET, height)
                } else {
                    Look::corner(corner_scale(height))
                };
                let (w, h) = size(panel, &look);
                (look.px(w + 2 * CORNER_INSET) <= width && look.px(h + 2 * CORNER_INSET) <= height).then_some(look)
            }
        };
        let began = crate::texcut::watched().then(std::time::Instant::now); // CGBJ C3DROPIT
        if let Some((number, picture, look)) = picture(place, redraw, look_of) {
            let pitch = (picture.width as u64 * texel.bytes() as u64)
                .next_multiple_of(u64::from(D3D12_TEXTURE_DATA_PITCH_ALIGNMENT));
            let (resource, data) = host.upload_buffer(crate::hostmem::Pool::Upload, pitch * u64::from(picture.height))?;
            let footprint = D3D12_PLACED_SUBRESOURCE_FOOTPRINT {
                Offset: 0,
                Footprint: D3D12_SUBRESOURCE_FOOTPRINT {
                    Format: format,
                    Width: picture.width,
                    Height: picture.height,
                    Depth: 1,
                    RowPitch: pitch as u32,
                },
            };
            // SAFETY: the new buffer, mapped, is `pitch` bytes a row for the
            // picture's rows, and nothing reads it yet.
            unsafe { encode(&picture, texel, data, pitch as usize) };
            if let Some(began) = began {
                crate::texcut::took(crate::texcut::N::Panels, crate::texcut::N::PanelNs, None, crate::texcut::nanos(began.elapsed()));
            }
            d.buffer = Some((resource, footprint));
            d.number = number;
            d.inset = if matches!(place, Place::Middle | Place::Card) { 0 } else { look.px(CORNER_INSET) };
            d.share = share;
        }
        let (buffer, footprint) = d.buffer.as_ref()?;
        let f = footprint.Footprint;
        let inset = d.inset;
        if f.Width + inset > width || f.Height + inset > height {
            return None;
        }
        let (x, y) = match place {
            Place::Middle | Place::Card => ((width - f.Width) / 2, (height - f.Height) / 2),
            // (C3OVERLAP) Under the title's top HUD row; beside the mod menu while it is open, if it
            // reaches the corner (a Z-ROX menu that reads the page stands right of the panel instead).
            Place::Corner => {
                let y = corner_top(height, f.Height, inset);
                set_corner_edge((home_right > 0).then_some((home_right, y + f.Height, width, height)));
                (beside.min(width - f.Width), y)
            }
            Place::Top => ((width - f.Width) / 2, inset),
            Place::Low => ((width - f.Width) / 2, height - f.Height - inset),
        };
        let from = D3D12_TEXTURE_COPY_LOCATION {
            // SAFETY: a borrowed pointer the location never releases.
            pResource: unsafe { std::mem::transmute_copy(buffer) },
            Type: D3D12_TEXTURE_COPY_TYPE_PLACED_FOOTPRINT,
            Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 { PlacedFootprint: *footprint },
        };
        let to = D3D12_TEXTURE_COPY_LOCATION {
            // SAFETY: as above.
            pResource: unsafe { std::mem::transmute_copy(back) },
            Type: D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX,
            Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 { SubresourceIndex: 0 },
        };
        // SAFETY: an open list; the back buffer is a copy destination and
        // holds the footprint at (x, y); the caller keeps the buffer until
        // the list has run.
        unsafe { list.CopyTextureRegion(&to, x, y, 0, &from, None) };
        Some(buffer.clone())
    }
}

#[cfg(test)]
mod overlap_tests {
    use super::{CORNER_TOP, MenuSpan, beside_menu, corner_top, covers, menu_columns};

    /// The corner's panel starts under the title's top HUD row, and always fits the output.
    #[test]
    fn the_panel_starts_under_the_hud_row() {
        assert_eq!(corner_top(1440, 430, 12), (1440.0 * CORNER_TOP) as u32, "3440 x 1440");
        assert_eq!(corner_top(1080, 330, 12), (1080.0 * CORNER_TOP) as u32);
        assert_eq!(corner_top(720, 700, 12), 12, "too tall to move down: its inset");
        assert_eq!(corner_top(720, 680, 12), 28, "as far down as fits");
        assert_eq!(corner_top(720, 600, 12), 108, "as far down as fits, again");
    }

    /// (C3BENCHHUD) A panel too tall for the output at scale 1 is drawn smaller, inside it.
    #[test]
    fn a_tall_panel_is_drawn_smaller() {
        let row = || super::Row { band: super::Band::Plain, spans: Vec::new() };
        let panel = |n: usize| super::Panel { columns: 76, rows: (0..n).map(|_| row()).collect() };
        assert_eq!(super::middle_look(&panel(10), 1280, 720).unwrap().scale, 1.0);
        let tall = panel(36);
        assert_eq!(super::scale(&tall, 1280, 720), 0);
        let drawn = super::raster(&tall, super::middle_look(&tall, 1280, 720).unwrap());
        assert!(drawn.width <= 1280 && (718..=720).contains(&drawn.height), "{} x {}", drawn.width, drawn.height);
        assert!(super::middle_look(&panel(100), 1280, 720).is_none());
    }

    /// CGBJ C3DROPIT: what drawing the corner's panel anew costs the presenting thread (at most four
    /// times a second, while it is shown). By hand, it measures:
    /// `cargo test -p larp-gpu --lib -- --ignored a_panels_cost --nocapture`.
    #[test]
    #[ignore = "a measurement; run by hand"]
    fn a_panels_cost() {
        let row = |n: usize| super::Row {
            band: super::Band::Plain,
            spans: vec![super::Span { column: 1, text: format!("a row of text {n:>4}  12.34 ms"), tone: super::Tone::Text }],
        };
        let panel = super::Panel { columns: 34, rows: (0..28).map(row).collect() };
        let mut ms: Vec<f64> = (0..40)
            .map(|_| {
                let began = std::time::Instant::now();
                let picture = super::raster(&panel, super::corner_look(&panel, 1.0, 16, 1440));
                let pitch = picture.width as usize * 4;
                let mut to = vec![0u8; pitch * picture.height as usize];
                // SAFETY: as large as the picture's rows.
                unsafe { super::encode(&picture, super::Texel::Rgb10a2, to.as_mut_ptr(), pitch) };
                std::hint::black_box(&to);
                began.elapsed().as_secs_f64() * 1e3
            })
            .collect();
        ms.sort_by(f64::total_cmp);
        println!("a corner panel of 28 rows drawn anew: median {:.2} ms, most {:.2}", ms[ms.len() / 2], ms[ms.len() - 1]);
    }

    /// (C3PCINFO) The corner's panel keeps its size where the output has room, and is made smaller
    /// where it has not.
    #[test]
    fn a_tall_corner_panel_is_drawn_smaller() {
        let row = || super::Row { band: super::Band::Plain, spans: Vec::new() };
        let panel = super::Panel { columns: 30, rows: (0..40).map(|_| row()).collect() };
        assert_eq!(super::corner_look(&panel, 0.75, 16, 1440).scale, 0.75);
        for (scale, height) in [(1.5, 1080), (1.125, 720), (0.75, 600)] {
            let look = super::corner_look(&panel, scale, 16, height);
            let (_, h) = super::size(&panel, &look);
            assert!(look.scale < scale && look.px(h + 32) <= height, "{height}: {}", look.scale);
        }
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
    /// with the UI the output's size or the title's fixed 3840 x 2160: the panel (its width at the
    /// 96 to 192 DPI scales, 0.75 to 1.5 of 432) ends up clear of the menu, at full size wherever
    /// the output has room beside it.
    #[test]
    fn the_panel_keeps_clear_of_the_mod_menu() {
        let outputs = [
            (1280, 720), (1600, 900), (1920, 1080), (2560, 1440), (3840, 2160), (1680, 1050), (1920, 1200), (2560, 1600),
            (2560, 1080), (3440, 1440), (3840, 1600), (4296, 1800), (5120, 2160), (3840, 1080), (5120, 1440),
        ];
        for (w, h) in outputs {
            for ui in [(w, h), (3840, 2160)] {
                let (left, right) = menu_columns(menu(ui), w);
                for panel in [324, 432, 648] {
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
