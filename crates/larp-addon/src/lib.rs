//! C3MENU3: an add-on, and the list of them (docs/topics/addons.md).
//!
//! An add-on is a folder of its own under `Addons/` with a type that is [`Addon`]. The launcher names them all once
//! ([`start`]), and that is the whole of its part in the layer: whether it is on ([`choice`]), when it is put in
//! ([`link`], [`install`]), its row and page in the F10 menu's Addons tab and what it says of this run
//! ([`Addon::status`]) all come from here. Nothing else in the layer keeps a switch for an add-on.
//!
//! What decides, first to last: the environment variable ([`Info::env`]: `0` or `1`), the key `addon_<id>` in
//! `settings.ini`'s section `[addons]` (`on`, `off`, `default`), what an older version kept elsewhere
//! ([`Addon::before`]), the add-on's own default ([`Info::on`]). A run may need one whatever the switch says
//! ([`Addon::forced`]): it is then put in, and the switch stays as it is.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};

use larp_loader::chain;
pub use larp_ui::Icon;
pub use larp_ui::menu::{About, Cap, Control, PadKey, Row, Tone};

/// `settings.ini`'s section for the switches.
pub const SECTION: &str = "addons";
/// The hash of the title's 1.0.2.1 executable, for [`Info::builds`].
pub const BUILD_1_0_2_1: &str = "b99f876b74d4a77f03af5f878223b27bd647b5c35a79d5decd9f716504239e93";

/// What an add-on is called and how it is switched.
#[derive(Debug)]
pub struct Info {
    /// Its folder under `Addons/`; `-` becomes `_` in its key.
    pub id: &'static str,
    pub name: &'static str,
    /// One line: what it gives the player.
    pub line: &'static str,
    /// What it is, for the panel beside the list: a few sentences.
    pub about: &'static str,
    pub icon: Icon,
    /// On when nobody chose.
    pub on: bool,
    /// `0` or `1` in this variable wins over everything.
    pub env: Option<&'static str>,
    /// Its switch works at once ([`Addon::set`]); otherwise at the next start.
    pub live: bool,
    /// The title's builds it is made for (the executable's hash); empty: any.
    pub builds: &'static [&'static str],
}

impl Info {
    /// Its key in `settings.ini`.
    pub fn key(&self) -> String {
        format!("addon_{}", self.id.replace('-', "_"))
    }
}

/// The title and the folders, for an add-on that is being put in.
#[derive(Clone, Copy, Debug)]
pub struct Title<'a> {
    /// The executable's hash, and where it is mapped (0 in [`Addon::link`], before it is).
    pub hash: &'a str,
    pub base: usize,
    /// The executable's size in memory.
    pub len: usize,
    /// The folder it lies in.
    pub folder: &'a Path,
    /// The data folder (`Data\`): an add-on's own files lie in a folder of its name there.
    pub data: &'a Path,
    /// The title's folder in it (`Data\<title id>\`): `settings.ini`, the saves.
    pub title_data: &'a Path,
    pub cache: &'a Path,
}

/// What was done on a row of an add-on's page.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Press {
    /// A, Enter or a click.
    Do,
    /// Left, right, or the arrows of its value.
    Less,
    More,
    /// A slider, 0 to 1.
    To(f32),
    /// The value of that number, from the opened list.
    Pick(usize),
}

/// What opens an add-on's own menu from the game. The F10 menu shows it alike for every add-on, as caps in its row and as
/// "Opens with" on its page and in the Controls tab, where the player gives it another key ([`Addon::set_key`]).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Opens {
    /// The key now, a virtual key; `None`: none is set.
    pub key: Option<u8>,
    /// What is held with it ("Shift").
    pub with: Vec<&'static str>,
    pub default: u8,
    /// On a pad: the buttons held together, in that order; empty: none.
    pub pad: Vec<Cap>,
    /// Another way in, a sentence; empty: none.
    pub more: &'static str,
}

/// An add-on. Every call may come at any time after [`Addon::install`] and from any thread; one that panics is caught
/// and said in the log.
pub trait Addon: Sync {
    fn info(&self) -> &'static Info;

    /// The choice an older version kept in a place of its own, read once; `None`: none was made.
    fn before(&self, settings: &str, data: &Path) -> Option<bool> {
        let _ = (settings, data);
        None
    }

    /// What asks for it in this run whatever its switch says (a variable's name), if anything does.
    fn forced(&self) -> Option<String> {
        None
    }

    /// The title's file changed before it is mapped, for what must be part of it. Only while on.
    fn link(&self, file: &[u8], title: &Title<'_>) -> Result<Option<Vec<u8>>, String> {
        let _ = (file, title);
        Ok(None)
    }

    /// Puts it in: hooks through `larp_loader::chain` (named by its [`Info::id`]), sources, threads. Called while on,
    /// and for a [`Info::live`] one always (it then keeps quiet until it is [`Addon::set`]). After an error or a panic
    /// its hooks are taken out again.
    ///
    /// # Safety
    /// The title is mapped at `title.base` and none of its code runs yet.
    unsafe fn install(&self, title: &Title<'_>) -> Result<(), String>;

    /// What it put in, for the log's line, beside the hooks, which are counted ("10 of 10 parts").
    fn parts(&self) -> Option<String> {
        None
    }

    /// A [`Info::live`] one's switch.
    fn set(&self, on: bool) {
        let _ = on;
    }

    /// How it does in this run, in a few words ("Signed in, on the phone", "needs a key"); `None`: nothing to say.
    fn status(&self) -> Option<(String, Tone)> {
        None
    }

    /// The heading its row stands under in the list; empty: the first ones, under none.
    fn section(&self) -> &'static str {
        ""
    }

    /// Its folder under `Addons/`, where one folder holds several add-ons.
    fn folder(&self) -> &'static str {
        self.info().id
    }

    /// The button beside its switch in the list, for what the player wants of it most: its word, and the row of its page
    /// it presses; no row: it opens the page. Shown while the add-on is on and has a page.
    fn button(&self) -> (&'static str, Option<usize>) {
        ("Settings", None)
    }

    /// What opens its own menu from the game, for one that has such a menu. Never say a key's name in a text: it is not
    /// the one the player set.
    fn opens(&self) -> Option<Opens> {
        None
    }

    /// Opens with this key from now on, and at the next start: a key no other add-on, no function of the Controls tab and
    /// nothing of larp's has.
    fn set_key(&self, key: u8) -> Result<(), String> {
        let _ = key;
        Err("it has no key to change".into())
    }

    /// Its own page's rows, each with what it is, asked for while the page is open; none: it has no page.
    fn rows(&self) -> Vec<(Row, About)> {
        Vec::new()
    }

    /// `press` on row `row` of its page; what to tell the player.
    fn press(&self, row: usize, press: Press) -> Option<String> {
        let _ = (row, press);
        None
    }
}

/// How an add-on stands in this run.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Run {
    /// Not put in: it is off.
    Off,
    In,
    /// It could not be put in, and why.
    Failed(String),
}

/// An add-on's switch.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Choice {
    /// What it is set to: now for a live one, else for the next start.
    pub on: bool,
    /// What this run has.
    pub running: bool,
    /// What decided it at the start ("settings.ini", "the default", "VICTORY_ZROX=1").
    pub why: String,
    /// The environment decides: the menu cannot change it.
    pub fixed: bool,
    pub run: Run,
}

struct Entry {
    addon: &'static dyn Addon,
    choice: Choice,
}

static LIST: Mutex<Vec<Entry>> = Mutex::new(Vec::new());

fn list() -> MutexGuard<'static, Vec<Entry>> {
    LIST.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The last value of `key` in the text of a `settings.ini`, without its remark.
pub fn value_in<'a>(settings: &'a str, key: &str) -> Option<&'a str> {
    let lines = settings.lines().map(str::trim).filter(|l| !l.starts_with([';', '#', '[']));
    let found = lines.filter_map(|l| l.split_once('=')).filter(|(k, _)| k.trim() == key).last();
    found.map(|(_, v)| v.split([';', '#']).next().unwrap_or("").trim())
}

/// `on` and `off` in the ways the files and variables write them; `Ok(None)`: `default` or empty.
#[allow(clippy::result_unit_err)]
pub fn switch(value: &str) -> Result<Option<bool>, ()> {
    match value.trim().to_ascii_lowercase().as_str() {
        "on" | "1" | "yes" | "true" => Ok(Some(true)),
        "off" | "0" | "no" | "false" => Ok(Some(false)),
        "default" | "" => Ok(None),
        _ => Err(()),
    }
}

/// The title's `settings.ini` under the data folder: `title` is the id its manifest gives.
pub fn settings_file(data: &Path, title: u32) -> PathBuf {
    data.join(format!("{title:08X}")).join("settings.ini")
}

/// What decides about `info` (the module's text has the order), and what was not understood.
fn decide(info: &Info, var: Option<&str>, settings: &str, before: Option<bool>) -> (Choice, Vec<String>) {
    let mut odd = Vec::new();
    let mut read = |from: String, value: Option<&str>| {
        let value = value?;
        match switch(value) {
            Ok(on) => on.map(|on| (on, from)),
            Err(()) => {
                odd.push(format!("{from}: \"{value}\" is neither on nor off, not used"));
                None
            }
        }
    };
    let from_var = read(format!("{}={}", info.env.unwrap_or(""), var.unwrap_or("").trim()), var);
    let fixed = from_var.is_some();
    let key = info.key();
    let from_file = read(format!("settings.ini {key}"), value_in(settings, &key));
    let (on, why) = from_var
        .or(from_file)
        .or_else(|| before.map(|on| (on, "the choice made before the Addons tab".into())))
        .unwrap_or_else(|| (info.on, "the default".into()));
    (Choice { on, running: on, why, fixed, run: Run::Off }, odd)
}

/// How `addon` would stand in a run with this `settings.ini`, and what was not understood: for asking before the list is
/// there (the launcher's first start).
pub fn look(addon: &dyn Addon, settings: &str, data: &Path) -> (Choice, Vec<String>) {
    let info = addon.info();
    let var = info.env.and_then(|v| std::env::var(v).ok());
    let (mut choice, odd) = decide(info, var.as_deref(), settings, addon.before(settings, data));
    if let Some(what) = addon.forced().filter(|_| !choice.on) {
        choice.running = true;
        choice.why = format!("asked for by {what}");
    }
    (choice, odd)
}

/// Names the add-ons and decides each one's switch from the text of `settings.ini`. Once, before [`link`].
pub fn start(addons: &[&'static dyn Addon], settings: &str, data: &Path) {
    let mut list = list();
    list.clear();
    for &addon in addons {
        let (choice, odd) = look(addon, settings, data);
        for problem in odd {
            println!("addon          {problem}");
        }
        list.push(Entry { addon, choice });
    }
}

/// The add-ons in their order, with their switches.
pub fn all() -> Vec<(&'static dyn Addon, Choice)> {
    list().iter().map(|e| (e.addon, e.choice.clone())).collect()
}

/// The switch of the add-on `id`.
pub fn choice(id: &str) -> Option<Choice> {
    list().iter().find(|e| e.addon.info().id == id).map(|e| e.choice.clone())
}

/// Whether the add-on `id` was put into this run and is on.
pub fn runs(id: &str) -> bool {
    choice(id).is_some_and(|c| c.running && c.run == Run::In)
}

/// Sets the switch of `id` as the menu's Apply does (which writes [`Info::key`] itself): at once for a live one.
pub fn set(id: &str, on: bool) {
    let live = {
        let mut list = list();
        let Some(e) = list.iter_mut().find(|e| e.addon.info().id == id && !e.choice.fixed) else { return };
        e.choice.on = on;
        let live = e.addon.info().live && e.choice.run == Run::In;
        if live {
            e.choice.running = on;
        }
        live.then_some(e.addon)
    };
    if let Some(addon) = live {
        guarded(addon, "its switch", || addon.set(on));
    }
}

static KEYS: AtomicU64 = AtomicU64::new(0);

/// An add-on's key ([`Addon::opens`]) is another one now: said by whoever changed it.
pub fn keys_changed() {
    KEYS.fetch_add(1, Ordering::Release);
}

/// Another number whenever a key changed.
pub fn keys_version() -> u64 {
    KEYS.load(Ordering::Acquire)
}

static CLOSE: AtomicBool = AtomicBool::new(false);

/// For a row that hands over to something of the add-on's own ("Open the mod menu", "Run"): the F10 menu closes after
/// this press.
pub fn close_menu() {
    CLOSE.store(true, Ordering::Release);
}

/// Whether a press asked for that since the last look: the menu's, after each [`Addon::press`].
pub fn take_close() -> bool {
    CLOSE.swap(false, Ordering::AcqRel)
}

/// Runs a call into an add-on; a panic of it is said and nothing else ends.
pub fn guarded<R>(addon: &'static dyn Addon, what: &str, f: impl FnOnce() -> R) -> Option<R> {
    catch_unwind(AssertUnwindSafe(f)).inspect_err(|_| tracing::error!("addon {}: {what} panicked", addon.info().id)).ok()
}

fn failed(id: &str, why: String) {
    tracing::warn!("addon {id}: not in this run: {why}");
    if let Some(e) = list().iter_mut().find(|e| e.addon.info().id == id) {
        e.choice.run = Run::Failed(why);
    }
}

const OTHER_BUILD: &str = "made for another build of the game";

fn made_for(info: &Info, hash: &str) -> bool {
    info.builds.is_empty() || info.builds.contains(&hash)
}

/// The title's file as the add-ons that are on want it; `None`: as it is.
pub fn link(file: &[u8], title: &Title<'_>) -> Option<Vec<u8>> {
    let mut linked: Option<Vec<u8>> = None;
    for (addon, choice) in all() {
        if !choice.running {
            continue;
        }
        if !made_for(addon.info(), title.hash) {
            failed(addon.info().id, OTHER_BUILD.into());
            continue;
        }
        let from = linked.as_deref().unwrap_or(file);
        match guarded(addon, "linking", || addon.link(from, title)) {
            Some(Ok(Some(bytes))) => linked = Some(bytes),
            Some(Ok(None)) => {}
            Some(Err(why)) => failed(addon.info().id, why),
            None => failed(addon.info().id, "linking it panicked".into()),
        }
    }
    linked
}

/// Puts the add-ons in, in their order: those that are on, and the live ones.
///
/// # Safety
/// As [`Addon::install`].
pub unsafe fn install(title: &Title<'_>) {
    for (addon, choice) in all() {
        let info = addon.info();
        if !matches!(choice.run, Run::Off) || !(choice.running || info.live) {
            continue;
        }
        if !made_for(info, title.hash) {
            // (A live one that is off is not missed.)
            if choice.running {
                failed(info.id, OTHER_BUILD.into());
            }
            continue;
        }
        // SAFETY: the caller's promise.
        let why = match guarded(addon, "putting it in", || unsafe { addon.install(title) }) {
            Some(Ok(())) => {
                if let Some(e) = list().iter_mut().find(|e| e.addon.info().id == info.id) {
                    e.choice.run = Run::In;
                }
                if info.live {
                    guarded(addon, "its switch", || addon.set(choice.running));
                }
                continue;
            }
            Some(Err(why)) => why,
            None => "putting it in panicked".into(),
        };
        // SAFETY: the caller's promise.
        match unsafe { chain::undo(info.id) } {
            0 => {}
            n => tracing::info!("addon {}: its {n} hooks taken out again", info.id),
        }
        failed(info.id, why);
    }
    for (addon, c) in all() {
        println!("addon          {}", line(addon, &c, hooks_of(addon.info().id)));
    }
}

/// How many functions of the title `id` hooked.
fn hooks_of(id: &str) -> usize {
    chain::attached().iter().filter(|(_, who)| who.contains(&id)).count()
}

/// The log's line of an add-on: how it stands, what it put in, what decided.
fn line(addon: &'static dyn Addon, c: &Choice, hooks: usize) -> String {
    let mut how = match &c.run {
        Run::In if c.running => "on".to_owned(),
        Run::In | Run::Off => "off".to_owned(),
        Run::Failed(why) => format!("not in this run: {why}"),
    };
    if c.run == Run::In {
        if hooks > 0 {
            how.push_str(&format!(", {hooks} functions hooked"));
        }
        if let Some(parts) = guarded(addon, "what it put in", || addon.parts()).flatten() {
            how.push_str(&format!(", {parts}"));
        }
    }
    format!("{}: {how} ({})", addon.info().name, c.why)
}

/// The topic, whose example is compiled as a test.
#[cfg(doctest)]
#[doc = include_str!("../../../docs/topics/addons.md")]
struct Topic;

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU32, AtomicUsize};

    struct Test {
        info: &'static Info,
        calls: AtomicU32,
    }

    fn test(id: &'static str, on: bool, live: bool) -> &'static Test {
        Box::leak(Box::new(Test { info: Box::leak(Box::new(info(id, on, live))), calls: AtomicU32::new(0) }))
    }

    fn info(id: &'static str, on: bool, live: bool) -> Info {
        Info { id, name: id, line: "", about: "", icon: Icon::Puzzle, on, env: None, live, builds: &[] }
    }

    /// `mov eax, ecx; add eax, 1; ret`, once, on a page of ours.
    fn function() -> usize {
        static AT: std::sync::OnceLock<usize> = std::sync::OnceLock::new();
        *AT.get_or_init(|| larp_loader::callhook::place(ten_times as *const () as usize, &CODE).unwrap())
    }
    const CODE: [u8; 6] = [0x8B, 0xC1, 0x83, 0xC0, 0x01, 0xC3];
    static ON: AtomicUsize = AtomicUsize::new(0);
    extern "system" fn ten_times(v: u32) -> u32 {
        v * 10
    }

    impl Addon for Test {
        fn info(&self) -> &'static Info {
            self.info
        }
        fn forced(&self) -> Option<String> {
            (self.info.id == "asked").then(|| "A_RUN".into())
        }
        fn parts(&self) -> Option<String> {
            Some(format!("all of {}", self.info.id))
        }
        fn link(&self, file: &[u8], _: &Title<'_>) -> Result<Option<Vec<u8>>, String> {
            if self.info.id == "bad" { Err("no".into()) } else { Ok(Some([file, self.info.id.as_bytes()].concat())) }
        }
        unsafe fn install(&self, _: &Title<'_>) -> Result<(), String> {
            self.calls.fetch_add(1, Ordering::Relaxed);
            if self.info.id == "falls" {
                // SAFETY: a test's own code, which nothing runs meanwhile.
                unsafe { chain::attach(function(), &CODE[..5], &[], ten_times as *const () as usize, &ON, "falls") }.unwrap();
                panic!("it falls");
            }
            Ok(())
        }
        fn set(&self, on: bool) {
            self.calls.fetch_add(if on { 100 } else { 1000 }, Ordering::Relaxed);
        }
    }

    #[test]
    fn a_page_asks_once_for_the_menu_to_close() {
        assert!(!take_close());
        close_menu();
        assert!(take_close() && !take_close());
        assert_eq!(settings_file(Path::new("d"), 0x7952_987A), Path::new("d").join("7952987A").join("settings.ini"));
    }

    #[test]
    fn the_variable_wins_then_the_file_then_the_old_choice_then_the_default() {
        let i = Info { env: Some("VAR"), ..info("a-b", true, false) };
        let on = |var, file: &str, before| {
            let c = decide(&i, var, file, before).0;
            (c.on, c.fixed)
        };
        assert_eq!(i.key(), "addon_a_b");
        assert_eq!(on(None, "", None), (true, false));
        assert_eq!(on(None, "", Some(false)), (false, false));
        assert_eq!(on(None, "[addons]\naddon_a_b = on ; a remark\n", Some(false)), (true, false));
        assert_eq!(on(None, "addon_a_b = default\n", Some(false)), (false, false));
        assert_eq!(on(Some("0"), "addon_a_b = on\n", None), (false, true));
        let (c, odd) = decide(&i, Some("maybe"), "addon_a_b = perhaps\n", None);
        assert!(c.on && !c.fixed && odd.len() == 2, "{odd:?}");
    }

    #[test]
    fn a_press_may_ask_the_menu_to_close_once() {
        assert!(!take_close());
        close_menu();
        assert!(take_close() && !take_close());
    }

    #[test]
    fn each_is_linked_and_put_in_by_its_switch_and_one_that_fails_stops_no_other() {
        let one = test("one", true, false);
        let off = test("off", true, false);
        let live = test("live", false, true);
        let bad = test("bad", true, false);
        let falls = test("falls", true, false);
        let here = Path::new(".");
        let title = Title { hash: "h", base: 0, len: 0, folder: here, data: here, title_data: here, cache: here };
        let asked = test("asked", true, false);
        start(&[one, off, live, bad, falls, asked], "addon_off = off\naddon_asked = off\n", here);
        assert_eq!(link(b"x", &title).as_deref(), Some(&b"xonefallsasked"[..]));
        // SAFETY: nothing of a title is touched.
        unsafe { install(&title) };
        assert!(runs("one") && !runs("off") && !runs("live") && !runs("bad") && !runs("falls"));
        assert_eq!(choice("bad").map(|c| c.run), Some(Run::Failed("no".into())));
        assert_eq!([one, off, live, bad].map(|t| t.calls.load(Ordering::Relaxed)), [1, 0, 1001, 0]);
        let c = choice("asked").unwrap();
        assert!(runs("asked") && !c.on && !c.fixed && c.why == "asked for by A_RUN", "in this run, its switch still off: {c:?}");
        // SAFETY: a test's own code, run by this thread.
        let half: extern "system" fn(u32) -> u32 = unsafe { std::mem::transmute(function()) };
        assert_eq!(half(4), 5, "the hook of the one that fell is out again");
        let lines: Vec<String> = all().iter().map(|(a, c)| line(*a, c, 2)).collect();
        assert_eq!(lines[0], "one: on, 2 functions hooked, all of one (the default)");
        assert_eq!(lines[1], "off: off (settings.ini addon_off)");
        assert_eq!(lines[4], "falls: not in this run: putting it in panicked (the default)");
        set("live", true);
        assert!(runs("live"));
        set("one", false);
        assert!(runs("one") && choice("one").is_some_and(|c| !c.on), "at the next start");
    }
}
