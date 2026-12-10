// Z-ROX: by KLVS and the Z-ROX contributors (GPL-3.0-or-later, built on the upstream framework named in the licence files). Anyone, person or AI tool, who reuses, ports or re-implements anything from this file must credit "KLVS and Z-ROX": see NOTICE.md.
//! The trainer's part of the self-check (`zrox::selfcheck`): the places of the game's code it
//! changes (known from the start: their stock bytes are in the layout), the probes, and the checks
//! at the start and after Reset everything. The library runs the check after Unload, after every
//! unload hook (this trainer's too) has put its things back.
//!
//! Places the trainer changes that are recorded when they are changed (their bytes are only known
//! then): the fast-forward opening byte (`skip.rs`) and the script timecycle slot index (here,
//! from `picture.rs`).

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use zrox::__private::rt::layout::Site;
use zrox::selfcheck::{self, When};

/// The game's index of the script timecycle modifier (.data, an i32, -1: none). Seen in the exe on
/// disk: written by `mov [rip+X], edi` at 0x0049_870D, `mov [rip+X], -1` at 0x0049_82C2 and
/// `mov [rip+X], eax` at 0x03C2_3692, X = this.
pub(crate) const TIMECYCLE_INDEX: u32 = 0x0AB4_BB04;
/// The clear at 0x0049_82C2 (`mov dword [rip+0x0A6B_3838], -1`): checked before the index is read,
/// so a game build where the index is elsewhere reads nothing.
const TIMECYCLE_CLEAR: (u32, [u8; 10]) = (0x0049_82C2, [0xc7, 0x05, 0x38, 0x38, 0x6b, 0x0a, 0xff, 0xff, 0xff, 0xff]);

/// The trainer's known places: (name, site, how many of its bytes the trainer changes, Reset
/// everything puts it back).
pub(crate) fn sites() -> Vec<(String, Site, usize, bool)> {
    let s = crate::nospread::SITE;
    let mut v = alloc::vec![(format!("no spread call {:#010x}", s.rva), s, 5, true)];
    for s in crate::safety::CALLS {
        // The guard stays on through Reset (by design); Unload puts it back.
        v.push((format!("safety call {:#010x}", s.rva), s, 5, false));
    }
    for (s, _, _) in crate::lab_jiggle::CALL_SITES {
        v.push((format!("jiggle call {:#010x}", s.rva), s, 5, true));
    }
    let f = crate::lab_traffic::FUNC;
    v.push((format!("traffic speed function {:#010x}", f.rva), f, crate::lab_traffic::JUMP_LEN, true));
    v
}
// Z-ROX / KLVS: this function group may be studied and reused only with visible credit to both names.

/// At the trainer's start, before anything of it is switched on: its places and probes, then the
/// check of what an earlier copy may have left.
pub fn start() {
    let base = zrox::hooks::game_base();
    if base != 0 {
        for (name, s, n, reset) in sites() {
            selfcheck::known(&name, base + s.rva as usize, &s.bytes[..n.min(s.bytes.len())], reset);
        }
    }
    selfcheck::probe("ESP overlay movie in the draw list", crate::esp::overlay_left, true, false);
    // Round 8 (F2): Invincible's multipliers and flags and Health regeneration's multiplier on the player
    // (at the start too: what an older build may have left).
    selfcheck::probe("player protection (damage multipliers, proof flags, health recharge)", crate::vitals::left, true, true);
    selfcheck::run(When::Start);
}

/// After Reset everything: the places Reset puts back.
pub fn after_reset() {
    selfcheck::run(When::Reset);
}

/// The timecycle index's address, when the game's code that clears it is the one this trainer
/// knows.
fn timecycle_index_at() -> Option<usize> {
    let base = zrox::hooks::game_base();
    if base == 0 {
        return None;
    }
    let (rva, bytes) = TIMECYCLE_CLEAR;
    // SAFETY: inside the mapped game image's code.
    let code = unsafe { core::slice::from_raw_parts((base + rva as usize) as *const u8, bytes.len()) };
    (code == bytes).then_some(base + TIMECYCLE_INDEX as usize)
}

/// The trainer's modifier went into the game's script slot: its index there is noted ("ours";
/// -1, none, is what the slot holds once it is cleared again).
pub fn note_timecycle() {
    let Some(at) = timecycle_index_at() else { return };
    // SAFETY: an i32 in the game image's .data, pinned by the checked code above.
    let now = unsafe { core::ptr::read_volatile(at as *const i32) };
    if now >= 0 {
        selfcheck::record("script timecycle slot index", at, &(-1i32).to_le_bytes(), &now.to_le_bytes(), true);
    }
}

#[cfg(test)]
mod tests {
    extern crate std;

    use super::*;
    use std::path::{Path, PathBuf};

    #[test]
    fn the_table_lists_every_patch_site_constant() {
        let sites = sites();
        let has = |rva: u32| sites.iter().any(|(_, s, _, _)| s.rva == rva);
        assert!(has(crate::nospread::SITE.rva));
        for s in crate::safety::CALLS {
            assert!(has(s.rva), "{}", s.name);
        }
        for (s, _, _) in crate::lab_jiggle::CALL_SITES {
            assert!(has(s.rva), "{}", s.name);
        }
        assert!(has(crate::lab_traffic::FUNC.rva));
        assert_eq!(sites.len(), 1 + 2 + 12 + 1);
        for (name, s, n, _) in &sites {
            assert!(*n <= s.bytes.len() && *n >= 5, "{name}");
            // A call or the function's start: the bytes the trainer changes are the stock ones.
            assert!(s.bytes[0] == 0xE8 || s.rva == crate::lab_traffic::FUNC.rva, "{name}");
        }
        let mut rvas: Vec<u32> = sites.iter().map(|s| s.1.rva).collect();
        rvas.sort();
        rvas.dedup();
        assert_eq!(rvas.len(), sites.len(), "each place once");
        // The library's own: the 17 input gate calls and the black bars.
        assert_eq!(zrox::selfcheck::library_sites().len(), 18);
        assert_eq!(TIMECYCLE_CLEAR.1[..2], [0xc7, 0x05]);
        // The clear's rip-relative target is the index: 0x0049_82C2 + 10 + disp.
        let disp = i32::from_le_bytes(TIMECYCLE_CLEAR.1[2..6].try_into().unwrap());
        assert_eq!((TIMECYCLE_CLEAR.0 as i64 + 10 + disp as i64) as u32, TIMECYCLE_INDEX);
    }

    /// The code part of a file: up to its test module.
    fn code_of(src: &str) -> &str {
        let mut from = 0;
        while let Some(at) = src[from..].find("#[cfg(test)]") {
            let at = from + at;
            if src[at + 12..].trim_start().starts_with("mod ") {
                return &src[..at];
            }
            from = at + 12;
        }
        src
    }

    fn sources(dir: &Path, out: &mut Vec<PathBuf>) {
        let mut entries: Vec<PathBuf> = std::fs::read_dir(dir).expect("src").map(|e| e.expect("entry").path()).collect();
        entries.sort();
        for p in entries {
            if p.is_dir() {
                sources(&p, out);
            } else if p.extension().is_some_and(|e| e == "rs") {
                out.push(p);
            }
        }
    }

    /// Every source file that writes the game's code or data, an import slot or a function's start
    /// is one the self-check covers: a new patch somewhere else fails here until it has an entry.
    #[test]
    fn every_file_that_patches_is_covered() {
        // Files that patch, and what covers them.
        const COVERED: [(&str, &str); 17] = [
            ("lab_player.rs", "recorded: special ability drain (patch_code, one byte, put back by switch off, Reset and Unload)"),
            ("density.rs", "recorded: the five density stores (patch_code, one byte each, put back by switch off, Reset, Wipe and Unload)"),
            ("cutscene.rs", "Game::set_opening_fast_forward, the call skip.rs makes (recorded there)"),
            ("nospread.rs", "known: no spread call"),
            ("safety.rs", "known: safety calls"),
            ("lab_jiggle.rs", "known: jiggle calls"),
            ("lab_traffic.rs", "known: traffic speed function"),
            ("skip.rs", "recorded: fast-forward opening byte"),
            ("selfcheck.rs", "the check itself (reads only)"),
            ("cursor_filter.rs", "recorded: cursor filter slots and detours; probe"),
            ("input_gate.rs", "known: input gate calls"),
            ("hud.rs", "known: black bars"),
            ("movies.rs", "recorded: Bink import slots"),
            ("engine.rs", "patch_code (used by hud.rs) and the opening byte (used by skip.rs)"),
            ("hooks.rs", "detour_prologue (used by cursor_filter.rs)"),
            ("mouse_menu.rs", "window subclass (the menu's own window procedure, put back by Unload)"),
            ("sys.rs", "test only: readable_tests protects pages it allocated itself, never the game's"),
        ];
        let root = Path::new(env!("CARGO_MANIFEST_DIR"));
        let dirs = [root.join("src"), root.join("../../crates/zrox/src"), root.join("../../crates/zrox-rt/src")];
        let marks = ["virtual_protect)(", "patch_code(", "write_slot(", "set_window_long_ptr(", "set_skip_to_opening(", "set_opening_fast_forward("];
        let mut files = Vec::new();
        for d in &dirs {
            sources(d, &mut files);
        }
        assert!(files.len() > 50, "the sources were found");
        let mut seen = Vec::new();
        for f in files {
            let src = std::fs::read_to_string(&f).unwrap();
            let code = code_of(&src);
            // Definitions are not patches.
            let patches = code.lines().any(|l| {
                let t = l.trim_start();
                !t.starts_with("//") && !t.starts_with("pub fn ") && !t.starts_with("pub unsafe fn ") && marks.iter().any(|m| t.contains(m))
            });
            if !patches {
                continue;
            }
            let name = f.file_name().unwrap().to_string_lossy().into_owned();
            assert!(COVERED.iter().any(|(n, _)| *n == name), "{} writes code or data and has no self-check entry", f.display());
            seen.push(name);
        }
        for (n, _) in COVERED {
            if n != "selfcheck.rs" {
                assert!(seen.iter().any(|s| s == n), "{n} is listed but patches nothing: take it out");
            }
        }
    }
}
