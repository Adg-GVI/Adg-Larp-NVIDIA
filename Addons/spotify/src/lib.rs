//! C3SPOTIFY: the user's own Spotify in the game. A station of its own on the car radio, beside
//! the game's, plays it, with the song's cover, artist and title on the radio wheel, and an app on
//! the phone drives it. The music comes from Spotify Soloist, Spotify's own headless
//! player, run beside the game with the user's own API key; it needs Spotify Premium. The F10 menu
//! sets it up while the game runs; until there is a key the game is as if none of this were in it.
//!
//! The idea and what to look for in the game come from drkm9743's kyty-spotify-fm, which does this
//! for the console's other version in another emulator; none of its code is here.
//! docs/topics/spotify.md.
#![cfg(windows)]

mod addon;
mod clip;
mod cover;
mod http;
pub mod input;
mod json;
mod keep;
mod level;
mod library;
mod page;
mod pages;
mod paint;
mod phone;
mod player;
mod radio;
mod soloist;
mod station;
mod tex;
mod title;
mod ui;
mod web;
mod ws;

pub use addon::Spotify;

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use soloist::Dirs;

/// Where the user makes a key, and an app for search.
const KEY_PAGE: &str = "https://developer.spotify.com/dashboard";
/// The key's file, beside `larp.exe` or in the data folder.
const KEY_FILE: &str = "spotify.key";

/// Whether the phone shows the app and the buttons and keys are the app's.
pub fn app_has_input() -> bool {
    phone::has_input()
}

/// `spotify.ini` in the data folder.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Settings {
    /// The answer to the question older versions asked at the first start, and yes once a key was pasted; `addon_spotify` in
    /// `settings.ini` wins over it.
    pub enabled: bool,
    /// Its station is on the radio wheel.
    pub station: bool,
    /// The name Spotify shows for the game.
    pub device: String,
}

impl Default for Settings {
    fn default() -> Settings {
        Settings { enabled: true, station: true, device: "GTA VI".into() }
    }
}

impl Settings {
    fn file(dirs: &Dirs) -> PathBuf {
        dirs.data.join("spotify.ini")
    }

    pub fn read(dirs: &Dirs) -> Settings {
        std::fs::read_to_string(Self::file(dirs)).map_or_else(|_| Settings::default(), |t| Self::parse(&t))
    }

    /// What `enabled` says in the file, if it is there: the user's answer.
    pub fn answer(dirs: &Dirs) -> Option<bool> {
        let text = std::fs::read_to_string(Self::file(dirs)).ok()?;
        larp_addon::value_in(&text, "enabled").map(|_| Self::parse(&text).enabled)
    }

    fn parse(text: &str) -> Settings {
        let mut s = Settings::default();
        for (key, value) in text.lines().filter(|l| !l.trim_start().starts_with([';', '#'])).filter_map(|l| l.split_once('=')) {
            let value = value.trim();
            match key.trim() {
                "enabled" => s.enabled = !matches!(value, "0" | "no" | "off" | "false"),
                // (Older versions had the name of the station it took over here, or nothing for none.)
                "station" => s.station = !matches!(value, "" | "0" | "no" | "off" | "false"),
                "device" if !value.is_empty() => value.clone_into(&mut s.device),
                _ => {}
            }
        }
        s
    }

    pub fn write(&self, dirs: &Dirs) -> std::io::Result<()> {
        std::fs::create_dir_all(&dirs.data)?;
        let text = format!(
            "; Spotify in the game.\r\nenabled = {}\r\n; Its station on the radio wheel; off: only the phone's app.\r\nstation = {}\r\n; \
             What your Spotify app calls the game.\r\ndevice = {}\r\n",
            u8::from(self.enabled),
            if self.station { "on" } else { "off" },
            self.device
        );
        std::fs::write(Self::file(dirs), text)
    }
}

/// The user's key file: the one `LARP_SPOTIFY_KEY` names, else `spotify.key` in the data folder,
/// beside the program, or in a folder above it.
fn key_file(data: &Path) -> Option<PathBuf> {
    if let Some(at) = std::env::var_os("LARP_SPOTIFY_KEY").filter(|v| !v.is_empty()) {
        return Some(PathBuf::from(at)).filter(|p| p.is_file());
    }
    let exe = std::env::current_exe().ok();
    let folders = exe.iter().flat_map(|e| e.ancestors().skip(1).take(5));
    std::iter::once(data).chain(folders).map(|d| d.join(KEY_FILE)).find(|p| p.is_file())
}

/// Puts Spotify's hooks into the title's image at `base` (build 1.0.2.1), and starts it if there is a key. Without one
/// the hooks only hand every call on, until the user gives one in the F10 menu ([`soloist::give_key`]).
///
/// # Safety
/// The title is mapped at `base` and none of its code runs yet.
unsafe fn install(base: usize, data: &Path, dirs: Dirs, device: String) -> anyhow::Result<()> {
    // SAFETY: the caller's promise.
    unsafe { title::install(base) }?;
    let key = key_file(data);
    if key.is_some() || dirs.has_key() {
        come_alive(&dirs);
    }
    soloist::serve(dirs, device, key);
    Ok(())
}

/// Spotify is in the game.
static ALIVE: AtomicBool = AtomicBool::new(false);

fn is_alive() -> bool {
    ALIVE.load(Ordering::Acquire)
}

/// The station, its texts and picture, the phone's icon and its app: from the start where there is a key, else from the
/// moment Soloist has taken one. Once.
fn come_alive(dirs: &Dirs) {
    let settings = Settings::read(dirs);
    if ALIVE.swap(true, Ordering::AcqRel) {
        return;
    }
    // (Its page names the file: what is set in it can be changed there.)
    if !Settings::file(dirs).is_file()
        && let Err(e) = settings.write(dirs)
    {
        tracing::warn!("spotify: spotify.ini is not written: {e}");
    }
    tracing::info!("spotify: in the game: station {}, device {:?}", if settings.station { "on" } else { "off" }, settings.device);
    level::start();
    cover::start();
    library::start(dirs);
    web::start(dirs);
    ui::start();
    let _ = std::thread::Builder::new().name("spotify counts".into()).spawn(counts);
    title::wake();
    station::show(settings.station);
}

/// A line for the log every 10 s in which something happened.
fn counts() {
    let c = &title::COUNTS;
    let all = [&c.rows, &c.passed, &c.songs, &c.texts, &c.wheel_logos, &c.logos, &c.screens, &c.names, &c.pictures, &c.lost, &c.late];
    let mut last = [0; 11];
    loop {
        std::thread::sleep(Duration::from_secs(10));
        let now = all.map(|a| a.load(Ordering::Relaxed));
        if now == last {
            continue;
        }
        let d: [u64; 11] = std::array::from_fn(|i| now[i] - last[i]);
        last = now;
        let p = player::now();
        tracing::info!(
            "spotify: in 10 s: {} rows of the wheel ({} names, {} pictures), {} passed over, {} songs asked, {} texts, {} logos for the wheel, {} for the phone, {} frames of the app ({} without its picture, {} pictures as it closed), the slowest answer to a press {} ms (painted in {}); level {:.2} ({}), {:?} at {} s",
            d[0],
            d[7],
            d[8],
            d[1],
            d[2],
            d[3],
            d[4],
            d[5],
            d[6],
            d[9],
            d[10],
            phone::SLOWEST.swap(0, Ordering::Relaxed),
            phone::PAINTED.swap(0, Ordering::Relaxed),
            level::last(),
            station::figures(),
            p.status,
            p.place(player::unix_ms()) / 1000,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_settings_are_read_as_written() {
        let s = Settings::parse("; a note\nenabled = off\nstation=  Vice City FM \ndevice =\nother = 1\n");
        assert_eq!(s, Settings { enabled: false, station: true, device: "GTA VI".into() });
        assert!(!Settings::parse("station =\n").station && !Settings::parse("station = off").station, "none, then and now");
        let exe = std::env::current_exe().unwrap();
        let dir = exe.parent().unwrap().join(format!("larp-spotify-{}", std::process::id()));
        let dirs = Dirs::new(&dir, &dir);
        s.write(&dirs).unwrap();
        assert_eq!(Settings::read(&dirs), s);
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(Settings::read(&dirs), Settings::default());
    }
}
