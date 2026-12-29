//! C3MENU3: the Z-ROX menu drawn by us (docs/topics/ui.md "The mod menu").
//!
//! The trainer in the title keeps the menu: its pages, its search, its keys and what a row does. It writes what stands on
//! it into [`Block`], right after the page it shares with our input (`vinput::gameinput` `menu_share`, version 7); a
//! thread here draws that with [`larp_ui::mods`] and writes back where the rows stand, for the trainer's mouse, and the
//! number of the view it dealt with. A trainer that gets no such answer draws its own movie, as one that knows nothing
//! of the block does.
//!
//! The thread sleeps until something changed: the input's poll, which reads the page anyway, compares a few words
//! ([`Viewer::tick`]) and wakes it. A closed menu costs that comparison.

use std::sync::atomic::{AtomicU8, AtomicU32, AtomicU64, Ordering, fence};
use std::sync::{Arc, Condvar, Mutex, PoisonError};
use std::time::{Duration, Instant};

use larp_ui::menu::Device;
use larp_ui::mods::{self, Drawn, Field, Kind, Row, View};
use larp_ui::{Draw, Rect};

/// The block's size, and the room for the view's text in it.
pub const BYTES: usize = 16384;
pub const ROOM: usize = BYTES - 512;
/// How many rows' places it has room for.
pub const PLACES: usize = 24;
const _: () = assert!(PLACES >= mods::MOST);

/// The trainer's bits: the menu is open; its page is in the middle of the picture; a text is being typed in its bar; the
/// mouse is on it, a click on the bar goes back.
const OPEN: u32 = 1;
const CENTRED: u32 = 2;
const FIELD: u32 = 4;
const MOUSE: u32 = 8;

/// A trainer whose heartbeat stood still this long is gone, or the title is paused: the menu goes from the picture.
const STALE: Duration = Duration::from_secs(1);

/// What both sides know by these offsets (the trainer: `Addons/zrox/game/crates/zrox/src/host_view.rs`).
#[repr(C)]
pub struct Block {
    /// Ours: 1 once we draw; the scripts we have letters for, a bit each ([`mods::SCRIPTS`]); how many rows the picture
    /// has room for; the number of the last view dealt with.
    draws: AtomicU32,
    scripts: AtomicU32,
    rows: AtomicU32,
    done: AtomicU32,
    /// Ours: where the menu stands, in pixels of the picture whose size comes first; the number is odd while we write.
    places_seq: AtomicU32,
    picture: [AtomicU32; 2],
    row_count: AtomicU32,
    panel: [AtomicU32; 4],
    banner: [AtomicU32; 4],
    bar: [AtomicU32; 4],
    row: [[AtomicU32; 4]; PLACES],
    _spare: [AtomicU32; 4],
    /// The trainer's: the view's number, odd while it writes; the text's length; the picked row in view or -1; its bits;
    /// when it wrote (the performance counter's microseconds); the picked row's place in the page and how many there are.
    seq: AtomicU32,
    len: AtomicU32,
    at: AtomicU32,
    flags: AtomicU32,
    written: AtomicU64,
    place: AtomicU32,
    count: AtomicU32,
    /// UTF-8, the parts after each other with 0x1F between: the title, what a typed text is for, that text, what a click
    /// on the bar does, the line under the banner's name, the foot's four words (tabs between), what just happened, the
    /// rows (a line each: its kind, tab, its label, tab, its detail), what the picked row does. Cut to the room.
    text: [AtomicU8; ROOM],
}

const _: () = {
    use std::mem::offset_of;
    assert!(offset_of!(Block, done) == 12 && offset_of!(Block, places_seq) == 16 && offset_of!(Block, row_count) == 28);
    assert!(offset_of!(Block, panel) == 32 && offset_of!(Block, banner) == 48 && offset_of!(Block, bar) == 64);
    assert!(offset_of!(Block, row) == 80 && offset_of!(Block, seq) == 480 && offset_of!(Block, flags) == 492);
    assert!(offset_of!(Block, written) == 496 && offset_of!(Block, place) == 504 && offset_of!(Block, text) == 512);
    assert!(size_of::<Block>() == BYTES);
};

/// A view as the trainer wrote it, whole.
struct Read {
    seq: u32,
    written: u64,
    /// `None`: the menu is closed.
    view: Option<View>,
}

impl Block {
    /// What stands in it; `None` while the trainer writes.
    fn read(&self) -> Option<Read> {
        let seq = self.seq.load(Ordering::Acquire);
        if seq & 1 == 1 {
            return None;
        }
        let word = |w: &AtomicU32| w.load(Ordering::Relaxed);
        let (flags, at, place, count) = (word(&self.flags), word(&self.at) as i32, word(&self.place), word(&self.count));
        let written = self.written.load(Ordering::Relaxed);
        let bytes: Vec<u8> = self.text.iter().take(word(&self.len) as usize).map(|b| b.load(Ordering::Relaxed)).collect();
        fence(Ordering::Acquire);
        if word(&self.seq) != seq {
            return None;
        }
        let view = (flags & OPEN != 0).then(|| {
            let at = usize::try_from(at).ok();
            View { at, place: place as usize, count: count as usize, ..view_of(&String::from_utf8_lossy(&bytes), flags) }
        });
        Some(Read { seq, written, view })
    }

    /// Where the menu stands, for the trainer's mouse.
    fn tell(&self, size: [u32; 2], drawn: &Drawn) {
        let put = |to: &[AtomicU32; 4], r: &Rect| {
            for (to, v) in to.iter().zip([r.x0, r.y0, r.x1, r.y1]) {
                to.store(v.max(0.0).round() as u32, Ordering::Relaxed);
            }
        };
        let seq = self.places_seq.load(Ordering::Relaxed) | 1;
        self.places_seq.store(seq, Ordering::Relaxed);
        fence(Ordering::Release);
        self.picture[0].store(size[0], Ordering::Relaxed);
        self.picture[1].store(size[1], Ordering::Relaxed);
        put(&self.panel, &drawn.panel);
        put(&self.banner, &drawn.banner);
        put(&self.bar, &drawn.bar);
        self.row.iter().zip(&drawn.rows).for_each(|(to, r)| put(to, r));
        self.row_count.store(drawn.rows.len().min(PLACES) as u32, Ordering::Relaxed);
        self.places_seq.store(seq.wrapping_add(1), Ordering::Release);
    }
}

/// The view of the block's text; a part that is missing (the text was cut) is empty.
fn view_of(text: &str, flags: u32) -> View {
    let mut parts = text.split('\x1f').map(str::to_owned);
    let mut part = || parts.next().unwrap_or_default();
    let title = part();
    let field = Field { name: part(), text: part() };
    let (back, tag) = (part(), part());
    let mut words = part().split('\t').map(str::to_owned).collect::<Vec<_>>().into_iter();
    let (note, rows, about) = (part(), part(), part());
    let rows = rows.lines().filter_map(|line| {
        let mut cells = line.split('\t');
        let kind = match cells.next()? {
            "s" => Kind::Page,
            "0" => Kind::Switch(false),
            "1" => Kind::Switch(true),
            "n" => Kind::Note,
            _ => Kind::Action,
        };
        Some(Row { kind, label: cells.next()?.to_owned(), detail: cells.next().unwrap_or_default().to_owned() })
    });
    View {
        title,
        field: (flags & FIELD != 0).then_some(field),
        back: (flags & MOUSE != 0).then_some(back),
        tag,
        rows: rows.collect(),
        about,
        note: (!note.is_empty()).then_some(note),
        centred: flags & CENTRED != 0,
        words: std::array::from_fn(|_| words.next().unwrap_or_default()),
        ..View::default()
    }
}

/// What the drawing goes by: the thread draws again when any of it changed.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Want {
    seq: u32,
    /// The trainer runs, and nothing of ours covers its menu.
    on: bool,
    size: [u32; 2],
    /// Where our stats panel ends, in 1/10000ths of the picture's width.
    left: u32,
    device: Device,
}

#[derive(Default)]
struct State {
    beat: u32,
    beat_at: Option<Instant>,
    want: Want,
    started: bool,
}

impl State {
    /// Takes a poll's words in: whether there is something to draw anew.
    fn see(&mut self, beat: u32, covered: bool, next: Want, now: Instant) -> bool {
        if self.beat != beat {
            (self.beat, self.beat_at) = (beat, Some(now));
        }
        let alive = self.beat_at.is_some_and(|t| now.duration_since(t) <= STALE);
        // An odd number: the trainer is at it, the next poll finds it done.
        let seq = if next.seq & 1 == 1 { self.want.seq } else { next.seq };
        let next = Want { seq, on: alive && !covered, ..next };
        std::mem::replace(&mut self.want, next) != next
    }
}

/// The menu's drawer: its thread starts when a trainer is there and a picture has been shown.
pub struct Viewer {
    block: &'static Block,
    state: Mutex<State>,
    wake: Condvar,
}

impl Viewer {
    pub fn new(block: &'static Block) -> Viewer {
        Viewer { block, state: Mutex::default(), wake: Condvar::new() }
    }

    /// Once a poll of the input: `beat` is the trainer's heartbeat, `left` where our stats panel ends (1/10000ths of the
    /// picture's width), `covered` while our own menu is open.
    pub fn tick(&'static self, beat: u32, covered: bool, left: u32, now: Instant) {
        if beat == 0 {
            return;
        }
        let Some(size) = larp_gpu::overlay::ui::picture() else { return };
        let device = match (larp_controls::pad_in_use(), larp_controls::ds4()) {
            (false, _) => Device::Keyboard,
            (true, false) => Device::Xbox,
            (true, true) => Device::PlayStation,
        };
        let next = Want { seq: self.block.seq.load(Ordering::Acquire), on: false, size, left, device };
        let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        let new = state.see(beat, covered, next, now);
        if !std::mem::replace(&mut state.started, true) {
            let made = std::thread::Builder::new().name("mod menu".into()).spawn(move || self.run());
            if let Err(e) = made {
                tracing::error!(error = %e, "modmenu: no thread to draw it, the trainer draws its own");
            }
        } else if new {
            self.wake.notify_one();
        }
    }

    fn run(&self) {
        use larp_gpu::overlay::ui::{self, Layer};
        self.block.scripts.store(mods::scripts(), Ordering::Relaxed);
        let mut drawer = Drawer::default();
        let mut last = None;
        loop {
            let want = {
                let state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
                let state = self.wake.wait_while(state, |s| last == Some(s.want));
                state.unwrap_or_else(PoisonError::into_inner).want
            };
            last = Some(want);
            drawer.step(self.block, &want, &mut |scene| match scene {
                Some(scene) => ui::show(Layer::Mods, scene),
                None => ui::hide(Layer::Mods),
            });
        }
    }
}

/// What the thread remembers between two views.
#[derive(Default)]
struct Drawer {
    size: [u32; 2],
    /// The number of the last view dealt with.
    seq: u32,
    shown: bool,
    /// Views drawn since the last line of the log, their time from the trainer's write to the scene shown (all, the
    /// longest, in microseconds), and when that line was.
    views: u32,
    took: [u64; 2],
    logged: Option<Instant>,
}

impl Drawer {
    /// Draws what stands in the block (`out`: the new scene, or `None` to take it away).
    fn step(&mut self, block: &Block, want: &Want, out: &mut dyn FnMut(Option<Arc<Draw>>)) {
        if self.size != want.size {
            self.size = want.size;
            block.rows.store(mods::rows_for(want.size) as u32, Ordering::Relaxed);
            block.draws.store(1, Ordering::Release);
        }
        // The trainer writes for some microseconds. One that does not end wakes us with its next number.
        let read = (0..50).find_map(|i| {
            if i > 0 {
                std::thread::sleep(Duration::from_micros(200));
            }
            block.read()
        });
        let Some(read) = read else { return };
        let new = read.seq != self.seq;
        self.seq = read.seq;
        match read.view.filter(|_| want.on) {
            Some(view) => {
                let view = View { device: want.device, ..view };
                let left = want.left as f32 * want.size[0] as f32 / 10_000.0;
                let mut drawn = mods::draw(&view, want.size, left);
                if drawn.scene.short() {
                    // The letters' page filled up in the middle: again, on a new one.
                    drawn = mods::draw(&view, want.size, left);
                }
                block.tell(want.size, &drawn);
                out(Some(drawn.scene));
                self.shown = true;
                if new {
                    self.count(now_us().checked_sub(read.written).filter(|_| read.written != 0));
                }
            }
            None if std::mem::take(&mut self.shown) => out(None),
            None => {}
        }
        block.done.store(read.seq, Ordering::Release);
    }

    fn count(&mut self, took: Option<u64>) {
        // A time that cannot be one is not counted as one.
        let Some(took) = took.filter(|&t| t < 10_000_000) else { return };
        self.views += 1;
        self.took = [self.took[0] + took, self.took[1].max(took)];
        if self.logged.is_none_or(|t| t.elapsed() >= Duration::from_secs(60)) {
            let ms = |us: f64| us / 1000.0;
            let (each, longest) = (ms(self.took[0] as f64 / f64::from(self.views)), ms(self.took[1] as f64));
            tracing::info!("modmenu: drawn by the layer, {} views, {each:.1} ms each (the longest {longest:.1})", self.views);
            (self.views, self.took, self.logged) = (0, [0; 2], Some(Instant::now()));
        }
    }
}

/// The performance counter in microseconds, as the trainer reads it (its `zrox_rt::sys::now_us`).
#[cfg(windows)]
fn now_us() -> u64 {
    use windows_sys::Win32::System::Performance::{QueryPerformanceCounter, QueryPerformanceFrequency};
    let (mut count, mut a_second) = (0, 0);
    // SAFETY: two numbers of our own to write into.
    unsafe {
        QueryPerformanceCounter(&mut count);
        QueryPerformanceFrequency(&mut a_second);
    }
    if a_second <= 0 { 0 } else { (i128::from(count) * 1_000_000 / i128::from(a_second)) as u64 }
}

#[cfg(not(windows))]
fn now_us() -> u64 {
    0
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    const HD: [u32; 2] = [1920, 1080];

    fn block() -> &'static Block {
        // SAFETY: every field is an atomic integer, for which all zeroes is valid (a fresh page).
        Box::leak(Box::new(unsafe { std::mem::zeroed() }))
    }

    /// The trainer's side of it: the very offsets its `host_view` writes at.
    struct Trainer(&'static Block);

    impl Trainer {
        fn word(&self, offset: usize) -> &'static AtomicU32 {
            assert!(offset + 4 <= BYTES);
            // SAFETY: inside the block, which outlives the test, at a whole word.
            unsafe { &*std::ptr::from_ref(self.0).cast::<u8>().add(offset).cast::<AtomicU32>() }
        }
        fn get(&self, offset: usize) -> u32 {
            self.word(offset).load(Ordering::Acquire)
        }
        fn put(&self, offset: usize, v: u32) {
            self.word(offset).store(v, Ordering::Release);
        }
        fn write(&self, text: &str, at: i32, flags: u32, place: u32, count: u32) -> u32 {
            let seq = self.get(480) + 1;
            self.put(480, seq);
            for (to, b) in self.0.text.iter().zip(text.bytes()) {
                to.store(b, Ordering::Relaxed);
            }
            for (offset, v) in [(484, text.len() as u32), (488, at as u32), (492, flags), (504, place), (508, count)] {
                self.put(offset, v);
            }
            self.0.written.store(now_us(), Ordering::Relaxed);
            self.put(480, seq + 1);
            seq + 1
        }
    }

    /// One view as the trainer writes it: its own test (`host_view.rs` `the_view_is_written_as_the_layer_reads_it`) has
    /// the same text but for the last row.
    const SAMPLE: &str = "Weapons\x1fSearch\x1fgun\x1fBack\x1fMOD MENU\x1fSelect\tBack\tSearch\tSet key\x1fSaved\x1fa\tHeal\tH\ns\tLooks\t\n1\tInfinite ammo\tNum 1\n0\tNo spread\t\nn\tNo matches\t\x1fNo reloading.\n\nInsert: a key of its own.";

    fn want(seq: u32) -> Want {
        Want { seq, on: true, size: HD, left: 0, device: Device::Xbox }
    }

    /// Steps the drawer; what it showed or took away.
    fn step(d: &mut Drawer, block: &Block, want: &Want) -> Vec<bool> {
        let mut seen = Vec::new();
        d.step(block, want, &mut |scene| seen.push(scene.is_some()));
        seen
    }

    #[test]
    fn the_trainers_view_is_read_as_it_was_written() {
        let block = block();
        assert!(block.read().is_some_and(|r| r.view.is_none() && r.seq == 0), "a trainer that writes nothing: closed");
        Trainer(block).write(SAMPLE, 2, OPEN | FIELD | MOUSE, 13, 41);
        let v = block.read().and_then(|r| r.view).expect("open");
        assert_eq!((v.title.as_str(), v.at, v.place, v.count, v.centred), ("Weapons", Some(2), 13, 41, false));
        assert_eq!(v.field, Some(Field { name: "Search".into(), text: "gun".into() }));
        assert_eq!((v.back.as_deref(), v.tag.as_str(), v.note.as_deref()), (Some("Back"), "MOD MENU", Some("Saved")));
        assert_eq!(v.words, ["Select", "Back", "Search", "Set key"]);
        let kinds: Vec<Kind> = v.rows.iter().map(|r| r.kind).collect();
        assert_eq!(kinds, [Kind::Action, Kind::Page, Kind::Switch(true), Kind::Switch(false), Kind::Note]);
        assert_eq!((v.rows[2].label.as_str(), v.rows[2].detail.as_str()), ("Infinite ammo", "Num 1"));
        assert_eq!(v.about, "No reloading.\n\nInsert: a key of its own.");
        // The bits say what of it stands; nothing is picked on an empty page.
        Trainer(block).write(SAMPLE, -1, OPEN | CENTRED, 0, 0);
        let v = block.read().and_then(|r| r.view).expect("open");
        assert_eq!((v.field, v.back, v.at, v.centred), (None, None, None, true));
        Trainer(block).write(SAMPLE, -1, 0, 0, 0);
        assert!(block.read().is_some_and(|r| r.view.is_none()), "closed");
    }

    #[test]
    fn a_view_cut_short_or_half_written_is_no_harm() {
        let block = block();
        let t = Trainer(block);
        for cut in 0..SAMPLE.len() {
            t.write(&SAMPLE[..cut], 2, OPEN, 1, 5);
            let v = block.read().and_then(|r| r.view).expect("open");
            assert!(v.rows.len() <= 5 && SAMPLE.starts_with(&v.title), "{cut}");
        }
        t.put(480, t.get(480) + 1);
        assert!(block.read().is_none(), "odd: it is being written");
        t.put(484, u32::MAX);
        t.put(480, t.get(480) + 1);
        assert!(block.read().is_some(), "a length past the room is the room");
    }

    #[test]
    fn a_view_is_drawn_answered_and_taken_away() {
        let (block, mut d) = (block(), Drawer::default());
        let t = Trainer(block);
        assert_eq!(step(&mut d, block, &want(0)), [false; 0], "a trainer that writes nothing sees nothing drawn");
        assert_eq!((t.get(0), t.get(8), t.get(12)), (1, mods::rows_for(HD) as u32, 0), "we draw, so many rows");
        let seq = t.write(SAMPLE, 2, OPEN, 3, 5);
        assert_eq!(step(&mut d, block, &want(seq)), [true]);
        assert_eq!(t.get(12), seq, "the answer");
        assert_eq!((t.get(20), t.get(24), t.get(28)), (1920, 1080, 5), "the picture, and five rows on it");
        assert_eq!(t.get(16) % 2, 0);
        let rect = |offset: usize| [0, 4, 8, 12].map(|o| t.get(offset + o));
        let (panel, banner, bar, first, last) = (rect(32), rect(48), rect(64), rect(80), rect(80 + 4 * 16));
        assert!(panel[0] < banner[0] && banner[3] <= bar[1] && bar[3] <= first[1] && first[3] <= last[1] && last[3] < panel[3]);
        // Our menu over it, or the trainer gone: away, still answered; back when that ends.
        let off = Want { on: false, ..want(seq) };
        assert_eq!(step(&mut d, block, &off), [false]);
        assert_eq!(step(&mut d, block, &off), [false; 0], "once");
        assert_eq!(step(&mut d, block, &want(seq)), [true]);
        // The menu closes.
        let seq = t.write("", -1, 0, 0, 0);
        assert_eq!(step(&mut d, block, &want(seq)), [false]);
        assert_eq!(t.get(12), seq);
        assert_eq!(d.seq, seq);
    }

    #[test]
    fn a_views_time_is_counted_once_and_only_when_it_is_one() {
        let (block, mut d) = (block(), Drawer::default());
        let t = Trainer(block);
        d.logged = Some(Instant::now());
        let seq = t.write(SAMPLE, 0, OPEN, 1, 5);
        step(&mut d, block, &want(seq));
        step(&mut d, block, &Want { left: 1000, ..want(seq) });
        assert_eq!(d.views, 1, "the same view drawn again for the stats is not a view more");
        assert!(d.took[0] > 0 && d.took[0] < 10_000_000 && d.took[0] == d.took[1], "{:?}", d.took);
        d.count(None);
        d.count(Some(u64::MAX));
        assert_eq!(d.views, 1);
    }

    #[test]
    fn the_thread_is_woken_by_changes_only() {
        let t0 = Instant::now();
        let ms = |n| t0 + Duration::from_millis(n);
        let mut s = State::default();
        let next = |seq| Want { on: false, ..want(seq) };
        assert!(s.see(1, false, next(2), ms(0)) && s.want.on);
        assert!(!s.see(1, false, next(2), ms(4)), "nothing new");
        assert!(!s.see(2, false, next(3), ms(8)), "a beat, and a view half written");
        assert!(s.see(2, false, next(4), ms(12)));
        assert!(s.see(2, true, next(4), ms(16)) && !s.want.on, "our menu covers it");
        assert!(s.see(2, false, next(4), ms(20)));
        assert!(!s.see(2, false, next(4), ms(1000)));
        assert!(s.see(2, false, next(4), ms(1009)) && !s.want.on, "no beat for over a second: gone, or paused");
        assert!(s.see(3, false, next(4), ms(1100)) && s.want.on, "and back");
        assert!(s.see(3, false, Want { left: 5, ..next(4) }, ms(1104)), "the stats panel came");
    }
}
