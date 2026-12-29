//! The title's code Spotify goes into (build 1.0.2.1): the station (`crate::station`), its texts and picture,
//! the phone's screen and events. Each hook compares the bytes first and leaves the title as it
//! is where they differ. What was found where: docs/topics/spotify.md "In the title".

use std::sync::atomic::{AtomicBool, AtomicPtr, AtomicU32, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Mutex, PoisonError};

use anyhow::{Context, Result, bail};
use larp_loader::chain;

use crate::tex::Texture;
use crate::{phone, player, radio, station};

/// When Spotify came into the game ([`radio::clock`]); 0: not yet, for there is no key. Until then the hooks hand every
/// call on: our station is not on the wheel, no text or icon is asked for that is ours, and the phone is not looked at.
static AWAKE: AtomicU64 = AtomicU64::new(0);

/// From now on the hooks do their work.
pub fn wake() {
    AWAKE.store(radio::clock(), Ordering::Release);
}

pub fn awake() -> bool {
    AWAKE.load(Ordering::Acquire) != 0
}

/// Whether our icon can go on the phone: the game asks for its picture as it is added, so one that comes in the running
/// game waits for that, up to 5 s.
pub fn icon_can_come() -> bool {
    LOGO.lock().unwrap_or_else(PoisonError::into_inner).is_some() || radio::clock() > AWAKE.load(Ordering::Acquire) + 5000
}

/// Who we are among the title's hooks: the add-on's folder.
const WHO: &str = "spotify";

static BASE: AtomicUsize = AtomicUsize::new(0);
/// The image's size, for telling its pointers from others.
pub const IMAGE: usize = 0xB00_0000;

/// An address of the title's image.
pub fn addr(rva: usize) -> usize {
    BASE.load(Ordering::Relaxed) + rva
}

fn in_image(at: usize) -> bool {
    let base = BASE.load(Ordering::Relaxed);
    (base..base + IMAGE).contains(&at)
}

/// Reads the title's memory where it may be gone: `None` if it is.
pub fn peek<T: Copy>(at: usize) -> Option<T> {
    use windows_sys::Win32::System::Diagnostics::Debug::ReadProcessMemory;
    use windows_sys::Win32::System::Threading::GetCurrentProcess;
    if at < 0x1_0000 {
        return None;
    }
    let mut out = std::mem::MaybeUninit::<T>::uninit();
    let mut read = 0;
    // SAFETY: into our own value; the call fails where the source is not readable.
    let ok = unsafe { ReadProcessMemory(GetCurrentProcess(), at as *const _, out.as_mut_ptr().cast(), size_of::<T>(), &mut read) };
    // SAFETY: the types read are plain numbers and arrays of them; all bytes were written.
    (ok != 0 && read == size_of::<T>()).then(|| unsafe { out.assume_init() })
}

/// The zero-ended text at `at`, up to 256 bytes.
fn text_at(at: usize) -> Option<String> {
    let mut bytes = Vec::new();
    for i in 0..256 {
        match peek::<u8>(at + i)? {
            0 => break,
            b => bytes.push(b),
        }
    }
    String::from_utf8(bytes).ok()
}

/// What the hooks did since the start.
pub struct Counts {
    /// The wheel's row of our station, and how often chance would have put a radio on it.
    pub rows: AtomicU64,
    pub passed: AtomicU64,
    pub songs: AtomicU64,
    pub texts: AtomicU64,
    /// The logo's image, made for the wheel and for the phone.
    pub wheel_logos: AtomicU64,
    pub logos: AtomicU64,
    /// The wheel's name and picture of our station.
    pub names: AtomicU64,
    pub pictures: AtomicU64,
    /// Frames of the app; those whose picture the game no longer had; pictures that came while the app closed.
    pub screens: AtomicU64,
    pub lost: AtomicU64,
    pub late: AtomicU64,
}

pub static COUNTS: Counts = Counts {
    rows: AtomicU64::new(0),
    passed: AtomicU64::new(0),
    songs: AtomicU64::new(0),
    texts: AtomicU64::new(0),
    wheel_logos: AtomicU64::new(0),
    logos: AtomicU64::new(0),
    names: AtomicU64::new(0),
    pictures: AtomicU64::new(0),
    screens: AtomicU64::new(0),
    lost: AtomicU64::new(0),
    late: AtomicU64::new(0),
};

pub fn count(c: &AtomicU64) {
    c.fetch_add(1, Ordering::Relaxed);
}

/// A function of the title's replaced by one of ours, which calls it at `.was`.
pub struct Detour {
    rva: usize,
    /// The first instructions: whole, 5 bytes or more.
    head: &'static [u8],
    /// Where in them an address relative to the next instruction stands.
    relative: &'static [usize],
    was: AtomicUsize,
}

impl Detour {
    pub const fn new(rva: usize, head: &'static [u8]) -> Detour {
        Detour::relative(rva, head, &[])
    }

    pub const fn relative(rva: usize, head: &'static [u8], relative: &'static [usize]) -> Detour {
        Detour { rva, head, relative, was: AtomicUsize::new(0) }
    }

    /// Where the title's function stands, and how it begins.
    #[cfg(test)]
    pub fn at(&self) -> usize {
        addr(self.rva)
    }
    #[cfg(test)]
    pub fn head(&self) -> &'static [u8] {
        self.head
    }

    pub fn was(&self) -> usize {
        self.was.load(Ordering::Relaxed)
    }

    /// # Safety
    /// The title is mapped and not running.
    unsafe fn fits(&self) -> bool {
        // SAFETY: mapped title code.
        unsafe { chain::fits(addr(self.rva), self.head) }
    }

    /// Hooks the function, in the row the add-ons share.
    ///
    /// # Safety
    /// The title is mapped and not running; `ours` has the function's signature.
    unsafe fn put(&self, ours: usize) -> Result<()> {
        // SAFETY: the caller's promise; the heads' relative operands are named.
        unsafe { chain::attach(addr(self.rva), self.head, self.relative, ours, &self.was, WHO) }.with_context(|| format!("at {:#x}", self.rva))
    }
}

/// The game is paused (a byte, as `larp-controls` reads it).
const PAUSED: usize = 0x744_6278;

pub fn paused() -> bool {
    peek::<u8>(addr(PAUSED)) == Some(1)
}

pub const PUSH8: &[u8] = &[0x41, 0x57, 0x41, 0x56, 0x41, 0x55, 0x41, 0x54, 0x56, 0x57, 0x55, 0x53];
const SONG: &[u8] = &[0x56, 0x48, 0x83, 0xEC, 0x50];
const EVENT: &[u8] = &[0x56, 0x57, 0x48, 0x83, 0xEC, 0x28];

/// The text ids of a vehicle's song: its artist, its title.
static ARTIST: Detour = Detour::new(0x4C0_BD00, SONG);
static TITLE: Detour = Detour::new(0x4C0_BBD0, SONG);
/// The text of an id.
pub static TEXT: Detour = Detour::new(0x375_80D0, PUSH8);
/// The UI's image of an icon's key.
static ICON: Detour = Detour::new(0x403_7A10, &[0x41, 0x56, 0x56, 0x57, 0x53, 0x48, 0x83, 0xEC, 0x58]);
/// Script commands: whether an event of a kind waits, and what it says.
static EVENT_PENDING: Detour = Detour::new(0x44C_C5C0, EVENT);
static EVENT_PEEK: Detour = Detour::new(0x44C_CBA0, EVENT);
/// The script command every script asks each frame: the player.
static PLAYER: Detour = Detour::new(0x450_4480, &[0x56, 0x57, 0x53, 0x48, 0x83, 0xEC, 0x30]);

/// Each hook with what it is for and ours in its place.
fn hooks() -> impl Iterator<Item = (&'static str, &'static Detour, usize)> {
    let own: [(&str, &Detour, usize); 7] = [
        ("the song's artist", &ARTIST, artist as *const () as usize),
        ("the song's title", &TITLE, title as *const () as usize),
        ("the texts", &TEXT, text as *const () as usize),
        ("the icons", &ICON, icon as *const () as usize),
        ("the phone's events", &EVENT_PENDING, event_pending as *const () as usize),
        ("the phone's event", &EVENT_PEEK, event_peek as *const () as usize),
        ("the scripts' frame", &PLAYER, script_player as *const () as usize),
    ];
    station::hooks().into_iter().chain(own)
}

/// Where the hooks go and what is called, and what stands there: for a made-up title.
#[cfg(test)]
pub fn heads() -> Vec<(usize, &'static [u8])> {
    hooks().map(|(_, d, _)| (d.rva, d.head)).chain(station::CALLED).collect()
}

/// Puts the hooks in.
///
/// # Safety
/// `base` is the title's image (build 1.0.2.1), mapped and not running yet.
pub unsafe fn install(base: usize) -> Result<()> {
    BASE.store(base, Ordering::Release);
    // SAFETY: the caller's promise.
    if let Some((what, hook, _)) = hooks().find(|(_, hook, _)| !unsafe { hook.fits() }) {
        bail!("{what}: other code at {:#x}", hook.rva);
    }
    // SAFETY: as above.
    if let Some((rva, _)) = station::CALLED.into_iter().find(|&(rva, head)| !unsafe { chain::fits(addr(rva), head) }) {
        bail!("a function the station needs: other code at {rva:#x}");
    }
    for (what, hook, ours) in hooks() {
        // SAFETY: the caller's promise; each of ours has its function's signature.
        unsafe { hook.put(ours) }.with_context(|| what.to_owned())?;
    }
    Ok(())
}

// ---- the names of the game's stations

/// `const char* text(u32 id, bool emptyIfMissing)`, with its own lock.
const TEXT_OF: usize = 0x10F_BF80;
/// The game's text asked for to see how it keeps one; 0: none.
static ASKED: AtomicU32 = AtomicU32::new(0);

/// Learns from the names of the game's stations how it keeps a text, once it has them; on a thread that runs scripts, once
/// a second.
pub fn learn() {
    static DONE: AtomicBool = AtomicBool::new(false);
    static TRIES: AtomicU32 = AtomicU32::new(0);
    if DONE.load(Ordering::Relaxed) {
        return;
    }
    let stations = station::all();
    if stations.is_empty() {
        return;
    }
    // SAFETY: the title's own text lookup by id.
    let of: extern "C" fn(u32, u8) -> usize = unsafe { std::mem::transmute(addr(TEXT_OF)) };
    for &(_, name, ..) in stations.iter().filter(|s| s.3 && s.1 != station::NAME) {
        if KIND.load(Ordering::Relaxed) != 0 {
            break;
        }
        ASKED.store(name, Ordering::Relaxed);
        of(name, 1);
        ASKED.store(0, Ordering::Relaxed);
    }
    let known = KIND.load(Ordering::Relaxed) != 0;
    if known || TRIES.fetch_add(1, Ordering::Relaxed) == 60 {
        DONE.store(true, Ordering::Relaxed);
        let list: Vec<_> = stations
            .iter()
            .filter(|s| s.3 || s.1 == station::NAME)
            .map(|&(number, name, order, _)| format!("{number}:{name:08x}:{order}:{}", text_at(of(name, 1)).unwrap_or_default()))
            .collect();
        tracing::info!("spotify: the game's {} stations, {} on the wheel or ours: {}", stations.len(), list.len(), list.join(", "));
        if !known {
            tracing::warn!("spotify: none of their names is kept as a plain text: the wheel shows no names of ours");
        }
    }
}

// ---- its texts

/// The text ids of the song's lines, artist and title: ours, joaat("LARP_SPOTIFY_ARTIST_1") and so on. The game builds a
/// line again when its id changes, so songs take the two pairs in turn.
pub const LINE_IDS: [[u32; 2]; 2] = [[0x54CC_5011, 0x520C_3C4B], [0xA94A_785C, 0x64BB_61A9]];
/// Our app's name on the phone: an id no text of the game's has.
pub const APP_NAME: u32 = 0x5C07_71F1;

const EMPTY_ANSWER: usize = 0xC3_F620;

/// A text as the title's lookup returns it. Never freed: the title may keep it.
#[repr(C)]
struct Text {
    kind: usize,
    text: *const u8,
    rest: [usize; 4],
}

/// The title's kind of text that holds its words plainly (its table of functions).
static KIND: AtomicUsize = AtomicUsize::new(0);
static SPOTIFY: AtomicPtr<Text> = AtomicPtr::new(std::ptr::null_mut());
static LINES: [AtomicPtr<Text>; 2] = [AtomicPtr::new(std::ptr::null_mut()), AtomicPtr::new(std::ptr::null_mut())];
/// The song whose texts these are; 0: none.
static LINES_OF: AtomicU32 = AtomicU32::new(0);
/// Which of the two pairs of ids they have, by turns; 0: none.
static LINES_IN: AtomicU32 = AtomicU32::new(0);

fn new_text(words: &str) -> *mut Text {
    // `~` begins a code in the game's texts.
    let mut words: String = words.chars().map(|c| if c == '~' { '-' } else { c }).filter(|c| !c.is_control()).collect();
    words.push('\0');
    let kind = KIND.load(Ordering::Relaxed);
    Box::into_raw(Box::new(Text { kind, text: Box::leak(words.into_bytes().into_boxed_slice()).as_ptr(), rest: [0; 4] }))
}

/// Where the words of a text are, as the title's callers ask it.
fn read_text(at: usize) -> Option<usize> {
    let read = peek::<usize>(peek::<usize>(at)? + 8).filter(|&f| in_image(f))?;
    let mut out = [0usize; 8];
    // SAFETY: the title's own two steps (`FUN_14375d280`): an empty answer, then the text's own
    // function, which fills it; the words are its last field.
    let ok = unsafe {
        let empty: extern "C" fn(*mut usize) -> usize = std::mem::transmute(addr(EMPTY_ANSWER));
        empty(out.as_mut_ptr());
        let f: extern "C" fn(usize, u32, *mut usize) -> u8 = std::mem::transmute(read);
        f(at, 0, out.as_mut_ptr())
    };
    (ok != 0).then_some(out[3])
}

/// Gives the game the texts of the song played now; from the paint thread.
fn set_song(song: u32, artist: &str, name: &str) {
    static TURN: AtomicU32 = AtomicU32::new(0);
    if KIND.load(Ordering::Relaxed) == 0 || LINES_OF.load(Ordering::Relaxed) == song {
        return;
    }
    if song != 0 {
        LINES[0].store(new_text(&artist.to_uppercase()), Ordering::Release);
        LINES[1].store(new_text(name), Ordering::Release);
        LINES_IN.store(1 + (TURN.fetch_add(1, Ordering::Relaxed) & 1), Ordering::Release);
    } else {
        LINES_IN.store(0, Ordering::Release);
    }
    LINES_OF.store(song, Ordering::Release);
}

/// The station a vehicle's radio plays, as the title's own two functions find it.
unsafe fn station_of(vehicle: *const [u64; 2]) -> usize {
    // SAFETY: the title's functions with the arguments its own code gives them there.
    unsafe {
        let mut handle = vehicle.read();
        if handle[0] == 0 {
            return 0;
        }
        let entity: extern "C" fn(*mut [u64; 2]) -> usize = std::mem::transmute(addr(0x35_0170));
        let object = entity(&mut handle);
        if object == 0 {
            return 0;
        }
        let other: extern "C" fn(usize) -> u8 = std::mem::transmute(addr(0x197_7810));
        if other(object) == 0 {
            let emitter: extern "C" fn(usize) -> usize = std::mem::transmute(addr(0x1BE_5130));
            match emitter(object) {
                0 => 0,
                e => ((e + 0x1C0) as *const usize).read(),
            }
        } else {
            let (mut out, mut whose) = ([0usize; 2], [0u64; 2]);
            let f: extern "C" fn(*mut [usize; 2], *mut [u64; 2]) = std::mem::transmute(addr(0x245_D1B0));
            f(&mut out, &mut whose);
            out[0]
        }
    }
}

unsafe fn song_text(vehicle: *const [u64; 2], hook: &Detour, which: usize) -> u32 {
    // SAFETY: the title's function with its own argument.
    unsafe {
        let was: extern "C" fn(*const [u64; 2]) -> u32 = std::mem::transmute(hook.was());
        let given = was(vehicle);
        if !awake() || KIND.load(Ordering::Relaxed) == 0 || !station::is(station_of(vehicle)) || station::has_the_games_song() {
            return given;
        }
        count(&COUNTS.songs);
        match LINES_IN.load(Ordering::Acquire) {
            0 => 0,
            pair => LINE_IDS[pair as usize - 1][which],
        }
    }
}

extern "C" fn artist(vehicle: *const [u64; 2]) -> u32 {
    // SAFETY: the title's own call.
    unsafe { song_text(vehicle, &ARTIST, 0) }
}

extern "C" fn title(vehicle: *const [u64; 2]) -> u32 {
    // SAFETY: as above.
    unsafe { song_text(vehicle, &TITLE, 1) }
}

/// `block` is the file of texts it is to be in, `whose` takes the one it was found in.
extern "C" fn text(block: *mut u64, id: u32, flag: u32, whose: u64) -> *mut Text {
    // SAFETY: the title's function with its own arguments, and once with another id.
    let was = |id: u32| unsafe {
        let was: extern "C" fn(*mut u64, u32, u32, u64) -> *mut Text = std::mem::transmute(TEXT.was());
        was(block, id, flag, whose)
    };
    let mut ours = std::ptr::null_mut();
    if id == APP_NAME || id == station::NAME {
        ours = SPOTIFY.load(Ordering::Acquire);
    } else if let Some(i) = LINE_IDS.as_flattened().iter().position(|&s| s == id)
        && LINES_IN.load(Ordering::Acquire) != 0
    {
        ours = LINES[i % 2].load(Ordering::Acquire);
    }
    if !ours.is_null() {
        count(&COUNTS.texts);
        // The wheel takes a station's name only from a file that is loaded (0x15047c0): ours goes as from that of
        // another station's.
        if id == station::NAME && station::other() != 0 && !was(station::other()).is_null() {
            count(&COUNTS.names);
        }
        return ours;
    }
    let found = was(id);
    if id != 0 && id == ASKED.load(Ordering::Relaxed) && !found.is_null() && KIND.load(Ordering::Relaxed) == 0 {
        // A station's name shows how the title keeps a plain text.
        let at = found as usize;
        if let (Some(kind), Some(words)) = (peek::<usize>(at), peek::<usize>(at + 8))
            && in_image(kind)
            && read_text(at) == Some(words)
            && text_at(words).is_some_and(|w| w.len() >= 2 && w.chars().all(|c| !c.is_control()))
        {
            KIND.store(kind, Ordering::Release);
            SPOTIFY.store(new_text("Spotify"), Ordering::Release);
            tracing::info!("spotify: texts are of kind {:#x}", kind - addr(0));
        }
    }
    found
}

/// For tests: the text of our name is there.
#[cfg(test)]
pub fn has_its_text() {
    SPOTIFY.store(new_text("Spotify"), Ordering::Release);
}

// ---- its picture

/// Spotify's logo: the app's icon on the phone and the station's picture on the wheel, whatever plays: a song's cover there
/// is hard to find among the stations' logos (the user, 2026-12-27).
static LOGO: Mutex<Option<Texture>> = Mutex::new(None);
/// The key of the phone's stand-in icon, which no app of the game's shows: ours has it.
pub const APP_ICON: u64 = 0x7F76_BAFA_77B6_7264;
/// The UI's image of a texture in a dictionary.
const IMAGE_OF: usize = 0x1A2_FED0;

pub fn set_logo(t: Option<Texture>) {
    *LOGO.lock().unwrap_or_else(PoisonError::into_inner) = t;
}

extern "C" fn icon(maker: *mut u8, about: *mut u8, key: u64, size: *mut f32) -> usize {
    let counter = if key == station::PICTURE { &COUNTS.wheel_logos } else { &COUNTS.logos };
    let ours = key == APP_ICON || key == station::PICTURE;
    let texture = LOGO.lock().unwrap_or_else(PoisonError::into_inner).filter(|_| ours);
    // SAFETY: the title's functions: the one hooked, and the one its own callers use for a
    // texture in a dictionary, with the same context and format.
    unsafe {
        if let Some(t) = texture {
            let of: extern "C" fn(usize, u32, u64, u32, *mut f32) -> usize = std::mem::transmute(addr(IMAGE_OF));
            let image = of(maker.add(0x18).cast::<usize>().read(), about.add(0x10).cast::<u32>().read(), t.key, t.hash, size);
            if image != 0 {
                count(counter);
                return image;
            }
        }
        let was: extern "C" fn(*mut u8, *mut u8, u64, *mut f32) -> usize = std::mem::transmute(ICON.was());
        was(maker, about, key, size)
    }
}

// ---- the phone's screen

/// Script commands: which screen what is drawn next goes on, and a picture of a dictionary on it
/// (its middle, its size, its turn, its colour, its corners in the picture).
const DRAW_ON: usize = 0x44C_3F40;
const DRAW_PICTURE: usize = 0x3C0_7B10;
/// What the scripts draw this frame and the last: 400 entries each, then how many are used; which
/// of the two is this frame's.
const DRAWN: usize = 0x92C_76F0;
const DRAWN_EACH: usize = 0x7D08;
const DRAWN_COUNT: usize = 32_000;
const DRAWN_ENTRY: usize = 0x50;
const DRAWN_SCREEN: usize = 0x20;
const THIS_FRAME: usize = 0xA21_0D10;
/// What an entry takes from the script that draws: its screen, its layer, and how it is aligned
/// (two letters, then an offset and a size).
const DRAWS_ON: usize = 0x9E2_4988;
const LAYER: usize = 0x6C2_4490;
const LAYER_USUAL: u32 = 4;
const ALIGN: usize = 0x92A_C990;
const ALIGN_USUAL: [u32; 5] = [u32::from_le_bytes(*b"II\0\0"), 0, 0, 0, 0];
/// The lock every script command holds; it may be taken again by its thread.
const COMMANDS: usize = 0xAAD_44E0;
const LOCK: usize = 0x4B40;
const UNLOCK: usize = 0x4D9_DAB0;

/// Our screen's number (0: none), its picture, and where the frame's list has it.
static SCREEN: AtomicU32 = AtomicU32::new(0);
static SCREEN_PICTURE: Mutex<Option<Texture>> = Mutex::new(None);
static SCREEN_AT: AtomicU32 = AtomicU32::new(u32::MAX);

pub fn set_screen(number: i32, picture: Option<Texture>) {
    *SCREEN_PICTURE.lock().unwrap_or_else(PoisonError::into_inner) = picture;
    SCREEN.store(if picture.is_some() { number.max(0) as u32 } else { 0 }, Ordering::Release);
}

/// The app's newest picture on its screen, if that has one; whether it was another before. The one it replaces is let go
/// soon after, and the game draws from the texture itself: an app that closed on the older one crashed it (run c4crash1).
pub fn follow_screen(new: Texture) -> bool {
    newer(&mut SCREEN_PICTURE.lock().unwrap_or_else(PoisonError::into_inner), new)
}

fn newer(shown: &mut Option<Texture>, new: Texture) -> bool {
    shown.as_mut().is_some_and(|was| std::mem::replace(was, new) != new)
}

/// Which of its two lists of drawings the game fills now: the other one with each frame.
pub fn this_frame() -> Option<u32> {
    peek(addr(THIS_FRAME))
}

/// Draws the app on its screen, once a frame as a script would: the game clears a screen each frame
/// and draws on it what the scripts asked for. On a thread that runs scripts.
pub fn draw_screen() {
    let screen = SCREEN.load(Ordering::Acquire);
    if screen == 0 {
        return;
    }
    let Some(picture) = SCREEN_PICTURE.try_lock().ok().and_then(|p| *p) else { return };
    let f = |x: f32| u64::from(x.to_bits());
    // SAFETY: the title's globals and commands under the lock its commands take; what the entry is
    // made from is put back before another script draws.
    unsafe {
        let lock: extern "C" fn(usize) = std::mem::transmute(addr(LOCK));
        let unlock: extern "C" fn(usize) = std::mem::transmute(addr(UNLOCK));
        lock(addr(COMMANDS));
        let list = addr(DRAWN) + (addr(THIS_FRAME) as *const u32).read() as usize % 2 * DRAWN_EACH;
        let used = || ((list + DRAWN_COUNT) as *const u32).read();
        let at = SCREEN_AT.load(Ordering::Relaxed);
        let there = at < used().min(400) && ((list + at as usize * DRAWN_ENTRY + DRAWN_SCREEN) as *const u32).read() == screen;
        if !there {
            let (draws_on, layer, align) = (addr(DRAWS_ON) as *const u32, addr(LAYER) as *mut u32, addr(ALIGN) as *mut [u32; 5]);
            let was = (draws_on.read(), layer.read(), align.read());
            layer.write(LAYER_USUAL);
            align.write(ALIGN_USUAL);
            command(DRAW_ON, &[u64::from(screen)]);
            let next = used();
            command(
                DRAW_PICTURE,
                &[picture.key, u64::from(picture.hash), f(0.5), f(0.5), f(1.0), f(1.0), 0, 255, 255, 255, 255, 0, 0, f(1.0), f(1.0)],
            );
            command(DRAW_ON, &[u64::from(was.0)]);
            layer.write(was.1);
            align.write(was.2);
            if used() > next {
                SCREEN_AT.store(next, Ordering::Relaxed);
                count(&COUNTS.screens);
            } else {
                static SAID: AtomicBool = AtomicBool::new(false);
                count(&COUNTS.lost);
                if !SAID.swap(true, Ordering::Relaxed) {
                    tracing::warn!("spotify: the game did not take the app's picture ({next} drawings this frame)");
                }
            }
        }
        unlock(addr(COMMANDS));
    }
}

// ---- the scripts

/// A script command's call: its arguments, its results, how many (below 0: it is asked its number).
#[repr(C)]
pub struct Call {
    pub args: *mut u64,
    pub results: *mut u64,
    pub count: i32,
    zero: i32,
}

type Command = extern "C" fn(*mut Call);

/// Runs one of the title's script commands, on a thread that runs scripts.
pub fn command(rva: usize, args: &[u64]) -> [u64; 4] {
    let (mut a, mut r) = ([0u64; 16], [0u64; 4]);
    a[..args.len()].copy_from_slice(args);
    let mut call = Call { args: a.as_mut_ptr(), results: r.as_mut_ptr(), count: args.len() as i32, zero: 0 };
    // SAFETY: a command of the title's in the form its scripts call it.
    unsafe {
        let f: Command = std::mem::transmute(addr(rva));
        f(&mut call);
    }
    r
}

/// The kind of event asked about; `None` when the command is only asked its number.
unsafe fn event_kind(call: *const Call) -> Option<u32> {
    // SAFETY: the title's own call.
    unsafe { ((*call).count >= 0).then(|| (*call).args.cast::<u32>().read()) }
}

extern "C" fn event_pending(call: *mut Call) {
    // SAFETY: the title's own call, handed on.
    unsafe {
        let kind = event_kind(call);
        let was: Command = std::mem::transmute(EVENT_PENDING.was());
        was(call);
        if !awake() {
            return;
        }
        if kind == Some(phone::EVENTS) {
            phone::home(0);
        }
    }
    phone::frame();
}

extern "C" fn event_peek(call: *mut Call) {
    // SAFETY: as above; the second argument is where the event goes, the result whether one was.
    unsafe {
        let kind = event_kind(call);
        let event = if kind.is_some() { (*call).args.add(1).read() } else { 0 };
        let was: Command = std::mem::transmute(EVENT_PEEK.was());
        was(call);
        if !awake() {
            return;
        }
        if kind == Some(phone::EVENTS) {
            phone::home(if (*call).results.read() as u8 == 1 { event as usize } else { 0 });
        }
    }
    phone::frame();
}

extern "C" fn script_player(call: *mut Call) {
    // SAFETY: the title's own call, handed on.
    unsafe {
        let was: Command = std::mem::transmute(PLAYER.was());
        was(call);
    }
    if awake() {
        station::look();
        phone::frame();
    }
}

/// What the game is to show of the music now, else how to get to it; from the paint thread.
pub fn follow(p: &player::Player) {
    use player::Link;
    /// In place of a song's number, where the lines tell something else.
    const TOLD: u32 = u32::MAX - 1;
    match (&p.link, &p.track) {
        (Link::Ready, Some(t)) => set_song(p.song, &t.artist, &t.title),
        (Link::Unpaired, _) => set_song(TOLD, "Not signed in", "Pick the game in your Spotify app"),
        (Link::Failed(_), _) => set_song(TOLD + 1, "Does not play now", "F10, Addons, Spotify says why"),
        (Link::NoKey, _) => set_song(TOLD - 1, "Not set up", "F10, Addons, Spotify says how"),
        _ => set_song(0, "", ""),
    }
}

#[cfg(test)]
mod tests {
    use larp_loader::callhook;

    use super::*;

    extern "C" fn three_more(x: u64) -> u64 {
        // SAFETY: the test's own function, at `was`.
        let was: extern "C" fn(u64) -> u64 = unsafe { std::mem::transmute(TEST.was()) };
        was(x) + 3
    }

    // lea rax, [rcx+rcx]; nop: whole instructions, 5 bytes; then ret.
    static TEST: Detour = Detour::new(0, &[0x48, 0x8D, 0x04, 0x09, 0x90]);

    #[test]
    fn a_detour_runs_ours_around_the_titles() {
        let code = [0x48, 0x8D, 0x04, 0x09, 0x90, 0xC3];
        let at = callhook::place(code.as_ptr() as usize, &code).unwrap();
        BASE.store(at, Ordering::Release);
        // SAFETY: code of ours on a page of ours, run on this thread.
        unsafe {
            let f: extern "C" fn(u64) -> u64 = std::mem::transmute(at);
            assert_eq!(f(5), 10);
            TEST.put(three_more as *const () as usize).unwrap();
            assert_eq!(f(5), 13);
            assert!(TEST.fits());
            static OTHER: Detour = Detour::new(0, &[0x90; 5]);
            assert!(!OTHER.fits() && OTHER.put(three_more as *const () as usize).is_err(), "other bytes are refused");
            assert_eq!(chain::undo(WHO), 1);
            assert_eq!(f(5), 10);
        }
    }

    /// Without a key: every call goes on to the title, the phone gets no turn, no station and no icon is ours.
    #[test]
    fn asleep_the_hooks_only_hand_on() {
        static ASKED: AtomicU32 = AtomicU32::new(0);
        extern "C" fn titles(_: *mut Call) {
            ASKED.fetch_add(1, Ordering::Relaxed);
        }
        let hooks: [(&Detour, Command); 3] = [(&EVENT_PENDING, event_pending), (&EVENT_PEEK, event_peek), (&PLAYER, script_player)];
        let mut words = [u64::from(phone::EVENTS), 0];
        let mut result = [0u64];
        let mut call = Call { args: words.as_mut_ptr(), results: result.as_mut_ptr(), count: 2, zero: 0 };
        for (hook, ours) in hooks {
            hook.was.store(titles as *const () as usize, Ordering::Relaxed);
            ours(&mut call);
        }
        assert_eq!((ASKED.load(Ordering::Relaxed), phone::had_a_turn()), (3, false));
        assert!(!awake() && !station::is(0) && station::all().is_empty());
        wake();
        assert!(!icon_can_come(), "its picture is not there, and 5 s have not gone by");
        script_player(&mut call);
        assert_eq!((ASKED.load(Ordering::Relaxed), phone::had_a_turn()), (4, true));
    }

    #[test]
    fn a_closing_app_shows_its_newest_picture() {
        let [old, new] = [1, 2].map(|key| Texture { key, hash: 7 });
        let mut shown = Some(old);
        assert!(newer(&mut shown, new) && shown == Some(new), "the older one is let go before the app has closed");
        assert!(!newer(&mut shown, new) && !newer(&mut None, new), "the same one; an app that was never shown");
    }

    #[test]
    fn a_text_has_no_codes_in_it() {
        let t = new_text("a~b\n");
        // SAFETY: just made, never freed.
        let words = unsafe { std::ffi::CStr::from_ptr((*t).text.cast()) };
        assert_eq!(words.to_str().unwrap(), "a-b");
    }
}
