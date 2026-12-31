//! C3EHOOK: the camera's whole turn between two pictures in the title's motion data (docs/topics/enginehook-ports.md "The camera's whole
//! turn").
//!
//! For its motion vectors the title keeps the camera as it was at the last picture (title+0x874e80, the view's +0x830). Where the
//! camera turned faster than 220 degrees a second since then (title+0x92c7668, times the frame's time at title+0xa958364), it puts
//! a camera in its place that turned just so far: at 27 pictures a second 8.1 degrees. Every motion vector of that picture is then
//! too short. Motion blur looks better for it; whatever looks a pixel up in the last picture (DLSS, Ray Reconstruction, frame
//! generation) looks in the wrong place.
//!
//! With the cut `fullturn` the camera is the last picture's own, however far it turned. Where the title knows of a new view it takes
//! none at all, before it comes here (bit 3 at the view's +0x8a0).
//!
//! Found by EngineHook 3.2 (`fix_fast_turns`, GPL-3.0-or-later); the title's code read again for it.
//!
//! `c3ehook turns:` counts the pictures with a turn past the limit, with the cut on and off.

use std::sync::atomic::{AtomicU64, Ordering::Relaxed};

use larp_gpu::sixty::{CUT_FULLTURN, cut_byte};
use larp_gpu::threadset::{Held, each_step};

/// The build whose places these are (its BLAKE3).
const BUILD: &str = "b99f876b74d4a77f03af5f878223b27bd647b5c35a79d5decd9f716504239e93";

/// `vucomiss xmm11, xmm12`, the turn against its limit, both in degrees; `ja` to where the shorter turn is made.
const COMPARED: usize = 0x87_52CF;
const COMPARED_BYTES: [u8; 5] = [0xC4, 0x41, 0x78, 0x2E, 0xDC];
const LIMIT: usize = 0x87_52D4;
const LIMIT_BYTES: [u8; 6] = [0x0F, 0x87, 0x26, 0x03, 0, 0];
const SHORTER: usize = 0x87_5600;

static OVER: AtomicU64 = AtomicU64::new(0);
static HELD: Held = Held::new();

/// In place of the `ja`: past the limit counted, and on to the shorter turn unless `mask` is set in the byte at `on`.
fn past_the_limit(count: usize, on: usize, mask: u8, by: usize) -> Vec<u8> {
    let mut code = vec![0x76, 40, 0x50]; // jna <ret>; push rax
    code.extend([0x48, 0xB8]); // mov rax, count
    code.extend((count as u64).to_le_bytes());
    code.extend([0xF0, 0x48, 0xFF, 0x00]); // lock inc qword [rax]
    code.extend([0x48, 0xB8]); // mov rax, on
    code.extend((on as u64).to_le_bytes());
    code.extend([0xF6, 0x00, mask, 0x58, 0x75, 9]); // test byte [rax], mask; pop rax; jnz <ret>
    code.extend([0x48, 0x81, 0x04, 0x24]); // add qword [rsp], by
    code.extend(i32::try_from(by as isize).expect("within the title's image").to_le_bytes());
    code.extend([0xC3, 0xC3]);
    code
}

/// # Safety
/// `base` is the mapped title image, and no title code runs yet.
pub unsafe fn install(hash: &str, base: usize) {
    if !hash.eq_ignore_ascii_case(BUILD) {
        return;
    }
    let (on, mask) = cut_byte(CUT_FULLTURN);
    let stub = past_the_limit(OVER.as_ptr() as usize, on, mask, SHORTER - (LIMIT + 5));
    // SAFETY: the image of this build is mapped at `base`; whole instructions, compared before the write, entered at their first
    // alone; the stub keeps every register, and nothing reads the flags after it.
    let placed = unsafe {
        if std::slice::from_raw_parts((base + COMPARED) as *const u8, COMPARED_BYTES.len()) == COMPARED_BYTES {
            larp_loader::call_stub(base + LIMIT, &LIMIT_BYTES, &stub)
        } else {
            Err(larp_loader::DetourError::OtherCode(base + COMPARED))
        }
    };
    match placed {
        Ok(()) => each_step(line),
        Err(e) => tracing::warn!("the camera's turns: not placed: {e}; the title's limit stays"),
    }
}

/// Every 5 s of play, where the camera turned so fast.
fn line() {
    let state = HELD.over(CUT_FULLTURN);
    let over = OVER.swap(0, Relaxed);
    if over > 0 {
        tracing::info!("c3ehook turns: past_limit={over} whole={state}");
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

    #[test]
    fn the_branch_goes_to_the_shorter_turn() {
        assert_eq!(COMPARED + COMPARED_BYTES.len(), LIMIT);
        let by = i32::from_le_bytes(LIMIT_BYTES[2..].try_into().unwrap());
        assert_eq!((LIMIT + 6).wrapping_add_signed(by as isize), SHORTER);
        // A stub has 48 bytes of room (`larp_loader` `SLOT`).
        assert_eq!(past_the_limit(0, 0, 1, 0).len(), 43);
    }

    #[test]
    fn past_the_limit_the_cut_decides() {
        static COUNT: AtomicU64 = AtomicU64::new(0);
        static STATE: AtomicU64 = AtomicU64::new(0);
        let on = STATE.as_ptr() as usize + 1;
        // vucomiss xmm0, xmm1; call <stub>; nop; mov eax, 1; ret; and at 40h: mov eax, 2; ret.
        let mut code = vec![0xCC; 0x100];
        code[..10].copy_from_slice(&[0xC5, 0xF8, 0x2E, 0xC1, 0xE8, 0x77, 0, 0, 0, 0x90]);
        code[10..16].copy_from_slice(&[0xB8, 1, 0, 0, 0, 0xC3]);
        code[0x40..0x46].copy_from_slice(&[0xB8, 2, 0, 0, 0, 0xC3]);
        let stub = past_the_limit(COUNT.as_ptr() as usize, on, 0x02, 0x40 - 9);
        code[0x80..0x80 + stub.len()].copy_from_slice(&stub);
        // SAFETY: a page of our own that holds the whole function, freed after its last call.
        unsafe {
            let page = VirtualAlloc(std::ptr::null(), 4096, 0x3000, 0x40);
            assert!(!page.is_null());
            std::ptr::copy_nonoverlapping(code.as_ptr(), page, code.len());
            let turn: extern "system" fn(f32, f32) -> u32 = std::mem::transmute(page);
            assert_eq!([turn(8.0, 8.1), turn(8.1, 8.1), turn(f32::NAN, 8.1)], [1; 3]);
            assert_eq!((turn(9.0, 8.1), COUNT.load(Relaxed)), (2, 1));
            STATE.store(0xFD00, Relaxed);
            assert_eq!((turn(9.0, 8.1), COUNT.load(Relaxed)), (2, 2));
            STATE.store(0x0200, Relaxed);
            assert_eq!((turn(9.0, 8.1), COUNT.load(Relaxed)), (1, 3));
            VirtualFree(page, 0, 0x8000);
        }
    }
}
