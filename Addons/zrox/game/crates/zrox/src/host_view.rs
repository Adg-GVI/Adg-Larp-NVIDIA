//! C3MENU3: the menu drawn by a host that can (larp's layer, docs/topics/ui.md "The mod menu").
//!
//! Such a host keeps a block right after the page it shares ([`crate::runtime`]'s `pad_share`, page version 7) and says
//! in it that it draws, which scripts it has letters for and how many rows its picture has room for. While the menu is
//! open the runtime then writes what stands on it there ([`Said`]: the page's name, the rows in view, what the picked
//! one does) and makes no movie; the host answers with the number of the view it dealt with and with where the menu
//! stands, for the mouse. With another host, a script it lacks, or no answer in time, the movie draws the menu as ever.

use alloc::string::String;
use alloc::vec::Vec;
use core::sync::atomic::{fence, AtomicU32, AtomicU64, AtomicU8, AtomicUsize, Ordering};

use crate::lang::{Script, LANGS};
use crate::menu::{RowKind, View, VISIBLE_ROWS};

/// The block's place after the shared page's start, its size, and the room for text in it.
pub const AT: usize = 4096;
pub const BYTES: usize = 16384;
const ROOM: usize = BYTES - TEXT;
/// How many rows' places it has room for.
const PLACES: usize = 24;

// The host's words: it draws (1); the scripts it has letters for, a bit each ([`Script`]'s number); how many rows it
// has room for; the number of the last view it dealt with; where the menu stands (that number odd while it writes, the
// picture's width and height, how many rows; then rectangles of left, top, right and bottom in the picture's pixels).
const DRAWS: usize = 0;
const SCRIPTS: usize = 4;
const ROWS: usize = 8;
const DONE: usize = 12;
const PLACES_SEQ: usize = 16;
const PICTURE: usize = 20;
const ROW_COUNT: usize = 28;
const PANEL: usize = 32;
const BANNER: usize = 48;
const BAR: usize = 64;
const ROW: usize = 80;
// The menu's words: the view's number (odd while it is written), the text's length, the picked row in view (-1: none),
// the bits below, when it was written (the performance counter's microseconds), the picked row's place and the count.
const SEQ: usize = 480;
const LEN: usize = 484;
const PICKED: usize = 488;
const FLAGS: usize = 492;
const WRITTEN: usize = 496;
const PLACE: usize = 504;
const COUNT: usize = 508;
const TEXT: usize = 512;

/// The menu is open; its page is in the middle of the picture; its bar shows a text being typed; the mouse is on it.
const OPEN: u32 = 1;
const CENTRED: u32 = 2;
const FIELD: u32 = 4;
const MOUSE: u32 = 8;

/// How long a view may stay unanswered (ms) before the movie draws the menu: the first one also waits for the host's
/// letters.
const ANSWER_MS: u64 = 1500;

/// A host's block.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Block(usize);

/// Where the host drew the menu, in pixels of its picture.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Places {
    pub picture: (u32, u32),
    pub panel: [u32; 4],
    pub banner: [u32; 4],
    pub bar: [u32; 4],
    pub rows: Vec<[u32; 4]>,
}

/// Whether a page of `version` whose region is `size` bytes long holds the block.
pub fn there(version: u32, size: usize) -> bool {
    version >= 7 && size >= AT + BYTES
}

impl Block {
    /// The block at `base`.
    ///
    /// # Safety
    /// `BYTES` from `base` on (8 bytes aligned) are committed and writable for the life of the process.
    pub unsafe fn new(base: usize) -> Block {
        Block(base)
    }

    fn word(&self, offset: usize) -> &'static AtomicU32 {
        // SAFETY: inside the block ([`Block::new`]); both sides use atomics.
        unsafe { &*((self.0 + offset) as *const AtomicU32) }
    }

    fn get(&self, offset: usize) -> u32 {
        self.word(offset).load(Ordering::Acquire)
    }

    /// Whether the host draws menus now, in `script`.
    fn draws(&self, script: Script) -> bool {
        self.get(DRAWS) == 1 && self.has(script)
    }

    pub fn has(&self, script: Script) -> bool {
        self.get(SCRIPTS) >> (script as u32) & 1 == 1
    }

    /// How many rows to show.
    pub fn rows(&self) -> usize {
        (self.get(ROWS) as usize).clamp(VISIBLE_ROWS, PLACES)
    }

    /// Where the menu stands, whole; `None` before the host drew it or while it writes.
    pub fn places(&self) -> Option<Places> {
        let rect = |offset: usize| [0, 4, 8, 12].map(|o| self.word(offset + o).load(Ordering::Relaxed));
        (0..3).find_map(|_| {
            let seq = self.get(PLACES_SEQ);
            if seq == 0 || seq & 1 == 1 {
                return None;
            }
            let rows = (self.word(ROW_COUNT).load(Ordering::Relaxed) as usize).min(PLACES);
            let picture = [0, 4].map(|o| self.word(PICTURE + o).load(Ordering::Relaxed));
            let p = Places {
                picture: (picture[0], picture[1]),
                panel: rect(PANEL),
                banner: rect(BANNER),
                bar: rect(BAR),
                rows: (0..rows).map(|i| rect(ROW + 16 * i)).collect(),
            };
            fence(Ordering::Acquire);
            (self.word(PLACES_SEQ).load(Ordering::Relaxed) == seq && picture.iter().all(|v| *v > 0)).then_some(p)
        })
    }

    /// Writes a view (or, `Said::default()`, that the menu is closed); its number.
    fn write(&self, said: &Said, now_us: u64) -> u32 {
        let seq = self.word(SEQ).load(Ordering::Relaxed) | 1;
        self.word(SEQ).store(seq, Ordering::Relaxed);
        fence(Ordering::Release);
        let bytes = &said.text.as_bytes()[..said.text.len().min(ROOM)];
        for (i, b) in bytes.iter().enumerate() {
            // SAFETY: inside the block: `TEXT + ROOM` is its size.
            unsafe { &*((self.0 + TEXT + i) as *const AtomicU8) }.store(*b, Ordering::Relaxed);
        }
        let words = [(LEN, bytes.len() as u32), (PICKED, said.picked as u32), (FLAGS, said.flags), (PLACE, said.place), (COUNT, said.count)];
        for (offset, v) in words {
            self.word(offset).store(v, Ordering::Relaxed);
        }
        // SAFETY: inside the block, at a multiple of 8.
        unsafe { &*((self.0 + WRITTEN) as *const AtomicU64) }.store(now_us, Ordering::Relaxed);
        let seq = seq.wrapping_add(1);
        self.word(SEQ).store(seq, Ordering::Release);
        seq
    }
}

/// What stands on the menu, as the block takes it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Said {
    /// The parts one after another with 0x1F between: the page's name, what a typed text is for, that text, what a click
    /// on the bar does, the line under the banner's name, the four words beside the keys (tabs between), a message, the
    /// rows (a line each: kind, tab, label, tab, detail), what the picked row does.
    text: String,
    picked: i32,
    flags: u32,
    place: u32,
    count: u32,
}

impl Default for Said {
    fn default() -> Said {
        Said { text: String::new(), picked: -1, flags: 0, place: 0, count: 0 }
    }
}

/// What stands around the page's own view.
#[derive(Clone, Debug, Default)]
pub struct Around {
    /// The page asks for a text: its name says what for.
    pub prompt: bool,
    /// The mouse is on the menu: the bar is a button.
    pub mouse: bool,
    /// The first page: going back closes the menu.
    pub first: bool,
    /// A message, in the language shown.
    pub note: Option<String>,
}

impl Said {
    /// `v` in the language shown ([`crate::lang::translate_view`]) for the host.
    pub fn of(v: &View, around: &Around, host: Block) -> Said {
        let [select, back, search, key, close, none] = *crate::lang::own_words();
        let back = if around.first { close } else { back };
        let one = |s: &str| s.replace(|c: char| c.is_control(), " ");
        let lines = |s: &str| s.replace(|c: char| c.is_control() && c != '\n', " ");
        let title: &str = if v.title.is_empty() || v.title == "Z-ROX" { crate::lang::tr("Main menu") } else { &v.title };
        let field = v.search.as_deref().map(|text| (if around.prompt { title } else { search }, text));
        let (name, typed) = field.unwrap_or_default();
        let mut rows = String::new();
        for r in &v.rows {
            let kind = match r.kind {
                RowKind::Action => "a",
                RowKind::Submenu => "s",
                RowKind::Toggle(false) => "0",
                RowKind::Toggle(true) => "1",
            };
            // A language's own name in letters the host has none of (the Language page): in English.
            let label: &str = match LANGS.iter().find(|l| l.own == r.label && !host.has(l.script)) {
                Some(l) => l.english,
                None => &r.label,
            };
            rows.push_str(&alloc::format!("{kind}\t{}\t{}\n", one(label), one(&r.detail)));
        }
        if v.rows.is_empty() {
            rows = alloc::format!("n\t{none}\t");
        }
        let words = alloc::format!("{select}\t{back}\t{search}\t{key}");
        let note = around.note.as_deref().unwrap_or_default();
        let banner = crate::lang::tr(crate::lang_font::BANNER);
        let mut text = [
            &*one(title),
            &*one(name),
            &*one(typed),
            back,
            banner,
            &*words,
            &*lines(note),
            rows.trim_end_matches('\n'),
            &*lines(&v.description),
        ]
        .join("\u{1f}");
        let mut end = text.len().min(ROOM);
        while !text.is_char_boundary(end) {
            end -= 1;
        }
        text.truncate(end);
        let bits = [(OPEN, true), (CENTRED, v.centred), (FIELD, field.is_some()), (MOUSE, around.mouse)];
        Said {
            text,
            picked: v.highlighted.map_or(-1, |h| h as i32),
            flags: bits.iter().filter(|(_, on)| *on).fold(0, |all, (bit, _)| all | bit),
            place: v.position as u32,
            count: v.count as u32,
        }
    }
}

/// The block the menu on screen is drawn from (0: the movie draws it, or it is closed), for the mouse and the span.
static DRAWN: AtomicUsize = AtomicUsize::new(0);

/// Whether a host draws the open menu, and where it stands as soon as that is known.
pub fn drawn() -> Option<Option<Places>> {
    match DRAWN.load(Ordering::Relaxed) {
        0 => None,
        base => Some(Block(base).places()),
    }
}

/// The host as one runtime's menu uses it.
#[derive(Default)]
pub struct Host {
    /// What was written last while the menu is open.
    said: Option<Said>,
    /// That view's number.
    seq: u32,
    /// A view waits for its answer: the host's last answer, and since when (ms) it stands.
    waits: Option<(u32, u64)>,
    /// It did not answer: the movie draws the menu until it closes.
    silent: bool,
}

impl Host {
    /// Whether the host draws this menu (its language's script is `script`) at `now` (ms).
    pub fn takes(&mut self, block: Block, script: Script, now: u64) -> bool {
        if self.silent || !block.draws(script) {
            return false;
        }
        if let Some((seen, since)) = self.waits {
            let done = block.get(DONE);
            if done == self.seq {
                self.waits = None;
            } else if done != seen {
                self.waits = Some((done, now));
            } else if now.saturating_sub(since) > ANSWER_MS {
                self.silent = true;
                return false;
            }
        }
        true
    }

    /// Whether the host was given a menu that is still open.
    pub fn shows(&self) -> bool {
        self.said.is_some()
    }

    /// Whether the host gave no answer since the menu opened.
    pub fn silent(&self) -> bool {
        self.silent
    }

    /// Gives the host what stands on the menu, if that changed. `us`: the clock of [`zrox_rt::sys::now_us`].
    pub fn show(&mut self, block: Block, said: Said, now: u64, us: impl FnOnce() -> u64) {
        DRAWN.store(block.0, Ordering::Relaxed);
        if self.said.as_ref() == Some(&said) {
            return;
        }
        self.seq = block.write(&said, us());
        self.said = Some(said);
        self.waits = self.waits.or(Some((block.get(DONE), now)));
    }

    /// The host draws the menu no more: it closed (`open` false), or the movie goes on with it.
    pub fn end(&mut self, block: Option<Block>, open: bool, us: impl FnOnce() -> u64) {
        if self.said.take().is_some() {
            DRAWN.store(0, Ordering::Relaxed);
            if let Some(block) = block {
                block.write(&Said::default(), us());
            }
        }
        self.waits = None;
        self.silent &= open;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::menu::Row;
    use alloc::boxed::Box;
    use alloc::vec;

    /// A block in ordinary memory, its host drawing every script but Hindi's.
    fn block() -> Block {
        let memory: &'static [AtomicU64] = Box::leak((0..BYTES / 8).map(|_| AtomicU64::new(0)).collect::<Vec<_>>().into_boxed_slice());
        // SAFETY: `BYTES` long, aligned, never freed.
        let b = unsafe { Block::new(memory.as_ptr() as usize) };
        for (offset, v) in [(DRAWS, 1), (SCRIPTS, 0b11_1111), (ROWS, 12)] {
            b.word(offset).store(v, Ordering::Relaxed);
        }
        b
    }

    fn text(b: Block) -> String {
        let len = b.get(LEN) as usize;
        let bytes = (0..len).map(|i| unsafe { &*((b.0 + TEXT + i) as *const AtomicU8) }.load(Ordering::Relaxed)).collect();
        String::from_utf8(bytes).expect("whole letters")
    }

    fn weapons() -> View {
        View {
            title: "Weapons".into(),
            search: Some("gun".into()),
            rows: vec![
                Row::action("Heal").detail("H"),
                Row::submenu("Looks"),
                Row::toggle("Infinite ammo", true).detail("Num 1"),
                Row::toggle("No spread", false),
            ],
            highlighted: Some(2),
            position: 13,
            count: 41,
            description: "No reloading.\n\nInsert: a key of its own.".into(),
            centred: false,
        }
    }

    /// The layer's test (`crates/larp-hle/src/modview.rs` `SAMPLE`) reads the same text at the same offsets.
    #[test]
    fn the_view_is_written_as_the_layer_reads_it() {
        assert_eq!((DONE, PLACES_SEQ, PICTURE, ROW_COUNT, PANEL, BANNER, BAR, ROW), (12, 16, 20, 28, 32, 48, 64, 80));
        assert_eq!((ROW + 16 * PLACES <= SEQ, SEQ, LEN, PICKED, FLAGS, WRITTEN, PLACE, COUNT, TEXT), (true, 480, 484, 488, 492, 496, 504, 508, 512));
        let b = block();
        let around = Around { mouse: true, note: Some("Saved".into()), ..Around::default() };
        assert_eq!(b.write(&Said::of(&weapons(), &around, b), 77), 2);
        assert_eq!(
            text(b),
            "Weapons\x1fSearch\x1fgun\x1fBack\x1fMOD MENU\x1fSelect\tBack\tSearch\tSet key\x1fSaved\x1fa\tHeal\tH\ns\tLooks\t\n1\tInfinite ammo\tNum 1\n0\tNo spread\t\x1fNo reloading.\n\nInsert: a key of its own."
        );
        assert_eq!((b.get(SEQ), b.get(PICKED), b.get(FLAGS), b.get(PLACE), b.get(COUNT)), (2, 2, OPEN | FIELD | MOUSE, 13, 41));
        assert_eq!((b.get(WRITTEN), b.get(WRITTEN + 4)), (77, 0));
        // Closed: no bit, nothing picked.
        assert_eq!(b.write(&Said::default(), 78), 4);
        assert_eq!((b.get(LEN), b.get(FLAGS), b.get(PICKED) as i32), (0, 0, -1));
    }

    #[test]
    fn a_page_says_what_it_is_for() {
        let b = block();
        let part = |v: &View, a: &Around, n: usize| String::from(Said::of(v, a, b).text.split('\x1f').nth(n).unwrap());
        let (plain, prompt) = (Around::default(), Around { prompt: true, first: true, ..Around::default() });
        assert_eq!((part(&weapons(), &plain, 1), part(&weapons(), &prompt, 1)), ("Search".into(), "Weapons".into()), "a prompt's name");
        assert_eq!((part(&weapons(), &plain, 3), part(&weapons(), &prompt, 3)), ("Back".into(), "Close".into()));
        let main = View { title: "Z-ROX".into(), search: None, rows: vec![], highlighted: None, ..weapons() };
        assert_eq!(part(&main, &plain, 0), "Main menu");
        assert_eq!(part(&main, &plain, 7), "n\tNo matches\t");
        assert_eq!(Said::of(&main, &plain, b).flags, OPEN);
        assert_eq!(Said::of(&View { centred: true, ..main }, &plain, b).flags, OPEN | CENTRED);
        // Nothing in a text can end its part; the Language page names Hindi in letters the host has.
        let odd = View { title: "a\x1fb\tc\nd".into(), rows: vec![Row::action("हिन्दी").detail("x\ty"), Row::action("日本語")], ..weapons() };
        assert_eq!((part(&odd, &plain, 0), part(&odd, &plain, 7)), ("a b c d".into(), "a\tHindi\tx y\na\t日本語\t".into()));
    }

    #[test]
    fn a_text_past_the_room_is_cut_between_letters() {
        let b = block();
        for lead in 0..3 {
            let v = View { description: "x".repeat(lead) + &"語".repeat(ROOM), ..weapons() };
            let said = Said::of(&v, &Around::default(), b);
            assert!(said.text.len() <= ROOM && said.text.len() > ROOM - 3 && said.text.ends_with('語'), "{}", said.text.len());
            b.write(&said, 0);
            assert_eq!(text(b), said.text);
        }
    }

    #[test]
    fn an_older_host_or_a_short_page_has_no_block() {
        assert!(there(7, AT + BYTES) && there(8, 65536));
        assert!(!there(6, AT + BYTES), "a host from before");
        assert!(!there(7, 4096), "not all of it is there");
    }

    #[test]
    fn the_host_draws_while_it_answers() {
        let b = block();
        let mut h = Host::default();
        let say = |title: &str| Said::of(&View { title: title.into(), ..weapons() }, &Around::default(), b);
        let answer = |seq: u32| b.word(DONE).store(seq, Ordering::Relaxed);
        assert!(!h.takes(b, Script::Devanagari, 0), "a script it has no letters for: the movie");
        b.word(DRAWS).store(0, Ordering::Relaxed);
        assert!(!h.takes(b, Script::Latin, 0), "it does not draw yet");
        b.word(DRAWS).store(1, Ordering::Relaxed);
        assert!(h.takes(b, Script::Latin, 0) && !h.shows());
        h.show(b, say("one"), 100, || 1);
        assert!(h.shows() && b.get(SEQ) == 2);
        h.show(b, say("one"), 116, || panic!("the same again is not written"));
        assert!(h.takes(b, Script::Latin, 1600), "it has {ANSWER_MS} ms");
        // An answer that lags behind a held key is an answer.
        answer(2);
        h.show(b, say("two"), 1600, || 2);
        h.show(b, say("three"), 1650, || 3);
        assert!(h.takes(b, Script::Latin, 3000));
        answer(4);
        assert!(h.takes(b, Script::Latin, 3200) && h.takes(b, Script::Latin, 4600));
        answer(6);
        assert!(h.takes(b, Script::Latin, 9000) && h.takes(b, Script::Latin, 99_000), "answered: nothing waits");
        // None at all: the movie, until the menu closes.
        h.show(b, say("four"), 100_000, || 4);
        assert!(h.takes(b, Script::Latin, 101_500) && !h.takes(b, Script::Latin, 101_501));
        h.end(Some(b), true, || 5);
        assert!(!h.shows() && b.get(FLAGS) == 0 && h.silent());
        assert!(!h.takes(b, Script::Latin, 101_600));
        h.end(None, false, || panic!("nothing of ours is shown"));
        assert!(h.takes(b, Script::Latin, 102_000), "asked again at the next opening");
    }

    #[test]
    fn the_places_are_read_whole() {
        let b = block();
        assert_eq!(b.places(), None, "nothing drawn yet");
        let put = |offset: usize, v: u32| b.word(offset).store(v, Ordering::Relaxed);
        for i in 0..4 + 4 * 3 + 4 * 2 {
            put(PLACES_SEQ + 4 * i, 100 + i as u32);
        }
        (put(PLACES_SEQ, 3), put(ROW_COUNT, 2));
        assert_eq!(b.places(), None, "odd: it writes");
        put(PLACES_SEQ, 4);
        let p = b.places().expect("written");
        assert_eq!((p.picture, p.panel, p.rows.len()), ((101, 102), [104, 105, 106, 107], 2));
        assert_eq!((p.banner[0], p.bar[0], p.rows[1]), (108, 112, [120, 121, 122, 123]));
        put(ROW_COUNT, 5000);
        assert_eq!(b.places().unwrap().rows.len(), PLACES);
        assert_eq!((b.rows(), put(ROWS, 0), b.rows()), (12, (), 10), "never fewer than the movie's");
    }
}
