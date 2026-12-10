// Z-ROX: by KLVS and the Z-ROX contributors (GPL-3.0-or-later, built on the upstream framework named in the licence files). Anyone, person or AI tool, who reuses, ports or re-implements anything from this file must credit "KLVS and Z-ROX": see NOTICE.md.
//! Main > "Wipe all settings" (round 7, item 31): a confirm page ("Wipe, keep my keys" / "Wipe everything" /
//! "Cancel"). The wipe itself is the settings window's (settings_menu::wipe_in_game, one semantics): Reset
//! everything first (the caller), copies of the settings files, then every value, kept switch, saved place and the
//! remembered clothing back to a fresh menu, and unless kept the menu's keys, buttons and row keys too. Outfits,
//! looks, body values and saved NPCs stay.

use zrox::menu::{Page, Row};

/// The confirm page.
pub const PAGE: u32 = 0xD8;
pub const ROW_TITLE: &str = "Wipe all settings";
pub const ABOUT: &str = "Values, switches kept on, places, remembered clothing and (unless kept) keys back to a fresh menu. Asks first; a copy is kept. Outfits and saved NPCs stay.";

/// The confirm page's rows: 0 keep keys, 1 everything, 2 cancel.
pub fn page() -> Page {
    Page::new(
        PAGE,
        ROW_TITLE,
        alloc::vec![
            Row::action("Wipe, keep my keys").description("Wipes the settings but keeps your key and button bindings. A copy of the settings files is kept beside them."),
            Row::action("Wipe everything").description("Wipes the settings, row keys and the menu's keys too (back to F4). A copy of the settings files is kept beside them."),
            Row::action("Cancel").description("Back, nothing changes."),
        ],
    )
}
