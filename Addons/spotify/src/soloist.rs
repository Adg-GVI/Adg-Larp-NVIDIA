//! Spotify Soloist: Spotify's own headless player, run as a program of its own beside the game.
//! It is fetched from Spotify onto the user's machine (it may not be passed on), holds the user's
//! key and session in its data folder, and is driven over its WebSocket. docs/topics/spotify.md.

use std::io::{Read, Write};
use std::net::SocketAddr;
use std::os::windows::io::AsRawHandle;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, OnceLock, PoisonError};
use std::time::{Duration, Instant};

use anyhow::{Context, Result, bail};

use crate::json::{Json, quoted};
use crate::player::{self, Link, Repeat};
use crate::ws::Ws;
use crate::{http, level, library, radio};

/// Spotify's build for Windows (developer.spotify.com, "Spotify Soloist", Downloads).
const BUILD: &str = "https://soloist-builds.spotifycdn.com/soloist_release_windows_x86_64.zip";
const EXE: &str = "soloist.exe";
/// The build is far smaller; more is not it.
const MOST: u64 = 512 << 20;
/// Soloist's exit code for a build past its 90 days.
const EXPIRED: i32 = 10;
/// The songs it keeps, in MB.
const CACHE_MB: u32 = 1024;
/// How we name ourselves to Spotify: the same in every start, as it asks.
const INTEGRATOR: &str = "larp";
/// A life of Soloist's that counts as a good one.
const LONG: Duration = Duration::from_secs(300);
/// How long another account has to pick the game before the one from before goes on.
const PICK: Duration = Duration::from_secs(180);
/// How long a new key has to bring a sign-in before the one that worked goes on, while nobody else is waited for.
const TRIAL: Duration = Duration::from_secs(60);
/// Of the line Soloist says at a sign-in that its key does not allow. (It keeps any key it is given.)
const NOT_VALID: &[u8] = b"make sure the API key is valid";
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// Where the parts live.
#[derive(Clone, Debug)]
pub struct Dirs {
    /// `<data>\spotify`: our settings, and Soloist's identity, key and session. Private.
    pub data: PathBuf,
    /// `<cache>\spotify`: the program and the songs. May be deleted.
    pub cache: PathBuf,
}

impl Dirs {
    /// `LARP_SPOTIFY_DATA` names another folder for the data: a test's run with the user's own session.
    pub fn new(data: &Path, cache: &Path) -> Dirs {
        let own = std::env::var_os("LARP_SPOTIFY_DATA").filter(|v| !v.is_empty());
        Dirs { data: own.map_or_else(|| data.join("spotify"), PathBuf::from), cache: cache.join("spotify") }
    }

    fn session(&self) -> PathBuf {
        self.data.join("soloist")
    }

    fn program(&self) -> PathBuf {
        self.cache.join("program")
    }

    /// The program, if it is here; another one in its place where `LARP_SPOTIFY_SOLOIST` names it.
    pub fn exe(&self) -> Option<PathBuf> {
        match std::env::var_os("LARP_SPOTIFY_SOLOIST").filter(|v| !v.is_empty()) {
            Some(other) => Some(PathBuf::from(other)).filter(|p| p.is_file()),
            None => find(&self.program(), 3),
        }
    }

    /// Written once a key was given to Soloist; holds nothing of the key.
    fn key_mark(&self) -> PathBuf {
        self.data.join("key-set")
    }

    pub fn has_key(&self) -> bool {
        self.key_mark().is_file()
    }

    /// Where Soloist keeps the key, and where the last one that worked lies while a new one is on trial.
    fn kept_key(&self) -> PathBuf {
        self.session().join("credentials").join("api_key")
    }

    fn key_before(&self) -> PathBuf {
        self.session().join("credentials").join("api_key.before")
    }

    /// There until a sign-in with the key has worked; holds nothing of the key.
    fn trial_mark(&self) -> PathBuf {
        self.data.join("key-new")
    }

    fn key_on_trial(&self) -> bool {
        self.trial_mark().is_file()
    }

    /// The key on trial works: the one before is not needed any more.
    fn key_works(&self) {
        let _ = std::fs::remove_file(self.key_before());
        if std::fs::remove_file(self.trial_mark()).is_ok() {
            tracing::info!("spotify: the new key works");
        }
    }

    /// The key on trial does not work: the one before is Soloist's again (whether there is one).
    fn key_falls(&self) -> bool {
        let back = std::fs::rename(self.key_before(), self.kept_key()).is_ok();
        let _ = std::fs::remove_file(self.trial_mark());
        if !back {
            let _ = std::fs::remove_file(self.kept_key());
            let _ = std::fs::remove_file(self.key_mark());
        }
        back
    }
}

fn find(dir: &Path, deep: usize) -> Option<PathBuf> {
    let at = dir.join(EXE);
    if at.is_file() {
        return Some(at);
    }
    if deep == 0 {
        return None;
    }
    std::fs::read_dir(dir).ok()?.flatten().filter(|e| e.path().is_dir()).find_map(|e| find(&e.path(), deep - 1))
}

/// Whether `key` can be a key: one line of printable ASCII without spaces.
pub fn key_like(key: &str) -> bool {
    (16..=4096).contains(&key.len()) && key.bytes().all(|b| b.is_ascii_graphic())
}

/// Fetches Soloist from Spotify, in place of the one here. `step(done, whole)` in bytes.
pub fn fetch(dirs: &Dirs, step: &mut dyn FnMut(u64, u64)) -> Result<PathBuf> {
    std::fs::create_dir_all(&dirs.cache).with_context(|| format!("creating {}", dirs.cache.display()))?;
    let zip = dirs.cache.join("soloist.zip.part");
    let mut file = std::fs::File::create(&zip).with_context(|| format!("creating {}", zip.display()))?;
    let bytes = http::get(BUILD, MOST, &mut file, step).with_context(|| format!("fetching {BUILD}"))?;
    file.sync_all()?;
    drop(file);
    let part = dirs.cache.join("program.part");
    let _ = std::fs::remove_dir_all(&part);
    std::fs::create_dir_all(&part)?;
    // Windows' own tar reads zip files.
    let tar = PathBuf::from(std::env::var_os("SystemRoot").unwrap_or_default()).join(r"System32\tar.exe");
    let out = Command::new(tar)
        .arg("-xf")
        .arg(&zip)
        .arg("-C")
        .arg(&part)
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .context("unpacking Soloist")?;
    let _ = std::fs::remove_file(&zip);
    if !out.status.success() || find(&part, 3).is_none() {
        let _ = std::fs::remove_dir_all(&part);
        bail!("what came is no Soloist for Windows ({bytes} bytes): {}", String::from_utf8_lossy(&out.stderr).trim());
    }
    let _ = std::fs::remove_dir_all(dirs.program());
    std::fs::rename(&part, dirs.program()).context("putting Soloist in place")?;
    dirs.exe().context("Soloist is not where it was put")
}

/// What Soloist said to a key.
enum Answer {
    Taken,
    /// Nothing: this build is too old to run.
    Expired,
    /// No, and its words for it.
    Refused(String),
}

/// Gives `key` to Soloist, which keeps it in its data folder, right or wrong: that shows at the sign-in, and until then the key
/// is on trial. It goes through standard input: never on a command line, never in a log.
fn set_key(dirs: &Dirs, exe: &Path, key: &str) -> Result<Answer> {
    let key = key.trim();
    if !key_like(key) {
        return Ok(Answer::Refused("a key is one line without spaces".into()));
    }
    std::fs::create_dir_all(dirs.session()).with_context(|| format!("creating {}", dirs.session().display()))?;
    // (One that is on trial itself is not kept: the one before it is.)
    let keep = dirs.has_key() && !dirs.key_on_trial() && dirs.kept_key().is_file();
    if keep {
        std::fs::copy(dirs.kept_key(), dirs.key_before()).context("keeping the key that works")?;
    }
    let mut child = Command::new(exe)
        .args(["setup-api-key", "--data-dir"])
        .arg(dirs.session())
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()
        .context("starting Soloist's key setup")?;
    // (One that ends before it has read the key says why with its exit code.)
    let written = child.stdin.take().context("no way in")?.write_all(format!("{key}\n").as_bytes());
    let out = child.wait_with_output()?;
    if out.status.code() != Some(0) {
        if keep {
            let _ = std::fs::remove_file(dirs.key_before());
        }
        return Ok(match out.status.code() {
            Some(EXPIRED) => Answer::Expired,
            _ => Answer::Refused(last_words(&String::from_utf8_lossy(&out.stderr), key)),
        });
    }
    written?;
    std::fs::write(dirs.trial_mark(), "No sign-in with the new key yet.\r\n")?;
    std::fs::write(dirs.key_mark(), "Soloist has the key (soloist\\); delete this file to give it another.\r\n")?;
    Ok(Answer::Taken)
}

/// The key of a key file: its first line, however Windows' programs wrote it.
fn key_of(file: &[u8]) -> String {
    let text = match file {
        [0xff, 0xfe, rest @ ..] => String::from_utf16_lossy(&rest.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect::<Vec<_>>()),
        [0xef, 0xbb, 0xbf, rest @ ..] => String::from_utf8_lossy(rest).into_owned(),
        all => String::from_utf8_lossy(all).into_owned(),
    };
    text.lines().map(str::trim).find(|l| !l.is_empty()).unwrap_or_default().to_owned()
}

/// Listens to what `child` says until it ends: whether it said [`NOT_VALID`]. Nothing else of it is kept or logged.
fn listen(child: &mut Child) -> Arc<AtomicBool> {
    let heard = Arc::new(AtomicBool::new(false));
    let out = child.stdout.take().map(|s| Box::new(s) as Box<dyn Read + Send>);
    let err = child.stderr.take().map(|s| Box::new(s) as Box<dyn Read + Send>);
    for mut from in out.into_iter().chain(err) {
        let heard = heard.clone();
        let run = move || {
            let (mut got, mut said) = ([0; 4096], Vec::new());
            while let Ok(n @ 1..) = from.read(&mut got) {
                said.extend_from_slice(&got[..n]);
                if said.windows(NOT_VALID.len()).any(|w| w == NOT_VALID) {
                    heard.store(true, Ordering::Release);
                }
                said.drain(..said.len().saturating_sub(NOT_VALID.len()));
            }
        };
        let _ = std::thread::Builder::new().name("spotify words".into()).spawn(run);
    }
    heard
}

/// Soloist's last line, for the log and the page; none of it if a piece of the key is in it.
fn last_words(said: &str, key: &str) -> String {
    let line = said.lines().map(str::trim).rfind(|l| !l.is_empty()).unwrap_or_default();
    let shows = key.as_bytes().windows(6).any(|k| line.as_bytes().windows(6).any(|l| l == k));
    if line.is_empty() || shows { "it gives no reason".into() } else { line.chars().take(200).collect() }
}

// ---- what the user asks for on the add-on's page

/// How the user's key stands, for the page; nothing of the key itself.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Key {
    /// Soloist has one.
    pub taken: bool,
    /// No sign-in with it has worked yet.
    pub trial: bool,
    /// One is here that Soloist has not been given yet.
    pub waits: bool,
    /// The last one did not work: why.
    pub refused: Option<String>,
}

/// What the thread that runs Soloist is to do for the user. (No `Debug`: it holds the key.)
#[derive(Default)]
struct Wish {
    /// The key to use from now on.
    key: Option<String>,
    /// Another account is to pick the game.
    again: bool,
}

struct Desk {
    wish: Wish,
    key: Key,
    /// It waits for another account, and the user wants it to stop that.
    pairing: bool,
    stop: bool,
}

static DESK: Mutex<Desk> = Mutex::new(Desk {
    wish: Wish { key: None, again: false },
    key: Key { taken: false, trial: false, waits: false, refused: None },
    pairing: false,
    stop: false,
});
static ASKED: Condvar = Condvar::new();

fn desk() -> MutexGuard<'static, Desk> {
    DESK.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The key the user pasted: Soloist gets it as soon as it is here, in place of the one it has.
pub fn give_key(key: String) {
    let mut d = desk();
    d.wish.key = Some(key);
    (d.key.waits, d.key.refused) = (true, None);
    ASKED.notify_all();
}

/// Soloist waits for whoever picks the game in their Spotify app next; where it does so already, no longer. Whether it waits.
pub fn connect_again() -> bool {
    let mut d = desk();
    if d.pairing {
        d.stop = true;
        return false;
    }
    d.wish.again = true;
    ASKED.notify_all();
    true
}

/// Whether it waits for another account.
pub fn pairing() -> bool {
    desk().pairing
}

pub fn key() -> Key {
    desk().key.clone()
}

/// Whether the user asked for something that is not looked at yet.
fn asked() -> bool {
    let d = desk();
    d.wish.key.is_some() || d.wish.again
}

impl Wish {
    /// Takes over what the user asked for since; waits for it, `wait` at the longest.
    fn hear(&mut self, wait: Duration) {
        let quiet = |d: &mut Desk| d.wish.key.is_none() && !d.wish.again;
        let (mut d, _) = ASKED.wait_timeout_while(desk(), wait, quiet).unwrap_or_else(PoisonError::into_inner);
        let new = std::mem::take(&mut d.wish);
        self.key = new.key.or(self.key.take());
        self.again |= new.again;
    }
}

/// How the key given to Soloist stands now; one pasted since then still waits.
fn key_stands(dirs: &Dirs, refused: Option<String>) {
    let mut d = desk();
    (d.key.taken, d.key.trial) = (dirs.has_key(), dirs.key_on_trial());
    if d.wish.key.is_none() {
        (d.key.waits, d.key.refused) = (false, refused);
    }
}

/// Whether a new key brought no sign-in where one was to come: of itself where the user has signed in before (`signed_in`),
/// later once Soloist waits for them to pick the game. One who never did takes as long as they take.
fn no_sign_in(after: Duration, link: &Link, signed_in: bool) -> bool {
    signed_in && after > if *link == Link::Unpaired { PICK } else { TRIAL }
}

/// Whether the user has picked the game in their Spotify app before: Soloist keeps the session.
pub fn has_session(dirs: &Dirs) -> bool {
    dirs.data.join("paired").is_file()
}

fn mark_session(dirs: &Dirs) {
    let _ = std::fs::write(dirs.data.join("paired"), "The user picked this device in their Spotify app.\r\n");
}

/// Waits until the user picks `device` in their Spotify app, `wait` at the longest and no longer
/// than `go_on` says; whether they did.
pub fn pair(dirs: &Dirs, exe: &Path, device: &str, wait: Duration, go_on: &mut dyn FnMut() -> bool) -> Result<bool> {
    let mut child = Running(
        Command::new(exe)
            .args(["--device-name", device, "--integrator-name", INTEGRATOR, "--pair", "--data-dir"])
            .arg(dirs.session())
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .creation_flags(CREATE_NO_WINDOW)
            .spawn()
            .context("starting Soloist")?,
    );
    ends_with_us(&child.0);
    let started = Instant::now();
    while started.elapsed() < wait && go_on() {
        match child.0.try_wait()?.map(|s| s.code()) {
            None => std::thread::sleep(Duration::from_millis(200)),
            Some(Some(0)) => {
                mark_session(dirs);
                return Ok(true);
            }
            Some(Some(EXPIRED)) => bail!("this Soloist build is too old"),
            Some(code) => bail!("Soloist ended ({code:?}); is the key right?"),
        }
    }
    Ok(false)
}

/// What the game asks of the music.
#[derive(Clone, Debug, PartialEq)]
pub enum Ask {
    Play,
    Pause,
    Next,
    Previous,
    Seek(i64),
    Volume(i32),
    Shuffle(bool),
    Repeat(Repeat),
    Queue,
    /// The n-th of the next songs, from 1. Its list plays on after it, which its own address would end.
    Skip(usize),
    /// A playlist, an album or a song, by its address.
    Start(String),
}

impl Ask {
    /// For the log: without the address, which can hold the user's name.
    pub fn told(&self) -> String {
        match self {
            Ask::Start(_) => "Start".into(),
            other => format!("{other:?}"),
        }
    }

    /// The commands for it, in order.
    fn commands(&self) -> Vec<String> {
        let plain = |c: &str| format!(r#"{{"type":"command","command":{}}}"#, quoted(c));
        let with = |c: &str, field: &str, value: String| format!(r#"{{"type":"command","command":{},"{field}":{value}}}"#, quoted(c));
        match self {
            Ask::Play => vec![plain("play")],
            Ask::Pause => vec![plain("pause")],
            Ask::Next => vec![plain("skip_next")],
            Ask::Previous => vec![plain("skip_prev")],
            Ask::Seek(ms) => vec![with("seek", "position_ms", (*ms).max(0).to_string())],
            Ask::Volume(v) => vec![with("set_volume", "volume", (*v).clamp(0, 100).to_string())],
            Ask::Shuffle(on) => vec![with("set_shuffle", "enabled", on.to_string())],
            Ask::Repeat(r) => {
                let (context, track) = (("set_repeat_context", *r == Repeat::Context), ("set_repeat_track", *r == Repeat::Track));
                // The one that goes off first, as Soloist's reference has it.
                let order = if *r == Repeat::Track { [context, track] } else { [track, context] };
                order.iter().map(|(c, on)| with(c, "enabled", on.to_string())).collect()
            }
            Ask::Queue => vec![with("get_queue", "limit", player::QUEUE.to_string())],
            Ask::Skip(n) => vec![plain("skip_next"); (*n).min(player::QUEUE)],
            Ask::Start(uri) => vec![with("play", "uri", quoted(uri))],
        }
    }
}

static ASKS: OnceLock<Mutex<Sender<Ask>>> = OnceLock::new();

/// Sends `what` to Soloist, if it runs.
pub fn ask(what: Ask) {
    if let Some(to) = ASKS.get() {
        let _ = to.lock().unwrap_or_else(PoisonError::into_inner).send(what);
    }
}

fn set_link(link: Link) {
    let changed = player::with(|p| std::mem::replace(&mut p.link, link.clone()) != link);
    if changed && !matches!(link, Link::Fetching(_)) {
        tracing::info!("spotify: {link:?}");
    }
}

/// How a life of Soloist's ended.
enum Over {
    /// It did not begin: there is no key.
    NoKey,
    /// The user asked for something that the next one begins with.
    Again,
    /// The key on trial does not work: why.
    WrongKey(&'static str),
    /// Its exit code.
    Ended(i32),
}

/// Runs Soloist for as long as the game runs: fetched if it is not here, given the key of
/// `key_file` if it has none, started again when it ends. Without a key the thread sleeps until
/// the user gives one ([`give_key`]).
pub fn serve(dirs: Dirs, device: String, key_file: Option<PathBuf>) {
    let (to, from) = channel();
    if ASKS.set(Mutex::new(to)).is_err() {
        return;
    }
    let taken = dirs.has_key();
    desk().key = Key { taken, trial: dirs.key_on_trial(), waits: !taken && key_file.is_some(), refused: None };
    let run = move || {
        let (mut fetched, mut failed, mut user) = (false, 0, Wish::default());
        loop {
            // 2 s, 4 s, ... then every minute; at once for what the user asks.
            user.hear(Duration::from_secs(if failed > 0 { (1 << failed.min(6)).min(60) } else { 0 }));
            let began = Instant::now();
            match life(&dirs, &device, key_file.as_deref(), &mut user, &from) {
                Ok(Over::NoKey) => {
                    set_link(Link::NoKey);
                    tracing::info!("spotify: it waits for a key: F10, Addons, Spotify (docs/topics/spotify.md \"Setting it up\")");
                    user.hear(Duration::MAX);
                    (fetched, failed) = (false, 0);
                    continue;
                }
                Ok(Over::Again) => {
                    failed = 0;
                    continue;
                }
                Ok(Over::WrongKey(why)) => {
                    let back = dirs.key_falls();
                    tracing::info!("spotify: the new key does not work: {why}; {}", if back { "the one from before goes on" } else { "there is none now" });
                    key_stands(&dirs, Some(why.into()));
                    failed = 0;
                    continue;
                }
                Ok(Over::Ended(EXPIRED)) if !fetched => {
                    fetched = true;
                    tracing::info!("spotify: Soloist's build has expired; fetching Spotify's current one");
                    let _ = std::fs::remove_dir_all(dirs.program());
                }
                Ok(Over::Ended(EXPIRED)) => {
                    set_link(Link::Failed("Spotify has no current Soloist build".into()));
                    user.hear(Duration::MAX);
                    (fetched, failed) = (false, 0);
                    continue;
                }
                Ok(Over::Ended(code)) => {
                    set_link(Link::Failed(format!("It starts again in a moment. Soloist ended ({code}).")));
                    tracing::warn!("spotify: Soloist ended with {code}; it starts again");
                }
                Err(e) => {
                    set_link(Link::Failed(format!("It tries again in a moment. {e:#}")));
                    tracing::warn!("spotify: {e:#}");
                }
            }
            // One that ran well for long starts again at once, whatever was before.
            failed = if began.elapsed() > LONG { 1 } else { failed + 1 };
        }
    };
    let _ = std::thread::Builder::new().name("spotify".into()).spawn(run);
}

/// One life of Soloist, begun with what the user asked for.
fn life(dirs: &Dirs, device: &str, key_file: Option<&Path>, user: &mut Wish, asks: &Receiver<Ask>) -> Result<Over> {
    // (A file whose key did not work is not tried again in this run.)
    let key_file = key_file.filter(|_| !dirs.has_key() && key().refused.is_none());
    if user.key.is_none() && !dirs.has_key() && key_file.is_none() {
        return Ok(Over::NoKey);
    }
    let exe = match dirs.exe() {
        Some(exe) => exe,
        None => {
            set_link(Link::Fetching(0));
            tracing::info!("spotify: fetching Soloist from {BUILD}");
            fetch(dirs, &mut |done, whole| set_link(Link::Fetching((done * 100 / whole.max(done).max(1)) as u8)))?
        }
    };
    // (Another one may have been pasted meanwhile.)
    user.hear(Duration::ZERO);
    if let Some(key) = &user.key {
        set_link(Link::Starting);
        let answer = set_key(dirs, &exe, key)?;
        if matches!(answer, Answer::Expired) {
            return Ok(Over::Ended(EXPIRED));
        }
        user.key = None;
        if let Answer::Refused(why) = answer {
            tracing::info!("spotify: Soloist did not take the key from the menu: {why}");
            key_stands(dirs, Some(why));
            return Ok(Over::Again);
        }
        tracing::info!("spotify: Soloist has the key from the menu");
        key_stands(dirs, None);
    } else if let Some(file) = key_file {
        let answer = match std::fs::read(file) {
            Ok(text) => set_key(dirs, &exe, &key_of(&text))?,
            Err(e) => Answer::Refused(format!("{} cannot be read ({e})", file.display())),
        };
        match answer {
            Answer::Taken => tracing::info!("spotify: Soloist has the key of {}", file.display()),
            Answer::Expired => return Ok(Over::Ended(EXPIRED)),
            Answer::Refused(why) => {
                tracing::info!("spotify: Soloist did not take the key of {}: {why}", file.display());
                key_stands(dirs, Some(why));
                return Ok(Over::NoKey);
            }
        }
        key_stands(dirs, None);
    }
    if std::mem::take(&mut user.again) {
        set_link(Link::Unpaired);
        desk().pairing = true;
        let picked = pair(dirs, &exe, device, PICK, &mut || !asked() && !desk().stop);
        {
            let mut d = desk();
            (d.pairing, d.stop) = (false, false);
        }
        let picked = picked?;
        tracing::info!("spotify: another account: {}", if picked { "it picked the game" } else { "none picked the game; as before" });
    }
    set_link(Link::Starting);
    let session = dirs.session();
    for stale in ["ws.addr", "ws.port"] {
        let _ = std::fs::remove_file(session.join(stale));
    }
    let songs = dirs.cache.join("songs");
    std::fs::create_dir_all(&songs)?;
    let mut volume = Volume::new(dirs);
    let mut child = Running(
        Command::new(&exe)
            .args(["--device-name", device, "--ws", "127.0.0.1:0", "--integrator-name", INTEGRATOR])
            .args(["--initial-volume", &volume.kept.to_string()])
            .arg("--cache-size")
            .arg(CACHE_MB.to_string())
            .arg("--data-dir")
            .arg(&session)
            .arg("--cache-dir")
            .arg(&songs)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .creation_flags(CREATE_NO_WINDOW)
            .spawn()
            .with_context(|| format!("starting {}", exe.display()))?,
    );
    ends_with_us(&child.0);
    level::set_process(child.0.id());
    let not_valid = listen(&mut child.0);
    let started = Instant::now();
    let mut trial = dirs.key_on_trial();
    // Why the key on trial is not to be used any longer: Soloist says so, or a sign-in that worked before does not come.
    let wrong = || {
        if not_valid.load(Ordering::Acquire) {
            return Some("Spotify did not accept it at the sign-in");
        }
        let late = no_sign_in(started.elapsed(), &player::now().link, has_session(dirs));
        (late && dirs.key_before().is_file()).then_some("no sign-in came of it in time")
    };
    let ended = |trial: bool, code: Option<i32>| {
        // (Its last words may still be on their way.)
        std::thread::sleep(Duration::from_millis(100));
        match wrong() {
            Some(why) if trial => Over::WrongKey(why),
            _ => Over::Ended(code.unwrap_or(-1)),
        }
    };
    let at = loop {
        if let Some(code) = child.0.try_wait()? {
            return Ok(ended(trial, code.code()));
        }
        if trial && let Some(why) = wrong() {
            return Ok(Over::WrongKey(why));
        }
        if asked() {
            return Ok(Over::Again);
        }
        let read = |name: &str| std::fs::read_to_string(session.join(name)).ok();
        if let (Some(addr), Some(port)) = (read("ws.addr"), read("ws.port"))
            && let Ok(at) = format!("{}:{}", addr.trim(), port.trim()).parse::<SocketAddr>()
        {
            break at;
        }
        if started.elapsed() > Duration::from_secs(30) {
            bail!("Soloist opened no WebSocket");
        }
        std::thread::sleep(Duration::from_millis(50));
    };
    let mut ws = Ws::connect(at, Duration::from_millis(30))?;
    tracing::info!("spotify: Soloist runs as \"{device}\" (process {}, up in {} ms)", child.0.id(), started.elapsed().as_millis());
    let (mut radio, mut options) = (radio::Radio::default(), Options::default());
    let mut sign_in = SignIn { known: has_session(dirs), out: None };
    let mut shown = Shown::default();
    // What was asked while nothing ran is stale.
    while asks.try_recv().is_ok() {}
    while !asked() {
        match ws.next() {
            Ok(Some(text)) => {
                event(&text, &mut ws, dirs, &mut sign_in, &mut shown)?;
                for what in options.back(&player::now(), Instant::now()) {
                    tracing::info!("spotify: the new list has it another way; as before: {what:?}");
                    send(&mut ws, &what)?;
                }
            }
            Ok(None) => {}
            Err(e) => {
                // The process says why, if it ended.
                std::thread::sleep(Duration::from_millis(300));
                return match child.0.try_wait()? {
                    Some(code) => Ok(ended(trial, code.code())),
                    None => Err(e.context("Soloist's WebSocket")),
                };
            }
        }
        while let Ok(what) = asks.try_recv() {
            options.asked(&what, &player::now(), Instant::now());
            shown.asked(&what, Instant::now());
            send(&mut ws, &what)?;
        }
        let p = player::now();
        if trial && p.link == Link::Ready {
            trial = false;
            dirs.key_works();
            desk().key.trial = false;
            // From now on Spotify is in the game (where it was not from the start).
            crate::come_alive(dirs);
        }
        if trial && let Some(why) = wrong() {
            return Ok(Over::WrongKey(why));
        }
        if let Some(what) = radio.step(&p, Instant::now()) {
            send(&mut ws, &what)?;
        }
        if sign_in.stays_out(Instant::now()) && p.link == Link::Starting {
            set_link(Link::Unpaired);
        }
        volume.step(&p, Instant::now());
        if let Some(what) = shown.refused(Instant::now()) {
            tracing::info!("spotify: {what} is not to be changed for these songs");
            player::with(|p| {
                (p.shuffle, p.repeat) = shown.told;
                let what = format!("{what} works in playlists and albums.");
                p.trouble = Some(player::Trouble { head: "Not with these songs", what, at: player::unix_ms() });
            });
        }
    }
    Ok(Over::Again)
}

/// At each start Soloist says for a moment that nobody is signed in, also with the session it keeps: the
/// user is asked to connect only if that stays.
#[derive(Debug)]
struct SignIn {
    /// They were signed in before.
    known: bool,
    out: Option<Instant>,
}

impl SignIn {
    /// Where we stand after what Soloist just said.
    fn link(&mut self, before: &Link, said: Link, now: Instant) -> Link {
        if self.known && said == Link::Unpaired && *before == Link::Starting {
            self.out.get_or_insert(now);
            return Link::Starting;
        }
        said
    }

    /// Whether that has now lasted too long; true once.
    fn stays_out(&mut self, now: Instant) -> bool {
        let late = self.out.is_some_and(|since| now.duration_since(since) > Duration::from_secs(10));
        if late {
            self.out = None;
        }
        late
    }
}

/// The volume as the user left it, over Soloist's lives and the games: it starts with the one it is told.
#[derive(Debug)]
struct Volume {
    file: PathBuf,
    kept: i32,
    /// Another one, and since when: kept once it stays.
    new: Option<(i32, Instant)>,
}

impl Volume {
    fn new(dirs: &Dirs) -> Volume {
        let file = dirs.data.join("volume");
        let kept = std::fs::read_to_string(&file).ok().and_then(|v| v.trim().parse().ok()).filter(|v| (0..=100).contains(v));
        Volume { file, kept: kept.unwrap_or(100), new: None }
    }

    fn step(&mut self, p: &player::Player, now: Instant) {
        // Another device's volume is not the game's.
        if p.link != Link::Ready || !p.active || p.volume == self.kept {
            self.new = None;
            return;
        }
        let (volume, since) = *self.new.get_or_insert((p.volume, now));
        if volume != p.volume {
            self.new = Some((p.volume, now));
        } else if now.duration_since(since) > Duration::from_secs(1) {
            (self.kept, self.new) = (volume, None);
            if let Err(e) = crate::keep::write(&self.file, volume.to_string().as_bytes()) {
                tracing::warn!("spotify: the volume is not kept: {e:#}");
            }
        }
    }
}

/// Shuffle and repeat stay as the user has them when another list starts. Spotify remembers shuffle for each
/// list by itself: one that was shuffled once would come on again so, with the button off a moment before,
/// and the other way round. (Repeating one song ends with it.)
#[derive(Debug, Default)]
struct Options(Option<(bool, Option<Repeat>, String, Instant)>);

impl Options {
    fn asked(&mut self, what: &Ask, p: &player::Player, now: Instant) {
        match what {
            Ask::Start(_) => {
                let repeat = (p.repeat != Repeat::Track).then_some(p.repeat);
                self.0 = Some((p.shuffle, repeat, p.context_uri.clone(), now));
            }
            // The user has it another way now.
            Ask::Shuffle(_) | Ask::Repeat(_) => self.0 = None,
            _ => {}
        }
    }

    /// What to ask for once the new list plays.
    fn back(&mut self, p: &player::Player, now: Instant) -> Vec<Ask> {
        let Some((shuffle, repeat, from, at)) = &self.0 else { return Vec::new() };
        let long = now.duration_since(*at);
        // The same list again tells no change: a moment later it is what plays.
        let there = p.context_uri != *from || long > Duration::from_millis(1500);
        if long < Duration::from_secs(15) && !(there && p.status == player::Status::Playing) {
            return Vec::new();
        }
        let mut asks = Vec::new();
        if long < Duration::from_secs(15) {
            asks.extend((*shuffle != p.shuffle).then_some(Ask::Shuffle(*shuffle)));
            asks.extend(repeat.filter(|r| *r != p.repeat).map(Ask::Repeat));
        }
        // What the list has of its own may be told a moment after it plays.
        if !asks.is_empty() || long > Duration::from_secs(3) {
            self.0 = None;
        }
        asks
    }
}

/// Shuffle and repeat, which the app shows as asked at once, against what Soloist tells of them. For the
/// songs that follow one played alone Spotify allows no change: Soloist says yes and does nothing.
#[derive(Debug, Default)]
struct Shown {
    told: (bool, Repeat),
    asked: Option<(Ask, Instant)>,
}

impl Shown {
    fn asked(&mut self, what: &Ask, now: Instant) {
        match what {
            Ask::Shuffle(_) | Ask::Repeat(_) => self.asked = Some((what.clone(), now)),
            // The new list has its own.
            Ask::Start(_) => self.asked = None,
            _ => {}
        }
    }

    /// What of the two was asked for and did not change (it takes Soloist a tenth of a second); once.
    fn refused(&mut self, now: Instant) -> Option<&'static str> {
        let (what, _) = self.asked.take_if(|(_, at)| now.duration_since(*at) > Duration::from_millis(1500))?;
        match what {
            Ask::Shuffle(on) if on != self.told.0 => Some("Shuffle"),
            Ask::Repeat(r) if r != self.told.1 => Some("Repeat"),
            _ => None,
        }
    }
}

/// How the music stands, for the log: nothing of what it is.
fn state(p: &player::Player) -> String {
    let here = if p.active { "here" } else { "not here" };
    format!("{:?} {here}, song {}, volume {}, shuffle {}, repeat {:?}", p.status, p.song, p.volume, p.shuffle, p.repeat)
}

fn event(text: &str, ws: &mut Ws, dirs: &Dirs, sign_in: &mut SignIn, shown: &mut Shown) -> Result<()> {
    let Some(e) = Json::parse(text) else {
        tracing::warn!("spotify: an event of {} bytes is no JSON", text.len());
        return Ok(());
    };
    #[cfg(test)]
    tests::told(&e);
    if e.get("type").str() == "error" {
        let said = e.get("message").str();
        tracing::info!("spotify: Soloist says: {said}");
        player::with(|p| p.trouble = Some(player::Trouble { head: "Spotify could not play that", what: said.to_owned(), at: player::unix_ms() }));
        return Ok(());
    }
    let (before, another, after, from) = player::with(|p| {
        let before = p.link.clone();
        let was = state(p);
        let another = p.take(&e);
        p.link = sign_in.link(&before, std::mem::take(&mut p.link), Instant::now());
        if e.get("options") != &Json::Null {
            shown.told = (p.shuffle, p.repeat);
        }
        if state(p) != was {
            tracing::info!("spotify: now {}, at {:.1} s", state(p), p.place(player::unix_ms()) as f64 / 1000.0);
        }
        let from = (e.get("context") != &Json::Null).then(|| (p.context_uri.clone(), p.context.clone()));
        let from = from.map(|f| (f, player::cover(e.at("context.decorations.visual_identity.cover"), &["default", "small", "large"])));
        (before, another, p.link.clone(), from)
    });
    if let Some(((uri, name), cover)) = from {
        library::played(&uri, &name, cover);
    }
    if before != after {
        tracing::info!("spotify: {after:?}");
        if after == Link::Ready {
            mark_session(dirs);
            ws.send(r#"{"type":"command","command":"get_state"}"#)?;
        }
    }
    if another {
        send(ws, &Ask::Queue)?;
    }
    Ok(())
}

/// Sends `what`; playing takes the music over from the user's other device first.
fn send(ws: &mut Ws, what: &Ask) -> Result<()> {
    let p = player::now();
    if p.link != Link::Ready {
        return Ok(());
    }
    if matches!(what, Ask::Play | Ask::Start(_)) && !p.active {
        ws.send(r#"{"type":"command","command":"activate"}"#)?;
    }
    for command in what.commands() {
        ws.send(&command)?;
    }
    Ok(())
}

/// Soloist's process, ended when this goes.
struct Running(Child);

impl Drop for Running {
    fn drop(&mut self) {
        level::set_process(0);
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// Windows ends `child` when this process ends, however it does: Soloist must not play on after
/// the game, nor hold its data folder when the game starts again.
fn ends_with_us(child: &Child) {
    use windows_sys::Win32::System::JobObjects::{
        AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
        JobObjectExtendedLimitInformation, SetInformationJobObject,
    };
    static JOB: OnceLock<usize> = OnceLock::new();
    // SAFETY: a job of ours, its handle kept open until the process ends (that is the point);
    // the information is of the size and kind named.
    unsafe {
        let job = *JOB.get_or_init(|| {
            let job = CreateJobObjectW(std::ptr::null(), std::ptr::null());
            let mut limits: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = std::mem::zeroed();
            limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            SetInformationJobObject(
                job,
                JobObjectExtendedLimitInformation,
                (&raw const limits).cast(),
                size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
            );
            job as usize
        });
        if AssignProcessToJobObject(job as _, child.as_raw_handle() as _) == 0 {
            tracing::warn!("spotify: Soloist is not tied to the game: {}", std::io::Error::last_os_error());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_commands_are_soloists() {
        assert_eq!(Ask::Play.commands(), [r#"{"type":"command","command":"play"}"#]);
        assert_eq!(Ask::Seek(-5).commands(), [r#"{"type":"command","command":"seek","position_ms":0}"#]);
        assert_eq!(Ask::Skip(2).commands(), [r#"{"type":"command","command":"skip_next"}"#; 2]);
        let start = Ask::Start("spotify:album:4aawyAB9".into());
        assert_eq!(start.commands(), [r#"{"type":"command","command":"play","uri":"spotify:album:4aawyAB9"}"#]);
        assert_eq!((start.told().as_str(), Ask::Seek(1).told().as_str()), ("Start", "Seek(1)"));
        assert_eq!(Ask::Volume(130).commands(), [r#"{"type":"command","command":"set_volume","volume":100}"#]);
        assert_eq!(
            Ask::Repeat(Repeat::Track).commands(),
            [
                r#"{"type":"command","command":"set_repeat_context","enabled":false}"#,
                r#"{"type":"command","command":"set_repeat_track","enabled":true}"#
            ]
        );
        assert_eq!(
            Ask::Repeat(Repeat::Off).commands(),
            [
                r#"{"type":"command","command":"set_repeat_track","enabled":false}"#,
                r#"{"type":"command","command":"set_repeat_context","enabled":false}"#
            ]
        );
        for c in [Ask::Next, Ask::Previous, Ask::Pause, Ask::Queue, Ask::Shuffle(true)].iter().flat_map(Ask::commands) {
            assert!(Json::parse(&c).is_some(), "{c}");
        }
    }

    #[test]
    fn shuffle_and_repeat_stay_with_another_list() {
        use crate::player::{Player, Status};
        let (mut o, t) = (Options::default(), Instant::now());
        let after = |ms| t + Duration::from_millis(ms);
        let list = |uri: &str, shuffle, repeat, status| Player { context_uri: uri.into(), shuffle, repeat, status, ..Player::default() };
        let start = Ask::Start("spotify:album:b".into());
        o.asked(&start, &list("a", true, Repeat::Context, Status::Playing), t);
        assert_eq!(o.back(&list("a", true, Repeat::Context, Status::Playing), after(50)), [], "still the old list");
        assert_eq!(o.back(&list("b", false, Repeat::Off, Status::Buffering), after(80)), []);
        assert_eq!(o.back(&list("b", false, Repeat::Off, Status::Playing), after(200)), [Ask::Shuffle(true), Ask::Repeat(Repeat::Context)]);
        assert_eq!(o.back(&list("b", false, Repeat::Off, Status::Playing), after(300)), [], "once");
        // Off before, and the new list was shuffled once: told a moment after it plays.
        o.asked(&start, &list("a", false, Repeat::Off, Status::Playing), t);
        assert_eq!(o.back(&list("b", false, Repeat::Off, Status::Playing), after(200)), []);
        assert_eq!(o.back(&list("b", true, Repeat::Off, Status::Playing), after(300)), [Ask::Shuffle(false)]);
        // Later it is somebody's wish, on the phone perhaps.
        o.asked(&start, &list("a", false, Repeat::Off, Status::Playing), t);
        assert_eq!(o.back(&list("b", false, Repeat::Off, Status::Playing), after(3100)), []);
        assert_eq!(o.back(&list("b", true, Repeat::Context, Status::Playing), after(3200)), []);
        // One song repeated: that ends.
        o.asked(&start, &list("a", false, Repeat::Track, Status::Playing), t);
        assert_eq!(o.back(&list("b", false, Repeat::Off, Status::Playing), after(200)), []);
        // Turned off by the user before the list played.
        o.asked(&start, &list("a", true, Repeat::Off, Status::Playing), t);
        o.asked(&Ask::Shuffle(false), &list("a", true, Repeat::Off, Status::Playing), after(20));
        assert_eq!(o.back(&list("b", false, Repeat::Off, Status::Playing), after(200)), []);
        // The same list again.
        o.asked(&start, &list("b", true, Repeat::Off, Status::Playing), t);
        assert_eq!(o.back(&list("b", false, Repeat::Off, Status::Playing), after(200)), []);
        assert_eq!(o.back(&list("b", false, Repeat::Off, Status::Playing), after(1600)), [Ask::Shuffle(true)]);
    }

    #[test]
    fn what_spotify_does_not_change_is_shown_as_it_is() {
        let t = Instant::now();
        let after = |ms| t + Duration::from_millis(ms);
        let mut s = Shown::default();
        // Done: told a moment later.
        s.asked(&Ask::Shuffle(true), t);
        s.told = (true, Repeat::Off);
        assert_eq!((s.refused(after(1000)), s.refused(after(1600)), s.refused(after(1700))), (None, None, None));
        // Said yes to, and not done; it is said once.
        s.asked(&Ask::Shuffle(false), t);
        assert_eq!((s.refused(after(1400)), s.refused(after(1600)), s.refused(after(1700))), (None, Some("Shuffle"), None));
        s.asked(&Ask::Repeat(Repeat::Track), t);
        assert_eq!(s.refused(after(1600)), Some("Repeat"));
        // On and off again in one breath, and another list chosen meanwhile.
        s.asked(&Ask::Shuffle(false), t);
        s.asked(&Ask::Shuffle(true), after(80));
        assert_eq!(s.refused(after(1700)), None);
        s.asked(&Ask::Shuffle(false), t);
        s.asked(&Ask::Start("spotify:album:b".into()), after(500));
        assert_eq!(s.refused(after(1700)), None);
    }

    #[test]
    fn who_was_signed_in_is_not_asked_to_connect_at_each_start() {
        let t = Instant::now();
        let after = |s| t + Duration::from_secs(s);
        let mut s = SignIn { known: true, out: None };
        assert_eq!(s.link(&Link::Starting, Link::Unpaired, t), Link::Starting);
        assert!(!s.stays_out(after(1)));
        assert_eq!(s.link(&Link::Starting, Link::Ready, after(1)), Link::Ready);
        // Signed out in the middle of the game.
        assert_eq!(s.link(&Link::Ready, Link::Unpaired, after(5)), Link::Unpaired);
        // The session is no longer any good.
        let mut s = SignIn { known: true, out: None };
        assert_eq!(s.link(&Link::Starting, Link::Unpaired, t), Link::Starting);
        assert_eq!(s.link(&Link::Starting, Link::Unpaired, after(9)), Link::Starting);
        assert!(s.stays_out(after(11)) && !s.stays_out(after(12)));
        assert_eq!(s.link(&Link::Unpaired, Link::Unpaired, after(13)), Link::Unpaired);
        // Never signed in: at once.
        assert_eq!(SignIn { known: false, out: None }.link(&Link::Starting, Link::Unpaired, t), Link::Unpaired);
    }

    #[test]
    fn a_new_key_has_as_long_as_the_user_takes_to_pick_the_game() {
        let s = Duration::from_secs;
        assert_eq!([59, 61].map(|n| no_sign_in(s(n), &Link::Starting, true)), [false, true]);
        assert_eq!([61, 179, 181].map(|n| no_sign_in(s(n), &Link::Unpaired, true)), [false, false, true]);
        assert!(!no_sign_in(s(3600), &Link::Unpaired, false), "never signed in: nothing says the key is wrong");
    }

    #[test]
    fn the_volume_is_kept_for_the_next_start() {
        let data = std::env::temp_dir().join(format!("larp-spotify-volume-{}", std::process::id()));
        std::fs::create_dir_all(&data).unwrap();
        let dirs = Dirs { data: data.clone(), cache: data.clone() };
        let t = Instant::now();
        let after = |ms| t + Duration::from_millis(ms);
        let p = |active, volume| player::Player { link: Link::Ready, active, volume, ..player::Player::default() };
        let mut v = Volume::new(&dirs);
        assert_eq!(v.kept, 100);
        // Another device's, and one on its way down.
        v.step(&p(false, 20), t);
        v.step(&p(false, 20), after(2000));
        v.step(&p(true, 60), after(2100));
        v.step(&p(true, 45), after(3000));
        v.step(&p(true, 45), after(3900));
        assert_eq!(Volume::new(&dirs).kept, 100);
        v.step(&p(true, 45), after(4100));
        assert_eq!(Volume::new(&dirs).kept, 45);
        for bad in ["", "loud", "101", "-1"] {
            std::fs::write(data.join("volume"), bad).unwrap();
            assert_eq!(Volume::new(&dirs).kept, 100, "{bad:?}");
        }
        std::fs::remove_dir_all(&data).unwrap();
    }

    #[test]
    fn soloists_words_never_show_a_piece_of_the_key() {
        let key = "not-a-real-key-0123456789";
        assert_eq!(last_words("starting\nerror: the key is not valid \r\n\n", key), "error: the key is not valid");
        for said in ["", "\n", &format!("no such key: {key}"), "no such key: not-a-re..."] {
            assert_eq!(last_words(said, key), "it gives no reason", "{said}");
        }
        assert_eq!(last_words(&"long ".repeat(100), key).len(), 200);
    }

    #[test]
    fn a_key_file_is_read_however_windows_wrote_it() {
        let key = "not-a-real-key-0123456789";
        let text = format!("\r\n {key} \r\nsecond line\r\n");
        let wide: Vec<u8> = [0xff, 0xfe].into_iter().chain(text.encode_utf16().flat_map(u16::to_le_bytes)).collect();
        let marked: Vec<u8> = [0xef, 0xbb, 0xbf].into_iter().chain(text.bytes()).collect();
        for file in [text.into_bytes(), wide, marked] {
            assert_eq!(key_of(&file), key);
        }
        assert_eq!(key_of(b""), "");
    }

    /// The key that worked is kept until the next one has: over a second one on trial, and back when that fails.
    #[test]
    fn a_key_that_works_is_not_lost_to_one_that_does_not() {
        let data = std::env::temp_dir().join(format!("larp-spotify-trial-{}", std::process::id()));
        let dirs = Dirs { data: data.clone(), cache: data.clone() };
        std::fs::create_dir_all(dirs.kept_key().parent().unwrap()).unwrap();
        // As `set_key` leaves it, without Soloist.
        let give = |key: &str| {
            if dirs.has_key() && !dirs.key_on_trial() {
                std::fs::copy(dirs.kept_key(), dirs.key_before()).unwrap();
            }
            for (file, text) in [(dirs.kept_key(), key), (dirs.trial_mark(), ""), (dirs.key_mark(), "")] {
                std::fs::write(file, text).unwrap();
            }
        };
        let kept = || std::fs::read_to_string(dirs.kept_key()).ok();
        give("first, wrong");
        assert!(!dirs.key_falls() && !dirs.has_key() && !dirs.key_on_trial() && kept().is_none(), "none before it");
        give("right");
        dirs.key_works();
        give("wrong");
        give("wrong too");
        assert!(dirs.key_falls() && dirs.has_key() && !dirs.key_on_trial() && !dirs.key_before().exists());
        assert_eq!(kept().as_deref(), Some("right"));
        std::fs::remove_dir_all(&data).unwrap();
    }

    #[test]
    fn only_one_line_without_spaces_is_a_key() {
        assert!(key_like(&"k".repeat(37)));
        for bad in ["", "short", "two words that are long enough", "ünïcode-is-no-key-at-all"] {
            assert!(!key_like(bad), "{bad}");
        }
    }

    /// Soloist's events as they come, without what names anything of the user's.
    pub(super) fn told(e: &Json) {
        static BEGAN: OnceLock<Instant> = OnceLock::new();
        let at = BEGAN.get_or_init(Instant::now).elapsed().as_millis();
        let short = |v: &Json| v.num().map(|n| format!(" {n}")).or(v.bool().map(|b| format!(" {b}"))).unwrap_or_default();
        let more: Vec<String> = ["is_active", "volume"].iter().map(|k| short(e.get(k))).collect();
        println!(
            "  {at:>6} {} {}{} place{} shuffle{} repeat {:?} {}",
            e.get("type").str(),
            e.get("status").str(),
            more.join(""),
            short(e.at("position.position_ms")),
            short(e.at("options.shuffle")),
            e.at("options.repeat").str(),
            e.get("message").str()
        );
    }

    /// What is asked before the game is the device that plays, a volume key held down, and a choice
    /// of what plays already.
    #[test]
    #[ignore = "plays on the user's account: LARP_SPOTIFY_DATA and LARP_SPOTIFY_SOLOIST name the session and the player"]
    fn the_real_player_at_its_edges() {
        use crate::player::Status;
        let cache = std::env::current_exe().unwrap().with_file_name("larp-spotify-live");
        let dirs = Dirs::new(&cache, &cache);
        assert!(dirs.has_key() && dirs.exe().is_some(), "a session and a player are named");
        level::start();
        serve(dirs, "GTA VI".into(), None);
        let sleep = |ms| std::thread::sleep(Duration::from_millis(ms));
        let say = |what: &str| {
            let p = player::now();
            println!(
                "{what}: active {}, {:?}, volume {}, shuffle {}, {:?}, song {}, place {}, trouble {:?}",
                p.active,
                p.status,
                p.volume,
                p.shuffle,
                p.repeat,
                p.song,
                p.place(player::unix_ms()),
                p.trouble.map(|t| t.what)
            );
        };
        let at = Instant::now();
        while player::now().link != Link::Ready && at.elapsed().as_secs() < 60 {
            sleep(50);
        }
        sleep(4000);
        say("ready");
        let was = player::now();
        if !was.active && matches!(was.status, Status::Playing | Status::Buffering) {
            println!("the user listens on another device: nothing is asked");
            return;
        }
        let other = if was.volume > 50 { was.volume - 10 } else { was.volume + 10 };
        for (what, ask_it, ms) in [
            ("volume, not active", Ask::Volume(other), 2000),
            ("shuffle, not active", Ask::Shuffle(!was.shuffle), 2000),
            ("repeat, not active", Ask::Repeat(Repeat::Track), 2000),
            ("next, not active", Ask::Next, 3000),
            ("seek, not active", Ask::Seek(30_000), 2000),
            ("skip 2, not active", Ask::Skip(2), 3000),
            ("queue, not active", Ask::Queue, 1500),
            ("pause, not active", Ask::Pause, 1500),
            ("play", Ask::Play, 5000),
            ("repeat off", Ask::Repeat(Repeat::Off), 1500),
        ] {
            println!("> {what}");
            ask(ask_it);
            sleep(ms);
            say(what);
        }
        println!("> volume held down, up 60 and back");
        ask(Ask::Volume(20));
        sleep(1500);
        let (mut seen, mut back) = (vec![], 0);
        for v in (5..=16).map(|n| n * 5).chain((4..=15).rev().map(|n| n * 5)) {
            player::with(|p| p.volume = v);
            ask(Ask::Volume(v));
            for _ in 0..10 {
                sleep(5);
                let now = player::now().volume;
                if now != v {
                    back += 1;
                }
                if seen.last() != Some(&now) {
                    seen.push(now);
                }
            }
        }
        println!("shown: {seen:?}; another than asked at {back} of 240 looks");
        sleep(1500);
        say("volume");
        let song = "spotify:track:4PTG3Z6ehGkBFwjybzWkR8";
        for (what, address) in [("a song", song), ("the same song", song), ("an album", "spotify:album:4aawyAB9vmqN3uQ7FjRGTy"), ("the same album", "spotify:album:4aawyAB9vmqN3uQ7FjRGTy")] {
            println!("> {what}");
            ask(Ask::Start(address.into()));
            sleep(4000);
            say(what);
        }
        println!("> what follows a song played alone: Spotify allows no other shuffle there");
        ask(Ask::Start(song.into()));
        sleep(4000);
        ask(Ask::Next);
        sleep(3000);
        let was_on = player::now().shuffle;
        player::with(|p| (p.shuffle, p.trouble) = (!was_on, None));
        ask(Ask::Shuffle(!was_on));
        sleep(2500);
        say("shuffle there");
        assert!(player::now().shuffle == was_on && player::now().trouble.is_some(), "the app says it as it is");
        let repeat = player::now().repeat;
        ask(Ask::Repeat(if repeat == Repeat::Off { Repeat::Context } else { Repeat::Off }));
        sleep(2500);
        say("repeat there");
        println!("> shuffle and repeat, then another list");
        ask(Ask::Start("spotify:album:4aawyAB9vmqN3uQ7FjRGTy".into()));
        sleep(4000);
        ask(Ask::Shuffle(true));
        ask(Ask::Repeat(Repeat::Context));
        sleep(1500);
        ask(Ask::Start("spotify:playlist:37i9dQZF1DXcBWIGoYBM5M".into()));
        sleep(5000);
        say("a playlist");
        let p = player::now();
        assert!(p.shuffle && p.repeat == Repeat::Context, "they stay");
        println!("> both off, then the album that was shuffled a moment ago");
        ask(Ask::Shuffle(false));
        ask(Ask::Repeat(Repeat::Off));
        sleep(1500);
        ask(Ask::Start("spotify:album:4aawyAB9vmqN3uQ7FjRGTy".into()));
        sleep(5000);
        say("the album again");
        let p = player::now();
        assert!(!p.shuffle && p.repeat == Repeat::Off, "off stays off");
        println!("> play and pause in one breath");
        for a in [Ask::Pause, Ask::Play, Ask::Pause] {
            ask(a);
            sleep(80);
        }
        sleep(2000);
        say("paused");
        ask(Ask::Shuffle(was.shuffle));
        ask(Ask::Repeat(was.repeat));
        ask(Ask::Volume(was.volume));
        sleep(1500);
        say("as before");
    }

    /// Every control against the user's own Spotify, which plays for a minute: nothing of it is
    /// assumed, each is waited for in Soloist's own events. docs/topics/spotify.md "Testing".
    #[test]
    #[ignore = "plays on the user's account: LARP_SPOTIFY_DATA and LARP_SPOTIFY_SOLOIST name the session and the player"]
    fn the_real_player_does_what_is_asked() {
        use crate::player::{Player, Status, unix_ms};
        let cache = std::env::current_exe().unwrap().with_file_name("larp-spotify-live");
        let dirs = Dirs::new(&cache, &cache);
        assert!(dirs.has_key() && dirs.exe().is_some(), "a session and a player are named");
        level::start();
        serve(dirs, "GTA VI".into(), None);
        let failed = std::cell::RefCell::new(Vec::new());
        let until = |what: &str, seconds: u64, is: &dyn Fn(&Player) -> bool| {
            let at = Instant::now();
            loop {
                let p = player::now();
                let ok = is(&p);
                if ok || at.elapsed() > Duration::from_secs(seconds) {
                    println!("{} {what}: {} ms", if ok { "ok    " } else { "FAILED" }, at.elapsed().as_millis());
                    if !ok {
                        failed.borrow_mut().push(what.to_owned());
                    }
                    return p;
                }
                std::thread::sleep(Duration::from_millis(20));
            }
        };
        let uri = |p: &Player| p.track.as_ref().map(|t| t.uri.clone()).unwrap_or_default();
        until("signed in", 60, &|p| p.link == Link::Ready);
        let was = until("a song is known", 10, &|p| p.track.is_some());
        ask(Ask::Play);
        let p = until("play", 15, &|p| p.playing() && p.status == Status::Playing && p.track.is_some());
        std::thread::sleep(Duration::from_secs(3));
        until("the place moves on", 5, &|q| q.place(unix_ms()) > p.place_ms as i64 + 2000);
        for v in [30, 75] {
            ask(Ask::Volume(v));
            until(&format!("volume {v}"), 5, &|p| p.volume == v);
        }
        std::thread::sleep(Duration::from_secs(1));
        ask(Ask::Pause);
        until("pause", 5, &|p| p.status == Status::Paused);
        std::thread::sleep(Duration::from_secs(2));
        ask(Ask::Play);
        until("play again", 5, &|p| p.status == Status::Playing);
        ask(Ask::Seek(60_000));
        until("to 1:00", 5, &|p| (59_000..66_000).contains(&p.place(unix_ms())));
        for (what, on) in [("shuffle on", true), ("shuffle off", false)] {
            ask(Ask::Shuffle(on));
            until(what, 5, &|p| p.shuffle == on);
            std::thread::sleep(Duration::from_millis(1500));
        }
        for r in [Repeat::Track, Repeat::Context, Repeat::Off] {
            ask(Ask::Repeat(r));
            until(&format!("repeat {r:?}"), 5, &|p| p.repeat == r);
            std::thread::sleep(Duration::from_millis(1500));
        }
        let first = uri(&player::now());
        ask(Ask::Next);
        let second = uri(&until("next", 8, &|p| uri(p) != first));
        std::thread::sleep(Duration::from_secs(2));
        ask(Ask::Previous);
        until("previous", 8, &|p| uri(p) != second || p.place(unix_ms()) < 1500);
        std::thread::sleep(Duration::from_secs(2));
        ask(Ask::Queue);
        let p = until("the next songs are listed", 8, &|p| p.next.len() > 4);
        println!("       {} of them, all with a title: {}", p.next.len(), p.next.iter().all(|t| !t.title.is_empty() && !t.artist.is_empty()));
        for n in [3, 5] {
            let Some(want) = player::now().next.get(n - 1).cloned() else { continue };
            let from = player::now().context_uri;
            ask(Ask::Skip(n));
            until(&format!("song {n} of the list"), 15, &|p| uri(p) == want.uri && p.playing());
            std::thread::sleep(Duration::from_secs(3));
            until("it is still that one, from the same list", 1, &|p| uri(p) == want.uri && p.context_uri == from);
        }
        let own = if was.context_uri.is_empty() { player::now().context_uri } else { was.context_uri.clone() };
        for (what, address) in [("an album", "spotify:album:4aawyAB9vmqN3uQ7FjRGTy"), ("a playlist", "spotify:playlist:37i9dQZF1DXcBWIGoYBM5M"), ("the list from before", &own)] {
            ask(Ask::Start(address.into()));
            let p = until(what, 15, &|p| p.context_uri == address && p.playing());
            std::thread::sleep(Duration::from_secs(3));
            until("it plays on", 5, &|p| p.playing() && p.place(unix_ms()) > 1000);
            println!("       it has a name: {}, a cover: {}", !player::now().context.is_empty(), p.track.is_some_and(|t| t.cover.is_some()));
        }
        // What a search gives: an artist, a song alone (and what comes after it).
        ask(Ask::Start("spotify:artist:0TnOYISbd1XYRBk9myaseg".into()));
        let theirs = |p: &Player| p.track.as_ref().is_some_and(|t| t.artist.contains("Pitbull"));
        let p = until("an artist", 10, &|p| theirs(p) && p.playing());
        // What it calls the list, without what could name the user.
        let shape: Vec<&str> = p.context_uri.split(':').map(|s| if s.len() > 12 && s != "0TnOYISbd1XYRBk9myaseg" { "…" } else { s }).collect();
        println!("       its list: {}, named {}, {} next", shape.join(":"), !p.context.is_empty(), p.next.len());
        std::thread::sleep(Duration::from_secs(2));
        let song = "spotify:track:4PTG3Z6ehGkBFwjybzWkR8";
        ask(Ask::Start(song.into()));
        let p = until("a song alone", 15, &|p| uri(p) == song && p.playing());
        println!("       its list is itself: {}", p.context_uri == song);
        std::thread::sleep(Duration::from_secs(3));
        ask(Ask::Seek(p.track.as_ref().map_or(0, |t| t.duration_ms) - 4000));
        let at = Instant::now();
        while at.elapsed() < Duration::from_secs(12) && uri(&player::now()) == song {
            std::thread::sleep(Duration::from_millis(100));
        }
        let p = player::now();
        println!("       after its end: another song {}, playing {}, {} next", uri(&p) != song, p.playing(), p.next.len());
        ask(Ask::Start("spotify:user:me:collection".into()));
        until("Liked Songs", 15, &|p| p.context == library::LIKED && p.playing());
        ask(Ask::Start(own.clone()));
        until("the list from before", 15, &|p| p.context_uri == own && p.playing());
        ask(Ask::Shuffle(was.shuffle));
        ask(Ask::Repeat(was.repeat));
        ask(Ask::Volume(if was.volume > 0 { was.volume } else { 60 }));
        // A pause right behind a start would come before the music.
        std::thread::sleep(Duration::from_secs(3));
        ask(Ask::Pause);
        until("paused at the end", 5, &|p| p.status == Status::Paused && p.shuffle == was.shuffle && p.repeat == was.repeat);
        assert!(failed.borrow().is_empty(), "{:?}", failed.borrow());
    }
}
