//! Checked redirects in the title's code: a `call rel32` / `jmp rel32` pointed at our function
//! instead. Every site is compared with its stock branch before anything is written; if one
//! differs, none of its group is written.
//!
//! A 32-bit displacement reaches 2 GB. Our code may lie farther from the title's image, so a
//! branch that can't reach goes through a 14-byte jump written into padding between two of the
//! title's functions ([`reach`]).

use std::ffi::c_void;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

use windows_sys::Win32::System::Diagnostics::Debug::FlushInstructionCache;
use windows_sys::Win32::System::Memory::{PAGE_EXECUTE_READWRITE, VirtualProtect};
use windows_sys::Win32::System::Threading::GetCurrentProcess;

/// The addresses in the log are the title's preferred ones.
const PREFERRED: u64 = 0x1_4000_0000;

static BASE: AtomicUsize = AtomicUsize::new(0);

/// Set once, before any hook goes in.
pub fn set_game_base(base: usize) -> bool {
    BASE.compare_exchange(0, base, Ordering::AcqRel, Ordering::Acquire).is_ok()
}

/// Where the title's image is mapped (0 before the start).
pub fn game_base() -> usize {
    BASE.load(Ordering::Relaxed)
}

/// The mapped image's size (its header's SizeOfImage).
pub fn game_size() -> usize {
    let base = game_base();
    if base == 0 {
        return 0;
    }
    // SAFETY: the mapped image's PE header.
    unsafe {
        let nt = base + ((base + 0x3C) as *const u32).read_unaligned() as usize;
        ((nt + 0x18 + 56) as *const u32).read_unaligned() as usize
    }
}

/// A `call rel32` at `call_rva` that calls `original_rva`, to call `replacement` instead.
#[derive(Clone, Copy)]
pub struct CallSite {
    pub call_rva: u32,
    pub original_rva: u32,
    pub replacement: *const c_void,
}

/// A tail `jmp rel32` at `jump_rva` to `original_rva`, to jump to `replacement` instead.
#[derive(Clone, Copy)]
pub struct TailJumpSite {
    pub jump_rva: u32,
    pub original_rva: u32,
    pub replacement: *const c_void,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum HookStatus {
    Installed,
    /// Every site already branches to its replacement (nothing written).
    AlreadyPatched,
}

/// Where a jump stub of [`reach`] at `at` goes (`jmp [rip+0]; dq to`), if it is one.
unsafe fn stub_to(at: usize) -> Option<usize> {
    let p = at as *const u8;
    (p.read() == 0xFF && p.add(1).read() == 0x25 && ((at + 2) as *const u32).read_unaligned() == 0)
        .then(|| ((at + 6) as *const u64).read_unaligned() as usize)
}

/// The target of the `opcode rel32` at `at`, if the opcode matches.
unsafe fn branch_target(at: usize, opcode: u8) -> Option<usize> {
    if (at as *const u8).read() != opcode {
        return None;
    }
    let rel = ((at + 1) as *const i32).read_unaligned();
    Some((at as i64 + 5 + i64::from(rel)) as usize)
}

/// Writes `bytes` at `at` in the title's image (made writable for it) and flushes it: code, or a
/// read-only table such as a vtable slot.
///
/// # Safety
/// `at..at + bytes.len()` is in the mapped image, and nothing runs through it half-written.
pub unsafe fn write(at: usize, bytes: &[u8]) -> bool {
    let mut old = 0u32;
    if VirtualProtect(at as *const c_void, bytes.len(), PAGE_EXECUTE_READWRITE, &mut old) == 0 {
        return false;
    }
    std::ptr::copy_nonoverlapping(bytes.as_ptr(), at as *mut u8, bytes.len());
    let mut unused = 0u32;
    VirtualProtect(at as *const c_void, bytes.len(), old, &mut unused);
    FlushInstructionCache(GetCurrentProcess(), at as *const c_void, bytes.len());
    true
}

/// Writes `opcode rel32` at `at` branching to `to`.
unsafe fn write_branch(at: usize, to: usize, opcode: u8) -> bool {
    let Ok(rel) = i32::try_from(to as i64 - (at as i64 + 5)) else { return false };
    let mut bytes = [opcode, 0, 0, 0, 0];
    bytes[1..].copy_from_slice(&rel.to_le_bytes());
    write(at, &bytes)
}

/// The jump stubs written so far, (target, stub), and the function-table entry the search for
/// padding goes on from.
static STUBS: Mutex<(Vec<(usize, usize)>, usize)> = Mutex::new((Vec::new(), 0));

/// An address a `call` / `jmp rel32` at `at` (in the image at `base`) can use to reach `to`:
/// `to` itself when it's within 2 GB, else a stub in padding of the title's code, one per target.
/// None if no padding is left or it can't be written.
///
/// Padding is found with the title's function table (the exception directory): the bytes from one
/// function's end to the next one's start, all `int3`, never run. A run of `0xCC` found by looking
/// alone can begin with an instruction's last byte (`jmp short` back 0x34 is `EB CC`); the table
/// says where each function ends.
unsafe fn reach(base: usize, at: usize, to: usize) -> Option<usize> {
    if i32::try_from(to as i64 - (at as i64 + 5)).is_ok() {
        return Some(to);
    }
    let mut stubs = STUBS.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    if let Some(&(_, stub)) = stubs.0.iter().find(|&&(t, _)| t == to) {
        return Some(stub);
    }
    let (table, count) = function_table(base)?;
    let entry = |i: usize| {
        let e = table + 12 * i;
        ((e as *const u32).read_unaligned() as usize, ((e + 4) as *const u32).read_unaligned() as usize)
    };
    let mut i = stubs.1;
    let stub = loop {
        if i + 1 >= count {
            return None;
        }
        let (_, end) = entry(i);
        let (next, _) = entry(i + 1);
        i += 1;
        if next >= end + 14 && std::slice::from_raw_parts((base + end) as *const u8, next - end).iter().all(|&b| b == 0xCC) {
            break base + end;
        }
    };
    stubs.1 = i;
    let mut bytes = [0xCCu8; 14];
    bytes[..6].copy_from_slice(&[0xFF, 0x25, 0, 0, 0, 0]);
    bytes[6..].copy_from_slice(&(to as u64).to_le_bytes());
    if !write(stub, &bytes) {
        return None;
    }
    stubs.0.push((to, stub));
    Some(stub)
}

/// The title's function table (exception directory: 12-byte entries of begin, end, unwind RVAs,
/// sorted by begin), from the mapped headers: its address and entry count.
unsafe fn function_table(base: usize) -> Option<(usize, usize)> {
    let nt = base + ((base + 0x3C) as *const u32).read_unaligned() as usize;
    let dir = nt + 0x18 + 112 + 8 * 3;
    let rva = (dir as *const u32).read_unaligned() as usize;
    let size = ((dir + 4) as *const u32).read_unaligned() as usize;
    (rva != 0 && size >= 24).then_some((base + rva, size / 12))
}

/// Redirects every call and jump site, or none: each is checked first.
///
/// # Safety
/// `base..base + size` is the mapped supported image; the replacements have the signatures of
/// the functions they stand in for.
pub unsafe fn redirect_with_tail_jumps(base: usize, size: usize, calls: &[CallSite], jumps: &[TailJumpSite]) -> Result<HookStatus, String> {
    let sites = calls
        .iter()
        .map(|c| (c.call_rva, c.original_rva, c.replacement as usize, 0xE8u8))
        .chain(jumps.iter().map(|j| (j.jump_rva, j.original_rva, j.replacement as usize, 0xE9u8)));
    let mut todo = Vec::new();
    let mut already = 0;
    for (site, original, to, op) in sites {
        let name = PREFERRED + u64::from(site);
        if site as usize + 5 > size {
            return Err(format!("site {name:#x} outside the image"));
        }
        let at = base + site as usize;
        match branch_target(at, op) {
            Some(t) if t == base + original as usize => {
                let Some(through) = reach(base, at, to) else {
                    return Err(format!("no jump stub could be placed for {name:#x}"));
                };
                todo.push((at, through, op));
            }
            Some(t) if t == to || (t.wrapping_sub(base) < size && stub_to(t) == Some(to)) => already += 1,
            _ => {
                return Err(format!(
                    "site {name:#x} is not the stock {} to {:#x}",
                    if op == 0xE8 { "call" } else { "jmp" },
                    PREFERRED + u64::from(original)
                ));
            }
        }
    }
    if todo.is_empty() && already > 0 {
        return Ok(HookStatus::AlreadyPatched);
    }
    for (at, to, op) in todo {
        if !write_branch(at, to, op) {
            return Err(format!("could not write the branch at {at:#x}"));
        }
    }
    Ok(HookStatus::Installed)
}

/// Points the `call` at `site` (to the title's `target`) at `to`; says so if it can't (`what` is
/// left as the title has it).
///
/// # Safety
/// As [`redirect_with_tail_jumps`].
pub unsafe fn redirect(base: usize, site: u32, target: u32, to: usize, what: &str) -> bool {
    let site = CallSite { call_rva: site, original_rva: target, replacement: to as *const c_void };
    match redirect_with_tail_jumps(base, game_size(), &[site], &[]) {
        Ok(_) => true,
        Err(why) => {
            crate::problem(&format!("not hooked: {what}: {why}"));
            false
        }
    }
}

/// Points the vtable slot at `slot` at `to` if it holds the title's function at `from`.
///
/// # Safety
/// `base` is the mapped supported image; `to` has that function's signature.
pub unsafe fn swap_slot(base: usize, slot: u32, from: u32, to: usize, what: &str) -> bool {
    let at = base + slot as usize;
    let ok = (at as *const usize).read_volatile() == base + from as usize && write(at, &to.to_le_bytes());
    if !ok {
        crate::problem(&format!("not hooked: {what}: slot {:#x} does not hold the stock function", PREFERRED + u64::from(slot)));
    }
    ok
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A little image: headers with a function table, two functions with padding between them, a
    /// call in the first one to the second.
    fn image() -> Vec<u8> {
        let mut m = vec![0u8; 0x3000];
        let put = |m: &mut Vec<u8>, at: usize, b: &[u8]| m[at..at + b.len()].copy_from_slice(b);
        put(&mut m, 0x3C, &0x80u32.to_le_bytes());
        let dir = 0x80 + 0x18 + 112 + 24;
        put(&mut m, dir, &0x2000u32.to_le_bytes());
        put(&mut m, dir + 4, &24u32.to_le_bytes());
        for (i, (from, to)) in [(0x1000u32, 0x1020u32), (0x1040, 0x1060)].into_iter().enumerate() {
            put(&mut m, 0x2000 + 12 * i, &from.to_le_bytes());
            put(&mut m, 0x2004 + 12 * i, &to.to_le_bytes());
        }
        m[0x1020..0x1040].fill(0xCC);
        put(&mut m, 0x1008, &[0xE8]);
        put(&mut m, 0x1009, &(0x1040i32 - 0x100D).to_le_bytes());
        m
    }

    #[test]
    fn a_call_is_redirected_once_and_only_when_stock() {
        let m = image();
        let (base, size) = (m.as_ptr() as usize, m.len());
        // Far away, so it needs a stub.
        let far = base.wrapping_add(0x10_0000_0000);
        let site = CallSite { call_rva: 0x1008, original_rva: 0x1040, replacement: far as *const c_void };
        // SAFETY: our own buffer laid out as an image; nothing of it is run.
        unsafe {
            assert_eq!(redirect_with_tail_jumps(base, size, &[site], &[]), Ok(HookStatus::Installed));
            let t = branch_target(base + 0x1008, 0xE8).unwrap();
            assert_eq!(t, base + 0x1020, "through the padding");
            assert_eq!(stub_to(t), Some(far));
            assert_eq!(redirect_with_tail_jumps(base, size, &[site], &[]), Ok(HookStatus::AlreadyPatched));
            let other = CallSite { original_rva: 0x1050, replacement: (far + 16) as *const c_void, ..site };
            assert!(redirect_with_tail_jumps(base, size, &[other], &[]).is_err());
        }
    }
}
