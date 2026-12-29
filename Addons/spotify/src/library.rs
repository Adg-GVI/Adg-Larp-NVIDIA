//! What the app offers to play: Liked Songs, the mixes Spotify makes for the user, the playlists and
//! albums played on this device (kept in `playlists.txt`, with those the user wrote there), and the
//! user's own once they signed in for search (`crate::web`). docs/topics/spotify.md "Choosing music".

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use crate::json::Json;
use crate::player::is_cover;
use crate::soloist::Dirs;
use crate::{http, keep};

const FILE: &str = "playlists.txt";
const SEARCHES: &str = "searches.txt";
/// Entries kept: of those played here, and of the recent searches.
const MOST: usize = 60;
const MOST_SEARCHES: usize = 12;
const HEAD: &str = "; What the phone's Spotify app in the game offers to play, the last one played first.\r\n\
    ; To add a playlist, an album or a song: Share, Copy link in Spotify, and paste the link as a line of its own\r\n\
    ; while the game is closed. Its name and its picture come by themselves.\r\n";
/// Spotify's page that says what a link is called; it asks for no account.
const NAMES: &str = "https://open.spotify.com/oembed?url=";
/// What Spotify makes for each user, in the order the app shows them.
const MIXES: [&str; 7] = ["Discover Weekly", "Release Radar", "daylist", "Daily Mix", "On Repeat", "Repeat Rewind", "Your Top Songs"];

pub const LIKED: &str = "Liked Songs";
/// Plays the Liked Songs of whoever is signed in, whatever name is in the middle.
const LIKED_AT: &str = "spotify:user:me:collection";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Liked,
    Playlist,
    Album,
    Artist,
    Show,
    Song,
    Episode,
}

impl Kind {
    fn word(self) -> &'static str {
        match self {
            Kind::Liked | Kind::Playlist => "Playlist",
            Kind::Album => "Album",
            Kind::Artist => "Artist",
            Kind::Show => "Podcast",
            Kind::Song => "Song",
            Kind::Episode => "Episode",
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Entry {
    pub uri: String,
    /// Empty until it is known.
    pub name: String,
    /// The artist, or the playlist's owner.
    pub by: String,
    pub cover: Option<String>,
}

impl Entry {
    pub fn kind(&self) -> Kind {
        // Soloist names the user's Liked Songs by a playlist of Spotify's of that name.
        if self.name == LIKED && self.uri.starts_with("spotify:playlist:37i9dQZ") {
            return Kind::Liked;
        }
        kind(&self.uri).unwrap_or(Kind::Playlist)
    }

    pub fn title(&self) -> &str {
        match self.kind() {
            Kind::Liked => LIKED,
            _ if !self.name.is_empty() => &self.name,
            other => other.word(),
        }
    }

    pub fn about(&self) -> String {
        let word = self.kind().word();
        if self.mix().is_some() {
            format!("{word} • Made for you")
        } else if self.by.is_empty() || self.kind() == Kind::Liked {
            word.to_owned()
        } else {
            format!("{word} • {}", self.by)
        }
    }

    /// Which of [`MIXES`] it is: Spotify's own playlist, by its name or, in another language, by how
    /// the ids of the two weekly and daily ones begin.
    fn mix(&self) -> Option<usize> {
        let id = self.uri.strip_prefix("spotify:playlist:").filter(|id| id.starts_with("37i9dQZ"))?;
        let name = self.name.to_lowercase();
        let by_id = || [("37i9dQZEVXc", 0), ("37i9dQZF1E3", 3)].into_iter().find(|p| id.starts_with(p.0)).map(|p| p.1);
        MIXES.iter().position(|m| name.starts_with(&m.to_lowercase())).or_else(by_id)
    }

    fn rank(&self) -> usize {
        if self.kind() == Kind::Liked { 0 } else { self.mix().map_or(100, |m| m + 1) }
    }

    fn same(&self, other: &Entry) -> bool {
        self.uri == other.uri || (self.kind() == Kind::Liked && other.kind() == Kind::Liked)
    }

    /// Takes what `newer` knows more.
    fn learn(&mut self, newer: &Entry) {
        for (mine, theirs) in [(&mut self.name, &newer.name), (&mut self.by, &newer.by)] {
            if !theirs.is_empty() {
                mine.clone_from(theirs);
            }
        }
        if newer.cover.is_some() {
            self.cover.clone_from(&newer.cover);
        }
    }

    fn line(&self) -> String {
        format!("{}\t{}\t{}\t{}\r\n", self.uri, self.name, self.by, self.cover.as_deref().unwrap_or_default())
    }
}

/// What an address names, if it is one that can be played.
pub fn kind(uri: &str) -> Option<Kind> {
    let rest = uri.strip_prefix("spotify:")?;
    if uri.len() > 200 || !uri.bytes().all(|b| b.is_ascii_alphanumeric() || b":_-.%".contains(&b)) {
        return None;
    }
    if rest == "collection" || rest.starts_with("collection:") || (rest.starts_with("user:") && rest.ends_with(":collection")) {
        return Some(Kind::Liked);
    }
    let (kind, id) = rest.split_once(':')?;
    let known = match kind {
        "playlist" => Kind::Playlist,
        "album" => Kind::Album,
        "artist" => Kind::Artist,
        "show" => Kind::Show,
        "track" => Kind::Song,
        "episode" => Kind::Episode,
        _ => return None,
    };
    (id.len() >= 8 && id.bytes().all(|b| b.is_ascii_alphanumeric())).then_some(known)
}

/// One line of words: names go into a file of lines and tabs.
pub fn plain(name: &str) -> String {
    name.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// A line of the file: an address or a link, then its name, whose it is, and its cover.
fn line(text: &str) -> Option<Entry> {
    let text = text.trim();
    let (what, rest) = text.split_once(char::is_whitespace).unwrap_or((text, ""));
    let uri = match what.strip_prefix("https://open.spotify.com/") {
        None => what.to_owned(),
        // .../intl-de/playlist/<id>?si=...
        Some(path) => {
            let mut parts = path.split(['?', '#']).next()?.split('/').filter(|p| !p.starts_with("intl-"));
            format!("spotify:{}:{}", parts.next()?, parts.next()?)
        }
    };
    kind(&uri)?;
    let mut rest = rest.split('\t');
    let mut next = || plain(rest.next().unwrap_or_default());
    Some(Entry { uri, name: next(), by: next(), cover: Some(next()).filter(|c| is_cover(c)) })
}

fn parse(text: &str, most: usize) -> Vec<Entry> {
    let mut list: Vec<Entry> = Vec::new();
    for e in text.trim_start_matches('\u{feff}').lines().filter_map(line) {
        if list.len() < most && !list.iter().any(|o| o.uri == e.uri) {
            list.push(e);
        }
    }
    list
}

fn read(file: &Path, most: usize) -> Vec<Entry> {
    std::fs::read(file).map_or_else(|_| Vec::new(), |t| parse(&String::from_utf8_lossy(&t), most))
}

fn write(file: &Path, head: &str, list: &[Entry]) {
    let lines: String = list.iter().map(Entry::line).collect();
    if let Err(e) = keep::write(file, format!("{head}{lines}").as_bytes()) {
        tracing::info!("spotify: a list is not written: {e}");
    }
}

#[derive(Default)]
struct Library {
    dir: PathBuf,
    /// Played here, or written into the file by the user.
    list: Vec<Entry>,
    /// The user's own, from their account.
    theirs: Vec<Entry>,
    searches: Vec<Entry>,
    /// Both, as the app shows them.
    all: Arc<Vec<Entry>>,
}

static ALL: Mutex<Option<Library>> = Mutex::new(None);
/// Counts the changes.
static VERSION: AtomicU32 = AtomicU32::new(0);

fn lock() -> MutexGuard<'static, Option<Library>> {
    ALL.lock().unwrap_or_else(PoisonError::into_inner)
}

pub fn version() -> u32 {
    VERSION.load(Ordering::Relaxed)
}

/// Changes the library where `f` says it did, and orders it again.
fn change(f: impl FnOnce(&mut Library) -> bool) {
    if let Some(l) = &mut *lock()
        && f(l)
    {
        l.all = Arc::new(order(&l.list, &l.theirs));
        VERSION.fetch_add(1, Ordering::Relaxed);
    }
}

/// Liked Songs, Spotify's mixes for the user, what was played here, and then the rest of theirs.
fn order(list: &[Entry], theirs: &[Entry]) -> Vec<Entry> {
    let mut all: Vec<Entry> = Vec::new();
    let liked = Entry { uri: LIKED_AT.into(), ..Entry::default() };
    for e in [&liked].into_iter().chain(list).chain(theirs) {
        match all.iter_mut().find(|o| o.same(e)) {
            Some(o) => o.learn(e),
            None => all.push(e.clone()),
        }
    }
    all.sort_by_key(Entry::rank);
    all
}

impl Library {
    fn write(&self) {
        write(&self.dir.join(FILE), HEAD, &self.list);
    }

    /// `is` is played: it goes to the front. Whether the list changed.
    fn played(&mut self, is: &Entry) -> bool {
        if matches!(kind(&is.uri), None | Some(Kind::Song | Kind::Episode)) {
            return false;
        }
        let at = self.list.iter().position(|e| e.uri == is.uri);
        let mut e = at.map_or_else(|| is.clone(), |i| self.list[i].clone());
        e.learn(is);
        if at == Some(0) && self.list[0] == e {
            return false;
        }
        at.map(|i| self.list.remove(i));
        self.list.insert(0, e);
        self.list.truncate(MOST);
        true
    }
}

/// Reads the user's lists, and asks for the names and covers they lack.
pub fn start(dirs: &Dirs) {
    let (list, searches) = (read(&dirs.data.join(FILE), MOST), read(&dirs.data.join(SEARCHES), MOST_SEARCHES));
    tracing::info!("spotify: {} playlists and albums to choose from", list.len());
    *lock() = Some(Library { dir: dirs.data.clone(), all: Arc::new(order(&list, &[])), list, searches, theirs: Vec::new() });
    let _ = std::thread::Builder::new().name("spotify names".into()).spawn(names);
}

/// What Spotify's page says of an address: its name and its cover.
pub fn look_up(uri: &str) -> Option<Entry> {
    let path = uri.strip_prefix("spotify:")?.replace(':', "/");
    let mut page = Vec::new();
    http::get(&format!("{NAMES}https://open.spotify.com/{path}"), 1 << 20, &mut page, &mut |_, _| {}).ok()?;
    let said = Json::parse(&String::from_utf8_lossy(&page))?;
    let name = plain(said.get("title").str());
    let cover = Some(said.get("thumbnail_url").str().to_owned()).filter(|c| is_cover(c));
    (!name.is_empty()).then(|| Entry { uri: uri.to_owned(), name, by: String::new(), cover })
}

/// What could not be looked up is tried again after this long.
const LATER: Duration = Duration::from_secs(300);

/// Fills in names and covers, one after another.
fn names() {
    // How often, and when last: without a network it is asked again later.
    let mut asked: HashMap<String, (u32, Instant)> = HashMap::new();
    loop {
        std::thread::sleep(Duration::from_millis(700));
        let next = {
            let all = lock();
            let due = |uri: &str| asked.get(uri).is_none_or(|a| a.0 < 3 && a.1.elapsed() > LATER);
            let lacks = |e: &&Entry| (e.name.is_empty() || e.cover.is_none()) && e.kind() != Kind::Liked && due(&e.uri);
            all.as_ref().and_then(|l| l.list.iter().chain(&l.searches).find(lacks).map(|e| e.uri.clone()))
        };
        let Some(uri) = next else { continue };
        let found = look_up(&uri);
        // One found is as it is, with a cover or without.
        let tries = asked.get(&uri).map_or(0, |a| a.0) + 1;
        asked.insert(uri.clone(), (if found.is_some() { 3 } else { tries }, Instant::now()));
        if let Some(e) = found {
            change(|l| {
                l.list.iter_mut().chain(&mut l.searches).filter(|o| o.uri == uri).for_each(|o| o.learn(&e));
                l.write();
                true
            });
        }
    }
}

/// What can be chosen, in its order.
pub fn list() -> Arc<Vec<Entry>> {
    lock().as_ref().map(|l| l.all.clone()).unwrap_or_default()
}

pub fn has(uri: &str) -> bool {
    list().iter().any(|e| e.uri == uri)
}

/// Spotify plays from `uri` on this device.
pub fn played(uri: &str, name: &str, cover: Option<String>) {
    let is = Entry { uri: uri.to_owned(), name: plain(name), by: String::new(), cover };
    change(|l| l.played(&is) && { l.write(); true });
}

/// The user's own playlists and albums.
pub fn set_theirs(list: Vec<Entry>) {
    change(|l| std::mem::replace(&mut l.theirs, list) != l.theirs);
}

/// Played by the user somewhere else not long ago: after what was played here.
pub fn heard(list: Vec<Entry>) {
    change(|l| {
        let new: Vec<Entry> = list.into_iter().filter(|e| !l.list.iter().any(|o| o.same(e))).collect();
        let changed = !new.is_empty();
        l.list.extend(new);
        l.list.truncate(MOST);
        if changed {
            l.write();
        }
        changed
    });
}

/// A cover that is not there any more (some addresses end after a day): it is asked for again.
pub fn cover_gone(url: &str) {
    change(|l| {
        let mut any = false;
        for e in l.list.iter_mut().chain(&mut l.theirs).chain(&mut l.searches).filter(|e| e.cover.as_deref() == Some(url)) {
            e.cover = None;
            any = true;
        }
        any
    });
}

/// Those of the library whose name or maker has every word of `text`, each from a word's start.
pub fn matching(text: &str) -> Vec<Entry> {
    let words: Vec<String> = text.to_lowercase().split_whitespace().map(str::to_owned).collect();
    let fits = |e: &&Entry| {
        let own = format!("{} {}", e.title(), e.by).to_lowercase();
        words.iter().all(|w| own.split(|c: char| !c.is_alphanumeric()).chain(own.split_whitespace()).any(|o| o.starts_with(w.as_str())))
    };
    list().iter().filter(fits).cloned().collect()
}

/// What was chosen from a search before, the last first.
pub fn searches() -> Vec<Entry> {
    lock().as_ref().map(|l| l.searches.clone()).unwrap_or_default()
}

/// `e` was chosen from a search.
pub fn searched(e: &Entry) {
    change(|l| {
        l.searches.retain(|o| o.uri != e.uri);
        l.searches.insert(0, Entry { uri: e.uri.clone(), name: plain(&e.name), by: plain(&e.by), cover: e.cover.clone() });
        l.searches.truncate(MOST_SEARCHES);
        write(&l.dir.join(SEARCHES), "; What was chosen from a search in the game, the last first.\r\n", &l.searches);
        true
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    const ID: &str = "37i9dQZF1DXcBWIGoYBM5M";
    const ALBUM: &str = "spotify:album:4aawyAB9vmqN3uQ7FjRGTy";

    fn entry(uri: &str, name: &str) -> Entry {
        Entry { uri: uri.into(), name: name.into(), ..Entry::default() }
    }

    #[test]
    fn links_and_addresses_are_read() {
        let text = format!(
            "\u{feff}; a note\r\nhttps://open.spotify.com/playlist/{ID}?si=abc\r\n{ALBUM}\tMy  Album\tSomebody\thttps://i.scdn.co/image/ab67616d00001e02\r\n\
             https://open.spotify.com/intl-de/track/6rqhFgbbKwnb9MLmUQDhG6 A Name\r\nspotify:playlist:{ID}\ttwice\r\nhttps://example.com/playlist/{ID}\r\nrubbish\r\n"
        );
        let list = parse(&text, 60);
        assert_eq!(
            list.iter().map(|e| (e.kind(), e.name.as_str(), e.by.as_str(), e.cover.is_some())).collect::<Vec<_>>(),
            [(Kind::Playlist, "", "", false), (Kind::Album, "My Album", "Somebody", true), (Kind::Song, "A Name", "", false)]
        );
        assert_eq!((list[0].uri.as_str(), list[0].title()), (format!("spotify:playlist:{ID}").as_str(), "Playlist"));
        assert_eq!(list[1].about(), "Album • Somebody");
        assert_eq!(parse(&list.iter().map(Entry::line).collect::<String>(), 60), list, "read as written");
    }

    #[test]
    fn only_what_plays_is_an_address() {
        assert_eq!(kind("spotify:user:some.one-1:collection"), Some(Kind::Liked));
        for bad in ["", "spotify:", "spotify:playlist:", "spotify:user:x", r#"spotify:album:4aawyAB9"},{"#, "spotify:station:12345678"] {
            assert_eq!(kind(bad), None, "{bad}");
        }
    }

    #[test]
    fn the_last_played_is_first_and_kept() {
        let dir = std::env::current_exe().unwrap().with_file_name(format!("larp-spotify-list-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut l = Library { dir: dir.clone(), ..Library::default() };
        let a = format!("spotify:playlist:{ID}");
        assert!(l.played(&entry(&a, "")) && l.played(&entry(ALBUM, "An Album")) && l.played(&entry(&a, "Road Trip")));
        assert!(!l.played(&entry(&a, "Road Trip")) && !l.played(&entry(&a, "")), "nothing new");
        assert!(!l.played(&entry("spotify:track:6rqhFgbbKwnb9MLmUQDhG6", "a song alone")));
        l.write();
        let again = read(&dir.join(FILE), 60);
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(again, l.list);
        assert_eq!(again.iter().map(Entry::title).collect::<Vec<_>>(), ["Road Trip", "An Album"]);
    }

    #[test]
    fn liked_songs_and_the_mixes_come_first() {
        let list = [entry(ALBUM, "Old"), entry("spotify:user:me:collection", ""), entry("spotify:playlist:37i9dQZEVXcAAAAAAAAAAA", "Dein Mix der Woche")];
        let mut newer = entry(ALBUM, "New");
        newer.cover = Some("https://i.scdn.co/image/ab67616d00001e02".into());
        let theirs = [
            entry("spotify:playlist:37i9dQZEVXbBBBBBBBBBBB", "Release Radar"),
            entry("spotify:playlist:aaaaaaaaaaaaaaaaaaaaaa", "Release Radar"),
            newer,
            entry("spotify:collection", ""),
        ];
        let all = order(&list, &theirs);
        assert_eq!(all.iter().map(Entry::title).collect::<Vec<_>>(), ["Liked Songs", "Dein Mix der Woche", "Release Radar", "New", "Release Radar"]);
        assert_eq!((all[1].about(), all[4].about()), ("Playlist • Made for you".into(), "Playlist".into()));
        assert!(all[3].cover.is_some());
        assert_eq!(order(&[], &[]).iter().map(|e| (e.title(), e.uri.as_str())).collect::<Vec<_>>(), [(LIKED, LIKED_AT)]);
        // Soloist's own name for them is no second one.
        assert_eq!(order(&[entry("spotify:playlist:37i9dQZF1FAAAAAAAAAAAA", LIKED)], &[]).len(), 1);
    }
}
