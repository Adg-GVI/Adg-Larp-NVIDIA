//! C3LIVE: the program outside (docs/topics/live.md "The line"): a socket on this PC alone, on a port Windows picks. The
//! port and a key made at each start stand in the info file; a connection that does not begin with the key is closed, so
//! no web page can use it.
//!
//! A request is a line; the answer `ok <text bytes> <bytes after it>` or `error <text bytes> 0`, then those. Each connection
//! is a thread of its own: one can wait for a landing while another holds the pad.

use std::io::{BufRead, BufReader, Write};
use std::net::{Ipv4Addr, TcpListener, TcpStream};
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

use larp_gpu::livefeed::{self, Feed, Frame, Still, now_us};
use larp_hle::modules::vinput::live as hands;

use crate::page::{ANSWER_MOST, Page};
use crate::watch::{Row, Watch, cells, columns};

/// What an answer holds: its text, and bytes after it.
pub(crate) type Answer = Result<(String, Vec<u8>), String>;

struct Server {
    page: &'static Page,
    watch: &'static Watch,
    key: String,
    /// One command to the trainer at a time is being put there.
    asking: Mutex<()>,
}

/// When the last request came, and after how many seconds without one the game ends (0: never).
static LAST: AtomicU64 = AtomicU64::new(0);
static IDLE_S: AtomicU64 = AtomicU64::new(0);

/// Listens, and says where in `info`. `idle_s`: the game ends once nobody has asked anything for so long.
pub fn start(page: &'static Page, watch: &'static Watch, info: &Path, idle_s: u64) -> Result<u16, String> {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).map_err(|e| format!("no port: {e}"))?;
    let port = listener.local_addr().map_err(|e| format!("no port: {e}"))?.port();
    let key = key();
    if let Some(folder) = info.parent() {
        std::fs::create_dir_all(folder).map_err(|e| format!("{}: {e}", folder.display()))?;
    }
    let said = format!("{{\"port\": {port}, \"key\": \"{key}\", \"pid\": {}}}\n", std::process::id());
    std::fs::write(info, said).map_err(|e| format!("{}: {e}", info.display()))?;
    let server: &'static Server = Box::leak(Box::new(Server { page, watch, key, asking: Mutex::new(()) }));
    std::thread::Builder::new()
        .name("live".into())
        .spawn(move || {
            for stream in listener.incoming().flatten() {
                let _ = std::thread::Builder::new().name("live line".into()).spawn(move || server.line(stream));
            }
        })
        .map_err(|e| format!("no thread: {e}"))?;
    IDLE_S.store(idle_s, Relaxed);
    LAST.store(now_us(), Relaxed);
    std::thread::Builder::new().name("live idle".into()).spawn(idle).map_err(|e| format!("no thread: {e}"))?;
    Ok(port)
}

/// Ends a run nobody drives any more: it would hold the PC for nothing.
fn idle() {
    loop {
        std::thread::sleep(Duration::from_secs(2));
        let (most, last) = (IDLE_S.load(Relaxed), LAST.load(Relaxed));
        if most > 0 && now_us().saturating_sub(last) > most * 1_000_000 {
            tracing::info!(seconds = most, "live: nobody has asked anything for so long: the game ends");
            larp_hle::settings::exit_game();
            return;
        }
    }
}

/// 32 letters nobody can guess: the system's own random seeds.
fn key() -> String {
    use std::hash::{BuildHasher, RandomState};
    let part = || RandomState::new().hash_one(std::process::id());
    format!("{:016x}{:016x}", part(), part())
}

/// The next word as a number.
pub(crate) fn number<T: std::str::FromStr>(words: &mut std::str::SplitWhitespace<'_>, what: &str) -> Result<T, String> {
    let word = words.next().ok_or(format!("{what} is missing"))?;
    word.parse().map_err(|_| format!("{what}: {word} is not a number"))
}

fn frame_line(f: &Frame) -> String {
    let ([w, h], [pw, ph], [x, y, pw2, ph2]) = (f.size, f.picture, f.part);
    format!("{} {} {} {w} {h} {pw} {ph} {x} {y} {pw2} {ph2}", f.number, f.at_us, f.read_us)
}

/// Pictures with their presents: two lines each (the picture's, then the present's cells), and the pixels one after another.
pub(crate) fn pictures(of: &[(std::sync::Arc<Frame>, Option<Row>)]) -> (String, Vec<u8>) {
    let mut bytes = Vec::with_capacity(of.iter().map(|f| f.0.pixels.len()).sum());
    let mut text = String::new();
    for (frame, row) in of {
        text += &frame_line(frame);
        text.push('\n');
        text += &row.as_ref().map(cells).unwrap_or_default();
        text.push('\n');
        bytes.extend_from_slice(&frame.pixels);
    }
    (text, bytes)
}

impl Server {
    fn line(&self, stream: TcpStream) {
        let _ = stream.set_nodelay(true);
        let Ok(reading) = stream.try_clone() else { return };
        // (A line of a request is short: what is longer is no request.)
        let (mut reader, mut stream) = (BufReader::new(reading), stream);
        let mut known = false;
        loop {
            let mut line = Vec::new();
            match std::io::Read::take(&mut reader, 16_384).read_until(b'\n', &mut line) {
                Ok(n) if n > 0 && line.ends_with(b"\n") => {}
                _ => return,
            }
            let line = String::from_utf8_lossy(&line);
            let line = line.trim();
            // (The first line and no other: `key` is a request too.)
            let greeting = !known;
            if greeting {
                known = line.strip_prefix("hello ").is_some_and(|key| key == self.key);
                if !known {
                    return;
                }
            }
            LAST.store(now_us(), Relaxed);
            let answer = if greeting { Ok((columns(), Vec::new())) } else { self.request(line) };
            LAST.store(now_us(), Relaxed);
            let (word, text, bytes) = match answer {
                Ok((text, bytes)) => ("ok", text, bytes),
                Err(e) => ("error", e, Vec::new()),
            };
            let head = format!("{word} {} {}\n{text}", text.len(), bytes.len());
            if stream.write_all(head.as_bytes()).and_then(|()| stream.write_all(&bytes)).is_err() {
                return;
            }
        }
    }

    fn request(&self, line: &str) -> Answer {
        let (op, rest) = line.split_once(char::is_whitespace).unwrap_or((line, ""));
        let mut words = rest.split_whitespace();
        let ok = || Ok((String::new(), Vec::new()));
        match op {
            "state" => Ok((self.state(), Vec::new())),
            // The next present: a loop that steers once a picture.
            "next" => {
                let (after, ms) = (number(&mut words, "the present")?, number(&mut words, "the wait")?);
                let row = self.watch.next(after, ms).ok_or("no present in that time")?;
                Ok((cells(&row), Vec::new()))
            }
            "pad" => {
                let ms = number(&mut words, "the time")?;
                hands::hold_pad(&words.collect::<Vec<_>>().join(" "), ms)?;
                ok()
            }
            "key" => {
                let ms = number(&mut words, "the time")?;
                words.try_for_each(|name| hands::hold_key(name, ms))?;
                ok()
            }
            "pointer" => {
                hands::pointer(rest);
                ok()
            }
            "release" => {
                hands::release();
                ok()
            }
            "do" => {
                let ms = number(&mut words, "the wait")?;
                let text = rest.split_once(char::is_whitespace).map_or("", |(_, t)| t);
                self.ask(text, ms).map(|text| (text, Vec::new()))
            }
            "feed" => {
                let (every, width) = (number(&mut words, "each how many-th")?, number(&mut words, "the width")?);
                livefeed::set_feed(Feed { every, width, interface: words.next() != Some("bare") });
                ok()
            }
            "still" => {
                static ID: AtomicU64 = AtomicU64::new(1);
                let mut part = [0.0f32; 4];
                for v in &mut part {
                    *v = number(&mut words, "the part")?;
                }
                let size = [number(&mut words, "the width")?, number(&mut words, "the height")?];
                let id = ID.fetch_add(1, Relaxed);
                let of = words.next();
                if !livefeed::ask_still(Still { id, part, size, interface: of != Some("bare"), screen: of == Some("screen") }) {
                    return Err("too many stills wait".into());
                }
                let frame = self.watch.still(id, 5_000).ok_or("no still in 5 s: is the title presenting?")?;
                Ok((frame_line(&frame), frame.pixels.clone()))
            }
            "frame" => {
                let (after, ms) = (number(&mut words, "the present")?, number(&mut words, "the wait")?);
                let one = self.watch.next_frame(after, ms).ok_or("no picture in that time")?;
                Ok(pictures(&[one]))
            }
            "frames" => {
                let (from, to, most) = (number(&mut words, "from")?, number(&mut words, "to")?, number::<usize>(&mut words, "how many")?);
                Ok(pictures(&self.watch.frames(from, to, most.min(200))))
            }
            "log" => {
                let rows = self.watch.rows(number(&mut words, "the present")?);
                Ok((rows.iter().map(cells).collect::<Vec<_>>().join("\n"), Vec::new()))
            }
            "flicker" => {
                if words.next() == Some("reset") {
                    self.watch.reset_flicker();
                    return ok();
                }
                let ([w, h], n, mean) = self.watch.flicker();
                Ok((format!("{w} {h} {n}"), mean.iter().flat_map(|v| v.to_le_bytes()).collect()))
            }
            "cuts" => larp_gpu::sixty::live_cuts(rest).map(|now| (now, Vec::new())),
            "mark" => {
                let at = self.watch.last().map_or(0, |r| r.shown.number);
                tracing::info!(present = at, "live: mark: {rest}");
                ok()
            }
            "idle" => {
                IDLE_S.store(number(&mut words, "the seconds")?, Relaxed);
                ok()
            }
            "quit" => {
                tracing::info!("live: asked to end the game");
                // (On a thread of its own: the answer goes out first.)
                let _ = std::thread::Builder::new().name("live quit".into()).spawn(|| {
                    std::thread::sleep(Duration::from_millis(100));
                    larp_hle::settings::exit_game();
                });
                ok()
            }
            _ => crate::tools::request(self.watch, op, rest).unwrap_or_else(|| Err(format!("no request {op}"))),
        }
    }

    /// The last present, and what is said beside it.
    fn state(&self) -> String {
        let feed = livefeed::feed();
        let age = self.watch.state_age().map_or_else(|| "-".into(), |ms| ms.to_string());
        let row = self.watch.last();
        let [w, h] = row.map_or([0, 0], |r| r.shown.picture);
        let first = format!(
            "now_us {} rate {:.1} state_age {age} picture_w {w} picture_h {h} paused {} f10 {} missed {} feed_every {} feed_width {}",
            now_us(),
            self.watch.rate(),
            u8::from(larp_controls::in_pause_menu()),
            u8::from(larp_hle::settings::menu_open()),
            livefeed::missed(),
            feed.every,
            feed.width
        );
        format!("{first}\n{}", row.as_ref().map(cells).unwrap_or_default())
    }

    /// Has the trainer do `text` and waits for its answer. A later command takes an earlier one's place.
    fn ask(&self, text: &str, ms: u64) -> Result<String, String> {
        let number = {
            let _one = self.asking.lock().unwrap_or_else(PoisonError::into_inner);
            // (One it has not looked at yet is not written over: it looks some 30 times a second.)
            let before = Instant::now();
            let taken = |page: &Page| page.asked() == page.taken();
            while !taken(self.page) && before.elapsed() < Duration::from_millis(ms) {
                std::thread::sleep(Duration::from_millis(1));
            }
            if !taken(self.page) {
                return Err(format!("the command before was not taken in {ms} ms: {}", self.why_not()));
            }
            self.page.ask(text)
        };
        let since = Instant::now();
        loop {
            let answered = self.page.answered();
            if answered == number {
                let mut bytes = vec![0u8; ANSWER_MOST];
                let n = self.page.answer_text(&mut bytes);
                let said = String::from_utf8_lossy(&bytes[..n]).into_owned();
                return if said.lines().last().is_some_and(|l| l.starts_with("error: ")) { Err(said) } else { Ok(said) };
            }
            if answered > number || self.page.asked() > number {
                return Err("a later command took its place".into());
            }
            if since.elapsed() >= Duration::from_millis(ms) {
                return Err(format!("no answer in {ms} ms: {}", self.why_not()));
            }
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    fn why_not(&self) -> String {
        match self.watch.state_age() {
            None => "the trainer has not run yet (is the game in play, with the mod menu on?)".into(),
            Some(age) if age > 1_000 => format!("the trainer's last step was {age} ms ago"),
            Some(_) => "it is still being done".into(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Read;

    /// Run c3live2: the greeting was named `key` as the request is, so no key ever reached the game.
    #[test]
    fn the_greeting_comes_once_and_every_request_reaches_its_place() {
        // SAFETY: all zero is a page before it is said to be one.
        let page: &'static Page = Box::leak(unsafe { Box::<Page>::new_zeroed().assume_init() });
        let watch: &'static Watch = Box::leak(Box::new(Watch::new(page)));
        let server: &'static Server = Box::leak(Box::new(Server { page, watch, key: "abc".into(), asking: Mutex::new(()) }));
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let port = listener.local_addr().unwrap().port();
        std::thread::spawn(move || listener.incoming().flatten().for_each(|s| drop(std::thread::spawn(move || server.line(s)))));
        let said = |lines: &str| {
            let mut line = TcpStream::connect((Ipv4Addr::LOCALHOST, port)).unwrap();
            line.write_all(lines.as_bytes()).unwrap();
            line.shutdown(std::net::Shutdown::Write).unwrap();
            let mut answer = String::new();
            let _ = line.read_to_string(&mut answer);
            answer
        };
        assert_eq!(said("key abc\n"), "", "another greeting is no greeting");
        assert_eq!(said("hello abd\n"), "", "nor is another's key");
        assert_eq!(said("hello abc\nkey 50 F10\n"), format!("ok {} 0\n{}ok 0 0\n", columns().len(), columns()));
        assert!(said("hello abc\nkey 50 NoSuch\n").ends_with("no key NoSuch"));
        assert!(said("hello abc\nhello abc\n").contains("error"), "a greeting is no request");
    }
}
