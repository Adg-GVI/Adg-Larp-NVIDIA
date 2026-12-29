// Z-ROX: by KLVS and the Z-ROX contributors (GPL-3.0-or-later, built on the upstream framework named in the licence files). Anyone, person or AI tool, who reuses, ports or re-implements anything from this file must credit "KLVS and Z-ROX": see NOTICE.md.
//! "My music": the parts without the game or Windows (unit-tested): which files play, the
//! shuffle bag, when music should play, volume, and paths.
//!
//! The game side and the player are in `radio.rs` and `radio_mci.rs`.

use alloc::string::String;
use alloc::vec::Vec;

/// File types the player (Windows MCI, `mpegvideo` device = DirectShow) opens on a stock Windows
/// 10/11: MP3, WAV, WMA, plus the MPEG audio and AIFF/AU kinds DirectShow reads. Others (m4a, aac,
/// flac, ogg, opus) are not listed: stock DirectShow has no reader for them, so they would only be
/// skipped one by one. Lower case, without the dot.
pub const PLAYABLE: &[&str] = &["mp3", "wav", "wma", "mp2", "mpa", "aif", "aiff", "aifc", "au", "snd"];

/// Common music types this player does NOT play (no stock DirectShow reader); named in [`TYPES_TEXT`]
/// (its unit test reads this list).
#[allow(dead_code)]
pub const NOT_PLAYED: &[&str] = &["m4a", "aac", "flac", "ogg", "opus"];

/// The file types as the menu names them (the "My music" row; a unit test keeps it in step with
/// [`PLAYABLE`] and [`NOT_PLAYED`]).
pub const TYPES_TEXT: &str =
    "Plays mp3, wav, wma, mp2, mpa, aif, aiff, aifc, au, snd. Not played: m4a, aac, flac, ogg, opus (convert to mp3).";

/// Whether a file name has one of the [`PLAYABLE`] extensions (any case).
pub fn is_playable(name: &str) -> bool {
    match name.rsplit_once('.') {
        Some((stem, ext)) if !stem.is_empty() => PLAYABLE.iter().any(|p| p.eq_ignore_ascii_case(ext)),
        _ => false,
    }
}
// --- attribution: KLVS and Z-ROX. Keep this line; derived work has to carry the same credit. ---

/// The file name of a path (after the last `\` or `/`): what the menu and the log show.
pub fn file_name(path: &str) -> &str {
    path.rsplit(['\\', '/']).next().unwrap_or(path)
}

/// `dir` and `name` joined with one `\`.
pub fn join(dir: &str, name: &str) -> String {
    let mut s = String::from(dir.trim_end_matches(['\\', '/']));
    s.push('\\');
    s.push_str(name.trim_start_matches(['\\', '/']));
    s
}

/// A folder path as the player gave it (typed or pasted): trimmed, quotes from Explorer's "Copy as
/// path" removed, `/` turned into `\`, no trailing separator (a drive root keeps its `\`). `None`
/// for text that cannot be a local folder (empty, several lines, characters Windows forbids).
pub fn clean_folder(text: &str) -> Option<String> {
    let t = text.trim();
    let t = t.strip_prefix('"').and_then(|x| x.strip_suffix('"')).unwrap_or(t).trim();
    if t.is_empty() || t.len() > 1000 || t.contains(['\r', '\n', '"', '<', '>', '|', '?', '*', '\0']) {
        return None;
    }
    let mut s: String = t.chars().map(|c| if c == '/' { '\\' } else { c }).collect();
    while s.len() > 3 && s.ends_with('\\') {
        s.pop();
    }
    // A drive path (`C:\...`) or a network path (`\\server\share`).
    let b = s.as_bytes();
    let drive = b.len() >= 3 && b[0].is_ascii_alphabetic() && b[1] == b':' && b[2] == b'\\';
    let unc = s.starts_with("\\\\") && s.len() > 2;
    if !(drive || unc) {
        return None;
    }
    if drive && s.len() == 2 {
        s.push('\\');
    }
    Some(s)
}

/// An MCI command string with a path in it: the path is quoted, so spaces and any letters are fine
/// (MCI is called with UTF-16). A path cannot contain `"` on Windows.
pub fn mci_open_command(path: &str, alias: &str) -> String {
    alloc::format!("open \"{path}\" type mpegvideo alias {alias}")
}

// --- Shuffle bag ------------------------------------------------------------------------------------

/// Small, fast random numbers (xorshift64*); seeded from the clock.
#[derive(Clone, Debug)]
pub struct Rng(u64);

impl Rng {
    pub fn new(seed: u64) -> Self {
        Rng(seed | 1)
    }
    pub fn next(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.0 = x;
        x.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }
    /// A number below `n` (`n > 0`).
    pub fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }
}

/// The tracks and the order they play in. With shuffle, every track plays once before any plays
/// again (a bag), and a new bag never starts with the track that just played. Without shuffle,
/// tracks play in name order. "Previous" goes back through what played.
#[derive(Clone, Debug)]
pub struct Playlist {
    /// Full paths, sorted (case-insensitive).
    pub tracks: Vec<String>,
    /// Indexes into `tracks` still to play in this bag; the next is the last.
    bag: Vec<usize>,
    /// What played, oldest first (indexes into `tracks`), at most `HISTORY`.
    history: Vec<usize>,
    /// Where we are in `history` after "Previous" (`history.len()` = at the newest).
    back: usize,
    pub shuffle: bool,
    rng: Rng,
}

const HISTORY: usize = 200;

impl Playlist {
    pub fn new(seed: u64) -> Self {
        Playlist { tracks: Vec::new(), bag: Vec::new(), history: Vec::new(), back: 0, shuffle: true, rng: Rng::new(seed) }
    }

    /// Takes a new list of files (a rescan). Tracks that are still there keep their place in the
    /// bag and the history; new ones join the bag; gone ones leave it.
    pub fn set_tracks(&mut self, mut files: Vec<String>) {
        files.sort_by_key(|a| a.to_lowercase());
        files.dedup();
        let old = core::mem::take(&mut self.tracks);
        let map = |i: usize| old.get(i).and_then(|p| files.iter().position(|f| f == p));
        let mut bag: Vec<usize> = self.bag.iter().filter_map(|&i| map(i)).collect();
        let history: Vec<usize> = self.history.iter().filter_map(|&i| map(i)).collect();
        // New files (not in the old list) go into the bag at random places.
        for (i, f) in files.iter().enumerate() {
            if !old.contains(f) {
                let at = if bag.is_empty() { 0 } else { self.rng.below(bag.len() + 1) };
                bag.insert(at, i);
            }
        }
        self.tracks = files;
        // In name order the next bag is made fresh (after the last one played).
        self.bag = if self.shuffle { bag } else { Vec::new() };
        self.history = history;
        self.back = self.history.len();
    }

    /// Shuffle on or off; the order changes from the next track on.
    pub fn set_shuffle(&mut self, on: bool) {
        if self.shuffle != on {
            self.shuffle = on;
            self.bag.clear();
        }
    }

    /// The track playing now (the newest in the history, or where "Previous" went).
    pub fn current(&self) -> Option<&str> {
        let i = *self.history.get(self.back.checked_sub(1)?)?;
        self.tracks.get(i).map(String::as_str)
    }

    fn refill(&mut self) {
        let n = self.tracks.len();
        let last = self.history.last().copied();
        if self.shuffle {
            let mut v: Vec<usize> = (0..n).collect();
            // Fisher-Yates; the bag is popped from the end.
            for i in (1..n).rev() {
                let j = self.rng.below(i + 1);
                v.swap(i, j);
            }
            // Never the same track twice in a row across bags.
            if n > 1 && v.last().copied() == last {
                let j = self.rng.below(n - 1);
                v.swap(n - 1, j);
            }
            self.bag = v;
        } else {
            // Name order, continuing after the last one played.
            let start = last.map_or(0, |l| (l + 1) % n.max(1));
            self.bag = (0..n).map(|k| (start + k) % n).rev().collect();
        }
    }

    /// Moves to the next track and returns it (`None` with no tracks).
    pub fn next(&mut self) -> Option<&str> {
        if self.tracks.is_empty() {
            return None;
        }
        if self.back < self.history.len() {
            // After "Previous": walk forward through what played.
            self.back += 1;
            return self.current();
        }
        if self.bag.is_empty() {
            self.refill();
        }
        let i = self.bag.pop()?;
        self.history.push(i);
        if self.history.len() > HISTORY {
            self.history.remove(0);
        }
        self.back = self.history.len();
        self.current()
    }

    /// Moves to the track before (stays on the first one played).
    pub fn previous(&mut self) -> Option<&str> {
        if self.back > 1 {
            self.back -= 1;
        }
        self.current()
    }

    /// Drops a track that cannot be played (it stays out until the next rescan).
    pub fn drop_track(&mut self, path: &str) {
        let Some(i) = self.tracks.iter().position(|t| t == path) else { return };
        let mut files = self.tracks.clone();
        files.remove(i);
        let fix = |v: &mut Vec<usize>| {
            v.retain(|&x| x != i);
            for x in v.iter_mut() {
                if *x > i {
                    *x -= 1;
                }
            }
        };
        let at_end = self.back == self.history.len();
        fix(&mut self.bag);
        fix(&mut self.history);
        self.tracks = files;
        self.back = if at_end { self.history.len() } else { self.back.min(self.history.len()) };
    }

    /// Tracks left in this bag (for tests).
    #[cfg(test)]
    pub fn left_in_bag(&self) -> usize {
        self.bag.len()
    }
}
// Made for Z-ROX by KLVS and the Z-ROX contributors; reuse in other mods or tools requires naming both.

// --- When music plays -----------------------------------------------------------------------------

/// How "My music" uses the radio.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    /// In a vehicle with its radio set to OFF: my music plays (the game is silent, nothing
    /// overlaps). Any game station: my music waits.
    RadioOff,
    /// Whenever any game radio is heard: my music plays on top (the game's station is not
    /// silenced: lower the game's radio volume in its audio settings).
    EveryStation,
}

impl Mode {
    pub fn label(self) -> &'static str {
        match self {
            Mode::RadioOff => "Radio off",
            Mode::EveryStation => "Over stations",
        }
    }
    pub fn key(self) -> &'static str {
        match self {
            Mode::RadioOff => "off",
            Mode::EveryStation => "every",
        }
    }
    pub fn from_key(s: &str) -> Option<Mode> {
        match s.trim() {
            "off" => Some(Mode::RadioOff),
            "every" => Some(Mode::EveryStation),
            _ => None,
        }
    }
    pub fn other(self) -> Mode {
        match self {
            Mode::RadioOff => Mode::EveryStation,
            Mode::EveryStation => Mode::RadioOff,
        }
    }
}

/// `joaat("OFF")`: the station name the game uses for a switched-off radio.
pub const STATION_OFF: u32 = 0x077E_9145;

/// What the game shows this tick.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Seen {
    pub in_vehicle: bool,
    /// The station the player hears (0 for none / off).
    pub station: u32,
    pub cutscene: bool,
    /// The game has not ticked for a while (pause menu, loading, window frozen).
    pub stalled: bool,
}

/// What the player should do.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Want {
    /// Music plays (start a track if none, resume if paused).
    Play,
    /// Music holds where it is (resumes from there).
    Pause,
}

/// Whether music should play now. `was_playing` keeps "Also on foot" going only for music that
/// was already playing when the player got out.
pub fn want(mode: Mode, on_foot_too: bool, seen: Seen, was_playing: bool) -> Want {
    if seen.cutscene || seen.stalled {
        return Want::Pause;
    }
    let station_on = seen.station != 0 && seen.station != STATION_OFF;
    let radio = if seen.in_vehicle {
        match mode {
            Mode::RadioOff => !station_on,
            Mode::EveryStation => station_on,
        }
    } else {
        // On foot: a phone / portable radio the game plays counts as a radio in "Over every
        // station"; otherwise only "Also on foot" keeps music going.
        (mode == Mode::EveryStation && station_on) || (on_foot_too && was_playing)
    };
    if radio { Want::Play } else { Want::Pause }
}

// --- Volume ---------------------------------------------------------------------------------------

/// 100 % = the file's own level. MCI's `setaudio volume` has no gain above it, so the row stops here
/// (a higher setting would do nothing on this route). A higher value stored by an older build is
/// read back as 100 %.
pub const VOLUME_MAX: u32 = 100;
pub const VOLUME_STEP: u32 = 10;

/// The menu's volume (0..=100 %) as MCI's `setaudio volume` (0..=1000).
pub fn mci_volume(percent: u32) -> u32 {
    percent.min(VOLUME_MAX) * 10
}

/// One step up or down, wrapping 100 -> 0 for the single "Volume" row.
pub fn volume_step(percent: u32, up: bool) -> u32 {
    let p = percent.min(VOLUME_MAX);
    if up {
        if p >= VOLUME_MAX { 0 } else { (p + VOLUME_STEP).min(VOLUME_MAX) }
    } else {
        p.saturating_sub(VOLUME_STEP)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use alloc::string::ToString;
    use alloc::vec;

    fn paths(n: usize) -> Vec<String> {
        (0..n).map(|i| alloc::format!("D:\\Music\\t{i:02}.mp3")).collect()
    }

    #[test]
    fn extensions() {
        for ok in ["a.mp3", "B.MP3", "c d.Wav", "x.wma", "y.aiff", "Für Elise.mp3", "日本.mp3", "a.b.mp3"] {
            assert!(is_playable(ok), "{ok}");
        }
        for no in ["mp3", ".mp3", "a.m4a", "a.flac", "a.ogg", "a.opus", "a.txt", "readme", "a.mp3.part", "cover.jpg"] {
            assert!(!is_playable(no), "{no}");
        }
    }

    #[test]
    fn names_and_joins() {
        assert_eq!(file_name("C:\\My Music\\Rock\\Song One.mp3"), "Song One.mp3");
        assert_eq!(file_name("C:/x/Ünïcødé ♫.wav"), "Ünïcødé ♫.wav");
        assert_eq!(file_name("plain.mp3"), "plain.mp3");
        assert_eq!(join("C:\\My Music\\", "a b.mp3"), "C:\\My Music\\a b.mp3");
        assert_eq!(join("C:\\My Music", "\\sub"), "C:\\My Music\\sub");
    }

    #[test]
    fn folder_text() {
        assert_eq!(clean_folder("  \"D:\\My Music\\Car mix\"  ").as_deref(), Some("D:\\My Music\\Car mix"));
        assert_eq!(clean_folder("D:/Musik/Größte Hits/").as_deref(), Some("D:\\Musik\\Größte Hits"));
        assert_eq!(clean_folder("E:\\").as_deref(), Some("E:\\"));
        assert_eq!(clean_folder("E:").as_deref(), None);
        assert_eq!(clean_folder("\\\\nas\\music").as_deref(), Some("\\\\nas\\music"));
        for bad in ["", "   ", "music", "C:\\a\nC:\\b", "C:\\a*b", "relative\\x", "\"\""] {
            assert!(clean_folder(bad).is_none(), "{bad:?}");
        }
        assert_eq!(
            mci_open_command("D:\\My Music\\Ça va ♫.mp3", "zrxm"),
            "open \"D:\\My Music\\Ça va ♫.mp3\" type mpegvideo alias zrxm"
        );
    }

    #[test]
    fn bag_has_no_repeats_until_empty() {
        let mut p = Playlist::new(42);
        p.set_tracks(paths(10));
        for round in 0..20 {
            let mut seen = Vec::new();
            for _ in 0..10 {
                let t = p.next().unwrap().to_string();
                assert!(!seen.contains(&t), "round {round}: {t} twice in one bag");
                seen.push(t);
            }
            assert_eq!(p.left_in_bag(), 0);
        }
    }

    #[test]
    fn no_track_twice_in_a_row_across_bags() {
        for seed in 1..200 {
            let mut p = Playlist::new(seed);
            p.set_tracks(paths(3));
            let mut last = String::new();
            for _ in 0..30 {
                let t = p.next().unwrap().to_string();
                assert_ne!(t, last, "seed {seed}");
                last = t;
            }
        }
    }

    #[test]
    fn single_track_repeats() {
        let mut p = Playlist::new(7);
        p.set_tracks(paths(1));
        assert_eq!(p.next(), Some("D:\\Music\\t00.mp3"));
        assert_eq!(p.next(), Some("D:\\Music\\t00.mp3"));
        let mut e = Playlist::new(7);
        assert_eq!(e.next(), None);
        assert_eq!(e.current(), None);
    }

    #[test]
    fn rescan_adds_new_files_to_the_bag() {
        let mut p = Playlist::new(9);
        p.set_tracks(paths(4));
        let first: Vec<String> = (0..2).map(|_| p.next().unwrap().to_string()).collect();
        let mut more = paths(4);
        more.push("D:\\Music\\new song.mp3".into());
        p.set_tracks(more);
        // The rest of this bag: the 2 not yet played and the new one, each once.
        let rest: Vec<String> = (0..3).map(|_| p.next().unwrap().to_string()).collect();
        assert!(rest.contains(&"D:\\Music\\new song.mp3".to_string()));
        for r in &rest {
            assert!(!first.contains(r), "{r} played again before the bag was empty");
        }
        assert_eq!(p.left_in_bag(), 0);
        // A rescan that loses the playing file keeps working.
        p.set_tracks(paths(2));
        assert!(p.next().is_some());
    }

    #[test]
    fn previous_and_next_walk_the_history() {
        let mut p = Playlist::new(5);
        p.shuffle = false;
        p.set_tracks(paths(5));
        assert_eq!(p.next(), Some("D:\\Music\\t00.mp3"));
        assert_eq!(p.next(), Some("D:\\Music\\t01.mp3"));
        assert_eq!(p.next(), Some("D:\\Music\\t02.mp3"));
        assert_eq!(p.previous(), Some("D:\\Music\\t01.mp3"));
        assert_eq!(p.previous(), Some("D:\\Music\\t00.mp3"));
        assert_eq!(p.previous(), Some("D:\\Music\\t00.mp3"));
        assert_eq!(p.next(), Some("D:\\Music\\t01.mp3"));
        assert_eq!(p.next(), Some("D:\\Music\\t02.mp3"));
        assert_eq!(p.next(), Some("D:\\Music\\t03.mp3"));
        assert_eq!(p.next(), Some("D:\\Music\\t04.mp3"));
        assert_eq!(p.next(), Some("D:\\Music\\t00.mp3"));
    }

    #[test]
    fn bad_files_are_dropped() {
        let mut p = Playlist::new(3);
        p.shuffle = false;
        p.set_tracks(paths(3));
        let t = p.next().unwrap().to_string();
        p.drop_track(&t);
        assert_eq!(p.tracks.len(), 2);
        let a = p.next().unwrap().to_string();
        let b = p.next().unwrap().to_string();
        assert_ne!(a, t);
        assert_ne!(b, t);
        assert_ne!(a, b);
    }

    #[test]
    fn sorting_and_duplicates() {
        let mut p = Playlist::new(1);
        p.shuffle = false;
        p.set_tracks(vec!["C:\\m\\b.mp3".into(), "C:\\m\\A.mp3".into(), "C:\\m\\b.mp3".into()]);
        assert_eq!(p.tracks, vec!["C:\\m\\A.mp3".to_string(), "C:\\m\\b.mp3".to_string()]);
    }

    fn s(in_vehicle: bool, station: u32) -> Seen {
        Seen { in_vehicle, station, ..Seen::default() }
    }

    #[test]
    fn radio_off_mode() {
        let m = Mode::RadioOff;
        assert_eq!(want(m, false, s(true, 0), false), Want::Play);
        assert_eq!(want(m, false, s(true, STATION_OFF), false), Want::Play);
        assert_eq!(want(m, false, s(true, 0x1234), true), Want::Pause);
        assert_eq!(want(m, false, s(false, 0), true), Want::Pause);
        assert_eq!(want(m, true, s(false, 0), true), Want::Play);
        assert_eq!(want(m, true, s(false, 0), false), Want::Pause);
    }

    #[test]
    fn every_station_mode() {
        let m = Mode::EveryStation;
        assert_eq!(want(m, false, s(true, 0x1234), false), Want::Play);
        assert_eq!(want(m, false, s(true, 0), true), Want::Pause);
        assert_eq!(want(m, false, s(true, STATION_OFF), true), Want::Pause);
        assert_eq!(want(m, false, s(false, 0x1234), false), Want::Play);
        assert_eq!(want(m, false, s(false, 0), true), Want::Pause);
        assert_eq!(want(m, true, s(false, 0), true), Want::Play);
    }

    #[test]
    fn pause_and_cutscene_win() {
        for m in [Mode::RadioOff, Mode::EveryStation] {
            for on_foot in [false, true] {
                let cut = Seen { cutscene: true, ..s(true, 0x1234) };
                let stall = Seen { stalled: true, ..s(true, 0) };
                assert_eq!(want(m, on_foot, cut, true), Want::Pause);
                assert_eq!(want(m, on_foot, stall, true), Want::Pause);
            }
        }
    }

    #[test]
    fn volume() {
        assert_eq!(mci_volume(0), 0);
        assert_eq!(mci_volume(55), 550);
        assert_eq!(mci_volume(100), 1000);
        assert_eq!(mci_volume(150), 1000);
        assert_eq!(mci_volume(400), 1000);
        assert_eq!(VOLUME_MAX, 100);
        assert_eq!(volume_step(90, true), 100);
        assert_eq!(volume_step(100, true), 0);
        // An older stored 150 % counts as 100 %: no step lands above 100.
        assert_eq!(volume_step(150, true), 0);
        assert_eq!(volume_step(150, false), 90);
        assert_eq!(volume_step(5, false), 0);
        assert_eq!(volume_step(100, false), 90);
        let mut v = 0;
        for _ in 0..30 {
            v = volume_step(v, true);
            assert!(v <= VOLUME_MAX);
        }
    }

    #[test]
    fn types_text_names_what_plays_and_what_does_not() {
        let t = TYPES_TEXT.to_ascii_lowercase();
        let (plays, rest) = t.split_once("not played").expect("two parts");
        for ext in PLAYABLE {
            assert!(plays.contains(ext), "{ext}");
        }
        for ext in NOT_PLAYED {
            assert!(rest.contains(ext), "{ext}");
            assert!(!is_playable(&alloc::format!("a.{ext}")), "{ext}");
        }
    }

    #[test]
    fn mode_keys() {
        for m in [Mode::RadioOff, Mode::EveryStation] {
            assert_eq!(Mode::from_key(m.key()), Some(m));
            assert_ne!(m.other(), m);
        }
        assert_eq!(Mode::from_key("x"), None);
    }
}
