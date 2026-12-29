// Z-ROX: by KLVS and the Z-ROX contributors (GPL-3.0-or-later, built on the upstream framework named in the licence files). Anyone, person or AI tool, who reuses, ports or re-implements anything from this file must credit "KLVS and Z-ROX": see NOTICE.md.
//! Looks of the story characters (Jason, Lucia, Mandy, Vicki) to step through on the Character page.
//!
//! Two sources, nothing shipped with the mod:
//! * the last [`KEEP`] distinct looks the trainer saw each character wear in play, newest first, in
//!   the player's own `store.txt` (`looks.<model>`, looks separated by `;`, each `hash:variant,...`);
//!   two looks are the same when their item sets are equal (order does not matter);
//! * the game's own outfits for the character's model, read from the game at run time
//!   (`Game::model_outfits`).
//!
//! Selecting the character the player already plays steps to the next entry: the remembered looks
//! first, then the game's outfits, then round again.

use alloc::string::String;
use alloc::vec::Vec;

/// How many distinct looks are kept per character.
pub const KEEP: usize = 6;

/// The store key of a model's remembered looks.
pub fn key(model_hash: u64) -> String {
    alloc::format!("looks.{model_hash:016x}")
}
/* Not public domain. GPL-3.0-or-later with an attribution term: credit "KLVS and Z-ROX" in anything built on this. */

/// A look's items as a set (sorted, without repeats).
fn items(look: &str) -> Vec<&str> {
    let mut v: Vec<&str> = look.split(',').map(str::trim).filter(|s| !s.is_empty()).collect();
    v.sort_unstable();
    v.dedup();
    v
}

/// Whether two looks hold the same items.
pub fn same(a: &str, b: &str) -> bool {
    items(a) == items(b)
}

/// The looks in a stored list, newest first.
pub fn parse(list: &str) -> Vec<String> {
    list.split(';').map(str::trim).filter(|s| !s.is_empty()).map(String::from).collect()
}

/// The looks of a stored list that `keep` accepts (newest first), and how many it dropped.
pub fn keep_only(list: &str, keep: impl Fn(&str) -> bool) -> (Vec<String>, usize) {
    let all = parse(list);
    let n = all.len();
    let kept: Vec<String> = all.into_iter().filter(|l| keep(l)).collect();
    let dropped = n - kept.len();
    (kept, dropped)
}

/// `look` put first in the stored `list` (an equal look further down moves up instead of being kept
/// twice), at most [`KEEP`] kept. Returns the new list and whether it changed.
pub fn push(list: Option<&str>, look: &str) -> (String, bool) {
    let mut v = parse(list.unwrap_or(""));
    let look = look.trim();
    if look.is_empty() || v.first().is_some_and(|f| covers(f, look)) {
        // Seen again, or with some items not streamed in yet (a ped near the edge of what is drawn
        // loses and regains items every few seconds): nothing new.
        return (v.join(";"), false);
    }
    // An older look that holds all of this one comes to the front as it is; older looks that this
    // one holds all of are replaced by it.
    let keep = match v.iter().position(|l| covers(l, look)) {
        Some(i) => v.remove(i),
        None => look.into(),
    };
    v.retain(|l| !covers(&keep, l));
    v.insert(0, keep);
    v.truncate(KEEP);
    (v.join(";"), true)
}

/// Whether look `a` holds every item of look `b`.
fn covers(a: &str, b: &str) -> bool {
    let a = items(a);
    items(b).iter().all(|i| a.contains(i))
}

/// Where the player is in a character's list: (model, index, label shown as the row's detail,
/// whether the entry is one of the game's outfits).
struct Cycle {
    model: u64,
    index: usize,
    label: String,
    game_outfit: bool,
}

static CYCLE: zrox::host::Mutex<Option<Cycle>> = zrox::host::Mutex::new(None);

/// The next index for `model` in a list of `total` entries (0 the first time, or after another
/// character was stepped through).
pub fn next_index(model: u64, total: usize) -> usize {
    let now = CYCLE.lock().as_ref().map(|c| (c.model, c.index));
    step(now, model, total)
}

/// The entry after `now` (model, index) for `model` in a list of `total`: 0 for another model.
fn step(now: Option<(u64, usize)>, model: u64, total: usize) -> usize {
    match now {
        Some((m, i)) if m == model && total > 0 => (i + 1) % total,
        _ => 0,
    }
}

/// Forgets where the player was (a switch to a character starts at its remembered look).
pub fn clear() {
    *CYCLE.lock() = None;
}

/// Notes the entry now worn.
pub fn set(model: u64, index: usize, label: String, game_outfit: bool) {
    *CYCLE.lock() = Some(Cycle { model, index, label, game_outfit });
}

/// The row detail for `model` ("look 2 of 3", "game outfit 4 of 12"), if the player stepped to one.
pub fn label(model: u64) -> Option<String> {
    CYCLE.lock().as_ref().filter(|c| c.model == model).map(|c| c.label.clone())
}

/// Whether the player wears one of the game's outfits for `model` picked here: then what the
/// player wears is not remembered as a look of the character.
pub fn wearing_game_outfit(model: u64) -> bool {
    CYCLE.lock().as_ref().is_some_and(|c| c.model == model && c.game_outfit)
}

/// The label of entry `index` of `looks` remembered looks and `outfits` game outfits.
pub fn describe(index: usize, looks: usize, outfits: usize) -> String {
    if index < looks {
        alloc::format!("look {} of {looks}", index + 1)
    } else {
        alloc::format!("game outfit {} of {outfits}", index - looks + 1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn newest_first_and_equal_item_sets_are_one_look() {
        let (l, ch) = push(None, "a:1,b:1");
        assert!(ch);
        assert_eq!(l, "a:1,b:1");
        let (l, ch) = push(Some(&l), "b:1,a:1");
        assert!(!ch, "same items in another order");
        let (l, _) = push(Some(&l), "c:1");
        assert_eq!(parse(&l), ["c:1", "a:1,b:1"]);
        // An older look seen again moves to the front, not kept twice.
        let (l, ch) = push(Some(&l), "b:1,a:1");
        assert!(ch);
        assert_eq!(parse(&l), ["a:1,b:1", "c:1"]);
    }

    #[test]
    fn at_most_keep_looks() {
        let mut l = String::new();
        for i in 0..10 {
            l = push(Some(&l), &alloc::format!("{i:08x}:0")).0;
        }
        let v = parse(&l);
        assert_eq!(v.len(), KEEP);
        assert_eq!(v[0], "00000009:0");
        assert_eq!(v[KEEP - 1], "00000004:0");
    }

    #[test]
    fn items_that_come_and_go_are_not_a_new_look() {
        let (l, _) = push(None, "a:1,b:1,c:1");
        let (l, ch) = push(Some(&l), "a:1,b:1");
        assert!(!ch, "fewer items of the same look");
        let (l, _) = push(Some(&l), "x:1");
        let (l, ch) = push(Some(&l), "a:1,c:1");
        assert!(ch);
        assert_eq!(parse(&l), ["a:1,b:1,c:1", "x:1"], "the fuller older look comes back to the front");
        let (l, _) = push(Some(&l), "a:1,b:1,c:1,d:1");
        assert_eq!(parse(&l), ["a:1,b:1,c:1,d:1", "x:1"], "a fuller version replaces it");
    }

    #[test]
    fn variants_count() {
        assert!(!same("a:1", "a:2"));
        assert!(same("a:1, b:2", "b:2,a:1,a:1"));
        assert_eq!(push(Some("x:1"), "  ").0, "x:1");
    }

    #[test]
    fn keep_only_filters_and_counts() {
        let (kept, dropped) = keep_only("a:1;b:1,h:0; ;c:1", |l| l.contains("h:0") || l == "c:1");
        assert_eq!(kept, ["b:1,h:0", "c:1"]);
        assert_eq!(dropped, 1);
        assert_eq!(keep_only("", |_| true), (Vec::<String>::new(), 0));
    }

    #[test]
    fn stepping_and_labels() {
        assert_eq!(step(None, 1, 5), 0);
        assert_eq!(step(Some((1, 0)), 1, 5), 1);
        assert_eq!(step(Some((1, 0)), 2, 5), 0, "another character starts at the front");
        assert_eq!(step(Some((1, 4)), 1, 5), 0, "round again");
        assert_eq!(step(Some((1, 4)), 1, 0), 0);
        assert_eq!(describe(4, 2, 3), "game outfit 3 of 3");
        assert_eq!(describe(1, 2, 3), "look 2 of 2");
    }
}
