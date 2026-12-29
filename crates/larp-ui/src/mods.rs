//! The Z-ROX menu as it is drawn (docs/topics/ui.md "The mod menu"): the trainer in the title says what stands on it
//! (what it told its Scaleform movie before, [`View`]), the layer draws it here, of the same parts as the F10 menu.
//!
//! From the top: the banner with the name, the bar with the page's name (or the search, or a text asked for) and the
//! place in the list, the rows in view, the keys; under it, in a panel of its own, what the picked row does.

use std::sync::Arc;

use crate::draw::{Align, Rect};
use crate::menu::{Cap, Device, PadKey};
use crate::parts::{self, letters};
use crate::theme::*;
use crate::{Draw, Face, Fill, Icon, Style};

/// A row of the page.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Row {
    pub kind: Kind,
    pub label: String,
    /// At its right end: a value, a key, a count.
    pub detail: String,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Kind {
    #[default]
    Action,
    /// Opens a page.
    Page,
    Switch(bool),
    /// Only told ("No matches").
    Note,
}

/// A text being typed, in the bar in place of the page's name.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Field {
    /// What it is for: "Search", or what a text was asked for.
    pub name: String,
    pub text: String,
}

/// The menu as it stands: the rows in view, not the whole page.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct View {
    pub title: String,
    pub field: Option<Field>,
    /// The mouse is on the menu, and a click on the bar does this ("Back").
    pub back: Option<String>,
    /// Under the name in the banner ("MOD MENU").
    pub tag: String,
    /// The picked row's place in the whole page, from 1, and how many there are ("3 / 41").
    pub place: usize,
    pub count: usize,
    pub rows: Vec<Row>,
    pub at: Option<usize>,
    /// What the picked row does.
    pub about: String,
    /// What just happened, told for a moment, above it.
    pub note: Option<String>,
    /// A page of its own in the middle of the picture, not the list at the left.
    pub centred: bool,
    /// The words beside the keys at the foot: select, back, search, give a key.
    pub words: [String; 4],
    pub device: Device,
}

/// What was drawn, and where its parts stand in the picture's pixels, for the mouse.
#[derive(Clone)]
pub struct Drawn {
    pub scene: Arc<Draw>,
    /// The menu without what is said under it.
    pub panel: Rect,
    /// A click on it starts a search.
    pub banner: Rect,
    /// A click on it goes back.
    pub bar: Rect,
    pub rows: Vec<Rect>,
}

/// The fewest and the most rows shown at once.
pub const FEWEST: usize = 10;
pub const MOST: usize = 20;

// The menu's measures in units of a 1080-row picture.
const WIDE: f32 = 470.0;
/// From the picture's edges; what the menu keeps from the stats comes with their edge.
const SIDE: f32 = 40.0;
const TOP: f32 = 44.0;
const PAD: f32 = 12.0;
const BANNER: f32 = 86.0;
const BAR: f32 = 36.0;
const ROW: f32 = 40.0;
const GAP: f32 = 3.0;
const FOOT: f32 = 40.0;
/// Between the banner, the bar and the rows.
const SPACE: f32 = 8.0;
/// Under the menu, for what the picked row does and the picture's edge.
const UNDER: f32 = 322.0;
/// The least of it, on a low picture.
const UNDER_LEAST: f32 = 120.0;

const DOWN: f32 = std::f32::consts::FRAC_PI_2;

fn high(rows: usize) -> f32 {
    PAD + BANNER + SPACE + BAR + SPACE + (ROW + GAP) * rows as f32 - GAP + FOOT
}

/// How many rows a picture has room for: twelve on a 16:9 one, more on a taller one.
pub fn rows_for(size: [u32; 2]) -> usize {
    let room = size[1] as f32 / unit(size) - TOP - high(0) - UNDER;
    ((room / (ROW + GAP)).max(0.0) as usize).clamp(FEWEST, MOST)
}

/// The size of one unit of the menu: the scene's, smaller where `rows` would not fit.
fn unit_for(size: [u32; 2], rows: usize) -> f32 {
    unit(size).min(size[1] as f32 / (TOP + high(rows) + UNDER_LEAST))
}

/// Draws the menu for a picture of `size`, its left edge no further left than `left` (the stats may stand there).
pub fn draw(view: &View, size: [u32; 2], left: f32) -> Drawn {
    let shown = view.rows.len().clamp(1, MOST);
    let u = unit_for(size, shown);
    let mut d = Draw::new(size);
    let (wide, tall) = (WIDE * u, high(shown) * u);
    let (w, h) = (size[0] as f32, size[1] as f32);
    let (x, y) = if view.centred {
        ((w - wide) / 2.0, ((h - tall) / 2.0 - 60.0 * u).max(TOP * u))
    } else {
        (left.max(SIDE * u).min(w - wide - 8.0 * u).max(0.0), TOP * u)
    };
    let panel = Rect::at(x, y, wide, tall).snapped();
    parts::panel(&mut d, panel, u);
    let inner = panel.inset(PAD * u, PAD * u);

    let banner = Rect::at(inner.x0, inner.y0, inner.w(), BANNER * u).snapped();
    parts::banner(&mut d, banner, "Z-ROX", 44.0, &view.tag, 0.0, u);

    let bar = Rect::at(inner.x0, banner.y1 + SPACE * u, inner.w(), BAR * u).snapped();
    the_bar(&mut d, bar, view, u);

    let mut top = bar.y1 + SPACE * u;
    let list_top = top;
    let mut rows = Vec::with_capacity(view.rows.len());
    for (i, row) in view.rows.iter().take(MOST).enumerate() {
        let r = Rect::at(inner.x0, top, inner.w(), ROW * u).snapped();
        the_row(&mut d, r, row, view.at == Some(i), u);
        rows.push(r);
        top += (ROW + GAP) * u;
    }
    let list = Rect::new(inner.x0, list_top, inner.x1, list_top + ((ROW + GAP) * shown as f32 - GAP) * u);
    if view.count > view.rows.len() && !view.rows.is_empty() {
        scroll(&mut d, Rect::at(inner.x1 + 4.5 * u, list.y0, 3.0 * u, list.h()), view, u);
    }

    foot(&mut d, Rect::new(inner.x0, list.y1, inner.x1, panel.y1), view, u);
    under(&mut d, Rect::new(panel.x0, panel.y1 + SPACE * u, panel.x1, h - 12.0 * u), view, u);
    Drawn { scene: Arc::new(d), panel, banner, bar, rows }
}

/// The page's name, or what is typed; the place in the list at the right.
fn the_bar(d: &mut Draw, r: Rect, view: &View, u: f32) {
    let mid = r.center()[1];
    let mut right = r.x1;
    if view.count > 0 {
        let text = format!("{} / {}", view.place, view.count);
        let wide = parts::chip_width(d, &text, u);
        parts::chip(d, r.x1 - wide - if view.field.is_some() { 7.0 * u } else { 0.0 }, mid, &text, PINK, u);
        right -= wide + 12.0 * u;
    }
    let mut x = r.x0 + 4.0 * u;
    if let Some(field) = &view.field {
        d.rect(r, 9.0 * u, WHITE.alpha(0.07));
        d.stroke(r, 9.0 * u, (1.5 * u).max(1.0), Fill::Across(PINK, ORANGE.alpha(0.7), 0.0));
        x += 8.0 * u;
        let name = letters::section(u).colored(PINK.mix(TEXT, 0.45));
        let room = Rect::new(x, r.y0, x + (right - x) * 0.6, r.y1);
        x = d.label(room, Align::Left, &field.name.to_uppercase(), &name).x1 + 10.0 * u;
        let style = letters::label(u);
        // The end of a long text is the part being typed.
        let mut text = field.text.as_str();
        while d.width(text, &style) > right - x - 6.0 * u {
            let mut rest = text.chars();
            if rest.next().is_none() {
                break;
            }
            text = rest.as_str();
        }
        let end = d.label(Rect::new(x, r.y0, right, r.y1), Align::Left, text, &style).x1;
        d.rect(Rect::at(end + 2.0 * u, mid - 9.0 * u, 2.0 * u, 18.0 * u), u, ORANGE);
        return;
    }
    if let Some(back) = &view.back {
        let style = Style::new(Face::Strong, 14.0 * u, TEXT);
        let b = Rect::at(r.x0, mid - 14.0 * u, d.width(back, &style) + 34.0 * u, 28.0 * u);
        d.rect(b, 7.0 * u, WHITE.alpha(0.1));
        d.stroke(b, 7.0 * u, u.max(1.0), WHITE.alpha(0.16));
        d.icon(Icon::Left, [b.x0 + 13.0 * u, mid], 15.0 * u, PINK.mix(WHITE, 0.3));
        d.label(Rect::new(b.x0 + 24.0 * u, b.y0, b.x1, b.y1), Align::Left, back, &style);
        x = b.x1 + 12.0 * u;
    } else {
        d.rect(Rect::at(x, mid - 10.0 * u, 3.5 * u, 20.0 * u), 1.75 * u, Fill::Across(PINK, ORANGE, DOWN));
        x += 13.0 * u;
    }
    d.label(Rect::new(x, r.y0, right, r.y1), Align::Left, &view.title, &Style::new(Face::Display, 21.0 * u, TEXT));
}

fn the_row(d: &mut Draw, r: Rect, row: &Row, picked: bool, u: f32) {
    let mid = r.center()[1];
    let inner = r.inset(14.0 * u, 0.0);
    if row.kind == Kind::Note {
        parts::card(d, r, u);
        d.label(inner, Align::Left, &row.label, &letters::label(u).colored(FAINT));
        return;
    }
    if picked { parts::card_picked(d, r, u) } else { parts::card(d, r, u) }
    let mut right = inner.x1;
    match row.kind {
        Kind::Switch(on) => right = parts::switch(d, r.x1 - 10.0 * u, mid, f32::from(u8::from(on)), u).x0 - 10.0 * u,
        Kind::Page => {
            let color = if picked { ORANGE.mix(WHITE, 0.35) } else { FAINT };
            d.icon(Icon::Right, [r.x1 - 18.0 * u, mid], 18.0 * u, color);
            right = r.x1 - 34.0 * u;
        }
        Kind::Action | Kind::Note => {}
    }
    let label = letters::label(u);
    if !row.detail.is_empty() {
        // The label comes first; what it leaves is the detail's, and at least a third of the row.
        let style = letters::body(u).colored(if picked { TEXT } else { SOFT });
        let room = right - inner.x0;
        let least = (room - d.width(&row.label, &label) - 14.0 * u).max(room * 0.34);
        let b = d.label(Rect::new(right - least, r.y0, right, r.y1), Align::Right, &row.detail, &style);
        right = b.x0 - 12.0 * u;
    }
    let label = if picked { label.colored(WHITE) } else { label };
    d.label(Rect::new(inner.x0, r.y0, right, r.y1), Align::Left, &row.label, &label);
}

/// Where the rows in view stand in the page.
fn scroll(d: &mut Draw, r: Rect, view: &View, u: f32) {
    let count = view.count as f32;
    let first = view.place.saturating_sub(1 + view.at.unwrap_or(0)) as f32;
    let high = (r.h() * view.rows.len() as f32 / count).max(18.0 * u);
    let most = (count - view.rows.len() as f32).max(1.0);
    let y = r.y0 + (r.h() - high) * (first / most).min(1.0);
    d.rect(r, 1.5 * u, WHITE.alpha(0.08));
    d.rect(Rect::at(r.x0, y, r.w(), high), 1.5 * u, Fill::Across(PINK, ORANGE, DOWN));
}

/// The keys, for what the player holds.
fn foot(d: &mut Draw, r: Rect, view: &View, u: f32) {
    let key = |name: &str| Cap::Key(name.to_owned());
    let hints: [(Vec<Cap>, &str); 5] = match view.device {
        Device::Keyboard => [
            (vec![key("↑"), key("↓")], ""),
            (vec![key("Enter")], &view.words[0]),
            (vec![key("Esc")], &view.words[1]),
            (vec![key("Caps")], &view.words[2]),
            (vec![key("Ins")], &view.words[3]),
        ],
        Device::Xbox | Device::PlayStation => [
            (vec![Cap::Pad(PadKey::UpDown)], ""),
            (vec![Cap::Pad(PadKey::A)], &view.words[0]),
            (vec![Cap::Pad(PadKey::B)], &view.words[1]),
            (vec![Cap::Pad(PadKey::LeftRight)], &view.words[2]),
            (vec![Cap::Pad(PadKey::Y)], &view.words[3]),
        ],
    };
    // Smaller than the F10 menu's, for a narrow foot; what does not fit is left out from the end.
    let u = u * 0.86;
    let style = letters::body(u).colored(SOFT);
    let mid = r.center()[1];
    let mut x = r.x0 + 2.0 * u;
    for (caps, word) in &hints {
        let wide: f32 = caps.iter().map(|c| parts::cap_width(d, c, u) + 3.0 * u).sum();
        let text = if word.is_empty() { 0.0 } else { d.width(word, &style) + 4.0 * u };
        if x + wide + text > r.x1 {
            break;
        }
        for c in caps {
            x = parts::cap(d, x, mid, c, view.device, u) + 3.0 * u;
        }
        if !word.is_empty() {
            let line = Rect::new(x + 2.0 * u, r.y0, r.x1, r.y1);
            x = d.label(line, Align::Left, word, &style).x1;
        }
        x += 12.0 * u;
    }
}

/// What the picked row does, and before it what just happened, in a panel as high as they need, within `room`.
fn under(d: &mut Draw, room: Rect, view: &View, u: f32) {
    let note = view.note.as_deref().unwrap_or("");
    if (view.about.trim().is_empty() && note.trim().is_empty()) || room.is_empty() {
        return;
    }
    let (body, leading) = (letters::body(u), 21.0 * u);
    let pad = 16.0 * u;
    let wide = room.w() - 2.0 * pad;
    let lines = |text: &str, style: &Style, wide: f32| if text.trim().is_empty() { 0 } else { crate::text::wrap(text, style, wide).len() };
    let strong = Style::new(Face::Strong, 15.0 * u, TEXT);
    let told = lines(note, &strong, wide - 40.0 * u);
    // The note's box, and the gap after it.
    let box_high = if told > 0 { leading * told as f32 + 16.0 * u } else { 0.0 };
    let mut said = lines(&view.about, &body, wide);
    let gap = if told > 0 && said > 0 { 12.0 * u } else { 0.0 };
    let fits = ((room.h() - 2.0 * pad - box_high - gap) / leading).max(0.0) as usize;
    said = said.min(fits);
    let high = 2.0 * pad + box_high + gap + leading * said as f32 - if said > 0 { 5.0 * u } else { 0.0 };
    let r = Rect::at(room.x0, room.y0, room.w(), high.min(room.h())).snapped();
    parts::panel(d, r, u);
    let mut y = r.y0 + pad;
    if told > 0 {
        let b = Rect::at(r.x0 + pad - 6.0 * u, y - 4.0 * u, wide + 12.0 * u, box_high);
        d.rect(b, 8.0 * u, ORANGE.alpha(0.14));
        d.stroke(b, 8.0 * u, u.max(1.0), ORANGE.alpha(0.4));
        let first = b.y0 + 8.0 * u + leading / 2.0;
        d.icon(Icon::Info, [b.x0 + 18.0 * u, first], 18.0 * u, ORANGE.mix(WHITE, 0.3));
        let baseline = first + crate::text::cap(&strong) / 2.0;
        d.paragraph(b.x0 + 36.0 * u, baseline, wide - 40.0 * u, leading, told, note, &strong);
        y = b.y1 + gap;
    }
    if said > 0 {
        let baseline = y + 7.0 * u + crate::text::cap(&body) / 2.0;
        d.paragraph(r.x0 + pad, baseline, wide, leading, said, &view.about, &body);
    }
}

/// Whether Windows has every letter of `text` in a font the scenes draw with.
pub fn writes(text: &str) -> bool {
    let style = letters::body(1.0);
    let wanted = text.chars().filter(|c| !c.is_whitespace()).count();
    // A page that fills up in the middle gives way to a new one.
    (0..2).any(|_| {
        let mut d = Draw::new([64, 64]);
        text.chars().for_each(|c| {
            d.text(20.0, 40.0, c.encode_utf8(&mut [0; 4]), &style);
        });
        d.prims.len() == wanted
    })
}

/// The scripts of the trainer's languages, by the number it knows them by (its `Script`), each with a few letters only
/// it has. Devanagari is not among them: its letters join and change places, and the scenes set one after another.
pub const SCRIPTS: [(u32, &str); 6] = [(0, "aé"), (1, "Жя"), (2, "载说"), (3, "載說"), (4, "あカ無"), (5, "한글")];

/// The scripts drawn here, a bit each.
pub fn scripts() -> u32 {
    SCRIPTS.iter().filter(|(_, letters)| writes(letters)).map(|(bit, _)| 1 << bit).sum()
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    const SIZES: [([u32; 2], &str); 4] = [([1280, 720], "720"), ([1920, 1080], "1080"), ([3440, 1440], "wide"), ([3840, 2160], "2160")];

    fn row(kind: Kind, label: &str, detail: &str) -> Row {
        Row { kind, label: label.into(), detail: detail.into() }
    }

    fn page(label: &str) -> Row {
        row(Kind::Page, label, "")
    }

    fn view(title: &str, rows: Vec<Row>, at: usize, count: usize, about: &str) -> View {
        View {
            title: title.into(),
            tag: "MOD MENU".into(),
            place: at + 1,
            count,
            rows,
            at: Some(at),
            about: about.into(),
            words: ["Select", "Back", "Search", "Bind key"].map(str::to_owned),
            ..View::default()
        }
    }

    fn main_page() -> View {
        let names = ["Player", "Play as and looks", "Vehicles", "Weapons", "Money and police", "Teleport", "World", "NPCs near you", "Screen and camera", "Skip"];
        let mut rows: Vec<Row> = names.into_iter().map(page).collect();
        rows.push(page("Settings"));
        rows.push(row(Kind::Action, "Reset everything", ""));
        view("Main menu", rows, 3, 14, "Pick a weapon, infinite ammo, explosive, nuke and fun bullets, teleport gun, weapons anywhere, carry every weapon, no spread, weapon care, save and give back your weapons.")
    }

    fn switches() -> View {
        let rows = vec![
            row(Kind::Action, "Heal", "H"),
            row(Kind::Switch(true), "Invincible", "Numpad 1"),
            row(Kind::Page, "Damage proofs", "3 on"),
            row(Kind::Switch(true), "Infinite stamina", ""),
            row(Kind::Switch(false), "Infinite special ability", "Ctrl+Shift+F6"),
            row(Kind::Page, "Fast run", "1.5x"),
            row(Kind::Switch(false), "Super strength", ""),
            row(Kind::Switch(false), "No ragdoll", ""),
            row(Kind::Switch(false), "Noclip", "F3"),
            row(Kind::Switch(false), "Fly", ""),
            row(Kind::Switch(true), "Never tired", ""),
            row(Kind::Action, "Health regeneration", "normal"),
        ];
        View { note: Some("Invincible is on".into()), ..view("Player", rows, 1, 17, "No damage at all, from anything: bullets, falls, fire, water and cars.") }
    }

    fn search() -> View {
        let rows = vec![
            row(Kind::Action, "Dominator GTX", "Vapid"),
            row(Kind::Action, "Dominator ASP", "Vapid"),
            row(Kind::Action, "Dominator (police)", "Vapid"),
            row(Kind::Action, "Dominatrix", "Western"),
            row(Kind::Action, "A very long name of a vehicle that has no end in sight at all", "A long maker's name too"),
        ];
        let v = view("Spawn vehicle", rows, 0, 5, "Spawns it in front of you.");
        View { field: Some(Field { name: "Search".into(), text: "domi".into() }), device: Device::Xbox, ..v }
    }

    fn russian() -> View {
        let names = ["Игрок", "Персонаж и внешность", "Транспорт", "Оружие", "Деньги и полиция", "Телепорт", "Мир", "NPC рядом с вами", "Экран и камера", "Пропустить", "Настройки"];
        let mut rows: Vec<Row> = names.into_iter().map(page).collect();
        rows.insert(3, row(Kind::Switch(true), "Бессмертие (God Mode)", "Num 1"));
        let v = view("Главное меню", rows, 3, 14, "Вы не получаете никакого урона: ни от пуль, ни от падений, ни от огня.");
        View { back: Some("Назад".into()), device: Device::PlayStation, ..v }
    }

    fn japanese() -> View {
        let names = ["プレイヤー", "キャラクターと見た目", "乗り物", "武器", "お金と警察", "テレポート", "ワールド", "近くのNPC", "画面とカメラ", "スキップ", "設定"];
        let mut rows: Vec<Row> = names.into_iter().map(page).collect();
        rows.insert(4, row(Kind::Switch(true), "弾薬無限", "テンキー 2"));
        view("メインメニュー", rows, 4, 14, "弾薬が減らなくなります。リロードも不要です。すべての武器に効きます。")
    }

    fn settings() -> View {
        let rows = vec![
            page("Key bindings"),
            row(Kind::Switch(false), "Game input with the menu open", ""),
            row(Kind::Action, "Menu key", "F4"),
            row(Kind::Switch(true), "Mouse in the menu", ""),
            row(Kind::Action, "Language", "English"),
            row(Kind::Switch(true), "Save my switches", ""),
            row(Kind::Action, "Every value on one page", ""),
            row(Kind::Action, "Unload Z-ROX", ""),
        ];
        let about = "What this does, told at length: ".to_owned() + &"every switch goes off, as when it first loads, and you play your own character again. ".repeat(6);
        View { centred: true, back: Some("Back".into()), ..view("Settings", rows, 7, 8, &about) }
    }

    fn samples() -> [(&'static str, View); 6] {
        [("main", main_page()), ("switches", switches()), ("search", search()), ("russian", russian()), ("japanese", japanese()), ("settings", settings())]
    }

    /// Where the F3 stats would end on it.
    fn left(size: [u32; 2]) -> f32 {
        395.0 * unit(size)
    }

    #[test]
    fn every_page_is_drawn_within_every_picture() {
        for (name, view) in samples() {
            for (size, tag) in SIZES {
                let drawn = crate::soft::whole(|| draw(&view, size, left(size)), |d| d.scene.short());
                let whole = drawn.scene.whole();
                assert!(drawn.scene.prims.len() > 60, "{name} {tag}");
                assert_eq!(drawn.rows.len(), view.rows.len(), "{name} {tag}");
                let p = drawn.panel;
                for r in drawn.rows.iter().chain([&drawn.banner, &drawn.bar, &p]) {
                    assert!(!r.is_empty() && r.cut(p) == *r && r.cut(whole) == *r, "{name} {tag} {r:?}");
                }
                for two in drawn.rows.windows(2) {
                    assert!(two[0].y1 <= two[1].y0 && two[0].y0 >= drawn.bar.y1, "{name} {tag}: {two:?}");
                }
                if view.centred {
                    assert!((p.center()[0] - whole.center()[0]).abs() < 2.0, "{name} {tag} {p:?}");
                } else {
                    assert!((p.x0 - left(size)).abs() <= 1.0, "{name} {tag} {p:?}: right of the stats");
                }
                crate::soft::keep(&format!("mods-{name}-{tag}"), &drawn.scene);
            }
        }
    }

    #[test]
    fn a_small_picture_and_a_full_page_still_fit() {
        let rows = vec![page("Row"); MOST];
        for size in [[640, 360], [800, 600], [1080, 1920], [1920, 1200], [5120, 1440]] {
            let v = view("Page", rows.clone(), 0, 200, "What it does.");
            let d = draw(&v, size, 0.0);
            assert!(d.rows.len() == MOST && d.panel.cut(d.scene.whole()) == d.panel, "{size:?} {:?}", d.panel);
        }
    }

    #[test]
    fn a_tall_picture_shows_more_rows() {
        assert_eq!(rows_for([1920, 1080]), 12);
        assert_eq!(rows_for([3840, 2160]), 12);
        assert_eq!(rows_for([3440, 1440]), 12);
        assert_eq!(rows_for([640, 360]), FEWEST);
        assert!(rows_for([1920, 1200]) > 12 && rows_for([1280, 1024]) > 12);
        assert_eq!(rows_for([1080, 1920]), MOST);
        assert_eq!(rows_for([0, 0]), FEWEST);
    }

    #[test]
    fn the_typed_text_and_the_note_are_shown() {
        let size = [1920, 1080];
        let prims = |v: &View| draw(v, size, 0.0).scene.prims.len();
        let plain = View { field: None, ..search() };
        let typed = |text: &str| View { field: Some(Field { name: "Search".into(), text: text.into() }), ..plain.clone() };
        assert_eq!(prims(&typed("ab")) + 2, prims(&typed("abcd")), "a letter each");
        assert!(prims(&typed(&"w".repeat(300))) < prims(&typed("")) + 40, "the end of a long text only");
        let note = View { note: Some("Saved".into()), ..plain.clone() };
        assert_eq!(prims(&note), prims(&plain) + 2 + 1 + 5, "a box, a sign and five letters");
        let none = View { about: String::new(), ..plain.clone() };
        assert!(prims(&none) < prims(&plain) - 20);
    }

    #[test]
    fn a_switch_moves_and_a_note_row_is_not_picked() {
        let one = |kind| draw(&view("Page", vec![row(kind, "Row", "")], 0, 1, ""), [1920, 1080], 0.0).scene.prims.len();
        assert_eq!(one(Kind::Switch(true)), one(Kind::Switch(false)) + 1, "lit");
        assert_eq!(one(Kind::Page), one(Kind::Action) + 1, "an arrow");
        assert_eq!(one(Kind::Note), one(Kind::Action) - 1, "no rim around it");
    }

    #[test]
    fn the_scripts_drawn_here_have_their_letters() {
        assert_eq!(scripts(), 0b11_1111, "Windows' fonts for every script but Devanagari");
        assert!(writes("Hello, ça va? Đạn vô hạn ığüşöç"));
        assert!(!writes("मुख्य"), "no letters for Hindi: the trainer's movie draws it");
    }
}
