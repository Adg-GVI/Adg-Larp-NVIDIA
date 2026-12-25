//! The title's code Spotify goes into (build 1.0.2.1): the station's sound, its texts and picture,
//! the phone's screen and events. Each hook compares the bytes first and leaves the title as it
//! is where they differ. What was found where: docs/topics/spotify.md "In the title".

use std::sync::atomic::{AtomicBool, AtomicPtr, AtomicU32, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Mutex, PoisonError};

use anyhow::{Context, Result, bail};
use larp_loader::callhook;

use crate::tex::Texture;
use crate::{phone, player, radio};

static BASE: AtomicUsize = AtomicUsize::new(0);
/// The image's size, for telling its pointers from others.
const IMAGE: usize = 0xB00_0000;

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
    pub silenced: AtomicU64,
    pub voices: AtomicU64,
    pub songs: AtomicU64,
    pub texts: AtomicU64,
    pub covers: AtomicU64,
    pub logos: AtomicU64,
    pub screens: AtomicU64,
}

pub static COUNTS: Counts = Counts {
    silenced: AtomicU64::new(0),
    voices: AtomicU64::new(0),
    songs: AtomicU64::new(0),
    texts: AtomicU64::new(0),
    covers: AtomicU64::new(0),
    logos: AtomicU64::new(0),
    screens: AtomicU64::new(0),
};

fn count(c: &AtomicU64) {
    c.fetch_add(1, Ordering::Relaxed);
}

/// A function of the title's replaced by one of ours, which calls it at `.was`.
struct Detour {
    rva: usize,
    /// The first instructions: whole, none relative, 5 bytes or more.
    head: &'static [u8],
    was: AtomicUsize,
}

impl Detour {
    const fn new(rva: usize, head: &'static [u8]) -> Detour {
        Detour { rva, head, was: AtomicUsize::new(0) }
    }

    fn was(&self) -> usize {
        self.was.load(Ordering::Relaxed)
    }

    /// # Safety
    /// The title is mapped and not running; `ours` has the function's signature.
    unsafe fn put(&self, ours: usize) -> Result<()> {
        let entry = addr(self.rva);
        // SAFETY: mapped title code.
        let found = unsafe { std::slice::from_raw_parts(entry as *const u8, self.head.len()) };
        if found != self.head {
            bail!("bytes at {:#x} are {found:02x?}", self.rva);
        }
        let jump_to = |to: usize| {
            let mut c = vec![0xFF, 0x25, 0, 0, 0, 0]; // jmp [rip]
            c.extend((to as u64).to_le_bytes());
            c
        };
        let mut rest = self.head.to_vec();
        rest.extend(jump_to(entry + self.head.len()));
        let was = callhook::place(entry, &rest)?;
        let step = callhook::place(entry, &jump_to(ours))?;
        self.was.store(was, Ordering::Release);
        let mut jump = vec![0xE9];
        jump.extend(callhook::rel32(entry + 5, step)?);
        jump.resize(self.head.len(), 0x90);
        // SAFETY: the bytes just compared; no title code runs yet.
        unsafe { callhook::write_code(entry, &jump) }
    }
}

const PUSH8_BP: &[u8] = &[0x55, 0x41, 0x57, 0x41, 0x56, 0x41, 0x55, 0x41, 0x54, 0x56, 0x57, 0x53];
const PUSH8: &[u8] = &[0x41, 0x57, 0x41, 0x56, 0x41, 0x55, 0x41, 0x54, 0x56, 0x57, 0x55, 0x53];
const SONG: &[u8] = &[0x56, 0x48, 0x83, 0xEC, 0x50];
const EVENT: &[u8] = &[0x56, 0x57, 0x48, 0x83, 0xEC, 0x28];

/// A wave player makes its next block of samples.
static BLOCK: Detour = Detour::new(0x3_4EB0, PUSH8_BP);
/// The mixer adds a voice.
static VOICE: Detour = Detour::new(0x4DC_C370, &[0x41, 0x56, 0x56, 0x57, 0x53, 0x48, 0x83, 0xEC, 0x38]);
/// The text ids of a vehicle's song: its artist, its title.
static ARTIST: Detour = Detour::new(0x4C0_BD00, SONG);
static TITLE: Detour = Detour::new(0x4C0_BBD0, SONG);
/// The text of an id.
static TEXT: Detour = Detour::new(0x375_80D0, PUSH8);
/// The UI's image of an icon's key.
static ICON: Detour = Detour::new(0x403_7A10, &[0x41, 0x56, 0x56, 0x57, 0x53, 0x48, 0x83, 0xEC, 0x58]);
/// Script commands: whether an event of a kind waits, and what it says.
static EVENT_PENDING: Detour = Detour::new(0x44C_C5C0, EVENT);
static EVENT_PEEK: Detour = Detour::new(0x44C_CBA0, EVENT);
/// The script command every script asks each frame: the player.
static PLAYER: Detour = Detour::new(0x450_4480, &[0x56, 0x57, 0x53, 0x48, 0x83, 0xEC, 0x30]);

/// Puts the hooks in.
///
/// # Safety
/// `base` is the title's image (build 1.0.2.1), mapped and not running yet.
pub unsafe fn install(base: usize) -> Result<()> {
    BASE.store(base, Ordering::Release);
    let hooks: [(&str, &Detour, usize); 9] = [
        ("the station's sound", &BLOCK, block as *const () as usize),
        ("the station's loudness", &VOICE, voice as *const () as usize),
        ("the song's artist", &ARTIST, artist as *const () as usize),
        ("the song's title", &TITLE, title as *const () as usize),
        ("the texts", &TEXT, text as *const () as usize),
        ("the icons", &ICON, icon as *const () as usize),
        ("the phone's events", &EVENT_PENDING, event_pending as *const () as usize),
        ("the phone's event", &EVENT_PEEK, event_peek as *const () as usize),
        ("the scripts' frame", &PLAYER, script_player as *const () as usize),
    ];
    for (what, hook, ours) in hooks {
        // SAFETY: the caller's promise; each of ours has its function's signature.
        unsafe { hook.put(ours) }.with_context(|| what.to_owned())?;
    }
    Ok(())
}

// ---- the station

/// The station that plays Spotify, once the game has its stations.
static SOUND: AtomicU32 = AtomicU32::new(u32::MAX);
static NAME: AtomicU32 = AtomicU32::new(0);
static NAME_TOO: AtomicU32 = AtomicU32::new(0);
static STATION_ICON: AtomicU64 = AtomicU64::new(0);
/// Spotify can play: until then the station is the game's.
static TAKEN: AtomicBool = AtomicBool::new(false);

const STATIONS: usize = 0xAB5_CDF8;
/// `const char* text(u32 id, bool emptyIfMissing)`, with its own lock.
const TEXT_OF: usize = 0x10F_BF80;

pub fn set_taken(on: bool) {
    if TAKEN.swap(on, Ordering::Relaxed) != on {
        tracing::info!("spotify: the station {}", if on { "plays Spotify" } else { "is the game's" });
    }
}

fn ours(sound: u16) -> bool {
    u32::from(sound) == SOUND.load(Ordering::Relaxed) && TAKEN.load(Ordering::Relaxed)
}

pub fn found_station() -> bool {
    SOUND.load(Ordering::Relaxed) != u32::MAX
}

/// Looks for the station called `name` among the game's; on a thread that runs scripts.
pub fn find_station(name: &str) {
    let Some(manager) = peek::<usize>(addr(STATIONS)).filter(|&m| m != 0) else { return };
    let count = peek::<u32>(manager + 0x840).unwrap_or(0).min(256) as usize;
    if count == 0 {
        return;
    }
    let text = |id: u32| {
        // SAFETY: the title's own text lookup by id.
        let f: extern "C" fn(u32, u8) -> usize = unsafe { std::mem::transmute(addr(TEXT_OF)) };
        text_at(f(id, 1)).unwrap_or_default()
    };
    // The list the wheel is made of: {name hash, text, icon key, ..} each 0x18 bytes.
    let ui = peek::<usize>(manager + 8).unwrap_or(0);
    let entries = peek::<u16>(manager + 0x10).unwrap_or(0).min(256) as usize;
    let mut list = Vec::new();
    for i in 0..count {
        let Some(station) = peek::<usize>(manager + 0x40 + 8 * i).filter(|&s| s != 0) else { continue };
        let Some(asset) = peek::<usize>(station + 0x360).filter(|&a| a != 0) else { continue };
        let (Some(sound), Some(hash), Some(wheel)) = (peek::<u16>(station + 8), peek::<u32>(asset + 8), peek::<u32>(asset + 0xC)) else {
            continue;
        };
        let entry = (0..entries)
            .filter_map(|e| peek::<[u32; 6]>(ui + 0x18 * e))
            .find(|e| e[0] == hash)
            .unwrap_or_default();
        let shown = [text(hash), text(entry[1])];
        let icon = u64::from(entry[2]) | u64::from(entry[3]) << 32;
        let is = shown.iter().any(|t| !t.is_empty() && t.to_lowercase().contains(&name.to_lowercase()));
        list.push(format!("{sound}:{hash:08x}:{wheel}:{}", shown[usize::from(shown[0].is_empty())]));
        if is && !found_station() {
            NAME.store(hash, Ordering::Relaxed);
            NAME_TOO.store(entry[1], Ordering::Relaxed);
            STATION_ICON.store(icon, Ordering::Relaxed);
            SOUND.store(u32::from(sound), Ordering::Relaxed);
            tracing::info!("spotify: the station is {shown:?}: sound {sound}, name {hash:08x} {:08x}, icon {icon:016x}", entry[1]);
            // Once more, now that it is known: `text` learns from it how texts are kept.
            text(hash);
            text(entry[1]);
        }
    }
    static SAID: AtomicBool = AtomicBool::new(false);
    let named = list.iter().any(|l| !l.ends_with(':'));
    if (found_station() || named) && !SAID.swap(true, Ordering::Relaxed) {
        tracing::info!("spotify: the game's {} stations: {}", list.len(), list.join(", "));
        if !found_station() {
            tracing::warn!("spotify: no station called {name}");
        }
    }
}

// ---- its sound

const PLAYER_KIND: usize = 0x65F_4E20;
const POOL: usize = 0xA92_3120;
/// The samples of a buffer of the mixer's pool; the wave player of a voice.
const SAMPLES: usize = 0x4D9_F6A0;
const SOURCE: usize = 0x4DA_95C0;

extern "C" fn block(player: *mut u8) -> u64 {
    // SAFETY: the title's function with its own argument, a live wave player.
    unsafe {
        let was: extern "C" fn(*mut u8) -> u64 = std::mem::transmute(BLOCK.was());
        let r = was(player);
        if r & 0xFF != 0 && ours(player.add(0x34).cast::<u16>().read()) && radio::is_players() {
            let samples: extern "C" fn(usize, u32) -> *mut f32 = std::mem::transmute(addr(SAMPLES));
            let pool = (addr(POOL) as *const usize).read();
            let pool = if pool == 0 { 0 } else { ((pool + 0x28) as *const usize).read() };
            let channels = usize::from(player.add(0x78).cast::<u16>().read()).min(8);
            for c in 0..channels {
                let id = player.add(8 + 2 * c).cast::<u16>().read();
                if id != 0xFFFF && pool != 0 {
                    let at = samples(pool, u32::from(id));
                    if !at.is_null() {
                        std::ptr::write_bytes(at, 0, 256);
                    }
                }
            }
            radio::heard();
            count(&COUNTS.silenced);
        }
        r
    }
}

extern "C" fn voice(voice: *mut u8) {
    // SAFETY: a live voice of the mixer's: its source's number, its routes and their volumes.
    unsafe {
        let source = voice.add(0x5F8).cast::<u16>().read();
        if source != 0xFFFF && SOUND.load(Ordering::Relaxed) != u32::MAX {
            let of: extern "C" fn(u32) -> *const u8 = std::mem::transmute(addr(SOURCE));
            let player = of(u32::from(source));
            if !player.is_null()
                && player.cast::<usize>().read() == addr(PLAYER_KIND)
                && ours(player.add(0x34).cast::<u16>().read())
                && radio::is_players()
            {
                let routes = (voice.add(0x234).cast::<u32>().read() as usize).min(16);
                let at = voice.add(0x240).cast::<*const u8>().read();
                let mut loud = 0.0f32;
                for r in 0..if at.is_null() { 0 } else { routes } {
                    let volumes = at.add(0x90 * r).cast::<[f32; 16]>().read_unaligned();
                    loud = volumes.iter().fold(loud, |a, &v| if v.is_finite() { a.max(v) } else { a });
                }
                radio::loudness(loud);
                count(&COUNTS.voices);
            }
        }
        let was: extern "C" fn(*mut u8) = std::mem::transmute(VOICE.was());
        was(voice);
    }
}

/// The radio the player listens to: one of their own that is on, else their vehicle's; 0: none.
/// Its station at `+0x1c0`, whether it is on at `+0x3d7` and, its function at `+0x68`, whether it
/// plays: what the title's own command asks (`0x58cbd30`).
const LISTENS_TO: usize = 0x4FD_4560;

/// Whether the player's radio is on our station; on a thread that runs scripts.
fn look_at_radio() {
    static LAST: AtomicU64 = AtomicU64::new(0);
    static SAID: AtomicU64 = AtomicU64::new(0);
    static SAW: AtomicU32 = AtomicU32::new(u32::MAX);
    let now = radio::clock();
    if !found_station() || now - LAST.swap(now, Ordering::Relaxed).min(now) < 5 {
        return;
    }
    let Some(manager) = peek::<usize>(addr(STATIONS)).filter(|&m| m != 0) else { return };
    // SAFETY: the title's functions as its own commands call them, on their thread; the radio is
    // read before the title can end it.
    let (on, plays, sound) = unsafe {
        let listens_to: extern "C" fn(usize) -> usize = std::mem::transmute(addr(LISTENS_TO));
        let radio = listens_to(manager);
        if radio == 0 {
            (false, false, 0xFFFF)
        } else {
            let on = ((radio + 0x3D7) as *const u8).read() != 0;
            let kind = (radio as *const usize).read();
            let plays: extern "C" fn(usize) -> u8 = std::mem::transmute(((kind + 0x68) as *const usize).read());
            let station = ((radio + 0x1C0) as *const usize).read();
            (on, on && plays(radio) != 0, if station == 0 { 0xFFFF } else { ((station + 8) as *const u16).read() })
        }
    };
    let saw = u32::from(on) << 17 | u32::from(plays) << 16 | u32::from(sound);
    if SAW.swap(saw, Ordering::Relaxed) != saw && SAID.fetch_add(1, Ordering::Relaxed) < 60 {
        tracing::info!("spotify: the player's radio: on {on}, plays {plays}, station's sound {sound}");
    }
    radio::set_tuned(plays && ours(sound));
}

// ---- its texts

/// The text ids of the station's two shows, artist and title each: no other station's. The game
/// builds a line again when its id changes, so songs take the pairs in turn.
const SHOWS: [[u32; 2]; 2] = [[0x65EF_30EE, 0xE43A_AB83], [0x7522_4C64, 0x4B90_7935]];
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

/// Gives the game the texts of the song played now.
pub fn set_song(song: u32, artist: &str, name: &str) {
    if KIND.load(Ordering::Relaxed) == 0 || LINES_OF.load(Ordering::Relaxed) == song {
        return;
    }
    if song != 0 {
        LINES[0].store(new_text(&artist.to_uppercase()), Ordering::Release);
        LINES[1].store(new_text(name), Ordering::Release);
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
        if !TAKEN.load(Ordering::Relaxed) || KIND.load(Ordering::Relaxed) == 0 {
            return given;
        }
        let station = station_of(vehicle);
        if station == 0 || !ours(((station + 8) as *const u16).read()) {
            return given;
        }
        count(&COUNTS.songs);
        match LINES_OF.load(Ordering::Acquire) {
            0 => 0,
            song => SHOWS[song as usize % 2][which],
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

extern "C" fn text(block: *mut u64, id: u32, flag: u32, extra: u64) -> *mut Text {
    let name = id != 0 && (id == NAME.load(Ordering::Relaxed) || id == NAME_TOO.load(Ordering::Relaxed));
    let mut ours = std::ptr::null_mut();
    if id == APP_NAME {
        ours = SPOTIFY.load(Ordering::Acquire);
    } else if TAKEN.load(Ordering::Relaxed) {
        if name {
            ours = SPOTIFY.load(Ordering::Acquire);
        } else if let Some(i) = SHOWS.iter().flatten().position(|&s| s == id)
            && LINES_OF.load(Ordering::Acquire) != 0
        {
            ours = LINES[i % 2].load(Ordering::Acquire);
        }
    }
    if !ours.is_null() {
        count(&COUNTS.texts);
        return ours;
    }
    // SAFETY: the title's function with its own arguments.
    let found = unsafe {
        let was: extern "C" fn(*mut u64, u32, u32, u64) -> *mut Text = std::mem::transmute(TEXT.was());
        was(block, id, flag, extra)
    };
    if name && !found.is_null() && KIND.load(Ordering::Relaxed) == 0 {
        // The station's own name shows how the title keeps a plain text.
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

// ---- its picture

/// Our textures the UI's icons are made from.
static COVER: Mutex<Option<Texture>> = Mutex::new(None);
static LOGO: Mutex<Option<Texture>> = Mutex::new(None);
/// The key of the phone's stand-in icon, which no app of the game's shows: ours has it.
pub const APP_ICON: u64 = 0x7F76_BAFA_77B6_7264;
/// The UI's image of a texture in a dictionary.
const IMAGE_OF: usize = 0x1A2_FED0;

pub fn set_cover(t: Option<Texture>) {
    *COVER.lock().unwrap_or_else(PoisonError::into_inner) = t;
}

pub fn set_logo(t: Option<Texture>) {
    *LOGO.lock().unwrap_or_else(PoisonError::into_inner) = t;
}

extern "C" fn icon(maker: *mut u8, about: *mut u8, key: u64, size: *mut f32) -> usize {
    let logo = || *LOGO.lock().unwrap_or_else(PoisonError::into_inner);
    let (texture, counter) = if key == APP_ICON {
        (logo(), &COUNTS.logos)
    } else if key != 0 && key == STATION_ICON.load(Ordering::Relaxed) && TAKEN.load(Ordering::Relaxed) {
        (COVER.lock().unwrap_or_else(PoisonError::into_inner).or_else(logo), &COUNTS.covers)
    } else {
        (None, &COUNTS.logos)
    };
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
    look_at_radio();
    phone::frame();
}

/// What the game is to show of the music now; from the paint thread.
pub fn follow(p: &player::Player) {
    set_taken(p.link == player::Link::Ready && found_station());
    match &p.track {
        Some(t) => set_song(p.song, &t.artist, &t.title),
        None => set_song(0, "", ""),
    }
}

#[cfg(test)]
mod tests {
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
            assert!(TEST.put(three_more as *const () as usize).is_err(), "other bytes are refused");
        }
    }

    #[test]
    fn a_text_has_no_codes_in_it() {
        let t = new_text("a~b\n");
        // SAFETY: just made, never freed.
        let words = unsafe { std::ffi::CStr::from_ptr((*t).text.cast()) };
        assert_eq!(words.to_str().unwrap(), "a-b");
    }
}
