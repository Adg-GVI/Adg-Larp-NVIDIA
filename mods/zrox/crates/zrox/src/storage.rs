//! Settings a mod writes back, a key-value store that persists, and the mod's own files.
//!
//! Every mod has its own folder next to the game, `mods\<package name>\` (the `name` in the mod's
//! `Cargo.toml`), created the first time something is written there:
//!
//! * `settings.toml`: settings the mod saved ([`Game::settings`]). Read when the game starts, on top
//!   of the embedded settings and `zrox.toml`, so a saved value wins (and a player can edit it).
//! * `store.txt`: the mod's key-value store ([`Game::store`]), saved about a second after a change.
//! * anything else the mod ships or writes ([`Game::read_mod_file`], [`Game::write_mod_file`],
//!   [`Game::mod_files`]).
//!
//! Paths given to these calls are relative to that folder: `a.txt` or `data/a.txt`; `..`, drive
//! letters and absolute paths are refused. Files go through the game's own file imports.

use alloc::string::{String, ToString};
use alloc::vec::Vec;

use zrox_rt::config::{self, Config, SECTION_KEYS, SECTION_MOD};
use zrox_rt::math::Vec3;

use crate::{Error, Game, Result};

/// The settings file in the mod's folder.
pub const SETTINGS_FILE: &str = "settings.toml";
/// The store file in the mod's folder.
pub const STORE_FILE: &str = "store.txt";
const STORE_HEADER: &str = "# Z-ROX store 1";
/// A changed store is saved this long after the last change.
pub const STORE_SAVE_DELAY_MS: u64 = 1000;
/// The largest file [`Game::read_mod_file`] reads.
pub const MAX_FILE: usize = 16 << 20;

/// What the runtime keeps for the storage calls. Lives in the runtime's `State`.
#[derive(Default)]
pub(crate) struct Storage {
    /// The package name: the folder under `mods\`.
    pub(crate) package: String,
    /// Every setting the mod sees (embedded, `zrox.toml`, then the saved file, then changes).
    pub(crate) merged: Config,
    /// What the saved file holds: the values the mod set (and the player wrote there).
    pub(crate) saved: Config,
    store: Option<StoreData>,
    /// When the store last changed while unsaved.
    store_dirty_at: Option<u64>,
}

impl Storage {
    pub(crate) fn new(package: &str, merged: Config, saved: Config) -> Self {
        Self {
            package: package.to_string(),
            merged,
            saved,
            store: None,
            store_dirty_at: None,
        }
    }

    /// Saves a changed store once it has been quiet for [`STORE_SAVE_DELAY_MS`].
    pub(crate) fn service(&mut self, now: u64) {
        if self.store_dirty_at.is_some_and(|t| now.saturating_sub(t) >= STORE_SAVE_DELAY_MS) {
            if let Err(e) = self.save_store() {
                crate::log!("store: {e}");
            }
            self.store_dirty_at = None;
        }
    }

    fn store(&mut self) -> &mut StoreData {
        if self.store.is_none() {
            let text = read(&self.package, STORE_FILE).map(|b| String::from_utf8_lossy(&b).into_owned());
            let (data, bad) = StoreData::parse(text.as_deref().unwrap_or(""));
            if bad > 0 {
                crate::log!("store: {bad} unreadable line(s) in {STORE_FILE} ignored");
            }
            self.store = Some(data);
        }
        self.store.as_mut().unwrap_or_else(|| unreachable!())
    }

    fn save_store(&mut self) -> Result<()> {
        // CGBJ C3SHAD: a scripted run (`crate::host::scripted`) leaves the player's own file as it is.
        if crate::host::scripted() {
            return Ok(());
        }
        let text = self.store().to_text();
        write(&self.package, STORE_FILE, text.as_bytes())
    }
}

// --- Paths -----------------------------------------------------------------------------------------

/// Checks a path relative to the mod's folder and returns it with `\` separators.
pub(crate) fn clean_path(rel: &str) -> Result<String> {
    let bad = Error::InvalidArgument("a path inside the mod's folder (no `..`, drive or leading slash)");
    if rel.is_empty() || rel.len() > 200 || rel.starts_with(['/', '\\']) {
        return Err(bad);
    }
    let mut out = String::new();
    for part in rel.split(['/', '\\']) {
        let forbidden = |c: char| c.is_control() || matches!(c, ':' | '*' | '?' | '"' | '<' | '>' | '|');
        if part.is_empty() || part == "." || part == ".." || part.chars().any(forbidden) || part.ends_with(['.', ' ']) {
            return Err(bad);
        }
        if !out.is_empty() {
            out.push('\\');
        }
        out.push_str(part);
    }
    Ok(out)
}

/// The one sub-folder of the program's folder that holds the mod's files (its store, saved settings,
/// log, music folder ...): next to Z-ROX.exe, `Z-ROX settings.txt` and `GAME SAVE BACKUP`.
pub const DATA_DIR: &str = "Data";

/// What [`data_dir`] found, once: the data folder (UTF-16, with a trailing separator) and the line the
/// log says about it (never a path).
#[cfg(not(test))]
static DATA: zrox_rt::sys::Mutex<Option<(Option<Vec<u16>>, &'static str)>> = zrox_rt::sys::Mutex::new(None);

/// `mods\<package>\<rel>` next to the game: the mod's folder before the data folder, and still the
/// one used when the program's folder can't be reached (and for a developer's do.txt).
#[cfg(not(test))]
fn old_path(package: &str, rel: &str) -> zrox_rt::sys::WidePath {
    let dir = zrox_rt::sys::exe_dir();
    zrox_rt::sys::WidePath::join(&[&dir], &alloc::format!("mods\\{package}\\{rel}"))
}

/// The mod's data folder, `<program's folder>\Data\`, when the loader handed the program's folder over
/// and the game can make the folder there; `None` otherwise (the mod's files stay in `mods\<package>`).
/// The first time, when the data folder has no store and no saved settings yet, those of the old
/// folder are COPIED over (the old files are left as they are).
#[cfg(not(test))]
pub(crate) fn data_dir(package: &str) -> Option<Vec<u16>> {
    use zrox_rt::sys;
    let mut d = DATA.lock();
    if let Some((dir, _)) = &*d {
        return dir.clone();
    }
    let found = match release_folder_now() {
        None => (None, "storage: no program folder handed over by the loader: the menu's files stay in its own folder"),
        Some(root) => {
            let folder = alloc::format!("{root}\\{DATA_DIR}");
            if !sys::create_dir(&sys::WidePath::join(&[], &folder)) {
                (None, "storage: the program's folder can't be reached from the game: the menu's files stay in its own folder")
            } else {
                let dir: Vec<u16> = alloc::format!("{folder}\\").encode_utf16().collect();
                let here = |f: &str| sys::file_attributes(&sys::WidePath::join(&[&dir], f)).is_some();
                let mut note = "storage: the menu's files are in the program's Data folder";
                if !here(STORE_FILE) && !here(SETTINGS_FILE) {
                    let mut copied = 0;
                    for f in [STORE_FILE, SETTINGS_FILE] {
                        if let Some(b) = sys::read_file(&old_path(package, f), MAX_FILE) {
                            copied += usize::from(sys::write_file_atomic(&sys::WidePath::join(&[&dir], f), &b));
                        }
                    }
                    if copied > 0 {
                        note = "storage: the menu's files are in the program's Data folder; its settings were copied there from its old folder (left as they were)";
                    }
                }
                (Some(dir), note)
            }
        }
    };
    let dir = found.0.clone();
    *d = Some(found);
    dir
}

#[cfg(test)]
pub(crate) fn data_dir(_: &str) -> Option<Vec<u16>> {
    None
}

/// The log line about where the mod's files are (after [`data_dir`]); never a path.
#[cfg(not(test))]
pub(crate) fn data_note(package: &str) -> &'static str {
    data_dir(package);
    DATA.lock().as_ref().map_or("", |d| d.1)
}
#[cfg(test)]
pub(crate) fn data_note(_: &str) -> &'static str {
    ""
}

/// The folder the mod's files are in, as a full path without a trailing separator (for a feature that
/// hands a folder to the system, e.g. the default music folder). Never log or show it.
#[cfg(not(test))]
pub fn mod_folder_path(package: &str) -> String {
    let units = match data_dir(package) {
        Some(d) => d,
        None => {
            let mut v = zrox_rt::sys::exe_dir();
            v.extend(alloc::format!("mods\\{package}").encode_utf16());
            v
        }
    };
    String::from_utf16_lossy(&units).trim_end_matches('\\').to_string()
}
#[cfg(test)]
pub fn mod_folder_path(package: &str) -> String {
    alloc::format!("mods\\{package}")
}

/// `<rel>` in the mod's folder: the data folder ([`data_dir`]), else `mods\<package>` next to the game.
#[cfg(not(test))]
fn full_path(package: &str, rel: &str) -> zrox_rt::sys::WidePath {
    match data_dir(package) {
        Some(d) => zrox_rt::sys::WidePath::join(&[&d], rel),
        None => old_path(package, rel),
    }
}

#[cfg(not(test))]
fn read(package: &str, rel: &str) -> Option<Vec<u8>> {
    zrox_rt::sys::read_file(&full_path(package, rel), MAX_FILE)
}

#[cfg(test)]
fn read(_: &str, _: &str) -> Option<Vec<u8>> {
    None
}

/// Writes a file in the mod's folder, creating the folder (and sub-folders) first.
fn ensure_mod_folders(package: &str, rel: &str, mut create: impl FnMut(&str) -> bool) -> Result<()> {
    if !create("mods") { return Err(Error::Io("can't create the mods folder")); }
    let mut sub = alloc::format!("mods\\{package}");
    if !create(&sub) { return Err(Error::Io("can't create the mod's folder")); }
    if let Some((folders, _)) = rel.rsplit_once('\\') {
        for f in folders.split('\\') {
            sub.push('\\'); sub.push_str(f);
            if !create(&sub) { return Err(Error::Io("can't create a folder in the mod's folder")); }
        }
    }
    Ok(())
}

#[cfg(not(test))]
fn write(package: &str, rel: &str, data: &[u8]) -> Result<()> {
    use zrox_rt::sys;
    match data_dir(package) {
        // The data folder is there: only the sub-folders of `rel`.
        Some(d) => {
            if let Some((folders, _)) = rel.rsplit_once('\\') {
                let mut sub = String::new();
                for f in folders.split('\\') {
                    if !sub.is_empty() {
                        sub.push('\\');
                    }
                    sub.push_str(f);
                    if !sys::create_dir(&sys::WidePath::join(&[&d], &sub)) {
                        return Err(Error::Io("can't create a folder in the mod's folder"));
                    }
                }
            }
        }
        None => {
            let dir = sys::exe_dir();
            ensure_mod_folders(package, rel, |sub| sys::create_dir(&sys::WidePath::join(&[&dir], sub)))?;
        }
    }
    if sys::write_file_atomic(&full_path(package, rel), data) {
        Ok(())
    } else {
        Err(Error::Io("can't write the file"))
    }
}

#[cfg(not(test))]
fn delete(package: &str, rel: &str) -> bool {
    zrox_rt::sys::delete_file(&full_path(package, rel))
}

#[cfg(not(test))]
fn list(package: &str, rel: &str) -> Vec<zrox_rt::sys::DirEntry> {
    zrox_rt::sys::list_dir(&full_path(package, rel)).unwrap_or_default()
}

#[cfg(not(test))]
fn stamp(package: &str, rel: &str) -> Option<(u64, u64)> {
    zrox_rt::sys::file_stamp(&full_path(package, rel))
}
#[cfg(test)]
fn stamp(_: &str, _: &str) -> Option<(u64, u64)> {
    None
}

// --- The program's folder, handed over by the loader --------------------------------------------------

/// Where the loader puts the folder it was started from (the release folder: the program, the
/// settings page), in the settings it embeds at injection: in memory only, no file holds it.
pub const RELEASE_FOLDER_KEY: &str = "mod.release_folder";

/// The folder [`RELEASE_FOLDER_KEY`] names in `text` (the embedded settings), when it is a plain
/// absolute folder ([`plain_folder`]).
pub fn release_folder_in(text: &str) -> Option<String> {
    let (c, _) = Config::parse(text);
    plain_folder(c.get(RELEASE_FOLDER_KEY)?)
}

/// `X:\a\b` with `\` separators and no trailing one; `None` for anything else (a relative path, a
/// network or device path, `.` or `..` parts, wildcards, quotes, control characters, too long).
pub fn plain_folder(p: &str) -> Option<String> {
    let p = p.trim().trim_end_matches(['\\', '/']);
    let b = p.as_bytes();
    if p.len() < 2 || p.len() > 240 || !b[0].is_ascii_alphabetic() || b[1] != b':' {
        return None;
    }
    let rest = &p[2..];
    if !rest.is_empty() && !rest.starts_with(['\\', '/']) {
        return None;
    }
    let bad = |c: char| c.is_control() || matches!(c, ':' | '*' | '?' | '"' | '<' | '>' | '|');
    if rest.split(['\\', '/']).skip(1).any(|part| part.is_empty() || part == "." || part == ".." || part.chars().any(bad)) {
        return None;
    }
    Some(p.replace('/', "\\"))
}

/// A plain file name (no folder part) for the release folder.
fn release_name(name: &str) -> Result<String> {
    let n = clean_path(name)?;
    if n.contains('\\') {
        return Err(Error::InvalidArgument("a file name without a folder"));
    }
    Ok(n)
}

#[cfg(not(test))]
fn release_folder_now() -> Option<String> {
    release_folder_in(&String::from_utf8_lossy(zrox_rt::link::config_text()))
}
#[cfg(test)]
fn release_folder_now() -> Option<String> {
    None
}

#[cfg(not(test))]
fn release_path(name: &str) -> Result<zrox_rt::sys::WidePath> {
    let dir = release_folder_now().ok_or(Error::NotFound)?;
    Ok(zrox_rt::sys::WidePath::join(&[], &alloc::format!("{dir}\\{}", release_name(name)?)))
}

// Host tests have no game to reach files through.
#[cfg(test)]
fn write(_: &str, _: &str, _: &[u8]) -> Result<()> {
    Err(Error::Io("no files in host tests"))
}
#[cfg(test)]
fn delete(_: &str, _: &str) -> bool {
    false
}
#[cfg(test)]
fn list(_: &str, _: &str) -> Vec<zrox_rt::sys::DirEntry> {
    Vec::new()
}

// --- The store's file format ------------------------------------------------------------------------

/// The store: keys in insertion order. Its file is a header line, then `key<TAB>value` lines with
/// `\\`, `\t`, `\n` and `\r` escaped in both.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct StoreData {
    entries: Vec<(String, String)>,
}

fn escape(out: &mut String, s: &str) {
    for c in s.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '\t' => out.push_str("\\t"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            c => out.push(c),
        }
    }
}

fn unescape(s: &str) -> Option<String> {
    let mut out = String::with_capacity(s.len());
    let mut it = s.chars();
    while let Some(c) = it.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        out.push(match it.next()? {
            '\\' => '\\',
            't' => '\t',
            'n' => '\n',
            'r' => '\r',
            _ => return None,
        });
    }
    Some(out)
}

impl StoreData {
    /// Parses a store file; returns the data and how many lines were unreadable.
    pub(crate) fn parse(text: &str) -> (Self, usize) {
        let mut d = Self::default();
        let mut bad = 0;
        for line in text.lines() {
            let line = line.trim_end_matches('\r');
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            match line.split_once('\t').and_then(|(k, v)| Some((unescape(k)?, unescape(v)?))) {
                Some((k, v)) if !k.is_empty() => d.set(&k, &v),
                _ => bad += 1,
            }
        }
        (d, bad)
    }

    pub(crate) fn to_text(&self) -> String {
        let mut out = String::from(STORE_HEADER);
        out.push('\n');
        for (k, v) in &self.entries {
            escape(&mut out, k);
            out.push('\t');
            escape(&mut out, v);
            out.push('\n');
        }
        out
    }

    pub(crate) fn get(&self, key: &str) -> Option<&str> {
        self.entries.iter().find(|(k, _)| k == key).map(|(_, v)| v.as_str())
    }

    pub(crate) fn set(&mut self, key: &str, value: &str) {
        match self.entries.iter_mut().find(|(k, _)| k == key) {
            Some(e) => e.1 = value.to_string(),
            None => self.entries.push((key.to_string(), value.to_string())),
        }
    }

    pub(crate) fn remove(&mut self, key: &str) -> bool {
        let n = self.entries.len();
        self.entries.retain(|(k, _)| k != key);
        n != self.entries.len()
    }

    pub(crate) fn keys(&self) -> impl Iterator<Item = &str> {
        self.entries.iter().map(|(k, _)| k.as_str())
    }
}

/// `x,y,z` as the store and settings keep a position.
pub fn format_vec3(v: Vec3) -> String {
    alloc::format!("{},{},{}", v.x, v.y, v.z)
}

/// Reads `x,y,z` (spaces allowed).
pub fn parse_vec3(s: &str) -> Option<Vec3> {
    let mut it = s.split(',').map(|p| p.trim().parse::<f32>().ok());
    let v = Vec3::new(it.next()??, it.next()??, it.next()??);
    (it.next().is_none() && v.x.is_finite() && v.y.is_finite() && v.z.is_finite()).then_some(v)
}

// --- Settings -------------------------------------------------------------------------------------

/// The mod's settings: the `[mod]` section of its config and its sub-sections (`[mod.ui]` is the
/// section `"ui"`), readable and writable while the game runs. Get one with [`Game::settings`].
///
/// Keys are relative to `[mod]`: `"speed"` is `mod.speed`, `"ui.color"` is `color` in `[mod.ui]`.
/// Keys are case-insensitive (letters, digits, `_`, `-`; dots separate sections). [`set`] changes
/// the value at once; [`save`](Settings::save) writes every value the mod set to
/// `mods\<package>\settings.toml`, which is read on the next start on top of the other settings.
///
/// [`set`]: Settings::set
pub struct Settings<'g> {
    g: &'g Game<'g>,
}

fn mod_key(key: &str) -> Result<String> {
    let ok = !key.is_empty()
        && key.split('.').all(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-'));
    if ok {
        Ok(alloc::format!("{SECTION_MOD}.{}", key.to_ascii_lowercase()))
    } else {
        Err(Error::InvalidArgument("a setting key (letters, digits, `_`, `-`, dots between sections)"))
    }
}

impl Settings<'_> {
    /// A setting's value.
    pub fn get(&self, key: &str) -> Option<String> {
        let k = mod_key(key).ok()?;
        self.g.state.borrow().storage.merged.get(&k).map(String::from)
    }

    /// A setting as a number (decimal or `0x` hex); `None` if missing or not a number.
    pub fn get_u64(&self, key: &str) -> Option<u64> {
        config::parse_u64(&self.get(key)?)
    }

    /// A setting as a signed number.
    pub fn get_i64(&self, key: &str) -> Option<i64> {
        self.get(key)?.trim().parse().ok()
    }

    /// A setting as a decimal number.
    pub fn get_f32(&self, key: &str) -> Option<f32> {
        self.get(key)?.trim().parse().ok().filter(|f: &f32| f.is_finite())
    }

    /// A setting as `true/false` (also `yes/no`, `on/off`, `1/0`).
    pub fn get_bool(&self, key: &str) -> Option<bool> {
        config::parse_bool(&self.get(key)?)
    }

    /// A setting as a position (`x,y,z`).
    pub fn get_vec3(&self, key: &str) -> Option<Vec3> {
        parse_vec3(&self.get(key)?)
    }

    /// Sets a value (kept in memory until [`save`](Settings::save)).
    pub fn set(&self, key: &str, value: impl core::fmt::Display) -> Result<()> {
        let k = mod_key(key)?;
        let v = value.to_string();
        let mut s = self.g.state.borrow_mut();
        s.storage.saved.remove(&k);
        s.storage.saved.set(&k, &v);
        s.storage.merged.set(&k, &v);
        Ok(())
    }

    /// Sets a position (`x,y,z`).
    pub fn set_vec3(&self, key: &str, v: Vec3) -> Result<()> {
        self.set(key, format_vec3(v))
    }

    /// Removes a value the mod set (the embedded or `zrox.toml` value, if any, shows again).
    /// Returns whether it had set one.
    pub fn remove(&self, key: &str) -> Result<bool> {
        let k = mod_key(key)?;
        let mut s = self.g.state.borrow_mut();
        let had = s.storage.saved.remove(&k);
        if had {
            // Rebuild what is seen: everything else, then what is still saved.
            let saved = s.storage.saved.clone();
            s.storage.merged.remove(&k);
            s.storage.merged.merge(saved);
        }
        Ok(had)
    }

    /// The keys directly in a section (`""` for `[mod]` itself) with their values.
    pub fn keys(&self, section: &str) -> Vec<(String, String)> {
        let name = if section.is_empty() { SECTION_MOD.to_string() } else { alloc::format!("{SECTION_MOD}.{}", section.to_ascii_lowercase()) };
        let s = self.g.state.borrow();
        s.storage.merged.keys(&name).into_iter().map(|(k, v)| (k.to_string(), v.to_string())).collect()
    }

    /// The sub-sections of `[mod]` that have values (`"ui"` for `[mod.ui]`).
    pub fn sections(&self) -> Vec<String> {
        let s = self.g.state.borrow();
        s.storage
            .merged
            .sections()
            .into_iter()
            .filter_map(|sec| sec.strip_prefix(SECTION_MOD).and_then(|r| r.strip_prefix('.')))
            .map(String::from)
            .collect()
    }

    /// Writes the values the mod set to `mods\<package>\settings.toml`.
    pub fn save(&self) -> Result<()> {
        let (package, text) = {
            let s = self.g.state.borrow();
            (s.storage.package.clone(), s.storage.saved.to_toml())
        };
        let header = "# Saved by the mod; read on the next start on top of the other settings. Edit freely.\n";
        let data = alloc::format!("{header}{text}");
        write(&package, SETTINGS_FILE, data.as_bytes())?;
        if read(&package, SETTINGS_FILE).as_deref() != Some(data.as_bytes()) {
            return Err(Error::Io("settings file verification failed"));
        }
        Ok(())
    }
}

/// Reads the saved settings file of `package` for the runtime (keeps `[mod...]` and `[keys]`).
/// Returns the settings and complaints.
pub(crate) fn load_saved(package: &str) -> (Config, Vec<String>) {
    let Some(bytes) = read(package, SETTINGS_FILE) else { return (Config::default(), Vec::new()) };
    let (c, p) = Config::parse(&String::from_utf8_lossy(&bytes));
    let mut bad: Vec<String> = p.iter().map(|p| alloc::format!("{SETTINGS_FILE} {p}")).collect();
    let mut kept = Config::default();
    for sec in c.sections() {
        let ours = sec == SECTION_KEYS || sec == SECTION_MOD || sec.starts_with("mod.");
        if !ours {
            bad.push(alloc::format!("{SETTINGS_FILE}: section `[{sec}]` ignored (only [mod...] and [keys] are read there)"));
            continue;
        }
        for (k, v) in c.keys(sec) {
            kept.set(&alloc::format!("{sec}.{k}"), v);
        }
    }
    (kept, bad)
}

// --- The store ------------------------------------------------------------------------------------

/// The mod's persistent key-value store, `mods\<package>\store.txt`. Get it with [`Game::store`].
///
/// Keys and values are any text (keys are case-sensitive, kept in the order first set). Changes are
/// saved about a second after the last one, or at once with [`save`](Store::save).
pub struct Store<'g> {
    g: &'g Game<'g>,
}

impl Store<'_> {
    fn with<R>(&self, f: impl FnOnce(&mut StoreData) -> R) -> R {
        let mut s = self.g.state.borrow_mut();
        f(s.storage.store())
    }

    fn changed(&self) {
        self.g.state.borrow_mut().storage.store_dirty_at = Some(self.g.now);
    }

    pub fn get(&self, key: &str) -> Option<String> {
        self.with(|d| d.get(key).map(String::from))
    }
    pub fn get_i64(&self, key: &str) -> Option<i64> {
        self.get(key)?.trim().parse().ok()
    }
    pub fn get_f64(&self, key: &str) -> Option<f64> {
        self.get(key)?.trim().parse().ok().filter(|f: &f64| f.is_finite())
    }
    pub fn get_bool(&self, key: &str) -> Option<bool> {
        config::parse_bool(&self.get(key)?)
    }
    pub fn get_vec3(&self, key: &str) -> Option<Vec3> {
        parse_vec3(&self.get(key)?)
    }

    /// Sets a value. An empty key is refused.
    pub fn set(&self, key: &str, value: impl core::fmt::Display) -> Result<()> {
        if key.is_empty() {
            return Err(Error::InvalidArgument("an empty store key"));
        }
        let v = value.to_string();
        self.with(|d| d.set(key, &v));
        self.changed();
        Ok(())
    }
    pub fn set_vec3(&self, key: &str, v: Vec3) -> Result<()> {
        self.set(key, format_vec3(v))
    }

    /// Removes a key; returns whether it was there.
    pub fn remove(&self, key: &str) -> bool {
        let had = self.with(|d| d.remove(key));
        if had {
            self.changed();
        }
        had
    }

    /// Every key, in the order first set.
    pub fn keys(&self) -> Vec<String> {
        self.with(|d| d.keys().map(String::from).collect())
    }

    /// The keys starting with `prefix` (e.g. `"teleport."`), with that prefix removed, and values.
    pub fn with_prefix(&self, prefix: &str) -> Vec<(String, String)> {
        self.with(|d| {
            d.entries
                .iter()
                .filter_map(|(k, v)| Some((k.strip_prefix(prefix)?.to_string(), v.clone())))
                .collect()
        })
    }

    /// Writes the store now.
    pub fn save(&self) -> Result<()> {
        let r = self.g.state.borrow_mut().storage.save_store();
        if r.is_ok() {
            self.g.state.borrow_mut().storage.store_dirty_at = None;
        }
        r
    }
}

// --- On Game ---------------------------------------------------------------------------------------

impl<'r> Game<'r> {
    /// The mod's settings, writable (see [`Settings`]).
    pub fn settings(&self) -> Settings<'_> {
        Settings { g: self }
    }

    /// The mod's persistent key-value store (see [`Store`]).
    pub fn store(&self) -> Store<'_> {
        Store { g: self }
    }

    /// Reads a whole file from the mod's folder (`mods\<package>\<path>`, at most 16 MiB).
    pub fn read_mod_file(&self, path: &str) -> Result<Vec<u8>> {
        let rel = clean_path(path)?;
        let package = self.state.borrow().storage.package.clone();
        read(&package, &rel).ok_or(Error::NotFound)
    }

    /// Reads a text file from the mod's folder (invalid UTF-8 is replaced).
    pub fn read_mod_text(&self, path: &str) -> Result<String> {
        Ok(String::from_utf8_lossy(&self.read_mod_file(path)?).into_owned())
    }

    /// Writes (or replaces) a file in the mod's folder, creating folders as needed. A reader sees
    /// the old or the new contents, never half of one.
    pub fn write_mod_file(&self, path: &str, data: &[u8]) -> Result<()> {
        let rel = clean_path(path)?;
        let package = self.state.borrow().storage.package.clone();
        write(&package, &rel, data)
    }

    /// Deletes a file from the mod's folder. Returns whether it is gone.
    pub fn delete_mod_file(&self, path: &str) -> Result<bool> {
        let rel = clean_path(path)?;
        let package = self.state.borrow().storage.package.clone();
        Ok(delete(&package, &rel))
    }

    /// Reads a file of the mod's OLD folder (`mods\<package>` next to the game), whatever folder the
    /// mod uses now: the developer's test steps (do.txt) are put there by the test tools.
    #[cfg(not(test))]
    pub fn legacy_mod_file_read(&self, path: &str) -> Result<Vec<u8>> {
        let rel = clean_path(path)?;
        let package = self.state.borrow().storage.package.clone();
        zrox_rt::sys::read_file(&old_path(&package, &rel), MAX_FILE).ok_or(Error::NotFound)
    }

    /// Replaces a file that is already in the mod's OLD folder (see [`Game::legacy_mod_file_read`]).
    #[cfg(not(test))]
    pub fn legacy_mod_file_write(&self, path: &str, data: &[u8]) -> Result<()> {
        let rel = clean_path(path)?;
        let package = self.state.borrow().storage.package.clone();
        if zrox_rt::sys::write_file_atomic(&old_path(&package, &rel), data) {
            Ok(())
        } else {
            Err(Error::Io("can't write the file"))
        }
    }

    #[cfg(test)]
    pub fn legacy_mod_file_read(&self, path: &str) -> Result<Vec<u8>> {
        clean_path(path)?;
        Err(Error::NotFound)
    }
    #[cfg(test)]
    pub fn legacy_mod_file_write(&self, path: &str, _: &[u8]) -> Result<()> {
        clean_path(path)?;
        Err(Error::NotFound)
    }

    /// The files and folders in a folder of the mod's folder (`""` for the folder itself). Empty if
    /// the folder doesn't exist.
    pub fn mod_files(&self, dir: &str) -> Result<Vec<zrox_rt::sys::DirEntry>> {
        let rel = if dir.is_empty() { String::new() } else { clean_path(dir)? };
        let package = self.state.borrow().storage.package.clone();
        Ok(list(&package, &rel))
    }

    /// The size and last-write time of a file in the mod's folder: a cheap way to see that it is
    /// there or has changed, without reading it. `None` when it is not there (or the game has no
    /// call to ask with).
    pub fn mod_file_stamp(&self, path: &str) -> Option<(u64, u64)> {
        let rel = clean_path(path).ok()?;
        let package = self.state.borrow().storage.package.clone();
        stamp(&package, &rel)
    }

    /// The folder the loader was started from (the release folder), when the loader handed it over
    /// ([`RELEASE_FOLDER_KEY`]; only the embedded settings are read, so no settings file can point
    /// it elsewhere). Its path may name the player: never log or show it.
    pub fn release_folder(&self) -> Option<String> {
        release_folder_now()
    }

    /// Reads a file of the release folder (a plain name, at most 16 MiB).
    #[cfg(not(test))]
    pub fn release_file_read(&self, name: &str) -> Result<Vec<u8>> {
        zrox_rt::sys::read_file(&release_path(name)?, MAX_FILE).ok_or(Error::NotFound)
    }

    /// Writes (or replaces) a file of the release folder; the folder must be there.
    #[cfg(not(test))]
    pub fn release_file_write(&self, name: &str, data: &[u8]) -> Result<()> {
        if zrox_rt::sys::write_file_atomic(&release_path(name)?, data) {
            Ok(())
        } else {
            Err(Error::Io("can't write the file"))
        }
    }

    /// Deletes a file of the release folder. Returns whether it is gone.
    #[cfg(not(test))]
    pub fn release_file_delete(&self, name: &str) -> Result<bool> {
        Ok(zrox_rt::sys::delete_file(&release_path(name)?))
    }

    /// The size and last-write time of a file of the release folder.
    #[cfg(not(test))]
    pub fn release_file_stamp(&self, name: &str) -> Option<(u64, u64)> {
        zrox_rt::sys::file_stamp(&release_path(name).ok()?)
    }

    /// (Tests: there is no release folder.)
    #[cfg(test)]
    pub fn release_file_read(&self, name: &str) -> Result<Vec<u8>> {
        release_name(name)?;
        Err(Error::NotFound)
    }
    #[cfg(test)]
    pub fn release_file_write(&self, name: &str, _: &[u8]) -> Result<()> {
        release_name(name)?;
        Err(Error::NotFound)
    }
    #[cfg(test)]
    pub fn release_file_delete(&self, name: &str) -> Result<bool> {
        release_name(name)?;
        Ok(false)
    }
    #[cfg(test)]
    pub fn release_file_stamp(&self, _: &str) -> Option<(u64, u64)> {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_release_folder_is_a_plain_absolute_folder_from_the_embedded_settings() {
        assert_eq!(plain_folder("C:\\Games\\Z-ROX\\").as_deref(), Some("C:\\Games\\Z-ROX"));
        assert_eq!(plain_folder("d:/a b/c").as_deref(), Some("d:\\a b\\c"));
        assert_eq!(plain_folder("Z:").as_deref(), Some("Z:"));
        for bad in ["", "Games", "\\\\server\\share", "\\\\?\\C:\\x", "C:\\a\\..\\b", "C:\\a\\.\\b", "C:a", "C:\\a*", "C:\\a\\\\b", "C:\\a\nb", "1:\\a", "C:\\a\"b"] {
            assert_eq!(plain_folder(bad), None, "{bad:?}");
        }
        assert!(plain_folder(&alloc::format!("C:\\{}", "a".repeat(300))).is_none());
        // As the loader writes it (the settings' own text) and as it is read back.
        let mut c = Config::default();
        c.set(RELEASE_FOLDER_KEY, "E:\\My stuff\\Z-ROX");
        assert_eq!(release_folder_in(&c.to_text()).as_deref(), Some("E:\\My stuff\\Z-ROX"));
        let mut c = Config::default();
        c.set(RELEASE_FOLDER_KEY, "..\\elsewhere");
        assert_eq!(release_folder_in(&c.to_text()), None);
        assert_eq!(release_folder_in("[mod]\nother = 1\n"), None);
        assert!(release_name("Z-ROX settings.txt").is_ok());
        for bad in ["a\\b.txt", "a/b.txt", "..", "", "x:y"] {
            assert!(release_name(bad).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn the_data_folder_is_a_plain_name_and_the_tests_keep_the_old_folder() {
        assert!(clean_path(DATA_DIR).is_ok() && !DATA_DIR.contains(['\\', '/']));
        assert_eq!(data_dir("zrox-trainer"), None);
        assert_eq!(mod_folder_path("zrox-trainer"), "mods\\zrox-trainer");
    }

    #[test]
    fn paths_stay_in_the_folder() {
        assert_eq!(clean_path("a.txt").unwrap(), "a.txt");
        assert_eq!(clean_path("data/sub\\b.bin").unwrap(), "data\\sub\\b.bin");
        for bad in ["", "/a", "\\a", "../a", "a/../b", "c:/x", "a//b", "a/./b", "x?", "trail.", "nul\0"] {
            assert!(clean_path(bad).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn store_round_trips() {
        let mut d = StoreData::default();
        d.set("teleport.home", "1.5,2,3");
        d.set("note", "tab\there\nnew \\ line");
        d.set("teleport.home", "4,5,6");
        let text = d.to_text();
        assert!(text.starts_with(STORE_HEADER));
        let (e, bad) = StoreData::parse(&text);
        assert_eq!(bad, 0);
        assert_eq!(d, e);
        assert_eq!(e.get("teleport.home"), Some("4,5,6"));
        assert_eq!(e.keys().collect::<Vec<_>>(), vec!["teleport.home", "note"]);
        let (f, bad) = StoreData::parse("# x\nno tab here\nk\tbad \\q escape\nok\tv\r\n");
        assert_eq!(bad, 2);
        assert_eq!(f.get("ok"), Some("v"));
    }

    #[test]
    fn positions() {
        let v = Vec3::new(1.5, -2.0, 30.25);
        assert_eq!(parse_vec3(&format_vec3(v)), Some(v));
        assert_eq!(parse_vec3(" 1 , 2 , 3 "), Some(Vec3::new(1.0, 2.0, 3.0)));
        assert_eq!(parse_vec3("1,2"), None);
        assert_eq!(parse_vec3("1,2,3,4"), None);
        assert_eq!(parse_vec3("1,nan,3"), None);
    }

    #[test]
    fn setting_keys() {
        assert_eq!(mod_key("Speed").unwrap(), "mod.speed");
        assert_eq!(mod_key("ui.color").unwrap(), "mod.ui.color");
        assert!(mod_key("").is_err());
        assert!(mod_key("a..b").is_err());
        assert!(mod_key("a b").is_err());
    }

    #[test]
    fn fresh_install_creates_parent_mods_before_package_and_nested_folders() {
        let mut made: Vec<String> = Vec::new();
        ensure_mod_folders("zrox-trainer", "data\\settings.toml", |dir| {
            if let Some((parent, _)) = dir.rsplit_once('\\') {
                if !made.iter().any(|d| d == parent) { return false; }
            }
            made.push(dir.into()); true
        }).unwrap();
        assert_eq!(made, ["mods", "mods\\zrox-trainer", "mods\\zrox-trainer\\data"]);
    }
}
