//! Our hooks in the title's code, through larp's detours
//! (`larp_loader::detour`): the function's first whole instructions become
//! a jump to the hook, which calls on through the copy of them. Each site's
//! bytes are checked first (more of them than are moved, as our hooks were
//! written), so another build is left alone.

use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

/// Hooks `func`, whose first bytes must be `head`: the first `stolen` (at
/// least 5, whole instructions, no relative operand) are moved. The hook is
/// `target`; with `index`, a stub of ours sets `eax` to it first, so that
/// one common target tells many hooks apart. Returns the address that runs
/// the original.
///
/// # Safety
/// `func` is code nothing runs while this writes it.
pub(crate) unsafe fn detour_indexed(
    func: usize,
    head: &[u8],
    stolen: usize,
    target: usize,
    index: Option<u32>,
) -> Result<usize, &'static str> {
    assert!(stolen >= 5 && stolen <= head.len());
    // SAFETY: the caller's code, readable.
    let now = unsafe { std::slice::from_raw_parts(func as *const u8, head.len()) };
    if now != head {
        return Err("not the bytes of 1.0.2.1");
    }
    let hook = match index {
        Some(i) => index_stub(i, target).ok_or("no page for the hook's stub")?,
        None => target,
    };
    let original = AtomicUsize::new(0);
    // SAFETY: checked above; the moved bytes are pushes and a `sub`, which
    // run the same anywhere; nothing runs them now (the caller's contract).
    match unsafe { larp_loader::detour(func, &head[..stolen], &[], hook, &original) } {
        Ok(()) => Ok(original.load(Ordering::Acquire)),
        Err(e) => {
            tracing::warn!(func = format_args!("{func:#x}"), error = %e, "input hooks: larp's detour refused a site");
            Err("larp's detour refused the site")
        }
    }
}

/// A stub of ours: `mov eax, index; jmp [rip+0]; target` (19 bytes), in an
/// executable page kept for them.
fn index_stub(index: u32, target: usize) -> Option<usize> {
    use windows_sys::Win32::System::Diagnostics::Debug::FlushInstructionCache;
    use windows_sys::Win32::System::Memory::{MEM_COMMIT, MEM_RESERVE, PAGE_EXECUTE_READWRITE, VirtualAlloc};
    use windows_sys::Win32::System::Threading::GetCurrentProcess;
    const SLOT: usize = 32;
    const PAGE: usize = 0x1000;
    static STUBS: Mutex<(usize, usize)> = Mutex::new((0, PAGE));
    let mut stubs = STUBS.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    if stubs.1 + SLOT > PAGE {
        // SAFETY: fresh memory of ours, or null.
        let page = unsafe { VirtualAlloc(std::ptr::null(), PAGE, MEM_RESERVE | MEM_COMMIT, PAGE_EXECUTE_READWRITE) } as usize;
        if page == 0 {
            return None;
        }
        *stubs = (page, 0);
    }
    let at = stubs.0 + stubs.1;
    stubs.1 += SLOT;
    let mut code = [0xCCu8; SLOT];
    code[0] = 0xB8;
    code[1..5].copy_from_slice(&index.to_le_bytes());
    code[5..11].copy_from_slice(&[0xFF, 0x25, 0, 0, 0, 0]);
    code[11..19].copy_from_slice(&(target as u64).to_le_bytes());
    // SAFETY: our own page, this slot unused until now.
    unsafe {
        std::ptr::copy_nonoverlapping(code.as_ptr(), at as *mut u8, SLOT);
        FlushInstructionCache(GetCurrentProcess(), at as *const _, SLOT);
    }
    Some(at)
}
