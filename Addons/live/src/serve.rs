//! C3LIVE: the program outside (docs/topics/live.md "The line"): a socket on this PC alone, on a port Windows picks. The
//! port and a key made at each start stand in the info file; a connection that does not begin with the key is closed, so
//! no web page can use it.
//!
//! A request is a line; the answer `ok <text bytes> <bytes after it>` or `error <text bytes> 0`, then those. Each connection
//! is a thread of its own: one can wait for a landing while another holds the pad.
//!
//! C3HUNT: a connection that asked for it (`shared on`) gets answers of more than 16 KB in memory it shares with us
//! ([`crate::shared`]): `ok 0 0 <text bytes> <bytes after it> <the memory's name>`, and nothing behind the line.

use std::io::{BufRead, BufReader, Write};
use std::net::{Ipv4Addr, TcpListener, TcpStream};
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use larp_gpu::livefeed::{self, Feed, Frame, Still, now_us};
use larp_hle::modules::vinput::live as hands;

use crate::page::{ANSWER_MOST, Page};
use crate::shared::{self, Shared};
use crate::watch::{Row, Watch, cells, columns};

/// What an answer holds: its text, and the bytes after it, piece by piece.
pub(crate) type Answer = Result<(String, Vec<Bytes>), String>;

/// A piece of an answer's bytes. A picture goes out from where it is kept.
pub(crate) enum Bytes {
    Own(Vec<u8>),
    Of(Arc<Frame>),
}

impl std::ops::Deref for Bytes {
    type Target = [u8];

    fn deref(&self) -> &[u8] {
        match self {
            Bytes::Own(bytes) => bytes,
            Bytes::Of(frame) => &frame.pixels,
        }
    }
}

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

/// Ends a run nobody drives any more: it would hold the PC for nothing. C3HUNT: and says every 6 s which way the big answers
/// went, if there were any: beside the lines of what stood meanwhile (`c3ch3 stood`).
fn idle() {
    let (mut turn, mut said) = (0u32, [[0u64; 2]; 2]);
    loop {
        std::thread::sleep(Duration::from_secs(2));
        turn += 1;
        let now = shared::so_far();
        if turn.is_multiple_of(3) && now != said {
            let [[by_memory, memory], [by_socket, socket]] = [0, 1].map(|by| [0, 1].map(|of| now[by][of] - said[by][of]));
            tracing::info!(by_memory, memory_mb = memory >> 20, by_socket, socket_mb = socket >> 20, "live: big answers in the last seconds");
            said = now;
        }
        let (most, last) = (IDLE_S.load(Relaxed), LAST.load(Relaxed));
        if most > 0 && now_us().saturating_sub(last) > most * 1_000_000 {
            tracing::info!(seconds = most, "live: nobody has asked anything for so long: the game ends");
            larp_hle::settings::exit_game();
            return;
        }
    }
}

/// 32 letters nobody can guess: the system's own random seeds.
pub(crate) fn key() -> String {
    use std::hash::{BuildHasher, RandomState};
    let part = || RandomState::new().hash_one(std::process::id());
    format!("{:016x}{:016x}", part(), part())
}

/// The next word as a number.
pub(crate) fn number<T: std::str::FromStr>(words: &mut std::str::SplitWhitespace<'_>, what: &str) -> Result<T, String> {
    let word = words.next().ok_or(format!("{what} is missing"))?;
    word.parse().map_err(|_| format!("{what}: {word} is not a number"))
}

/// Whether one of the commands puts the player, or our own camera as it is, elsewhere at once. (`cam x y z ...` makes a camera
/// of its own for a jump, which the title marks; one that glides there does not jump.)
fn puts_elsewhere(commands: &str) -> bool {
    commands.split(';').any(|one| {
        let mut words = one.split_whitespace();
        matches!((words.next(), words.next()), (Some("tp" | "put"), _) | (Some("cam"), Some("on")))
    })
}

fn frame_line(f: &Frame) -> String {
    let ([w, h], [pw, ph], [x, y, pw2, ph2]) = (f.size, f.picture, f.part);
    format!("{} {} {} {w} {h} {pw} {ph} {x} {y} {pw2} {ph2}", f.number, f.at_us, f.read_us)
}

/// Pictures with their presents: two lines each (the picture's, then the present's cells), and the pixels one after another.
pub(crate) fn pictures(of: &[(Arc<Frame>, Option<Row>)]) -> (String, Vec<Bytes>) {
    let mut text = String::new();
    for (frame, row) in of {
        text += &frame_line(frame);
        text.push('\n');
        text += &row.as_ref().map(cells).unwrap_or_default();
        text.push('\n');
    }
    (text, of.iter().map(|f| Bytes::Of(f.0.clone())).collect())
}

/// An answer on its way: beside the line where this connection has memory for it and it is a big one, else by the socket.
fn send(stream: &mut TcpStream, shared: &mut Option<Shared>, word: &str, text: &str, bytes: &[Bytes]) -> std::io::Result<()> {
    let n = bytes.iter().map(|b| b.len()).sum::<usize>();
    let big = text.len() + n > shared::LEAST;
    if let Some(memory) = shared.as_mut().filter(|_| big) {
        match memory.lay(text, bytes) {
            Ok(name) => {
                shared::count(false, text.len() + n);
                return stream.write_all(format!("{word} 0 0 {} {n} {name}\n", text.len()).as_bytes());
            }
            // (Its reader takes either way at any time.)
            Err(e) => tracing::warn!("live: an answer of {} bytes goes by the socket: {e}", text.len() + n),
        }
    }
    if big {
        shared::count(true, text.len() + n);
    }
    stream.write_all(format!("{word} {} {n}\n{text}", text.len()).as_bytes())?;
    bytes.iter().try_for_each(|b| stream.write_all(b))
}

impl Server {
    fn line(&self, stream: TcpStream) {
        let _ = stream.set_nodelay(true);
        let Ok(reading) = stream.try_clone() else { return };
        // (A line of a request is short: what is longer is no request.)
        let (mut reader, mut stream) = (BufReader::new(reading), stream);
        let mut known = false;
        let mut shared: Option<Shared> = None;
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
            let answer = match line {
                _ if greeting => Ok((columns(), Vec::new())),
                // C3HUNT: this connection's own, so no request of [`Server::request`].
                "shared on" => Shared::new().map(|new| (shared.insert(new).told(), Vec::new())),
                "shared off" => {
                    shared = None;
                    Ok((String::new(), Vec::new()))
                }
                _ => self.request(line),
            };
            LAST.store(now_us(), Relaxed);
            let (word, text, bytes) = match answer {
                Ok((text, bytes)) => ("ok", text, bytes),
                Err(e) => ("error", e, Vec::new()),
            };
            if send(&mut stream, &mut shared, word, &text, &bytes).is_err() {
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
                // C3HUNT: the title marks no cut where its own camera jumps with the player.
                let _jumps = puts_elsewhere(text).then(larp_hle::camcuts::Expected::new);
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
                Ok((frame_line(&frame), vec![Bytes::Of(frame)]))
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
                Ok((format!("{w} {h} {n}"), vec![Bytes::Own(mean.iter().flat_map(|v| v.to_le_bytes()).collect())]))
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
        let [[big_shared, big_shared_mb], [big_socket, big_socket_mb]] = shared::so_far().map(|[n, bytes]| [n, bytes >> 20]);
        let first = format!(
            "now_us {} rate {:.1} state_age {age} picture_w {w} picture_h {h} paused {} f10 {} missed {} feed_every {} feed_width {} \
             big_shared {big_shared} big_shared_mb {big_shared_mb} big_socket {big_socket} big_socket_mb {big_socket_mb}",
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
    use larp_gpu::livefeed::{Shown, Sink};
    use std::io::Read;

    /// A game with nothing in it, its key `abc`: its port.
    fn served() -> (u16, &'static Watch) {
        // SAFETY: all zero is a page before it is said to be one.
        let page: &'static Page = Box::leak(unsafe { Box::<Page>::new_zeroed().assume_init() });
        let watch: &'static Watch = Box::leak(Box::new(Watch::new(page)));
        let server: &'static Server = Box::leak(Box::new(Server { page, watch, key: "abc".into(), asking: Mutex::new(()) }));
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let port = listener.local_addr().unwrap().port();
        std::thread::spawn(move || listener.incoming().flatten().for_each(|s| drop(std::thread::spawn(move || server.line(s)))));
        (port, watch)
    }

    /// A program outside, as `probes/live.py` is one.
    struct Outside(BufReader<TcpStream>);

    impl Outside {
        fn new(port: u16) -> Outside {
            let mut line = Outside(BufReader::with_capacity(1 << 20, TcpStream::connect((Ipv4Addr::LOCALHOST, port)).unwrap()));
            line.ask("hello abc");
            line
        }

        /// Its word, its text and bytes, and the name of the memory they lay in.
        fn ask(&mut self, request: &str) -> (String, Vec<u8>, Vec<u8>, Option<String>) {
            self.0.get_mut().write_all(format!("{request}\n").as_bytes()).unwrap();
            let mut head = String::new();
            self.0.read_line(&mut head).unwrap();
            let words: Vec<&str> = head.split_whitespace().collect();
            let n = |i: usize| words[i].parse::<usize>().unwrap();
            if let [word, "0", "0", _, _, name] = words[..] {
                let all = shared::outside(name, n(3) + n(4)).expect("the memory is there");
                return (word.into(), all[..n(3)].to_vec(), all[n(3)..].to_vec(), Some(name.into()));
            }
            assert_eq!(words.len(), 3, "{head}");
            let mut take = |n: usize| {
                let mut bytes = vec![0; n];
                self.0.read_exact(&mut bytes).unwrap();
                bytes
            };
            (words[0].into(), take(n(1)), take(n(2)), None)
        }
    }

    fn picture(number: u64, still: u64, [w, h]: [u32; 2]) -> Frame {
        let pixels = (0..w * h * 4).map(|i| (u64::from(i) * 7 + number * 31 + still) as u8).collect();
        Frame { number, at_us: number * 10_000, read_us: 0, still, size: [w, h], picture: [w, h], part: [0, 0, w, h], pixels }
    }

    /// Run c3hunt25: pictures by the socket held a processor for up to 75 ms.
    #[test]
    fn both_ways_give_the_same_bytes_and_the_memory_goes_with_its_line() {
        let (port, watch) = served();
        for number in 1..=100u64 {
            watch.presented(&Shown { number, at_us: number * 10_000, picture: [160, 90], making: 0, drawn: 0 });
            watch.frame(picture(number, 0, [160, 90]));
        }
        // (And as many presents without one that their log is a big answer too.)
        for number in 101..=500u64 {
            watch.presented(&Shown { number, at_us: number * 10_000, picture: [160, 90], making: 0, drawn: 0 });
        }
        for id in 1..=2 {
            watch.frame(picture(50, id, [320, 180]));
        }
        let (mut old, mut new) = (Outside::new(port), Outside::new(port));
        let (word, told, _, _) = new.ask("shared on");
        let told = String::from_utf8(told).unwrap();
        let (name, size) = told.split_once(' ').unwrap();
        assert_eq!((word.as_str(), size), ("ok", "65536"));
        assert_eq!(shared::outside(name, name.len()).unwrap(), name.as_bytes(), "its name lies in it");
        let mut names = vec![name.to_owned()];
        for (request, least) in [
            ("frame 0 100", 57_600),
            ("frames 0 99999999 200", 100 * 57_600),
            ("frames 100000 200000 3", 3 * 57_600),
            ("log 0", 0),
            ("flicker", 57_600),
            ("still 0 0 1 1 0 0", 230_400),
        ] {
            let by_socket = old.ask(request);
            let by_memory = new.ask(request);
            assert!(by_socket.2.len() >= least && by_socket.1.len() + by_socket.2.len() > shared::LEAST, "{request}");
            assert_eq!(by_socket.3, None, "{request}: nobody asked for memory on that line");
            names.extend(by_memory.3.clone());
            assert!(by_memory.3.is_some(), "{request}");
            // (Two stills are two pictures: theirs differ by the number asked.)
            let same = if request.starts_with("still") { by_memory.2 == picture(50, 2, [320, 180]).pixels } else { by_memory.2 == by_socket.2 };
            assert!(same && by_memory.0 == by_socket.0 && by_memory.1 == by_socket.1, "{request}");
        }
        names.dedup();
        assert!(names.len() >= 2, "it grew: {names:?}");
        assert!(names.iter().rev().skip(1).all(|n| shared::outside(n, 1).is_none()), "those it outgrew are gone");
        // A small answer and an error go by the socket on that line too.
        assert_eq!(new.ask("release"), ("ok".into(), vec![], vec![], None));
        assert_eq!(new.ask("nonsense").3, None);
        let state = String::from_utf8(new.ask("state").1).unwrap();
        let first: Vec<&str> = state.lines().next().unwrap().split(' ').collect();
        let of = |name: &str| first.chunks(2).find(|w| w[0] == name).unwrap()[1].parse::<u64>().unwrap();
        assert!(of("big_shared") >= 6 && of("big_socket") >= 6, "{state}");
        let last = names.pop().unwrap();
        assert!(shared::outside(&last, 1).is_some());
        assert_eq!(new.ask("shared off").0, "ok");
        assert!(shared::outside(&last, 1).is_none());
        assert_eq!(new.ask("frame 0 100"), old.ask("frame 0 100"));
        // The line's end is its memory's.
        let told = String::from_utf8(new.ask("shared on").1).unwrap();
        let name = told.split(' ').next().unwrap();
        drop(new);
        let began = Instant::now();
        while shared::outside(name, 1).is_some() {
            assert!(began.elapsed() < Duration::from_secs(5), "the memory outlives its line");
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    #[test]
    fn the_commands_after_which_the_camera_jumps() {
        assert!(["tp 1 2", "time 12:00; put 1 2 3 90", "cam on 0 -5 2", "cam off;tp 1 2 3"].iter().all(|c| puts_elsewhere(c)));
        assert!(!["", "cam 1 2 3 90 0", "cam 1 2 3 90 0 60 800", "cam off", "car banshee; heading 90", "input tp"].iter().any(|c| puts_elsewhere(c)));
    }

    /// `probes/live.py` itself against this side: another process, which opens the memory by its name.
    #[test]
    #[ignore = "starts Python with the tools' libraries"]
    fn the_tool_s_own_client_gets_its_pictures_by_memory() {
        let (port, watch) = served();
        for number in 1..=100u64 {
            watch.presented(&Shown { number, at_us: number * 10_000, picture: [160, 90], making: 0, drawn: 0 });
            watch.frame(picture(number, 0, [160, 90]));
        }
        let tests = concat!(env!("CARGO_MANIFEST_DIR"), "/../../probes/test_live.py");
        let ran = std::process::Command::new("python").args([tests, "Tools.test_the_game_s_own_side"]).env("LARP_LIVE_LINE", format!("{port} abc")).output();
        let ran = ran.expect("python");
        let said = String::from_utf8_lossy(&ran.stderr);
        assert!(ran.status.success() && !said.contains("skipped"), "{said}");
        assert!(shared::so_far()[0][0] >= 3 && shared::so_far()[1][0] >= 3);
    }

    /// What the two ways cost the PC, with no game: `probes\Build.ps1 -Dev ... -Test 'larp-live:big_answers_measured --ignored --nocapture'`.
    #[test]
    #[ignore = "a measurement of some seconds, to be read"]
    fn big_answers_measured_both_ways() {
        let (port, watch) = served();
        watch.presented(&Shown { number: 1, at_us: 10_000, picture: [2560, 1800], making: 0, drawn: 0 });
        watch.frame(picture(1, 0, [2560, 1800]));
        let mut line = Outside::new(port);
        for round in 0..6 {
            let memory = round % 2 == 1;
            line.ask(if memory { "shared on" } else { "shared off" });
            line.ask("frame 0 100");
            let (told, ms) = shared::beside(|| {
                let began = Instant::now();
                for _ in 0..60 {
                    let (_, _, bytes, name) = line.ask("frame 0 100");
                    assert!(bytes.len() == 18_432_000 && name.is_some() == memory);
                    std::thread::sleep(Duration::from_millis(20));
                }
                began.elapsed().as_secs_f64() * 1000.0 / 60.0 - 20.0
            });
            println!("    by::{}: {ms:.1} ms an answer of 18.4 MB; {told}", if memory { "memory" } else { "socket" });
        }
    }

    /// Run c3live2: the greeting was named `key` as the request is, so no key ever reached the game.
    #[test]
    fn the_greeting_comes_once_and_every_request_reaches_its_place() {
        let (port, _) = served();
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
