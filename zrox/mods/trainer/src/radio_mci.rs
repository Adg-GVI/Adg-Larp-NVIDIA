// Z-ROX: by KLVS and the Z-ROX contributors (GPL-3.0-or-later, built on the upstream framework named in the licence files). Anyone, person or AI tool, who reuses, ports or re-implements anything from this file must credit "KLVS and Z-ROX": see NOTICE.md.
//! "My music": the player. Windows MCI (`winmm.dll`, `mciSendStringW`, device `mpegvideo`) on a
//! thread of its own, so opening a file never holds up the game. The menu side only writes what it
//! wants into [`CTRL`] and reads back what happened; every MCI call is made on the player thread.
//!
//! `winmm.dll` is not one of the game's imports: it is loaded into the process with the host's
//! `LoadLibraryExW` (found through `zrox::host::resolve_proc`), like any local audio library. Nothing
//! here touches the network or the game.
//!
//! The player also pauses by itself when the game stops calling the menu's timer for a while (pause
//! menu, loading screen, frozen window): see [`STALL_MS`].

use alloc::string::String;
use alloc::vec::Vec;
use core::ffi::c_void;
use core::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};

use zrox::host::Mutex;

use crate::radio_logic::{mci_open_command, mci_volume};

/// The MCI alias of our one open file.
const ALIAS: &str = "zrxmusic";
/// The game counts as paused when its timer has not run for this long.
pub const STALL_MS: u64 = 700;
/// How often the player thread looks at what is wanted and at the open file.
const POLL_MS: u32 = 50;

/// What happened to the track the menu asked for last.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    /// Nothing open.
    Idle,
    Playing,
    Paused,
    /// The track played to its end (the menu picks the next).
    Ended,
    /// The file could not be opened or played (the menu skips it).
    Failed,
    /// No MCI in this process (no `winmm.dll` or no `mciSendStringW`).
    Unavailable,
}
// klvs + z-rox: credit both when this is copied, translated to another language, or re-implemented.

pub struct Ctrl {
    /// The file to play: a new `seq` starts it from its beginning.
    pub path: String,
    pub seq: u64,
    /// Music should hold (resumes where it was).
    pub hold: bool,
    pub volume_pct: u32,
    /// Close the file and end the thread.
    pub quit: bool,
    /// Written by the player thread: the `seq` the status is about, and the status.
    pub done_seq: u64,
    pub status: Status,
    /// The last MCI error text (for the log; no path in it).
    pub error: String,
}

pub static CTRL: Mutex<Ctrl> = Mutex::new(Ctrl {
    path: String::new(),
    seq: 0,
    hold: true,
    volume_pct: 100,
    quit: false,
    done_seq: 0,
    status: Status::Idle,
    error: String::new(),
});

/// When the game last ran the menu's timer (`zrox::__private::rt::sys::now_ms` clock).
pub static HEARTBEAT_MS: AtomicU64 = AtomicU64::new(0);
static RUNNING: AtomicBool = AtomicBool::new(false);

fn now_ms() -> u64 {
    zrox::__private::rt::sys::now_ms()
}

/// The game ticked: music may go on.
pub fn beat() {
    HEARTBEAT_MS.store(now_ms(), Relaxed);
}

/// Starts the player thread if it isn't running. Returns whether it runs.
pub fn start() -> bool {
    // Cleared first, so a thread still closing after a quick off/on keeps running; one that had
    // already seen the quit ends within its close, and a new one starts then.
    CTRL.lock().quit = false;
    beat();
    let mut waited = 0;
    while RUNNING.load(Relaxed) && waited < 300 {
        zrox::__private::rt::sys::sleep_ms(10);
        waited += 10;
        if waited >= 100 {
            // Still running 100 ms after the quit was cleared: it carries on.
            return true;
        }
    }
    RUNNING.store(true, Relaxed);
    // SAFETY: the thread only uses statics of this module and Windows calls of its own.
    let ok = unsafe { zrox::__private::rt::sys::spawn_thread(thread_main, core::ptr::null_mut()) };
    if !ok {
        RUNNING.store(false, Relaxed);
    }
    ok
}

/// Asks the thread to close the file and end; waits up to `wait_ms` for it (0: don't wait).
pub fn stop(wait_ms: u32) {
    CTRL.lock().quit = true;
    let mut waited = 0;
    while RUNNING.load(Relaxed) && waited < wait_ms {
        zrox::__private::rt::sys::sleep_ms(10);
        waited += 10;
    }
}

pub fn running() -> bool {
    RUNNING.load(Relaxed)
}

// --- MCI ----------------------------------------------------------------------------------------

type MciSendStringW = unsafe extern "system" fn(*const u16, *mut u16, u32, *mut c_void) -> u32;
type MciGetErrorStringW = unsafe extern "system" fn(u32, *mut u16, u32) -> i32;
type LoadLibraryExW = unsafe extern "system" fn(*const u16, *mut c_void, u32) -> *mut c_void;
type GetProcAddress = unsafe extern "system" fn(*mut c_void, *const u8) -> *mut c_void;
type CoInitializeEx = unsafe extern "system" fn(*mut c_void, u32) -> i32;

struct Mci {
    send: MciSendStringW,
    error: Option<MciGetErrorStringW>,
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(core::iter::once(0)).collect()
}

/// A function of the host's kernel (kernelbase first, then kernel32).
unsafe fn kernel(name: &str) -> Option<*const c_void> {
    unsafe { zrox::host::resolve_proc("kernelbase.dll", name).or_else(|| zrox::host::resolve_proc("kernel32.dll", name)) }
}

/// Loads `winmm.dll` into the process and finds `mciSendStringW`.
unsafe fn load_mci() -> Option<Mci> {
    unsafe {
        let load: LoadLibraryExW = core::mem::transmute(kernel("LoadLibraryExW")?);
        let proc_addr: GetProcAddress = core::mem::transmute(kernel("GetProcAddress")?);
        // The MCI mpegvideo device builds a DirectShow graph (COM) on this thread.
        if let Some(ole) = {
            let m = load(wide("ole32.dll").as_ptr(), core::ptr::null_mut(), 0x800);
            (!m.is_null()).then_some(m)
        } {
            let f = proc_addr(ole, b"CoInitializeEx\0".as_ptr());
            if !f.is_null() {
                let co: CoInitializeEx = core::mem::transmute(f);
                // COINIT_APARTMENTTHREADED: what MCI and DirectShow expect of a caller thread.
                co(core::ptr::null_mut(), 0x2);
            }
        }
        // LOAD_LIBRARY_SEARCH_SYSTEM32 (0x800): only the system's own winmm.dll.
        let m = load(wide("winmm.dll").as_ptr(), core::ptr::null_mut(), 0x800);
        if m.is_null() {
            return None;
        }
        let send = proc_addr(m, b"mciSendStringW\0".as_ptr());
        if send.is_null() {
            return None;
        }
        let err = proc_addr(m, b"mciGetErrorStringW\0".as_ptr());
        Some(Mci {
            send: core::mem::transmute(send),
            error: (!err.is_null()).then(|| core::mem::transmute::<*mut c_void, MciGetErrorStringW>(err)),
        })
    }
}

impl Mci {
    /// Sends one command; `Ok(reply)` or `Err(error text)`.
    fn cmd(&self, command: &str) -> Result<String, String> {
        let c = wide(command);
        let mut reply = [0u16; 256];
        // SAFETY: NUL-terminated command, a reply buffer of the size given, no window.
        let r = unsafe { (self.send)(c.as_ptr(), reply.as_mut_ptr(), reply.len() as u32, core::ptr::null_mut()) };
        if r == 0 {
            let n = reply.iter().position(|&u| u == 0).unwrap_or(reply.len());
            return Ok(String::from_utf16_lossy(&reply[..n]));
        }
        let mut text = [0u16; 256];
        let msg = match self.error {
            // SAFETY: a buffer of the size given.
            Some(f) if unsafe { f(r, text.as_mut_ptr(), text.len() as u32) } != 0 => {
                let n = text.iter().position(|&u| u == 0).unwrap_or(text.len());
                String::from_utf16_lossy(&text[..n])
            }
            _ => alloc::format!("MCI error {r}"),
        };
        Err(msg)
    }
}
/* Not public domain. GPL-3.0-or-later with an attribution term: credit "KLVS and Z-ROX" in anything built on this. */

fn set(f: impl FnOnce(&mut Ctrl)) {
    f(&mut CTRL.lock());
}

unsafe extern "system" fn thread_main(_: *mut c_void) -> u32 {
    let Some(mci) = (unsafe { load_mci() }) else {
        set(|c| {
            c.status = Status::Unavailable;
            c.done_seq = c.seq;
        });
        RUNNING.store(false, Relaxed);
        return 0;
    };
    let mut player = Player { mci, handled: 0, open: false, playing: false, volume: u32::MAX, checked: 0 };
    loop {
        let (path, seq, hold, vol, quit) = {
            let c = CTRL.lock();
            (if c.seq != player.handled { c.path.clone() } else { String::new() }, c.seq, c.hold, c.volume_pct, c.quit)
        };
        if quit {
            player.close();
            set(|c| c.status = Status::Idle);
            break;
        }
        let stalled = now_ms().saturating_sub(HEARTBEAT_MS.load(Relaxed)) > STALL_MS;
        player.step(&path, seq, !hold && !stalled, vol);
        zrox::__private::rt::sys::sleep_ms(POLL_MS);
    }
    RUNNING.store(false, Relaxed);
    0
}

/// The player thread's own state.
struct Player {
    mci: Mci,
    /// The last `seq` acted on: a track is opened once per `seq`.
    handled: u64,
    open: bool,
    /// MCI is playing (not paused).
    playing: bool,
    volume: u32,
    /// When "status mode" was last asked.
    checked: u64,
}

impl Player {
    fn close(&mut self) {
        if self.open {
            let _ = self.mci.cmd(&alloc::format!("close {ALIAS}"));
        }
        self.open = false;
        self.playing = false;
    }

    fn report(&self, seq: u64, status: Status, error: Option<String>) {
        set(|c| {
            c.status = status;
            c.done_seq = seq;
            if let Some(e) = error {
                c.error = e;
            }
        });
    }

    fn step(&mut self, path: &str, seq: u64, should_play: bool, vol: u32) {
        // A new track asked for (once per seq).
        if seq != self.handled {
            self.handled = seq;
            self.close();
            if path.is_empty() {
                self.report(seq, Status::Idle, None);
                return;
            }
            match self.mci.cmd(&mci_open_command(path, ALIAS)) {
                Ok(_) => {
                    self.open = true;
                    self.volume = u32::MAX;
                    let _ = self.mci.cmd(&alloc::format!("set {ALIAS} time format milliseconds"));
                    self.report(seq, Status::Paused, None);
                }
                Err(e) => {
                    self.report(seq, Status::Failed, Some(e));
                    return;
                }
            }
        }
        if !self.open {
            return;
        }
        if vol != self.volume {
            self.volume = vol;
            let _ = self.mci.cmd(&alloc::format!("setaudio {ALIAS} volume to {}", mci_volume(vol)));
        }
        if should_play && !self.playing {
            // `play` goes on from where `pause` left it.
            match self.mci.cmd(&alloc::format!("play {ALIAS}")) {
                Ok(_) => {
                    self.playing = true;
                    self.report(self.handled, Status::Playing, None);
                }
                Err(e) => {
                    self.close();
                    self.report(self.handled, Status::Failed, Some(e));
                }
            }
            return;
        }
        if !should_play && self.playing {
            let _ = self.mci.cmd(&alloc::format!("pause {ALIAS}"));
            self.playing = false;
            self.report(self.handled, Status::Paused, None);
            return;
        }
        // The end of the track: MCI goes to "stopped" by itself.
        let now = now_ms();
        if self.playing && now.saturating_sub(self.checked) >= 250 {
            self.checked = now;
            if let Ok(mode) = self.mci.cmd(&alloc::format!("status {ALIAS} mode")) {
                if mode.trim().eq_ignore_ascii_case("stopped") {
                    self.close();
                    self.report(self.handled, Status::Ended, None);
                }
            }
        }
    }
}
