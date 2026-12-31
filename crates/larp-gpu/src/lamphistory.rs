//! C3HUNT: by which rule a pixel of the lamps' shadow atlas finds what it had in the last frame (`shaders/replace/lamp_history.hlsli`,
//! docs/topics/lamp-shadows.md "What a lamp's shadow remembers").
//!
//! The five traces read user data 0, which none of the title's five programs does: 0 the title's rule, one neighbour by lot; 1 all four by
//! their weights; 2 that, and nothing from a point off the pixel's own surface; 3 that, but on what the title marks as something that can move
//! by itself (people, vehicles, objects); 4 as 2, and no tile forgets because something moves, to look with.
//! It is 2; `LARP_LAMP_HISTORY=0..4` says another, and a trial's
//! `lamphistory=` wins over both (`crate::trial`), so the rules can be compared by turns in one run. The line every ten seconds, with the rule
//! in force as it is written and what the dispatches since the last one had:
//! `lamps' shadow memory: rule 3 by trial, dispatches a frame 6.0, by rule 0 0.0, 1 0.0, 2 2.0, 3 4.0, 4 0.0`.
//!
//! In a dev build the word asks for sums besides, of what kept its memory, lost it or had none, by rule 1 to 3 and by that mark (the `dev` lines of
//! `shaders/replace/002e93a6cc2aa355.compute.inputs`), in the 30 s line of the replacements' counters; a trial's `lampsums=0` stops them.

use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use larp_shader::RootType;
use larp_shader::emit::{HostShader, USER_LAMP_HISTORY, UserData};

use crate::trial::{self, Name};

/// CS_TraceShadowRays_Half, _Full, _Quarter, _Eighth and _FullAdaptive.
const PROGRAMS: [&str; 5] = ["002e93a6cc2aa355", "07c93bfb77fecebb", "0e64f14fae060d04", "96ccb14ef981fd85", "dbdbf36298727135"];
/// The most the word says, and what it says unasked.
const MOST: u32 = 4;
const OURS: u32 = 2;
/// The word's bit that asks for the sums (lamp_history.hlsli `LAMP_HISTORY_COUNTED`).
const COUNTED: u32 = 0x100;

/// Declares the word in the interface of a lamps' trace; any other program stays as it is.
pub(crate) fn declare(hash: &str, host: &mut HostShader) -> Result<(), String> {
    if !PROGRAMS.contains(&hash) {
        return Ok(());
    }
    if host.user_data.iter().any(|u| u.index == 0) {
        return Err("the title's program reads user data 0, which the replacement takes for its own".to_owned());
    }
    host.user_data.push(UserData { index: 0, slot: 0, root: RootType::Other(USER_LAMP_HISTORY), dword: 0 });
    Ok(())
}

fn rule(text: Option<&str>) -> u32 {
    match text.map(str::trim) {
        None | Some("") => OURS,
        Some(t) => t.parse().ok().filter(|n| *n <= MOST).unwrap_or_else(|| {
            tracing::warn!("LARP_LAMP_HISTORY={t}: 0 to {MOST}; it is {OURS}");
            OURS
        }),
    }
}

fn own() -> u32 {
    static OWN: OnceLock<u32> = OnceLock::new();
    *OWN.get_or_init(|| rule(std::env::var("LARP_LAMP_HISTORY").ok().as_deref()))
}

/// The rule in force, and whether a trial says it.
fn in_force(trial: Option<f32>) -> (u32, bool) {
    trial.map_or_else(|| (own(), false), |v| ((v as u32).min(MOST), true))
}

/// The dispatches bound with each rule since the last line.
static BINDS: [AtomicU64; MOST as usize + 1] = [const { AtomicU64::new(0) }; MOST as usize + 1];

/// The value of this module's word; `None`: another's.
#[inline]
pub(crate) fn word(kind: u32) -> Option<u32> {
    (kind == USER_LAMP_HISTORY).then(|| {
        let (rule, _) = in_force(trial::value(Name::LampHistory));
        BINDS[rule as usize].fetch_add(1, Relaxed);
        if cfg!(feature = "monitors") && trial::on(Name::LampSums, true) { rule | COUNTED } else { rule }
    })
}

/// The line: the rule in force, the dispatches a frame, all and by rule.
fn line((rule, trial): (u32, bool), a_frame: [f64; MOST as usize + 1]) -> String {
    let by = if trial { "by trial" } else { "(LARP_LAMP_HISTORY)" };
    let each: Vec<String> = a_frame.iter().enumerate().map(|(k, n)| format!("{k} {n:.1}")).collect();
    format!("lamps' shadow memory: rule {rule} {by}, dispatches a frame {:.1}, by rule {}", a_frame.iter().sum::<f64>(), each.join(", "))
}

/// Every frame ([`crate::trial::frame`]'s caller): the line.
pub fn frame() {
    static SINCE: Mutex<Option<(Instant, u64)>> = Mutex::new(None);
    let mut since = SINCE.lock().unwrap_or_else(|e| e.into_inner());
    let (began, frames) = since.get_or_insert_with(|| (Instant::now(), 0));
    *frames += 1;
    if began.elapsed() < Duration::from_secs(10) {
        return;
    }
    let a_frame = BINDS.each_ref().map(|n| n.swap(0, Relaxed) as f64 / *frames as f64);
    if a_frame.iter().any(|n| *n > 0.0) {
        tracing::info!("{}", line(in_force(trial::value(Name::LampHistory)), a_frame));
    }
    *since = None;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_lamp_remembers_by_the_whole_rule_unless_asked() {
        assert_eq!([rule(None), rule(Some(" ")), rule(Some("5")), rule(Some("mean"))], [2; 4]);
        assert_eq!([rule(Some("0")), rule(Some(" 1 ")), rule(Some("3")), rule(Some("4"))], [0, 1, 3, 4]);
        // (The sums in a dev build alone.)
        assert_eq!(word(USER_LAMP_HISTORY), Some(own() | if cfg!(feature = "monitors") { COUNTED } else { 0 }));
        assert_eq!(word(larp_shader::emit::USER_GROUP_BASE), None);
    }

    #[test]
    fn the_line_says_the_rule_in_force() {
        assert_eq!([in_force(None), in_force(Some(0.0)), in_force(Some(3.0)), in_force(Some(9.0))], [(own(), false), (0, true), (3, true), (4, true)]);
        assert_eq!(
            line((3, true), [0.0, 0.0, 2.0, 4.04, 0.0]),
            "lamps' shadow memory: rule 3 by trial, dispatches a frame 6.0, by rule 0 0.0, 1 0.0, 2 2.0, 3 4.0, 4 0.0"
        );
        assert!(line((2, false), [0.0; 5]).starts_with("lamps' shadow memory: rule 2 (LARP_LAMP_HISTORY), dispatches a frame 0.0, "));
    }
}
