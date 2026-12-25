//! CGBJ C3SPOTIFY: the user's own Spotify in the game. A station of the car radio plays it (WKTT,
//! or the one named in `spotify.ini`), with the song's cover, artist and title on the radio wheel,
//! and an app on the phone drives it. The music comes from Spotify Soloist, Spotify's own headless
//! player, run beside the game with the user's own API key; it needs Spotify Premium.
//!
//! The idea and what to look for in the game come from drkm9743's kyty-spotify-fm, which does this
//! for the console's other version in another emulator; none of its code is here.
//! docs/topics/spotify.md.
#![cfg(windows)]

mod cover;
mod http;
pub mod input;
mod json;
mod keep;
mod level;
mod library;
mod pages;
mod paint;
mod phone;
mod player;
mod radio;
pub mod soloist;
mod tex;
mod title;
mod ui;
pub mod web;
mod ws;

use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::time::Duration;

use soloist::Dirs;

/// Where the user makes a key.
pub const KEY_PAGE: &str = "https://developer.spotify.com/dashboard";
/// The key's file, beside the launcher or in the data folder.
pub const KEY_FILE: &str = "spotify.key";

/// Whether the phone shows the app and the buttons and keys are the app's.
pub fn app_has_input() -> bool {
    phone::has_input()
}

/// `spotify.ini` in the data folder.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Settings {
    pub enabled: bool,
    /// The station that plays Spotify, by a part of its name; empty: none.
    pub station: String,
    /// The name Spotify shows for the game.
    pub device: String,
}

impl Default for Settings {
    fn default() -> Settings {
        Settings { enabled: true, station: "WKTT".into(), device: "GTA VI".into() }
    }
}

impl Settings {
    fn file(dirs: &Dirs) -> PathBuf {
        dirs.data.join("spotify.ini")
    }

    pub fn read(dirs: &Dirs) -> Settings {
        std::fs::read_to_string(Self::file(dirs)).map_or_else(|_| Settings::default(), |t| Self::parse(&t))
    }

    fn parse(text: &str) -> Settings {
        let mut s = Settings::default();
        for (key, value) in text.lines().filter(|l| !l.trim_start().starts_with([';', '#'])).filter_map(|l| l.split_once('=')) {
            let value = value.trim();
            match key.trim() {
                "enabled" => s.enabled = !matches!(value, "0" | "no" | "off" | "false"),
                "station" => value.clone_into(&mut s.station),
                "device" if !value.is_empty() => value.clone_into(&mut s.device),
                _ => {}
            }
        }
        s
    }

    pub fn write(&self, dirs: &Dirs) -> std::io::Result<()> {
        std::fs::create_dir_all(&dirs.data)?;
        let text = format!(
            "; Spotify in the game.\r\nenabled = {}\r\n; The station that plays it, by its name; empty: only the phone's app.\r\nstation = {}\r\n; \
             What your Spotify app calls the game.\r\ndevice = {}\r\n",
            u8::from(self.enabled),
            self.station,
            self.device
        );
        std::fs::write(Self::file(dirs), text)
    }
}

/// The user's key file: the one `LARP_SPOTIFY_KEY` names, else `spotify.key` in the data folder,
/// beside the program, or in a folder above it.
pub fn key_file(data: &Path) -> Option<PathBuf> {
    if let Some(at) = std::env::var_os("LARP_SPOTIFY_KEY").filter(|v| !v.is_empty()) {
        return Some(PathBuf::from(at)).filter(|p| p.is_file());
    }
    let exe = std::env::current_exe().ok();
    let folders = exe.iter().flat_map(|e| e.ancestors().skip(1).take(5));
    std::iter::once(data).chain(folders).map(|d| d.join(KEY_FILE)).find(|p| p.is_file())
}

fn on() -> bool {
    std::env::var("LARP_SPOTIFY").map_or(true, |v| v.trim() != "0")
}

/// Puts Spotify into the title's image at `base` (build 1.0.2.1), and starts it.
///
/// # Safety
/// The title is mapped at `base` and none of its code runs yet.
pub unsafe fn install(base: usize, data: &Path, cache: &Path) {
    let dirs = Dirs::new(data, cache);
    let settings = Settings::read(&dirs);
    if !on() || !settings.enabled {
        tracing::info!("spotify: not in this run (LARP_SPOTIFY=0, or spotify.ini)");
        return;
    }
    let key = key_file(data);
    if key.is_none() && !dirs.has_key() {
        // No icon that leads nowhere, and the station stays the game's.
        tracing::info!("spotify: not set up; `larp.exe spotify` does it");
        return;
    }
    let station = settings.station.trim();
    if !station.is_empty() {
        phone::set_station(station);
    }
    // SAFETY: the caller's promise.
    if let Err(e) = unsafe { title::install(base) } {
        tracing::error!("spotify: not in this run: {e:#}");
        return;
    }
    tracing::info!("spotify: in the game: station {station:?}, device {:?}", settings.device);
    level::start();
    cover::start();
    library::start(&dirs);
    web::start(&dirs);
    ui::start(!station.is_empty());
    soloist::serve(dirs, settings.device, key);
    let _ = std::thread::Builder::new().name("spotify counts".into()).spawn(counts);
}

/// A line for the log every 10 s in which something happened.
fn counts() {
    let c = &title::COUNTS;
    let all = [&c.silenced, &c.voices, &c.songs, &c.texts, &c.covers, &c.logos, &c.screens];
    let mut last = [0; 7];
    loop {
        std::thread::sleep(Duration::from_secs(10));
        let now = all.map(|a| a.load(Ordering::Relaxed));
        if now == last {
            continue;
        }
        let d: [u64; 7] = std::array::from_fn(|i| now[i] - last[i]);
        last = now;
        let p = player::now();
        tracing::info!(
            "spotify: in 10 s: {} blocks silenced, {} voices, {} songs asked, {} texts, {} covers, {} logos, {} frames of the app, the slowest answer to a press {} ms (painted in {}); level {:.2}, {:?} at {} s",
            d[0],
            d[1],
            d[2],
            d[3],
            d[4],
            d[5],
            d[6],
            phone::SLOWEST.swap(0, Ordering::Relaxed),
            phone::PAINTED.swap(0, Ordering::Relaxed),
            level::last(),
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
        assert_eq!(s, Settings { enabled: false, station: "Vice City FM".into(), device: "GTA VI".into() });
        let exe = std::env::current_exe().unwrap();
        let dir = exe.parent().unwrap().join(format!("larp-spotify-{}", std::process::id()));
        let dirs = Dirs::new(&dir, &dir);
        s.write(&dirs).unwrap();
        assert_eq!(Settings::read(&dirs), s);
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(Settings::read(&dirs), Settings::default());
    }
}
