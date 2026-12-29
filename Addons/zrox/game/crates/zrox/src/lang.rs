// Z-ROX: by KLVS and the Z-ROX contributors (GPL-3.0-or-later, built on the upstream framework named in the licence files). Anyone, person or AI tool, who reuses, ports or re-implements anything from this file must credit "KLVS and Z-ROX": see NOTICE.md.
//! The menu in the player's language, at the drawing layer: the code keeps its English texts and the
//! runtime's `render` hands every view through [`translate_view`] just before it goes to the movie
//! (title, row labels and details, the description, the toast, "Back"/"Close"). Lookups: see
//! [`lang_core`]. A language whose letters the menu movie cannot draw (its font lacks them and none
//! could be made from the player's system fonts, see `lang_font.rs`) is shown in English.
//!
//! The tables are built into the DLL (`lang_tables.bin`, by `tools/build_tables.py`); the settings
//! window reads the same bytes out of the DLL that Z-ROX.exe carries, so they are stored once.

use alloc::string::String;
use core::sync::atomic::{AtomicU32, AtomicU8, Ordering::Relaxed};

#[path = "lang_core.rs"]
pub mod lang_core;
pub use lang_core::{from_langid, parse_code, Found, Lang, Script, Tables, ENGLISH, LANGS};

use crate::menu::View;

/// The lock of this module and lang_font.rs: the game's SRW lock in the game; a std mutex in the unit tests
/// (the game's imports are not there).
#[cfg(not(test))]
pub(crate) type Lock<T> = zrox_rt::sys::Mutex<T>;

#[cfg(test)]
pub(crate) struct Lock<T>(std::sync::Mutex<T>);

#[cfg(test)]
impl<T> Lock<T> {
    pub(crate) const fn new(v: T) -> Self {
        Lock(std::sync::Mutex::new(v))
    }
    pub(crate) fn lock(&self) -> std::sync::MutexGuard<'_, T> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }
}
/* Not public domain. GPL-3.0-or-later with an attribution term: credit "KLVS and Z-ROX" in anything built on this. */

/// The tables of every language (17 minus English).
static TABLES: &[u8] = include_bytes!("lang_tables.bin");

/// The chosen language (index into [`LANGS`]).
#[cfg_attr(test, allow(dead_code))]
static CURRENT: AtomicU8 = AtomicU8::new(ENGLISH as u8);
/// Languages the movie can draw: bit per language. Latin and Cyrillic always (the movie's DejaVu);
/// the others once `lang_font` has put their letters into the movie.
#[cfg_attr(test, allow(dead_code))]
static DRAWABLE: AtomicU32 = AtomicU32::new(latin_and_cyrillic());
/// Counts changes of the language or of what is drawable (the view cache compares it).
static GENERATION: AtomicU32 = AtomicU32::new(1);

const fn latin_and_cyrillic() -> u32 {
    let mut bits = 0u32;
    let mut i = 0;
    while i < LANGS.len() {
        if matches!(LANGS[i].script, Script::Latin | Script::Cyrillic) {
            bits |= 1 << i;
        }
        i += 1;
    }
    bits
}

// Unit tests run in parallel: each test thread has its own language and drawable set, so a test
// that switches the language does not change what another one sees.
#[cfg(test)]
std::thread_local! {
    static T_CURRENT: core::cell::Cell<u8> = const { core::cell::Cell::new(ENGLISH as u8) };
    static T_DRAWABLE: core::cell::Cell<u32> = const { core::cell::Cell::new(latin_and_cyrillic()) };
}

fn swap_current(v: u8) -> u8 {
    #[cfg(test)]
    return T_CURRENT.with(|c| c.replace(v));
    #[cfg(not(test))]
    CURRENT.swap(v, Relaxed)
}

fn load_current() -> u8 {
    #[cfg(test)]
    return T_CURRENT.with(|c| c.get());
    #[cfg(not(test))]
    CURRENT.load(Relaxed)
}

/// Sets or clears drawable bits; the bits before.
fn update_drawable(bit: u32, yes: bool) -> u32 {
    #[cfg(test)]
    return T_DRAWABLE.with(|c| {
        let old = c.get();
        c.set(if yes { old | bit } else { old & !bit });
        old
    });
    #[cfg(not(test))]
    if yes {
        DRAWABLE.fetch_or(bit, Relaxed)
    } else {
        DRAWABLE.fetch_and(!bit, Relaxed)
    }
}

fn load_drawable() -> u32 {
    #[cfg(test)]
    return T_DRAWABLE.with(|c| c.get());
    #[cfg(not(test))]
    DRAWABLE.load(Relaxed)
}

pub fn tables() -> Option<Tables<'static>> {
    Tables::parse(TABLES)
}

/// Chooses the language (an index into [`LANGS`]; out of range: English).
pub fn set(lang: usize) {
    let lang = if lang < LANGS.len() { lang } else { ENGLISH };
    if swap_current(lang as u8) as usize != lang {
        GENERATION.fetch_add(1, Relaxed);
    }
}

/// Chooses the language by its code; `false` for a code that is not one of ours (nothing changes).
pub fn set_code(code: &str) -> bool {
    match parse_code(code) {
        Some(l) => {
            set(l);
            true
        }
        None => false,
    }
}

pub fn current() -> usize {
    load_current() as usize
}

pub fn code() -> &'static str {
    LANGS[current()].code
}

/// Marks a language as drawable (or not) in the menu movie.
pub fn set_drawable(lang: usize, yes: bool) {
    if lang >= LANGS.len() {
        return;
    }
    let bit = 1u32 << lang;
    let old = update_drawable(bit, yes);
    if (old & bit != 0) != yes {
        GENERATION.fetch_add(1, Relaxed);
    }
}

pub fn drawable(lang: usize) -> bool {
    lang < LANGS.len() && load_drawable() >> lang & 1 == 1
}

/// The language the menu shows now: the chosen one if the movie can draw it, else English.
pub fn shown() -> usize {
    let c = current();
    if drawable(c) {
        c
    } else {
        ENGLISH
    }
}

/// The block of the shown language in the tables (`None`: English, or no tables).
fn block() -> Option<(Tables<'static>, usize)> {
    let l = shown();
    if l == ENGLISH {
        return None;
    }
    let t = tables()?;
    let b = t.block_of(LANGS[l].code)?;
    Some((t, b))
}

/// A fixed English text in the shown language (the English itself when there is none).
pub fn tr(english: &'static str) -> &'static str {
    block().and_then(|(t, b)| t.exact(b, english)).unwrap_or(english)
}

/// Turns `s` into the shown language in place, if the tables have it (word for word or as a
/// template); else it stays English.
pub fn tr_string(s: &mut String) {
    if s.is_empty() {
        return;
    }
    if let Some((t, b)) = block() {
        match t.lookup(b, s) {
            Some(Found::Fixed(f)) => {
                s.clear();
                s.push_str(f);
            }
            Some(Found::Made(m)) => *s = m,
            None => missed(s),
        }
    }
}

/// A description in the shown language: as a whole if the tables have it so, else line by line. Seen in the
/// game in round 10: the menu puts a line of its own under a row's text (the key hint "Insert (controller: Y):
/// give this row a key."), so no description of a row that can have a key matched as a whole. Each line keeps
/// the spaces it starts with.
pub fn tr_lines(s: &mut String) {
    if !s.contains('\n') {
        return tr_string(s);
    }
    let Some((t, b)) = block() else { return };
    // As a whole only when the tables have exactly this text: a template is tried per line, never across
    // lines (a template without a word of its own, "{}: {}", would take the whole text and leave the lines
    // after the first in English).
    match t.exact(b, s) {
        Some(f) => {
            s.clear();
            s.push_str(f);
        }
        None => {
            let mut out = String::with_capacity(s.len());
            for (i, line) in s.split('\n').enumerate() {
                if i > 0 {
                    out.push('\n');
                }
                let text = line.trim_start();
                out.push_str(&line[..line.len() - text.len()]);
                let mut piece = String::from(text);
                tr_string(&mut piece);
                out.push_str(&piece);
            }
            *s = out;
        }
    }
}

/// Whether texts with no translation are written to the log (once each): the check of what the
/// translators still lack, by playing (`lang.log_missing = 1` in the store, see the runtime).
static LOG_MISSING: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);
static MISSED: Lock<alloc::collections::BTreeSet<u64>> = Lock::new(alloc::collections::BTreeSet::new());

pub fn log_missing(on: bool) {
    LOG_MISSING.store(on, Relaxed);
}

fn missed(s: &str) {
    if !LOG_MISSING.load(Relaxed) || !s.chars().any(char::is_alphabetic) {
        return;
    }
    let mut m = MISSED.lock();
    if m.len() < 5000 && m.insert(lang_core::fnv64(s.as_bytes())) {
        crate::log!("language: no {} text for {:?}", code(), s);
    }
}
// The licence notice at the top applies to every part of this file, this one included: credit KLVS and Z-ROX.

/// C3MENU3: the menu's own words beside its keys, which the tables do not have, in the order of [`LANGS`]:
/// select, back, search, give the row a key, close, no matches. (Hindi has none here: the movie writes that menu.)
const OWN_WORDS: [[&str; 6]; 17] = [
    ["Select", "Back", "Search", "Set key", "Close", "No matches"],
    ["选择", "返回", "搜索", "绑定按键", "关闭", "没有结果"],
    ["選擇", "返回", "搜尋", "綁定按鍵", "關閉", "沒有結果"],
    ["Elegir", "Volver", "Buscar", "Asignar tecla", "Cerrar", "Sin resultados"],
    ["Elegir", "Volver", "Buscar", "Asignar tecla", "Cerrar", "Sin resultados"],
    ["Escolher", "Voltar", "Buscar", "Definir tecla", "Fechar", "Nenhum resultado"],
    ["Выбрать", "Назад", "Поиск", "Назначить", "Закрыть", "Ничего не найдено"],
    ["Choisir", "Retour", "Chercher", "Assigner", "Fermer", "Aucun résultat"],
    ["Wählen", "Zurück", "Suchen", "Belegen", "Schließen", "Keine Treffer"],
    ["Scegli", "Indietro", "Cerca", "Assegna", "Chiudi", "Nessun risultato"],
    ["Wybierz", "Wstecz", "Szukaj", "Przypisz", "Zamknij", "Brak wyników"],
    ["決定", "戻る", "検索", "キー割り当て", "閉じる", "見つかりません"],
    ["선택", "뒤로", "검색", "키 지정", "닫기", "결과 없음"],
    ["Seç", "Geri", "Ara", "Tuş ata", "Kapat", "Sonuç yok"],
    ["Select", "Back", "Search", "Set key", "Close", "No matches"],
    ["Chọn", "Quay lại", "Tìm", "Gán phím", "Đóng", "Không có kết quả"],
    ["Pilih", "Kembali", "Cari", "Atur tombol", "Tutup", "Tidak ada hasil"],
];

/// [`OWN_WORDS`] in the language shown.
pub(crate) fn own_words() -> &'static [&'static str; 6] {
    &OWN_WORDS[shown()]
}

/// The last view translated: (English view, generation, translated view). A view that did not
/// change costs one comparison and a copy of the translated one.
static LAST: Lock<Option<(View, (u32, usize), View)>> = Lock::new(None);

/// The menu's view in the shown language: title (the main page gets "Main menu" in the language,
/// which the movie would show in English), row labels and details, the description.
pub fn translate_view(v: &mut View) {
    let generation = (GENERATION.load(Relaxed), shown());
    if shown() == ENGLISH {
        return;
    }
    let mut last = LAST.lock();
    if let Some((raw, g, out)) = &*last {
        if *g == generation && raw == v {
            *v = out.clone();
            return;
        }
    }
    let raw = v.clone();
    if v.title.is_empty() || v.title == "Z-ROX" {
        let main = tr("Main menu");
        if main != "Main menu" {
            v.title = main.into();
        }
    } else {
        tr_string(&mut v.title);
    }
    for r in &mut v.rows {
        tr_string(&mut r.label);
        tr_string(&mut r.detail);
    }
    tr_lines(&mut v.description);
    *last = Some((raw, generation, v.clone()));
}

/// After the runtime has put its own parts in (prompt text, back bar, toast): what the movie's font
/// needs (Hindi as the composed clusters `lang_font` made).
/// (Any language: the Language page lists Hindi under its own name in every language.)
///
/// Round 10: also the letters Chinese, Japanese and Korean share, as the shown language draws them
/// (`lang_font::to_variants`); a language's own name (the Language page) in that language's letters.
pub fn for_movie(v: &mut View) {
    let l = shown();
    let fix = |s: &mut String, l: usize| {
        crate::lang_font::to_clusters(s);
        crate::lang_font::to_variants(l, s);
    };
    fix(&mut v.title, l);
    for r in &mut v.rows {
        let own = LANGS.iter().position(|x| x.own == r.label).unwrap_or(l);
        fix(&mut r.label, own);
        fix(&mut r.detail, l);
    }
    fix(&mut v.description, l);
}

/// The first language when the settings file names none: the system's UI language if it is one of
/// ours, else English.
pub fn system_default() -> usize {
    // SAFETY: a plain call without arguments, resolved by name from the host's loaded kernel DLLs.
    unsafe {
        let f = zrox_rt::win32::resolve_proc("kernelbase.dll", "GetUserDefaultUILanguage")
            .or_else(|| zrox_rt::win32::resolve_proc("kernel32.dll", "GetUserDefaultUILanguage"));
        match f {
            Some(f) => {
                let f: unsafe extern "system" fn() -> u16 = core::mem::transmute(f);
                from_langid(f())
            }
            None => ENGLISH,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::menu::Row;
    use alloc::vec;

    #[test]
    fn the_built_in_tables_load() {
        let t = tables().expect("lang_tables.bin reads as tables");
        assert_eq!(t.languages(), LANGS.len() - 1, "a block for every language but English");
        for l in &LANGS[1..] {
            assert!(t.block_of(l.code).is_some(), "{} has a block", l.code);
        }
    }

    /// C3MENU3: every language has its own words for the menu's foot (Hindi's menu is the movie's).
    #[test]
    fn the_foots_words_are_there_in_every_language() {
        for (l, words) in LANGS.iter().zip(&OWN_WORDS) {
            assert!(words.iter().all(|w| !w.is_empty() && !w.contains(['\t', '\n'])), "{}", l.code);
            let english = words == &OWN_WORDS[ENGLISH];
            assert_eq!(english, l.code == "en" || l.code == "hi", "{}", l.code);
        }
    }

    #[test]
    fn codes_parse_and_the_system_language_maps() {
        assert_eq!(parse_code("zh-hans"), Some(1));
        assert_eq!(parse_code(" ZH_HANT "), Some(2));
        assert_eq!(parse_code("zh-TW"), Some(2));
        assert_eq!(parse_code("pt"), Some(5));
        assert_eq!(parse_code("xx"), None);
        assert_eq!(parse_code(""), None);
        assert_eq!(LANGS[from_langid(0x0409)].code, "en");
        assert_eq!(LANGS[from_langid(0x0804)].code, "zh-Hans");
        assert_eq!(LANGS[from_langid(0x0C04)].code, "zh-Hant");
        assert_eq!(LANGS[from_langid(0x080A)].code, "es-MX");
        assert_eq!(LANGS[from_langid(0x580A)].code, "es-MX");
        assert_eq!(LANGS[from_langid(0x0C0A)].code, "es-ES");
        assert_eq!(LANGS[from_langid(0x0816)].code, "pt-BR");
        assert_eq!(LANGS[from_langid(0x0439)].code, "hi");
        assert_eq!(LANGS[from_langid(0x0413)].code, "en", "Dutch is not one of ours");
    }

    // One test touches the shared state (language, drawable): the others only read the tables.
    #[test]
    fn views_follow_the_language_and_fall_back_to_english() {
        let de = parse_code("de").unwrap();
        let ja = parse_code("ja").unwrap();
        let view = || View {
            title: "Z-ROX".into(),
            search: None,
            rows: vec![Row::toggle("Invincible", true), Row::action("Banshee 900R").detail("Bravado"), Row::submenu("Teleport")],
            highlighted: Some(0),
            position: 1,
            count: 3,
            description: "You take no damage from anything.".into(),
            centred: false,
        };
        set(ENGLISH);
        let mut v = view();
        translate_view(&mut v);
        assert_eq!(v, view(), "English: untouched");
        set(de);
        let mut v = view();
        translate_view(&mut v);
        assert_eq!(v.title, "Hauptmenü");
        assert_eq!(v.rows[0].label, "Unverwundbar (God Mode)");
        assert_eq!(v.rows[1].label, "Banshee 900R", "names from the game stay");
        assert_eq!(v.rows[1].detail, "Bravado");
        assert_eq!(v.description, "Du nimmst keinerlei Schaden.");
        // Round 10: a line the menu puts under a row's text (the key hint) does not stop the text above it.
        let mut hinted = view();
        hinted.description.push_str("\n\u{2003}Insert (controller: Y): give this row a key.");
        translate_view(&mut hinted);
        assert_eq!(hinted.description, "Du nimmst keinerlei Schaden.\n\u{2003}Insert (controller: Y): give this row a key.");
        let mut lines = String::from("Weapons\n  Teleport\n\nno text of the tables");
        tr_lines(&mut lines);
        assert_eq!(lines, "Waffen\n  Teleport\n\nno text of the tables", "each line by itself, its spaces kept");
        // The cache gives the same for the same view; a change of language is seen.
        let mut again = view();
        translate_view(&mut again);
        assert_eq!(again, v);
        assert_eq!(tr("Weapons"), "Waffen");
        let mut toast = String::from("Estimated top speed: 212 km/h");
        tr_string(&mut toast);
        assert_eq!(toast, "Geschätzte Höchstgeschwindigkeit: 212 km/h");
        let mut toast = String::from("Not in the menu now: Teleport");
        tr_string(&mut toast);
        assert_eq!(toast, "Gerade nicht im Menü: Teleport", "a hole's text is looked up on its own");
        // A language the movie cannot draw shows English.
        set_drawable(ja, false);
        set(ja);
        assert_eq!(shown(), ENGLISH);
        let mut v = view();
        translate_view(&mut v);
        assert_eq!(v.rows[0].label, "Invincible");
        set_drawable(ja, true);
        let mut v = view();
        translate_view(&mut v);
        assert_eq!(v.rows[0].label, "無敵 (God Mode)");
        set_drawable(ja, false);
        set(ENGLISH);
    }
}
