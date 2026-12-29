//! Windows, windshields and other glass seen with the camera under water. C3LIGHT, from LMB-Smoove 1.0.0;
//! `docs/topics/smoove-ports.md` "Taken".
//!
//! The title draws glass over a copy of the scene behind it. Two passes of plain glass (0x0B, and 0x2B for the mirrored one) get black in place of that
//! copy. With the camera under water glass is drawn once more behind the water, by a caller that says so with the fourth argument, and by then there is a
//! scene to be seen: black behind the glass is what makes it black. The test asks only which pass it is:
//!
//! ```text
//! 89 F0        mov  eax, esi      ; the pass
//! 83 C8 20     or   eax, 20h
//! 83 F8 2B     cmp  eax, 2Bh      ; 0Bh or 2Bh
//! 0F 84 ..     je   <black>
//! ```
//!
//! In its eight bytes one that also asks for the fourth argument to be nought:
//!
//! ```text
//! 8D 46 F5     lea  eax, [rsi - 0Bh]
//! 24 DF        and  al, DFh       ; 0 for 0Bh and 2Bh
//! 40 08 F8     or   al, dil       ; the fourth argument
//! ```
//!
//! (Found in Coroq, `hooks/water_glass.rs`; GPL-3.0. By way of 808squigg's Fidelity on Hustler, `engine/glass.rs`.)
//!
//! `LARP_GLASS_UNDER_WATER=0` leaves the title's.

const BUILD: &str = "b99f876b74d4a77f03af5f878223b27bd647b5c35a79d5decd9f716504239e93";
const TEST: usize = 0x20_5046;
const BLACK: [u8; 8] = [0x89, 0xF0, 0x83, 0xC8, 0x20, 0x83, 0xF8, 0x2B];
const SCENE: [u8; 8] = [0x8D, 0x46, 0xF5, 0x24, 0xDF, 0x40, 0x08, 0xF8];
/// What the new test rests on: the pass is kept in `esi` and the fourth argument in `edi`, and nothing behind the test
/// reads `eax`.
const AROUND: [(usize, &[u8]); 3] = [
    (0x20_4CC0, &[0x89, 0xD6]),
    (0x20_4CD8, &[0x44, 0x89, 0xCF, 0x44, 0x89, 0xC5]),
    (0x20_504E, &[0x0F, 0x84, 0xEA, 0x02, 0x00, 0x00, 0x89, 0xE9, 0x89, 0xFA, 0x41, 0x89, 0xD8]),
];

fn wanted(value: Option<&str>) -> bool {
    !matches!(value.map(|v| v.trim().to_ascii_lowercase()).as_deref(), Some("0" | "off" | "false" | "no"))
}

/// Changes the test in the image at `base`, if it is the build it is known for. Call before the title runs.
pub fn install(blake3_hex: &str, base: usize) {
    if !wanted(std::env::var("LARP_GLASS_UNDER_WATER").ok().as_deref()) {
        tracing::info!("glass: seen from under water as the title has it (LARP_GLASS_UNDER_WATER=0)");
        return;
    }
    // SAFETY: the image of this build is mapped at `base`; each stretch's bytes are read.
    let is = |at: usize, code: &[u8]| unsafe { std::slice::from_raw_parts((base + at) as *const u8, code.len()) } == code;
    if !blake3_hex.eq_ignore_ascii_case(BUILD) || !is(TEST, &BLACK) || !AROUND.iter().all(|(at, code)| is(*at, code)) {
        tracing::warn!("glass: no place known in this build for what is behind it under water; it stays black there");
        return;
    }
    // SAFETY: whole instructions for whole ones of the same length in this exact image, compared above; nothing jumps in
    // between, and no title code runs yet.
    match unsafe { larp_loader::patch(base + TEST, &BLACK, &SCENE) } {
        Ok(()) => tracing::info!("glass: from under water the scene is behind it, not black (LARP_GLASS_UNDER_WATER)"),
        Err(e) => tracing::warn!("glass: what is behind it under water not changed: {e}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn VirtualAlloc(at: *const u8, len: usize, kind: u32, protect: u32) -> *mut u8;
        fn VirtualFree(at: *mut u8, len: usize, kind: u32) -> i32;
    }

    /// Whether `test`, as the processor does it, goes to black for `pass`.
    fn black(test: &[u8; 8], pass: u32, behind_the_water: bool) -> bool {
        // push rsi; push rdi; mov esi, ecx; mov edi, edx; <test>; sete al; movzx eax, al; pop rdi; pop rsi; ret
        let mut code = vec![0x56, 0x57, 0x89, 0xCE, 0x89, 0xD7];
        code.extend(test);
        code.extend([0x0F, 0x94, 0xC0, 0x0F, 0xB6, 0xC0, 0x5F, 0x5E, 0xC3]);
        // SAFETY: a page of our own with whole instructions in it.
        unsafe {
            let page = VirtualAlloc(std::ptr::null(), 4096, 0x3000, 0x40);
            assert!(!page.is_null());
            std::ptr::copy_nonoverlapping(code.as_ptr(), page, code.len());
            let run: extern "system" fn(u32, u32) -> u32 = std::mem::transmute(page);
            // (The title's callers set one byte of the argument.)
            let taken = run(pass, 0xA5A5_A500 | u32::from(behind_the_water));
            VirtualFree(page, 0, 0x8000);
            taken != 0
        }
    }

    #[test]
    fn on_unless_told_off() {
        assert!(wanted(None) && wanted(Some("1")) && !wanted(Some(" Off ")) && !wanted(Some("0")));
    }

    #[test]
    fn only_glass_drawn_again_behind_the_water_has_the_scene() {
        for pass in 0..=0xFF {
            let glass = pass == 0x0B || pass == 0x2B;
            for behind in [false, true] {
                assert_eq!(black(&BLACK, pass, behind), glass, "the title's, {pass:#x}");
                assert_eq!(black(&SCENE, pass, behind), glass && !behind, "ours, {pass:#x} {behind}");
            }
        }
    }
}
