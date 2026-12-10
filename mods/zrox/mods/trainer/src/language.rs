// Z-ROX: by KLVS and the Z-ROX contributors (GPL-3.0-or-later, built on the upstream framework named in the licence files). Anyone, person or AI tool, who reuses, ports or re-implements anything from this file must credit "KLVS and Z-ROX": see NOTICE.md.
//! Settings > Language: the menu's language (and the settings window's: both read the `language`
//! line of the settings file). The texts stay English in the code; the library shows them in the
//! chosen language as they are drawn (`zrox::lang`).
//!
//! Kept in the store as `lang.code`; the settings file shows it as `language = <code>`, and a change of
//! that line (the window's language button, or a hand edit) is taken within about a second, as any
//! other line (settings_menu.rs). No `lang.code` yet (the first start): the system's UI language if it is
//! one of ours, else English, kept at once so the window shows the same.

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use zrox::lang::{self, LANGS};
use zrox::menu::{Menu, Row};
use zrox::{Game, Result};

use crate::say;

pub const PAGE: u32 = 0xF0;
pub const TITLE: &str = "Language";
pub const ABOUT: &str = "The language of the menu and of the settings window. Names from the game stay as they are.";
/// The store's key.
pub const KEY: &str = "lang.code";

/// At the start: the kept language, else the system's (kept from now on).
pub fn start(g: &Game<'_>) {
    let kept = g.store().get(KEY);
    let l = kept.as_deref().and_then(lang::parse_code).unwrap_or_else(lang::system_default);
    lang::set(l);
    if kept.as_deref() != Some(LANGS[l].code) {
        if let Err(e) = g.store().set(KEY, LANGS[l].code) {
            zrox::log!("language: not kept: {e}");
        }
    }
    // For the translators: every shown text without a translation, once, in zrox.log.
    lang::log_missing(g.store().get("lang.log_missing").is_some_and(|v| v.trim() == "1"));
    zrox::log!("language: {} ({})", LANGS[l].english, if kept.is_some() { "kept" } else { "the system's" });
}

/// Chooses a language (from this page or from the settings file) and keeps it.
pub fn choose(g: &Game<'_>, l: usize) -> Result<()> {
    lang::set(l);
    g.store().set(KEY, LANGS[l].code)
}

/// The name a language is listed under: its own name, or the English one when the menu cannot draw
/// its letters (no system font had them).
pub fn shown_name(l: usize) -> &'static str {
    if lang::drawable(l) {
        LANGS[l].own
    } else {
        LANGS[l].english
    }
}

/// The detail of the Settings row: the chosen language.
pub fn current_name() -> &'static str {
    shown_name(lang::current())
}

/// The page's rows: every language under its own name, the English name beside it; the chosen one on.
pub fn rows() -> Vec<Row> {
    let now = lang::current();
    LANGS
        .iter()
        .enumerate()
        .map(|(i, l)| {
            let about = if lang::drawable(i) {
                format!("{}: the menu and the settings window in {}.", l.english, l.english)
            } else {
                format!("{}: this PC has no font with its letters; the menu stays English (the settings window can still show it).", l.english)
            };
            let r = Row::toggle(shown_name(i), i == now).description(about);
            if shown_name(i) == l.english { r } else { r.detail(l.english) }
        })
        .collect()
}

pub fn selected(g: &Game<'_>, menu: &mut Menu, row: usize) -> Result<()> {
    if row >= LANGS.len() {
        return Ok(());
    }
    let done = choose(g, row);
    if let Some(p) = menu.page_mut() {
        if p.id == PAGE {
            p.set_rows(rows());
        }
    }
    let name: String = shown_name(lang::shown()).into();
    say(g, &format!("Language: {name}"));
    done
}

/* Part of the Z-ROX mod menu by KLVS and the Z-ROX contributors; the attribution stays with this code. */

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_language_row_is_a_switch_and_the_switch_handler_takes_it() {
        assert!(rows().iter().all(|r| matches!(r.kind, zrox::menu::RowKind::Toggle(_))));
        assert_eq!(rows().iter().filter(|r| r.kind == zrox::menu::RowKind::Toggle(true)).count(), 1, "the chosen one is on");
        // The menu hands a chosen switch to `toggled`: the page must be taken there, before any other page.
        let src = include_str!("lib.rs");
        let toggled = &src[src.find("fn toggled(").expect("toggled")..];
        let head = &toggled[..toggled.find("if page == SKIP").expect("its first page")];
        assert!(head.contains("if page == language::PAGE") && head.contains("language::selected(g, menu, row)"));
    }

    #[test]
    fn every_language_has_a_row_and_its_own_name() {
        let r = rows();
        assert_eq!(r.len(), 17);
        assert_eq!(LANGS[0].code, "en");
        for (i, l) in LANGS.iter().enumerate() {
            assert!(!l.own.is_empty() && !l.english.is_empty() && !l.code.is_empty());
            // Latin and Cyrillic are always drawable: their own names are listed.
            if matches!(l.script, lang::Script::Latin | lang::Script::Cyrillic) {
                assert_eq!(r[i].label, l.own);
            }
        }
    }
}
