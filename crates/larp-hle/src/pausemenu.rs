//! C3MENU3: two entries of ours in the title's own pause menu, under Settings: "LARP settings (F10)" opens our menu,
//! "Exit" ends the game after the title's own question. `docs/topics/ui.md` "The pause menu's two entries".
//!
//! The pause menu is data: which entries stand in the list, what each does, and which screen follows, in two files the
//! title reads when it wants the menu. Every such file comes to its parser as one block of memory ([`PARSE`]). When it is
//! one of the two, the parser gets our copy with the entries added ([`edit`]); if anything in it is not as expected, it
//! gets the title's own, and one WARN says what was different. No file is written.
//!
//! An entry that is chosen sends an event on a channel of our name, by the title's own means. The title has one function
//! that takes every event of the interface to the scripts ([`ROUTE`]); ours are answered there and go no further.

mod edit;
mod rbf;

use std::sync::atomic::{
    AtomicU8, AtomicUsize,
    Ordering::{AcqRel, Acquire},
};
use std::time::Duration;

use edit::Which;

/// `FUN_1409df920(parser, out, data, bytes, name, extra)`: the parser reads a file that lies in memory. It copies what it
/// keeps, and does not free `data`.
const PARSE: usize = 0x9d_f920;
/// push r14; push rsi; push rdi; push rbx
const PARSE_HEAD: [u8; 5] = [0x41, 0x56, 0x56, 0x57, 0x53];
/// `FUN_141b96760(router, channel, event)`: an event of the interface goes to the script that waits for its channel, or
/// into the row for it. Both the list's entries (`FUN_1422f8eb0`) and the flow (`FUN_1427dd320`) send through it.
const ROUTE: usize = 0x1b9_6760;
/// push r15; push r14; push r13
const ROUTE_HEAD: [u8; 6] = [0x41, 0x57, 0x41, 0x56, 0x41, 0x55];
/// An event says that something was chosen (`FUN_142a52a70`; an entry says as well when it gets and loses the focus).
const CHOSEN: u32 = 0xB841_988C;

/// How often the menu is looked for, and how many looks with it open make a file that never came a fault.
const LOOK: Duration = Duration::from_secs(5);
const LOOKS: u32 = 3;

type Parse = unsafe extern "system" fn(usize, usize, *const u8, i32, usize, usize);
type Route = unsafe extern "system" fn(usize, u32, *const Event) -> usize;

static PARSE_ON: AtomicUsize = AtomicUsize::new(0);
static ROUTE_ON: AtomicUsize = AtomicUsize::new(0);

/// What became of a file: it has not come yet, it has our entries, it is as the title has it.
const UNSEEN: u8 = 0;
const PATCHED: u8 = 1;
const LEFT: u8 = 2;
static FLOW: AtomicU8 = AtomicU8::new(UNSEEN);
static SCENE: AtomicU8 = AtomicU8::new(UNSEEN);

/// An event of the interface (`FUN_141b96570`), as far as it is read here.
#[repr(C)]
struct Event {
    kind: u32,
    index: u32,
    hash: u32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Entry {
    Settings,
    Exit,
}

/// The title's hash of a name (`FUN_144fc21d0`): joaat, of small letters.
const fn hash(name: &str) -> u32 {
    let (bytes, mut h, mut i) = (name.as_bytes(), 0u32, 0);
    while i < bytes.len() {
        h = h.wrapping_add(bytes[i].to_ascii_lowercase() as u32);
        h = h.wrapping_add(h << 10);
        h ^= h >> 6;
        i += 1;
    }
    h = h.wrapping_add(h << 3);
    h ^= h >> 11;
    h.wrapping_add(h << 15)
}

const CHANNEL: u32 = hash(edit::CHANNEL);

fn name(which: Which) -> (&'static str, &'static AtomicU8) {
    match which {
        Which::Flow => ("main_flow", &FLOW),
        Which::Scene => ("pause_menu_main", &SCENE),
    }
}

/// Our copy of a file that is one of the two, with a line the first time.
fn ours(data: &[u8]) -> Option<Vec<u8>> {
    let which = edit::which(data)?;
    let (name, state) = name(which);
    let flow = FLOW.load(Acquire);
    match edit::edit(which, data, flow == PATCHED) {
        Ok(new) => {
            if state.swap(PATCHED, AcqRel) != PATCHED {
                tracing::info!("pausemenu: {name} patched ({} bytes to {})", data.len(), new.len());
                if which == Which::Scene && flow == UNSEEN {
                    tracing::warn!("pausemenu: the list came before main_flow: it has no entry to exit");
                }
            }
            Some(new)
        }
        Err(e) => {
            if state.swap(LEFT, AcqRel) != LEFT {
                tracing::warn!("pausemenu: {name} left as the title has it: {e}");
            }
            None
        }
    }
}

unsafe extern "system" fn parse(parser: usize, out: usize, data: *const u8, bytes: i32, name: usize, extra: usize) {
    // SAFETY: `attach` stored the title's function (or the hook before ours).
    let title: Parse = unsafe { std::mem::transmute(PARSE_ON.load(Acquire)) };
    let new = match usize::try_from(bytes) {
        // SAFETY: the title's own block, of the length it names.
        Ok(n) if n > 4 && !data.is_null() => ours(unsafe { std::slice::from_raw_parts(data, n) }),
        _ => None,
    };
    let (data, bytes) = new.as_ref().map_or((data, bytes), |v| (v.as_ptr(), v.len() as i32));
    // SAFETY: the title's own call; our copy lives until it returns.
    unsafe { title(parser, out, data, bytes, name, extra) }
}

/// The entry an event on our channel is of.
fn entry(event: &Event) -> Option<Entry> {
    const SETTINGS: u32 = hash(edit::SETTINGS);
    const EXIT: u32 = hash(edit::EXIT);
    match (event.kind, event.hash) {
        (CHOSEN, SETTINGS) => Some(Entry::Settings),
        (CHOSEN, EXIT) => Some(Entry::Exit),
        _ => None,
    }
}

unsafe extern "system" fn route(router: usize, channel: u32, event: *const Event) -> usize {
    if channel == CHANNEL && !event.is_null() {
        // SAFETY: the title's own event, of 24 bytes.
        if let Some(entry) = entry(unsafe { &*event }) {
            tracing::info!("pausemenu: entry {entry:?} picked");
            act(entry);
        }
        // What the title says of an event that waits in the row.
        return 1;
    }
    // SAFETY: `attach` stored the title's function (or the hook before ours); the title's own call.
    unsafe {
        let title: Route = std::mem::transmute(ROUTE_ON.load(Acquire));
        title(router, channel, event)
    }
}

/// What an entry does. The pause menu stays as it is under ours, and gets no input until that closes.
fn act(entry: Entry) {
    match entry {
        Entry::Settings => crate::settings::open_menu(),
        Entry::Exit => crate::settings::exit_game(),
    }
}

/// Ends when both files have come. A file that has not, with the menu open for a while, is one WARN: before the menu is
/// opened the title need not have read either.
fn watch(base: usize) {
    let mut open = 0;
    while [&FLOW, &SCENE].iter().any(|s| s.load(Acquire) == UNSEEN) {
        std::thread::sleep(LOOK);
        open += u32::from(larp_controls::pause_menu_open(base));
        if open == LOOKS {
            for which in [Which::Flow, Which::Scene] {
                let (name, state) = name(which);
                if state.load(Acquire) == UNSEEN {
                    tracing::warn!("pausemenu: the pause menu is open and {name} was never seen: no entries of ours");
                }
            }
            return;
        }
    }
}

/// Before the title runs. `LARP_PAUSE_MENU=0`: the pause menu as the title has it.
pub fn install(blake3_hex: &str, base: usize) {
    if std::env::var("LARP_PAUSE_MENU").is_ok_and(|v| v.trim() == "0") {
        tracing::info!("pausemenu: the title's own entries alone (LARP_PAUSE_MENU=0)");
        return;
    }
    if blake3_hex != crate::mouselook::BUILD {
        tracing::warn!("pausemenu: another build of the title: no entries of ours");
        return;
    }
    larp_gpu::overlay::stats::beside(|| larp_controls::in_pause_menu() || larp_fpv::input::wants_pointer());
    // The event's first: without it an entry would do nothing.
    let hooks: [(usize, &[u8], usize, &AtomicUsize); 2] = [
        (ROUTE, &ROUTE_HEAD, route as *const () as usize, &ROUTE_ON),
        (PARSE, &PARSE_HEAD, parse as *const () as usize, &PARSE_ON),
    ];
    for (at, head, hook, on) in hooks {
        // SAFETY: whole instructions that nothing jumps to, compared before they are written over; the hooks have the
        // functions' signatures and live as long as the process; no title code runs yet.
        if let Err(e) = unsafe { larp_loader::chain::attach(base + at, head, &[], hook, on, "pausemenu") } {
            tracing::warn!("pausemenu: title+{at:#x}: {e}: no entries of ours");
            return;
        }
    }
    if let Err(e) = std::thread::Builder::new().name("larp pause menu".into()).spawn(move || watch(base)) {
        tracing::warn!("pausemenu: no thread to look whether the files came: {e}");
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::Ordering::Release;

    use super::*;

    #[test]
    fn names_hash_as_the_titles_do() {
        // From the title's code and data: the event `ITEM_SELECTED`, the menu's own channel.
        assert_eq!((hash("ITEM_SELECTED"), hash("PAUSE_MENU")), (CHOSEN, 0x01C4_6AD2));
        assert_ne!(CHANNEL, hash("PAUSE_MENU"));
    }

    #[test]
    fn an_event_is_an_entry_only_when_it_was_chosen() {
        let event = |kind, name| Event { kind, index: 0, hash: hash(name) };
        assert_eq!(entry(&event(CHOSEN, edit::SETTINGS)), Some(Entry::Settings));
        assert_eq!(entry(&event(CHOSEN, edit::EXIT)), Some(Entry::Exit));
        assert_eq!(entry(&event(CHOSEN, "BACK")), None);
        assert_eq!(entry(&event(0xDA4D_50F6, edit::EXIT)), None);
    }

    extern "system" fn the_title(router: usize, _: u32, _: *const Event) -> usize {
        router + 2
    }

    #[test]
    fn our_channel_goes_no_further_and_every_other_does() {
        ROUTE_ON.store(the_title as *const () as usize, Release);
        let e = Event { kind: CHOSEN, index: 0, hash: hash("BACK") };
        // SAFETY: the function above, and an event of the test's.
        unsafe {
            assert_eq!(route(40, CHANNEL, &e), 1);
            assert_eq!(route(40, hash("PAUSE_MENU"), &e), 42);
        }
    }

    extern "system" fn the_parser(_: usize, out: usize, data: *const u8, bytes: i32, _: usize, _: usize) {
        // SAFETY: the test's own numbers.
        unsafe { *(out as *mut (usize, i32)) = (data as usize, bytes) };
    }

    #[test]
    fn a_file_that_is_not_the_menus_goes_on_untouched() {
        PARSE_ON.store(the_parser as *const () as usize, Release);
        for data in [&b"PSIN and more"[..], b"RBF0 and more", b"RB"] {
            let mut got = (0usize, 0i32);
            // SAFETY: the function above.
            unsafe { parse(0, &raw mut got as usize, data.as_ptr(), data.len() as i32, 0, 0) };
            assert_eq!(got, (data.as_ptr() as usize, data.len() as i32));
        }
    }
}
