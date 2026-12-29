//! C4STEPS. SPDX-License-Identifier: GPL-3.0-or-later
//! The title's command lists not cut at every change of the draws' group (docs/topics/core3-cpu.md "Fewer, longer lists").
//!
//! `FUN_1450403a0(context, group)` is called by `FUN_140369a50` alone, which then stores the group. Where the next draws are of
//! another group than the last ones, it ends the open barrier batch and closes the command list, so that the draws of a group
//! lie in lists of their own. Nothing else it does depends on it: the caller stores the group itself, and the list after goes
//! on with the same state. Here each list is a list of the host's with its own allocator, its own binds from nothing and its own
//! place in a submission.
//!
//! c4prof4, passes in turn without and with it: list resets and closes 130 to 65 a frame, submissions 8 to 5, draws the same,
//! frames 1.39 +- 0.73 ms shorter over 10 pairs. After Darner's list of replaced functions (GPL-3.0).
//!
//! That run also had `FUN_14532f140` skip its write-back of a video's planes, inside the function (`LARP_TITLE_TUNE`
//! `532f14e=x90e9`). No video plays at the benchmark's spot, so nothing is known of its gain and it is not here. Its entry is
//! not to be written over: `apps/larp` `hooks.rs` `video_planes` detours it to tell of the planes.
//!
//! `LARP_TITLE_LISTS=title` leaves the lists as the title cuts them.

/// The build whose offsets these are (BLAKE3 of the original executable).
const BUILD: &str = "b99f876b74d4a77f03af5f878223b27bd647b5c35a79d5decd9f716504239e93";

/// `FUN_1450403a0`, its first bytes, and what the first of them becomes: `ret`.
const CUT_AT: usize = 0x504_03a0;
/// push rsi; push rdi; sub rsp,0x28; mov eax,[rcx+8]; mov rsi,rcx; cmp eax,edx; sete cl
const FOUND: [u8; 17] = [0x56, 0x57, 0x48, 0x83, 0xec, 0x28, 0x8b, 0x41, 0x08, 0x48, 0x89, 0xce, 0x39, 0xd0, 0x0f, 0x94, 0xc1];
const BECOMES: [u8; 1] = [0xc3];

/// Whether `LARP_TITLE_LISTS` leaves the title as it is; none for a value it does not know.
fn left(asked: Option<&str>) -> Option<bool> {
    match asked.map(str::trim) {
        None | Some("" | "joined") => Some(false),
        Some("title") => Some(true),
        Some(_) => None,
    }
}

/// Puts it in place. Call before the title runs, for the build of the hash given, mapped at `base`.
pub fn install(blake3_hex: &str, base: usize) {
    let asked = std::env::var("LARP_TITLE_LISTS").ok();
    let left = left(asked.as_deref()).unwrap_or_else(|| {
        tracing::warn!("title patch: LARP_TITLE_LISTS={} is not joined or title: taken as joined", asked.unwrap_or_default());
        false
    });
    if left {
        tracing::info!("title patch: LARP_TITLE_LISTS=title: a list for each group of draws, as the title has it");
        return;
    }
    if blake3_hex != BUILD {
        tracing::warn!("title patch: another build of the title: a list for each group of draws, as the title has it");
        return;
    }
    // SAFETY: the offset is of this exact image (its hash), mapped at `base`; the bytes are compared, the function returns
    // nothing and has touched nothing before its first instruction, and no title code runs yet.
    match unsafe { larp_loader::callhook::patch_bytes(base + CUT_AT, &FOUND, &BECOMES) } {
        Ok(()) => tracing::info!("title patch: lists go on over a change of the draws' group (title+{CUT_AT:#x})"),
        Err(e) => tracing::warn!("title patch: a list for each group of draws, as the title has it: {e}"),
    }
}

/// What binds the root arguments of the title's draws (`FUN_140032130(context, mask)`) and all that its dispatches need, on the
/// context's list (`FUN_14248c2a0(context)`) and on its list of the async queue (`FUN_14248c6b0(context)`).
const BINDS: [(&str, usize); 3] = [("draws", 0x3_2130), ("dispatches", 0x248_c2a0), ("async dispatches", 0x248_c6b0)];
/// All three begin so: push r15; push r14; push r13; push r12
const BINDS_ENTRY: [u8; 8] = [0x41, 0x57, 0x41, 0x56, 0x41, 0x55, 0x41, 0x54];
/// C4SECOND: the variables of the pool of materials' constants (`FUN_1400f9f00` takes a block of it).
const MATERIALS: usize = 0x760_e158;
/// The word between a table's address and its handle.
const TABLE_BIAS: usize = 0x75e_73b0;

/// The root arguments at once (cuts `roots` and `compute`): the detours alone; whether they do anything the cuts say. Call before
/// the title runs, for the build of the hash given, mapped at `base`.
pub fn draw_roots(blake3_hex: &str, base: usize) {
    use larp_gpu::titleroots::{self, Functions};
    if blake3_hex != BUILD {
        tracing::warn!("title patch: another build of the title: its draws' and dispatches' root arguments come one by one");
        return;
    }
    // The room for a table, its fill and the barriers kept back: the context's list's, then its async list's.
    let functions = [
        Functions { allocate: base + 0x248_4aa0, fill: base + 0x4d9_efc0, barriers: base + 0x4e3_4010 },
        Functions { allocate: base + 0x248_ca60, fill: base + 0x4ee_c8d0, barriers: base + 0x4da_6190 },
    ];
    titleroots::placed(functions, base + TABLE_BIAS);
    titleroots::materials_at(base + MATERIALS);
    let hooks = [
        (titleroots::draw_roots as *const () as usize, &titleroots::ORIGINAL),
        (titleroots::dispatch_flush as *const () as usize, &titleroots::FLUSHES[0]),
        (titleroots::async_flush as *const () as usize, &titleroots::FLUSHES[1]),
    ];
    for ((what, at), (hook, original)) in BINDS.into_iter().zip(hooks) {
        // SAFETY: the offsets are of this exact image (its hash), mapped at `base`; the entry's bytes are compared, the hook
        // takes the function's arguments, and no title code runs yet.
        match unsafe { larp_loader::detour(base + at, &BINDS_ENTRY, &[], hook, original) } {
            Ok(()) => tracing::debug!("title patch: the {what}' root arguments at title+{at:#x}"),
            Err(e) => {
                tracing::warn!("title patch: the {what}' root arguments at title+{at:#x} not placed: {e}; they come one by one")
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn c4steps_lists_are_joined_unless_asked_otherwise() {
        assert_eq!([None, Some(""), Some("joined"), Some(" title "), Some("2")].map(left), [
            Some(false),
            Some(false),
            Some(false),
            Some(true),
            None
        ]);
    }

    #[test]
    fn c4steps_only_the_functions_own_bytes_are_written_over() {
        // SAFETY: our own memory, as long as what is compared.
        let patch = |code: &mut [u8; 17]| unsafe {
            larp_loader::callhook::patch_bytes(code.as_mut_ptr() as usize, &FOUND, &BECOMES).is_ok()
        };
        let mut code = Box::new(FOUND);
        assert!(patch(&mut code) && code[0] == 0xc3 && code[1..] == FOUND[1..]);
        // (Its bytes are others now: refused, and left as they are.)
        let now = *code;
        assert!(!patch(&mut code) && *code == now);
    }
}
