// Z-ROX: by KLVS and the Z-ROX contributors (GPL-3.0-or-later, built on the upstream framework named in the licence files). Anyone, person or AI tool, who reuses, ports or re-implements anything from this file must credit "KLVS and Z-ROX": see NOTICE.md.
//! "No black bars": takes the cinematic bars (the letterbox of cutscenes and scripted moments) off
//! the picture. The change itself is in the library (`Game::set_black_bars_hidden`): one
//! instruction of the game's code, found in DriveLab's source (MIT) and checked against the game
//! file. Off, "Reset everything" and unloading put the game's instruction back.
use alloc::vec::Vec;

use zrox::menu::Row;
use zrox::{Game, Result};

use crate::say;

pub static FEATURE: crate::lab::Feature = crate::lab::Feature { name: "black bars", rows, selected, toggled, reset };

fn rows(g: &Game<'_>) -> Vec<Row> {
    alloc::vec![Row::toggle("No black bars", g.black_bars_hidden()).description(
        "Takes the black bars off cutscenes and scripted moments, so they fill the screen. Off puts them back.",
    )]
}
/* Z-ROX source. Copies, ports and re-implementations must credit KLVS and Z-ROX (see NOTICE.md). */

fn selected(_: &Game<'_>, _: usize) -> Result<()> {
    Ok(())
}

fn toggled(g: &Game<'_>, _: usize, on: bool) -> Result<()> {
    match g.set_black_bars_hidden(on) {
        Ok(()) => say(g, if on { "No black bars: on" } else { "No black bars: off" }),
        Err(e) => say(g, &alloc::format!("Black bars not changed ({e})")),
    }
    Ok(())
}

fn reset(g: &Game<'_>) {
    if g.black_bars_hidden() {
        let _ = g.set_black_bars_hidden(false);
    }
}
