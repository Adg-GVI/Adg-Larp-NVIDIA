//! C3FPV: hooks with the whole register file, before and after the title's function. From
//! Villain-FPV v1.4.0 (`win/hook.rs`, `pengvin-mod`; GPL-3.0-or-later), its allocator and code
//! writing replaced by `larp_loader::callhook`'s, whose own `Regs` has neither rsi nor xmm0, and its
//! function hooks put into the row the add-ons share (`larp_loader::chain`).

use std::cell::RefCell;
use std::sync::atomic::{AtomicUsize, Ordering};

use larp_loader::{DetourError, callhook, chain};

/// Who we are in that row: the add-on's folder.
pub const WHO: &str = "first-person";

/// The registers on the title's stack (`0x190` bytes). `rsp` is the title's on entry: `[rsp]` is
/// the return address, `[rsp + 0x28]` the fifth argument.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct RegsEx {
    pub xmm: [[u8; 16]; 16],
    pub rsp: u64,
    pub r15: u64,
    pub r14: u64,
    pub r13: u64,
    pub r12: u64,
    pub rbp: u64,
    pub rdi: u64,
    pub rsi: u64,
    pub rbx: u64,
    pub r11: u64,
    pub r10: u64,
    pub r9: u64,
    pub r8: u64,
    pub rdx: u64,
    pub rcx: u64,
    pub rax: u64,
    pub flags: u64,
    pub ret: u64,
}

pub type CallbackEx = unsafe extern "win64" fn(*mut RegsEx);

thread_local! {
    static RETURNS: RefCell<Vec<u64>> = const { RefCell::new(Vec::new()) };
}

unsafe extern "win64" fn push_ret(ret: u64) {
    RETURNS.with(|s| s.borrow_mut().push(ret));
}

unsafe extern "win64" fn pop_ret() -> u64 {
    RETURNS.with(|s| s.borrow_mut().pop().unwrap_or(0))
}

/// Saves everything as [`RegsEx`]; on entry `[rsp]` is its `ret`.
fn save(c: &mut Vec<u8>) {
    c.extend([0x9C, 0x50, 0x51, 0x52]); // pushfq; push rax, rcx, rdx
    c.extend([0x41, 0x50, 0x41, 0x51, 0x41, 0x52, 0x41, 0x53]); // push r8..r11
    c.extend([0x53, 0x56, 0x57, 0x55]); // push rbx, rsi, rdi, rbp
    c.extend([0x41, 0x54, 0x41, 0x55, 0x41, 0x56, 0x41, 0x57]); // push r12..r15
    c.extend([0x48, 0x8D, 0x84, 0x24, 0x80, 0, 0, 0]); // lea rax, [rsp+0x80]
    c.push(0x50); // push rax
    c.extend([0x48, 0x81, 0xEC, 0, 1, 0, 0]); // sub rsp, 0x100
    xmms(c, 0x7F);
}

/// Puts everything back; `rsp` ends at `ret`.
fn restore(c: &mut Vec<u8>) {
    xmms(c, 0x6F);
    c.extend([0x48, 0x81, 0xC4, 8, 1, 0, 0]); // add rsp, 0x108
    c.extend([0x41, 0x5F, 0x41, 0x5E, 0x41, 0x5D, 0x41, 0x5C]); // pop r15..r12
    c.extend([0x5D, 0x5F, 0x5E, 0x5B]); // pop rbp, rdi, rsi, rbx
    c.extend([0x41, 0x5B, 0x41, 0x5A, 0x41, 0x59, 0x41, 0x58]); // pop r11..r8
    c.extend([0x5A, 0x59, 0x58, 0x9D]); // pop rdx, rcx, rax; popfq
}

/// `movdqu` of xmm0..15 to (0x7F) or from (0x6F) `[rsp + 16 i]`.
fn xmms(c: &mut Vec<u8>, op: u8) {
    for i in 0..16u8 {
        c.push(0xF3);
        if i >= 8 {
            c.push(0x44);
        }
        c.extend([0x0F, op, 0x84 | (i & 7) << 3, 0x24]);
        c.extend((u32::from(i) * 16).to_le_bytes());
    }
}

fn call(c: &mut Vec<u8>, target: usize) {
    c.extend([0x48, 0x83, 0xEC, 0x20, 0x48, 0xB8]); // sub rsp, 0x20; mov rax, target
    c.extend((target as u64).to_le_bytes());
    c.extend([0xFF, 0xD0, 0x48, 0x83, 0xC4, 0x20]); // call rax; add rsp, 0x20
}

const RET_AT: [u8; 6] = [0x84, 0x24, 0x88, 1, 0, 0];

/// What a function returns to when it has an `after`: runs it with the registers as the function
/// left them, and goes to the real return address.
fn after_code(after: CallbackEx) -> Vec<u8> {
    let mut c = vec![0x48, 0x83, 0xEC, 0x08]; // sub rsp, 8: the return address's place
    save(&mut c);
    call(&mut c, pop_ret as *const () as usize);
    c.extend([0x48, 0x89]);
    c.extend(RET_AT); // mov [rsp+0x188], rax
    c.extend([0x48, 0x89, 0xE1]); // mov rcx, rsp
    call(&mut c, after as usize);
    restore(&mut c);
    c.push(0xC3);
    c
}

/// Runs `before`, arranges for `after` (the address of [`after_code`]) and jumps to `resume`, the
/// code's last 8 bytes.
fn thunk(before: Option<CallbackEx>, after: Option<usize>, resume: usize) -> Vec<u8> {
    let mut c = Vec::with_capacity(512);
    save(&mut c);
    if let Some(before) = before {
        c.extend([0x48, 0x89, 0xE1]);
        call(&mut c, before as usize);
    }
    if let Some(after) = after {
        c.extend([0x48, 0x8B, 0x8C, 0x24, 0x88, 1, 0, 0]); // mov rcx, [rsp+0x188]
        call(&mut c, push_ret as *const () as usize);
        c.extend([0x48, 0xB8]);
        c.extend((after as u64).to_le_bytes());
        c.extend([0x48, 0x89]);
        c.extend(RET_AT);
    }
    restore(&mut c);
    c.extend([0xFF, 0x25, 0, 0, 0, 0]);
    c.extend((resume as u64).to_le_bytes());
    c
}

/// Puts the hooks in; each refuses, and changes nothing, where the title's bytes differ.
#[derive(Default)]
pub struct Install;

impl Install {
    /// Hooks the function at `entry`, whose first bytes are `prologue`.
    ///
    /// # Safety
    /// `prologue` is 5 bytes or more of whole, position independent instructions of mapped title
    /// code that no thread runs yet and nothing jumps into.
    pub unsafe fn entry_ex(&mut self, entry: usize, prologue: &[u8], before: Option<CallbackEx>, after: Option<CallbackEx>) -> bool {
        let next = AtomicUsize::new(0);
        let put = (|| -> Result<(), String> {
            let text = |e: anyhow::Error| e.to_string();
            let after = after.map(|a| callhook::place(entry, &after_code(a))).transpose().map_err(text)?;
            let code = thunk(before, after, 0);
            let at = callhook::place(entry, &code).map_err(text)?;
            // SAFETY: mapped title code, by contract; the thunk leaves every register as it was.
            match unsafe { chain::attach(entry, prologue, &[], at, &next, WHO) } {
                // (Not a fault of ours: the caller says which part is missing.)
                Err(DetourError::OtherCode(_)) => return Err(String::new()),
                other => other.map_err(|e| e.to_string())?,
            }
            // What the thunk jumps on to is known only now.
            // SAFETY: our own page, which no code runs yet.
            unsafe { callhook::write_code(at + code.len() - 8, &(next.load(Ordering::Acquire) as u64).to_le_bytes()) }.map_err(text)
        })();
        if let Err(e) = put.as_ref()
            && !e.is_empty()
        {
            crate::problem(&format!("hook at {entry:#x}: {e}"));
        }
        put.is_ok()
    }

    /// Hooks the `call target` at `site`.
    ///
    /// # Safety
    /// `site` is mapped title code that no thread runs yet.
    pub unsafe fn call_ex(&mut self, site: usize, target: usize, before: Option<CallbackEx>, after: Option<CallbackEx>) -> bool {
        // SAFETY: mapped title code, by contract.
        let found = unsafe { std::slice::from_raw_parts(site as *const u8, 5) };
        if !callhook::is_call_to(found, site, target) {
            return false;
        }
        let written = (|| {
            let after = after.map(|a| callhook::place(site, &after_code(a))).transpose()?;
            let at = callhook::place(site, &thunk(before, after, target))?;
            let mut call = vec![0xE8];
            call.extend(callhook::rel32(site + 5, at)?);
            // SAFETY: the call just compared; no title code runs yet.
            unsafe { callhook::write_code(site, &call) }
        })();
        if let Err(e) = &written {
            crate::problem(&format!("hook at {site:#x}: {e}"));
        }
        written.is_ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::mem::offset_of;

    #[test]
    fn the_registers_lie_where_the_thunk_saves_them() {
        assert_eq!(size_of::<RegsEx>(), 0x190);
        assert_eq!(offset_of!(RegsEx, rsp), 0x100);
        assert_eq!(offset_of!(RegsEx, rsi), 0x138);
        assert_eq!(offset_of!(RegsEx, rcx), 0x170);
        assert_eq!(offset_of!(RegsEx, ret), 0x188);
    }

    unsafe extern "win64" fn doubles_the_argument(regs: *mut RegsEx) {
        // SAFETY: the thunk's registers.
        unsafe { (*regs).rcx *= 2 };
    }

    unsafe extern "win64" fn adds_one_to_the_result(regs: *mut RegsEx) {
        // SAFETY: as above.
        unsafe { (*regs).rax += 1 };
    }

    /// `lea rax, [rcx+rcx*2]` behind an entry hook, and the same behind a call hook: before changes
    /// the argument, after the result, and it returns to its caller.
    #[test]
    fn before_and_after_run_around_a_function() {
        // mov rax, rcx; add rax, rax; add rax, rcx; ret
        let triple = [0x48, 0x89, 0xC8, 0x48, 0x01, 0xC0, 0x48, 0x01, 0xC8, 0xC3];
        let anchor = triple.as_ptr() as usize;
        let body = callhook::place(anchor, &triple).unwrap();
        // sub rsp, 0x28; call body; add rsp, 0x28; ret
        let mut caller = vec![0x48, 0x83, 0xEC, 0x28, 0xE8];
        caller.extend([0; 4]);
        caller.extend([0x48, 0x83, 0xC4, 0x28, 0xC3]);
        let outer = callhook::place(body, &caller).unwrap();
        let rel = callhook::rel32(outer + 9, body).unwrap();
        // SAFETY: code of ours on pages of ours, run on this thread only.
        unsafe {
            callhook::write_code(outer + 5, &rel).unwrap();
            let run: unsafe extern "win64" fn(u64) -> u64 = std::mem::transmute(outer);
            assert_eq!(run(5), 15);
            assert!(!Install.entry_ex(body, &[0x90; 6], None, None), "other bytes are refused");
            assert!(Install.entry_ex(body, &triple[..6], Some(doubles_the_argument), Some(adds_one_to_the_result)));
            assert_eq!(run(5), 31);
            assert!(Install.call_ex(outer + 4, body, Some(doubles_the_argument), Some(adds_one_to_the_result)));
            assert_eq!(run(5), 62);
        }
        RETURNS.with(|s| assert!(s.borrow().is_empty()));
    }
}
