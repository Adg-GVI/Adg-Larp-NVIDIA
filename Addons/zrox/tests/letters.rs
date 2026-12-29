//! C3MENU3: larp draws the menu itself (docs/topics/ui.md "The mod menu"): Windows' fonts have every letter of
//! every language the trainer speaks, but for Hindi's, whose menu stays the trainer's movie.

#![cfg(windows)]

use std::collections::BTreeSet;

const TABLES: &[u8] = include_bytes!("../game/crates/zrox/src/lang_tables.bin");
const WORDS: &str = include_str!("../game/crates/zrox/src/lang.rs");
const NAMES: &str = include_str!("../game/crates/zrox/src/lang_core.rs");

fn u32_at(b: &[u8], at: usize) -> usize {
    u32::from_le_bytes(b[at..at + 4].try_into().unwrap()) as usize
}

fn u16_at(b: &[u8], at: usize) -> usize {
    u16::from_le_bytes(b[at..at + 2].try_into().unwrap()) as usize
}

/// A language's code and every letter of its texts (the tables' format: `lang_core.rs`).
fn languages() -> Vec<(String, BTreeSet<char>)> {
    assert_eq!(&TABLES[..8], b"ZRXLANG1");
    let (count, slots, dir) = (u16_at(TABLES, 12), u16_at(TABLES, 14) + u16_at(TABLES, 16), u32_at(TABLES, 28));
    (0..count)
        .map(|l| {
            let head = dir + 16 * l;
            let code = String::from_utf8(TABLES[head..head + 8].iter().copied().take_while(|b| *b != 0).collect()).unwrap();
            let block = &TABLES[u32_at(TABLES, head + 8)..][..u32_at(TABLES, head + 12)];
            let mut letters = BTreeSet::new();
            for at in (0..slots).map(|i| u32_at(block, 4 * i)).filter(|at| *at != u32::MAX as usize) {
                letters.extend(std::str::from_utf8(&block[at + 2..][..u16_at(block, at)]).unwrap().chars());
            }
            (code, letters)
        })
        .collect()
}

/// The letters of `source`'s table `name`.
fn letters_of(source: &str, name: &str) -> BTreeSet<char> {
    let from = &source[source.find(name).expect(name)..];
    from[..from.find("\n];").unwrap()].chars().collect()
}

fn devanagari(c: &char) -> bool {
    ('\u{900}'..='\u{97F}').contains(c)
}

#[test]
fn every_language_is_drawn_but_hindi() {
    let mut languages = languages();
    assert_eq!(languages.len(), 16, "all but English");
    languages.push(("the foot's words".into(), letters_of(WORDS, "const OWN_WORDS")));
    languages.push(("the languages' names".into(), letters_of(NAMES, "pub const LANGS").into_iter().filter(|c| !devanagari(c)).collect()));
    for (code, letters) in languages {
        let text: Vec<char> = letters.into_iter().filter(|c| !c.is_control()).collect();
        if code == "hi" {
            assert!(text.iter().any(devanagari));
            continue;
        }
        assert!(text.len() > 30, "{code}: {}", text.len());
        // A few at a time: the page the letters are drawn on takes a language of thousands in turns.
        let missing: String = text.chunks(64).filter(|c| !larp_ui::mods::writes(&c.iter().collect::<String>())).flatten().filter(|c| !larp_ui::mods::writes(&c.to_string())).collect();
        assert_eq!(missing, "", "{code}: no font has these");
    }
}
