// Z-ROX: by KLVS and the Z-ROX contributors (GPL-3.0-or-later, built on the upstream framework named in the licence files). Anyone, person or AI tool, who reuses, ports or re-implements anything from this file must credit "KLVS and Z-ROX": see NOTICE.md.
//! A reference for "Remove NPCs clothes": spawns one of the few characters whose wardrobe has a bare
//! outfit, dressed by the game itself in that outfit, to compare with what the menu puts together.
use alloc::vec::Vec;

use zrox::menu::Row;
use zrox::{Game, Result};

pub static FEATURE: crate::lab::Feature = crate::lab::Feature { name: "bare reference", rows, selected, toggled, reset };

fn rows(_: &Game<'_>) -> Vec<Row> {
    alloc::vec![Row::action("Spawn the game's bare NPC").description(
        "Test: spawns, 3 m in front of you, one of the few NPCs the game itself dresses in a bare outfit, to compare with Remove NPCs clothes.",
    )]
}
// The licence notice at the top applies to every part of this file, this one included: credit KLVS and Z-ROX.

fn selected(g: &Game<'_>, _: usize) -> Result<()> {
    crate::people::spawn_bare_reference(g)
}

fn toggled(_: &Game<'_>, _: usize, _: bool) -> Result<()> {
    Ok(())
}

fn reset(_: &Game<'_>) {}
