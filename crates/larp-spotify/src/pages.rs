//! The app's pages as pictures: the song, search, the library and the queue over one row of tabs,
//! in the look of Spotify's own app, with letters that can be read on a phone in a hand.
//! `crate::ui` says what is on them. docs/topics/spotify.md "The phone".

use std::sync::Arc;

use crate::cover::{self, Cover};
use crate::input::Device;
use crate::library::{self, Entry, Kind};
use crate::paint::{Align, Canvas, Color, DARK, GREEN, GREY, WHITE};
use crate::player::{Link, Player, Repeat, Track, Trouble};
use crate::web::Web;

/// The phone's glass.
pub const W: usize = 720;
pub const H: usize = 1280;
/// The margin on both sides.
const L: f32 = 36.0;
const R: f32 = W as f32 - L;
const SOFT: Color = [205; 3];
const BLACK: Color = [0; 3];
/// Where the tabs begin, and a row's height.
const TABS: f32 = 1150.0;
const ROW: f32 = 108.0;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Page {
    #[default]
    Song,
    Search,
    Library,
    Queue,
}

impl Page {
    pub const ALL: [Page; 4] = [Page::Song, Page::Search, Page::Library, Page::Queue];

    /// The page `way` tabs on, around the end.
    pub fn next(self, way: usize) -> Page {
        Page::ALL[(self as usize + way) % 4]
    }

    fn name(self) -> &'static str {
        ["Playing", "Search", "Your Library", "Queue"][self as usize]
    }
}

/// The song page's controls.
pub const PLAY: usize = 2;
pub const BUTTONS: usize = 5;

// ---- the keys for a pad

/// The keyboard on the search page: ten columns; the last row ends in a space of two and "delete".
pub const KEYS: [&str; 4] = ["1234567890", "qwertyuiop", "asdfghjkl'", "zxcvbnm  \u{8}"];

/// What stands at a place of [`KEYS`]; `\u{8}` takes a letter back.
pub fn key([row, col]: [usize; 2]) -> char {
    KEYS[row.min(3)].chars().nth(col).unwrap_or(' ')
}

/// The place beside `at`, `way` to the right or left, around the edge.
pub fn beside(at: [usize; 2], right: bool) -> [usize; 2] {
    let mut col = at[1];
    loop {
        col = (col + if right { 1 } else { 9 }) % 10;
        // The two halves of the space are one key.
        if at[0] != 3 || col != 8 {
            return [at[0], col];
        }
    }
}

// ---- parts

fn page() -> Canvas {
    let mut c = Canvas::new(W, H);
    c.gradient(DARK, DARK, 1.0);
    c
}

/// A button's sign: a letter in a ring, or a key.
fn sign(c: &mut Canvas, x: f32, y: f32, device: Device, pad: char, key: &str) {
    match device {
        Device::Keyboard => {
            let w = Canvas::width(key, 19, true).max(16.0) / 2.0 + 9.0;
            c.rounded([x - w, y - 16.0, x + w, y + 16.0], 7.0, [70; 3], 1.0);
            c.text(x - w, y + 7.0, 2.0 * w, key, 19, true, WHITE, Align::Center);
        }
        Device::Xbox => {
            c.circle(x, y, 17.0, [70; 3], 1.0);
            c.text(x - 20.0, y + 8.0, 40.0, &pad.to_string(), 22, true, WHITE, Align::Center);
        }
        Device::PlayStation => {
            c.circle(x, y, 18.0, [70; 3], 1.0);
            if pad == 'Y' {
                c.path(&[[x - 8.5, y + 5.0], [x, y - 9.0], [x + 8.5, y + 5.0], [x - 8.5, y + 5.0]], 2.6, WHITE);
            } else {
                c.path(&[[x - 7.0, y - 7.0], [x + 7.0, y - 7.0], [x + 7.0, y + 7.0], [x - 7.0, y + 7.0], [x - 7.0, y - 7.0]], 2.6, WHITE);
            }
        }
    }
}

fn magnifier(c: &mut Canvas, x: f32, y: f32, color: Color) {
    c.ring(x - 3.0, y - 3.0, 12.0, 4.0, color);
    c.path(&[[x + 6.5, y + 6.5], [x + 15.0, y + 15.0]], 4.4, color);
}

/// The row at the foot of every page; the next tab has the sign of the button that goes there.
fn tabs(c: &mut Canvas, now: Page, device: Device) {
    c.rounded([-20.0, TABS, W as f32 + 20.0, H as f32 + 20.0], 0.0, [12; 3], 0.72);
    for (i, p) in Page::ALL.into_iter().enumerate() {
        let (x, y) = (90.0 + 180.0 * i as f32, TABS + 46.0);
        let color = if p == now { WHITE } else { [165; 3] };
        match p {
            Page::Song => {
                c.ring(x, y, 17.0, 3.8, color);
                c.arrow(x + 2.0, y, 13.0, 15.0, 1.0, color);
            }
            Page::Search => magnifier(c, x, y, color),
            Page::Library => {
                c.path(&[[x - 16.0, y - 16.0], [x - 16.0, y + 16.0]], 4.2, color);
                c.path(&[[x - 5.0, y - 16.0], [x - 5.0, y + 16.0]], 4.2, color);
                c.path(&[[x + 6.0, y - 14.0], [x + 6.0, y + 16.0], [x + 18.0, y + 16.0], [x + 18.0, y - 7.0], [x + 6.0, y - 14.0]], 4.0, color);
            }
            Page::Queue => {
                c.path(&[[x - 17.0, y - 14.0], [x + 17.0, y - 14.0]], 4.2, color);
                c.path(&[[x - 17.0, y + 1.0], [x + 17.0, y + 1.0]], 4.2, color);
                c.path(&[[x - 17.0, y + 16.0], [x + 17.0, y + 16.0]], 4.2, color);
            }
        }
        c.text(x - 88.0, TABS + 102.0, 176.0, p.name(), 24, p == now, color, Align::Center);
        if p == now.next(1) {
            let (dx, dy) = if device == Device::Keyboard { (54.0, -20.0) } else { (46.0, -14.0) };
            sign(c, x + dx, y + dy, device, 'Y', "Tab");
        }
    }
}

/// A note, or a head for an artist, where there is no picture.
fn stand_in(c: &mut Canvas, x: f32, y: f32, size: f32, kind: Kind) {
    let g = [125; 3];
    let k = size / 100.0;
    let at = |dx: f32, dy: f32| [x + dx * k, y + dy * k];
    if kind == Kind::Artist {
        c.circle(x + size / 2.0, y + size / 2.0, size / 2.0, [40; 3], 1.0);
        c.circle(at(50.0, 0.0)[0], at(0.0, 40.0)[1], 15.0 * k, g, 1.0);
        c.rounded([at(26.0, 0.0)[0], at(0.0, 61.0)[1], at(74.0, 0.0)[0], at(0.0, 82.0)[1]], 11.0 * k, g, 1.0);
    } else {
        c.rounded([x, y, x + size, y + size], (6.0 * k).max(6.0), [40; 3], 1.0);
        c.circle(at(41.0, 0.0)[0], at(0.0, 67.0)[1], 10.0 * k, g, 1.0);
        c.path(&[at(48.6, 67.0), at(48.6, 30.0), at(66.0, 38.0)], 5.0 * k, g);
    }
}

fn picture_of(c: &mut Canvas, cover: Option<&str>, kind: Kind, x: f32, y: f32, size: f32) {
    let px = cover.filter(|_| kind != Kind::Liked).and_then(cover::small);
    if kind == Kind::Liked {
        c.slanted([x, y], size, 6.0, [69, 10, 245], [164, 190, 226]);
        c.heart(x + size / 2.0, y + size / 2.0, size * 0.42, WHITE);
    } else if let Some(px) = px {
        let r = if kind == Kind::Artist { size / 2.0 } else { 6.0 };
        c.picture(&px, cover::SMALL, [x as usize, y as usize], size as usize, r);
    } else {
        stand_in(c, x, y, size, kind);
    }
}

pub struct Row<'a> {
    cover: Option<&'a str>,
    kind: Kind,
    title: &'a str,
    about: String,
    /// It is what plays.
    on: bool,
}

impl<'a> Row<'a> {
    pub fn entry(e: &'a Entry, p: &Player) -> Row<'a> {
        let liked = e.kind() == Kind::Liked && p.context == library::LIKED;
        let on = liked || e.uri == p.context_uri || p.track.as_ref().is_some_and(|t| t.uri == e.uri);
        Row { cover: e.cover.as_deref(), kind: e.kind(), title: e.title(), about: e.about(), on }
    }

    pub fn track(t: &'a Track) -> Row<'a> {
        Row { cover: t.small.as_deref(), kind: Kind::Song, title: &t.title, about: t.artist.clone(), on: false }
    }
}

fn row(c: &mut Canvas, y: f32, r: &Row, picked: bool) {
    if picked {
        c.rounded([12.0, y + 2.0, 700.0, y + ROW - 2.0], 12.0, WHITE, 0.25);
    }
    picture_of(c, r.cover, r.kind, 26.0, y + 10.0, 88.0);
    c.text(134.0, y + 49.0, 548.0, r.title, 35, false, if r.on { GREEN } else { WHITE }, Align::Left);
    c.text(134.0, y + 87.0, 548.0, &r.about, 28, false, GREY, Align::Left);
}

/// `most` rows of a list from `y` down, from the `top` one on; `picked` is lit.
fn rows(c: &mut Canvas, y: f32, most: usize, all: &[Row], picked: Option<usize>, top: usize) {
    for (i, r) in all.iter().enumerate().skip(top).take(most) {
        row(c, y + ROW * (i - top) as f32, r, picked == Some(i));
    }
    if all.len() > most {
        // Where in the list these are.
        let (whole, n) = (ROW * most as f32 - 12.0, all.len() as f32);
        let long = (whole * most as f32 / n).max(40.0);
        let at = y + 6.0 + (whole - long) * top as f32 / (n - most as f32);
        c.rounded([707.0, at, 712.0, at + long], 2.5, WHITE, 0.45);
    }
}

/// Lines in the middle of an empty page, the first one large.
fn words(c: &mut Canvas, y: f32, head: &str, lines: &[&str]) {
    c.text(30.0, y, 660.0, head, 38, true, WHITE, Align::Center);
    for (i, l) in lines.iter().enumerate() {
        c.text(30.0, y + 58.0 + 42.0 * i as f32, 660.0, l, 30, false, SOFT, Align::Center);
    }
}

fn time(ms: i64) -> String {
    format!("{}:{:02}", ms / 60_000, ms / 1000 % 60)
}

/// A loudspeaker: the device that plays.
fn speaker(c: &mut Canvas, x: f32, y: f32, color: Color) {
    c.rounded([x - 12.0, y - 18.0, x + 12.0, y + 18.0], 5.0, color, 1.0);
    c.rounded([x - 8.5, y - 14.5, x + 8.5, y + 14.5], 2.5, [24; 3], 1.0);
    c.circle(x, y + 5.0, 6.0, color, 1.0);
    c.circle(x, y - 8.0, 2.6, color, 1.0);
}

// ---- the song

/// What the song page's background shows: painted again only when this changes.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Still {
    title: String,
    artist: String,
    from: [String; 2],
    cover: Option<String>,
}

impl Still {
    /// `starting`: what was just chosen and does not play yet.
    pub fn of(p: &Player, cover: Option<&Arc<Cover>>, starting: Option<&str>) -> Still {
        let (title, artist) = match &p.track {
            Some(t) if !t.title.is_empty() => (t.title.as_str(), t.artist.as_str()),
            _ => ("Nothing is playing", "Choose from Search or Your Library"),
        };
        let from = match starting {
            Some(name) => ["STARTING", name],
            None if p.context.is_empty() => ["NOW PLAYING", "Spotify"],
            None => ["PLAYING FROM", &p.context],
        };
        Still { title: title.into(), artist: artist.into(), from: from.map(str::to_owned), cover: cover.map(|c| c.url.clone()) }
    }

    pub fn paint(&self, cover: Option<&Arc<Cover>>) -> Canvas {
        let mut s = Canvas::new(W, H);
        let tint = cover.map_or(cover::PLAIN, |c| c.tint);
        s.gradient(tint, tint.map(|v| 14 + v / 9), 1120.0);
        s.text(L, 58.0, R - L, &self.from[0], 21, false, SOFT, Align::Center);
        s.text(L, 94.0, R - L, &self.from[1], 29, true, WHITE, Align::Center);
        let (x, y, size) = (80.0, 126.0, cover::SIDE as f32);
        s.shadow([x, y + 14.0, x + size, y + size + 14.0], 12.0, 24.0, 0.3, [x + 12.0, y + 12.0, x + size - 12.0, y + size - 12.0]);
        match cover {
            Some(c) => s.picture(&c.px, cover::SIDE, [x as usize, y as usize], cover::SIDE, 12.0),
            None => stand_in(&mut s, x, y, size, Kind::Song),
        }
        // A long title in smaller letters before it ends in dots.
        let size = [48, 43, 38].into_iter().find(|&size| Canvas::width(&self.title, size, true) <= R - L).unwrap_or(38);
        s.text(L, 764.0, R - L, &self.title, size, true, WHITE, Align::Left);
        s.text(L, 814.0, R - L, &self.artist, 34, false, SOFT, Align::Left);
        s
    }
}

/// The song page on its background: where the song is, the controls and which is picked.
pub fn song(c: &mut Canvas, p: &Player, at: i64, selected: usize, device: Device) {
    let long = p.track.as_ref().map_or(0, |t| t.duration_ms);
    let x = L + (R - L) * if long > 0 { (at as f32 / long as f32).clamp(0.0, 1.0) } else { 0.0 };
    c.rounded([L, 852.0, R, 860.0], 4.0, WHITE, 0.28);
    c.rounded([L, 852.0, x.max(L + 8.0), 860.0], 4.0, WHITE, 1.0);
    c.circle(x, 856.0, 11.5, WHITE, 1.0);
    c.text(L, 898.0, 200.0, &time(at), 25, false, SOFT, Align::Left);
    c.text(R - 200.0, 898.0, 200.0, &time(long), 25, false, SOFT, Align::Right);
    for (i, x) in [74.0, 211.0, 360.0, 509.0, 646.0].into_iter().enumerate() {
        button(c, i, x, 986.0, p, selected == i);
    }
    let (color, place) = if p.active { (GREEN, p.device.as_str()) } else { (WHITE, "Press play to hear it here") };
    speaker(c, L + 14.0, 1104.0, color);
    c.text(L + 42.0, 1113.0, 420.0, place, 28, true, color, Align::Left);
    c.text(R - 220.0, 1113.0, 220.0, &format!("Volume {}%", p.volume), 26, false, SOFT, Align::Right);
    tabs(c, Page::Song, device);
}

/// What Spotify did not do, over the page for a moment.
pub fn trouble(c: &mut Canvas, t: &Trouble) {
    let lines = broken(&t.what, 2);
    c.rounded([24.0, 24.0, 696.0, 104.0 + 38.0 * lines.len() as f32], 18.0, [40; 3], 1.0);
    c.text(52.0, 74.0, 616.0, t.head, 31, true, WHITE, Align::Left);
    for (i, l) in lines.iter().enumerate() {
        c.text(52.0, 116.0 + 38.0 * i as f32, 616.0, l, 28, false, SOFT, Align::Left);
    }
}

/// The volume over the page while it changes.
pub fn volume(c: &mut Canvas, p: &Player) {
    c.rounded([24.0, 24.0, 696.0, 136.0], 18.0, [40; 3], 1.0);
    c.text(52.0, 76.0, 420.0, "Volume", 31, true, WHITE, Align::Left);
    c.text(548.0, 76.0, 120.0, &format!("{}%", p.volume), 31, false, SOFT, Align::Right);
    c.rounded([52.0, 98.0, 668.0, 108.0], 5.0, WHITE, 0.28);
    c.rounded([52.0, 98.0, 52.0 + (616.0 * p.volume.clamp(0, 100) as f32 / 100.0).max(10.0), 108.0], 5.0, GREEN, 1.0);
}

fn button(c: &mut Canvas, which: usize, x: f32, y: f32, p: &Player, selected: bool) {
    if which == PLAY {
        if selected {
            c.ring(x, y, 74.0, 5.5, WHITE);
        }
        c.circle(x, y, 62.0, WHITE, 1.0);
        if p.playing() {
            for d in [-13.5, 13.5] {
                c.rounded([x + d - 7.5, y - 25.0, x + d + 7.5, y + 25.0], 2.5, BLACK, 1.0);
            }
        } else {
            c.arrow(x + 5.0, y, 46.0, 56.0, 1.0, BLACK);
        }
        return;
    }
    if selected {
        c.circle(x, y, 54.0, WHITE, 0.14);
        c.ring(x, y, 54.0, 4.5, WHITE);
    }
    let on = match which {
        0 => p.shuffle,
        4 => p.repeat != Repeat::Off,
        _ => false,
    };
    let color = if on { GREEN } else { WHITE };
    let mut path = |points: &[[f32; 2]]| {
        let points: Vec<[f32; 2]> = points.iter().map(|q| [x + q[0] * 1.12, y + q[1] * 1.12]).collect();
        c.path(&points, 4.8, color);
    };
    match which {
        0 => {
            path(&[[-21.0, 12.0], [-12.0, 12.0], [7.0, -12.0], [20.0, -12.0]]);
            path(&[[13.0, -19.0], [20.0, -12.0], [13.0, -5.0]]);
            path(&[[-21.0, -12.0], [-12.0, -12.0], [-7.0, -6.0]]);
            path(&[[2.0, 6.0], [7.0, 12.0], [20.0, 12.0]]);
            path(&[[13.0, 5.0], [20.0, 12.0], [13.0, 19.0]]);
        }
        4 => {
            path(&[[-21.0, 7.0], [-21.0, -5.0], [-15.0, -11.0], [15.0, -11.0], [21.0, -5.0], [21.0, 5.0], [15.0, 11.0], [-3.0, 11.0]]);
            path(&[[4.0, 4.0], [-3.0, 11.0], [4.0, 18.0]]);
            if p.repeat == Repeat::Track {
                c.circle(x + 21.0, y - 17.0, 14.0, GREEN, 1.0);
                c.text(x + 7.0, y - 10.0, 28.0, "1", 21, true, BLACK, Align::Center);
            }
        }
        _ => {
            let d = if which == 3 { 1.0 } else { -1.0 };
            c.arrow(x - d * 3.0, y, 40.0, 51.0, d, WHITE);
            c.rounded([x + d * 20.0 - 4.0, y - 25.5, x + d * 20.0 + 4.0, y + 25.5], 2.0, WHITE, 1.0);
        }
    }
    if on {
        c.circle(x, y + 36.0, 4.0, GREEN, 1.0);
    }
}

// ---- search

/// What the search page shows.
pub struct Search<'a> {
    pub text: &'a str,
    pub web: &'a Web,
    pub busy: bool,
    /// The best result was picked and is not there yet.
    pub waiting: bool,
    pub found: &'a [Entry],
    /// The picked row and the first one shown; the keys have the pad while it is on them.
    pub row: usize,
    pub top: usize,
    pub key: Option<[usize; 2]>,
}

/// Rows of the search page: fewer above the keys.
pub fn search_rows(keys: bool) -> usize {
    if keys { 5 } else { 8 }
}

pub fn search(p: &Player, s: &Search, device: Device) -> Canvas {
    let mut c = page();
    c.text(L, 84.0, 500.0, "Search", 46, true, WHITE, Align::Left);
    c.rounded([24.0, 108.0, 696.0, 190.0], 10.0, WHITE, 1.0);
    magnifier(&mut c, 64.0, 149.0, DARK);
    let (from, room, size) = (98.0, 560.0, 34);
    if s.text.is_empty() {
        c.rounded([from, 128.0, from + 3.0, 170.0], 1.0, GREEN, 1.0);
        c.text(from + 10.0, 161.0, room, "What do you want to play?", size, false, [95; 3], Align::Left);
    } else {
        // The end of a long text is what is being typed.
        let mut shown = s.text;
        while Canvas::width(shown, size, false) > room {
            shown = &shown[shown.chars().next().map_or(0, char::len_utf8)..];
        }
        c.text(from, 161.0, room + 20.0, shown, size, false, DARK, Align::Left);
        let end = from + Canvas::width(shown, size, false);
        c.rounded([end + 3.0, 128.0, end + 6.0, 170.0], 1.0, GREEN, 1.0);
    }
    let head = match (s.found.is_empty(), s.text.trim().is_empty(), s.web) {
        (true, ..) => "",
        _ if s.waiting => "Searching...",
        (_, true, _) => "Recent searches",
        (.., Web::Ready) => "Top results",
        _ => "In your library",
    };
    c.text(L, 236.0, 440.0, head, 30, true, WHITE, Align::Left);
    if s.key.is_some() && !s.found.is_empty() {
        c.path(&[[558.0, 230.0], [567.0, 221.0], [576.0, 230.0]], 4.0, SOFT);
        c.text(586.0, 236.0, 98.0, "Choose", 26, false, SOFT, Align::Right);
    }
    let all: Vec<Row> = s.found.iter().map(|e| Row::entry(e, p)).collect();
    rows(&mut c, 252.0, search_rows(s.key.is_some()), &all, s.key.is_none().then_some(s.row), s.top);
    if all.is_empty() {
        let y = if s.key.is_some() { 420.0 } else { 560.0 };
        let quoted = format!("No results for \"{}\"", s.text.trim());
        match (s.text.trim().is_empty(), s.web) {
            (true, Web::Ready) => words(&mut c, y, "Play what you love", &["Search for songs, artists,", "albums and playlists."]),
            (true, Web::Out) => words(&mut c, y, "Search your library", &["To search all of Spotify, close the game", "and run once:  larp.exe spotify --search"]),
            (false, Web::Out) => words(&mut c, y, "Not in your library", &["To search all of Spotify, close the game", "and run once:  larp.exe spotify --search"]),
            (_, Web::Failed(why)) if !s.busy => {
                let lines = broken(why, 3);
                words(&mut c, y, "Search does not work now", &lines.iter().map(String::as_str).collect::<Vec<_>>());
            }
            _ if s.busy => words(&mut c, y, "Searching...", &[]),
            _ => words(&mut c, y, &quoted, &["Check the spelling, or use fewer words."]),
        }
    }
    if let Some(at) = s.key {
        keys(&mut c, at, device);
    }
    tabs(&mut c, Page::Search, device);
    c
}

fn keys(c: &mut Canvas, at: [usize; 2], device: Device) {
    const TOP: f32 = 814.0;
    c.rounded([0.0, TOP - 14.0, W as f32, TABS], 0.0, [28; 3], 1.0);
    for (r, line) in KEYS.iter().enumerate() {
        for (i, k) in line.chars().enumerate().filter(|k| *k != (8, ' ')) {
            let here = at[0] == r && key(at) == k && (k != ' ' || at[1] >= 7);
            let wide = if k == ' ' { 2.0 } else { 1.0 };
            let (x, y) = (12.0 + 69.6 * i as f32, TOP + 81.0 * r as f32);
            let (x1, y1) = (x + 69.6 * wide, y + 81.0);
            let (back, front) = if here { (WHITE, BLACK) } else { ([66; 3], WHITE) };
            c.rounded([x + 4.0, y + 4.0, x1 - 4.0, y1 - 4.0], 9.0, back, 1.0);
            let (mx, my) = ((x + x1) / 2.0, (y + y1) / 2.0);
            match k {
                ' ' => c.path(&[[mx - 26.0, my + 2.0], [mx - 26.0, my + 11.0], [mx + 26.0, my + 11.0], [mx + 26.0, my + 2.0]], 4.0, front),
                '\u{8}' => {
                    c.path(&[[mx - 20.0, my], [mx - 8.0, my - 13.0], [mx + 20.0, my - 13.0], [mx + 20.0, my + 13.0], [mx - 8.0, my + 13.0], [mx - 20.0, my]], 3.4, front);
                    c.path(&[[mx - 1.0, my - 5.5], [mx + 10.0, my + 5.5]], 3.4, front);
                    c.path(&[[mx + 10.0, my - 5.5], [mx - 1.0, my + 5.5]], 3.4, front);
                    if device != Device::Keyboard {
                        sign(c, x1 - 8.0, y + 10.0, device, 'X', "");
                    }
                }
                k => c.text(x, my + 13.0, x1 - x, &k.to_string(), 37, false, front, Align::Center),
            }
        }
    }
}

// ---- the lists

pub const LIBRARY_ROWS: usize = 8;
pub const QUEUE_ROWS: usize = 7;

/// The library, over the song that plays.
pub fn library(p: &Player, list: &[Entry], row: usize, top: usize, cover: Option<&Arc<Cover>>, at: i64, device: Device) -> Canvas {
    let mut c = page();
    c.text(L, 84.0, 640.0, "Your Library", 46, true, WHITE, Align::Left);
    if list.len() <= 2 {
        words(&mut c, 560.0, "Your playlists come here", &["Play one from your Spotify app on this", "device, and it stays here to choose."]);
    }
    let all: Vec<Row> = list.iter().map(|e| Row::entry(e, p)).collect();
    rows(&mut c, 112.0, LIBRARY_ROWS, &all, Some(row), top);
    if let Some(t) = &p.track {
        let tint = cover.map_or([60; 3], |c| c.tint.map(|v| 22 + v / 3));
        c.rounded([12.0, 1010.0, 708.0, 1134.0], 14.0, tint, 1.0);
        if let Some(cover) = cover {
            c.picture(&cover.px, cover::SIDE, [28, 1026], 86, 6.0);
        } else {
            stand_in(&mut c, 28.0, 1026.0, 86.0, Kind::Song);
        }
        c.text(134.0, 1063.0, 550.0, &t.title, 31, true, WHITE, Align::Left);
        c.text(134.0, 1100.0, 550.0, &t.artist, 27, false, SOFT, Align::Left);
        let k = if t.duration_ms > 0 { (at as f32 / t.duration_ms as f32).clamp(0.0, 1.0) } else { 0.0 };
        c.rounded([28.0, 1124.0, 692.0, 1128.0], 2.0, WHITE, 0.25);
        c.rounded([28.0, 1124.0, 28.0 + (664.0 * k).max(4.0), 1128.0], 2.0, WHITE, 1.0);
    }
    tabs(&mut c, Page::Library, device);
    c
}

pub fn queue(p: &Player, row_at: usize, top: usize, device: Device) -> Canvas {
    let mut c = page();
    c.text(L, 84.0, 640.0, "Queue", 46, true, WHITE, Align::Left);
    c.text(L, 152.0, 640.0, "Now playing", 30, true, SOFT, Align::Left);
    let track = p.track.clone().unwrap_or_default();
    let now = Row { on: true, title: if track.title.is_empty() { "Nothing is playing" } else { &track.title }, ..Row::track(&track) };
    row(&mut c, 166.0, &now, false);
    let head = match (p.next.is_empty(), p.context.as_str()) {
        (true, _) => "Nothing comes next".to_owned(),
        (_, "") => "Next".to_owned(),
        (_, from) => format!("Next from: {from}"),
    };
    c.text(L, 330.0, R - L, &head, 30, true, SOFT, Align::Left);
    let all: Vec<Row> = p.next.iter().map(Row::track).collect();
    rows(&mut c, 346.0, QUEUE_ROWS, &all, Some(row_at), top);
    tabs(&mut c, Page::Queue, device);
    c
}

// ---- without music

/// `text` in at most `most` lines, broken at spaces.
fn broken(text: &str, most: usize) -> Vec<String> {
    let mut lines = vec![String::new()];
    for w in text.split(' ') {
        if let Some(l) = lines.last_mut().filter(|l| l.chars().count() + w.chars().count() < 40) {
            l.push_str(w);
            l.push(' ');
        } else {
            lines.push(format!("{w} "));
        }
    }
    lines.truncate(most);
    lines
}

/// What stands between the user and the music, and what to do about it.
pub fn message(p: &Player) -> Canvas {
    let device = if p.device.is_empty() { "GTA VI" } else { &p.device };
    let (head, lines): (&str, Vec<String>) = match &p.link {
        Link::NoKey => (
            "Spotify is not set up",
            vec![
                "Close the game and start its launcher,".into(),
                "or run \"larp.exe spotify\".".into(),
                String::new(),
                "It asks for your Spotify Soloist API key".into(),
                "and opens the page where you make one.".into(),
            ],
        ),
        Link::Unpaired => (
            "Connect your Spotify",
            vec![
                "Open Spotify on your phone or PC, on the".into(),
                "same network as this game.".into(),
                String::new(),
                format!("Tap the devices button and pick \"{device}\"."),
                "You do this once.".into(),
            ],
        ),
        Link::Fetching(n) => ("Getting Spotify", vec![format!("Downloading Soloist from Spotify: {n}%")]),
        Link::Failed(why) => ("Spotify does not work now", broken(why, 7)),
        _ => ("Starting Spotify", vec!["One moment.".into()]),
    };
    let mut c = Canvas::new(W, H);
    c.gradient([24, 60, 38], DARK, 700.0);
    c.logo(270.0, 280.0, 180.0);
    c.text(24.0, 580.0, 672.0, head, 46, true, WHITE, Align::Center);
    for (i, l) in lines.iter().enumerate() {
        c.text(20.0, 660.0 + 46.0 * i as f32, 680.0, l, 32, false, SOFT, Align::Center);
    }
    c
}

pub fn splash() -> Canvas {
    let mut c = page();
    c.logo(256.0, 536.0, 208.0);
    c
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_key_is_reached_and_the_space_is_one() {
        assert!(KEYS.iter().all(|k| k.chars().count() == 10));
        assert_eq!((key([1, 0]), key([3, 7]), key([3, 8]), key([3, 9])), ('q', ' ', ' ', '\u{8}'));
        assert_eq!((beside([3, 7], true), beside([3, 9], false), beside([0, 9], true), beside([2, 0], false)), ([3, 9], [3, 7], [0, 0], [2, 9]));
        assert_eq!(beside([3, 8], true), [3, 9], "from the space's other half");
    }

    #[test]
    fn long_reasons_are_broken_into_lines() {
        let lines = broken(&"word ".repeat(40), 3);
        assert!(lines.len() == 3 && lines.iter().all(|l| l.len() <= 41), "{lines:?}");
        assert_eq!(Page::Queue.next(1), Page::Song);
        assert_eq!(Page::Song.next(3), Page::Queue);
    }
}
