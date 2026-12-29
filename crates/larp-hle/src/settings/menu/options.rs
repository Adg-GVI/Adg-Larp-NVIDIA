//! C3MENU3: the options, the add-ons' switches and the rumble, as the menu changes them: a value picked waits
//! ([`choose`], [`set_switch`]) until [`apply`] writes it and gives it to the title.

use larp_addon::{Addon, Choice, Run};
use larp_game::presets::PRO;
use larp_game::settings::{Target, When};
use larp_ui::menu::Tone;

use super::super::{Opt, Pick, QUEUED, State, ours, save};
use super::{GAME_SECTION, Item, Job, RUMBLE_KEY, paint, preset, say};

/// Where `pick` stands among an option's values: the default first.
pub(super) fn index(pick: Pick) -> usize {
    pick.map_or(0, |i| i + 1)
}

pub(super) fn pick(index: usize) -> Pick {
    index.checked_sub(1)
}

/// C3NORT (the user, 2026-12-10: "add a warning in the f10 menu if the card does not support
/// RT ... when user with that card tries to turn RT on"): the warning that refuses option `target`
/// set to `value` (`None`: its default, on), given the card's warning (`larp_gpu::nort::card_warning`,
/// `None` for a card with ray tracing or not read). The launch writes the file's value off on such a
/// card anyway (`apps/larp` `run`), so on would not last.
pub(crate) fn card_refuses(target: Target, value: Option<f64>, warning: Option<String>) -> Option<String> {
    (target == Target::RayTracing && value.is_none_or(|v| v != 0.0)).then_some(warning).flatten()
}

/// Says what of the environment keeps a row as it is.
pub(super) fn fixed(s: &mut State, by: &str) {
    say(s, format!("Fixed by {by} in the environment: not changed here."), Tone::Bad);
}

/// A value picked for option `o`: it waits for Apply (none waits when it is the file's value again). Not one the
/// environment fixes or the card has not.
pub(super) fn choose(s: &mut State, o: usize, to: Pick) {
    let opt = &s.opts[o];
    if let Some(by) = opt.fixed() {
        fixed(s, &by);
        return;
    }
    let value = to.map(|i| opt.def.choices[i].value);
    if let Some(warning) = card_refuses(opt.def.target, value, larp_gpu::nort::card_warning()) {
        println!("settings       menu: {} on refused: the card has no ray tracing", opt.def.key);
        say(s, warning, Tone::Bad);
        return;
    }
    // C3LIGHT: the PS5 Pro's drawn shadows go by this switch: where the presets' row stands there, it is picked again.
    let again = opt.def.target == Target::RayTracing && preset::now(s) == PRO + 1;
    s.menu.staged.retain(|&(i, _)| i != o);
    if s.opts[o].wanted != to {
        s.menu.staged.push((o, to));
    }
    if again {
        preset::choose(s, PRO + 1);
    }
}

/// The value waiting for option `o`, if one does.
pub(super) fn staged(s: &State, o: usize) -> Option<Pick> {
    s.menu.staged.iter().find(|&&(i, _)| i == o).map(|&(_, to)| to)
}

/// The value option `o` shows: the one waiting, else the file's.
pub(super) fn shown_pick(s: &State, o: usize) -> Pick {
    staged(s, o).unwrap_or(s.opts[o].wanted)
}

/// The number `pick` of an option comes to, where it is known: a default's is the layer's or the title's own.
pub(super) fn value_of(opt: &Opt, pick: Pick) -> Option<f64> {
    match pick {
        Some(i) => Some(opt.def.choices[i].value),
        None => opt.ours().or_else(|| match opt.def.target.layer_default() {
            Some(text) => opt.def.choices.iter().find(|c| c.text == text).map(|c| c.value),
            None => opt.title,
        }),
    }
}

/// C3LIGHT: whether two picks of an option come to one value: the same pick, or numbers that are the same (a level picked by
/// its name and a default that is that level).
pub(super) fn alike(opt: &Opt, a: Pick, b: Pick) -> bool {
    a == b || value_of(opt, a).zip(value_of(opt, b)).is_some_and(|(a, b)| (a - b).abs() < 1e-4)
}

/// How the switch of option `o` stands; `None` for one that is no switch (its values are not off and on, or what its
/// default means is not known yet).
pub(super) fn switched(s: &State, o: usize) -> Option<bool> {
    let opt = &s.opts[o];
    if !matches!(opt.def.choices, [off, on] if off.text == "off" && on.text == "on") {
        return None;
    }
    let value = opt.env.as_ref().map(|e| e.1).or_else(|| value_of(opt, shown_pick(s, o)))?;
    Some(value != 0.0)
}

/// Option `o`'s switch on or off: the file's own value where that means it, else the default where that does.
pub(super) fn throw(s: &mut State, o: usize, on: bool) {
    let opt = &s.opts[o];
    let means = |pick| value_of(opt, pick).is_some_and(|v| (v != 0.0) == on);
    let to = if means(opt.wanted) {
        opt.wanted
    } else if means(None) {
        None
    } else {
        Some(usize::from(on))
    };
    choose(s, o, to);
}

/// C3XEFG (the user, 2026-12-25: "with XeSS chosen, the menu shows just off and 2x"): the frame generator the
/// menu shows (picked and waiting, else the file's; the environment's over both) and the most pictures it makes to
/// each of the title's frames on this card, where that is known.
fn generator_most(s: &State) -> Option<(&'static str, u32)> {
    let o = s.opts.iter().position(|o| o.def.target == Target::FrameGenerator)?;
    let opt = &s.opts[o];
    let value = opt.env.as_ref().map(|(_, v)| *v).or_else(|| shown_pick(s, o).map(|i| opt.def.choices[i].value));
    let which = value.map(|v| v as u32);
    #[cfg(test)]
    if let Some(found) = super::super::menu_tests::GENERATORS.get(which.unwrap_or(0) as usize) {
        return *found;
    }
    larp_gpu::dlssfg::most_of(which)
}

/// C3XEFG: how many of option `o`'s values the menu offers, from its first: all, but of the frame generation only
/// those the generator makes.
pub(super) fn offered(s: &State, o: usize) -> usize {
    let def = s.opts[o].def;
    if def.target != Target::FrameGeneration {
        return def.choices.len();
    }
    match generator_most(s) {
        Some((_, most)) => def.choices.iter().take_while(|c| c.value <= f64::from(most)).count(),
        None => def.choices.len(),
    }
}

/// C3XEFG: `pick` of option `o` as this run takes it: one past what is offered ([`offered`]; the file keeps it, for
/// a generator that makes it) is the last one offered.
pub(super) fn within(s: &State, o: usize, pick: Pick) -> Pick {
    pick.map(|i| i.min(offered(s, o).saturating_sub(1)))
}

/// What the row of option `o` says of its value.
pub(super) fn value_text(s: &State, o: usize) -> String {
    let opt = &s.opts[o];
    if let Some((text, _)) = &opt.env {
        return text.clone();
    }
    let shown = shown_pick(s, o);
    let taken = within(s, o, shown);
    let mut text = opt.text(taken);
    if taken != shown
        && let Some((name, _)) = generator_most(s)
    {
        text.push_str(&format!(" ({name}'s most)"));
    }
    text
}

/// Whether option `o` is taken at the next start only.
pub(super) fn later(s: &State, o: usize) -> bool {
    matches!(s.opts[o].when(s.live), When::Start(_))
}

/// C3LIGHT: whether the value option `o` shows, waiting or applied, needs a restart: the next start takes it, and it is
/// another than this run has ([`alike`]).
pub(super) fn restarts(s: &State, o: usize) -> bool {
    let opt = &s.opts[o];
    !opt.def.at_launch() && opt.env.is_none() && later(s, o) && !alike(opt, shown_pick(s, o), opt.running)
}

// --- The add-ons' switches ---

/// The add-on row `item` is of, with its switch.
pub(super) fn addon_of(s: &State, item: Item) -> Option<(&'static dyn Addon, Choice)> {
    match item {
        Item::Addon(i) => larp_addon::all().into_iter().nth(i),
        _ => {
            let addon = s.menu.page.as_ref()?.addon;
            Some((addon, larp_addon::choice(addon.info().id)?))
        }
    }
}

/// How the switch of add-on `id` shows: as it was put and not applied yet, else as it is set.
pub(super) fn switch_shown(s: &State, id: &str, c: &Choice) -> bool {
    s.menu.switches.iter().find(|w| w.0 == id).map_or(c.on, |w| w.1)
}

/// Puts the switch of the add-on on row `item`, for Apply; `None`: over.
pub(super) fn set_switch(s: &mut State, item: Item, on: Option<bool>) {
    let Some((addon, c)) = addon_of(s, item) else { return };
    if c.fixed {
        fixed(s, &c.why);
        return;
    }
    let id = addon.info().id;
    let on = on.unwrap_or(!switch_shown(s, id, &c));
    s.menu.switches.retain(|w| w.0 != id);
    if c.on != on {
        s.menu.switches.push((id, on));
    }
}

/// Whether the switch of add-on `info` counts at the next start only.
pub(super) fn at_start(info: &larp_addon::Info, c: &Choice) -> bool {
    !(info.live && c.run == Run::In)
}

/// Whether the switch of an add-on, as it shows, waits for a restart.
pub(super) fn switch_waits(s: &State, addon: &dyn Addon, c: &Choice) -> bool {
    let info = addon.info();
    // One that failed is not in this run whatever its switch: a restart is no answer to that.
    let counts = at_start(info, c) && !c.fixed && !matches!(c.run, Run::Failed(_));
    counts && switch_shown(s, info.id, c) != c.running
}

// --- Apply, Undo ---

/// The changes waiting for Apply.
pub(super) fn waiting(s: &State) -> usize {
    s.menu.staged.len() + s.menu.switches.len()
}

/// Whether something waits for a restart: a change not applied yet that the next start takes, or one applied in this
/// run.
pub(super) fn needs_restart(s: &State) -> bool {
    (0..s.opts.len()).any(|o| restarts(s, o))
        || larp_addon::all().iter().any(|(a, c)| switch_waits(s, *a, c))
}

/// Apply: every value waiting is written and given to the title as [`change`] does, the add-ons' switches written and
/// set. What happened, for the note, and whether all of it is in the file.
pub(super) fn apply(s: &mut State) -> (String, bool) {
    let picks = std::mem::take(&mut s.menu.staged);
    let switches = std::mem::take(&mut s.menu.switches);
    let (mut now, mut then) = (0, 0);
    let mut failed = None;
    for (o, to) in picks {
        failed = change(s, o, to).err().or(failed);
        if restarts(s, o) { then += 1 } else { now += 1 }
    }
    if !switches.is_empty() {
        let all = larp_addon::all();
        for (id, on) in switches {
            let Some((addon, c)) = all.iter().find(|(a, _)| a.info().id == id) else { continue };
            let info = addon.info();
            let text = if on { "on" } else { "off" };
            s.file.set_in(&info.key(), text, larp_addon::SECTION);
            let waits = at_start(info, c);
            if waits { then += 1 } else { now += 1 }
            println!("settings       menu: add-on {} {text}, {}", info.name, if waits { "at the next start" } else { "at once" });
            paint::job(Job::Set { id, on });
        }
        failed = write(s).err().or(failed);
    }
    let good = failed.is_none();
    let note = failed.unwrap_or_else(|| match (now, then) {
        (_, 0) => "Applied.".to_owned(),
        (0, _) => "Applied: at the next start.".to_owned(),
        _ => format!("Applied: {now} at once, {then} at the next start."),
    });
    println!("settings       menu: apply: {now} at once, {then} at the next start: {note}");
    (note, good)
}

/// The file's text goes to the disk.
fn write(s: &State) -> Result<(), String> {
    save(&s.path, &s.file.text()).map_err(|e| format!("Not written to {} ({e}).", s.path.display()))
}

/// Undo: the values waiting are dropped.
pub(super) fn discard(s: &mut State) {
    s.menu.staged.clear();
    s.menu.switches.clear();
}

/// The file's value of option `o` becomes `to`: written to the file at once, and given to the title at once or at the
/// next start. The error of a file that could not be written.
fn change(s: &mut State, o: usize, to: Pick) -> Result<(), String> {
    let opt = &mut s.opts[o];
    if opt.wanted == to {
        return Ok(());
    }
    let (was, def) = (opt.text(opt.wanted), opt.def);
    opt.wanted = to;
    let text = to.map_or("default", |i| def.choices[i].text);
    s.file.set(def.key, text, def.page);
    let saved = write(s);
    let opt = &mut s.opts[o];
    let when = match opt.when(s.live) {
        w @ (When::Now | When::Reset) if !def.target.in_block() => {
            opt.running = to;
            ours(def.target, to.map(|i| def.choices[i].value));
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
    let written = saved.clone().map_or_else(|e| e, |()| format!("written to {}", s.path.display()));
    println!("settings       menu: {} {} -> {}, {when}; {written}", def.key, was, opt.text(to));
    saved
}

// --- The rumble (C3RUMBLE: the user, 2026-12-06: "add rumble settings for controller somewhere in f10 menu. can set
// 0-100% with 10% increments/decrements") ---

/// The rumble strength now, in percent.
pub(super) fn rumble_now() -> u32 {
    crate::modules::vinput::gameinput::rumble_percent(crate::modules::vinput::glue::settings::next("VICTORY_RUMBLE").as_deref())
}

/// The strength a step `by` tens of percent from `now`: on the tens, from 0 to 100.
pub(crate) fn rumble_step(now: u32, by: i32) -> u32 {
    let tens = (now.min(100) as i32 + 5) / 10;
    ((tens + by).clamp(0, 10) * 10) as u32
}

/// Sets the strength at once (the pads take it at their next rumble) and writes it to `settings.ini`.
pub(super) fn set_rumble(s: &mut State, percent: u32) {
    if percent == rumble_now() {
        return;
    }
    crate::modules::vinput::glue::settings::choose("VICTORY_RUMBLE", percent.to_string());
    s.file.set_in(RUMBLE_KEY, &percent.to_string(), GAME_SECTION);
    println!("settings       menu: rumble {percent}%");
    if let Err(e) = write(s) {
        say(s, format!("Rumble {percent}% now. {e}"), Tone::Bad);
    }
}
