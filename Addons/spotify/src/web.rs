//! Spotify's Web API, for what Soloist cannot say: search, and the user's own playlists. The user
//! makes a Client ID on Spotify's page, pastes it into the F10 menu and signs in once in their browser (authorization code with
//! PKCE: no secret); what is kept is encrypted by Windows for this user. docs/topics/spotify.md
//! "Search and your playlists".

use std::cell::Cell;
use std::collections::VecDeque;
use std::io::{ErrorKind, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Condvar, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use anyhow::{Context, Result, bail};

use crate::json::Json;
use crate::library::{self, Entry, Kind, plain};
use crate::player::is_cover;
use crate::soloist::Dirs;
use crate::{http, keep};

/// Where the browser comes back to; the user writes it into their app's settings on Spotify's page.
pub const REDIRECT: &str = "http://127.0.0.1:43117/callback";
const PORT: u16 = 43117;
const SCOPES: &str = "playlist-read-private user-library-read user-read-recently-played";
/// The search begins this long after the last letter.
const QUIET: Duration = Duration::from_millis(350);
/// The user's playlists are asked for again this often.
const AGAIN: Duration = Duration::from_secs(600);
/// And this long after it did not work.
const SOON: Duration = Duration::from_secs(30);
/// How long the user has to say yes on Spotify's page.
const YES: Duration = Duration::from_secs(300);

/// A test's own server in place of Spotify's (`LARP_SPOTIFY_WEB=http://127.0.0.1:<port>`).
fn test_server() -> Option<String> {
    std::env::var("LARP_SPOTIFY_WEB").ok().filter(|v| v.starts_with("http://127.0.0.1:"))
}

/// Spotify's two servers.
fn server(which: &str) -> String {
    test_server().unwrap_or_else(|| format!("https://{which}.spotify.com"))
}

/// What the app says about search.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Web {
    /// The user has not signed in.
    #[default]
    Out,
    Ready,
    /// It did not work the last time: why.
    Failed(String),
}

#[derive(Clone, Debug, Default)]
pub struct Search {
    pub web: Web,
    /// What `found` is for.
    pub text: String,
    pub found: Vec<Entry>,
    pub busy: bool,
}

struct State {
    now: Search,
    /// The text to search for, and when it last changed.
    want: Option<(String, Instant)>,
}

static STATE: Mutex<State> =
    Mutex::new(State { now: Search { web: Web::Out, text: String::new(), found: Vec::new(), busy: false }, want: None });
static WAKE: Condvar = Condvar::new();
/// Counts the changes of what [`now`] says.
static VERSION: AtomicU32 = AtomicU32::new(0);

fn lock() -> MutexGuard<'static, State> {
    STATE.lock().unwrap_or_else(PoisonError::into_inner)
}

fn change(f: impl FnOnce(&mut Search)) {
    f(&mut lock().now);
    VERSION.fetch_add(1, Ordering::Relaxed);
}

pub fn now() -> Search {
    lock().now.clone()
}

pub fn version() -> u32 {
    VERSION.load(Ordering::Relaxed)
}

/// Searches for `text` once it stands still; an empty one finds nothing at once.
pub fn search(text: &str) {
    let mut s = lock();
    if text.trim().is_empty() {
        s.want = None;
        (s.now.text, s.now.found, s.now.busy) = (String::new(), Vec::new(), false);
    } else if s.now.web != Web::Out {
        s.want = Some((text.trim().to_owned(), Instant::now()));
        s.now.busy = true;
    }
    drop(s);
    VERSION.fetch_add(1, Ordering::Relaxed);
    WAKE.notify_one();
}

// ---- the session

/// Counts the sessions of this run: only the last one's thread goes on, and writes.
static TURN: AtomicU32 = AtomicU32::new(0);

/// The Client ID and the key to new access: `<data>\spotify\web-session`, encrypted by Windows.
struct Session {
    turn: u32,
    file: PathBuf,
    id: String,
    refresh: String,
    access: String,
    until: Option<Instant>,
}

fn file(dirs: &Dirs) -> PathBuf {
    dirs.data.join("web-session")
}

/// Whether `id` looks like a Client ID: 32 hexadecimal digits.
pub fn id_like(id: &str) -> bool {
    id.len() == 32 && id.bytes().all(|b| b.is_ascii_hexdigit())
}

/// The answer of Spotify's token server to `form`: access, how long, and a new refresh token if any.
fn token(form: &[(&str, &str)]) -> Result<(String, Duration, Option<String>)> {
    let body = form.iter().map(|(k, v)| format!("{k}={}", http::escaped(v))).collect::<Vec<_>>().join("&");
    let a = http::ask("POST", &format!("{}/api/token", server("accounts")), "Content-Type: application/x-www-form-urlencoded\r\n", body.as_bytes())?;
    let said = Json::parse(&String::from_utf8_lossy(&a.body)).unwrap_or(Json::Null);
    if a.status != 200 {
        // Its own word for it (invalid_grant, invalid_client): it holds nothing of the user's.
        bail!("Spotify's sign-in says {} {}", a.status, said.get("error").str());
    }
    let access = said.get("access_token").str();
    if access.is_empty() {
        bail!("Spotify's sign-in gave no access");
    }
    let seconds = said.get("expires_in").num().unwrap_or(3600.0).clamp(60.0, 86400.0) as u64;
    let refresh = said.get("refresh_token").str();
    Ok((access.to_owned(), Duration::from_secs(seconds), (!refresh.is_empty()).then(|| refresh.to_owned())))
}

impl Session {
    fn read(dirs: &Dirs) -> Result<Option<Session>> {
        let (file, turn) = (file(dirs), TURN.fetch_add(1, Ordering::AcqRel) + 1);
        if test_server().is_some() {
            // It takes any, and never sees the user's.
            return Ok(Some(Session { turn, file, id: "test".into(), refresh: "test".into(), access: String::new(), until: None }));
        }
        if !file.is_file() {
            return Ok(None);
        }
        let text = String::from_utf8(keep::open(&std::fs::read(&file)?)?).context("the kept session")?;
        let (id, refresh) = text.split_once('\n').context("the kept session")?;
        Ok(Some(Session { turn, file, id: id.to_owned(), refresh: refresh.to_owned(), access: String::new(), until: None }))
    }

    /// Whether no other has begun since.
    fn is_last(&self) -> bool {
        TURN.load(Ordering::Acquire) == self.turn
    }

    fn write(&self) -> Result<()> {
        keep::write(&self.file, &keep::shut(format!("{}\n{}", self.id, self.refresh).as_bytes())?)?;
        Ok(())
    }

    fn access(&mut self) -> Result<String> {
        if self.until.is_none_or(|t| Instant::now() + Duration::from_secs(60) > t) {
            let (access, long, refresh) = token(&[("grant_type", "refresh_token"), ("refresh_token", &self.refresh), ("client_id", &self.id)])?;
            (self.access, self.until) = (access, Some(Instant::now() + long));
            if let Some(refresh) = refresh
                && refresh != self.refresh
            {
                // The old one stops working.
                self.refresh = refresh;
                if test_server().is_none() && self.is_last() {
                    self.write()?;
                }
            }
        }
        Ok(self.access.clone())
    }

    /// An answer of the Web API to `path`.
    fn get(&mut self, path: &str) -> Result<Json> {
        for more in [true, false] {
            let head = format!("Authorization: Bearer {}\r\n", self.access()?);
            let a = http::ask("GET", &format!("{}/v1/{path}", server("api")), &head, &[])?;
            match a.status {
                200 => return Json::parse(&String::from_utf8_lossy(&a.body)).context("Spotify's answer is no JSON"),
                401 if more => self.until = None,
                429 if more => std::thread::sleep(Duration::from_secs(u64::from(a.retry_after.clamp(1, 20)))),
                429 => bail!("Spotify asks for a pause; try again in a minute"),
                s => {
                    let said = Json::parse(&String::from_utf8_lossy(&a.body)).unwrap_or(Json::Null);
                    bail!("Spotify says {s} {}", said.at("error.message").str());
                }
            }
        }
        bail!("Spotify does not take the sign-in")
    }
}

// ---- asking

/// Starts the thread that asks, if the user has signed in; in place of the one of an earlier sign-in.
pub fn start(dirs: &Dirs) {
    let session = match Session::read(dirs) {
        Ok(Some(s)) => s,
        Ok(None) => {
            tracing::info!("spotify: no search: F10, Addons, Spotify sets it up");
            return;
        }
        Err(e) => {
            tracing::info!("spotify: no search: {e:#}; F10, Addons, Spotify sets it up again");
            return;
        }
    };
    change(|n| n.web = Web::Ready);
    let _ = std::thread::Builder::new().name("spotify web".into()).spawn(move || serve(session));
}

fn serve(mut session: Session) {
    // When the user's lists are asked for the next time.
    let mut lists = Instant::now();
    // What they heard last and the library lacks: its names come one after another, after a search.
    let mut lacks: VecDeque<String> = VecDeque::new();
    while session.is_last() {
        let text = {
            let s = lock();
            let still = s.want.as_ref().map(|w| QUIET.saturating_sub(w.1.elapsed()));
            let (mut s, _) = WAKE.wait_timeout(s, still.unwrap_or(if lacks.is_empty() { Duration::from_secs(1) } else { Duration::ZERO }).max(Duration::from_millis(5))).unwrap_or_else(PoisonError::into_inner);
            s.want.take_if(|w| w.1.elapsed() >= QUIET).map(|w| w.0)
        };
        let searched = text.is_some();
        let result = if let Some(text) = text {
            let started = Instant::now();
            let got = session.get(&format!("search?type=track,artist,album,playlist&limit=10&q={}", http::escaped(&text)));
            got.map(|answer| {
                let found = found(&answer, &text);
                tracing::info!("spotify: a search of {} letters: {} found in {} ms", text.chars().count(), found.len(), started.elapsed().as_millis());
                let more = lock().want.is_some();
                change(|n| {
                    if n.busy {
                        (n.text, n.found) = (text, found);
                    }
                    (n.busy, n.web) = (more, Web::Ready);
                });
            })
        } else if Instant::now() >= lists {
            lists = Instant::now() + SOON;
            theirs(&mut session).and_then(|list| {
                tracing::info!("spotify: {} playlists and albums of the user's", list.len());
                library::set_theirs(list);
                lacks = heard(&mut session)?.into();
                tracing::info!("spotify: {} more they heard last", lacks.len());
                lists = Instant::now() + AGAIN;
                Ok(())
            })
        } else if let Some(uri) = lacks.pop_front() {
            library::heard(library::look_up(&uri).into_iter().collect());
            Ok(())
        } else {
            Ok(())
        };
        if let Err(e) = result {
            let said = format!("{e:#}");
            tracing::info!("spotify: {said}");
            if !session.is_last() {
                return;
            }
            if said.contains("invalid_grant") {
                // Signed out on Spotify's side, or 180 days old: the F10 menu asks for a new one.
                let _ = std::fs::remove_file(&session.file);
                change(|n| (n.web, n.busy) = (Web::Out, false));
                let mut d = doorway();
                if d.1 != SignIn::Waiting {
                    d.1 = SignIn::Refused("Spotify has ended the sign-in. Paste the Client ID once more.".into());
                }
                return;
            }
            if searched {
                change(|n| (n.web, n.busy) = (Web::Failed(said), false));
            }
        }
    }
}

fn names(list: &Json) -> String {
    list.items().iter().map(|a| a.get("name").str()).filter(|n| !n.is_empty()).collect::<Vec<_>>().join(", ")
}

/// The smallest of a list of pictures that is large enough for a row.
fn image(list: &Json) -> Option<String> {
    let wide = |i: &&Json| i.get("width").num().unwrap_or(640.0) as i64;
    let all = list.items().iter().filter(|i| is_cover(i.get("url").str()));
    all.min_by_key(|i| if wide(i) >= 100 { wide(i) } else { 10_000 - wide(i) }).map(|i| i.get("url").str().to_owned())
}

/// A song, an album, an artist or a playlist of the Web API's, if it has an address and a name.
fn entry(i: &Json) -> Option<Entry> {
    let (uri, name) = (i.get("uri").str(), plain(i.get("name").str()));
    let (by, images) = match library::kind(uri)? {
        Kind::Song => (names(i.get("artists")), i.at("album.images")),
        Kind::Album => (names(i.get("artists")), i.get("images")),
        Kind::Playlist => (i.at("owner.display_name").str().to_owned(), i.get("images")),
        _ => (String::new(), i.get("images")),
    };
    (!name.is_empty()).then(|| Entry { uri: uri.to_owned(), name, by: plain(&by), cover: image(images) })
}

/// What an answer to a search holds: songs, artists, albums, playlists; an artist of just the name
/// asked for comes first.
fn found(answer: &Json, text: &str) -> Vec<Entry> {
    let of = |kind: &str, most: usize| answer.at(&format!("{kind}.items")).items().iter().filter_map(entry).take(most).collect::<Vec<_>>();
    let (mut first, others): (Vec<Entry>, Vec<Entry>) =
        of("artists", 4).into_iter().partition(|a| a.name.to_lowercase() == text.to_lowercase());
    first.truncate(1);
    first.extend(of("tracks", 10));
    first.extend(others.into_iter().take(2));
    first.extend(of("albums", 4));
    first.extend(of("playlists", 5));
    first
}

/// The user's playlists and albums.
fn theirs(session: &mut Session) -> Result<Vec<Entry>> {
    let mut all = Vec::new();
    for (path, inner) in [("me/playlists", ""), ("me/albums", "album")] {
        for page in 0..4 {
            let a = session.get(&format!("{path}?limit=50&offset={}", page * 50))?;
            let items = a.get("items").items().iter();
            all.extend(items.filter_map(|i| entry(if inner.is_empty() { i } else { i.get(inner) })));
            if a.get("next").str().is_empty() {
                break;
            }
        }
    }
    Ok(all)
}

/// What the user's last songs came from, on any of their devices: the mixes Spotify makes for them
/// are among these where the other lists lack them.
fn heard(session: &mut Session) -> Result<Vec<String>> {
    let mut all: Vec<String> = Vec::new();
    for i in session.get("me/player/recently-played?limit=50")?.get("items").items() {
        let uri = i.at("context.uri").str();
        let list = matches!(library::kind(uri), Some(Kind::Playlist | Kind::Album | Kind::Artist | Kind::Show));
        if list && !library::has(uri) && !all.iter().any(|u| u == uri) {
            all.push(uri.to_owned());
        }
    }
    Ok(all)
}

// ---- signing in

/// How the sign-in the user began in the F10 menu stands.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum SignIn {
    /// None was begun, or the last one worked.
    #[default]
    None,
    /// Their browser shows Spotify's page.
    Waiting,
    /// It did not work: why.
    Refused(String),
}

/// Counts the sign-ins, and how the last one stands.
static DOORWAY: Mutex<(u32, SignIn)> = Mutex::new((0, SignIn::None));

fn doorway() -> MutexGuard<'static, (u32, SignIn)> {
    DOORWAY.lock().unwrap_or_else(PoisonError::into_inner)
}

pub fn signing_in() -> SignIn {
    doorway().1.clone()
}

/// Signs the user in for the Client ID `id`, on a thread of its own: `open` shows them Spotify's page (whether it could),
/// and search works once they said yes there. In place of a sign-in that still waits.
pub fn connect(dirs: &Dirs, id: String, open: fn(&str) -> bool) {
    let turn = {
        let mut d = doorway();
        *d = (d.0.wrapping_add(1), SignIn::Waiting);
        d.0
    };
    let dirs = dirs.clone();
    let run = move || {
        // The one before leaves its port first.
        static ONE: Mutex<()> = Mutex::new(());
        let _one = ONE.lock().unwrap_or_else(PoisonError::into_inner);
        let shown = Cell::new(true);
        let last = || doorway().0 == turn;
        let result = sign_in(&dirs, &id, &|page| shown.set(open(page)), YES, &mut || shown.get() && last());
        if !last() {
            return;
        }
        let stands = match result {
            Ok(true) => {
                start(&dirs);
                SignIn::None
            }
            Ok(false) if !shown.get() => SignIn::Refused("Your browser did not open.".into()),
            Ok(false) => SignIn::Refused(format!("Nobody said yes on Spotify's page within {} minutes.", YES.as_secs() / 60)),
            Err(e) => SignIn::Refused(format!("{e:#}.")),
        };
        tracing::info!("spotify: the sign-in for search: {}", if let SignIn::Refused(why) = &stands { why.as_str() } else { "done" });
        doorway().1 = stands;
    };
    let _ = std::thread::Builder::new().name("spotify sign-in".into()).spawn(run);
}

/// Signs the user in for `id`: `open` shows them Spotify's page, and they say yes there. Whether
/// they did, `wait` at the longest and no longer than `go_on` says.
fn sign_in(dirs: &Dirs, id: &str, open: &dyn Fn(&str), wait: Duration, go_on: &mut dyn FnMut() -> bool) -> Result<bool> {
    // Another port does too, if this one is taken: Spotify looks at the path alone on this address.
    let server_here = TcpListener::bind(("127.0.0.1", PORT)).or_else(|_| TcpListener::bind(("127.0.0.1", 0))).context("waiting for the browser")?;
    server_here.set_nonblocking(true)?;
    let back = format!("http://127.0.0.1:{}/callback", server_here.local_addr()?.port());
    let (verifier, state) = (keep::random(48)?, keep::random(18)?);
    open(&format!(
        "{}/authorize?response_type=code&client_id={id}&scope={}&redirect_uri={}&state={state}&code_challenge_method=S256&code_challenge={}",
        server("accounts"),
        http::escaped(SCOPES),
        http::escaped(&back),
        keep::base64url(&keep::sha256(verifier.as_bytes())?),
    ));
    let started = Instant::now();
    while started.elapsed() < wait && go_on() {
        let stream = match server_here.accept() {
            Ok((s, _)) => s,
            Err(e) if e.kind() == ErrorKind::WouldBlock => {
                std::thread::sleep(Duration::from_millis(100));
                continue;
            }
            Err(e) => return Err(e.into()),
        };
        let Some(code) = answer(stream, &state)? else { continue };
        let (_, _, refresh) = token(&[
            ("grant_type", "authorization_code"),
            ("code", &code),
            ("redirect_uri", &back),
            ("client_id", id),
            ("code_verifier", &verifier),
        ])?;
        std::fs::create_dir_all(&dirs.data)?;
        let refresh = refresh.context("Spotify gave nothing to keep")?;
        Session { turn: 0, file: file(dirs), id: id.to_owned(), refresh, access: String::new(), until: None }.write()?;
        return Ok(true);
    }
    Ok(false)
}

/// Reads the browser's request and answers it: the code Spotify sent with it, if it is ours.
fn answer(mut s: TcpStream, state: &str) -> Result<Option<String>> {
    s.set_nonblocking(false)?;
    s.set_read_timeout(Some(Duration::from_secs(3)))?;
    s.set_write_timeout(Some(Duration::from_secs(3)))?;
    let mut got = Vec::new();
    let mut part = [0; 4096];
    while !got.windows(4).any(|w| w == b"\r\n\r\n") && got.len() < 32768 {
        match s.read(&mut part) {
            Ok(n) if n > 0 => got.extend_from_slice(&part[..n]),
            _ => break,
        }
    }
    let text = String::from_utf8_lossy(&got).into_owned();
    let asked = text.strip_prefix("GET ").and_then(|t| t.split(' ').next()).unwrap_or_default();
    let query = asked.strip_prefix("/callback?");
    let field = |name: &str| {
        let pairs = query.unwrap_or_default().split('&').filter_map(|p| p.split_once('='));
        pairs.into_iter().find(|p| p.0 == name).map(|p| http::unescaped(p.1)).unwrap_or_default()
    };
    let ours = query.is_some() && field("state") == state;
    let (code, error) = (field("code"), field("error"));
    let said = match () {
        () if !ours => "This is not the page you are looking for.",
        () if !code.is_empty() => "Your Spotify search is connected. You can close this page and go back to the game's window.",
        () => "Spotify was not connected. You can close this page.",
    };
    let page = format!("<!doctype html><meta charset=utf-8><title>GTA VI</title><body style=\"font:20px sans-serif;margin:80px\"><p>{said}</p>");
    let _ = write!(
        s,
        "HTTP/1.1 {}\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{page}",
        if ours { "200 OK" } else { "404 Not Found" },
        page.len()
    );
    if ours && code.is_empty() {
        bail!("not allowed on Spotify's page ({})", error.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '_').take(40).collect::<String>());
    }
    Ok(ours.then_some(code))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_search_is_read() {
        let song = r#"{"uri":"spotify:track:6rqhFgbbKwnb9MLmUQDhG6","name":"A Song","artists":[{"name":"One"},{"name":"Two"}],"album":{"images":[
            {"url":"https://i.scdn.co/image/large640","width":640},{"url":"https://i.scdn.co/image/right300","width":300},{"url":"https://i.scdn.co/image/small064","width":64}]}}"#;
        let text = format!(
            r#"{{"tracks":{{"items":[{song},null,{{"uri":"spotify:local:x","name":"no"}}]}},
            "artists":{{"items":[{{"uri":"spotify:artist:0TnOYISbd1XYRBk9myaseg","name":"Another"}},{{"uri":"spotify:artist:0TnOYISbd1XYRBk9myasef","name":"The ONE"}}]}},
            "albums":{{"items":[{{"uri":"spotify:album:4aawyAB9vmqN3uQ7FjRGTy","name":"An Album","artists":[{{"name":"One"}}]}}]}},
            "playlists":{{"items":[null,{{"uri":"spotify:playlist:37i9dQZF1DXcBWIGoYBM5M","name":"A List","owner":{{"display_name":"Somebody"}}}}]}}}}"#
        );
        let all = found(&Json::parse(&text).unwrap(), "the one");
        assert_eq!(all[1].cover.as_deref(), Some("https://i.scdn.co/image/right300"));
        let all: Vec<(&str, String)> = all.iter().map(|e| (e.title(), e.about())).collect();
        let is = [("The ONE", "Artist"), ("A Song", "Song • One, Two"), ("Another", "Artist"), ("An Album", "Album • One"), ("A List", "Playlist • Somebody")];
        assert_eq!(all, is.map(|(title, about)| (title, about.to_owned())));
    }

    #[test]
    fn the_browsers_answer_counts_only_with_our_state() {
        let server = TcpListener::bind("127.0.0.1:0").unwrap();
        let at = server.local_addr().unwrap();
        let ask = |path: &str| {
            let mut c = TcpStream::connect(at).unwrap();
            write!(c, "GET {path} HTTP/1.1\r\nHost: x\r\n\r\n").unwrap();
            let got = answer(server.accept().unwrap().0, "st-1");
            let mut page = String::new();
            c.read_to_string(&mut page).unwrap();
            (got.map_err(|e| e.to_string()), page.contains("200 OK"))
        };
        assert_eq!(ask("/callback?code=AQ%2Db_1&state=st-1"), (Ok(Some("AQ-b_1".into())), true));
        assert_eq!(ask("/callback?code=AQ&state=other"), (Ok(None), false));
        assert_eq!(ask("/favicon.ico"), (Ok(None), false));
        assert_eq!(ask("/callback?error=access_denied&state=st-1"), (Err("not allowed on Spotify's page (access_denied)".into()), true));
    }

    /// With the user's own sign-in (`LARP_SPOTIFY_DATA`): a search, their lists, and which of the
    /// mixes Spotify makes for them are named in these. Only numbers and Spotify's own names are shown.
    #[test]
    #[ignore = "asks Spotify with the session in the folder LARP_SPOTIFY_DATA names"]
    fn the_users_own_search_answers() {
        let dirs = Dirs::new(std::path::Path::new("."), std::path::Path::new("."));
        assert!(test_server().is_none(), "Spotify itself");
        let mut session = Session::read(&dirs).unwrap().expect("signed in");
        for text in ["never gonna give you up", "Pitbull"] {
            let answer = session.get(&format!("search?type=track,artist,album,playlist&limit=10&q={}", http::escaped(text))).unwrap();
            let found = found(&answer, text);
            println!("a search for {text}: {} found, first {}: {}", found.len(), found[0].about(), found[0].title());
            assert!(found.len() > 5);
        }
        let theirs = theirs(&mut session).unwrap();
        let heard: Vec<Entry> = heard(&mut session).unwrap().iter().filter_map(|uri| library::look_up(uri)).collect();
        let mixes = |l: &[Entry]| l.iter().filter(|e| e.about().ends_with("Made for you")).map(|e| e.title().to_owned()).collect::<Vec<_>>();
        println!("theirs: {}, mixes among them {:?}; heard last: {}, mixes {:?}", theirs.len(), mixes(&theirs), heard.len(), mixes(&heard));
    }

    #[test]
    fn a_client_id_is_32_digits() {
        assert!(id_like("0123456789abcdef0123456789ABCDEF"));
        assert!(!id_like("0123456789abcdef0123456789abcde") && !id_like("0123456789abcdef0123456789abcdeg"));
    }
}
