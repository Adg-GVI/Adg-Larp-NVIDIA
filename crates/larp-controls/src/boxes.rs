//! Boxes as wide as their keys: the title gives every button icon a 64-pixel square, and a key
//! such as SPACE needs more.
//!
//! - **Icons inside a text**: the prompt's icon list call fills an array of box sizes beside the
//!   list ([`widen`], from glyphs.rs' hook on that call).
//! - **Icon elements** (vtable image+0x619d9a0; draw, slot 9, image+0x58c9570; measure, slot 16,
//!   image+0x5c9b9b0) show a token (`~INPUT_...~`, at +0x160) by themselves, as list and bar
//!   prompts do: an icon element, then a text element after it. Their content size (+0x24c) comes
//!   from image+0x1be4230: n icons are `n * 64 + (n - 1) * (gap + 8)` wide whatever they show. Hooked
//!   where that width is stored (image+0x1be4717: `ecx` the gaps, `edx` 64 n, `rsi` the icon list
//!   just filled, at the frame's +0x108): it gets what the icons shown need past 64 each.

use std::collections::HashMap;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

/// Widths (title units of 64 an icon) of the icons that need more than the square, by number.
static WIDTHS: OnceLock<HashMap<u32, f32>> = OnceLock::new();

const MEASURE_AT: usize = 0x1be_4717;
const MEASURE_SITE: [u8; 18] = [
    0x01, 0xd1, // add ecx, edx
    0x41, 0x89, 0x08, // mov [r8], ecx
    0xc7, 0x07, 0x40, 0x00, 0x00, 0x00, // mov dword [rdi], 0x40
    0x48, 0x81, 0xc4, 0xb8, 0x01, 0x00, 0x00, // add rsp, 0x1b8
];
/// The two whole instructions moved for the jump.
const MEASURE_STOLEN: usize = 5;
/// The moved `add ecx, edx; mov [r8], ecx` and the jump back.
static MEASURE_TRAMPOLINE: AtomicUsize = AtomicUsize::new(0);

/// The width of icon `number`, if it needs more than the square.
fn wide(number: u32) -> Option<f32> {
    WIDTHS.get()?.get(&number).copied().filter(|&w| w > 64.0)
}

/// Makes each box of a text's icons as wide as its icon.
///
/// # Safety
/// `list` and `sizes` are the title's icon list (as drawn: our numbers in it) and size array (or 0).
pub unsafe fn widen(list: usize, sizes: usize) {
    if sizes == 0 || list == 0 {
        return;
    }
    let icons = *((list + 0x18) as *const u32);
    let made = *((sizes + 0x30) as *const u32);
    if made != icons || made > 6 {
        return;
    }
    for i in 0..made as usize {
        let Some(w) = wide(*((list + 4 * i) as *const u32)) else { continue };
        let size = (sizes + 8 * i) as *mut f32;
        if *size == 64.0 && *size.add(1) == 64.0 {
            *size = w;
        }
    }
}

/// What the icons drawn for a list of `n64 / 64` need past 64 each (0 for a list that is not that
/// count).
///
/// # Safety
/// `list` is the title's icon list (numbers, their count at +0x18) or 0.
unsafe extern "system" fn measure_extra(list: usize, n64: u32) -> i32 {
    if list == 0 || n64 == 0 || !n64.is_multiple_of(64) || n64 / 64 > 6 {
        return 0;
    }
    let n = (n64 / 64) as usize;
    if *((list + 0x18) as *const u32) != n as u32 {
        return 0;
    }
    let ids = std::slice::from_raw_parts(list as *const u32, n);
    let extra = crate::glyphs::drawn(ids)[..n].iter().filter_map(|&i| wide(i)).map(|w| (w - 64.0).ceil() as i32).sum();
    static TOLD: AtomicBool = AtomicBool::new(false);
    if extra > 0 && !TOLD.swap(true, Ordering::Relaxed) {
        tracing::debug!(?ids, extra, "prompts: an icon element measured as wide as its keys");
    }
    extra
}

/// Jumped to in place of image+0x1be4717 (`ecx` the gaps, `edx` 64 n, `rsi` the list, `r8` where the
/// width goes, `rax` the result; the stack 16-byte aligned there): `ecx += measure_extra(rsi, edx)`,
/// then the moved instructions, which add `edx` and store.
#[unsafe(naked)]
unsafe extern "system" fn measure_entry() {
    std::arch::naked_asm!(
        "push rax",
        "push rcx",
        "push rdx",
        "push r8",
        "mov rcx, rsi",
        "sub rsp, 0x20",
        "call {extra}",
        "add rsp, 0x20",
        "pop r8",
        "pop rdx",
        "pop rcx",
        "add ecx, eax",
        "pop rax",
        "jmp qword ptr [rip + {tramp}]",
        extra = sym measure_extra,
        tramp = sym MEASURE_TRAMPOLINE,
    );
}

/// Takes the library's widths and hooks the measure (before the title runs).
pub unsafe fn install(base: usize, widths: &[(u32, f32)]) {
    let _ = WIDTHS.set(widths.iter().copied().collect());
    let site = base + MEASURE_AT;
    if crate::peek::copy(site, MEASURE_SITE.len()).as_deref() != Some(&MEASURE_SITE) {
        crate::problem("the icon elements' measure is not build 1.0.2.1's: text after a wide key in a list runs into it");
        return;
    }
    // Checked; no branch lands inside the moved bytes (two whole instructions, no relative operand).
    if let Err(why) = larp_loader::detour(site, &MEASURE_SITE[..MEASURE_STOLEN], &[], measure_entry as *const () as usize, &MEASURE_TRAMPOLINE) {
        crate::problem(&format!("the icon elements' measure is not hooked, text after a wide key in a list runs into it: {why}"));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// SPACE and SHIFT; F (1033) fits the square.
    fn widths() {
        let _ = WIDTHS.set(HashMap::from([(1050, 125.0), (1060, 114.5)]));
    }

    fn list_of(numbers: &[u32]) -> [u32; 8] {
        let mut l = [0; 8];
        l[..numbers.len()].copy_from_slice(numbers);
        l[6] = numbers.len() as u32;
        l
    }

    #[test]
    fn wide_keys_get_wide_text_boxes() {
        widths();
        let widened = |numbers: &[u32], made: u32| {
            let list = list_of(numbers);
            let mut sizes = [64.0f32; 14];
            sizes[12] = f32::from_bits(made); // count at +0x30
            // SAFETY: laid out as the title's.
            unsafe { widen(list.as_ptr() as usize, sizes.as_mut_ptr() as usize) };
            [sizes[0], sizes[1], sizes[2], sizes[3]]
        };
        assert_eq!(widened(&[1050, 1033], 2), [125.0, 64.0, 64.0, 64.0]);
        assert_eq!(widened(&[1050, 1033], 1), [64.0; 4], "counts that do not match");
        assert_eq!(widened(&[30, 3030], 2), [64.0; 4], "the pads' icons");
    }

    #[test]
    fn icon_elements_are_measured_as_wide_as_their_keys() {
        widths();
        // SAFETY: lists laid out as the title's.
        let extra = |l: &[u32; 8], n64: u32| unsafe { measure_extra(l.as_ptr() as usize, n64) };
        let (space, f, both) = (list_of(&[1050]), list_of(&[1033]), list_of(&[1050, 1060]));
        assert_eq!(extra(&space, 64), 61);
        assert_eq!(extra(&f, 64), 0);
        assert_eq!(extra(&both, 128), 61 + 51);
        // A count that is not the title's (64 n): left alone.
        assert_eq!((extra(&space, 128), extra(&space, 100)), (0, 0));
        // The hook as the title meets it (its registers, through the entry and the moved
        // instructions).
        MEASURE_TRAMPOLINE.store(measure_tail as *const () as usize, Ordering::Relaxed);
        // SAFETY: the harness enters as the site does.
        let width = |l: &[u32; 8], gaps: u32, n64: u32| unsafe { measure_harness(l.as_ptr() as usize, gaps, n64) };
        assert_eq!(width(&space, 0, 64), 125);
        assert_eq!(width(&f, 0, 64), 64);
        assert_eq!(width(&both, 8, 128), 136 + 61 + 51);
    }

    /// Enters [`measure_entry`] as image+0x1be4717 does: `rsi` the list, `ecx` the gaps, `edx` 64 n,
    /// `rax` the title's result (a mark), the stack 16-byte aligned. Returns what [`measure_tail`]
    /// stores.
    #[unsafe(naked)]
    unsafe extern "system" fn measure_harness(_list: usize, _gaps: u32, _n64: u32) -> u32 {
        std::arch::naked_asm!(
            "push rsi",
            "mov rsi, rcx",
            "mov ecx, edx",
            "mov edx, r8d",
            "mov eax, 0x5a5a",
            "jmp {entry}",
            entry = sym measure_entry,
        );
    }

    /// The moved instructions' stand-in: `add ecx, edx`, then the width out (or -1 if `rax` was not
    /// kept), back to the harness's caller.
    #[unsafe(naked)]
    unsafe extern "system" fn measure_tail() {
        std::arch::naked_asm!(
            "add ecx, edx",
            "cmp eax, 0x5a5a",
            "jne 2f",
            "mov eax, ecx",
            "pop rsi",
            "ret",
            "2:",
            "mov eax, -1",
            "pop rsi",
            "ret",
        );
    }
}
