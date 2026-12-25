//! The settings menu over the game: toggled with F10, driven by a pad's
//! d-pad or left stick, A and B and the shoulders, or by the keyboard's
//! arrows, Enter, Escape, Tab and the page keys (`crate::modules::gameinput`
//! gives the buttons held at each of its polls). While it is open, and
//! until everything is let go after it closes, the title is given no pad
//! or keyboard input. Drawn by `larp_gpu::overlay`.
//!
//! CGBJ C3MENU2 (the user, 2026-12-06: "the menu should have the apply and apply and restart etc
//! buttons AND open the menu on main screen after pipelines compile with defaulting to A, or
//! space/enter to enter game"; core 2's menu did both, `crates/victory-gpu/src/menu.rs`):
//! - A value picked waits, marked `*`, until Apply (the buttons under the list, F or the pad's X):
//!   then it is written to the file and given to the title as before ([`change`]). Apply and
//!   restart applies and starts the game again (`lifecycle::restart_from_menu`); Discard drops
//!   them. Closing with changes not applied asks once more, then drops them. The Mods page's
//!   switch waits the same way; the Keys page writes each key at once (`controls.txt`, read live).
//! - The Game page comes first. Once larp's pipeline load has let the title's start screen go
//!   ([`start_tick`]), the menu opens there by itself with Enter game picked: A, Space or Enter
//!   closes it and the title gets A once everything is let go. Not with `VICTORY_START_MENU=0`,
//!   nor in a run with the auto-start or a benchmark.

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::time::{Duration, Instant};

use larp_game::settings::{Page, Target, When};
use larp_gpu::overlay::{self, Band, Panel, Row, Span, Tone};

use super::{Pick, QUEUED, State, file, save, state};

/// The menu's actions, as bits of what is held.
pub const UP: u32 = 1;
pub const DOWN: u32 = 2;
pub const LEFT: u32 = 4;
pub const RIGHT: u32 = 8;
pub const CONFIRM: u32 = 0x10;
pub const BACK: u32 = 0x20;
pub const PREV_PAGE: u32 = 0x40;
pub const NEXT_PAGE: u32 = 0x80;
pub const TOGGLE: u32 = 0x100;
/// CGBJ C3MENU2: applies the changes waiting (F, the pad's X).
pub const APPLY: u32 = 0x200;

const DIRECTIONS: u32 = UP | DOWN | LEFT | RIGHT;
/// A direction held repeats after this, then this often.
const REPEAT_AFTER: Duration = Duration::from_millis(350);
const REPEAT_EVERY: Duration = Duration::from_millis(90);

const COLUMNS: u16 = 76;
/// Options shown at once; the list scrolls past them.
const VISIBLE: usize = 14;
const LABEL_AT: u16 = 2;
const VALUE_AT: u16 = 34;
const WHEN_AT: u16 = 60;
/// Rows of the selected option's description.
const ABOUT_ROWS: usize = 2;
/// Rows of when its change takes effect.
const EFFECT_ROWS: usize = 2;

/// CGBJ C3MENU2: the buttons under the list of a page with changes to apply.
const BUTTONS: [&str; 3] = ["Apply", "Apply and restart", "Discard"];
const BUTTON_AT: [u16; 3] = [2, 13, 35];

#[derive(Default)]
pub(super) struct Menu {
    open: bool,
    page: usize,
    /// Per page: the option the cursor is on and the first one shown.
    /// CGBJ C3MENU: one for every page (was 2: a page change from an options
    /// page onto one of ours indexed past the end).
    cursor: [usize; PAGE_COUNT],
    top: [usize; PAGE_COUNT],
    /// While a value is being chosen: its index in the option's picks
    /// (0 the default).
    edit: Option<usize>,
    /// What was held at the last poll.
    held: u32,
    /// The direction repeating and when it repeats next.
    repeat: Option<(u32, Instant)>,
    /// Closed, and the title gets nothing until all is let go.
    swallow: bool,
    /// A line for the next panel (a refused change).
    note: Option<String>,
    /// CGBJ C3MENU2: values picked and not applied yet, by option.
    staged: Vec<(usize, Pick)>,
    /// The Mods page's `key = value` not written yet.
    saves: Vec<(&'static str, &'static str)>,
    /// Per page: the cursor is on the buttons, at this one.
    button: [Option<usize>; PAGE_COUNT],
    /// B, Esc or F10 was pressed once with changes not applied.
    close_armed: bool,
    /// The Game page's restart was asked for once.
    restart_armed: bool,
    /// CGBJ C3EXIT: the Game page's Exit game was asked for once.
    exit_armed: bool,
    /// Opened by itself at the title's start screen: Enter game is offered.
    at_start: bool,
    /// Opened before (the first open by hand shows the Picture page).
    opened: bool,
}

const PAGES: [Page; 2] = [Page::Picture, Page::Untested];
// (ours, C3MENU2) The Game page before larp's.
const GAME_PAGE: usize = 0;
const FIRST_OPTIONS: usize = 1;
// (ours, C3BENCH) A page after larp's: the benchmark (crate::bench); it has no options.
// (ours, C3MENU) Before it, Mods and Keys (crate::modmenu).
const MODS_PAGE: usize = FIRST_OPTIONS + PAGES.len();
const KEYS_PAGE: usize = MODS_PAGE + 1;
const BENCH_PAGE: usize = MODS_PAGE + 2;
const PAGE_COUNT: usize = MODS_PAGE + 3;

/// (ours, C3MENU2) larp's options page `page`, if it is one.
fn options_page(page: usize) -> Option<Page> {
    page.checked_sub(FIRST_OPTIONS).and_then(|i| PAGES.get(i).copied())
}

/// (ours, C3MENU) Our page `page` of crate::modmenu, if it is one.
fn our_page(page: usize) -> Option<crate::modmenu::Page> {
    match page {
        MODS_PAGE => Some(crate::modmenu::Page::Mods),
        KEYS_PAGE => Some(crate::modmenu::Page::Keys),
        _ => None,
    }
}

/// (ours, C3MENU) The menu as it stands, drawn again (after the Keys page took a key).
pub(crate) fn redraw() {
    if let Some(s) = state().as_mut().filter(|s| s.menu.open) {
        show(s);
    }
}

/// Whether the menu is open.
pub(crate) fn menu_open() -> bool {
    state().as_ref().is_some_and(|s| s.menu.open)
}

/// The options of page `page`, by index into the state's: not one given
/// at the launch alone.
fn on_page(s: &State, page: usize) -> Vec<usize> {
    let Some(p) = options_page(page) else { return Vec::new() };
    (0..s.opts.len())
        .filter(|&i| s.opts[i].def.page == p && !s.opts[i].def.at_launch())
        .collect()
}

/// Where `pick` stands in an option's picks: the default first.
fn index(pick: Pick) -> usize {
    pick.map_or(0, |i| i + 1)
}

fn pick(index: usize) -> Pick {
    index.checked_sub(1)
}

/// The menu's share of a poll of the input: `held`, the actions held now,
/// and whether anything at all is pressed. True if the title is to get no
/// input from this poll.
pub fn input(held: u32, anything: bool) -> bool {
    let mut guard = state();
    let Some(s) = guard.as_mut() else {
        return false;
    };
    let pressed = held & !s.menu.held;
    s.menu.held = held;
    if pressed & TOGGLE != 0 {
        if s.menu.open {
            back(s);
            if s.menu.open {
                show(s);
            }
        } else {
            s.menu.open = true;
            s.menu.swallow = false;
            if !s.menu.opened {
                s.menu.page = FIRST_OPTIONS;
            }
            s.menu.opened = true;
            show(s);
        }
        return true;
    }
    if !s.menu.open {
        if s.menu.swallow && anything {
            return true;
        }
        s.menu.swallow = false;
        return false;
    }
    let now = Instant::now();
    let mut act = pressed;
    match s.menu.repeat {
        _ if pressed & DIRECTIONS != 0 => {
            let d = pressed & DIRECTIONS;
            s.menu.repeat = Some((d & d.wrapping_neg(), now + REPEAT_AFTER));
        }
        Some((d, _)) if held & d == 0 => s.menu.repeat = None,
        Some((d, at)) if now >= at => {
            act |= d;
            s.menu.repeat = Some((d, now + REPEAT_EVERY));
        }
        _ => {}
    }
    if act != 0 {
        act_on(s, act);
        if s.menu.open {
            show(s);
        }
    }
    true
}

fn close(s: &mut State) {
    s.menu.open = false;
    s.menu.edit = None;
    s.menu.repeat = None;
    s.menu.note = None;
    s.menu.swallow = true;
    s.menu.close_armed = false;
    s.menu.restart_armed = false;
    s.menu.at_start = false;
    overlay::hide();
}

/// (ours, C3MENU2) Whether changes wait for Apply.
fn pending(s: &State) -> usize {
    s.menu.staged.len() + s.menu.saves.len()
}

/// (ours, C3MENU2) B, Esc or F10: closes; with changes not applied, asks once first, then drops
/// them.
fn back(s: &mut State) {
    if pending(s) > 0 && !s.menu.close_armed {
        s.menu.close_armed = true;
        s.menu.note = Some(format!(
            "{} change(s) not applied: B/Esc again drops them; F/X or Apply keeps them.",
            pending(s)
        ));
        return;
    }
    if pending(s) > 0 {
        discard(s);
        println!("settings       menu: closed, the changes not applied dropped");
    }
    close(s);
}

/// (ours, C3MENU2) A note for the page shown: ours on the Mods page, the menu's elsewhere.
fn say(s: &mut State, note: String) {
    if s.menu.page == MODS_PAGE {
        crate::modmenu::saved(note);
    } else {
        s.menu.note = Some(note);
    }
}

/// CGBJ C3NORT (the user, 2026-12-10: "add a warning in the f10 menu if the card does not support
/// RT ... when user with that card tries to turn RT on"): the warning that refuses option `target`
/// set to `value` (`None`: its default, on), given the card's warning (`larp_gpu::nort::card_warning`,
/// `None` for a card with ray tracing or not read). The launch writes the file's value off on such a
/// card anyway (`apps/larp` `run`), so on would not last.
fn card_refuses(target: Target, value: Option<f64>, warning: Option<String>) -> Option<String> {
    (target == Target::RayTracing && value.is_none_or(|v| v != 0.0)).then_some(warning).flatten()
}

/// (ours, C3MENU2) A value picked for option `o`: it waits for Apply (none waits when it is the
/// file's value again).
fn stage(s: &mut State, o: usize, to: Pick) {
    s.menu.staged.retain(|&(i, _)| i != o);
    if s.opts[o].wanted != to {
        s.menu.staged.push((o, to));
    }
}

/// (ours, C3MENU2) The value option `o` shows: the one waiting, else the file's.
fn shown_pick(s: &State, o: usize) -> (Pick, bool) {
    match s.menu.staged.iter().find(|&&(i, _)| i == o) {
        Some(&(_, to)) => (to, true),
        None => (s.opts[o].wanted, false),
    }
}

/// CGBJ C3XEFG (the user, 2026-12-25: "with XeSS chosen, the menu shows just off and 2x"): the frame generator the
/// menu shows (picked and waiting, else the file's; the environment's over both) and the most pictures it makes to
/// each of the title's frames on this card, where that is known.
fn generator_most(s: &State) -> Option<(&'static str, u32)> {
    let o = s.opts.iter().position(|o| o.def.target == Target::FrameGenerator)?;
    let opt = &s.opts[o];
    let value = opt.env.as_ref().map(|(_, v)| *v).or_else(|| shown_pick(s, o).0.map(|i| opt.def.choices[i].value));
    let which = value.map(|v| v as u32);
    #[cfg(test)]
    if let Some(found) = tests::GENERATORS.get(which.unwrap_or(0) as usize) {
        return *found;
    }
    larp_gpu::dlssfg::most_of(which)
}

/// CGBJ C3XEFG: how many of option `o`'s values the menu offers, from its first: all, but of the frame generation only
/// those the generator makes.
fn offered(s: &State, o: usize) -> usize {
    let def = s.opts[o].def;
    match generator_most(s).filter(|_| def.target == Target::FrameGeneration) {
        Some((_, most)) => def.choices.iter().take_while(|c| c.value <= f64::from(most)).count(),
        None => def.choices.len(),
    }
}

/// CGBJ C3XEFG: `pick` of option `o` as this run takes it: one past what is offered ([`offered`]; the file keeps it, for
/// a generator that makes it) is the last one offered.
fn within(s: &State, o: usize, pick: Pick) -> Pick {
    pick.map(|i| i.min(offered(s, o).saturating_sub(1)))
}

/// What the row of option `o` says of its value, the one being chosen (`edit`) or the one shown; and whether it waits.
fn value_text(s: &State, o: usize, edit: Option<usize>) -> (String, bool) {
    let opt = &s.opts[o];
    if let Some(e) = edit {
        return (format!("< {} >", opt.text(pick(e))), false);
    }
    // (C3MENU2) A value waiting for Apply is marked *.
    let (shown, waiting) = shown_pick(s, o);
    let taken = within(s, o, shown);
    let mut text = opt.text(taken);
    if taken != shown
        && let Some((name, _)) = generator_most(s)
    {
        text.push_str(&format!(" ({name}'s most)"));
    }
    (if waiting { format!("* {text}") } else { text }, waiting)
}

/// (ours, C3MENU2) Apply: every value waiting is written and given to the title as [`change`]
/// does, the Mods page's lines written. What happened, for the note.
fn apply(s: &mut State) -> String {
    let staged = std::mem::take(&mut s.menu.staged);
    let saves = std::mem::take(&mut s.menu.saves);
    s.menu.close_armed = false;
    if staged.is_empty() && saves.is_empty() {
        return "Nothing to apply.".to_owned();
    }
    let (mut now, mut later) = (0, 0);
    for (o, to) in staged {
        if matches!(s.opts[o].when(s.live), When::Start(_)) {
            later += 1;
        } else {
            now += 1;
        }
        change(s, o, to);
    }
    let mut failed = None;
    if !saves.is_empty() {
        for (key, value) in &saves {
            s.file.set_in(key, value, crate::modmenu::SECTION);
            println!("settings       menu: {key} -> {value}, at the next start");
        }
        match save(&s.path, &s.file.text()) {
            Ok(()) => crate::modmenu::applied(),
            Err(e) => failed = Some(format!("Not written to {} ({e}).", s.path.display())),
        }
        later += saves.len();
    }
    let note = match (failed, later) {
        (Some(f), _) => f,
        (None, 0) => format!("Applied: {now} at once."),
        (None, _) => format!("Applied: {now} at once, {later} at the next start (Apply and restart: now)."),
    };
    println!("settings       menu: apply: {note}");
    note
}

/// (ours, C3MENU2) Discard: the values waiting are dropped.
fn discard(s: &mut State) {
    s.menu.staged.clear();
    s.menu.saves.clear();
    s.menu.close_armed = false;
    crate::modmenu::discard();
}

/// (ours, C3MENU2) Apply and restart: applies, then the game ends and starts again with the same
/// command line (it reads the file at its start).
fn restart(s: &mut State) {
    let note = apply(s);
    println!("settings       menu: apply and restart ({note})");
    close(s);
    #[cfg(not(test))]
    crate::modules::lifecycle::restart_from_menu();
    #[cfg(test)]
    RESTARTED.store(true, Relaxed);
}

#[cfg(test)]
static RESTARTED: AtomicBool = AtomicBool::new(false);

/// (C3EXIT) Exit game: the title ends as when its window is closed (suspended as the console ends
/// it, then the process ends).
fn exit_game(s: &mut State) {
    println!("settings       menu: exit game");
    close(s);
    #[cfg(not(test))]
    crate::modules::lifecycle::end_title("settings menu exit", Box::new(|| {}));
    #[cfg(test)]
    EXITED.store(true, Relaxed);
}

#[cfg(test)]
static EXITED: AtomicBool = AtomicBool::new(false);

fn act_on(s: &mut State, act: u32) {
    let page = s.menu.page;
    if act & (BACK | TOGGLE) == 0 {
        s.menu.close_armed = false;
    }
    if page != GAME_PAGE || act & CONFIRM == 0 {
        s.menu.restart_armed = false;
        s.menu.exit_armed = false;
    }
    if act & BACK != 0 && s.menu.edit.is_none() && !crate::modmenu::capturing() {
        s.menu.note = None;
        back(s);
        return;
    }
    if act & APPLY != 0 && s.menu.edit.is_none() {
        let note = apply(s);
        say(s, note);
        return;
    }
    if act & PREV_PAGE != 0 || act & NEXT_PAGE != 0 {
        if s.menu.edit.is_none() {
            s.menu.note = None;
            s.menu.page = if act & PREV_PAGE != 0 { (page + PAGE_COUNT - 1) % PAGE_COUNT } else { (page + 1) % PAGE_COUNT };
            return;
        }
    }
    // (ours, C3MENU2) The buttons under the list.
    if let Some(b) = s.menu.button[page] {
        s.menu.note = None;
        let len = on_page(s, page).len();
        if act & LEFT != 0 {
            s.menu.button[page] = Some((b + BUTTONS.len() - 1) % BUTTONS.len());
        } else if act & RIGHT != 0 {
            s.menu.button[page] = Some((b + 1) % BUTTONS.len());
        } else if act & UP != 0 {
            s.menu.button[page] = None;
            s.menu.cursor[page] = len.saturating_sub(1);
        } else if act & DOWN != 0 {
            s.menu.button[page] = None;
            s.menu.cursor[page] = 0;
        } else if act & CONFIRM != 0 {
            match b {
                0 => {
                    let note = apply(s);
                    say(s, note);
                }
                1 => restart(s),
                _ => {
                    discard(s);
                    say(s, "Changes dropped.".to_owned());
                }
            }
        }
        if page != MODS_PAGE {
            keep_in_view(s);
        }
        return;
    }
    // (ours, C3MENU2) The Game page.
    if page == GAME_PAGE {
        s.menu.note = None;
        act_game(s, act);
        return;
    }
    // (ours, C3BENCH) The Benchmark page: its parts are picked, A/Enter on Run starts or stops it.
    // (ours, C3MENU) Mods and Keys: the rest of what is pressed is crate::modmenu's.
    if options_page(page).is_none() {
        s.menu.note = None;
        let turns = our_page(page).is_none_or(|p| !crate::modmenu::takes_sideways(p));
        if act & LEFT != 0 && turns {
            s.menu.page = (page + PAGE_COUNT - 1) % PAGE_COUNT;
        } else if act & RIGHT != 0 && turns {
            s.menu.page = (page + 1) % PAGE_COUNT;
        } else if page == MODS_PAGE
            && ((act & DOWN != 0 && crate::modmenu::mods_row() + 1 == crate::modmenu::MODS_ROWS)
                || (act & UP != 0 && crate::modmenu::mods_row() == 0))
        {
            // (C3MENU2) Past the page's rows: the buttons.
            s.menu.button[page] = Some(0);
        } else if let Some(p) = our_page(page) {
            let out = crate::modmenu::act(p, act);
            if let Some((key, value)) = out.save {
                // (C3MENU2) Waits for Apply, as larp's options do.
                s.menu.saves.retain(|&(k, _)| k != key);
                s.menu.saves.push((key, value));
                if crate::modmenu::unchanged() {
                    s.menu.saves.retain(|&(k, _)| k != key);
                }
                println!("settings       menu: {key} -> {value} picked, waiting for Apply");
            }
            if out.close {
                close(s);
            }
        } else if page == BENCH_PAGE {
            // (C3BENCHPICK) Up/Down pick the parts; A/Enter on Run starts or stops the run.
            let (note, closes) = crate::bench::menu_act(act);
            s.menu.note = note;
            if closes {
                close(s);
            }
        }
        return;
    }
    let list = on_page(s, page);
    let at = s.menu.cursor[page].min(list.len().saturating_sub(1));
    let Some(&o) = list.get(at) else { return };
    s.menu.note = None;
    if let Some(e) = s.menu.edit {
        let n = offered(s, o) + 1;
        if act & (UP | LEFT) != 0 {
            s.menu.edit = Some((e + n - 1) % n);
        } else if act & (DOWN | RIGHT) != 0 {
            s.menu.edit = Some((e + 1) % n);
        } else if act & CONFIRM != 0 {
            s.menu.edit = None;
            let value = pick(e).map(|i| s.opts[o].def.choices[i].value);
            // CGBJ C3NORT: ray tracing on for a card without it is refused, with the warning.
            match card_refuses(s.opts[o].def.target, value, larp_gpu::nort::card_warning()) {
                Some(warning) => {
                    println!("settings       menu: {} on refused: the card has no ray tracing", s.opts[o].def.key);
                    s.menu.note = Some(warning);
                }
                None => stage(s, o, pick(e)),
            }
        } else if act & BACK != 0 {
            s.menu.edit = None;
        }
        return;
    }
    if act & UP != 0 {
        if at == 0 {
            s.menu.button[page] = Some(0);
        } else {
            s.menu.cursor[page] = at - 1;
        }
    } else if act & DOWN != 0 {
        if at + 1 >= list.len() {
            s.menu.button[page] = Some(0);
        } else {
            s.menu.cursor[page] = at + 1;
        }
    } else if act & LEFT != 0 {
        s.menu.page = (page + PAGE_COUNT - 1) % PAGE_COUNT;
    } else if act & RIGHT != 0 {
        s.menu.page = (page + 1) % PAGE_COUNT;
    } else if act & CONFIRM != 0 {
        match s.opts[o].def.env.filter(|_| s.opts[o].env.is_some()) {
            Some(var) => {
                s.menu.note = Some(format!(
                    "Fixed by {var} in the environment: not changed here."
                ))
            }
            None => s.menu.edit = Some(index(within(s, o, shown_pick(s, o).0))),
        }
    }
    keep_in_view(s);
}

/// The cursor's row stays in view.
fn keep_in_view(s: &mut State) {
    let page = s.menu.page;
    let at = s.menu.cursor[page];
    let top = &mut s.menu.top[page];
    if at < *top {
        *top = at;
    } else if at >= *top + VISIBLE {
        *top = at + 1 - VISIBLE;
    }
}

/// The file's value of option `o` becomes `to`: written to the file at
/// once, and given to the title at once or at the next start.
fn change(s: &mut State, o: usize, to: Pick) {
    let opt = &mut s.opts[o];
    if opt.wanted == to {
        return;
    }
    let (was, def) = (opt.text(opt.wanted), opt.def);
    opt.wanted = to;
    let text = to.map_or("default", |i| def.choices[i].text);
    s.file.set(def.key, text, def.page);
    let saved = match save(&s.path, &s.file.text()) {
        Ok(()) => format!("written to {}", s.path.display()),
        Err(e) => format!("not written to {} ({e})", s.path.display()),
    };
    let opt = &mut s.opts[o];
    let when = match opt.when(s.live) {
        w @ (When::Now | When::Reset) if !def.target.in_block() => {
            opt.running = to;
            super::ours(def.target, to.map(|i| def.choices[i].value));
            if w == When::Now { "at once, by the layer" } else { "at the title's frame reset, which the layer asks for" }
                .to_owned()
        }
        w @ (When::Now | When::Reset) => {
            opt.queued = Some(to);
            QUEUED.store(true, std::sync::atomic::Ordering::Release);
            if w == When::Now { "at once" } else { "at once, by the title's frame reset" }.to_owned()
        }
        When::Start(why) => format!("at the next start ({why})"),
    };
    println!(
        "settings       menu: {} {} -> {}, {when}; {saved}",
        def.key,
        was,
        opt.text(to)
    );
}

// ---------------------------------------------------------------------------------------------
// (ours, C3MENU2) The Game page and the start screen

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum GameRow {
    Enter,
    Bench,
    /// CGBJ C3RUMBLE (the user, 2026-12-06: "add rumble settings for controller somewhere in f10
    /// menu. can set 0-100% with 10% increments/decrements").
    Rumble,
    Restart,
    /// CGBJ C3EXIT (the user, 2026-12-06: "add exit game in f10 menu under Game").
    Exit,
}

fn game_rows(s: &State) -> Vec<GameRow> {
    let mut rows = Vec::new();
    if s.menu.at_start {
        rows.push(GameRow::Enter);
    }
    rows.extend([GameRow::Bench, GameRow::Rumble, GameRow::Restart, GameRow::Exit]);
    rows
}

/// (C3RUMBLE) `settings.ini`'s key for the pads' rumble strength, in section [`GAME_SECTION`]:
/// a percentage of what the title asks for (`VICTORY_RUMBLE`, which our input scales every pad's
/// motors by).
pub(crate) const RUMBLE_KEY: &str = "rumble";
pub(crate) const GAME_SECTION: &str = "game";

/// (C3RUMBLE) The rumble strength now, in percent.
fn rumble_now() -> u32 {
    crate::modules::vinput::gameinput::rumble_percent(crate::modules::vinput::glue::settings::next("VICTORY_RUMBLE").as_deref())
}

/// (C3RUMBLE) The strength a step `by` tens of percent from `now`: on the tens, from 0 to 100.
fn rumble_step(now: u32, by: i32) -> u32 {
    let tens = (now.min(100) as i32 + 5) / 10;
    ((tens + by).clamp(0, 10) * 10) as u32
}

/// (C3RUMBLE) Sets the strength at once (the pads take it at their next rumble) and writes it to
/// `settings.ini`; a note if it could not be written.
fn set_rumble(s: &mut State, percent: u32) {
    crate::modules::vinput::glue::settings::choose("VICTORY_RUMBLE", percent.to_string());
    s.file.set_in(RUMBLE_KEY, &percent.to_string(), GAME_SECTION);
    println!("settings       menu: rumble {percent}%");
    if let Err(e) = save(&s.path, &s.file.text()) {
        s.menu.note = Some(format!("Rumble {percent}% now; not written to {} ({e}).", s.path.display()));
    }
}

fn act_game(s: &mut State, act: u32) {
    let rows = game_rows(s);
    let at = s.menu.cursor[GAME_PAGE].min(rows.len() - 1);
    if act & UP != 0 {
        s.menu.cursor[GAME_PAGE] = (at + rows.len() - 1) % rows.len();
    } else if act & DOWN != 0 {
        s.menu.cursor[GAME_PAGE] = (at + 1) % rows.len();
    } else if rows[at] == GameRow::Rumble && act & (LEFT | RIGHT) != 0 {
        // (C3RUMBLE) Left and Right step it on its row; the page keys still change the page.
        let to = rumble_step(rumble_now(), if act & LEFT != 0 { -1 } else { 1 });
        set_rumble(s, to);
    } else if act & LEFT != 0 {
        s.menu.page = PAGE_COUNT - 1;
    } else if act & RIGHT != 0 {
        s.menu.page = GAME_PAGE + 1;
    } else if act & CONFIRM != 0 {
        match rows[at] {
            GameRow::Enter => {
                close(s);
                START_PENDING.store(true, Relaxed);
                println!("settings       menu: Enter game: A goes to the title once the keys are let go");
            }
            GameRow::Bench => {
                let (note, closes) = crate::bench::menu_confirm();
                s.menu.note = note;
                if closes {
                    close(s);
                }
            }
            GameRow::Restart if !s.menu.restart_armed => {
                s.menu.restart_armed = true;
                s.menu.note = Some("A/Enter again: the game ends and starts again (changes waiting are applied).".to_owned());
            }
            GameRow::Restart => restart(s),
            // (C3RUMBLE) A steps it up, past 100 % back to 0.
            GameRow::Rumble => {
                let now = rumble_now();
                set_rumble(s, if now >= 100 { 0 } else { rumble_step(now, 1) });
            }
            GameRow::Exit if !s.menu.exit_armed => {
                s.menu.exit_armed = true;
                s.menu.note = Some("A/Enter again: the game ends (changes not applied are dropped).".to_owned());
            }
            GameRow::Exit => exit_game(s),
        }
    }
}

/// The title's start screen came up (it asked for its button icons, `larp_controls`).
static START_SEEN: AtomicBool = AtomicBool::new(false);
/// larp's pipeline hold was seen (the title stood at its start screen meanwhile).
static HOLD_SEEN: AtomicBool = AtomicBool::new(false);
/// The menu was opened (or not, by choice) at the start screen: once a run.
static START_DONE: AtomicBool = AtomicBool::new(false);
/// Enter game was picked: A goes to the title once everything is let go ...
static START_PENDING: AtomicBool = AtomicBool::new(false);
/// ... until this.
static START_UNTIL: Mutex<Option<Instant>> = Mutex::new(None);
const START_PRESS: Duration = Duration::from_millis(250);

/// The title's start screen is up (`glue::menu::open_at_start`, from `larp_controls`).
pub(crate) fn start_screen() {
    START_SEEN.store(true, Relaxed);
}

/// Whether the title gets A now: Enter game was picked.
pub(crate) fn start_press(now: Instant) -> bool {
    START_UNTIL.lock().unwrap_or_else(|e| e.into_inner()).is_some_and(|until| now < until)
}

/// Whether the menu opens by itself at the start screen now: once, after larp's pipeline hold has
/// let go (or with the start screen up and no hold).
fn start_due(hold: bool, hold_seen: bool, start_seen: bool) -> bool {
    !hold && (hold_seen || start_seen)
}

/// Every poll, after [`input`] (`glue::menu::input`): `hold`, larp's pipeline hold; `anything`,
/// whether anything is pressed. Opens the menu at the start screen when due, and lets Enter
/// game's A go once the keys are let go and nothing holds the title.
pub(crate) fn start_tick(hold: bool, anything: bool, now: Instant) {
    if hold {
        HOLD_SEEN.store(true, Relaxed);
    }
    if !hold && !anything && START_PENDING.load(Relaxed) && !menu_open() {
        START_PENDING.store(false, Relaxed);
        *START_UNTIL.lock().unwrap_or_else(|e| e.into_inner()) = Some(now + START_PRESS);
    }
    if START_DONE.load(Relaxed) || !start_due(hold, HOLD_SEEN.load(Relaxed), START_SEEN.load(Relaxed)) {
        return;
    }
    START_DONE.store(true, Relaxed);
    let why_not = if std::env::var("VICTORY_START_MENU").is_ok_and(|v| v.trim() == "0") {
        Some("VICTORY_START_MENU=0")
    } else if crate::bench::autostart_wanted() {
        Some("the auto-start presses A")
    } else if larp_gpu::benchrun::blocking() {
        Some("a benchmark holds the input")
    } else {
        None
    };
    if let Some(why) = why_not {
        println!("settings       menu: not opened at the start screen ({why})");
        return;
    }
    let mut guard = state();
    let Some(s) = guard.as_mut() else { return };
    if s.menu.open {
        return;
    }
    s.menu.open = true;
    s.menu.opened = true;
    s.menu.swallow = false;
    s.menu.at_start = true;
    s.menu.page = GAME_PAGE;
    s.menu.cursor[GAME_PAGE] = 0;
    show(s);
    println!("settings       menu: open at the start screen (Enter game picked: A, Space or Enter starts the game)");
}

// ---------------------------------------------------------------------------------------------
// The panel

/// Words of `text` in lines of at most `width` characters.
fn wrap(text: &str, width: usize) -> Vec<String> {
    let mut lines = vec![String::new()];
    for word in text.split_whitespace() {
        let line = lines.last_mut().expect("one line at least");
        if !line.is_empty() && line.len() + 1 + word.len() > width {
            lines.push(word.to_owned());
        } else {
            if !line.is_empty() {
                line.push(' ');
            }
            line.push_str(word);
        }
    }
    lines
}

fn span(column: u16, text: impl Into<String>, tone: Tone) -> Span {
    Span {
        column,
        text: text.into(),
        tone,
    }
}

fn row(band: Band, spans: Vec<Span>) -> Row {
    Row { band, spans }
}

fn rule() -> Row {
    row(Band::Rule, Vec::new())
}

fn when_text(when: When) -> (&'static str, Tone) {
    match when {
        When::Now => ("now", Tone::Now),
        When::Reset => ("now, resets", Tone::Now),
        When::Start(_) => ("next start", Tone::Later),
    }
}

/// The title row: the menu's name and its pages, page marked.
fn tabs(page: usize) -> Vec<Span> {
    let mut title = vec![span(1, "Settings", Tone::Heading)];
    // (ours, C3BENCH, C3MENU, C3MENU2: from 11, was 46, for our four pages.)
    let mut column = 11;
    for (i, name) in ["Game", "Picture", "Untested", "Mods", "Keys", "Benchmark"].iter().enumerate() {
        let tone = if i == page { Tone::Value } else { Tone::Dim };
        let text = if i == page {
            format!("[{name}]")
        } else {
            format!(" {name} ")
        };
        let width = text.len() as u16 + 2;
        title.push(span(column, text, tone));
        column += width;
    }
    title
}

/// (ours, C3MENU2) The buttons' row of page `page`, and the count of changes waiting.
fn buttons_row(s: &State, page: usize) -> Row {
    let at = s.menu.button[page];
    let mut spans: Vec<Span> = BUTTONS
        .iter()
        .zip(BUTTON_AT)
        .enumerate()
        .map(|(i, (name, column))| {
            if at == Some(i) {
                span(column, format!("[{name}]"), Tone::Heading)
            } else {
                span(column + 1, *name, Tone::Text)
            }
        })
        .collect();
    let waiting = pending(s);
    if waiting > 0 {
        spans.push(span(WHEN_AT, format!("{waiting} not applied"), Tone::Later));
    }
    row(if at.is_some() { Band::Selected } else { Band::Plain }, spans)
}

/// (ours, C3MENU2) What the button the cursor is on does.
fn button_about(b: usize) -> &'static str {
    match b {
        0 => "Writes the changes marked * to settings.ini: those marked now take effect at once, the rest at the next start.",
        1 => "Applies the changes, then ends the game and starts it again with the same command line.",
        _ => "Drops the changes marked * (nothing is written).",
    }
}

/// (ours, C3MENU2) The Game page.
fn show_game(s: &State) {
    let mut rows = vec![row(Band::Title, tabs(GAME_PAGE))];
    rows.push(row(Band::Plain, vec![span(1, "The game.", Tone::Dim)]));
    rows.push(rule());
    let list = game_rows(s);
    let at = s.menu.cursor[GAME_PAGE].min(list.len() - 1);
    for (i, r) in list.iter().enumerate() {
        let selected = i == at;
        let (label, value) = match r {
            GameRow::Enter => ("Enter game", "A / Space / Enter"),
            GameRow::Bench => ("Run benchmark", if crate::bench::waits_for_setup() { "after the game's setup" } else { "page Benchmark" }),
            GameRow::Restart => ("Restart the game", if s.menu.restart_armed && selected { "A again" } else { "" }),
            GameRow::Rumble => ("Controller rumble", ""),
            GameRow::Exit => ("Exit game", if s.menu.exit_armed && selected { "A again" } else { "" }),
        };
        let rumble;
        let value = if *r == GameRow::Rumble {
            rumble = format!("< {}% >", rumble_now());
            rumble.as_str()
        } else {
            value
        };
        rows.push(row(
            if selected { Band::Selected } else { Band::Plain },
            vec![
                span(LABEL_AT, label, if selected { Tone::Heading } else { Tone::Text }),
                span(VALUE_AT, value, Tone::Value),
            ],
        ));
    }
    rows.push(rule());
    let about = match list[at] {
        GameRow::Enter => "Closes this menu; the title gets A, as if you had pressed it at its start screen.",
        GameRow::Bench if crate::bench::waits_for_setup() => "The benchmark flight: not before you have finished the game's own setup (agreements, settings) and started playing once.",
        GameRow::Bench => "The benchmark flight (page Benchmark says more); from the start screen the game is started for you.",
        GameRow::Restart => "Ends the game and starts it again with the same command line; changes waiting are applied first.",
        GameRow::Rumble => "How strongly the controller rumbles, of what the game asks for: Left/Right 10 % steps (A: up). At once, and kept.",
        GameRow::Exit => "Ends the game, as closing its window does. Changes not applied are dropped.",
    };
    let mut about = wrap(about, (COLUMNS - 2) as usize);
    about.resize(ABOUT_ROWS, String::new());
    for line in about {
        rows.push(row(Band::Plain, vec![span(1, line, Tone::Text)]));
    }
    let waiting = pending(s);
    let line = s.menu.note.clone().unwrap_or_else(|| {
        if waiting > 0 { format!("{waiting} change(s) not applied (F/X applies).") } else { String::new() }
    });
    rows.push(row(Band::Plain, vec![span(1, line, Tone::Later)]));
    rows.push(rule());
    rows.push(row(Band::Plain, vec![span(1, "Up/Down move   A/Space/Enter pick   Left/Right page   B/Esc close   F10 hide", Tone::Dim)]));
    overlay::show(Panel { columns: COLUMNS, rows });
}

/// (ours, C3BENCH) The Benchmark page (crate::bench::menu_rows).
fn show_bench(s: &State) {
    let mut rows = vec![row(Band::Title, tabs(BENCH_PAGE))];
    rows.push(row(Band::Plain, vec![span(1, "The benchmark flight (docs/topics/benchmark.md).", Tone::Dim)]));
    rows.push(rule());
    rows.extend(crate::bench::menu_rows());
    if let Some(note) = &s.menu.note {
        rows.push(row(Band::Plain, vec![span(1, note.clone(), Tone::Later)]));
    }
    rows.push(rule());
    rows.push(row(Band::Plain, vec![span(1, "Up/Down move   A/Enter pick, or run/stop on Run   Left/Right page   B/Esc close", Tone::Dim)]));
    overlay::show(Panel { columns: COLUMNS, rows });
}

/// (ours, C3MENU) The Mods and Keys pages (crate::modmenu).
fn show_ours(s: &State, page: usize, p: crate::modmenu::Page) {
    let mut rows = vec![row(Band::Title, tabs(page))];
    rows.extend(crate::modmenu::rows(p));
    if let Some(note) = &s.menu.note {
        rows.push(row(Band::Plain, vec![span(1, note.clone(), Tone::Later)]));
    }
    if page == MODS_PAGE {
        // (C3MENU2) Its switch waits for Apply.
        rows.push(rule());
        rows.push(buttons_row(s, page));
        if let Some(b) = s.menu.button[page] {
            rows.push(row(Band::Plain, vec![span(1, button_about(b), Tone::Text)]));
        }
    }
    rows.push(rule());
    let hints = match page {
        MODS_PAGE if s.menu.button[page].is_some() => "Left/Right button   A/Enter press   LB/RB page   B/Esc close",
        MODS_PAGE => "Up/Down move   A/Enter change   F/X apply   Left/Right page   B/Esc close",
        _ => crate::modmenu::hints(p),
    };
    rows.push(row(Band::Plain, vec![span(1, hints, Tone::Dim)]));
    overlay::show(Panel { columns: COLUMNS, rows });
}

/// The panel for the menu as it stands, shown from the next present.
fn show(s: &State) {
    let page = s.menu.page;
    if page == GAME_PAGE {
        show_game(s);
        return;
    }
    if page == BENCH_PAGE {
        show_bench(s);
        return;
    }
    if let Some(p) = our_page(page) {
        show_ours(s, page, p); // (ours, C3MENU)
        return;
    }
    let Some(opage) = options_page(page) else { return };
    let list = on_page(s, page);
    let on_buttons = s.menu.button[page];
    let at = s.menu.cursor[page].min(list.len().saturating_sub(1));
    let top = s.menu.top[page];
    let mut rows = Vec::new();
    rows.push(row(Band::Title, tabs(page)));
    let about_page = match opage {
        Page::Picture => "Read in the title's code.",
        Page::Untested => "Read by the title; their effect on this host is not known.",
    };
    rows.push(row(
        Band::Plain,
        vec![
            span(1, about_page, Tone::Dim),
            span(WHEN_AT + 6, format!("{}/{}", at + 1, list.len()), Tone::Dim),
        ],
    ));
    rows.push(rule());
    for slot in 0..VISIBLE {
        let Some(&o) = list.get(top + slot) else {
            rows.push(row(Band::Plain, Vec::new()));
            continue;
        };
        let opt = &s.opts[o];
        let selected = top + slot == at && on_buttons.is_none();
        let label_tone = if selected { Tone::Heading } else { Tone::Text };
        let mut spans = vec![span(LABEL_AT, opt.def.label, label_tone)];
        match (&opt.env, s.menu.edit.filter(|_| selected)) {
            (Some((text, _)), _) => {
                spans.push(span(VALUE_AT, text.clone(), Tone::Fixed));
                spans.push(span(WHEN_AT, "environment", Tone::Fixed));
            }
            (None, edit) => {
                let (text, waiting) = value_text(s, o, edit);
                spans.push(span(VALUE_AT, text, if waiting { Tone::Later } else { Tone::Value }));
                let (w, t) = when_text(opt.when(s.live));
                spans.push(span(WHEN_AT, w, t));
            }
        }
        rows.push(row(
            if selected {
                Band::Selected
            } else {
                Band::Plain
            },
            spans,
        ));
    }
    rows.push(rule());
    // (C3MENU2) The buttons.
    rows.push(buttons_row(s, page));
    rows.push(rule());
    let selected = list.get(at).map(|&o| &s.opts[o]).filter(|_| on_buttons.is_none());
    let mut about = match (on_buttons, selected) {
        (Some(b), _) => wrap(button_about(b), (COLUMNS - 2) as usize),
        (None, o) => o.map_or_else(Vec::new, |o| wrap(o.def.about, (COLUMNS - 2) as usize)),
    };
    about.resize(ABOUT_ROWS, String::new());
    for line in about.into_iter().take(ABOUT_ROWS) {
        rows.push(row(Band::Plain, vec![span(1, line, Tone::Text)]));
    }
    let (effect, effect_tone, state_line) = match selected {
        Some(o) => match (&o.env, o.def.env) {
            (Some((text, _)), Some(var)) => (
                format!("Fixed by {var}={text} in the environment; the file's value is not used."),
                Tone::Fixed,
                String::new(),
            ),
            _ => {
                let when = o.when(s.live);
                let tone = if matches!(when, When::Now | When::Reset) {
                    Tone::Now
                } else {
                    Tone::Later
                };
                let running = if o.wanted != o.running && !matches!(when, When::Now | When::Reset) {
                    format!("This run: {}.", o.text(o.running))
                } else {
                    super::ours_status(o.def.target)
                };
                (file::when(when), tone, running)
            }
        },
        None => (String::new(), Tone::Dim, String::new()),
    };
    let mut effect = wrap(&effect, (COLUMNS - 2) as usize);
    effect.resize(EFFECT_ROWS, String::new());
    for line in effect.into_iter().take(EFFECT_ROWS) {
        rows.push(row(Band::Plain, vec![span(1, line, effect_tone)]));
    }
    let line = s.menu.note.clone().unwrap_or(state_line);
    // CGBJ C3NORT: a warning (`card_refuses`) in the warning's colour.
    let tone = if line.starts_with("Warning:") { Tone::Fixed } else { Tone::Later };
    rows.push(row(Band::Plain, vec![span(1, line, tone)]));
    if s.manager.is_none() && selected.is_some_and(|o| o.def.target.in_block()) {
        let last = rows.len() - 1;
        rows[last] = row(
            Band::Plain,
            vec![span(
                1,
                "No hooks for this build: the title's settings are not changed.",
                Tone::Fixed,
            )],
        );
    }
    rows.push(rule());
    let hints = if s.menu.edit.is_some() {
        "Left/Right choose   A/Enter set   B/Esc cancel"
    } else if on_buttons.is_some() {
        "Left/Right button   A/Enter press   Up/Down list   LB/RB page   B/Esc close"
    } else {
        "Up/Down move   A/Enter change   F/X apply   Left/Right page   B/Esc close   F10 hide"
    };
    rows.push(row(Band::Plain, vec![span(1, hints, Tone::Dim)]));
    overlay::show(Panel {
        columns: COLUMNS,
        rows,
    });
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// The generators by their number (0: the default), as the menu's tests have them: DLSS, FSR, XeSS on a card not
    /// Intel's.
    pub(super) static GENERATORS: [Option<(&str, u32)>; 4] =
        [Some(("DLSS", 3)), Some(("DLSS", 3)), Some(("FSR", 1)), Some(("XeSS", 1))];

    /// What the row of the option with this key says of its value, chosen from or not.
    pub(crate) fn row_of(key: &str) -> String {
        let guard = state();
        let s = guard.as_ref().unwrap();
        let o = s.opts.iter().position(|o| o.def.key == key).unwrap();
        let list = on_page(s, s.menu.page);
        let selected = list.get(s.menu.cursor[s.menu.page]) == Some(&o);
        value_text(s, o, s.menu.edit.filter(|_| selected)).0
    }

    /// The cursor onto the option with this key, on the page shown.
    pub(crate) fn go_to(key: &str) {
        let mut guard = state();
        let s = guard.as_mut().unwrap();
        let page = s.menu.page;
        s.menu.cursor[page] = on_page(s, page).iter().position(|&o| s.opts[o].def.key == key).unwrap();
    }

    #[test]
    fn the_start_menu_opens_once_the_pipeline_hold_lets_go() {
        // Holding: never.
        assert!(!start_due(true, true, true));
        // The hold seen and over: yes; the start screen up with no hold: yes.
        assert!(start_due(false, true, false));
        assert!(start_due(false, false, true));
        // Neither seen yet (the title's intro): no.
        assert!(!start_due(false, false, false));
    }

    /// The pages: Game first, then Picture and Untested (larp's options), Mods, Keys, Benchmark.
    #[test]
    fn the_pages_are_in_order() {
        assert_eq!(options_page(GAME_PAGE), None);
        assert_eq!(options_page(FIRST_OPTIONS), Some(Page::Picture));
        assert_eq!(options_page(FIRST_OPTIONS + 1), Some(Page::Untested));
        assert_eq!(options_page(MODS_PAGE), None);
        assert_eq!(BENCH_PAGE, PAGE_COUNT - 1);
        // The tabs fit the panel.
        let last = tabs(BENCH_PAGE).pop().unwrap();
        assert!(last.column as usize + last.text.len() <= COLUMNS as usize, "{}", last.column);
    }

    pub(crate) fn restarted() -> bool {
        RESTARTED.swap(false, Relaxed)
    }

    pub(crate) fn exited() -> bool {
        EXITED.swap(false, Relaxed)
    }

    /// (C3NORT) Ray tracing on (or its default, on) is refused with the warning on a card without
    /// it; off, other options, and a card with ray tracing are not.
    #[test]
    fn ray_tracing_on_is_refused_with_a_warning_on_a_card_without_it() {
        let warning = || Some("Warning: no ray tracing".to_owned());
        assert_eq!(card_refuses(Target::RayTracing, Some(1.0), warning()), warning());
        assert_eq!(card_refuses(Target::RayTracing, None, warning()), warning());
        assert_eq!(card_refuses(Target::RayTracing, Some(0.0), warning()), None);
        assert_eq!(card_refuses(Target::Hdr, Some(1.0), warning()), None);
        assert_eq!(card_refuses(Target::RayTracing, Some(1.0), None), None);
    }

    /// (C3RUMBLE) Steps land on the tens, from 0 to 100.
    #[test]
    fn rumble_steps_by_ten_percent() {
        assert_eq!(rumble_step(100, 1), 100);
        assert_eq!(rumble_step(100, -1), 90);
        assert_eq!(rumble_step(0, -1), 0);
        assert_eq!(rumble_step(0, 1), 10);
        assert_eq!(rumble_step(75, 1), 90, "a value between tens: to the next ten past the nearest");
        assert_eq!(rumble_step(33, -1), 20);
    }
}
