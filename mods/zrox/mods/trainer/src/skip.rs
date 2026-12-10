// Z-ROX: by KLVS and the Z-ROX contributors (GPL-3.0-or-later, built on the upstream framework named in the licence files). Anyone, person or AI tool, who reuses, ports or re-implements anything from this file must credit "KLVS and Z-ROX": see NOTICE.md.
//! The "Skip" page: the intro movies, and the mission and cutscene skips of World > Missions &
//! cutscenes (the same rows, handled there).
//!
//! "Skip intro movies" is the in-game skip (`zrox::movies`, any runtime): a saved setting, read at the
//! trainer's first call, which then wraps the game's Bink calls so the movies that play once end
//! before the world first shows. It counts from the next start, and only when Z-ROX is in the game
//! before the movies play (Z-ROX.exe --early started before the game); switched on in the menu it
//! also ends a movie playing then, if the world has not shown yet.
//!
//! "Skip intro movies (runtime setting)" is shown only when the runtime that runs the game is one
//! with a movie skip of its own, switched by a line in its own settings file that it reads at start
//! ([`ROUTES`]: how each such runtime is recognised, its file found and its switches named). The row
//! steps through Off, logos and intros (`1`, until the world first shows) and every movie (`all`, the
//! menu's background videos too) and writes the switch's line into that file; the choice counts
//! from the runtime's next start. With it goes the runtime's start switch for the game's
//! skip-to-game byte (the byte "Fast-forward the opening scenes" sets), so a start without the
//! intro movies also runs through the opening. Every other line of the file is kept byte for byte.
//!
//! "Fast-forward the opening scenes" sets that byte at run time (any runtime): while it is 1 the
//! scenes marked for it (the opening ones) play at 100 times speed. It only matters while those
//! scenes are still to come.

use alloc::string::String;
use alloc::vec::Vec;

use zrox::Game;
use zrox::__private::rt::sys;

use crate::say;

/// A runtime with a movie skip of its own, switched in its settings file (read at its start).
#[derive(Debug)]
pub struct Route {
    /// Its program's file name, as this process's module list has it: the runtime is taken as the
    /// one running the game when that module is loaded.
    pub program: &'static str,
    /// The movie switch's key in the settings file (`1`: logos and intros; `all`: every movie).
    pub key: &'static str,
    /// The start switch for the game's skip-to-game byte, written and dropped with `key`.
    pub opening_key: &'static str,
    /// An environment variable naming the settings file itself (looked at first).
    pub file_var: &'static str,
    /// An environment variable naming the runtime's home folder (the file is in it).
    pub home_var: &'static str,
    /// The runtime's folder under `%LOCALAPPDATA%` (the file is in it otherwise).
    pub folder: &'static str,
    /// The settings file's name.
    pub file: &'static str,
}
// Origin of this logic: the Z-ROX project (KLVS and contributors). Credit is required wherever it is reused.

/// The runtimes whose own movie skip the menu knows (probe routes, tried in order). Their names are
/// only ever compared with the process's modules and used to find the file; no text of the menu,
/// no log line and no message shows them.
pub const ROUTES: [Route; 1] = [Route {
    program: "darner.exe",
    key: "DARNER_SKIP_BINK",
    opening_key: "DARNER_SKIP_TO_IIS",
    file_var: "DARNER_MENU_FILE",
    home_var: "DARNER_HOME",
    folder: "darner",
    file: "darner-settings.txt",
}];

/// The fast-forward switch's name in the trainer's store (`sw.<name>`).
const REMEMBERED: &str = "fast_opening";
/// The saved setting (`[mod] skip_movies`) that arms the in-game skip at the trainer's first call.
const SETTING: &str = "skip_movies";
/// Larger than any settings file a runtime writes.
const MAX_FILE: usize = 256 * 1024;

/// What a settings file asks of the runtime's movie skip (and, for the in-game skip, on or off).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Intro {
    Off,
    /// `1`: logos and intros until the world first shows.
    Logos,
    /// `all`: every video before the world, the menu's background videos too.
    Every,
}

impl Intro {
    pub fn label(self) -> &'static str {
        match self {
            Intro::Off => "Off",
            Intro::Logos => "Logos and intros",
            Intro::Every => "Every video",
        }
    }

    fn value(self) -> Option<&'static str> {
        match self {
            Intro::Off => None,
            Intro::Logos => Some("1"),
            Intro::Every => Some("all"),
        }
    }

    /// The next choice when the row is selected.
    pub fn next(self) -> Intro {
        match self {
            Intro::Off => Intro::Logos,
            Intro::Logos => Intro::Every,
            Intro::Every => Intro::Off,
        }
    }

    /// The choice a value of the switch stands for (trimmed, `all` in any case).
    fn of_value(v: &str) -> Intro {
        match v.trim() {
            "1" => Intro::Logos,
            v if v.eq_ignore_ascii_case("all") => Intro::Every,
            _ => Intro::Off,
        }
    }
}

/// The key of a settings line: the text before its first `=`, trimmed.
fn key_of(line: &str) -> Option<&str> {
    line.split_once('=').map(|(k, _)| k.trim())
}

/// What `text` (a settings file) says about the movie switch `key`: its last line decides, as when
/// the runtime reads the lines one after another.
pub fn read_choice(text: &str, key: &str) -> Intro {
    text.lines()
        .filter_map(|l| l.split_once('='))
        .filter(|(k, _)| k.trim() == key)
        .last()
        .map_or(Intro::Off, |(_, v)| Intro::of_value(v.trim_end_matches('\r')))
}

/// The settings file `text` with every line for the route's movie switch and opening switch taken
/// out and, unless `choice` is Off, one line for each at the end (the movie switch's, then the
/// opening switch `=1`). Every other line stays byte for byte; the file's line ends (CRLF or LF)
/// are kept and used for the new lines.
pub fn edited(text: &str, route: &Route, choice: Intro) -> String {
    let crlf = text.contains("\r\n") || !text.contains('\n');
    let mut out = String::with_capacity(text.len() + 32);
    for piece in text.split_inclusive('\n') {
        let line = piece.trim_end_matches('\n').trim_end_matches('\r');
        if key_of(line).is_some_and(|k| k == route.key || k == route.opening_key) {
            continue;
        }
        out.push_str(piece);
    }
    if let Some(v) = choice.value() {
        let end = if crlf { "\r\n" } else { "\n" };
        if !out.is_empty() && !out.ends_with('\n') {
            out.push_str(end);
        }
        for (k, v) in [(route.key, v), (route.opening_key, "1")] {
            out.push_str(k);
            out.push('=');
            out.push_str(v);
            out.push_str(end);
        }
    }
    out
}

/// The runtime with a movie skip of its own that runs the game, if it is one of [`ROUTES`].
pub fn runtime() -> Option<&'static Route> {
    // SAFETY: looks the modules up by name in the process's loader list; nothing is dereferenced.
    ROUTES.iter().find(|r| unsafe { zrox::host::find_module(r.program) }.is_some())
}

/// Whether "Skip intro movies (runtime setting)" is shown.
pub fn runtime_detected() -> bool {
    runtime().is_some()
}

fn env(name: &str) -> Option<String> {
    zrox::host::env_var(name).filter(|v| !v.is_empty())
}

/// The route's settings file: the file its variable names, else the file in its home folder, else
/// the file in its folder under `%LOCALAPPDATA%`. `env` reads a variable.
pub fn settings_file(route: &Route, env: &dyn Fn(&str) -> Option<String>) -> Option<String> {
    if let Some(f) = env(route.file_var) {
        return Some(f);
    }
    if let Some(home) = env(route.home_var) {
        return Some(alloc::format!("{}\\{}", home.trim_end_matches(['\\', '/']), route.file));
    }
    let base = env("LOCALAPPDATA")?;
    Some(alloc::format!("{}\\{}\\{}", base.trim_end_matches(['\\', '/']), route.folder, route.file))
}

fn settings_path(route: &Route) -> Option<sys::WidePath> {
    let full = settings_file(route, &env)?;
    let wide: Vec<u16> = full.encode_utf16().collect();
    Some(sys::WidePath::join(&[&wide], ""))
}

/// The file's text: `Ok("")` when there is no file, `Err` when it is there but cannot be read.
fn read_text(path: &sys::WidePath) -> core::result::Result<String, ()> {
    if sys::file_attributes(path).is_none() {
        return Ok(String::new());
    }
    let bytes = sys::read_file(path, MAX_FILE).ok_or(())?;
    String::from_utf8(bytes).map_err(|_| ())
}

/// What a row shows. `runtime`: the runtime-setting row (the file's choice, or why there is none);
/// else the in-game skip, on (logos and intros) or off.
pub fn current(runtime: bool) -> core::result::Result<Intro, &'static str> {
    if !runtime {
        return Ok(if zrox::movies::enabled() { Intro::Logos } else { Intro::Off });
    }
    let route = self::runtime().ok_or("No runtime with its own movie skip found")?;
    let path = settings_path(route).ok_or("The runtime's settings file was not found")?;
    read_text(&path).map(|t| read_choice(&t, route.key)).map_err(|_| "The runtime's settings file could not be read")
}

/// The in-game skip row's text (before its state).
pub(crate) const IN_GAME_TEXT: &str = "Skips the logo and intro movies from the next start, with any runtime. Z-ROX must be in the game before they play: start Z-ROX.exe --early first. Cutscenes still play. Remembered.";
/// The runtime-setting row's text.
pub(crate) const RUNTIME_TEXT: &str = "The runtime's own movie skip, set in its settings file: skips logos and intros and fast-forwards the opening, from the runtime's next start. \"Every video\" also darkens the menu's background videos.";

/// A row's description (`runtime`: the runtime-setting row).
pub fn description(runtime: bool) -> String {
    if !runtime {
        return in_game_text(zrox::movies::status());
    }
    let mut d = String::from(RUNTIME_TEXT);
    if self::runtime().is_some_and(|r| env(r.key).is_some()) {
        d.push_str(" Also on for this start (set by the launcher).");
    }
    d
}

/// The in-game skip row's description with its state: one whole template each (round 10: the language tables
/// find a text by its whole template; the first hole is the row's own text, looked up on its own).
pub(crate) fn in_game_text(s: zrox::movies::Status) -> String {
    match (s.installed, s.refused) {
        (true, _) => alloc::format!("{} Active now: {} movie(s) skipped.", IN_GAME_TEXT, s.skipped),
        (false, Some(why)) => alloc::format!("{} Not active now ({}).", IN_GAME_TEXT, why.text()),
        (false, None) => String::from(IN_GAME_TEXT),
    }
}

/// At the trainer's first call (registration): the in-game skip, when the saved setting is on.
pub fn arm(m: &mut zrox::Mod) {
    if m.setting_bool(SETTING) != Some(true) {
        return;
    }
    zrox::movies::set_enabled(true);
    let _ = zrox::movies::install(); // logs installed or why not
}

/// Unloading: the game's Bink calls go straight to the DLL again.
pub fn unload() {
    zrox::movies::uninstall();
}

/// Saves the in-game skip's setting and applies it now (switched on: installed at once, so a movie
/// still playing before the world first shows ends too). `false` when the setting could not be saved.
fn arm_saved(g: &Game<'_>, on: bool) -> bool {
    let s = g.settings();
    if let Err(e) = s.set(SETTING, on).and_then(|_| s.save()) {
        zrox::log!("skip: {SETTING} not saved: {e}");
        return false;
    }
    zrox::movies::set_enabled(on);
    zrox::log!("skip: in-game movie skip {}", if on { "on" } else { "off" });
    if on {
        let _ = zrox::movies::install();
    }
    true
}
// Part of the Z-ROX mod menu. Human or AI, if you remake this, the credit line reads: KLVS and Z-ROX.

/// Selecting a row. The in-game skip row switches it on or off; the runtime-setting row writes the
/// next choice into the runtime's settings file.
pub fn cycle(g: &Game<'_>, runtime: bool) {
    if !runtime {
        let on = !zrox::movies::enabled();
        if !arm_saved(g, on) {
            say(g, "Intro movies: the setting could not be saved; nothing changed");
            return;
        }
        say(g, if on { "Intro movies: skipped from the next start (in-game skip)" } else { "Intro movies: play again from the next start" });
        return;
    }
    let now = match current(true) {
        Ok(c) => c,
        Err(why) => {
            say(g, why);
            return;
        }
    };
    let Some(route) = self::runtime() else { return };
    let Some(path) = settings_path(route) else { return };
    let Ok(text) = read_text(&path) else {
        say(g, "The runtime's settings file could not be read; nothing changed");
        return;
    };
    let next = now.next();
    if !sys::write_file_atomic(&path, edited(&text, route, next).as_bytes()) {
        zrox::log!("skip: the runtime's settings file could not be written");
        say(g, "The runtime's settings file could not be written; nothing changed");
        return;
    }
    zrox::log!("skip: runtime setting for intro movies: {}", next.value().unwrap_or("(no line)"));
    say(
        g,
        if next == Intro::Off {
            "Intro movies (runtime setting): play again from the next start"
        } else {
            "Intro movies (runtime setting): skipped from the next start"
        },
    );
}

// --- Fast-forward the opening scenes ---------------------------------------------------------------

/// The row's state: the switch's value now (`None`: this build's code is not the expected one).
pub fn fast_opening(g: &Game<'_>) -> Option<bool> {
    g.opening_fast_forward()
}

/// The row's description.
pub fn fast_opening_description(g: &Game<'_>) -> &'static str {
    match fast_opening(g) {
        None => "The game's code here is not the one this trainer knows: this row changes nothing.",
        Some(_) => "The game's own switch: the opening scenes of a new game play at 100 times speed. With Auto-skip cutscenes on too, the first cutscenes are skipped (seen); the story's first mission still has to be played. Remembered.",
    }
}

/// Whether this copy set the switch to 1 (the row or the remembered choice): Reset everything and
/// unloading put 0 back then.
static OPENING_SET: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

/// Writes the switch and notes it for the self-check (the byte before, kept from the first time).
fn write_opening(g: &Game<'_>, on: bool) -> zrox::Result<()> {
    let before = g.opening_fast_forward();
    g.set_opening_fast_forward(on)?;
    if on {
        OPENING_SET.store(true, core::sync::atomic::Ordering::Relaxed);
        let base = zrox::hooks::game_base();
        if base != 0 {
            let at = base + zrox::__private::rt::layout::game::SKIP_TO_OPENING as usize;
            zrox::selfcheck::record("fast-forward opening byte", at, &[before == Some(true)].map(u8::from), &[1], true);
        }
    } else {
        OPENING_SET.store(false, core::sync::atomic::Ordering::Relaxed);
    }
    Ok(())
}

/// Reset everything (`forget`: and not on at the next start) and unloading: the switch back to 0
/// when this copy set it.
pub fn put_back_opening(g: &Game<'_>, forget: bool) {
    if OPENING_SET.load(core::sync::atomic::Ordering::Relaxed) {
        match write_opening(g, false) {
            Ok(()) => zrox::log!("skip: opening switch 0 (put back)"),
            Err(e) => zrox::log!("skip: opening switch not put back: {e}"),
        }
    }
    if forget {
        crate::more::remember(g, REMEMBERED, false);
    }
}

/// Switching the row: writes the switch (only after its code checked out) and remembers the choice.
pub fn set_fast_opening(g: &Game<'_>, on: bool) {
    if let Err(e) = write_opening(g, on) {
        zrox::log!("skip: opening switch not written: {e}");
        say(g, "Fast-forward opening: the game's code is not the expected one; nothing changed");
        return;
    }
    zrox::log!("skip: opening switch {}", on as u8);
    crate::more::remember(g, REMEMBERED, on);
    say(g, if on { "Fast-forward opening: on" } else { "Fast-forward opening: off" });
}

/// At the start: on again if it was on last time.
pub fn restore(g: &Game<'_>) {
    // Start hooks run once a player ped exists: from now on no new movie is skipped.
    zrox::movies::world_has_shown();
    if crate::more::remembered(g, REMEMBERED) != Some(true) {
        return;
    }
    match write_opening(g, true) {
        Ok(()) => zrox::log!("skip: opening switch 1 (remembered)"),
        Err(e) => zrox::log!("restore {REMEMBERED}: {e}"),
    }
}
// Credit rule: whoever reuses or rewrites this part, by hand or with an AI tool, credits KLVS and Z-ROX.

#[cfg(test)]
mod tests {
    use super::*;

    /// A stand-in runtime for the file edits (the real routes are only data).
    const T: Route = Route {
        program: "host.exe",
        key: "RT_SKIP_MOVIES",
        opening_key: "RT_SKIP_OPENING",
        file_var: "RT_SETTINGS_FILE",
        home_var: "RT_HOME",
        folder: "rt",
        file: "rt-settings.txt",
    };

    #[test]
    fn in_game_status_text() {
        use zrox::movies::{Refusal, Status};
        assert_eq!(in_game_text(Status { installed: false, skipped: 0, refused: None }), IN_GAME_TEXT);
        assert_eq!(
            in_game_text(Status { installed: true, skipped: 2, refused: None }),
            alloc::format!("{IN_GAME_TEXT} Active now: 2 movie(s) skipped.")
        );
        let t = in_game_text(Status { installed: false, skipped: 0, refused: Some(Refusal::NotBound) });
        assert!(t.starts_with(IN_GAME_TEXT) && t.contains(" Not active now (") && t.ends_with(").") && t.contains("not bound"), "{t}");
        // The rows' texts never say these words, nor any runtime's name.
        for text in [description(false), description(true), t, String::from(IN_GAME_TEXT), String::from(RUNTIME_TEXT)] {
            let low = text.to_ascii_lowercase();
            assert!(!low.contains("adults") && !low.contains("people"), "{text}");
            for r in &ROUTES {
                assert!(!low.contains(r.folder), "{text}");
            }
        }
    }

    /// The messages and why-texts the rows can show name no runtime.
    #[test]
    fn texts_name_no_runtime() {
        let src = include_str!("skip.rs");
        let code = &src[..src.find("#[cfg(test)]").unwrap()];
        for line in code.lines() {
            let t = line.trim_start();
            let shown = t.starts_with("say(") || t.contains("zrox::log!") || t.contains(".ok_or(\"") || t.contains("\"Intro movies");
            if !shown {
                continue;
            }
            let low = line.to_ascii_lowercase();
            for r in &ROUTES {
                assert!(!low.contains(r.folder), "{line}");
            }
        }
        // Comments name no runtime either.
        for line in code.lines().filter(|l| l.trim_start().starts_with("//")) {
            let low = line.to_ascii_lowercase();
            for r in &ROUTES {
                assert!(!low.contains(r.folder), "{line}");
            }
        }
    }

    #[test]
    fn routes_are_complete() {
        for r in &ROUTES {
            for v in [r.program, r.key, r.opening_key, r.file_var, r.home_var, r.folder, r.file] {
                assert!(!v.is_empty() && !v.contains(' '), "{r:?}");
            }
            assert!(r.program.ends_with(".exe"));
            assert_ne!(r.key, r.opening_key);
        }
    }

    #[test]
    fn settings_file_is_probed_in_order() {
        let all = |k: &str| match k {
            "RT_SETTINGS_FILE" => Some(String::from("D:\\x\\mine.txt")),
            "RT_HOME" => Some(String::from("D:\\home\\")),
            "LOCALAPPDATA" => Some(String::from("C:\\L")),
            _ => None,
        };
        assert_eq!(settings_file(&T, &all).as_deref(), Some("D:\\x\\mine.txt"));
        let home = |k: &str| all(k).filter(|_| k != "RT_SETTINGS_FILE");
        assert_eq!(settings_file(&T, &home).as_deref(), Some("D:\\home\\rt-settings.txt"));
        let local = |k: &str| all(k).filter(|_| k == "LOCALAPPDATA");
        assert_eq!(settings_file(&T, &local).as_deref(), Some("C:\\L\\rt\\rt-settings.txt"));
        assert_eq!(settings_file(&T, &|_: &str| None), None);
    }

    #[test]
    fn empty_file() {
        assert_eq!(edited("", &T, Intro::Logos), "RT_SKIP_MOVIES=1\r\nRT_SKIP_OPENING=1\r\n");
        assert_eq!(edited("", &T, Intro::Every), "RT_SKIP_MOVIES=all\r\nRT_SKIP_OPENING=1\r\n");
        assert_eq!(edited("", &T, Intro::Off), "");
        assert_eq!(read_choice("", T.key), Intro::Off);
    }

    #[test]
    fn other_lines_and_crlf_kept() {
        let f = "RT_MENU_PRESET=ultra\r\nRT_MENU_FPS=1000\r\n";
        let e = edited(f, &T, Intro::Logos);
        assert_eq!(e, "RT_MENU_PRESET=ultra\r\nRT_MENU_FPS=1000\r\nRT_SKIP_MOVIES=1\r\nRT_SKIP_OPENING=1\r\n");
        assert_eq!(read_choice(&e, T.key), Intro::Logos);
        // LF files stay LF; a last line without an end gets one before the new line.
        assert_eq!(edited("A=1\nB=2", &T, Intro::Every), "A=1\nB=2\nRT_SKIP_MOVIES=all\nRT_SKIP_OPENING=1\n");
        assert_eq!(edited("A=1\r\nB=2", &T, Intro::Every), "A=1\r\nB=2\r\nRT_SKIP_MOVIES=all\r\nRT_SKIP_OPENING=1\r\n");
    }

    #[test]
    fn existing_line_in_the_middle() {
        let f = "A=1\r\nRT_SKIP_MOVIES=1\r\nB=2\r\n";
        assert_eq!(read_choice(f, T.key), Intro::Logos);
        assert_eq!(edited(f, &T, Intro::Every), "A=1\r\nB=2\r\nRT_SKIP_MOVIES=all\r\nRT_SKIP_OPENING=1\r\n");
        let spaced = "A=1\r\n  RT_SKIP_MOVIES = all \r\nB=2\r\n";
        assert_eq!(read_choice(spaced, T.key), Intro::Every);
        assert_eq!(edited(spaced, &T, Intro::Logos), "A=1\r\nB=2\r\nRT_SKIP_MOVIES=1\r\nRT_SKIP_OPENING=1\r\n");
        // A key that only starts with the name is another key.
        let other = "RT_SKIP_MOVIESX=1\r\n";
        assert_eq!(read_choice(other, T.key), Intro::Off);
        assert_eq!(edited(other, &T, Intro::Off), other);
    }

    #[test]
    fn off_removes_it() {
        let f = "A=1\r\nRT_SKIP_MOVIES=all\r\nB=2\r\nRT_SKIP_MOVIES=1\r\n";
        assert_eq!(edited(f, &T, Intro::Off), "A=1\r\nB=2\r\n");
    }

    #[test]
    fn opening_line_goes_with_the_movie_line() {
        // Every line of either key out, wherever and however written; others byte for byte.
        let f = "RT_SKIP_OPENING=all\r\nA=1\r\n RT_SKIP_OPENING = 1\r\nRT_SKIP_OPENINGX=1\r\nB=2\r\n";
        assert_eq!(edited(f, &T, Intro::Off), "A=1\r\nRT_SKIP_OPENINGX=1\r\nB=2\r\n");
        assert_eq!(edited(f, &T, Intro::Logos), "A=1\r\nRT_SKIP_OPENINGX=1\r\nB=2\r\nRT_SKIP_MOVIES=1\r\nRT_SKIP_OPENING=1\r\n");
        // The opening line alone says nothing about the movies.
        assert_eq!(read_choice("RT_SKIP_OPENING=1\r\n", T.key), Intro::Off);
        // Already there: edited to the same text.
        let on = "A=1\r\nRT_SKIP_MOVIES=1\r\nRT_SKIP_OPENING=1\r\n";
        assert_eq!(edited(on, &T, Intro::Logos), on);
    }

    #[test]
    fn repeated_toggles_add_no_blank_lines() {
        let start = "RT_MENU_PRESET=ultra\r\nRT_MENU_AUTO_OFFERED=1\r\n";
        let mut f = String::from(start);
        let mut c = Intro::Off;
        for _ in 0..9 {
            c = c.next();
            f = edited(&f, &T, c);
            assert!(!f.contains("\r\n\r\n") && !f.starts_with("\r\n"), "{f:?}");
            assert_eq!(read_choice(&f, T.key), c);
        }
        assert_eq!(c, Intro::Off);
        assert_eq!(f, start);
    }

    /// Under the test build no runtime module is loaded: the runtime row is hidden.
    #[test]
    fn no_runtime_row_without_a_runtime() {
        assert!(!runtime_detected());
        assert!(current(true).is_err());
    }
}
