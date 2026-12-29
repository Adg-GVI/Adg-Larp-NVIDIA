//! The app on the in-game phone: its icon at the end of the home screen, its screen while it is
//! open, and the pictures on their way to the game. Everything here runs on the title's threads
//! that run scripts, inside `crate::title`'s hooks. docs/topics/spotify.md "The phone".

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Mutex, TryLockError};

use crate::player::unix_ms;
use crate::radio::clock;
use crate::tex::Picture;
use crate::title::{self, APP_ICON, APP_NAME, addr, command, peek};
use crate::ui::{self, Out};

/// The home screen's events, and what they say.
pub const EVENTS: u32 = 0xC44A_10D7;
const FOCUS: u32 = 0x9847_50E7;
const FOCUS_LOST: u32 = 0xDA4D_50F6;
const SELECT: u32 = 0xB841_988C;
const LAUNCH: u32 = 0xE15D_E0A1;
const EXIT: u32 = 0xDE4D_21CB;
/// Our app among the home screen's.
const APP: u32 = 0x5C07_71F0;


/// Script commands (their handlers).
const PLAYER: usize = 0x450_4480;
const PHONE_MODEL: usize = 0x4C1_8300;
const HANDS: [usize; 2] = [0x3C0_9990, 0x3C0_9920];
const MODEL: usize = 0x3C0_A460;
const RESERVE_SCREEN: usize = 0x3C0_52D0;
const RELEASE_SCREEN: usize = 0x3C0_6EF0;
const SET_SCREEN: usize = 0x3C1_7F90;
const GET_SCREEN: usize = 0x3C1_AB20;
const FIELD_CHANGED: usize = 0x44C_C9A0;
const ARRAY_APPENDED: usize = 0x44C_C7C0;

// ---- each frame

struct Pictures {
    screen: Picture,
    logo: Picture,
}

struct Frame {
    pictures: Pictures,
    app: App,
    looked: u64,
    /// The game's frames our turns saw, and which of its two lists of drawings the last one had.
    frames: u32,
    list: u32,
    /// When the press was made that the app's picture on its way answers (`unix_ms`); 0: none.
    answers: u64,
}

static FRAME: Mutex<Frame> = Mutex::new(Frame {
    pictures: Pictures { screen: Picture::new("larp_sp_app", 300), logo: Picture::new("larp_sp_log", 30_000) },
    app: App { state: State::Closed, phone: [0; 2], screen: 0, before: 0, since: 0, next: 0, away: 0 },
    looked: 0,
    frames: 0,
    list: 0,
    answers: 0,
});
/// The longest from a press to the picture that answers it, since the last look, in ms.
pub static SLOWEST: AtomicU64 = AtomicU64::new(0);
/// The longest that painting one took, since the last look, in ms.
pub static PAINTED: AtomicU64 = AtomicU64::new(0);
static LAST: AtomicU64 = AtomicU64::new(0);
/// The icon was pressed (when, in [`clock`]'s ms; 0: not).
static WANTED: AtomicU64 = AtomicU64::new(0);
static OPEN: AtomicBool = AtomicBool::new(false);
static CLOSE: AtomicBool = AtomicBool::new(false);
/// Where the home screen's list is in its fields, once found; 0: not yet.
static LIST: AtomicU64 = AtomicU64::new(0);

/// Whether there was a turn yet.
#[cfg(test)]
pub fn had_a_turn() -> bool {
    LAST.load(Ordering::Relaxed) != 0
}

/// Whether the app has the phone's screen and the buttons.
pub fn is_open() -> bool {
    OPEN.load(Ordering::Acquire)
}

/// Whether the buttons and keys are the app's: not while the game is paused, as the menu over the
/// phone needs them.
pub fn has_input() -> bool {
    is_open() && !title::paused()
}

/// Puts the app away.
pub fn close() {
    CLOSE.store(true, Ordering::Release);
}

/// Our turn on a thread that runs scripts; many times a frame, so most calls do nothing.
pub fn frame() {
    title::draw_screen();
    let now = clock();
    if now - LAST.load(Ordering::Relaxed) < 12 {
        return;
    }
    // Held by us further up this very stack (our commands come through the hooks), or by another.
    let mut f = match FRAME.try_lock() {
        Ok(f) => f,
        Err(TryLockError::Poisoned(f)) => f.into_inner(),
        Err(TryLockError::WouldBlock) => return,
    };
    LAST.store(now, Ordering::Relaxed);
    if now - f.looked > 1000 {
        f.looked = now;
        title::learn();
    }
    let f = &mut *f;
    if let Some(list) = title::this_frame()
        && list != f.list
    {
        (f.list, f.frames) = (list, f.frames.wrapping_add(1));
    }
    let Pictures { screen, logo } = &mut f.pictures;
    for (picture, out) in [(&mut *screen, Out::Screen), (&mut *logo, Out::Logo)] {
        if picture.takes()
            && let Some(file) = ui::take(out)
        {
            picture.give(file);
            if matches!(out, Out::Screen) {
                f.answers = ui::answers();
            }
        }
    }
    if screen.step(f.frames) && f.answers != 0 {
        SLOWEST.fetch_max((unix_ms() as u64).saturating_sub(std::mem::take(&mut f.answers)), Ordering::Relaxed);
    }
    if logo.step(f.frames) {
        title::set_logo(logo.texture());
        tracing::info!("spotify: the icon's picture is with the game");
    }
    let Frame { pictures, app, frames, .. } = f;
    app.step(&mut pictures.screen, now, *frames);
}

// ---- the open app

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum State {
    Closed,
    /// The screen is reserved; the first picture is on its way.
    Painting,
    Shown,
    /// Off the phone; frames on their way may still use the screen.
    Leaving,
}

struct App {
    state: State,
    /// The phone in the player's hand.
    phone: [u64; 2],
    /// Our screen, and the phone's own.
    screen: i32,
    before: i32,
    since: u64,
    next: u64,
    /// Looks at which the phone's home screen was not the page below the app.
    away: u32,
}

/// The phone the player holds, if they do.
fn in_hand() -> Option<[u64; 2]> {
    let me = command(PLAYER, &[0]);
    if me[0] == 0 {
        return None;
    }
    let model = command(PHONE_MODEL, &me[..2])[0] as u32;
    HANDS.into_iter().filter(|_| model != 0).find_map(|hand| {
        let held = command(hand, &me[..2]);
        (held[0] != 0 && command(MODEL, &held[..2])[0] as u32 == model).then_some([held[0], held[1]])
    })
}

fn show(phone: [u64; 2], screen: i32) {
    command(SET_SCREEN, &[phone[0], phone[1], 0, screen as u32 as u64]);
}

impl App {
    fn step(&mut self, picture: &mut Picture, now: u64, frame: u32) {
        match self.state {
            State::Closed => {
                let wanted = WANTED.load(Ordering::Acquire);
                // The phone may take a moment to reach the hand.
                if wanted != 0 && (now - wanted > 1500 || self.open(now)) {
                    WANTED.store(0, Ordering::Release);
                    if self.state == State::Closed {
                        tracing::warn!("spotify: the app found no phone in the hand");
                    }
                }
            }
            State::Painting => {
                if let Some(texture) = picture.texture() {
                    if in_hand() != Some(self.phone) {
                        return self.leave("the phone was put away", now);
                    }
                    title::set_screen(self.screen, Some(texture));
                    show(self.phone, self.screen);
                    ui::seen();
                    (self.state, self.since, self.next) = (State::Shown, now, now + 100);
                    tracing::info!("spotify: the app is on the phone");
                    say_back(true);
                } else if now - self.since > 3000 {
                    self.leave("its picture did not come", now);
                }
            }
            State::Shown => {
                if CLOSE.swap(false, Ordering::AcqRel) {
                    return self.leave("with the button", now);
                }
                if now >= self.next {
                    self.next = now + 100;
                    if in_hand() != Some(self.phone) {
                        return self.leave("the phone was put away", now);
                    }
                    // The app stands over the home screen: a call or another page of the game's goes before it.
                    self.away = if home_is_shown() == Some(false) { self.away + 1 } else { 0 };
                    if self.away >= 3 {
                        return self.leave("the phone shows something else", now);
                    }
                }
                if let Some(texture) = picture.texture() {
                    title::set_screen(self.screen, Some(texture));
                }
            }
            State::Leaving => {
                if now - self.since > 500 {
                    title::set_screen(0, None);
                    picture.close(frame);
                    command(RELEASE_SCREEN, &[self.screen as u32 as u64]);
                    self.state = State::Closed;
                } else if let Some(texture) = picture.texture()
                    && title::follow_screen(texture)
                {
                    title::count(&title::COUNTS.late);
                }
            }
        }
    }

    fn open(&mut self, now: u64) -> bool {
        let Some(phone) = in_hand() else { return false };
        let before = command(GET_SCREEN, &[phone[0], phone[1], 0])[0] as i32;
        if before <= 0 {
            return false;
        }
        // The size, and the format: 8 bits of red, green, blue and alpha, sRGB, as the phone's own.
        let screen = command(RESERVE_SCREEN, &[ui::W as u64, ui::H as u64, 29, 0])[0] as i32;
        if screen <= 0 || screen == before {
            tracing::warn!("spotify: the game gave no screen for the app ({screen}, the phone's is {before})");
            return true;
        }
        tracing::info!("spotify: the app opens on screen {screen}; the phone's own is {before}");
        CLOSE.store(false, Ordering::Release);
        ui::set_open(true);
        OPEN.store(true, Ordering::Release);
        *self = App { state: State::Painting, phone, screen, before, since: now, next: now, away: 0 };
        true
    }

    fn leave(&mut self, why: &str, now: u64) {
        if self.state == State::Shown && in_hand() == Some(self.phone) {
            // The game always says the phone's own screen for ours, so it is not asked.
            show(self.phone, self.before);
        }
        if self.state == State::Shown {
            say_back(false);
        }
        OPEN.store(false, Ordering::Release);
        ui::set_open(false);
        (self.state, self.since) = (State::Leaving, now);
        tracing::info!("spotify: the app closes: {why}");
    }
}

// ---- the home screen: an object of the scripts, registered under a name

const NEW_OBJECT: usize = 0x536_9240;
/// The table of registered objects: how many buckets, and where they are.
const BINDINGS: usize = 0x9E2_4948;
const HOME: u32 = 0x5AF9_E133;
/// The scripts' memory: where young and old objects are, and the marks of the old ones' pages.
const HEAP: [usize; 3] = [0xABC_E178, 0xABC_E1E8, 0xABC_E1F8];
/// The kinds of the home screen, of a place in its list, and of an app.
const HOME_KIND: u32 = 0x910D_6A0F;
const PLACE_KIND: u32 = 0x3300_F2B0;
const APP_KIND: u32 = 0x5E56_4F80;

fn put<T: Copy>(at: usize, v: T) {
    // SAFETY: a field of a script object just read and checked, on the scripts' own thread.
    unsafe { (at as *mut T).write_volatile(v) };
}

/// Stores a reference in an object's field; the collector is told when an old object now points
/// to a young one, as the scripts' own code does.
fn put_object(at: usize, object: usize) {
    put(at, object);
    let [young, old, marks] = HEAP.map(|h| peek::<usize>(addr(h)).unwrap_or(0));
    if marks != 0 && object.wrapping_sub(young) <= 0x1F_FFFF && at.wrapping_sub(old) < 0x100_0000 {
        put(marks + ((at - old) >> 9), 1u8);
    }
}

/// An object's kind, and its class.
fn kind(object: usize) -> Option<(u32, usize)> {
    if object == 0 || !object.is_multiple_of(8) {
        return None;
    }
    let class = peek::<usize>(object).filter(|&c| c != 0)?;
    Some((peek(class + 0x18)?, class))
}

fn is(object: usize, what: u32) -> Option<usize> {
    kind(object).filter(|k| k.0 == what).map(|k| k.1)
}

/// The object of a script handle.
fn from_handle(handle: u32) -> Option<usize> {
    if handle as i32 >= 0 {
        return None;
    }
    let scripts = peek::<usize>(larp_loader::title_tls_block()? + 0x1470).filter(|&s| s != 0)?;
    let table = scripts + 0x1588 + (handle as usize & 0xF) * 0x40;
    let entry = peek::<usize>(table + 8)? + (handle as usize >> 4 & 0xFFFF) * peek::<u32>(table + 0x14)? as usize;
    Some(peek::<usize>(entry)? & 0x00FF_FFFF_FFFF_FFFF).filter(|&o| o != 0)
}

/// Where the home screen is registered, once found: its entry's address.
static ENTRY: AtomicU64 = AtomicU64::new(0);

/// The home screen's fields, if there is one now. The collector moves objects: ask each time.
fn home_fields() -> Option<usize> {
    let read = |entry: usize| {
        let binding = (peek::<u32>(entry)? == HOME).then(|| peek::<usize>(entry + 8)).flatten().filter(|&b| b != 0)?;
        let object = from_handle(peek(binding + 0x4C0)?)?;
        is(object, HOME_KIND).map(|_| object + 8)
    };
    let known = ENTRY.load(Ordering::Relaxed) as usize;
    if known != 0
        && let Some(home) = read(known)
    {
        return Some(home);
    }
    let buckets = peek::<u32>(addr(BINDINGS))?.min(0x1000) as usize;
    let table = peek::<usize>(addr(BINDINGS) + 8).filter(|&t| t != 0)?;
    for b in 0..buckets {
        let bucket = table + b * 0x190;
        let tags = peek::<[u8; 16]>(bucket)?;
        for i in (0..16).filter(|&i| tags[i] & 0x80 == 0) {
            let entry = bucket + 0x10 + i * 0x18;
            if peek::<u32>(entry) == Some(HOME) {
                ENTRY.store(entry as u64, Ordering::Relaxed);
                return read(entry);
            }
        }
    }
    None
}

/// Whether the home screen is the page the phone shows, and so has its buttons.
fn home_is_shown() -> Option<bool> {
    let list = Some(LIST.load(Ordering::Relaxed) as usize).filter(|&l| l != 0)?;
    peek::<u8>(home_fields()? + list + PAGE_SHOWN).map(|v| v == 1)
}

/// From the list's place: whether the home screen is the page shown.
const PAGE_SHOWN: usize = 0x18;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Tile {
    id: u32,
    label: u32,
    icon: u64,
}

/// The home screen's list of apps.
#[derive(Clone, Debug, Default)]
struct Grid {
    list: usize,
    storage: usize,
    count: u32,
    changes: u32,
    length: u32,
    room: u32,
    tiles: Vec<Tile>,
    /// Of an app with an icon: the classes of its place and itself, the app, the place's word.
    model: Option<(usize, usize, usize, u64)>,
}

/// Where the list is in the home screen's fields.
const LIST_AT: [usize; 4] = [0x28, 0x30, 0x20, 0x38];

fn read_grid(field: usize) -> Option<Grid> {
    let object = |at: usize| peek::<usize>(at).filter(|&o| o != 0 && o.is_multiple_of(8));
    let list = object(field)?;
    let storage = object(list + 8)?;
    let mut g = Grid {
        list,
        storage,
        count: peek(list + 0x10)?,
        changes: peek(list + 0x14)?,
        length: peek(storage + 8)?,
        room: peek(storage + 0xC)?,
        ..Grid::default()
    };
    if g.count == 0 || g.count > g.room || g.room > 64 || g.length < g.count || g.length > 64 {
        return None;
    }
    for i in 0..g.count as usize {
        let place = object(storage + 0x28 + 8 * i)?;
        let place_class = is(place, PLACE_KIND)?;
        let app = object(place + 8)?;
        let app_class = is(app, APP_KIND)?;
        let tile = Tile { id: peek(app + 8)?, label: peek(app + 0xC)?, icon: peek(app + 0x10)? };
        // Classes the allocator makes plainly.
        let plain = |class: usize| peek::<u32>(class + 0x6C).is_some_and(|f| f & 0x405C == 0);
        if tile.icon != 0 && tile.id != APP && plain(place_class) && plain(app_class) {
            g.model = Some((place_class, app_class, app, peek(place + 0x10)?));
        }
        g.tiles.push(tile);
    }
    Some(g)
}

/// In the home screen's fields: what the words beside the phone say B does.
const EXIT_WORD: usize = 0x94;
/// The game's texts "Exit" and "Back".
const EXIT_TEXT: u32 = 0x817B_2949;
const BACK_TEXT: u32 = 0xE5FC_11CD;

/// B goes back in our app, and does not leave the phone.
fn say_back(on: bool) {
    let (from, to) = if on { (EXIT_TEXT, BACK_TEXT) } else { (BACK_TEXT, EXIT_TEXT) };
    if let Some(at) = home_fields().map(|h| h + EXIT_WORD)
        && peek::<u32>(at) == Some(from)
    {
        put(at, to);
        command(FIELD_CHANGED, &[at as u64]);
    }
}

fn new_object(class: usize) -> usize {
    // SAFETY: the title's allocator with a class of its own, on the scripts' thread.
    unsafe {
        let f: extern "C" fn(usize, u32) -> usize = std::mem::transmute(addr(NEW_OBJECT));
        f(class, 0)
    }
}

/// Adds our app as the home screen's script adds the game's. Each new object may move all
/// others, so everything is read again after it.
fn add_icon(list_at: usize) -> Result<(u32, u32), &'static str> {
    let grid = || home_fields().and_then(|h| read_grid(h + list_at));
    let g = grid().ok_or("no list")?;
    let at = g.count;
    let (place_class, ..) = g.model.ok_or("no app to go by")?;
    if at >= g.room {
        return Err("the home screen is full");
    }
    let place = new_object(place_class);
    let g = grid().filter(|g| g.count == at && place != 0).ok_or("the list changed (1)")?;
    // Past the end of the list: held by it, and not seen yet.
    let slot = |g: &Grid| g.storage + 0x28 + 8 * at as usize;
    put_object(slot(&g), place);
    if g.length <= at {
        put(g.storage + 8, at + 1);
    }
    let (_, app_class, ..) = g.model.ok_or("no app to go by")?;
    let app = new_object(app_class);
    let g = grid().filter(|g| g.count == at && app != 0).ok_or("the list changed (2)")?;
    let mine = |g: &Grid| peek::<usize>(slot(g)).filter(|&p| is(p, PLACE_KIND).is_some());
    let place = mine(&g).ok_or("our place is gone")?;
    let (_, app_class, model, word) = g.model.ok_or("no app to go by")?;
    let size = usize::from(peek::<u16>(app_class + 0x70).unwrap_or(0));
    if !(0x13..=0x100).contains(&size) {
        return Err("an app is of another size");
    }
    let like = peek::<[u8; 0x20]>(model + 8).ok_or("the app to go by is gone")?;
    for (i, b) in like.into_iter().take(size).enumerate() {
        put(app + 8 + i, b);
    }
    put(app + 8, APP);
    put(app + 0xC, APP_NAME);
    put(app + 0x10, APP_ICON);
    // No red dot; it opens; nothing else.
    put(app + 0x18, [0u8, 1, 0]);
    put_object(place + 8, app);
    put(place + 0x10, word);
    for field in [app + 8, app + 0x10, app + 0x18, app + 0xC] {
        command(FIELD_CHANGED, &[field as u64]);
    }
    let g = grid().filter(|g| g.count == at).ok_or("the list changed (3)")?;
    let app = mine(&g).and_then(|p| peek::<usize>(p + 8)).ok_or("our place is gone")?;
    if is(app, APP_KIND).is_none() || peek::<u32>(app + 8) != Some(APP) {
        return Err("our app is gone");
    }
    put(g.list + 0x10, at + 1);
    put(g.list + 0x14, g.changes.wrapping_add(1));
    let home = home_fields().ok_or("the home screen is gone")?;
    command(ARRAY_APPENDED, &[(home + list_at) as u64]);
    Ok((at + 1, g.room))
}

#[derive(Default)]
struct Home {
    list_at: usize,
    /// How many apps there were at the last look: the script may still be filling the list.
    count: u32,
    failed: u32,
    /// Our icon is the one selected; the name shown before it, and whether it was.
    focused: bool,
    names: Option<[u32; 2]>,
    visible: u8,
    /// The list with our icon in it, as it was when last read whole.
    seen: [u64; 4],
    seen_at: u64,
    events: u32,
}

static HOME_STATE: Mutex<Option<Home>> = Mutex::new(None);

/// The home screen's script asked for its events. `event`: the one it got, or 0.
pub fn home(event: usize) {
    let mut state = match HOME_STATE.try_lock() {
        Ok(s) => s,
        Err(TryLockError::Poisoned(s)) => s.into_inner(),
        Err(TryLockError::WouldBlock) => return,
    };
    let state = state.get_or_insert_default();
    if event != 0 {
        state.event(event);
    }
    state.look();
}

/// From the shown name: its spoken one, and whether it is visible.
const NAME_SPOKEN: usize = 4;
const NAME_VISIBLE: usize = 0x4C;

impl Home {
    fn name_at(&self, home: usize) -> usize {
        home + self.list_at + 0x1C
    }

    fn show_name(&self, home: usize, names: [u32; 2], visible: u8) {
        let at = self.name_at(home);
        put(at, names[0]);
        put(at + NAME_SPOKEN, names[1]);
        put(at + NAME_VISIBLE, visible);
        for field in [at, at + NAME_SPOKEN, at + NAME_VISIBLE] {
            command(FIELD_CHANGED, &[field as u64]);
        }
    }

    fn unfocus(&mut self, home: usize) {
        if let Some(names) = self.names.take() {
            self.show_name(home, names, self.visible);
        }
        self.focused = false;
    }

    /// An event, before the script looks at it. Those about our app are emptied.
    fn event(&mut self, at: usize) {
        let (Some(home), Some([what, place, about])) = (home_fields().filter(|_| self.list_at != 0), peek::<[u32; 3]>(at)) else {
            return;
        };
        self.events += 1;
        if self.events <= 40 {
            tracing::info!("spotify: the phone's event {what:08x}, place {place}, {about:08x}");
        }
        // The home screen has the buttons only while it is the page shown.
        if peek::<u8>(home + self.list_at + PAGE_SHOWN) != Some(1) || about == EXIT {
            return self.unfocus(home);
        }
        match (what, about) {
            (SELECT, LAUNCH) if self.focused => {
                put(at, 0u32);
                if !is_open() && WANTED.swap(clock(), Ordering::AcqRel) == 0 {
                    tracing::info!("spotify: the app is opened from its icon");
                }
            }
            (FOCUS_LOST, APP) => self.unfocus(home),
            (FOCUS, APP) => {
                if !self.focused {
                    self.focused = true;
                    let name = self.name_at(home);
                    let shown = peek::<[u32; 2]>(name).zip(peek::<u8>(name + NAME_VISIBLE).filter(|&v| v <= 1));
                    let labels: Vec<u32> = read_grid(home + self.list_at).map(|g| g.tiles.iter().map(|t| t.label).collect()).unwrap_or_default();
                    // Only where an app's name is shown, or none yet.
                    if let Some((names, visible)) = shown.filter(|(n, _)| n[0] == 0 || labels.contains(&n[0])) {
                        (self.names, self.visible) = (Some(names), visible);
                        self.show_name(home, [APP_NAME; 2], 1);
                    } else {
                        tracing::warn!("spotify: the name under the icons is not where it was ({shown:x?})");
                    }
                }
                put(at, 0u32);
            }
            (FOCUS, _) => self.unfocus(home),
            _ => {}
        }
    }

    /// Puts our icon on the home screen when it is not there.
    fn look(&mut self) {
        let home = home_fields();
        let now = clock();
        if let Some(home) = home
            && self.list_at != 0
            && now < self.seen_at + 100
            && self.as_seen(home) == Some(self.seen)
        {
            return;
        }
        let grid = home.filter(|_| self.failed < 3).and_then(|home| {
            if self.list_at != 0 {
                return read_grid(home + self.list_at);
            }
            LIST_AT.into_iter().find_map(|at| {
                let g = read_grid(home + at).filter(|g| g.model.is_some())?;
                self.list_at = at;
                LIST.store(at as u64, Ordering::Relaxed);
                tracing::info!("spotify: the phone's home screen has {} apps, room for {}, listed at {at:#x}", g.count, g.room);
                Some(g)
            })
        });
        let (Some(home), Some(g)) = (home, grid) else {
            self.count = 0;
            if home.is_none() {
                // The next one is a new try.
                (self.focused, self.names, self.failed) = (false, None, 0);
            }
            return;
        };
        if g.tiles.iter().any(|t| t.id == APP) {
            if let Some(seen) = self.as_seen(home) {
                (self.seen, self.seen_at) = (seen, now);
            }
            return;
        }
        (self.focused, self.names) = (false, None);
        if std::mem::replace(&mut self.count, g.count) != g.count || !title::icon_can_come() {
            return;
        }
        match add_icon(self.list_at) {
            Ok((at, room)) => tracing::info!("spotify: the app's icon is on the phone, place {at} of {room}"),
            Err(why) => {
                self.failed += 1;
                tracing::warn!("spotify: no icon on the phone: {why} ({} apps, room for {})", g.count, g.room);
            }
        }
    }

    /// What changes when the script changes its list: the list, its storage, its counts, its end.
    fn as_seen(&self, home: usize) -> Option<[u64; 4]> {
        let list = peek::<u64>(home + self.list_at)?;
        let storage = peek::<u64>(list as usize + 8)?;
        let counts = peek::<u64>(list as usize + 0x10)?;
        let last = peek::<u64>(storage as usize + 0x28 + 8 * (counts as u32).checked_sub(1)? as usize)?;
        Some([list, storage, counts, last])
    }
}
