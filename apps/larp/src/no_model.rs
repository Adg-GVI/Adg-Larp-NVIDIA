//! Two of the title's functions that take a thing's model for granted, and end the game where there is none. C3LIGHT;
//! `docs/topics/smoove-ports.md` "Taken".
//!
//! **Is this model loaded** (title+0x4E68560, five callers, one of them the loop over the things to draw). A handle's low 28
//! bits index a table of four-byte entries. For the handle that means no model (all 28 set) the index becomes 0xFFFFFFFF and
//! the table is read with it all the same, 16 GB past its start: an access violation at title+0x4E68581. The branch taken for
//! that handle alone now answers "not loaded", the title's own answer for a model that has not come yet.
//!
//! **Does this thing match** (title+0x4AAD3A0, a search's filter). It takes the model's record from title+0x4EB3780, which gives
//! nought for a model that is not in its table, and reads through it: an access violation at title+0x4AAD563. With nought it
//! now leaves by its own "no match", as its other filters do.
//!
//! (Both places as LMB-Smoove 1.0.0 names them: `model_check.rs`, of Kelvaroq-Resurrectum 0.4.0, whose stub the first is, and
//! `script_guard.rs`, of VODKA 0.9 and LinkoArts' larp, which answers the second from an exception handler; GPL-3.0-or-later.
//! The title's code read again for both. Theirs has a third, a script's clean-up without its data at title+0x3DE5030: not
//! taken, since what the script needs after it is not known.)
//!
//! `c3light no model:` in the log counts the answers: each would have ended the game. `LARP_NO_MODEL=0` leaves the title's.

use std::sync::atomic::{AtomicU64, Ordering::Relaxed};

const BUILD: &str = "b99f876b74d4a77f03af5f878223b27bd647b5c35a79d5decd9f716504239e93";

/// The first function from its start to its read, its way out, and the branch for no model: `mov eax, 0FFFFFFFFh; jmp` back.
const CHECK: (usize, [u8; 38]) = (
    0x4E6_8560,
    [
        0x56, 0x53, 0x48, 0x83, 0xEC, 0x28, 0x89, 0xC8, 0x89, 0xCE, 0x25, 0xFF, 0xFF, 0xFF, 0x0F, 0x3D, 0xFF, 0xFF, 0xFF, 0x0F, //
        0x74, 0x4B, 0x48, 0x8B, 0x0D, 0x1B, 0x40, 0xD6, 0x05, 0x89, 0xC0, 0xB3, 0x01, 0x66, 0x83, 0x3C, 0x81, 0xFF,
    ],
);
const CHECK_OUT: (usize, [u8; 9]) = (0x4E6_8593, [0x89, 0xD8, 0x48, 0x83, 0xC4, 0x28, 0x5B, 0x5E, 0xC3]);
const NONE: (usize, [u8; 7]) = (0x4E6_85C1, [0xB8, 0xFF, 0xFF, 0xFF, 0xFF, 0xEB, 0xAE]);

/// The second's read and the call after it: `mov rcx, [r14 + 8]; call title+0x4DB6280`; and its "no match".
const SEARCH: (usize, [u8; 9]) = (0x4AA_D563, [0x49, 0x8B, 0x4E, 0x08, 0xE8, 0x14, 0x8D, 0x30, 0x00]);
const SEARCH_CALLS: usize = 0x4DB_6280;
const NO_MATCH: (usize, [u8; 21]) = (
    0x4AA_D5E9,
    [
        0x31, 0xED, 0x89, 0xE8, 0x48, 0x83, 0xC4, 0x78, 0x5B, 0x5D, 0x5F, 0x5E, 0x41, 0x5C, 0x41, 0x5D, 0x41, 0x5E, 0x41, 0x5F, //
        0xC3,
    ],
);

/// Answers given: "not loaded", "no match".
static ANSWERS: [AtomicU64; 2] = [const { AtomicU64::new(0) }; 2];

fn wanted(value: Option<&str>) -> bool {
    !matches!(value.map(|v| v.trim().to_ascii_lowercase()).as_deref(), Some("0" | "off" | "false" | "no"))
}

/// Counts in the number at `count`. Changes rax alone, and the flags.
fn counted(code: &mut Vec<u8>, count: usize) {
    code.extend([0x48, 0xB8]); // mov rax, count
    code.extend((count as u64).to_le_bytes());
    code.extend([0xF0, 0x48, 0xFF, 0x00]); // lock inc qword ptr [rax]
}

/// In place of the first function's branch: "not loaded", by its own way out. (The call that came here is dropped with the
/// function's frame.)
fn not_loaded(count: usize) -> Vec<u8> {
    let mut code = Vec::new();
    counted(&mut code, count);
    code.extend([0x31, 0xC0]); // xor eax, eax
    code.extend([0x48, 0x83, 0xC4, 0x28 + 8]); // add rsp, 30h
    code.extend([0x5B, 0x5E, 0xC3]); // pop rbx; pop rsi; ret
    code
}

/// In place of the second's read and call: both as they were, or with no record on to "no match".
fn read_or_no_match(calls: usize, count: usize) -> Vec<u8> {
    let mut code = vec![0x4D, 0x85, 0xF6, 0x74, 0x10]; // test r14, r14; je none
    code.extend([0x49, 0x8B, 0x4E, 0x08]); // mov rcx, [r14 + 8]
    code.extend([0x48, 0xB8]); // mov rax, calls
    code.extend((calls as u64).to_le_bytes());
    code.extend([0xFF, 0xE0]); // jmp rax: it returns behind the call that came here
    counted(&mut code, count); // none:
    code.extend([0x48, 0x81, 0x04, 0x24]); // add qword ptr [rsp], <from behind that call to "no match">
    code.extend(((NO_MATCH.0 - (SEARCH.0 + 5)) as u32).to_le_bytes());
    code.push(0xC3); // ret
    code
}

/// Changes both places in the image at `base`, if it is the build they are known for. Call before the title runs.
pub fn install(blake3_hex: &str, base: usize) {
    if !wanted(std::env::var("LARP_NO_MODEL").ok().as_deref()) {
        tracing::info!("no model: the title's own reads (LARP_NO_MODEL=0)");
        return;
    }
    // SAFETY: the image of this build is mapped at `base`; each stretch's bytes are read.
    let is = |at: usize, code: &[u8]| unsafe { std::slice::from_raw_parts((base + at) as *const u8, code.len()) } == code;
    let known = is(CHECK.0, &CHECK.1)
        && is(CHECK_OUT.0, &CHECK_OUT.1)
        && is(NONE.0, &NONE.1)
        && is(SEARCH.0, &SEARCH.1)
        && is(NO_MATCH.0, &NO_MATCH.1);
    if !blake3_hex.eq_ignore_ascii_case(BUILD) || !known {
        tracing::warn!("no model: the two places are not known in this build; the title's reads stay");
        return;
    }
    let count = |i: usize| ANSWERS[i].as_ptr() as usize;
    let places: [(usize, &[u8], Vec<u8>); 2] = [
        (NONE.0, &NONE.1, not_loaded(count(0))),
        (SEARCH.0, &SEARCH.1, read_or_no_match(base + SEARCH_CALLS, count(1))),
    ];
    for (at, old, stub) in places {
        // SAFETY: whole instructions of this exact image, compared above, entered only at their first; the stub does what
        // they did where there is a model, and rax holds nothing there that is read later; no title code runs yet.
        if let Err(e) = unsafe { larp_loader::call_stub(base + at, old, &stub) } {
            tracing::warn!("no model: title+{at:#x} not changed: {e}");
        }
    }
    larp_hle::threadset::each_step(line);
    tracing::info!("no model: a thing without one is not loaded and matches nothing, in place of a crash (LARP_NO_MODEL)");
}

/// Every 5 s of play, where there is something new. A warning: whatever made a thing without a model is still to be found.
fn line() {
    static LAST: AtomicU64 = AtomicU64::new(0);
    let [loaded, matched] = ANSWERS.each_ref().map(|n| n.load(Relaxed));
    if LAST.swap(loaded + matched, Relaxed) != loaded + matched {
        tracing::warn!("c3light no model: answered not_loaded={loaded} no_match={matched}, each a crash of the title's without this");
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

    /// A page that runs, with `code` at each offset.
    fn page(code: &[(usize, &[u8])]) -> *mut u8 {
        // SAFETY: a page of our own, written inside its 4096 bytes.
        unsafe {
            let page = VirtualAlloc(std::ptr::null(), 4096, 0x3000, 0x40);
            assert!(!page.is_null());
            for (at, bytes) in code {
                assert!(at + bytes.len() <= 4096);
                std::ptr::copy_nonoverlapping(bytes.as_ptr(), page.add(*at), bytes.len());
            }
            page
        }
    }

    /// `call <to>` at `at`, and nothing over the rest of `len` bytes.
    fn call(at: usize, to: usize, len: usize) -> Vec<u8> {
        let mut code = vec![0x90; len];
        code[0] = 0xE8;
        code[1..5].copy_from_slice(&((to as i64 - (at + 5) as i64) as i32).to_le_bytes());
        code
    }

    #[test]
    fn on_unless_told_off() {
        assert!(wanted(None) && wanted(Some("1")) && !wanted(Some(" Off ")) && !wanted(Some("0")));
    }

    #[test]
    fn the_places_belong_together() {
        // The je for the handle of no model goes to the branch; the branch goes back to the table's load.
        assert_eq!(CHECK.0 + 22 + usize::from(CHECK.1[21]), NONE.0);
        assert_eq!((NONE.0 + 7).wrapping_add_signed(isize::from(NONE.1[6] as i8)), CHECK.0 + 22);
        // The search's call goes where the stub's jump does.
        let to = i32::from_le_bytes(SEARCH.1[5..9].try_into().unwrap());
        assert_eq!((SEARCH.0 + 9).wrapping_add_signed(to as isize), SEARCH_CALLS);
        // A stub has 48 bytes of room (`larp_loader` `SLOT`).
        assert!(not_loaded(0).len() <= 48 && read_or_no_match(0, 0).len() <= 48);
    }

    #[test]
    fn the_handle_of_no_model_is_not_loaded() {
        static COUNT: AtomicU64 = AtomicU64::new(0);
        // The title's own start and way out around the branch, each at its distance from the function's start.
        let (out, none, stub) = (CHECK_OUT.0 - CHECK.0, NONE.0 - CHECK.0, 0x100);
        let start = &CHECK.1[..22];
        let page = page(&[
            (0, start),
            // mov ebx, 1; jmp <way out>: "loaded", for any other handle
            (22, &[0xBB, 1, 0, 0, 0, 0xEB, (out - 29) as u8]),
            (out, &CHECK_OUT.1),
            (none, &call(none, stub, NONE.1.len())),
            (stub, &not_loaded(COUNT.as_ptr() as usize)),
        ]);
        // SAFETY: whole functions in a page of our own.
        let loaded: extern "system" fn(u32) -> u32 = unsafe { std::mem::transmute(page) };
        assert_eq!((loaded(5) & 0xFF, COUNT.load(Relaxed)), (1, 0));
        assert_eq!((loaded(0xFFFF_FFFF) & 0xFF, COUNT.load(Relaxed)), (0, 1));
        assert_eq!((loaded(0x3FFF_FFFF) & 0xFF, COUNT.load(Relaxed)), (0, 2));
        // SAFETY: the page made above.
        unsafe { VirtualFree(page, 0, 0x8000) };
    }

    #[test]
    fn a_search_without_a_record_matches_nothing() {
        static COUNT: AtomicU64 = AtomicU64::new(0);
        extern "system" fn of_the_record(it: u64) -> u64 {
            it + 1
        }
        // push r14; sub rsp, 20h; mov r14, rcx; <the place>; add rsp, 20h; pop r14; ret; and "no match" at its distance.
        let (place, stub) = (9, 0x200);
        let no_match = place + (NO_MATCH.0 - SEARCH.0);
        let page = page(&[
            (0, &[0x41, 0x56, 0x48, 0x83, 0xEC, 0x20, 0x49, 0x89, 0xCE]),
            (place, &call(place, stub, SEARCH.1.len())),
            (place + 9, &[0x48, 0x83, 0xC4, 0x20, 0x41, 0x5E, 0xC3]),
            // xor eax, eax; add rsp, 20h; pop r14; ret
            (no_match, &[0x31, 0xC0, 0x48, 0x83, 0xC4, 0x20, 0x41, 0x5E, 0xC3]),
            (stub, &read_or_no_match(of_the_record as *const () as usize, COUNT.as_ptr() as usize)),
        ]);
        // SAFETY: a whole function in a page of our own.
        let search: extern "system" fn(*const u64) -> u64 = unsafe { std::mem::transmute(page) };
        let record = [7u64, 41];
        assert_eq!((search(record.as_ptr()), COUNT.load(Relaxed)), (42, 0));
        assert_eq!((search(std::ptr::null()), COUNT.load(Relaxed)), (0, 1));
        // SAFETY: the page made above.
        unsafe { VirtualFree(page, 0, 0x8000) };
    }
}
