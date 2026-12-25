//! What the phone app does with the buttons, and the thread that paints it, the station's picture
//! and the icon. How the pages look is `crate::pages`; the game's side (its screen, its textures)
//! is `crate::phone`.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use crate::cover::{self, Cover};
use crate::input::{self, Device};
use crate::library::{self, Entry};
pub use crate::pages::{H, W};
use crate::pages::{self, BUTTONS, PLAY, Page, Still, search_rows};
use crate::paint::{Canvas, mark};
use crate::player::{self, Link, Player, Repeat, Status, unix_ms};
use crate::soloist::{Ask, ask};
use crate::tex::{dds, dds_linear};
use crate::web::{self, Web};
use crate::{phone, title};

/// The mark alone, before the app: as the game's own apps begin.
const SPLASH_MS: u64 = 900;
/// Pressed this long, previous and next move through the song.
const HOLD_MS: f64 = 400.0;
/// What Spotify could not do is shown for so long.
const TROUBLE_MS: f64 = 5000.0;
/// What was chosen is named as starting for so long at most.
const STARTING_MS: f64 = 8000.0;
/// A pick waits so long for the search it was made for.
const WAITING_MS: f64 = 8000.0;
/// Letters of a search.
const LONGEST: usize = 60;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Press {
    Left,
    Right,
    Up,
    Down,
    /// The button that picks, down and up again.
    Pick,
    Release,
    /// The next tab.
    Page,
    /// To the search page; there it takes a letter back.
    Search,
    Back,
    /// Typed on a keyboard.
    Letter(char),
}

/// What a press makes the app do.
#[derive(Clone, Debug, PartialEq)]
enum Act {
    Ask(Ask),
    /// Plays it: chosen from the library, or from a search.
    Start(Entry, bool),
    Close,
}

/// The pictures the painter has ready for the game, as image files.
#[derive(Clone, Copy)]
pub enum Out {
    Screen,
    Station,
    Logo,
}

static OUT: [Mutex<Option<Vec<u8>>>; 3] = [const { Mutex::new(None) }; 3];
static PRESSES: Mutex<Vec<(Press, f64)>> = Mutex::new(Vec::new());
static WAKE: Condvar = Condvar::new();
static OPEN: AtomicBool = AtomicBool::new(false);
static SEARCHING: AtomicBool = AtomicBool::new(false);
/// When the player began to see the app (`radio::clock`); 0: not yet.
static SEEN: AtomicU64 = AtomicU64::new(0);
/// The first press the waiting picture of the screen answers (`unix_ms`); 0: none.
static ANSWERS: AtomicU64 = AtomicU64::new(0);

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Takes a picture the game has not had yet.
pub fn take(which: Out) -> Option<Vec<u8>> {
    lock(&OUT[which as usize]).take()
}

/// When the press was made that the picture just taken answers; 0: none.
pub fn answers() -> u64 {
    ANSWERS.swap(0, Ordering::Relaxed)
}

fn give(which: Out, c: &Canvas) {
    let file = if matches!(which, Out::Screen) { dds_linear } else { dds };
    *lock(&OUT[which as usize]) = Some(file(c.w as u32, c.h as u32, &c.px));
}

pub fn press(p: Press) {
    let mut list = lock(&PRESSES);
    if list.len() < 64 {
        list.push((p, unix_ms()));
    }
    WAKE.notify_one();
}

/// Whether the search page is shown: a keyboard's letters are the app's then.
pub fn searching() -> bool {
    SEARCHING.load(Ordering::Acquire)
}

/// The app opens (its first picture is painted) or closes.
pub fn set_open(on: bool) {
    let mut list = lock(&PRESSES);
    list.clear();
    SEARCHING.store(false, Ordering::Release);
    if on {
        *lock(&OUT[Out::Screen as usize]) = None;
        SEEN.store(0, Ordering::Relaxed);
    }
    OPEN.store(on, Ordering::Release);
    WAKE.notify_one();
}

/// The phone shows the app from now on.
pub fn seen() {
    SEEN.store(crate::radio::clock(), Ordering::Relaxed);
}

/// What the lists hold when a press comes.
struct Lists<'a> {
    library: &'a [Entry],
    found: &'a [Entry],
    /// `found` is still an older text's: the search for the one typed has not answered.
    stale: bool,
    device: Device,
}

#[derive(Default)]
struct Ui {
    selected: usize,
    page: Page,
    /// Of each page's list: the picked row, and the first one shown.
    rows: [[usize; 2]; 4],
    text: String,
    /// The pad's place on the search page's keys, and whether it is in the results instead.
    key: [usize; 2],
    results: bool,
    volume_until: f64,
    /// Previous or next held down: which way, since when, and from where in the song.
    held: Option<(f64, f64, i64)>,
    /// The place asked for, shown until Soloist tells it.
    moved: Option<(i64, f64)>,
    /// What was chosen and does not play yet: its name, and when.
    starting: Option<(String, f64)>,
    /// The best result was picked before it was there: when.
    waiting: Option<f64>,
    song: u32,
    /// The song page's background: it changes only with the song.
    still: Option<(Still, Canvas)>,
}

impl Ui {
    fn new() -> Ui {
        Ui { selected: PLAY, key: [1, 0], ..Ui::default() }
    }

    /// The app was closed: the next time it begins at the song, with the last search still there.
    fn rest(&mut self) {
        let still = self.still.take();
        *self = Ui { text: std::mem::take(&mut self.text), song: self.song, still, ..Ui::new() };
    }

    /// Where the song is held to, 15 times as fast as it plays, 30 times after two seconds.
    fn held_place(&self, p: &Player, now: f64) -> Option<i64> {
        let (way, since, from) = self.held?;
        let t = now - since - HOLD_MS;
        let most = p.track.as_ref().map_or(0, |t| t.duration_ms) - 1500;
        (t >= 0.0 && most > 0).then(|| (from + (way * (t * 15.0 + (t - 2000.0).max(0.0) * 15.0)) as i64).clamp(0, most))
    }

    fn place(&self, p: &Player, now: f64) -> i64 {
        match (self.held_place(p, now), self.moved) {
            (Some(at), _) => at,
            (None, Some((at, when))) if now - when < 1500.0 => at,
            _ => p.place(now),
        }
    }

    /// Whether the search page's keys are shown: a pad types with them.
    fn keys(&self, device: Device) -> bool {
        device != Device::Keyboard && !self.results
    }

    /// The rows the page's list has, and how many it shows.
    fn list(&self, p: &Player, l: &Lists) -> (usize, usize) {
        match self.page {
            Page::Song => (0, 1),
            Page::Search => (l.found.len(), search_rows(self.keys(l.device))),
            Page::Library => (l.library.len(), pages::LIBRARY_ROWS),
            Page::Queue => (p.next.len(), pages::QUEUE_ROWS),
        }
    }

    /// Keeps the picked row among the shown ones; it.
    fn show_row(&mut self, p: &Player, l: &Lists) -> [usize; 2] {
        let (n, shown) = self.list(p, l);
        let [row, top] = &mut self.rows[self.page as usize];
        *row = (*row).min(n.saturating_sub(1));
        *top = (*top).clamp((*row + 1).saturating_sub(shown), *row).min(n.saturating_sub(shown));
        [*row, *top]
    }

    fn turn_to(&mut self, page: Page) -> Option<Act> {
        self.page = page;
        self.results = false;
        if page != Page::Library {
            self.rows[page as usize] = [0; 2];
        }
        (page == Page::Queue).then_some(Act::Ask(Ask::Queue))
    }

    fn erase(&mut self) {
        self.text.pop();
        self.rows[Page::Search as usize] = [0; 2];
    }

    fn letter(&mut self, c: char) {
        // No space before the first letter, and no two.
        if self.text.chars().count() < LONGEST && !(c == ' ' && (self.text.is_empty() || self.text.ends_with(' '))) {
            self.text.push(c);
            self.rows[Page::Search as usize] = [0; 2];
        }
    }

    /// Does what a press asks for; what is left to do outside.
    fn press(&mut self, what: Press, at: f64, p: &Player, l: &Lists) -> Option<Act> {
        if p.link != Link::Ready {
            (self.held, self.waiting) = (None, None);
            return (what == Press::Back).then_some(Act::Close);
        }
        if what == Press::Release {
            let (way, since, _) = self.held?;
            let place = self.held_place(p, at);
            self.held = None;
            return Some(Act::Ask(match place {
                Some(place) if at - since >= HOLD_MS => {
                    self.moved = Some((place, at));
                    Ask::Seek(place)
                }
                _ if way > 0.0 => Ask::Next,
                _ => {
                    self.moved = None;
                    Ask::Previous
                }
            }));
        }
        if self.held.is_some() && what != Press::Back {
            return None;
        }
        (self.held, self.waiting) = (None, None);
        match (what, self.page) {
            (Press::Page, page) => self.turn_to(page.next(1)),
            (Press::Back, Page::Song) => Some(Act::Close),
            // From the results back to the keys, then to the song.
            (Press::Back, Page::Search) if self.results && l.device != Device::Keyboard => {
                self.results = false;
                None
            }
            (Press::Back, _) => self.turn_to(Page::Song),
            (Press::Search, Page::Search) => {
                if self.keys(l.device) || l.device == Device::Keyboard {
                    self.erase();
                } else {
                    self.results = false;
                }
                None
            }
            (Press::Search, _) => self.turn_to(Page::Search),
            (_, Page::Song) => self.press_song(what, at, p).map(Act::Ask),
            (Press::Letter(c), Page::Search) => {
                self.letter(c);
                None
            }
            (_, Page::Search) if self.keys(l.device) => {
                self.press_key(what, l);
                None
            }
            (Press::Left, page) if page != Page::Search => self.turn_to(page.next(3)),
            (Press::Right, page) if page != Page::Search => self.turn_to(page.next(1)),
            (Press::Up | Press::Down, _) => {
                let rows = self.list(p, l).0;
                let row = &mut self.rows[self.page as usize][0];
                *row = if what == Press::Up { row.saturating_sub(1) } else { (*row + 1).min(rows.saturating_sub(1)) };
                self.show_row(p, l);
                None
            }
            // Typed and picked at once: the best result of this text, not of the one before.
            (Press::Pick, Page::Search) if l.stale && self.rows[Page::Search as usize][0] == 0 => {
                self.waiting = Some(at);
                None
            }
            (Press::Pick, page) => {
                let [row, _] = self.show_row(p, l);
                let act = match page {
                    Page::Queue => (row < p.next.len()).then(|| (Act::Ask(Ask::Skip(row + 1)), p.next[row].title.clone())),
                    Page::Search => l.found.get(row).map(|e| (Act::Start(e.clone(), true), e.title().to_owned())),
                    _ => l.library.get(row).map(|e| (Act::Start(e.clone(), false), e.title().to_owned())),
                };
                let (act, name) = act?;
                self.turn_to(Page::Song);
                self.selected = PLAY;
                self.starting = Some((name, at));
                Some(act)
            }
            _ => None,
        }
    }

    fn press_song(&mut self, what: Press, at: f64, p: &Player) -> Option<Ask> {
        match what {
            Press::Up | Press::Down => {
                self.volume_until = at + 2000.0;
                Some(Ask::Volume((p.volume + if what == Press::Up { 5 } else { -5 }).clamp(0, 100)))
            }
            Press::Left => {
                self.selected = self.selected.saturating_sub(1);
                None
            }
            Press::Right => {
                self.selected = (self.selected + 1).min(BUTTONS - 1);
                None
            }
            Press::Pick => match self.selected {
                0 => Some(Ask::Shuffle(!p.shuffle)),
                1 | 3 => {
                    self.held = Some((if self.selected == 3 { 1.0 } else { -1.0 }, at, p.place(at)));
                    None
                }
                PLAY => Some(if p.playing() { Ask::Pause } else { Ask::Play }),
                _ => Some(Ask::Repeat(match p.repeat {
                    Repeat::Off => Repeat::Context,
                    Repeat::Context => Repeat::Track,
                    Repeat::Track => Repeat::Off,
                })),
            },
            _ => None,
        }
    }

    /// On the search page's keys, with a pad.
    fn press_key(&mut self, what: Press, l: &Lists) {
        match what {
            Press::Left | Press::Right => self.key = pages::beside(self.key, what == Press::Right),
            Press::Down => self.key[0] = (self.key[0] + 1).min(3),
            // Up from the first row are the results, the best one first.
            Press::Up if self.key[0] == 0 => {
                self.results = !l.found.is_empty();
                self.rows[Page::Search as usize] = [0; 2];
            }
            Press::Up => self.key[0] -= 1,
            Press::Pick => match pages::key(self.key) {
                '\u{8}' => self.erase(),
                c => self.letter(c),
            },
            _ => {}
        }
    }

    fn paint(&mut self, p: &Player, l: &Lists, s: &web::Search, cover: Option<&Arc<Cover>>, now: f64) -> Canvas {
        if p.link != Link::Ready {
            return pages::message(p);
        }
        let ([row, top], at) = (self.show_row(p, l), self.place(p, now));
        match self.page {
            Page::Song => {
                let still = Still::of(p, cover, self.starting.as_ref().map(|s| s.0.as_str()));
                if self.still.as_ref().is_none_or(|s| s.0 != still) {
                    let painted = still.paint(cover);
                    self.still = Some((still, painted));
                }
                let mut c = self.still.as_ref().map_or_else(|| Canvas::new(W, H), |s| s.1.clone());
                pages::song(&mut c, p, at, self.selected, l.device);
                if let Some(t) = &p.trouble
                    && now - t.at < TROUBLE_MS
                {
                    pages::trouble(&mut c, t);
                }
                if now < self.volume_until {
                    pages::volume(&mut c, p);
                }
                c
            }
            Page::Search => {
                let key = self.keys(l.device).then_some(self.key);
                pages::search(p, &pages::Search { text: &self.text, web: &s.web, busy: s.busy, waiting: self.waiting.is_some(), found: l.found, row, top, key }, l.device)
            }
            Page::Library => pages::library(p, l.library, row, top, cover, at, l.device),
            Page::Queue => pages::queue(p, row, top, l.device),
        }
    }
}

/// What the search page lists: the recent ones without a text; else what of the library fits, and
/// what Spotify found.
fn found(text: &str, s: &web::Search) -> Vec<Entry> {
    if text.trim().is_empty() {
        return library::searches();
    }
    let mut all = library::matching(text);
    if s.web != Web::Out {
        all.truncate(2);
        for e in &s.found {
            if !all.iter().any(|o| o.uri == e.uri) {
                all.push(e.clone());
            }
        }
    }
    all.truncate(40);
    all
}

/// Whether the first of [`found`] is an older text's: Spotify has not answered yet, and nothing of
/// the library fits.
fn stale(text: &str, s: &web::Search) -> bool {
    s.busy && s.web != Web::Out && !text.trim().is_empty() && library::matching(text).is_empty()
}

/// Whether the song began after `then`: it plays, and is no further than the time since.
fn began_after(p: &Player, then: f64, now: f64) -> bool {
    p.status == Status::Playing && p.playing() && p.place(now) as f64 <= now - then
}

/// The painter: follows the music, and has the pictures ready for the game.
pub fn start(station: bool) {
    let run = move || {
        give(Out::Logo, &mark(256));
        let mut ui = Ui::new();
        let (mut icon_for, mut drawn, mut open) = (String::new(), String::new(), false);
        // The presses that no picture has answered yet: the first one's time.
        let mut unanswered = 0;
        loop {
            let mut presses = {
                let list = lock(&PRESSES);
                let wait = if ui.held.is_some() {
                    60
                } else if open {
                    120
                } else {
                    250
                };
                let (mut list, _) = WAKE
                    .wait_timeout_while(list, Duration::from_millis(wait), |l| l.is_empty() && OPEN.load(Ordering::Acquire) == open)
                    .unwrap_or_else(PoisonError::into_inner);
                std::mem::take(&mut *list)
            };
            let mut p = player::now();
            if station {
                title::follow(&p);
            }
            let url = p.track.as_ref().and_then(|t| t.cover.clone());
            let cover = cover::of(url.as_deref());
            if let (Some(c), Some(url)) = (&cover, &url)
                && icon_for != *url
            {
                icon_for.clone_from(url);
                let mut icon = Canvas::new(256, 256);
                icon.picture(&c.px, cover::SIDE, [0, 0], 256, 0.0);
                give(Out::Station, &icon);
            }
            let is = OPEN.load(Ordering::Acquire);
            if is != open {
                open = is;
                drawn.clear();
                unanswered = 0;
                ui.rest();
            }
            if !open {
                continue;
            }
            let seen = SEEN.load(Ordering::Relaxed);
            if seen == 0 || crate::radio::clock() - seen < SPLASH_MS {
                if presses.iter().any(|p| p.0 == Press::Back) {
                    phone::close();
                }
                if drawn != "splash" {
                    "splash".clone_into(&mut drawn);
                    give(Out::Screen, &pages::splash());
                }
                continue;
            }
            let now = unix_ms();
            if p.song != ui.song {
                ui.song = p.song;
                (ui.held, ui.moved, ui.starting) = (None, None, None);
            }
            let failed = p.trouble.as_ref().map_or(0.0, |t| t.at);
            // (The song that played already, chosen again, is no other song.)
            ui.starting.take_if(|s| now - s.1 > STARTING_MS || failed > s.1 || began_after(&p, s.1, now));
            let device = input::device();
            let list = library::list();
            let mut search = web::now();
            let mut hits = if ui.page == Page::Search { found(&ui.text, &search) } else { Vec::new() };
            ui.waiting.take_if(|at| now - *at > WAITING_MS);
            // Before what was pressed since: that may lead away from the search.
            if ui.waiting.is_some() && !stale(&ui.text, &search) {
                presses.insert(0, (Press::Pick, now));
            }
            for (what, at) in presses {
                if unanswered == 0 {
                    unanswered = at as u64;
                }
                let before = (ui.page, ui.text.clone());
                let act = ui.press(what, at, &p, &Lists { library: &list, found: &hits, stale: stale(&ui.text, &search), device });
                if before.1 != ui.text {
                    web::search(&ui.text);
                    search = web::now();
                }
                if ui.page == Page::Search && before != (ui.page, ui.text.clone()) {
                    hits = found(&ui.text, &search);
                }
                let asked = match act {
                    None => continue,
                    Some(Act::Close) => {
                        phone::close();
                        continue;
                    }
                    Some(Act::Ask(asked)) => asked,
                    Some(Act::Start(e, from_search)) => {
                        if from_search {
                            library::searched(&e);
                        }
                        // Soloist plays an artist under a list address of its own: kept by theirs.
                        if library::kind(&e.uri) == Some(library::Kind::Artist) {
                            library::played(&e.uri, &e.name, e.cover.clone());
                        }
                        Ask::Start(e.uri)
                    }
                };
                p = player::with(|now| {
                    // Shown at once; Soloist confirms it a moment later.
                    match &asked {
                        Ask::Volume(v) => now.volume = *v,
                        Ask::Shuffle(on) => now.shuffle = *on,
                        Ask::Repeat(r) => now.repeat = *r,
                        Ask::Seek(ms) => now.seek_to(*ms),
                        Ask::Pause => {
                            let at = now.place(unix_ms());
                            now.status = Status::Paused;
                            now.seek_to(at);
                        }
                        _ => {}
                    }
                    now.clone()
                });
                tracing::info!("spotify: the app asks: {}", asked.told());
                ask(asked);
            }
            SEARCHING.store(ui.page == Page::Search && p.link == Link::Ready, Ordering::Release);
            let now = unix_ms();
            if ui.page == Page::Search {
                hits = found(&ui.text, &search);
            }
            let lists = Lists { library: &list, found: &hits, stale: false, device };
            // What the picture depends on, but for the song page's background.
            let song = matches!(ui.page, Page::Song | Page::Library);
            let is = format!(
                "{:?} {:?} {} {:?} {} {} {:?} {} {} {:?} {:?} {:?}",
                (&p.link, p.song, p.active, p.playing(), p.shuffle, p.repeat, p.volume),
                (&p.device, &p.context, &p.context_uri, cover.is_some(), device),
                if song { ui.place(&p, now) / 1000 } else { -1 },
                (now < ui.volume_until, p.trouble.as_ref().filter(|t| now - t.at < TROUBLE_MS).map(|t| t.head)),
                ui.selected,
                ui.page as usize,
                (ui.rows, ui.key, ui.results, &ui.starting, ui.waiting.is_some()),
                if ui.page == Page::Song { 0 } else { cover::come() },
                if ui.page == Page::Song { 0 } else { library::version() },
                if ui.page == Page::Queue { p.next.iter().map(|t| t.uri.as_str()).collect::<Vec<_>>() } else { Vec::new() },
                if ui.page == Page::Search { Some((&ui.text, &search.web, search.busy, web::version())) } else { None },
                ui.held.is_some(),
            );
            if is != drawn {
                let picture = ui.paint(&p, &lists, &search, cover.as_ref(), now);
                phone::PAINTED.fetch_max((unix_ms() - now) as u64, Ordering::Relaxed);
                // Before the picture: the game may take it at once.
                if unanswered != 0 {
                    ANSWERS.store(std::mem::take(&mut unanswered), Ordering::Relaxed);
                }
                give(Out::Screen, &picture);
                drawn = is;
            }
            unanswered = 0;
        }
    };
    let _ = std::thread::Builder::new().name("spotify app".into()).spawn(run);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::player::Trouble;
    use crate::player::Track;

    fn playing() -> Player {
        let mut p = Player { link: Link::Ready, device: "GTA VI".into(), active: true, status: Status::Playing, volume: 60, ..Player::default() };
        p.track = Some(Track {
            uri: "spotify:track:1".into(),
            title: "A Song With Quite a Long Name That Goes On".into(),
            artist: "One Artist, Another".into(),
            duration_ms: 200_000,
            ..Track::default()
        });
        p.seek_to(50_000);
        p
    }

    fn entry(uri: &str, name: &str, by: &str) -> Entry {
        Entry { uri: uri.into(), name: name.into(), by: by.into(), cover: None }
    }

    fn some(n: usize) -> Vec<Entry> {
        (0..n).map(|i| entry(&format!("spotify:playlist:abcdefgh{i}"), &format!("Mix {i}"), "Somebody")).collect()
    }

    /// The app with a player, its lists and a device.
    struct Test {
        ui: Ui,
        p: Player,
        library: Vec<Entry>,
        found: Vec<Entry>,
        stale: bool,
        device: Device,
    }

    impl Test {
        fn new() -> Test {
            Test { ui: Ui::new(), p: playing(), library: some(14), found: Vec::new(), stale: false, device: Device::Xbox }
        }

        fn at(&mut self, what: Press, at: f64) -> Option<Act> {
            let l = Lists { library: &self.library, found: &self.found, stale: self.stale, device: self.device };
            self.ui.press(what, at, &self.p, &l)
        }

        fn press(&mut self, what: Press) -> Option<Act> {
            self.at(what, unix_ms())
        }

        /// `n` times, and each time nothing for the outside.
        fn times(&mut self, n: usize, what: Press) {
            (0..n).for_each(|_| assert_eq!(self.press(what), None, "{what:?}"));
        }

        fn picture(&mut self, web: Web, cover: Option<&Arc<Cover>>) -> Canvas {
            let l = Lists { library: &self.library, found: &self.found, stale: self.stale, device: self.device };
            self.ui.paint(&self.p, &l, &web::Search { web, ..web::Search::default() }, cover, unix_ms())
        }
    }

    #[test]
    fn the_buttons_do_what_they_show() {
        let mut t = Test::new();
        assert_eq!(t.press(Press::Pick), Some(Act::Ask(Ask::Pause)));
        assert_eq!(t.press(Press::Up), Some(Act::Ask(Ask::Volume(65))));
        t.times(3, Press::Right);
        assert_eq!(t.press(Press::Pick), Some(Act::Ask(Ask::Repeat(Repeat::Context))));
        t.times(9, Press::Left);
        assert_eq!(t.press(Press::Pick), Some(Act::Ask(Ask::Shuffle(true))));
        assert_eq!(t.press(Press::Back), Some(Act::Close));
        t.p = Player::default();
        assert_eq!((t.press(Press::Pick), t.press(Press::Back)), (None, Some(Act::Close)), "before the sign-in");
    }

    #[test]
    fn the_tabs_go_around_and_back_leads_to_the_song() {
        let mut t = Test::new();
        t.times(2, Press::Page);
        assert_eq!(t.ui.page, Page::Library);
        assert_eq!(t.press(Press::Right), Some(Act::Ask(Ask::Queue)), "the queue is asked for");
        t.times(1, Press::Left);
        assert_eq!(t.ui.page, Page::Library);
        t.times(1, Press::Back);
        assert_eq!(t.ui.page, Page::Song);
        t.times(1, Press::Search);
        assert_eq!(t.ui.page, Page::Search);
        t.times(1, Press::Back);
        assert_eq!((t.ui.page, t.press(Press::Back)), (Page::Song, Some(Act::Close)));
    }

    #[test]
    fn a_song_and_a_playlist_are_chosen() {
        let mut t = Test::new();
        t.p.next = (0..12).map(|i| Track { title: format!("Song {i}"), ..Track::default() }).collect();
        t.ui.turn_to(Page::Queue);
        t.times(9, Press::Down);
        assert_eq!(t.ui.rows[3], [9, 3], "the picked row is shown");
        t.times(3, Press::Up);
        assert_eq!(t.ui.rows[3], [6, 3]);
        assert_eq!(t.press(Press::Pick), Some(Act::Ask(Ask::Skip(7))));
        assert_eq!((t.ui.page, t.press(Press::Release)), (Page::Song, None), "back at the song");
        assert_eq!(t.ui.starting.as_ref().map(|s| s.0.as_str()), Some("Song 6"));
        t.times(2, Press::Page);
        t.times(40, Press::Down);
        assert_eq!(t.ui.rows[2], [13, 6]);
        let last = t.library[13].clone();
        assert_eq!(t.press(Press::Pick), Some(Act::Start(last, false)), "the last row");
        // Nothing in the lists: nothing to pick.
        (t.library, t.p.next) = (Vec::new(), Vec::new());
        for page in Page::ALL.into_iter().skip(1) {
            t.ui.turn_to(page);
            t.device = Device::Keyboard;
            t.times(1, Press::Down);
            t.times(1, Press::Pick);
        }
    }

    #[test]
    fn a_pad_types_on_the_keys_and_picks_a_result() {
        let mut t = Test::new();
        t.times(1, Press::Page);
        // From the q: up is 1, from there right to 2; back down, w; the space and the delete.
        t.times(1, Press::Pick);
        t.times(1, Press::Up);
        t.times(1, Press::Right);
        t.times(1, Press::Pick);
        assert_eq!(t.ui.text, "q2");
        t.times(3, Press::Down);
        t.times(6, Press::Right);
        t.times(2, Press::Pick);
        assert_eq!(t.ui.text, "q2 ", "one space, not two");
        t.times(1, Press::Right);
        t.times(1, Press::Pick);
        t.times(1, Press::Search);
        assert_eq!(t.ui.text, "q");
        // Up from the first row: only if there are results.
        t.times(5, Press::Up);
        assert!(!t.ui.results);
        t.found = some(9);
        t.times(1, Press::Up);
        t.times(8, Press::Down);
        assert_eq!((t.ui.results, t.ui.rows[1]), (true, [8, 1]));
        t.times(1, Press::Back);
        assert_eq!((t.ui.page, t.ui.results), (Page::Search, false), "back at the keys");
        t.times(1, Press::Up);
        t.times(1, Press::Down);
        let second = t.found[1].clone();
        assert_eq!(t.press(Press::Pick), Some(Act::Start(second, true)));
        assert_eq!(t.ui.page, Page::Song);
    }

    #[test]
    fn a_keyboard_types_and_the_arrows_pick() {
        let mut t = Test::new();
        t.device = Device::Keyboard;
        t.times(1, Press::Page);
        for c in "  Señor".chars() {
            t.times(1, Press::Letter(c));
        }
        assert_eq!(t.ui.text, "Señor");
        t.times(1, Press::Search);
        assert_eq!(t.ui.text, "Seño");
        t.found = some(9);
        t.times(1, Press::Down);
        let second = t.found[1].clone();
        assert_eq!(t.press(Press::Pick), Some(Act::Start(second, true)));
        // Opened again, the text is still there.
        t.ui.rest();
        assert_eq!((t.ui.page, t.ui.text.as_str()), (Page::Song, "Seño"));
    }

    #[test]
    fn a_button_held_when_the_connection_goes_is_let_go() {
        let mut t = Test::new();
        t.ui.selected = 3;
        t.times(1, Press::Pick);
        t.p.link = Link::Starting;
        t.times(1, Press::Release);
        t.p.link = Link::Ready;
        t.times(1, Press::Page);
        assert_eq!(t.ui.page, Page::Search, "the buttons work again");
    }

    #[test]
    fn a_pick_before_the_answer_waits_for_it() {
        let mut t = Test::new();
        (t.device, t.ui.page, t.ui.text, t.found, t.stale) = (Device::Keyboard, Page::Search, "never".into(), some(9), true);
        t.times(1, Press::Pick);
        assert!(t.ui.waiting.is_some() && t.ui.page == Page::Search, "not the older text's first");
        t.times(1, Press::Release);
        assert!(t.ui.waiting.is_some());
        t.times(1, Press::Letter('x'));
        assert!(t.ui.waiting.is_none(), "typed on: not picked any more");
        t.times(1, Press::Pick);
        (t.found, t.stale) = (vec![entry("spotify:track:abcdefgh9", "Never", "Somebody")], false);
        let first = t.found[0].clone();
        assert_eq!(t.press(Press::Pick), Some(Act::Start(first, true)), "the painter presses again once it is there");
        assert!(t.ui.waiting.is_none());
        // One picked further down is meant as it is seen.
        (t.ui.page, t.found, t.stale) = (Page::Search, some(9), true);
        t.times(2, Press::Down);
        let third = t.found[2].clone();
        assert_eq!(t.press(Press::Pick), Some(Act::Start(third, true)));
    }

    #[test]
    fn the_same_song_again_has_begun_once_it_is_at_its_start() {
        let mut p = playing();
        let now = p.place_at;
        assert!(!began_after(&p, now - 3000.0, now), "50 s into it: the one before the choice");
        p.seek_to(0);
        let now = p.place_at + 200.0;
        assert!(began_after(&p, now - 300.0, now));
        p.status = Status::Buffering;
        assert!(!began_after(&p, now - 300.0, now));
    }

    #[test]
    fn next_held_moves_through_the_song() {
        let (mut t, now) = (Test::new(), unix_ms());
        t.ui.selected = 3;
        assert_eq!(t.at(Press::Pick, now), None);
        assert_eq!(t.at(Press::Release, now + 100.0), Some(Act::Ask(Ask::Next)), "a tap");
        assert_eq!(t.at(Press::Pick, now), None);
        let from = t.p.place(now);
        assert_eq!(t.at(Press::Release, now + 1400.0), Some(Act::Ask(Ask::Seek(from + 15_000))));
        assert_eq!(t.ui.place(&t.p, now + 1500.0), from + 15_000, "shown before Soloist says so");
        t.ui.selected = 1;
        t.at(Press::Pick, now);
        assert_eq!(t.at(Press::Release, now + 60_000.0), Some(Act::Ask(Ask::Seek(0))), "never before the start");
        assert_eq!(t.at(Press::Release, now), None, "nothing was held");
    }

    /// Every page is painted whole; `LARP_SPOTIFY_PAGES=<folder>` keeps them to look at.
    #[test]
    fn the_pages_are_painted() {
        let mut t = Test::new();
        t.p.context = "Road Trip".into();
        t.p.next = (0..9).map(|i| Track { title: format!("Song {i}"), artist: "Somebody".into(), ..Track::default() }).collect();
        t.p.context_uri.clone_from(&t.library[4].uri);
        t.library.insert(0, entry("spotify:user:x:collection", "", ""));
        t.library.insert(1, entry("spotify:playlist:37i9dQZEVXcAAAAAAAAAAA", "Discover Weekly", "Spotify"));
        t.library.insert(2, entry("spotify:album:abcdefghijkl", "An Album With a Name Too Long for One Row", "Señor Ñandú"));
        t.library.insert(3, entry("spotify:artist:abcdefghijkl", "日本語の歌手", ""));
        let px = (0..cover::SIDE * cover::SIDE).flat_map(|i| [(i % cover::SIDE / 3) as u8, 60, (i / cover::SIDE / 3) as u8, 255]).collect();
        let cover = Arc::new(Cover { url: "a".into(), px, tint: [120, 50, 90] });
        let mut pages = vec![("splash", pages::splash()), ("song", t.picture(Web::Out, Some(&cover)))];
        t.ui.volume_until = unix_ms() + 60_000.0;
        t.ui.starting = Some(("Discover Weekly".into(), unix_ms()));
        pages.push(("volume", t.picture(Web::Out, None)));
        t.p.trouble = Some(Trouble { head: "Not with these songs", what: "Shuffle works in playlists and albums.".into(), at: unix_ms() });
        t.ui.volume_until = 0.0;
        pages.push(("refused", t.picture(Web::Out, Some(&cover))));
        let what = "The requested item is not available in your country or for your account".into();
        t.p.trouble = Some(Trouble { head: "Spotify could not play that", what, at: unix_ms() });
        pages.push(("trouble", t.picture(Web::Out, Some(&cover))));
        t.ui.page = Page::Queue;
        t.ui.rows[3] = [2, 0];
        pages.push(("queue", t.picture(Web::Out, Some(&cover))));
        t.ui.page = Page::Library;
        t.ui.rows[2] = [1, 0];
        pages.push(("library", t.picture(Web::Out, Some(&cover))));
        t.device = Device::Keyboard;
        t.ui.rows[2] = [12, 0];
        pages.push(("library-low", t.picture(Web::Out, None)));
        t.ui.page = Page::Search;
        pages.push(("search-out", t.picture(Web::Out, None)));
        t.device = Device::Xbox;
        pages.push(("search-empty", t.picture(Web::Ready, None)));
        t.ui.text = "road tri".into();
        t.found = t.library.clone();
        pages.push(("search-pad", t.picture(Web::Ready, None)));
        t.device = Device::PlayStation;
        t.ui.key = [3, 7];
        pages.push(("search-ps", t.picture(Web::Out, None)));
        t.device = Device::Keyboard;
        t.ui.text = "a text that is much longer than the field it is in ".into();
        pages.push(("search-keyboard", t.picture(Web::Ready, None)));
        t.found.clear();
        pages.push(("search-none", t.picture(Web::Failed("Spotify asks for a pause; try again in a minute".into()), None)));
        t.library.clear();
        t.ui.page = Page::Library;
        pages.push(("library-empty", t.picture(Web::Out, None)));
        for (name, link) in [("nokey", Link::NoKey), ("unpaired", Link::Unpaired), ("failed", Link::Failed("something long that went wrong ".repeat(4)))] {
            t.p.link = link;
            pages.push((name, t.picture(Web::Out, None)));
        }
        let keep = std::env::var_os("LARP_SPOTIFY_PAGES").map(std::path::PathBuf::from);
        for (name, c) in &pages {
            assert_eq!((c.w, c.h, c.px.len()), (W, H, W * H * 4));
            assert!(c.px.chunks_exact(4).all(|q| q[3] == 255), "{name}: a clear pixel");
            if let Some(dir) = &keep {
                std::fs::write(dir.join(format!("{name}.dds")), dds(W as u32, H as u32, &c.px)).unwrap();
            }
        }
    }
}
