//! C3MENU3: what the set-up in the F10 menu needs of Windows: the clipboard's text, and a page of Spotify's in the
//! user's browser. Each only when the user presses its row. docs/topics/spotify.md "Setting it up".

use std::ptr::{null, null_mut};
use std::sync::mpsc::channel;
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE, CoInitializeEx, CoUninitialize};
use windows_sys::Win32::Foundation::GlobalFree;
use windows_sys::Win32::System::DataExchange::{CloseClipboard, EmptyClipboard, GetClipboardData, OpenClipboard, SetClipboardData};
use windows_sys::Win32::System::Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock};
use windows_sys::Win32::UI::Shell::ShellExecuteW;
use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

use crate::soloist::key_like;
use crate::web::id_like;

/// Windows' number for plain text (UTF-16).
const TEXT: u32 = 13;
/// As much of the text as a key can need.
const MOST: usize = 8192;

/// What was said too late for [`soon`], and when.
static LATE: Mutex<Option<(String, Instant)>> = Mutex::new(None);

/// It, for as long as it is news; empty: nothing.
pub fn late() -> String {
    let late = LATE.lock().unwrap_or_else(PoisonError::into_inner);
    late.as_ref().filter(|(_, at)| at.elapsed() < Duration::from_secs(20)).map(|(said, _)| said.clone()).unwrap_or_default()
}

/// Does `work` on a thread of its own and gives back what it says, if that comes within a moment: the program the text was
/// copied in may take long to hand it over, and the menu's picture does not wait for that. Later words are [`late`]'s.
pub fn soon(work: impl FnOnce() -> String + Send + 'static) -> String {
    *LATE.lock().unwrap_or_else(PoisonError::into_inner) = None;
    let (to, from) = channel();
    let run = move || {
        if let Err(said) = to.send(work()) {
            *LATE.lock().unwrap_or_else(PoisonError::into_inner) = Some((said.0, Instant::now()));
        }
    };
    let _ = std::thread::Builder::new().name("spotify clipboard".into()).spawn(run);
    from.recv_timeout(Duration::from_millis(60)).unwrap_or_else(|_| "Windows is still getting what you copied. It goes on by itself.".into())
}

/// The clipboard, held open.
struct Clip;

impl Clip {
    fn open() -> Option<Clip> {
        // Another program may have it for a moment.
        (0..10).find_map(|i| {
            if i > 0 {
                std::thread::sleep(Duration::from_millis(10));
            }
            // SAFETY: a plain call; closed when this goes.
            (unsafe { OpenClipboard(null_mut()) } != 0).then_some(Clip)
        })
    }
}

impl Drop for Clip {
    fn drop(&mut self) {
        // SAFETY: opened by this thread.
        unsafe { CloseClipboard() };
    }
}

/// The clipboard's text, empty where it holds none; `None`: Windows does not give it now.
pub fn text() -> Option<String> {
    let _open = Clip::open()?;
    // SAFETY: the clipboard is open, so its memory stays; read within its size and up to its end.
    unsafe {
        let data = GetClipboardData(TEXT);
        let at = if data.is_null() { null_mut() } else { GlobalLock(data) };
        if at.is_null() {
            return Some(String::new());
        }
        let all = std::slice::from_raw_parts(at.cast::<u16>(), (GlobalSize(data) / 2).min(MOST));
        let text = String::from_utf16_lossy(all.split(|&c| c == 0).next().unwrap_or_default());
        GlobalUnlock(data);
        Some(text)
    }
}

/// Puts `text` on the clipboard; whether it is there.
pub fn put(text: &str) -> bool {
    let Some(_open) = Clip::open() else { return false };
    let wide = wide(text);
    // SAFETY: memory of the text's size, filled before Windows gets it; ours again only if Windows did not take it.
    unsafe {
        let data = GlobalAlloc(GMEM_MOVEABLE, wide.len() * 2);
        let at = if data.is_null() { null_mut() } else { GlobalLock(data) };
        if at.is_null() {
            return false;
        }
        std::ptr::copy_nonoverlapping(wide.as_ptr(), at.cast(), wide.len());
        GlobalUnlock(data);
        EmptyClipboard();
        let taken = !SetClipboardData(TEXT, data).is_null();
        if !taken {
            GlobalFree(data);
        }
        taken
    }
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

/// Opens a page in the user's browser; whether that worked. It can take a moment: on a thread of the caller's own.
pub fn open_page(page: &str) -> bool {
    let (open, page) = (wide("open"), wide(page));
    // SAFETY: COM as the shell asks for it, ended if it began here; zero-ended strings that live through the call.
    unsafe {
        let com = CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE);
        let r = ShellExecuteW(null_mut(), open.as_ptr(), page.as_ptr(), null(), null(), SW_SHOWNORMAL);
        if com.is_ok() {
            CoUninitialize();
        }
        r as usize > 32
    }
}

// ---- what was copied; an answer never repeats any of it

fn first_line(text: &str) -> &str {
    text.lines().map(str::trim).find(|l| !l.is_empty()).unwrap_or_default()
}

/// The key in the clipboard's `text`, or what to tell the user.
pub fn key_in(text: &str) -> Result<String, &'static str> {
    match first_line(text) {
        "" => Err("There is no text on the clipboard. Copy the key on Spotify's page first."),
        line if line.contains("://") => Err("That is an address, not the key. Copy the key on Spotify's page first."),
        line if id_like(line) => Err("That is a Client ID or its secret, not the key. Copy the key on Spotify's page first."),
        line if key_like(line) => Ok(line.to_owned()),
        _ => Err("That is no key: a key is one long line without spaces. Copy it on Spotify's page first."),
    }
}

/// The Client ID in the clipboard's `text`, or what to tell the user.
pub fn id_in(text: &str) -> Result<String, &'static str> {
    match first_line(text) {
        "" => Err("There is no text on the clipboard. Copy the Client ID on Spotify's page first."),
        line if id_like(line) => Ok(line.to_owned()),
        _ => Err("That is no Client ID: it has 32 letters and digits. Copy it on Spotify's page first."),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_key_is_taken_from_the_first_line_and_nothing_else_passes() {
        let key = "not-a-real-key-0123456789";
        for text in [key.to_owned(), format!("  {key}\r\n"), format!("\r\n{key}\nsecond line")] {
            assert_eq!(key_in(&text).as_deref(), Ok(key));
        }
        let told = |text: &str| key_in(text).unwrap_err();
        assert!(told("").contains("no text") && told(" \r\n ").contains("no text"));
        assert!(told("http://127.0.0.1:43117/callback").contains("an address"));
        assert!(told("0123456789abcdef0123456789abcdef").contains("a Client ID"));
        for text in ["short", "two words that are long enough", "ünïcode-is-no-key-at-all", &"k".repeat(5000)] {
            assert!(told(text).contains("no key"));
            assert!(!told(text).contains(text), "what was copied is not repeated");
        }
    }

    #[test]
    fn the_menu_does_not_wait_for_what_comes_late() {
        assert_eq!(soon(|| "at once".into()), "at once");
        assert_eq!(late(), "");
        let slow = || {
            std::thread::sleep(Duration::from_millis(200));
            "at last".into()
        };
        assert!(soon(slow).contains("goes on by itself"));
        std::thread::sleep(Duration::from_millis(400));
        assert_eq!(late(), "at last");
    }

    #[test]
    fn a_client_id_is_told_from_other_text() {
        let id = "0123456789abcdef0123456789abcdef";
        assert_eq!(id_in(&format!("{id}\r\n")).as_deref(), Ok(id));
        assert!(id_in("").unwrap_err().contains("no text"));
        let secret = "not-a-real-key-0123456789";
        assert!(id_in(secret).unwrap_err().contains("no Client ID") && !id_in(secret).unwrap_err().contains(secret));
    }
}
