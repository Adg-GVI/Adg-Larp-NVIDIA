//! C3LIGHT: the screen probes of the bounced light stand as far apart as the level in force has them, also after a level with
//! more of them (`docs/topics/bounced-light.md` "A level changed while the game runs").
//!
//! The title makes the probes' buffers in one function (title+0x1EE7BC0), for the level's distance between two of them and, apart
//! from that, for the shortest distance it has ever been asked for ([`SHORTEST`], 32 pixels at the start): it takes the shorter of
//! the two and stores it back. While the two differ, it lets the probes of a coarse grid divide down to the finer one, with as
//! many as the level's factor of 4 allows over that. No level of the console's has a grid finer than 32 pixels, so there the two
//! are always the same. Only `ultra` has 8. From `ultra` down to `medium` on this PC the title then ran a coarse grid of
//! 72 x 30 with room for 137,280 finer probes, though it numbers them in 16 bits.
//!
//! In its place the distance of the level alone, which is what the same level has from a fresh start.
//! `LARP_PROBE_GRID=title` leaves the title as it is.

/// The build whose places these are (its BLAKE3).
const BUILD: &str = "b99f876b74d4a77f03af5f878223b27bd647b5c35a79d5decd9f716504239e93";

/// `cmp r15d, esi; cmovae r15d, esi`: the shortest so far (r15d) or the level's (esi), whichever is less.
const LESS: usize = 0x01EE_805E;
const LESS_OLD: [u8; 7] = [0x41, 0x39, 0xF7, 0x44, 0x0F, 0x43, 0xFE];
/// `mov r15d, esi`, and no-ops. (The flags are read by nothing after it: a call follows.)
const LEVELS_OWN: [u8; 7] = [0x41, 0x89, 0xF7, 0x0F, 0x1F, 0x40, 0x00];
/// The title's place for the shortest distance so far (u32), named here for the document and the tests.
#[cfg(test)]
const SHORTEST: usize = 0x06B4_DC88;

/// # Safety
/// `base` is the mapped title image, and no title code runs yet.
pub unsafe fn install(hash: &str, base: usize) {
    if std::env::var("LARP_PROBE_GRID").is_ok_and(|v| v.trim() == "title") {
        tracing::info!("bounced light: the probes' grid as the title keeps it (LARP_PROBE_GRID=title)");
        return;
    }
    if !hash.eq_ignore_ascii_case(BUILD) {
        return;
    }
    // SAFETY: two whole instructions of the title's, compared before the write; nothing branches between them.
    match unsafe { larp_loader::patch(base + LESS, &LESS_OLD, &LEVELS_OWN) } {
        Ok(()) => tracing::info!("bounced light: the probes' grid is the level's own after a change of level too (LARP_PROBE_GRID=title: not)"),
        Err(e) => tracing::warn!(error = ?e, "bounced light: the probes' grid stays as the title keeps it"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_new_bytes_are_as_long_as_the_old() {
        assert_eq!(LESS_OLD.len(), LEVELS_OWN.len());
        // `mov r15d, [rip+disp]` at title+0x1EE803F, 7 bytes: the place read.
        assert_eq!(0x01EE_803F + 7 + 0x04C6_5C42, SHORTEST);
    }
}
