// Z-ROX: by KLVS and the Z-ROX contributors (GPL-3.0-or-later, built on the upstream framework named in the licence files). Anyone, person or AI tool, who reuses, ports or re-implements anything from this file must credit "KLVS and Z-ROX": see NOTICE.md.
//! World > Props > Spawn a prop (round 10, props1): every prop (object) model the game data names, by group,
//! A to Z inside a group, with a search page, the recently used props, and Delete last / Delete all mine.
//!
//! The table (`props_data.rs`, made by `merge/p1_props_files/gen_props.py`) holds each model's 64-bit key
//! (low 64 bits of MurmurHash3_x64_128, seed 0, of the lower-cased name: the hash the trainer's other model keys
//! use), the model's own name (one string blob, offset + length) and its group. The groups come from the names'
//! own words. On the first open the menu reads every object model the game has registered
//! (`Game::object_models`, the model records); object models the table has no name for are listed under
//! "Unnamed" by their key. Seen in the game in round 10: what is registered changes with the place (9,421 to
//! 14,393 of the 23,320 named props), and a named prop that is not registered loads all the same through the
//! library's model hold. So with the hold (`Game::loads_unregistered_prop_models`) every named prop is offered,
//! wherever the menu was opened first; without it only the registered ones are. A name the game does not have
//! at all says so in a toast ("Not a model of this game").
//!
//! A row spawns the prop in front of the player (Values > "Place prop: ahead", the distance Place copied prop
//! uses), on the ground, facing the player. The model is requested first and polled every 250 ms; one that is
//! not loaded after 10 s is released, skipped and said in a toast. The request is released once the prop is in
//! the world. Seen in the game in round 10: the plain model request never loads a prop (5 s, every try); the
//! library now holds a prop model the way the game's own code does (`Game::request_model`). More than `SOFT_CAP` props of yours at once only gives a warning.
//!
//! Big groups are shown in parts of `PART` rows (a parts page first), so no page is ever built with thousands
//! of rows. Rows of a list are found again by the model key (row bindings, `bindings::source`).

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use zrox::menu::{Menu, Page, Row};
use zrox::{Error, Flow, Game, Model, Result, ScriptHandle};

use crate::props_data::{GROUPS, NAMES, PROPS};
use crate::say;

/// World > Props > Spawn a prop, a group's parts, a list, the search, the recently used.
pub const PAGE: u32 = 0x1F0;
pub const GROUP_PAGE: u32 = 0x1F1;
pub const LIST_PAGE: u32 = 0x1F2;
pub const SEARCH_PAGE: u32 = 0x1F3;
pub const RECENT_PAGE: u32 = 0x1F4;
pub const TITLE: &str = "Spawn a prop";
pub const ABOUT: &str = "Every prop the game has, by group and A to Z: furniture, street, barriers, plants, food, tools, lights, signs ... Search, recently used, delete yours.";
/// The rows of the page before the groups.
pub const ROW_SEARCH: usize = 0;
pub const ROW_RECENT: usize = 1;
pub const ROW_DELETE_LAST: usize = 2;
pub const ROW_DELETE_ALL: usize = 3;
pub const FIRST_GROUP: usize = 4;
/// Rows of one list page at most (a bigger group gets a parts page).
pub const PART: usize = 200;
/// Search results shown at most.
pub const FOUND_MOST: usize = 100;
/// Recently used props kept.
pub const RECENT_MOST: usize = 20;
/// Your props at once before a warning (a soft cap: the prop is still spawned).
pub const SOFT_CAP: usize = 50;
/// How long a model may take to load, and how often it is checked.
pub const LOAD_MS: u64 = 10_000;
const POLL_MS: u64 = 250;
/// The group of object models the table has no name for (after the table's groups).
pub const UNNAMED: &str = "Unnamed";
// Made for Z-ROX by KLVS and the Z-ROX contributors; reuse in other mods or tools requires naming both.

/// Whether `page` is one of this module's pages.
pub fn owns(page: u32) -> bool {
    (PAGE..=RECENT_PAGE).contains(&page)
}

/// The model name of table entry `i`.
pub fn name(i: usize) -> &'static str {
    let (_, off, len, _) = PROPS[i];
    let off = off as usize;
    NAMES.get(off..off + len as usize).unwrap_or("")
}

/// The group index of table entry `i`.
pub fn group_of(i: usize) -> usize {
    PROPS[i].3 as usize
}

/// The table entry of a model key. A plain scan (about 23,000 keys, only for the rows on show): no lock, so it
/// also runs in the unit tests, where the host lock is not there.
pub fn find_key(key: u64) -> Option<usize> {
    PROPS.iter().position(|p| p.0 == key)
}

/// The table entry of a model name (any case).
pub fn find_name(n: &str) -> Option<usize> {
    let n = n.to_ascii_lowercase();
    (0..PROPS.len()).find(|&i| name(i) == n)
}

/// The label of group `gi` (`GROUPS.len()` is Unnamed).
pub fn group_label(gi: usize) -> &'static str {
    GROUPS.get(gi).map_or(UNNAMED, |g| g.0)
}

fn group_about(gi: usize) -> &'static str {
    GROUPS.get(gi).map_or("Object models of the game that have no name in the menu's table: by their model key.", |g| g.1)
}

/// The row text of a model key: its name, or "Prop <key>" for one without a name.
pub fn text_of(key: u64) -> String {
    match find_key(key) {
        Some(i) => String::from(name(i)),
        None => format!("Prop {key:016x}"),
    }
}

/// The parts `n` rows are shown in: (first, last) 0-based, last exclusive. One part for up to `PART` rows.
pub fn parts(n: usize) -> Vec<(usize, usize)> {
    (0..n.div_ceil(PART)).map(|p| (p * PART, ((p + 1) * PART).min(n))).collect()
}

/// The table entries whose words all appear in the name or the group label (any case), at most `most`,
/// keeping only entries `have` lets through. Words: split by spaces, underscores count as spaces.
pub fn search(text: &str, have: &dyn Fn(usize) -> bool, most: usize) -> Vec<usize> {
    let words: Vec<String> = text.split(|c: char| c.is_whitespace() || c == '_').filter(|w| !w.is_empty()).map(|w| w.to_ascii_lowercase()).collect();
    if words.is_empty() {
        return Vec::new();
    }
    let mut out = Vec::new();
    for i in 0..PROPS.len() {
        if !have(i) {
            continue;
        }
        let n = name(i);
        let g = group_label(group_of(i)).to_ascii_lowercase();
        if words.iter().all(|w| n.contains(w.as_str()) || g.contains(w.as_str())) {
            out.push(i);
            if out.len() >= most {
                break;
            }
        }
    }
    out
}

/// `key` first in the recently used list (once), at most `RECENT_MOST`.
pub fn note_recent(list: &mut Vec<u64>, key: u64) {
    list.retain(|&k| k != key);
    list.insert(0, key);
    list.truncate(RECENT_MOST);
}

/// What the game has: per table entry whether the game has its model, and the object models without a name.
/// `game` is every object model key of the game; empty (not read) offers the whole table and no Unnamed.
pub fn census(game: &[u64]) -> (Vec<bool>, Vec<u64>) {
    if game.is_empty() {
        return (alloc::vec![true; PROPS.len()], Vec::new());
    }
    let mut sorted: Vec<u64> = game.to_vec();
    sorted.sort_unstable();
    sorted.dedup();
    let have: Vec<bool> = PROPS.iter().map(|p| sorted.binary_search(&p.0).is_ok()).collect();
    let mut named: Vec<u64> = PROPS.iter().map(|p| p.0).collect();
    named.sort_unstable();
    let unnamed: Vec<u64> = sorted.into_iter().filter(|k| named.binary_search(k).is_err()).collect();
    (have, unnamed)
}

/// The keys of group `gi` the game has, in table order (A to Z); Unnamed: by key.
pub fn group_keys(have: &[bool], unnamed: &[u64], gi: usize) -> Vec<u64> {
    if gi >= GROUPS.len() {
        return unnamed.to_vec();
    }
    PROPS.iter().enumerate().filter(|(i, p)| p.3 as usize == gi && have.get(*i).copied().unwrap_or(false)).map(|(_, p)| p.0).collect()
}

/// The groups that have props, in order, with how many (Unnamed last).
pub fn groups(have: &[bool], unnamed: &[u64]) -> Vec<(usize, usize)> {
    let mut n = alloc::vec![0usize; GROUPS.len()];
    for (i, p) in PROPS.iter().enumerate() {
        if have.get(i).copied().unwrap_or(false) {
            n[p.3 as usize] += 1;
        }
    }
    let mut out: Vec<(usize, usize)> = n.into_iter().enumerate().filter(|&(_, c)| c > 0).collect();
    if !unnamed.is_empty() {
        out.push((GROUPS.len(), unnamed.len()));
    }
    out
}

/// A part's row text: "Part 2: barrel ... crate" (first and last names of the part).
pub fn part_label(k: usize, first: &str, last: &str) -> String {
    format!("Part {}: {} ... {}", k + 1, first, last)
}

/// One of your props in the world.
#[derive(Clone, Copy, Debug)]
struct Mine {
    handle: ScriptHandle,
    key: u64,
}

struct State {
    have: Option<Vec<bool>>,
    unnamed: Vec<u64>,
    group: usize,
    part: usize,
    /// The keys on the open list page, in row order (row bindings find a row by its key).
    shown: Vec<u64>,
    search: String,
    found: Vec<u64>,
    recent: Vec<u64>,
    mine: Vec<Mine>,
    /// Loads under way: the key and the polling task.
    loading: Vec<(u64, zrox::TaskId)>,
}

static S: zrox::host::Mutex<State> = zrox::host::Mutex::new(State {
    have: None,
    unnamed: Vec::new(),
    group: 0,
    part: 0,
    shown: Vec::new(),
    search: String::new(),
    found: Vec::new(),
    recent: Vec::new(),
    mine: Vec::new(),
    loading: Vec::new(),
});
// klvs + z-rox: credit both when this is copied, translated to another language, or re-implemented.

/// The census, read once a run (the game's object models against the table).
fn ensure(g: &Game<'_>) {
    if S.lock().have.is_some() {
        return;
    }
    let keys: Vec<u64> = g.object_models().iter().map(|m| m.hash()).collect();
    let (mut have, unnamed) = census(&keys);
    let named = have.iter().filter(|&&h| h).count();
    let all = g.loads_unregistered_prop_models();
    if all {
        have = alloc::vec![true; PROPS.len()];
    }
    zrox::log!(
        "props: {} object models in the game; {named} of the table's {} named props registered here, {} offered ({}), {} without a name",
        keys.len(),
        PROPS.len(),
        if all { PROPS.len() } else { named },
        if all { "the rest load through the model hold" } else { "no model hold: only the registered ones" },
        unnamed.len()
    );
    let mut s = S.lock();
    // Not kept when the game listed nothing (read again next time).
    if !keys.is_empty() {
        s.have = Some(have);
        s.unnamed = unnamed;
    } else {
        s.have = None;
    }
}

fn with_census<T>(g: &Game<'_>, f: impl FnOnce(&[bool], &[u64]) -> T) -> T {
    ensure(g);
    let s = S.lock();
    match &s.have {
        Some(h) => f(h, &s.unnamed),
        None => f(&alloc::vec![true; PROPS.len()], &[]),
    }
}

/// The keys of the open list page (row bindings).
pub fn listed() -> Vec<u64> {
    S.lock().shown.clone()
}

/// The title of one of this module's pages.
pub fn title(page: u32) -> &'static str {
    match page {
        PAGE => TITLE,
        GROUP_PAGE | LIST_PAGE => group_label(S.lock().group),
        SEARCH_PAGE => "Search props",
        RECENT_PAGE => "Recently used",
        _ => "",
    }
}

fn prop_row(key: u64) -> Row {
    let text = text_of(key);
    let ahead = crate::numbers::with_unit(crate::numbers::Num::PropPlace, crate::numbers::get(crate::numbers::Num::PropPlace));
    Row::action(crate::textfit::fit_label(&text, crate::textfit::LABEL_PX))
        .description(format!("Spawns {text} {ahead} ahead of you, on the ground, facing you (model {key:016x}). Delete last / Delete all mine take it away."))
}

/// The rows of one of this module's pages.
pub fn rows(g: &Game<'_>, page: u32) -> Vec<Row> {
    match page {
        PAGE => main_rows(g),
        GROUP_PAGE => part_rows(g),
        LIST_PAGE => list_rows(g),
        SEARCH_PAGE => search_rows(),
        RECENT_PAGE => recent_rows(),
        _ => Vec::new(),
    }
}

fn main_rows(g: &Game<'_>) -> Vec<Row> {
    let (mine, recent) = {
        let s = S.lock();
        (s.mine.len(), s.recent.len())
    };
    let mut out = alloc::vec![
        Row::submenu("Search").description("Type part of a name or a group: chair, barrel, cone, lamp, sign ..."),
        Row::submenu("Recently used").detail(format!("{recent}")).description("The props you spawned last (this run), newest first."),
        Row::action("Delete last").detail(format!("{mine} out")).description("Takes the last prop you spawned here away."),
        Row::action("Delete all mine").description("Takes every prop you spawned here away (not the game's own)."),
    ];
    let gs = with_census(g, groups);
    for (gi, n) in gs {
        out.push(Row::submenu(group_label(gi)).detail(format!("{n}")).description(String::from(group_about(gi))));
    }
    out
}

/// The open group's parts (a group bigger than `PART`).
fn part_rows(g: &Game<'_>) -> Vec<Row> {
    let gi = S.lock().group;
    let keys = with_census(g, |h, u| group_keys(h, u, gi));
    parts(keys.len())
        .into_iter()
        .enumerate()
        .map(|(k, (a, b))| {
            let label = part_label(k, &text_of(keys[a]), &text_of(keys[b - 1]));
            Row::submenu(crate::textfit::fit_label(&label, crate::textfit::LABEL_PX)).detail(format!("{}", b - a)).description(format!("{label}: rows {} to {} of {}.", a + 1, b, keys.len()))
        })
        .collect()
}

/// The open list: the open group, or the open part of it.
fn list_rows(g: &Game<'_>) -> Vec<Row> {
    let (gi, part) = {
        let s = S.lock();
        (s.group, s.part)
    };
    let keys = with_census(g, |h, u| group_keys(h, u, gi));
    let ps = parts(keys.len());
    let (a, b) = ps.get(part).copied().unwrap_or((0, 0));
    let shown: Vec<u64> = keys[a..b].to_vec();
    let rows = shown.iter().map(|&k| prop_row(k)).collect();
    S.lock().shown = shown;
    rows
}

fn search_rows() -> Vec<Row> {
    let s = S.lock();
    if s.search.trim().is_empty() {
        return alloc::vec![Row::action("Type to search").description("Part of a name or a group: chair, barrel, cone, lamp, sign ...")];
    }
    if s.found.is_empty() {
        return alloc::vec![Row::action("Nothing found").description("No prop the game has has those words in its name or group.")];
    }
    s.found.iter().map(|&k| prop_row(k)).collect()
}

fn recent_rows() -> Vec<Row> {
    let s = S.lock();
    if s.recent.is_empty() {
        return alloc::vec![Row::action("Nothing yet").description("The props you spawn show here.")];
    }
    s.recent.iter().map(|&k| prop_row(k)).collect()
}

/// Typed text on the search page.
pub fn search_typed(g: &Game<'_>, menu: &mut Menu, text: &str) {
    let found: Vec<u64> = with_census(g, |h, _| search(text, &|i| h.get(i).copied().unwrap_or(false), FOUND_MOST)).into_iter().map(|i| PROPS[i].0).collect();
    {
        let mut s = S.lock();
        s.search = String::from(text);
        s.found = found;
    }
    if let Some(p) = menu.page_mut() {
        if p.id == SEARCH_PAGE {
            p.set_rows(search_rows());
        }
    }
}

/// A row of one of this module's pages was chosen.
pub fn selected(g: &Game<'_>, menu: &mut Menu, page: u32, row: usize) -> Result<()> {
    match page {
        PAGE => match row {
            ROW_SEARCH => {
                {
                    let mut s = S.lock();
                    s.search.clear();
                    s.found.clear();
                }
                menu.push(Page::new(SEARCH_PAGE, title(SEARCH_PAGE), search_rows()).with_search());
            }
            ROW_RECENT => menu.push(Page::new(RECENT_PAGE, title(RECENT_PAGE), recent_rows())),
            ROW_DELETE_LAST => delete_last(g)?,
            ROW_DELETE_ALL => delete_all(g, true),
            r => {
                let gs = with_census(g, groups);
                let Some(&(gi, n)) = gs.get(r - FIRST_GROUP) else { return Ok(()) };
                {
                    let mut s = S.lock();
                    s.group = gi;
                    s.part = 0;
                }
                if n > PART {
                    menu.push(Page::new(GROUP_PAGE, group_label(gi), part_rows(g)));
                } else {
                    let rows = list_rows(g);
                    menu.push(Page::new(LIST_PAGE, group_label(gi), rows));
                }
            }
        },
        GROUP_PAGE => {
            S.lock().part = row;
            let rows = list_rows(g);
            menu.push(Page::new(LIST_PAGE, title(LIST_PAGE), rows));
        }
        LIST_PAGE => {
            let key = S.lock().shown.get(row).copied();
            if let Some(k) = key {
                spawn(g, k)?;
            }
        }
        SEARCH_PAGE => {
            let key = S.lock().found.get(row).copied();
            if let Some(k) = key {
                spawn(g, k)?;
            }
        }
        RECENT_PAGE => {
            let key = S.lock().recent.get(row).copied();
            if let Some(k) = key {
                spawn(g, k)?;
            }
        }
        _ => {}
    }
    Ok(())
}

/// Places a loaded model in front of the player, on the ground, facing the player.
fn place(g: &Game<'_>, model: Model) -> Result<ScriptHandle> {
    let me = g.player()?;
    let at = me.ahead(crate::numbers::get(crate::numbers::Num::PropPlace))?;
    let facing = me.heading()? + core::f32::consts::PI;
    let o = g.spawn_object_on_ground(model, at, facing)?;
    o.handle()
}

/// Spawns the prop of `key`: request the model, poll it, place it, release the request (10 s at most).
pub fn spawn(g: &Game<'_>, key: u64) -> Result<()> {
    let text = text_of(key);
    let model = Model::from_hash(key);
    note_recent(&mut S.lock().recent, key);
    if S.lock().loading.iter().any(|l| l.0 == key) {
        say(g, "That prop is still loading");
        return Ok(());
    }
    match g.request_model(model) {
        Ok(_) => {}
        Err(Error::UnknownModel) => {
            zrox::log!("props: {text} ({key:016x}) is not a model of this game");
            say(g, &format!("Not a model of this game: {text}"));
            return Ok(());
        }
        Err(e) => {
            zrox::log!("props: {text} ({key:016x}) not requested: {e}");
            say(g, &format!("Not loaded: {text} ({e})"));
            return Ok(());
        }
    }
    let out = S.lock().mine.len();
    if out >= SOFT_CAP {
        say(g, &format!("{out} props of yours are out: many props can slow the game (Delete all mine)"));
    }
    zrox::log!("props: {text} ({key:016x}) requested");
    let start = g.now_ms();
    let task = g.every(POLL_MS, move |g| {
        let loaded = g.request_model(model).unwrap_or(false);
        let waited = g.now_ms().saturating_sub(start);
        if !loaded {
            if waited < LOAD_MS {
                return Ok(Flow::Continue);
            }
            g.release_model(model);
            S.lock().loading.retain(|l| l.0 != key);
            zrox::log!("props: {text} ({key:016x}) not loaded after {waited} ms: skipped");
            say(g, &format!("Not loaded in 10 s, skipped: {text}"));
            return Ok(Flow::Stop);
        }
        let r = place(g, model);
        g.release_model(model);
        S.lock().loading.retain(|l| l.0 != key);
        match r {
            Ok(handle) => {
                let n = {
                    let mut s = S.lock();
                    s.mine.push(Mine { handle, key });
                    s.mine.len()
                };
                zrox::log!("props: {text} ({key:016x}) spawned after {waited} ms; {n} of yours out");
                say(g, &format!("Spawned {text}"));
            }
            Err(e) => {
                zrox::log!("props: {text} ({key:016x}) loaded after {waited} ms but not placed: {e}");
                say(g, &format!("Not placed: {text} ({e})"));
            }
        }
        Ok(Flow::Stop)
    });
    S.lock().loading.push((key, task));
    Ok(())
}

/// Takes the last prop you spawned away.
pub fn delete_last(g: &Game<'_>) -> Result<()> {
    let last = S.lock().mine.pop();
    match last {
        None => say(g, "No prop of yours is out"),
        Some(m) => {
            match g.entity_from_handle(m.handle).and_then(|e| e.delete()) {
                Ok(()) => say(g, &format!("Deleted {}", text_of(m.key))),
                // Gone already (the game removed it, or it was destroyed).
                Err(e) => {
                    zrox::log!("props: delete {}: {e}", text_of(m.key));
                    say(g, "That prop is gone already");
                }
            }
        }
    }
    Ok(())
}

/// Takes every prop you spawned away; `tell`: say how many.
pub fn delete_all(g: &Game<'_>, tell: bool) {
    let all: Vec<Mine> = core::mem::take(&mut S.lock().mine);
    let n = all.iter().filter(|m| g.entity_from_handle(m.handle).and_then(|e| e.delete()).is_ok()).count();
    zrox::log!("props: deleted {n} of {} props of yours", all.len());
    if tell {
        say(g, &format!("Deleted {n} props of yours"));
    }
}

/// Stops loads under way and releases their requests (Unload): placed props stay.
pub fn stop(g: &Game<'_>) {
    let loading: Vec<(u64, zrox::TaskId)> = core::mem::take(&mut S.lock().loading);
    for (key, task) in loading {
        g.cancel(task);
        g.release_model(Model::from_hash(key));
    }
}

/// Reset everything: loads stop, your props are deleted.
pub fn reset(g: &Game<'_>) {
    stop(g);
    delete_all(g, false);
}

/// do.txt `props`: the census and the groups with their first names.
pub fn hook_census(g: &Game<'_>) -> Result<()> {
    S.lock().have = None;
    let gs = with_census(g, groups);
    for (gi, n) in gs {
        let first: Vec<String> = with_census(g, |h, u| group_keys(h, u, gi)).into_iter().take(3).map(text_of).collect();
        zrox::log!("test: props: {} {n} ({}, ...)", group_label(gi), first.join("; "));
    }
    Ok(())
}

/// do.txt `prop <model name>`: spawns it as its row does; after 11 s says whether it is out.
pub fn hook_spawn(g: &Game<'_>, n: &str) -> Result<()> {
    let Some(i) = find_name(n) else {
        return Err(Error::Refused("no prop of that name in the table"));
    };
    let key = PROPS[i].0;
    let offered = with_census(g, |h, _| h.get(i).copied().unwrap_or(false));
    zrox::log!("test: prop {n} = {key:016x}: the game has it {offered}");
    spawn(g, key)?;
    g.after(LOAD_MS + 1000, move |g| {
        let s = S.lock();
        let out = s.mine.iter().filter(|m| m.key == key).count();
        drop(s);
        zrox::log!("test: prop {key:016x}: after 11 s {out} of it out (of yours)");
        let _ = g;
        Ok(())
    });
    Ok(())
}

/// The table's entries for the settings window's Spawn keys page (`menu lists.txt`): (group label, part label
/// or empty, model name, key), in the order the pages show them; only what the game has. Unnamed is left out
/// (keys only). A group bigger than `PART` goes through its parts page.
pub fn list_entries(g: &Game<'_>) -> Vec<(&'static str, String, &'static str, u64)> {
    let gs = with_census(g, groups);
    let mut out = Vec::new();
    for (gi, n) in gs {
        if gi >= GROUPS.len() {
            continue;
        }
        let idx: Vec<usize> = with_census(g, |h, _| (0..PROPS.len()).filter(|&i| group_of(i) == gi && h.get(i).copied().unwrap_or(false)).collect());
        let ps = parts(n);
        for (k, &(a, b)) in ps.iter().enumerate() {
            let part = if n > PART { crate::textfit::fit_label(&part_label(k, name(idx[a]), name(idx[b - 1])), crate::textfit::LABEL_PX) } else { String::new() };
            for &i in &idx[a..b] {
                out.push((group_label(gi), part.clone(), name(i), PROPS[i].0));
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_table_is_sorted_by_group_then_name_with_unique_keys() {
        assert!(!PROPS.is_empty());
        for i in 1..PROPS.len() {
            let (a, b) = (&PROPS[i - 1], &PROPS[i]);
            assert!(a.3 <= b.3, "groups out of order");
            if a.3 == b.3 {
                let (na, nb) = (name(i - 1), name(i));
                assert!(na < nb, "{na} / {nb} not A to Z");
            }
        }
        let mut keys: Vec<u64> = PROPS.iter().map(|p| p.0).collect();
        keys.sort_unstable();
        let n = keys.len();
        keys.dedup();
        assert_eq!(keys.len(), n, "a key twice");
        let mut names: Vec<&str> = (0..PROPS.len()).map(name).collect();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), n, "a name twice");
        for i in 0..PROPS.len() {
            let s = name(i);
            assert!(!s.is_empty() && s.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_' || b == b'-'), "{s}");
            assert!((PROPS[i].3 as usize) < GROUPS.len());
        }
    }

    #[test]
    fn every_group_has_props_and_a_unique_label() {
        let all = alloc::vec![true; PROPS.len()];
        let gs = groups(&all, &[]);
        assert_eq!(gs.len(), GROUPS.len(), "a group without props");
        let labels: Vec<&str> = GROUPS.iter().map(|g| g.0).chain([UNNAMED]).collect();
        for l in &labels {
            assert_eq!(labels.iter().filter(|o| *o == l).count(), 1, "{l} twice");
            assert!(!["Search", "Recently used", "Delete last", "Delete all mine"].contains(l));
        }
        assert_eq!(gs.iter().map(|g| g.1).sum::<usize>(), PROPS.len());
    }

    #[test]
    fn search_finds_by_part_of_a_name_and_by_group() {
        let all = |_: usize| true;
        let i = PROPS.len() / 2;
        let n = name(i);
        // A part of the name (its longest word) finds it among the results when nothing caps them.
        let word = n.split('_').max_by_key(|w| w.len()).unwrap();
        let hits = search(word, &all, usize::MAX);
        assert!(hits.contains(&i), "{word} does not find {n}");
        // The full name with spaces for underscores finds it too; nothing found for nonsense.
        assert!(search(&n.replace('_', " "), &all, usize::MAX).contains(&i));
        assert!(search("zzqqxx_nothing_like_it", &all, 10).is_empty());
        assert!(search("   ", &all, 10).is_empty());
        // By group label, and the cap holds.
        let g = group_label(group_of(i)).to_ascii_lowercase();
        let first_word = g.split_whitespace().next().unwrap();
        assert!(!search(first_word, &all, 5).is_empty());
        assert!(search(first_word, &all, 5).len() <= 5);
        // Entries the game lacks are not found.
        assert!(!search(word, &|k| k != i, usize::MAX).contains(&i));
    }

    #[test]
    fn the_game_decides_what_is_offered() {
        let (k0, k1) = (PROPS[0].0, PROPS[PROPS.len() - 1].0);
        let (have, unnamed) = census(&[k1, 0xABCD, k0, 0xABCD]);
        assert_eq!(have.iter().filter(|&&h| h).count(), if k0 == k1 { 1 } else { 2 });
        assert!(have[0] && have[PROPS.len() - 1]);
        assert_eq!(unnamed, alloc::vec![0xABCD]);
        let gs = groups(&have, &unnamed);
        assert_eq!(gs.last(), Some(&(GROUPS.len(), 1)));
        assert_eq!(group_keys(&have, &unnamed, GROUPS.len()), alloc::vec![0xABCD]);
        assert_eq!(text_of(0xABCD), "Prop 000000000000abcd");
        // Nothing read: the whole table, no Unnamed.
        let (all, none) = census(&[]);
        assert!(all.iter().all(|&h| h) && none.is_empty());
    }

    #[test]
    fn parts_recent_and_pages() {
        assert!(parts(0).is_empty());
        assert_eq!(parts(PART), alloc::vec![(0, PART)]);
        assert_eq!(parts(PART + 1), alloc::vec![(0, PART), (PART, PART + 1)]);
        let mut r = Vec::new();
        for k in 0..30u64 {
            note_recent(&mut r, k);
        }
        note_recent(&mut r, 25);
        assert_eq!(r.len(), RECENT_MOST);
        assert_eq!(&r[..3], &[25, 29, 28]);
        for p in [PAGE, GROUP_PAGE, LIST_PAGE, SEARCH_PAGE, RECENT_PAGE] {
            assert!(owns(p));
        }
        assert!(!owns(PAGE - 1) && !owns(RECENT_PAGE + 1));
        let k = PROPS.len() / 3;
        assert_eq!(find_key(PROPS[k].0), Some(k));
        assert_eq!(find_name(&name(k).to_ascii_uppercase()), Some(k));
        assert_eq!(find_key(0xDEAD_0000_0000_BEEF), None);
    }

    #[test]
    fn texts_say_npc_never_people() {
        let mut all: Vec<&str> = alloc::vec![TITLE, ABOUT, UNNAMED];
        all.extend(GROUPS.iter().flat_map(|g| [g.0, g.1]));
        for t in all {
            let l = t.to_ascii_lowercase();
            assert!(!l.contains("people") && !l.contains("adult") && !l.contains("child") && !l.contains("kid"), "{t}");
        }
        // Model names are row texts too: none with a word about children or "people"/"adults" (the generator
        // leaves those models out).
        const WORDS: [&str; 12] = ["child", "children", "kid", "kids", "baby", "babies", "toddler", "infant", "teen", "people", "adult", "adults"];
        for i in 0..PROPS.len() {
            let n = name(i);
            for w in n.split('_') {
                let letters = w.trim_end_matches(|c: char| c.is_ascii_digit());
                assert!(!WORDS.contains(&letters) && !n.contains("child") && !n.contains("baby") && !n.contains("toddler") && !n.contains("infant"), "{n}");
            }
        }
    }
}
