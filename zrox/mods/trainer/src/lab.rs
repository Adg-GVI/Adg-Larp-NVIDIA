// Z-ROX: by KLVS and the Z-ROX contributors (GPL-3.0-or-later, built on the upstream framework named in the licence files). Anyone, person or AI tool, who reuses, ports or re-implements anything from this file must credit "KLVS and Z-ROX": see NOTICE.md.
//! Feature modules: each feature that came as a module of its own (`lab_<name>.rs`, `radio.rs`) draws
//! and handles its rows by its own row numbers; `pages.rs` places each row on the page a player would
//! look for it on ([`row`], [`select`], [`toggle`]). There is no page of its own for them (round 6).
//!
//! A feature module keeps its state in statics (atomics, or `zrox::host::Mutex` for a task id) and
//! starts its own timers with `g.every`. Its row numbers are its own, 0-based, in the order of its
//! `rows`. Every module is listed in [`PLACED`] so "Reset everything" and unloading switch it off.

use alloc::vec::Vec;

use zrox::menu::Row;
use zrox::{Game, Result};

/// One feature module.
pub struct Feature {
    /// For the log.
    pub name: &'static str,
    /// Its rows, with the switches showing their present state.
    pub rows: fn(&Game<'_>) -> Vec<Row>,
    /// An action row of its was selected.
    pub selected: fn(&Game<'_>, usize) -> Result<()>,
    /// A switch row of its was flipped.
    pub toggled: fn(&Game<'_>, usize, bool) -> Result<()>,
    /// Everything off and put back as the game had it ("Reset everything", unloading).
    pub reset: fn(&Game<'_>),
}
// Borrowing from here? Then your README and your credits screen say: based on Z-ROX by KLVS.

/// The feature modules whose rows have their place on the menu's pages (see `pages.rs`).
pub static PLACED: &[&Feature] = &[
    &crate::lab_player::FEATURE,
    &crate::lab_combat::FEATURE,
    &crate::lab_money::FEATURE,
    &crate::lab_jiggle::FEATURE,
    &crate::lab_ref::FEATURE,
    &crate::lab_bars::FEATURE,
    &crate::lab_getin::FEATURE,
    &crate::lab_moves::FEATURE,
    &crate::lab_guards::FEATURE,
    &crate::lab_world::FEATURE,
    &crate::lab_traffic::FEATURE,
    &crate::lab_ultimate::FEATURE,
    &crate::radio::FEATURE,
];

/// Row `n` of module `f`, as the module draws it now.
pub fn row(g: &Game<'_>, f: &Feature, n: usize) -> Row {
    (f.rows)(g).into_iter().nth(n).unwrap_or_else(|| Row::action("(missing)"))
}

/// Row `n` of module `f` was selected.
pub fn select(g: &Game<'_>, f: &Feature, n: usize) -> Result<()> {
    let done = (f.selected)(g, n);
    if let Err(e) = &done {
        zrox::log!("lab: {} row {n}: {e}", f.name);
    }
    done
}

/// Row `n` of module `f` was switched.
pub fn toggle(g: &Game<'_>, f: &Feature, n: usize, on: bool) -> Result<()> {
    let done = (f.toggled)(g, n, on);
    if let Err(e) = &done {
        zrox::log!("lab: {} row {n}: {e}", f.name);
    }
    done
}

/// Every feature off and put back.
pub fn reset(g: &Game<'_>) {
    for f in PLACED {
        (f.reset)(g);
    }
}
