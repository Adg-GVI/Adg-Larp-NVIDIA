//! A stand-in for Spotify Soloist: the same command line and WebSocket, two made-up songs, and a
//! quiet tone in place of music. It shows what the game does with Spotify (the station, its texts,
//! the app, the loudness) without an account: `LARP_SPOTIFY_SOLOIST=<this program>` and a file
//! `spotify\key-set` in the run's data folder. As a key it takes any, as Soloist does, and signs in with
//! none that begins with `wrong`; `STAND_IN_QUIET` leaves the tone out. `stand_in --web <port>` answers in place of Spotify's
//! Web API (`LARP_SPOTIFY_WEB=http://127.0.0.1:<port>`), with things that really play. docs/topics/spotify.md "Testing".

use std::io::{ErrorKind, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const SONGS: [(&str, &str, &str, i64); 2] =
    [("stand1", "First Song of the Stand-in", "The Placeholders", 95_000), ("stand2", "Zweites Lied – ändere mich", "Señor Ñandú", 61_000)];

struct State {
    song: usize,
    playing: bool,
    active: bool,
    place: i64,
    since: i64,
    volume: i64,
    shuffle: bool,
    context: bool,
    track: bool,
}

fn now() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as i64)
}

fn item(song: usize) -> String {
    let (id, title, artist, ms) = SONGS[song % 2];
    // The cover's address comes from the caller: no picture of anyone's is named here.
    let cover = std::env::var("STAND_IN_COVER").unwrap_or_default();
    format!(
        r#"{{"uri":"spotify:track:{id}","entity_type":"track","decorations":{{"identity":{{"name":"{title}"}},"visual_identity":{{"cover":[{{"url":"{cover}","size":"large"}}]}},"creators":[{{"entity":{{"decorations":{{"identity":{{"name":"{artist}"}}}}}}}}],"playback":{{"duration_ms":{ms}}}}}}}"#
    )
}

impl State {
    fn at(&self) -> i64 {
        if self.playing { self.place + now() - self.since } else { self.place }
    }

    fn hold(&mut self) {
        (self.place, self.since) = (self.at(), now());
    }

    fn status(&self) -> &'static str {
        if self.playing { "playing" } else { "paused" }
    }

    fn position(&self) -> String {
        format!(r#"{{"position_ms":{},"timestamp_ms":{},"speed":{}.0}}"#, self.at(), now(), u8::from(self.playing))
    }

    fn options(&self) -> String {
        let repeat = if self.track { "track" } else if self.context { "context" } else { "off" };
        format!(r#"{{"shuffle":{},"repeat":"{repeat}"}}"#, self.shuffle)
    }

    fn snapshot(&self) -> String {
        format!(
            r#"{{"type":"playback_state","status":"{}","item":{},"context":{{"uri":"spotify:playlist:s","decorations":{{"identity":{{"name":"Stand-in Mix"}}}}}},"position":{},"volume":{},"is_active":{},"options":{}}}"#,
            self.status(),
            item(self.song),
            self.position(),
            self.volume,
            self.active,
            self.options()
        )
    }

    /// Does a command; the events it makes.
    fn command(&mut self, text: &str) -> Vec<String> {
        let has = |c: &str| text.contains(&format!(r#""command":"{c}""#));
        let number = |key: &str| {
            let rest = text.split(&format!(r#""{key}":"#)).nth(1)?;
            rest.split(|c: char| !c.is_ascii_digit()).next()?.parse::<i64>().ok()
        };
        let on = text.contains("true");
        let changed = |s: &State| format!(r#"{{"type":"playback_changed","status":"{}"}}"#, s.status());
        let sync = |s: &State| format!(r#"{{"type":"position_sync","position":{}}}"#, s.position());
        if has("get_state") {
            return vec![self.snapshot()];
        }
        if has("get_queue") {
            return vec![format!(
                r#"{{"type":"queue_changed","previous":[],"upcoming":[{{"uid":"a","source":"context","item":{}}},{{"uid":"b","source":"context","item":{}}}]}}"#,
                item(self.song + 1),
                item(self.song)
            )];
        }
        if has("activate") {
            self.active = true;
            return vec![r#"{"type":"device_changed","is_active":true,"device_name":"GTA VI"}"#.into()];
        }
        if has("play") || has("pause") {
            self.hold();
            self.playing = has("play");
            return vec![changed(self), sync(self)];
        }
        if has("skip_next") || has("skip_prev") {
            self.song += 1;
            (self.place, self.since) = (0, now());
            return vec![format!(r#"{{"type":"track_changed","item":{}}}"#, item(self.song)), sync(self)];
        }
        if has("seek") {
            (self.place, self.since) = (number("position_ms").unwrap_or(0), now());
            return vec![sync(self)];
        }
        if has("set_volume") {
            self.volume = number("volume").unwrap_or(self.volume);
            return vec![format!(r#"{{"type":"volume_changed","volume":{}}}"#, self.volume)];
        }
        if has("set_shuffle") {
            self.shuffle = on;
        } else if has("set_repeat_context") {
            self.context = on;
        } else if has("set_repeat_track") {
            self.track = on;
        }
        vec![format!(r#"{{"type":"options_changed","options":{}}}"#, self.options())]
    }
}

fn send(s: &mut TcpStream, text: &str) -> std::io::Result<()> {
    let mut f = vec![0x81];
    if text.len() < 126 {
        f.push(text.len() as u8);
    } else {
        f.push(126);
        f.extend((text.len() as u16).to_be_bytes());
    }
    f.extend(text.as_bytes());
    s.write_all(&f)
}

fn serve(mut s: TcpStream, state: &mut State) -> std::io::Result<()> {
    let mut got: Vec<u8> = Vec::new();
    let mut part = [0; 4096];
    while !got.ends_with(b"\r\n\r\n") {
        let n = s.read(&mut part)?;
        if n == 0 {
            return Ok(());
        }
        got.extend_from_slice(&part[..n]);
    }
    got.clear();
    s.write_all(b"HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\n\r\n")?;
    s.set_read_timeout(Some(Duration::from_millis(100)))?;
    send(&mut s, &format!(r#"{{"type":"auth_state","logged_in":true,"is_active":{},"device_name":"GTA VI"}}"#, state.active))?;
    send(&mut s, &state.snapshot())?;
    loop {
        match s.read(&mut part) {
            Ok(0) => return Ok(()),
            Ok(n) => got.extend_from_slice(&part[..n]),
            Err(e) if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) => {}
            Err(e) => return Err(e),
        }
        // The commands are short: one length byte, a mask, the text.
        while got.len() >= 6 && got.len() >= 6 + usize::from(got[1] & 0x7F) {
            let n = usize::from(got[1] & 0x7F);
            let text: Vec<u8> = got[6..6 + n].iter().enumerate().map(|(i, b)| b ^ got[2 + i % 4]).collect();
            got.drain(..6 + n);
            let text = String::from_utf8_lossy(&text).into_owned();
            println!("{text}");
            for e in state.command(&text) {
                send(&mut s, &e)?;
            }
        }
        if state.playing && state.at() > SONGS[state.song % 2].3 {
            for e in state.command(r#"{"command":"skip_next"}"#) {
                send(&mut s, &e)?;
            }
        }
    }
}

/// A quiet tone, over and over, so that this process has a sound to be turned up and down.
fn tone() {
    use windows_sys::Win32::Media::Audio::{PlaySoundW, SND_ASYNC, SND_LOOP, SND_MEMORY};
    let rate = 48_000u32;
    let mut wav = b"RIFF\0\0\0\0WAVEfmt ".to_vec();
    for v in [16u32, 1 | 1 << 16, rate, rate * 2, 2 | 16 << 16] {
        wav.extend(v.to_le_bytes());
    }
    wav.extend(b"data");
    wav.extend((rate * 2).to_le_bytes());
    wav.extend((0..rate).flat_map(|i| (((i as f32 * 220.0 * std::f32::consts::TAU / rate as f32).sin() * 900.0) as i16).to_le_bytes()));
    let wav: &'static [u8] = Box::leak(wav.into_boxed_slice());
    // SAFETY: a whole WAV file in memory that is never freed.
    unsafe { PlaySoundW(wav.as_ptr().cast(), std::ptr::null_mut(), SND_MEMORY | SND_LOOP | SND_ASYNC) };
}

/// Spotify's sign-in and Web API as far as the game asks them: the same few things for every search
/// whose name fits.
fn web(port: &str) -> std::io::Result<()> {
    const ALL: [(&str, &str, &str); 6] = [
        ("tracks", "spotify:track:4PTG3Z6ehGkBFwjybzWkR8", "Never Gonna Give You Up"),
        ("tracks", "spotify:track:7GhIk7Il098yCjg4BQjzvb", "Never Say Never"),
        ("albums", "spotify:album:4aawyAB9vmqN3uQ7FjRGTy", "Global Warming"),
        ("artists", "spotify:artist:0TnOYISbd1XYRBk9myaseg", "Pitbull"),
        ("playlists", "spotify:playlist:37i9dQZF1DXcBWIGoYBM5M", "Today's Top Hits"),
        ("playlists", "spotify:playlist:37i9dQZEVXcAAAAAAAAAAA", "Discover Weekly"),
    ];
    let items = |kind: &str, text: &str| {
        let fits = ALL.iter().filter(|a| a.0 == kind && a.2.to_lowercase().contains(text));
        let all: Vec<String> = fits
            .map(|a| format!(r#"{{"uri":"{}","name":"{}","artists":[{{"name":"Somebody"}}],"owner":{{"display_name":"Spotify"}},"images":[]}}"#, a.1, a.2))
            .collect();
        format!(r#"{{"items":[{}],"next":null}}"#, all.join(","))
    };
    for s in TcpListener::bind(format!("127.0.0.1:{port}"))?.incoming() {
        let mut s = s?;
        s.set_read_timeout(Some(Duration::from_secs(1)))?;
        // The whole request: one closed with some of it unread breaks the connection.
        let (mut text, mut part) = (String::new(), vec![0; 16384]);
        while let Ok(n @ 1..) = s.read(&mut part) {
            text.push_str(&String::from_utf8_lossy(&part[..n]));
            let Some((head, body)) = text.split_once("\r\n\r\n") else { continue };
            let size = head.lines().filter_map(|l| l.split_once(':')).find(|l| l.0.eq_ignore_ascii_case("content-length"));
            if body.len() >= size.and_then(|l| l.1.trim().parse().ok()).unwrap_or(0) {
                break;
            }
        }
        let path = text.split(' ').nth(1).unwrap_or_default().to_owned();
        println!("{}", path.split("&q=").next().unwrap_or_default());
        if let Some(asked) = path.strip_prefix("/authorize?") {
            // Spotify's page, where the user says yes.
            let of = |name: &str| asked.split('&').find_map(|p| p.strip_prefix(name)).unwrap_or_default().replace("%3A", ":").replace("%2F", "/");
            let back = format!("{}?code=stand-in&state={}", of("redirect_uri="), of("state="));
            let _ = write!(s, "HTTP/1.1 302 Found\r\nLocation: {back}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
            continue;
        }
        let body = match path.split('?').next().unwrap_or_default() {
            "/api/token" => r#"{"access_token":"stand-in","refresh_token":"stand-in-refresh","expires_in":3600}"#.to_owned(),
            "/v1/me/playlists" => items("playlists", ""),
            "/v1/me/albums" => r#"{"items":[],"next":null}"#.to_owned(),
            "/v1/me/player/recently-played" => r#"{"items":[]}"#.to_owned(),
            "/v1/search" => {
                let q = path.split("&q=").nth(1).unwrap_or_default().replace("%20", " ").to_lowercase();
                let of = |kind| format!(r#""{kind}":{}"#, items(kind, &q));
                format!("{{{},{},{},{}}}", of("tracks"), of("albums"), of("artists"), of("playlists"))
            }
            _ => "{}".to_owned(),
        };
        let _ = write!(s, "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len());
    }
    Ok(())
}

fn main() -> std::io::Result<()> {
    let args: Vec<String> = std::env::args().collect();
    if let Some(port) = args.iter().position(|a| a == "--web").and_then(|i| args.get(i + 1)) {
        return web(port);
    }
    let data = args.windows(2).find(|w| w[0] == "--data-dir").map(|w| std::path::PathBuf::from(&w[1])).expect("--data-dir");
    if args.iter().any(|a| a == "setup-api-key") {
        let mut key = String::new();
        std::io::stdin().read_line(&mut key)?;
        let key = key.trim();
        if key.is_empty() || key.contains(' ') {
            eprintln!("Error: cannot read API key. Supply one nonempty line without spaces.");
            std::process::exit(1);
        }
        std::fs::create_dir_all(data.join("credentials"))?;
        std::fs::write(data.join("credentials").join("api_key"), key)?;
        println!("API key saved.");
        return Ok(());
    }
    if args.iter().any(|a| a == "--pair") {
        return Ok(());
    }
    std::fs::create_dir_all(&data)?;
    if std::fs::read_to_string(data.join("credentials").join("api_key")).is_ok_and(|k| k.starts_with("wrong")) {
        eprintln!("login failed: make sure the API key is valid");
        std::thread::sleep(Duration::from_secs(600));
        return Ok(());
    }
    let server = TcpListener::bind("127.0.0.1:0")?;
    std::fs::write(data.join("ws.addr"), "127.0.0.1")?;
    std::fs::write(data.join("ws.port"), server.local_addr()?.port().to_string())?;
    if std::env::var_os("STAND_IN_QUIET").is_none() {
        tone();
    }
    let mut state =
        State { song: 0, playing: false, active: false, place: 0, since: now(), volume: 60, shuffle: false, context: false, track: false };
    for s in server.incoming() {
        let _ = serve(s?, &mut state);
    }
    Ok(())
}
