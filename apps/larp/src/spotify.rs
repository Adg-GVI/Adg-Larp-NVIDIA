//! CGBJ C3SPOTIFY: `larp spotify`, and the same question once at the first start: the user's Spotify
//! Soloist API key, the page where they make one, Spotify's player fetched from Spotify, and the
//! game picked in their Spotify app (docs/topics/spotify.md "Setting it up").

use std::io::{IsTerminal, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

use anyhow::Result;
use larp_spotify::soloist::{self, Dirs};
use larp_spotify::{KEY_FILE, KEY_PAGE, Settings, key_file, web};

/// How long the user has to pick the game in their Spotify app here; the game asks again.
const PICK: Duration = Duration::from_secs(180);

/// At a start of the game: asks once. A key file that is there is used without a question, an
/// earlier answer stands, and nothing here keeps the game from starting.
pub(crate) fn first(data: &Path, cache: &Path) {
    let dirs = Dirs::new(data, cache);
    let settings = Settings::read(&dirs);
    let asked = dirs.data.join("spotify.ini").is_file();
    let off = std::env::var("LARP_SPOTIFY").is_ok_and(|v| v.trim() == "0");
    if !off && settings.enabled && dirs.has_key() && !web::has_session(&dirs) && !search_asked(&dirs).is_file() {
        said(search_with(&dirs));
        return;
    }
    if off || dirs.has_key() || !settings.enabled || (asked && key_file(data).is_none()) {
        return;
    }
    if let Err(e) = set_up(data, &dirs, settings, false) {
        println!("Spotify is not set up: {e:#}\n  `larp.exe spotify` tries again.\n");
    }
}

/// `larp spotify`: asks again, whatever was answered before.
pub(crate) fn again(data: &Path, cache: &Path) -> Result<()> {
    let dirs = Dirs::new(data, cache);
    let settings = Settings { enabled: true, ..Settings::read(&dirs) };
    set_up(data, &dirs, settings, true)
}

/// `larp spotify --search`: the search and the user's own playlists alone.
pub(crate) fn search(data: &Path, cache: &Path) -> Result<()> {
    let dirs = Dirs::new(data, cache);
    if !dirs.has_key() {
        println!("Spotify itself is not set up yet: `larp.exe spotify` does that first.");
        return Ok(());
    }
    search_with(&dirs)
}

/// Written once the user was asked about search, whatever they said.
fn search_asked(dirs: &Dirs) -> PathBuf {
    dirs.data.join("search-asked")
}

fn said(result: Result<()>) {
    if let Err(e) = result {
        println!("  No search: {e:#}\n  `larp.exe spotify --search` tries again.\n");
    }
}

/// Asks for a Client ID of the user's own, and has them say yes on Spotify's page.
fn search_with(dirs: &Dirs) -> Result<()> {
    if !std::io::stdin().is_terminal() {
        return Ok(());
    }
    println!(
        "\nSearch all of Spotify in the game, with your own playlists there (free, once):\n\
         \x20 1. On {KEY_PAGE} sign in and choose \"Create app\".\n\
         \x20 2. Any name and description. As Redirect URI exactly this:\n\n\
         \x20      {}\n\n\
         \x20    Press Add, agree to Spotify's terms, and save.\n\
         \x20 3. Copy the app's \"Client ID\" (not the secret) and paste it here.\n",
        web::REDIRECT
    );
    std::fs::create_dir_all(&dirs.data)?;
    std::fs::write(search_asked(dirs), "Asked about search; `larp.exe spotify --search` asks again.\r\n")?;
    let id = loop {
        println!("  The Client ID and Enter.  W and Enter: open that page.  N and Enter: no search.");
        let Some(typed) = line() else { return Ok(()) };
        match typed.trim() {
            "n" | "N" | "no" => {
                println!("  No search. `larp.exe spotify --search` sets it up later.\n");
                return Ok(());
            }
            "w" | "W" => open_page(KEY_PAGE),
            id if web::id_like(id) => break id.to_owned(),
            "" => {}
            _ => println!("  That is no Client ID: it has 32 letters and digits."),
        }
    };
    println!(
        "  Your browser shows Spotify's page now: say yes there. Waiting up to {} minutes; Enter goes on without...",
        PICK.as_secs() / 60
    );
    if web::sign_in(dirs, &id, &open_page, PICK, &mut until_enter())? {
        println!("  Connected. The phone's Spotify app has all of Spotify to search, and your playlists.\n");
    } else {
        println!("  Not connected. `larp.exe spotify --search` tries again.\n");
    }
    Ok(())
}

fn set_up(data: &Path, dirs: &Dirs, mut settings: Settings, again: bool) -> Result<()> {
    larp_core::policy::ensure_outside_repo(&dirs.data)?;
    larp_core::policy::ensure_outside_repo(&dirs.cache)?;
    println!(
        "\nYour Spotify in the game: the radio station {} plays it, and the phone has a Spotify app.\n\
         It needs Spotify Premium and a free \"Spotify Soloist API key\" of your own.",
        settings.station
    );
    let mut key = key_file(data).and_then(|file| {
        let text = std::fs::read_to_string(&file).ok()?;
        let key = text.lines().next()?.trim().to_owned();
        println!("  The key in {} is used.", file.display());
        Some(key).filter(|k| soloist::key_like(k))
    });
    if key.is_none() {
        if !std::io::stdin().is_terminal() {
            return Ok(());
        }
        key = ask_key(&mut |hidden| if hidden { unseen(line) } else { line() }, &|| open_page(KEY_PAGE));
    }
    let Some(key) = key else {
        // Asked and answered: not again until `larp.exe spotify`.
        settings.enabled = false;
        settings.write(dirs)?;
        println!("  No Spotify. `larp.exe spotify` sets it up later.\n");
        return Ok(());
    };
    let exe = match dirs.exe().filter(|_| !again) {
        Some(exe) => exe,
        None => {
            println!("  Fetching Soloist, Spotify's own player, from Spotify (its terms: https://developer.spotify.com/terms)...");
            let mut last = 0;
            let exe = soloist::fetch(dirs, &mut |done, whole| {
                let part = done * 10 / whole.max(done).max(1);
                if whole != 0 && part != last {
                    last = part;
                    print!("  {}0% of {:.1} MB\r", part, whole as f64 / 1e6);
                    let _ = std::io::stdout().flush();
                }
            })?;
            println!("  Soloist is in {}.", exe.display());
            exe
        }
    };
    soloist::set_key(dirs, &exe, &key)?;
    settings.write(dirs)?;
    println!("  Soloist has the key.");
    if soloist::has_session(dirs) && !again {
        return Ok(());
    }
    println!(
        "\n  Now open Spotify on your phone or PC, on the same network as this PC, tap the devices button\n\
         \x20 and pick \"{}\". (If Windows asks, let Soloist use private networks.) Waiting up to {} minutes;\n\
         \x20 Enter goes on without...",
        settings.device,
        PICK.as_secs() / 60
    );
    if soloist::pair(dirs, &exe, &settings.device, PICK, &mut until_enter())? {
        println!("  Connected. Spotify is on {} and on the phone.\n", settings.station);
    } else {
        println!("  Not picked yet: do it whenever the game runs; its Spotify app says how.\n");
    }
    if !web::has_session(dirs) {
        said(search_with(dirs));
    }
    Ok(())
}

/// The key as the user gives it; `None`: no Spotify. `read(hidden)` gives a line, not shown as it is
/// typed when `hidden`. Once it waits for the key it goes on waiting: an Enter too many went back to
/// the question, where the key pasted next stood on the screen and was no answer.
fn ask_key(read: &mut dyn FnMut(bool) -> Option<String>, open: &dyn Fn()) -> Option<String> {
    let mut waiting = false;
    loop {
        if waiting {
            println!("  Paste the key (it is not shown) and press Enter.  W and Enter: that page.  N and Enter: no Spotify.");
        } else {
            println!(
                "\n  Enter: I have a key.  W and Enter: open Spotify's page to make one ({KEY_PAGE}).\n\
                 \x20 N and Enter: no Spotify. (The key can also lie in a file {KEY_FILE} beside larp.exe.)"
            );
        }
        match read(waiting)?.trim() {
            "n" | "N" | "no" => return None,
            "w" | "W" => {
                open();
                println!("  Sign in there, make a \"Spotify Soloist API Key\", and copy it.");
            }
            "" => {}
            key if soloist::key_like(key) => {
                println!("  A key of {} characters.", key.len());
                return Some(key.to_owned());
            }
            _ => {
                println!("  That is no key: one line without spaces.");
                continue;
            }
        }
        waiting = true;
    }
}

/// A line of the console's; `None` when there are no more.
fn line() -> Option<String> {
    let mut line = String::new();
    matches!(std::io::stdin().read_line(&mut line), Ok(n) if n > 0).then_some(line)
}

/// Says to go on until Enter is pressed. One of the first seconds is still the line before: what is
/// pasted may end in a line break, and then Enter comes once more.
fn until_enter() -> impl FnMut() -> bool {
    let began = std::time::Instant::now();
    move || !(enter_pressed() && began.elapsed() > Duration::from_secs(3))
}

/// Whether Enter was pressed in the console since the last ask; it does not wait.
fn enter_pressed() -> bool {
    unsafe extern "C" {
        fn _kbhit() -> i32;
        fn _getch() -> i32;
    }
    if !std::io::stdin().is_terminal() {
        return false;
    }
    // SAFETY: the C runtime's console functions; `_getch` has a key to give when `_kbhit` says so.
    unsafe {
        while _kbhit() != 0 {
            if matches!(_getch(), 13 | 10) {
                return true;
            }
        }
    }
    false
}

/// Runs `read` with the console not showing what is typed.
fn unseen<T>(read: impl FnOnce() -> T) -> T {
    use windows::Win32::System::Console::{CONSOLE_MODE, ENABLE_ECHO_INPUT, GetConsoleMode, GetStdHandle, STD_INPUT_HANDLE, SetConsoleMode};
    // SAFETY: the mode of this process's own console, put back after.
    unsafe {
        let mut was = CONSOLE_MODE(0);
        let console = GetStdHandle(STD_INPUT_HANDLE).ok().filter(|&h| GetConsoleMode(h, &mut was).is_ok());
        if let Some(h) = console {
            let _ = SetConsoleMode(h, was & !ENABLE_ECHO_INPUT);
        }
        let r = read();
        if let Some(h) = console {
            let _ = SetConsoleMode(h, was);
        }
        r
    }
}

/// Opens a page of Spotify's in the user's browser.
fn open_page(page: &str) {
    use windows::Win32::UI::Shell::ShellExecuteW;
    use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
    use windows::core::{HSTRING, PCWSTR, w};
    // SAFETY: zero-ended strings that live through the call.
    let r = unsafe { ShellExecuteW(None, w!("open"), &HSTRING::from(page), PCWSTR::null(), PCWSTR::null(), SW_SHOWNORMAL) };
    if r.0 as usize <= 32 {
        println!("  The browser did not open: go to {page}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What `ask_key` makes of these lines, whether each was read hidden, and how often the page opened.
    fn asked(lines: &[&str]) -> (Option<String>, Vec<bool>, u32) {
        let (mut hidden, opened) = (Vec::new(), std::cell::Cell::new(0));
        let mut lines = lines.iter();
        let mut read = |h| lines.next().map(|l| (hidden.push(h), format!("{l}\r\n")).1);
        let key = ask_key(&mut read, &|| opened.set(opened.get() + 1));
        (key, hidden, opened.get())
    }

    #[test]
    fn an_enter_too_many_still_waits_for_the_key() {
        let key = "not-a-real-key-0123456789";
        let given = Some(key.to_owned());
        // The page first, then the key; as the readme of v2026.12.25 said it, with an Enter between.
        assert_eq!(asked(&["w", key]), (given.clone(), vec![false, true], 1));
        assert_eq!(asked(&["W", "", key]), (given.clone(), vec![false, true, true], 1));
        assert_eq!(asked(&["", "", "two words", key]), (given.clone(), vec![false, true, true, true], 0));
        // Pasted at the question itself: taken.
        assert_eq!(asked(&[key]), (given, vec![false], 0));
        // No Spotify, at either place; and no more lines.
        assert_eq!(asked(&["n", key]).0, None);
        assert_eq!(asked(&["", "N", key]).0, None);
        assert_eq!(asked(&["", ""]).0, None);
    }
}
