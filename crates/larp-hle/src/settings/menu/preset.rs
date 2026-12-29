//! C3LIGHT (the user, 2026-12-28: "presets in general to our F10 menu. From Potato to Ps5 Pro and something in
//! middle"): the row over the Quality tab's options that picks their levels together
//! (`larp_game::presets`, docs/topics/presets.md). It keeps nothing of its own: a preset picked is its options'
//! values waiting for Apply, and the preset shown is the one those values make.

use larp_game::presets::{LEVELS, PRESETS, level};
use larp_game::settings::Target;

use super::super::{Pick, State};
use super::options::{alike, choose as choose_option, restarts, shown_pick, staged, switched, value_of};

/// What the row says where the values make none of them.
const CUSTOM: &str = "Custom";

/// A row of [`LEVELS`].
type Levels = &'static (&'static str, [&'static str; 4]);

/// The options of the presets, each with its row of [`LEVELS`].
fn levels(s: &State) -> impl Iterator<Item = (usize, Levels)> {
    LEVELS.iter().filter_map(move |row| Some((s.opts.iter().position(|o| o.def.key == row.0)?, row)))
}

/// Those the environment does not fix for this run.
fn options(s: &State) -> impl Iterator<Item = (usize, Levels)> {
    levels(s).filter(move |&(o, _)| s.opts[o].env.is_none())
}

/// Whether the title's ray tracing is on as the menu shows it: waiting for Apply, else the file's; the environment's first.
fn rays(s: &State) -> bool {
    let o = s.opts.iter().position(|o| o.def.target == Target::RayTracing);
    o.and_then(|o| switched(s, o)) != Some(false)
}

/// What option `o` has to be picked for `row`'s value in `preset`: that level by its name, also where this run's default is
/// the same (a default moves with the console and ray tracing). None for a level left at the default: no choice is called
/// that.
fn wants(s: &State, o: usize, row: Levels, preset: usize) -> Pick {
    let text = level(row, preset, rays(s));
    s.opts[o].def.choices.iter().position(|c| c.text == text)
}

/// Where the row stands: 0 the default, then the presets, and past them values that make none. An option the environment
/// fixes counts with what it is fixed to.
pub(super) fn now(s: &State) -> usize {
    made(s, true)
}

/// [`now`]; without `fixed`, by the options alone that the environment does not fix.
fn made(s: &State, fixed: bool) -> usize {
    let counted = || levels(s).filter(move |&(o, _)| fixed || s.opts[o].env.is_none());
    let same = |o: usize, want: Pick| {
        let opt = &s.opts[o];
        match &opt.env {
            Some((_, v)) => value_of(opt, want).is_some_and(|w| (w - v).abs() < 1e-4),
            None => alike(opt, shown_pick(s, o), want),
        }
    };
    if counted().all(|(o, _)| same(o, None)) {
        return 0;
    }
    let made = (0..PRESETS.len()).find(|&p| counted().all(|(o, row)| same(o, wants(s, o, row, p))));
    made.map_or(PRESETS.len() + 1, |p| p + 1)
}

/// The row's values and the one it stands at. [`CUSTOM`] is among them only while it is the one.
pub(super) fn values(s: &State) -> (Vec<String>, usize) {
    let at = now(s);
    let mut names: Vec<String> = std::iter::once("Default").chain(PRESETS.iter().map(|p| p.name)).map(Into::into).collect();
    if at >= names.len() {
        names.push(CUSTOM.into());
    }
    (names, at)
}

/// Picks the value at place `at` of [`values`]: each option's own then waits for Apply.
pub(super) fn choose(s: &mut State, at: usize) {
    if at > PRESETS.len() {
        return;
    }
    let picks: Vec<(usize, Pick)> =
        options(s).map(|(o, row)| (o, at.checked_sub(1).and_then(|preset| wants(s, o, row, preset)))).collect();
    for (o, to) in picks {
        choose_option(s, o, to);
    }
}

/// Left or right on the row: the next preset, round; from [`CUSTOM`] to the last one or the first. (An option the
/// environment fixes keeps the row at [`CUSTOM`], and not from going on.)
pub(super) fn turn(s: &mut State, back: bool) {
    let (n, at) = (PRESETS.len() + 1, made(s, false));
    choose(s, if back { (at + n - 1) % n } else if at < n { (at + 1) % n } else { 0 });
}

/// Whether a level of the presets waits for Apply, and whether one, waiting or applied, needs a restart.
pub(super) fn waits(s: &State) -> (bool, bool) {
    (options(s).any(|(o, _)| staged(s, o).is_some()), options(s).any(|(o, _)| restarts(s, o)))
}
