//! C3MENU3: Spotify as an add-on of the layer (docs/topics/addons.md, spotify.md): its switch, how it does, and its
//! page in the F10 menu, where the user sets it up: the page's rows come from `crate::page`, what a press does is here.

use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};

use larp_addon::{About, Addon, BUILD_1_0_2_1, Icon, Info, Press, Row, Title, Tone};

use crate::page::{Now, What};
use crate::soloist::{self, Dirs};
use crate::{KEY_PAGE, Settings, clip, is_alive, player, station, web};

static INFO: Info = Info {
    id: "spotify",
    name: "Spotify",
    line: "Your own Spotify on the car radio and on the phone",
    about: "A radio station of its own plays your Spotify, with the song's cover and name on the radio wheel, and the phone \
            has a Spotify app. It needs Spotify Premium and a free key of your own: this page shows how, step by step.",
    icon: Icon::Music,
    on: true,
    env: Some("LARP_SPOTIFY"),
    live: false,
    builds: &[BUILD_1_0_2_1],
};

struct Here {
    dirs: Dirs,
    /// `spotify.ini` as it is now.
    settings: Settings,
    /// What each row of the page was for when it was last shown: a press is on one of these.
    shown: Vec<What>,
}

static HERE: Mutex<Option<Here>> = Mutex::new(None);
/// The browser did not open the last time.
static NO_BROWSER: AtomicBool = AtomicBool::new(false);

fn here() -> MutexGuard<'static, Option<Here>> {
    HERE.lock().unwrap_or_else(PoisonError::into_inner)
}

pub struct Spotify;

impl Here {
    fn now(&self) -> Now {
        Now {
            link: player::now().link,
            key: soloist::key(),
            player: self.dirs.exe().is_some(),
            paired: soloist::has_session(&self.dirs),
            pairing: soloist::pairing(),
            device: self.settings.device.clone(),
            station: self.settings.station,
            no_station: station::failed(),
            web: web::now().web,
            sign_in: web::signing_in(),
            no_browser: NO_BROWSER.load(Ordering::Relaxed),
            late: clip::late(),
        }
    }

    /// Writes `next` into `spotify.ini`; else what to tell the user.
    fn keep(&mut self, next: Settings) -> Result<(), String> {
        next.write(&self.dirs).map_err(|e| format!("Not kept: {e}"))?;
        self.settings = next;
        Ok(())
    }

    /// Its station goes on the wheel or off it, at once.
    fn switch_station(&mut self) -> Option<String> {
        let kept = self.keep(Settings { station: !self.settings.station, ..self.settings.clone() });
        if kept.is_ok() && is_alive() {
            station::show(self.settings.station);
        }
        kept.err()
    }

    /// The key the user copied goes to Soloist; what to tell them.
    fn key_copied(&mut self, copied: &str) -> String {
        let key = match clip::key_in(copied) {
            Ok(key) => key,
            Err(why) => return why.into(),
        };
        // (A no to the question older versions asked would switch it off at the next start.)
        if !self.settings.enabled
            && let Err(why) = self.keep(Settings { enabled: true, ..self.settings.clone() })
        {
            return why;
        }
        soloist::give_key(key);
        "Got your key. The rest goes on by itself, and the steps here say how far it is.".into()
    }

    fn id_copied(&self, copied: &str) -> String {
        match clip::id_in(copied) {
            Ok(id) => {
                web::connect(&self.dirs, id, clip::open_page);
                "Your browser shows Spotify's page now: say yes there.".into()
            }
            Err(why) => why.into(),
        }
    }
}

impl Addon for Spotify {
    fn info(&self) -> &'static Info {
        &INFO
    }

    /// The answer to the question of older versions (`enabled` in `spotify.ini`). A no without a key is none: nothing of
    /// Spotify's is in the game before there is one, and its page is where that is changed.
    fn before(&self, _: &str, data: &Path) -> Option<bool> {
        let dirs = Dirs::new(data, data);
        Settings::answer(&dirs).filter(|yes| *yes || dirs.has_key())
    }

    unsafe fn install(&self, title: &Title<'_>) -> Result<(), String> {
        let dirs = Dirs::new(title.data, title.cache);
        let settings = Settings::read(&dirs);
        // SAFETY: the caller's promise.
        unsafe { crate::install(title.base, title.data, dirs.clone(), settings.device.clone()) }.map_err(|e| format!("{e:#}"))?;
        *here() = Some(Here { dirs, settings, shown: Vec::new() });
        Ok(())
    }

    fn parts(&self) -> Option<String> {
        let on = here().as_ref().is_some_and(|h| h.settings.station);
        Some(match (is_alive(), on) {
            (false, _) => "waits for a key: F10, Addons, Spotify".into(),
            (_, false) => "the phone's app, no station".into(),
            (_, true) => "the phone's app and its own station".into(),
        })
    }

    fn status(&self) -> Option<(String, Tone)> {
        Some(here().as_ref()?.now().status())
    }

    fn rows(&self) -> Vec<(Row, About)> {
        let mut here = here();
        let Some(h) = here.as_mut() else { return Vec::new() };
        let rows = h.now().rows();
        h.shown = rows.iter().map(|r| r.0).collect();
        rows.into_iter().map(|(_, row, about)| (row, about)).collect()
    }

    fn press(&self, row: usize, press: Press) -> Option<String> {
        let mut here = here();
        let h = here.as_mut()?;
        let what = *h.shown.get(row)?;
        if what == What::Station && !matches!(press, Press::Pick(_)) {
            return h.switch_station();
        }
        if press != Press::Do {
            return None;
        }
        // What was copied goes to `with` on a thread of its own, which needs `here` itself.
        let device = h.settings.device.clone();
        drop(here);
        const BUSY: &str = "Windows does not give the clipboard now. Try again.";
        let copied = |with: fn(&mut Here, &str) -> String| {
            clip::soon(move || match clip::text() {
                Some(text) => self::here().as_mut().map_or_else(String::new, |h| with(h, &text)),
                None => BUSY.into(),
            })
        };
        Some(match what {
            What::Told | What::Station => return None,
            What::OpenPage => {
                let _ = std::thread::Builder::new()
                    .name("spotify page".into())
                    .spawn(|| NO_BROWSER.store(!clip::open_page(KEY_PAGE), Ordering::Relaxed));
                "Spotify's page opens in your browser.".into()
            }
            What::PasteKey => copied(Here::key_copied),
            What::PasteId => copied(|h, text| h.id_copied(text)),
            What::CopyAddress => clip::soon(|| {
                if clip::put(web::REDIRECT) { "Copied. On Spotify's page paste it as Redirect URI and press Add." } else { BUSY }.into()
            }),
            What::Account if soloist::connect_again() => format!("Now pick \"{device}\" in the other account's Spotify app."),
            What::Account => "Stopped: the account from before goes on.".into(),
        })
    }
}

#[cfg(test)]
mod tests {
    use std::io::Write;
    use std::path::PathBuf;
    use std::process::{Command, Stdio};
    use std::sync::Arc;
    use std::time::{Duration, Instant};

    use super::*;
    use crate::page::ON_THE_WHEEL;
    use crate::player::Link;
    use crate::title;

    /// A folder of the test's own beside its program.
    fn folder(name: &str) -> PathBuf {
        std::env::current_exe().unwrap().with_file_name(format!("larp-spotify-{name}-{}", std::process::id()))
    }

    /// An older version's answer is the switch until the menu has one; the station's switch is written beside the rest.
    #[test]
    fn the_answer_of_old_counts_and_the_stations_switch_is_kept() {
        // (A run with the variables of a tester's own has other folders.)
        if std::env::var_os("LARP_SPOTIFY_DATA").is_some() || std::env::var_os("LARP_SPOTIFY").is_some() {
            return;
        }
        let dir = folder("answer");
        let dirs = Dirs::new(&dir, &dir);
        assert_eq!(Spotify.before("", &dir), None);
        assert!(larp_addon::look(&Spotify, "", &dir).0.on, "on when nobody was asked");
        let kept = Settings { enabled: false, device: "The car".into(), ..Settings::default() };
        kept.write(&dirs).unwrap();
        assert_eq!(Spotify.before("", &dir), None, "a no without a key is none");
        std::fs::write(dirs.data.join("key-set"), "").unwrap();
        assert_eq!(Spotify.before("", &dir), Some(false));
        assert!(!larp_addon::look(&Spotify, "", &dir).0.on);
        assert!(larp_addon::look(&Spotify, "addon_spotify = on\n", &dir).0.on);

        let mut h = Here { dirs: dirs.clone(), settings: kept.clone(), shown: Vec::new() };
        assert_eq!(h.switch_station(), None);
        assert_eq!(Settings::read(&dirs), Settings { station: false, ..kept.clone() });
        assert_eq!(h.switch_station(), None);
        assert_eq!(Settings::read(&dirs), kept);
        // What is no key changes nothing, and is not repeated.
        let told = h.key_copied("two words that are long enough");
        assert!(told.contains("no key") && !told.contains("two words"));
        assert!(h.id_copied("https://developer.spotify.com").contains("no Client ID"));
        assert!(!Settings::read(&dirs).enabled && !soloist::key().waits);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// In place of the title: its memory, empty but for the first instructions of the functions that are hooked.
    fn made_up_title() -> usize {
        use windows_sys::Win32::System::Memory::{MEM_COMMIT, MEM_RESERVE, PAGE_EXECUTE_READWRITE, VirtualAlloc};
        // SAFETY: memory of the test's own, never freed; every head lies within it.
        unsafe {
            let base = VirtualAlloc(std::ptr::null(), title::IMAGE, MEM_RESERVE | MEM_COMMIT, PAGE_EXECUTE_READWRITE);
            assert!(!base.is_null());
            for (rva, head) in title::heads() {
                std::ptr::copy_nonoverlapping(head.as_ptr(), base.cast::<u8>().add(rva), head.len());
            }
            station::made_up::functions(base as usize);
            base as usize
        }
    }

    /// What this process logs.
    #[derive(Clone, Default)]
    struct Log(Arc<Mutex<Vec<u8>>>);

    impl Write for Log {
        fn write(&mut self, b: &[u8]) -> std::io::Result<usize> {
            self.0.lock().unwrap().extend_from_slice(b);
            Ok(b.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    impl Log {
        fn text(&self) -> String {
            String::from_utf8_lossy(&self.0.lock().unwrap()).into_owned()
        }
        fn count(&self, what: &str) -> usize {
            self.text().matches(what).count()
        }
    }

    const SIGNED_IN: &str = "Signed in, on the radio and the phone";
    const ALONE: &str = "LARP_SPOTIFY_TEST_ALONE";

    /// The whole set-up in the running game, in a process of its own (it is all one `static`): no key and nothing of
    /// Spotify's in the game; one that is not taken; a right one, and everything comes alive once; another one; another
    /// account; search. With the stand-in for Soloist and for Spotify's servers: no account, no network, no clipboard.
    #[test]
    fn a_key_pasted_in_the_running_game_brings_it_alive() {
        let exe = std::env::current_exe().unwrap();
        let stand_in = exe.parent().unwrap().with_file_name("examples").join("stand_in.exe");
        if let Some(dir) = std::env::var_os(ALONE) {
            return the_set_up(Path::new(&dir), &stand_in);
        }
        assert!(stand_in.is_file(), "`cargo test -p larp-spotify` builds {}, one of its parts alone does not", stand_in.display());
        let dir = folder("set-up");
        let mut child = Command::new(exe);
        child.args(["--exact", "addon::tests::a_key_pasted_in_the_running_game_brings_it_alive", "--nocapture"]);
        // No key of a tester's own is found, and the stand-in makes no sound.
        child.env(ALONE, &dir).env("LARP_SPOTIFY_KEY", "none").env("STAND_IN_QUIET", "1");
        for var in ["LARP_SPOTIFY", "LARP_SPOTIFY_DATA", "LARP_SPOTIFY_SOLOIST", "LARP_SPOTIFY_WEB"] {
            child.env_remove(var);
        }
        let out = child.output().unwrap();
        // (The stand-in ends with that process, a moment after it.)
        let gone = (0..50).any(|_| {
            std::thread::sleep(Duration::from_millis(100));
            std::fs::remove_dir_all(&dir).is_ok()
        });
        assert!(out.status.success(), "{}\n{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
        assert!(gone, "the stand-in still runs: {}", dir.display());
    }

    /// Our station once Spotify is in the game: on the wheel with its name and picture, never by chance, played and left
    /// by the player's radio, and switched off and on again at once.
    fn the_station(log: &Log, press: &dyn Fn(&str) -> Option<String>) {
        use station::made_up;
        let ours = || station::all().into_iter().find(|s| s.1 == station::NAME).unwrap().3;
        let at = Instant::now();
        while !ours() && at.elapsed() < Duration::from_secs(5) {
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(ours() && made_up::sorts(), "on the wheel, and the title sorts it in");
        let picture = [station::PICTURE as u32, (station::PICTURE >> 32) as u32];
        assert_eq!(made_up::shown_as(station::NAME), [station::NAME, station::NAME, picture[0], picture[1], 0]);
        assert_eq!(made_up::shown_as(made_up::LAST)[1], made_up::LAST, "the game's own go to the game");
        title::has_its_text();
        let texts = [station::NAME, made_up::LAST, 1].map(made_up::text_of);
        assert_eq!(texts, [(true, made_up::BLOCK), (true, made_up::BLOCK), (false, u64::MAX)], "its name is from a file, as theirs");
        let pictures = [station::PICTURE, made_up::LASTS_PICTURE, 1];
        assert_eq!(pictures.map(made_up::fetched_by), [made_up::LASTS_PICTURE, made_up::LASTS_PICTURE, 1], "a texture is there");
        assert_eq!(pictures.map(made_up::size_of), [[256.0, 192.0], [256.0, 192.0], [0.0; 2]], "and it is as large as theirs");
        assert!([&title::COUNTS.names, &title::COUNTS.pictures].iter().all(|c| c.load(Ordering::Relaxed) > 0));
        assert!(!made_up::by_chance().contains(&station::NAME) && title::COUNTS.passed.load(Ordering::Relaxed) > 0);

        // The scripts' frames, for a while or until the log has a line so often.
        let frames = |line: &str, times: usize| {
            let at = Instant::now();
            while log.count(line) < times {
                station::look();
                assert!(at.elapsed() < Duration::from_secs(10), "no \"{line}\"\n{}", log.text());
                std::thread::sleep(Duration::from_millis(16));
            }
        };
        let level = crate::radio::level;
        made_up::tune(made_up::LAST);
        station::look();
        assert!(!crate::radio::is_heard() && level() == 0.0);
        made_up::tune(station::NAME);
        frames("the station is tuned in: play", 1);
        assert!((level() - made_up::LOUD * made_up::SET * station::SONG).abs() < 1e-6, "{}", level());
        frames("spotify: now Playing", 1);
        made_up::tune(made_up::LAST);
        frames("the station is left: pause", 1);
        assert!(level() == 0.0 && log.count("ours true") == 1, "{}", log.text());

        // A mission's song on it: that one is heard, then Spotify again.
        let played = log.count("spotify: now Playing");
        made_up::tune(station::NAME);
        frames("the station is tuned in: play", 2);
        frames("spotify: now Playing", played + 1);
        made_up::songs(1);
        frames("the station is left: pause", 2);
        assert!(level() == 0.0 && station::has_the_games_song() && log.count("is on our station: Spotify waits") == 1);
        made_up::songs(0);

        // Off: off the wheel at once, and a radio still on it counts no more.
        frames("the station is tuned in: play", 3);
        assert_eq!(press(ON_THE_WHEEL), None);
        assert!(!ours() && made_up::sorts() && Spotify.parts().unwrap() == "the phone's app, no station");
        frames("the station is left", 3);
        assert_eq!(press(ON_THE_WHEEL), None);
        assert!(ours() && made_up::sorts());
        frames("the station is tuned in: play", 4);
        made_up::tune(made_up::LAST);
        frames("the station is left", 4);
    }

    fn the_set_up(dir: &Path, stand_in: &Path) {
        let log = Log::default();
        let to = log.clone();
        tracing_subscriber::fmt().with_ansi(false).with_writer(move || to.clone()).init();
        let (data, cache) = (dir.join("data"), dir.join("cache"));
        let program = cache.join("spotify").join("program");
        std::fs::create_dir_all(&program).unwrap();
        std::fs::copy(stand_in, program.join("soloist.exe")).unwrap();
        let title = Title { hash: "", base: made_up_title(), len: title::IMAGE, folder: dir, data: &data, title_data: &data, cache: &cache };
        // SAFETY: nobody runs the made-up title.
        unsafe { Spotify.install(&title) }.unwrap();
        // The game makes its stations: ours is there and nobody sees it.
        station::made_up::starts();
        let ours = || station::all().into_iter().find(|s| s.1 == station::NAME).unwrap();
        assert_eq!((station::all().len(), ours().2, ours().3, station::failed()), (4, 24_000, false, false));
        // Everything the page and the log say from here on.
        let mut seen = String::new();
        let mut page = |until: &str| {
            let at = Instant::now();
            loop {
                let status = Spotify.status().unwrap().0;
                let rows = Spotify.rows();
                seen += &format!("{status}\n{rows:?}\n");
                if status == until {
                    return rows.into_iter().map(|r| r.0.label).collect::<Vec<_>>();
                }
                assert!(at.elapsed() < Duration::from_secs(30), "no \"{until}\" but \"{status}\"\n{}", log.text());
                std::thread::sleep(Duration::from_millis(20));
            }
        };
        let press = |label: &str| {
            let row = Spotify.rows().iter().position(|r| r.0.label == label).unwrap();
            Spotify.press(row, Press::Do)
        };

        let rows = page("Not set up");
        assert!(rows.iter().any(|r| r == "Paste the key") && !rows.iter().any(|r| r == ON_THE_WHEEL), "{rows:?}");
        assert_eq!(Spotify.parts().unwrap(), "waits for a key: F10, Addons, Spotify");
        assert_eq!((Spotify.press(0, Press::Do), Spotify.press(99, Press::Do), Spotify.press(1, Press::More)), (None, None, None));
        std::thread::sleep(Duration::from_millis(300));
        assert!(!title::awake() && !is_alive() && player::now().link == Link::NoKey);
        assert_eq!((log.count("in the game: station"), log.count("Soloist runs")), (0, 0));

        // The stand-in keeps any, as Soloist does, and says at the sign-in that one that begins so is not valid.
        let keys = ["wrong-key-qzxqzxqzx-1", "right-key-qzxqzxqzx-2", "right-key-qzxqzxqzx-3"];
        let give = |key: &str| here().as_mut().unwrap().key_copied(key);
        let mut told = vec![give(keys[0])];
        page("The key was not taken");
        assert!(!title::awake() && !data.join("spotify").join("key-set").exists());
        assert_eq!(log.count("the new key does not work: Spotify did not accept it at the sign-in; there is none now"), 1);

        // The user's no of old does not switch it off again.
        here().as_mut().unwrap().settings.enabled = false;
        told.push(give(keys[1]));
        let rows = page(SIGNED_IN);
        assert!(rows.iter().any(|r| r == ON_THE_WHEEL) && !rows.iter().any(|r| r == "Paste the key"), "{rows:?}");
        let at = Instant::now();
        while !title::awake() && at.elapsed() < Duration::from_secs(10) {
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(title::awake() && Settings::read(&here().as_ref().unwrap().dirs).enabled);
        assert_eq!(Spotify.parts().unwrap(), "the phone's app and its own station");
        the_station(&log, &press);
        assert_eq!((log.count("in the game: station"), log.count("Soloist runs")), (1, 1));

        // Another key: Soloist starts again with it, the rest is there already.
        let runs = |n: usize| {
            let at = Instant::now();
            while log.count("Soloist runs") < n {
                assert!(at.elapsed() < Duration::from_secs(30), "{}", log.text());
                std::thread::sleep(Duration::from_millis(20));
            }
        };
        told.push(give(keys[2]));
        runs(2);
        page(SIGNED_IN);
        // One that is not taken: the one before goes on.
        told.push(give(keys[0]));
        runs(3);
        page(SIGNED_IN);
        let key = soloist::key();
        assert!(key.taken && !key.trial && key.refused.is_some());
        let soloists = data.join("spotify").join("soloist").join("credentials");
        assert_eq!(std::fs::read_to_string(soloists.join("api_key")).unwrap(), keys[2], "Soloist has the one that works again");
        assert_eq!(std::fs::read_dir(&soloists).unwrap().count(), 1);
        told.extend(press("Connect another account"));
        runs(4);
        page(SIGNED_IN);
        assert_eq!((log.count("in the game: station"), log.count("another account: it picked the game")), (1, 1));

        // Search: a browser that does not open, one whose user says nothing, and one who says yes.
        let port = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port().to_string();
        let mut server = Command::new(stand_in).args(["--web", &port]).stdout(Stdio::null()).spawn().unwrap();
        // SAFETY: the threads that read the environment meanwhile do it by Rust's own functions, which take turns.
        unsafe { std::env::set_var("LARP_SPOTIFY_WEB", format!("http://127.0.0.1:{port}")) };
        let until = |what: &str, is: &dyn Fn() -> bool| {
            let at = Instant::now();
            while !is() {
                assert!(at.elapsed() < Duration::from_secs(30), "{what}: {:?}\n{}", web::signing_in(), log.text());
                std::thread::sleep(Duration::from_millis(20));
            }
        };
        let dirs = here().as_ref().unwrap().dirs.clone();
        let id = "0123456789abcdef0123456789abcdef";
        web::connect(&dirs, id.into(), |_| false);
        until("no browser", &|| matches!(web::signing_in(), web::SignIn::Refused(_)));
        assert_eq!(web::now().web, web::Web::Out);
        web::connect(&dirs, id.into(), |_| true);
        assert_eq!(web::signing_in(), web::SignIn::Waiting);
        web::connect(&dirs, id.into(), |page| {
            // Spotify's page says yes at once and sends the browser back.
            let page = page.to_owned();
            std::thread::spawn(move || crate::http::get(&page, 1 << 16, &mut Vec::new(), &mut |_, _| {}));
            true
        });
        until("signed in for search", &|| web::now().web == web::Web::Ready && web::signing_in() == web::SignIn::None);
        web::search("never");
        until("a search", &|| !web::now().found.is_empty());
        let session = std::fs::read(dirs.data.join("web-session")).unwrap();
        assert!(!session.windows(id.len()).any(|w| w == id.as_bytes()), "the file is encrypted");
        assert!(page(SIGNED_IN).iter().any(|r| r == "Use another Client ID"));
        let _ = server.kill();
        let _ = server.wait();

        // No key was ever shown, said, logged or written by us; not even a part of one.
        let log = log.text();
        for (what, text) in [("the page", &seen), ("what a press says", &told.join("\n")), ("the log", &log)] {
            for part in ["wrong-key", "right-key", "qzxqzx", id] {
                assert!(!text.contains(part), "{what} has {part}\n{text}");
            }
        }
        for file in std::fs::read_dir(&dirs.data).unwrap().flatten().filter(|f| f.path().is_file()) {
            let bytes = std::fs::read(file.path()).unwrap();
            assert!(!keys.iter().any(|k| bytes.windows(k.len()).any(|w| w == k.as_bytes())), "{}", file.path().display());
        }
        assert!(!log.contains("WARN") && !log.contains("ERROR"), "{log}");
    }
}
