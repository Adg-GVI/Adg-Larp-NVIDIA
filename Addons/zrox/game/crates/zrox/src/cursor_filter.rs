//! The runtime's own mouse calls while the menu has the cursor.
//!
//! The runtime that hosts the game (the ones seen so far) has a mouse look: it puts the cursor back in
//! the middle of the window (`SetCursorPos`) and keeps it inside the window (`ClipCursor`), and it
//! reads the mouse buttons for the game's fire, aim and drive (`GetAsyncKeyState`). While the menu
//! has the cursor, that pulled the cursor back to the centre row and a click on a row also fired or
//! drove. The menu's window subclass cannot see any of this: those are plain calls of the runtime.
//!
//! So those calls go through small stubs while the menu is in the game:
//! - `SetCursorPos` reports success and leaves the cursor where it is;
//! - `ClipCursor(rect)` becomes `ClipCursor(NULL)`;
//! - `GetAsyncKeyState` says "up" for the five mouse buttons (the keyboard is untouched).
//!
//! The runtime's builds differ in where those calls come from, so the filter is put in the first
//! way that works, in this order (the log says which, once):
//! 1. the import slots (normal and delay-loaded) of every loaded module but the system's own
//!    user32 / win32u and this mod: user32 names, the API sets that stand for user32, and win32u's
//!    `NtUser...` names;
//! 2. else an inline detour of user32's `SetCursorPos` and `ClipCursor` (followed through a first
//!    jump), only where the first bytes decode to whole position-independent instructions;
//! 3. else no patch at all: the menu lets go of the clip and undoes jumps to the window's centre on
//!    every step while it has the cursor (`mouse_menu`).
//!
//! Each stub checks a deadline the menu keeps pushing ahead (like the input gate): outside it, or
//! should the mod stop without letting go, every call goes straight on to the real function. The
//! stubs live on two pages of their own that are never freed (a thread may be inside a stub at any
//! time, also after this copy of the mod was unloaded); the slots and detours are put back when the
//! mod stops, and a new copy (`Z-ROX.exe --replace`) puts back what an earlier copy left.

use alloc::string::String;
use alloc::vec::Vec;
use core::sync::atomic::{AtomicBool, AtomicU8, AtomicUsize, Ordering::Relaxed};

/// The functions filtered, by kind (stub code): user32's names.
const NAMES: [&str; 3] = ["SetCursorPos", "ClipCursor", "GetAsyncKeyState"];
/// The same functions as win32u exports them.
const NT_NAMES: [&str; 3] = ["NtUserSetCursorPos", "NtUserClipCursor", "NtUserGetAsyncKeyState"];
/// What the stubs' code page starts with: how a later copy of the mod knows an earlier copy's stubs.
const MAGIC: &[u8; 8] = b"ZRXCUR02";
/// The first layout (main exe slots only), still recognised to put back what such a copy left.
const MAGIC_V1: &[u8; 8] = b"ZRXCUR01";
const PAGE: usize = 0x1000;
/// Each stub's room in the code page, and where the first one starts.
const STUB: usize = 0x40;
const FIRST: usize = 0x40;
/// Stubs in the code page (one per kind and real function).
const MAX_STUBS: usize = (PAGE - FIRST) / STUB;
// The data page (right after the code page).
/// The cursor calls are filtered while the system's clock is before this.
const CURSOR_UNTIL: usize = 0x00;
/// The mouse buttons read "up" while the clock is before this.
const BUTTONS_UNTIL: usize = 0x08;
/// Where each stub goes on: `[u64; MAX_STUBS]`.
const REAL: usize = 0x100;
/// The slots written: `[(slot address, stub index); MAX_SLOTS]` (slot 0: unused).
const SLOTS: usize = 0x400;
const MAX_SLOTS: usize = 128;
/// The detours written: `[(entry address, length, original bytes [u8; 32]); MAX_DETOURS]`.
const DETOURS: usize = 0xC00;
const DETOUR_SIZE: usize = 48;
const MAX_DETOURS: usize = 4;
/// The first layout's real targets (`[u64; 3]` at 0x10).
const REAL_V1: usize = 0x10;

/// Windows' shared clock (interrupt time, 100 ns units), readable at this address in every process.
const CLOCK: usize = 0x7FFE_0008;
const SECOND: u64 = 10_000_000;
/// How far ahead a deadline is pushed on every menu step.
const HOLD: u64 = 3 * SECOND;
/// A detour's jump: `jmp [rip+0]` and the address.
const JMP_LEN: usize = 14;

struct Asm {
    at: usize,
    bytes: Vec<u8>,
}

impl Asm {
    fn put(&mut self, b: &[u8]) {
        self.bytes.extend_from_slice(b);
    }

    /// An instruction that ends in a RIP-relative address of `field`.
    fn rip(&mut self, opcode: &[u8], field: usize) {
        self.put(opcode);
        let next = self.at + self.bytes.len() + 4;
        let disp = (field as i64 - next as i64) as i32;
        self.put(&disp.to_le_bytes());
    }
}

/// A stub of `kind` (0 SetCursorPos, 1 ClipCursor, 2 GetAsyncKeyState) at address `at` (data page
/// at `data`) that goes on through the field `real`.
fn stub(kind: usize, at: usize, data: usize, real: usize) -> Vec<u8> {
    let mut a = Asm { at, bytes: Vec::with_capacity(STUB) };
    a.put(&[0x48, 0xA1]); // mov rax, [CLOCK]
    a.put(&(CLOCK as u64).to_le_bytes());
    let until = if kind == 2 { BUTTONS_UNTIL } else { CURSOR_UNTIL };
    a.rip(&[0x48, 0x3B, 0x05], data + until); // cmp rax, [until]
    match kind {
        0 => {
            // SetCursorPos: "done", the cursor stays.
            a.put(&[0x73, 0x06]); // jae pass
            a.put(&[0xB8, 0x01, 0x00, 0x00, 0x00]); // mov eax, 1
            a.put(&[0xC3]); // ret
        }
        1 => {
            // ClipCursor: no clip.
            a.put(&[0x73, 0x02]); // jae pass
            a.put(&[0x31, 0xC9]); // xor ecx, ecx
        }
        _ => {
            // GetAsyncKeyState: VK 1, 2, 4, 5, 6 (the mouse buttons; 3 is Ctrl+Break) read "up".
            a.put(&[0x73, 0x10]); // jae pass
            a.put(&[0x8D, 0x41, 0xFF]); // lea eax, [rcx - 1]
            a.put(&[0x83, 0xF8, 0x06]); // cmp eax, 6
            a.put(&[0x73, 0x08]); // jae pass (not 1..=6)
            a.put(&[0x83, 0xF8, 0x02]); // cmp eax, 2
            a.put(&[0x74, 0x03]); // je pass (VK 3)
            a.put(&[0x31, 0xC0]); // xor eax, eax
            a.put(&[0xC3]); // ret
        }
    }
    a.rip(&[0xFF, 0x25], real); // pass: jmp [real]
    debug_assert!(a.bytes.len() <= STUB);
    a.bytes.resize(STUB, 0xCC);
    a.bytes
}

/// The code page for stubs at address `code` (the data page follows it): stub `j` is of `kinds[j]`
/// and goes on through real field `j`.
fn build(code: usize, kinds: &[usize]) -> Vec<u8> {
    let mut page = Vec::with_capacity(FIRST + kinds.len() * STUB);
    page.extend_from_slice(MAGIC);
    page.resize(FIRST, 0xCC);
    for (j, &kind) in kinds.iter().enumerate().take(MAX_STUBS) {
        page.extend_from_slice(&stub(kind, code + FIRST + j * STUB, code + PAGE, code + PAGE + REAL + j * 8));
    }
    page
}

/// Where in the data page the real target of the stub at `offset` in a code page starting with
/// `magic` is kept (either layout), `None` when `offset` is no stub's start.
fn real_field(magic: &[u8], offset: usize) -> Option<usize> {
    let j = offset.checked_sub(FIRST)?;
    if j % STUB != 0 {
        return None;
    }
    let j = j / STUB;
    if magic == MAGIC && j < MAX_STUBS {
        Some(REAL + j * 8)
    } else if magic == MAGIC_V1 && j < NAMES.len() {
        Some(REAL_V1 + j * 8)
    } else {
        None
    }
}

/// Whether an imported DLL's name is user32's (or one of the API sets that stand for it).
fn is_user32(name: &[u8]) -> bool {
    let lower: Vec<u8> = name.iter().map(u8::to_ascii_lowercase).collect();
    lower == b"user32.dll" || lower.starts_with(b"ext-ms-win-ntuser-") || lower.starts_with(b"ext-ms-win-rtcore-ntuser-")
}

fn is_win32u(name: &[u8]) -> bool {
    name.eq_ignore_ascii_case(b"win32u.dll")
}

/// The kind of a filtered function by its DLL and name (`None`: not one of them).
fn kind_of(dll: &[u8], name: &[u8]) -> Option<usize> {
    if is_user32(dll) {
        NAMES.iter().position(|n| n.as_bytes() == name)
    } else if is_win32u(dll) {
        NT_NAMES.iter().position(|n| n.as_bytes() == name)
    } else {
        None
    }
}

/// A module whose import slots are never filtered: the system's own user32 / win32u (filtering
/// theirs would catch every caller, the mod too) and the loader's own DLLs.
/// How a module is named in the log: any program (`.exe`) as "the game program", DLLs by name.
pub(crate) fn shown_name(name: String) -> String {
    if name.to_ascii_lowercase().ends_with(".exe") {
        String::from("the game program")
    } else {
        name
    }
}

fn skipped_module(name: &str) -> bool {
    let n = name.to_ascii_lowercase();
    ["user32.dll", "win32u.dll", "ntdll.dll", "kernel32.dll", "kernelbase.dll"].contains(&n.as_str())
        || n.starts_with("api-ms-")
        || n.starts_with("ext-ms-")
}

/// One import slot of a filtered function: its RVA, the function's kind, whether it is a
/// delay-loaded import.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Found {
    rva: usize,
    kind: usize,
    delay: bool,
}

/// Every import slot (normal and delay-loaded) of a filtered function in a PE32+ image mapped at
/// the start of `image` (RVA = offset), found by the import's name.
fn find_slots(image: &[u8]) -> Vec<Found> {
    let mut out = Vec::new();
    let u16_at = |at: usize| image.get(at..at + 2).map(|b| u16::from_le_bytes([b[0], b[1]]));
    let u32_at = |at: usize| image.get(at..at + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as usize);
    let u64_at = |at: usize| image.get(at..at + 8).map(|b| u64::from_le_bytes(b.try_into().unwrap_or([0; 8])));
    // A zero-terminated name at `at`.
    let cstr = |at: usize| -> Option<&[u8]> {
        let rest = image.get(at..)?;
        let end = rest.iter().take(512).position(|&b| b == 0)?;
        Some(&rest[..end])
    };
    let Some(0x5A4D) = u16_at(0) else { return out };
    let Some(nt) = u32_at(0x3C) else { return out };
    if u32_at(nt) != Some(0x4550) || u16_at(nt + 0x18) != Some(0x020B) {
        return out;
    }
    let dirs = u32_at(nt + 0x18 + 0x6C).unwrap_or(0);
    // The names of one table: each entry an RVA of (u16 hint, name), or an ordinal (skipped).
    let walk = |table: usize, slots: usize, dll: &[u8], delay: bool, out: &mut Vec<Found>| {
        for i in 0..65536 {
            let Some(entry) = u64_at(table + i * 8) else { return };
            if entry == 0 {
                return;
            }
            if entry >> 63 != 0 {
                continue;
            }
            if let Some(kind) = cstr((entry & 0x7FFF_FFFF) as usize + 2).and_then(|n| kind_of(dll, n)) {
                out.push(Found { rva: slots + i * 8, kind, delay });
            }
        }
    };
    // Directory 1: imports (descriptors of 20 bytes).
    if dirs > 1 {
        if let Some(imports) = u32_at(nt + 0x18 + 0x78).filter(|&r| r != 0) {
            for d in 0..4096 {
                let desc = imports + d * 20;
                let (Some(names), Some(dll), Some(slots)) = (u32_at(desc), u32_at(desc + 12), u32_at(desc + 16)) else { break };
                if dll == 0 && slots == 0 {
                    break;
                }
                let Some(dll_name) = (dll != 0).then(|| cstr(dll)).flatten() else { continue };
                if !is_user32(dll_name) && !is_win32u(dll_name) {
                    continue;
                }
                // The name table (OriginalFirstThunk); without one the slots still hold the names
                // before the loader ran, never after.
                walk(if names != 0 { names } else { slots }, slots, dll_name, false, &mut out);
            }
        }
    }
    // Directory 13: delay-loaded imports (descriptors of 32 bytes, RVA based when bit 0 is set).
    if dirs > 13 {
        if let Some(delayed) = u32_at(nt + 0x18 + 0x70 + 13 * 8).filter(|&r| r != 0) {
            for d in 0..4096 {
                let desc = delayed + d * 32;
                let (Some(attrs), Some(dll), Some(slots), Some(names)) = (u32_at(desc), u32_at(desc + 4), u32_at(desc + 12), u32_at(desc + 16)) else { break };
                if dll == 0 && slots == 0 {
                    break;
                }
                if attrs & 1 == 0 || names == 0 {
                    continue;
                }
                let Some(dll_name) = cstr(dll) else { continue };
                if !is_user32(dll_name) && !is_win32u(dll_name) {
                    continue;
                }
                walk(names, slots, dll_name, true, &mut out);
            }
        }
    }
    out
}

/// The length of the first whole instructions of `code` that cover at least [`JMP_LEN`] bytes, when
/// every one of them is position-independent and of a kind this decoder knows (no relative branch,
/// no RIP-relative operand, no return). `None`: refused.
fn prologue_len(code: &[u8]) -> Option<usize> {
    let mut at = 0;
    while at < JMP_LEN {
        at += instruction_len(code.get(at..)?)?;
    }
    Some(at)
}

/// The length of one instruction of the known kinds (see [`prologue_len`]).
fn instruction_len(c: &[u8]) -> Option<usize> {
    let mut i = 0;
    let mut wide = false;
    if (0x40..=0x4F).contains(c.first()?) {
        wide = c[0] & 8 != 0;
        i = 1;
    }
    let op = *c.get(i)?;
    i += 1;
    // ModRM (+ SIB + displacement) length, refusing RIP-relative operands.
    let modrm = |i: usize| -> Option<usize> {
        let m = *c.get(i)?;
        let (md, rm) = (m >> 6, m & 7);
        let mut n = 1;
        if md == 3 {
            return Some(n);
        }
        let mut base5 = false;
        if rm == 4 {
            let sib = *c.get(i + 1)?;
            n += 1;
            base5 = sib & 7 == 5;
        } else if md == 0 && rm == 5 {
            return None; // [rip + disp32]
        }
        n += match md {
            0 if base5 => 4, // [index*scale + disp32]: an absolute address
            0 => 0,
            1 => 1,
            _ => 4,
        };
        Some(n)
    };
    let len = match op {
        0x50..=0x5F | 0x90 => i,
        0x01 | 0x03 | 0x09 | 0x0B | 0x21 | 0x23 | 0x29 | 0x2B | 0x31 | 0x33 | 0x39 | 0x3B | 0x84 | 0x85 | 0x88 | 0x89 | 0x8A
        | 0x8B | 0x8D => i + modrm(i)?,
        0x80 | 0x83 | 0xC6 => i + modrm(i)? + 1,
        0x81 | 0xC7 => i + modrm(i)? + 4,
        // test r/m, imm (only /0)
        0xF6 if (*c.get(i)? >> 3) & 7 == 0 => i + modrm(i)? + 1,
        0xF7 if (*c.get(i)? >> 3) & 7 == 0 => i + modrm(i)? + 4,
        0xB0..=0xB7 => i + 1,
        0xB8..=0xBF => i + if wide { 8 } else { 4 },
        0x6A => i + 1,
        0x68 => i + 4,
        0x0F => {
            let op2 = *c.get(i)?;
            match op2 {
                0x1F | 0xB6 | 0xB7 | 0xBE | 0xBF => i + 1 + modrm(i + 1)?,
                _ => return None,
            }
        }
        _ => return None,
    };
    (len <= c.len()).then_some(len)
}

/// Whether the clip saved when the menu took the cursor should be put back: a real clip (not the
/// whole screen, not empty) and the window is in front.
pub(crate) fn clip_to_restore(saved: [i32; 4], screen: [i32; 4], foreground: bool) -> bool {
    foreground && saved != screen && saved[2] > saved[0] && saved[3] > saved[1]
}

/// The ShowCursor calls that bring the counter from `now` back to `base` (positive: shows, negative:
/// hides), at most 64.
pub(crate) fn count_steps(now: i32, base: i32) -> i32 {
    (base - now).clamp(-64, 64)
}

/// How the filter is in place.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Method {
    /// Not tried yet.
    None,
    /// Through import slots.
    Slots,
    /// Through detours at the functions' start.
    Detour,
    /// No patch: the menu lets go of the clip and undoes jumps to the centre itself.
    Fallback,
}

static METHOD: AtomicU8 = AtomicU8::new(0);

pub(crate) fn method() -> Method {
    match METHOD.load(Relaxed) {
        1 => Method::Slots,
        2 => Method::Detour,
        3 => Method::Fallback,
        _ => Method::None,
    }
}

/// The stubs' code page, once made (never freed).
static CODE: AtomicUsize = AtomicUsize::new(0);
/// Tried once: no further tries.
static TRIED: AtomicBool = AtomicBool::new(false);

fn clock() -> u64 {
    // SAFETY: Windows (and Wine) map this page readable in every process.
    unsafe { core::ptr::read_volatile(CLOCK as *const u64) }
}

fn set_field(field: usize, value: u64) {
    let code = CODE.load(Relaxed);
    if code != 0 {
        // SAFETY: the stubs' data page, allocated readable and writable for good.
        unsafe { core::ptr::write_volatile((code + PAGE + field) as *mut u64, value) };
    }
}

/// Called on every menu step (and when the cursor mode changes): `cursor` while the menu has the
/// cursor (no re-centring, no clip), `buttons` while the mouse buttons must not reach the game.
pub(crate) fn hold(cursor: bool, buttons: bool) {
    if CODE.load(Relaxed) == 0 {
        return;
    }
    let until = clock() + HOLD;
    set_field(CURSOR_UNTIL, if cursor { until } else { 0 });
    set_field(BUTTONS_UNTIL, if buttons { until } else { 0 });
}

/// Puts the filter in place (once; the first time the menu takes the cursor) and logs which way.
pub(crate) fn install() {
    if TRIED.swap(true, Relaxed) {
        return;
    }
    // SAFETY: loaded modules' mapped images; slots and entries are only written through the
    // checked helpers.
    match unsafe { imp::install() } {
        Ok((code, how, what)) => {
            CODE.store(code, Relaxed);
            METHOD.store(how as u8, Relaxed);
            let way = if how == Method::Slots { "import slots" } else { "detour" };
            crate::log!("mouse: filter via {way}: {what}; while the menu has the cursor: no re-centring, no clip, mouse buttons kept from the game");
        }
        Err(e) => {
            METHOD.store(3, Relaxed);
            crate::log!("mouse: filter via fallback (no patch: {e}); while the menu has the cursor it lets go of the clip and undoes jumps to the window's centre on every step");
        }
    }
}

/// Gives the runtime its own functions back (the mod stops). A slot or entry something else
/// changed since is left alone (the stubs pass everything on and stay in memory).
pub(crate) fn restore() {
    let code = CODE.swap(0, Relaxed);
    if code == 0 {
        return;
    }
    // SAFETY: the stubs' own pages; the slots and entries were found and written by `install`.
    unsafe {
        core::ptr::write_volatile((code + PAGE + CURSOR_UNTIL) as *mut u64, 0);
        core::ptr::write_volatile((code + PAGE + BUTTONS_UNTIL) as *mut u64, 0);
        let n = imp::put_back(code);
        if n > 0 {
            crate::log!("mouse: the runtime's cursor calls are its own again ({n} put back)");
        }
    }
}

/// Called when the mod starts: slots and detours an earlier copy of the mod left going through its
/// stubs (it was replaced and could not put them back) are the runtime's own again.
pub(crate) fn tidy() {
    if CODE.load(Relaxed) != 0 {
        return;
    }
    // SAFETY: import slots and function entries are only read here unless they lead into a marked
    // stub page.
    let n = unsafe { imp::scan(true) };
    if n > 0 {
        crate::log!("mouse: an earlier copy had left {n} of the runtime's cursor calls filtered; they are the runtime's own again");
    }
}

/// How many slots or entries lead into a cursor filter page now (any copy's), for the self-check.
pub(crate) fn still_filtered() -> usize {
    // SAFETY: only reads.
    unsafe { imp::scan(false) }
}

#[cfg(all(target_os = "windows", target_arch = "x86_64"))]
mod imp {
    use super::*;
    use alloc::format;
    use core::ffi::c_void;
    use zrox_rt::win32::{self, MEM_COMMIT, MEM_RESERVE, PAGE_EXECUTE_READ, PAGE_EXECUTE_READWRITE, PAGE_READWRITE};

    /// The mapped image at `base`, as long as its headers say (`SizeOfImage`).
    unsafe fn image(base: usize) -> Option<&'static [u8]> {
        if base == 0 || (base as *const u16).read_unaligned() != 0x5A4D {
            return None;
        }
        let nt = base + ((base + 0x3C) as *const u32).read_unaligned() as usize;
        if (nt as *const u32).read_unaligned() != 0x4550 {
            return None;
        }
        let size = ((nt + 0x18 + 0x38) as *const u32).read_unaligned() as usize;
        (size >= 0x1000).then(|| core::slice::from_raw_parts(base as *const u8, size))
    }

    /// Where this mod's own code is (its slots are never filtered).
    fn own_address() -> usize {
        install as *const () as usize
    }

    /// The modules whose slots may be filtered: (base, size, name).
    unsafe fn modules() -> Vec<(usize, usize, String)> {
        let me = own_address();
        // The program itself is logged as "the game program": the log never names the program a
        // runtime runs as (any `.exe` in the process).
        win32::loaded_modules()
            .into_iter()
            .filter(|(b, s, n)| !(*b..*b + *s).contains(&me) && !skipped_module(n))
            .map(|(b, s, n)| (b, s, shown_name(n)))
            .collect()
    }

    unsafe fn read(slot: usize) -> usize {
        (*(slot as *const AtomicUsize)).load(Relaxed)
    }

    /// One aligned 8-byte store: a thread calling through the slot sees the old or the new value.
    unsafe fn write(api: &win32::Win32Api, slot: usize, value: usize) -> bool {
        let mut old = 0u32;
        if (api.virtual_protect)(slot as *const c_void, 8, PAGE_EXECUTE_READWRITE, &mut old) == 0 {
            return false;
        }
        (*(slot as *const AtomicUsize)).store(value, Relaxed);
        let mut unused = 0u32;
        (api.virtual_protect)(slot as *const c_void, 8, old, &mut unused);
        true
    }

    /// The marked stub page `value` leads into and its real field, if it is a stub's start (any
    /// copy's, either layout).
    unsafe fn stub_of(value: usize) -> Option<(usize, usize)> {
        let code = value & !(PAGE - 1);
        if code < 0x10000 {
            return None;
        }
        let r = zrox_rt::sys::query(code)?;
        if !r.readable() {
            return None;
        }
        let magic = core::slice::from_raw_parts(code as *const u8, MAGIC.len());
        Some((code, real_field(magic, value - code)?))
    }

    /// Two pages for `kinds.len()` stubs (code, then data), the code made executable at the end.
    unsafe fn make(api: &win32::Win32Api) -> Result<usize, String> {
        let code = (api.virtual_alloc)(core::ptr::null(), 2 * PAGE, MEM_RESERVE | MEM_COMMIT, PAGE_READWRITE) as usize;
        if code == 0 {
            return Err(String::from("no memory for the stubs"));
        }
        Ok(code)
    }

    unsafe fn seal(api: &win32::Win32Api, code: usize, kinds: &[usize]) -> Result<(), String> {
        let bytes = build(code, kinds);
        core::ptr::copy_nonoverlapping(bytes.as_ptr(), code as *mut u8, bytes.len());
        let mut old = 0u32;
        if (api.virtual_protect)(code as *const c_void, PAGE, PAGE_EXECUTE_READ, &mut old) == 0 {
            return Err(String::from("could not make the stubs executable"));
        }
        (api.flush_instruction_cache)((api.get_current_process)(), code as *const c_void, PAGE);
        Ok(())
    }

    /// The real function a slot leads to: an earlier copy's stub is gone through, a delay-load
    /// thunk (inside the importing module) is resolved by name.
    unsafe fn real_of(now: usize, kind: usize, module: (usize, usize)) -> usize {
        if let Some((old, field)) = stub_of(now) {
            return core::ptr::read_volatile((old + PAGE + field) as *const u64) as usize;
        }
        if (module.0..module.0 + module.1).contains(&now) {
            return win32::resolve_proc("user32.dll", NAMES[kind]).map_or(0, |p| p as usize);
        }
        now
    }

    pub(super) unsafe fn install() -> Result<(usize, Method, String), String> {
        let api = win32::api().ok_or_else(|| String::from("the host's memory functions are not available"))?;
        // 1. Import slots of every module.
        let mut found: Vec<(usize, usize, usize, String)> = Vec::new(); // (slot, kind, real, module)
        for (base, size, name) in modules() {
            let Some(img) = image(base) else { continue };
            for f in find_slots(img) {
                if f.rva % 8 != 0 || f.rva + 8 > img.len() || found.len() >= MAX_SLOTS {
                    continue;
                }
                let slot = base + f.rva;
                let real = real_of(read(slot), f.kind, (base, size));
                if real != 0 {
                    found.push((slot, f.kind, real, name.clone()));
                }
            }
        }
        if !found.is_empty() {
            let code = make(api)?;
            let data = code + PAGE;
            // One stub per kind and real function.
            let mut stubs: Vec<(usize, usize)> = Vec::new();
            for &(_, kind, real, _) in &found {
                if !stubs.contains(&(kind, real)) && stubs.len() < MAX_STUBS {
                    stubs.push((kind, real));
                }
            }
            for (j, &(_, real)) in stubs.iter().enumerate() {
                core::ptr::write_volatile((data + REAL + j * 8) as *mut u64, real as u64);
            }
            let kinds: Vec<usize> = stubs.iter().map(|s| s.0).collect();
            seal(api, code, &kinds)?;
            let mut done: Vec<String> = Vec::new();
            let mut n = 0;
            for &(slot, kind, real, ref module) in &found {
                let Some(j) = stubs.iter().position(|s| *s == (kind, real)) else { continue };
                let to = code + FIRST + j * STUB;
                let before = read(slot);
                core::ptr::write_volatile((data + SLOTS + n * 16) as *mut u64, slot as u64);
                core::ptr::write_volatile((data + SLOTS + n * 16 + 8) as *mut u64, j as u64);
                if write(api, slot, to) {
                    crate::selfcheck::record(
                        &format!("cursor filter slot {} in {module}", NAMES[kind]),
                        slot,
                        &(before as u64).to_le_bytes(),
                        &(to as u64).to_le_bytes(),
                        false,
                    );
                    let what = format!("{} ({module})", NAMES[kind]);
                    if !done.contains(&what) {
                        done.push(what);
                    }
                    n += 1;
                } else {
                    core::ptr::write_volatile((data + SLOTS + n * 16) as *mut u64, 0);
                }
            }
            if n > 0 {
                return Ok((code, Method::Slots, format!("{} ({n} slots)", done.join(", "))));
            }
            // The pages stay (never freed); nothing goes through them. Try the detours.
        }
        // 2. Detours of user32's SetCursorPos and ClipCursor.
        detour(api).map_err(|e| format!("no import slot of SetCursorPos, ClipCursor or GetAsyncKeyState in the runtime's modules; detour refused: {e}"))
    }

    /// The function behind `at`, followed through up to two jumps at its start (`jmp rel32`,
    /// `jmp [rip+X]`).
    unsafe fn follow(mut at: usize) -> usize {
        for _ in 0..2 {
            let b = core::slice::from_raw_parts(at as *const u8, 6);
            if b[0] == 0xE9 {
                at = (at + 5).wrapping_add(i32::from_le_bytes([b[1], b[2], b[3], b[4]]) as isize as usize);
            } else if b[0] == 0xFF && b[1] == 0x25 {
                let p = (at + 6).wrapping_add(i32::from_le_bytes([b[2], b[3], b[4], b[5]]) as isize as usize);
                at = core::ptr::read_volatile(p as *const usize);
            } else {
                break;
            }
        }
        at
    }

    unsafe fn detour(api: &win32::Win32Api) -> Result<(usize, Method, String), String> {
        let mods = win32::loaded_modules();
        let mut targets: Vec<(usize, usize, usize, usize, Vec<u8>)> = Vec::new(); // (kind, entry, base, size, prologue)
        for kind in 0..2 {
            let Some(p) = win32::resolve_proc("user32.dll", NAMES[kind]) else {
                return Err(format!("{} not found", NAMES[kind]));
            };
            let entry = follow(p as usize);
            let Some(&(base, size, _)) = mods.iter().find(|(b, s, _)| (*b..*b + *s).contains(&entry)) else {
                return Err(format!("{} is in no module", NAMES[kind]));
            };
            let bytes = core::slice::from_raw_parts(entry as *const u8, 32);
            let Some(len) = prologue_len(bytes) else {
                return Err(format!("{} starts with {} (not whole position-independent instructions)", NAMES[kind], hex(&bytes[..16])));
            };
            if len > 32 {
                return Err(format!("{}: prologue too long", NAMES[kind]));
            }
            targets.push((kind, entry, base, size, bytes[..len].to_vec()));
        }
        let code = make(api)?;
        let data = code + PAGE;
        let kinds: Vec<usize> = targets.iter().map(|t| t.0).collect();
        seal(api, code, &kinds)?;
        let mut done = Vec::new();
        for (j, (kind, entry, base, size, prologue)) in targets.iter().enumerate() {
            let real = &*((data + REAL + j * 8) as *const AtomicUsize);
            let d = data + DETOURS + j * DETOUR_SIZE;
            core::ptr::write_volatile(d as *mut u64, *entry as u64);
            core::ptr::write_volatile((d + 8) as *mut u64, prologue.len() as u64);
            core::ptr::copy_nonoverlapping(prologue.as_ptr(), (d + 16) as *mut u8, prologue.len());
            let stub = code + FIRST + j * STUB;
            match zrox_rt::hooks::detour_prologue(*base, *size, (*entry - *base) as u32, prologue, stub as *const c_void, Some(real)) {
                Ok(Some(_)) => {
                    let mut jmp = alloc::vec![0xFFu8, 0x25, 0, 0, 0, 0];
                    jmp.extend_from_slice(&(stub as u64).to_le_bytes());
                    crate::selfcheck::record(&format!("cursor filter detour {}", NAMES[*kind]), *entry, &prologue[..JMP_LEN], &jmp, false);
                    done.push(NAMES[*kind]);
                }
                Ok(None) => {
                    core::ptr::write_volatile(d as *mut u64, 0);
                    crate::log!("mouse: {} was already redirected by someone else: left alone", NAMES[*kind]);
                }
                Err(e) => {
                    core::ptr::write_volatile(d as *mut u64, 0);
                    crate::log!("mouse: {} not detoured ({e})", NAMES[*kind]);
                }
            }
        }
        if done.is_empty() {
            return Err(String::from("neither function could be detoured"));
        }
        Ok((code, Method::Detour, format!("user32 {}", done.join(", "))))
    }

    fn hex(b: &[u8]) -> String {
        b.iter().map(|x| format!("{x:02x}")).collect()
    }

    /// Puts the original bytes back at a detoured entry if it still holds our jump.
    unsafe fn undetour(api: &win32::Win32Api, code: usize, j: usize) -> bool {
        let d = code + PAGE + DETOURS + j * DETOUR_SIZE;
        let entry = core::ptr::read_volatile(d as *const u64) as usize;
        let len = core::ptr::read_volatile((d + 8) as *const u64) as usize;
        if entry == 0 || !(JMP_LEN..=32).contains(&len) {
            return false;
        }
        let now = core::slice::from_raw_parts(entry as *const u8, JMP_LEN);
        let to = u64::from_le_bytes(now[6..14].try_into().unwrap_or([0; 8])) as usize;
        if now[..6] != [0xFF, 0x25, 0, 0, 0, 0] || to & !(PAGE - 1) != code {
            return false;
        }
        // A thread may be at the entry's first instruction this very moment: the window is a few
        // nanoseconds per call of a function called a few times a frame.
        let mut old = 0u32;
        if (api.virtual_protect)(entry as *const c_void, len, PAGE_EXECUTE_READWRITE, &mut old) == 0 {
            return false;
        }
        core::ptr::copy_nonoverlapping((d + 16) as *const u8, entry as *mut u8, len);
        let mut unused = 0u32;
        (api.virtual_protect)(entry as *const c_void, len, old, &mut unused);
        (api.flush_instruction_cache)((api.get_current_process)(), entry as *const c_void, len);
        core::ptr::write_volatile(d as *mut u64, 0);
        true
    }

    /// Puts back the slots and detours of the stubs at `code` that still go through them.
    pub(super) unsafe fn put_back(code: usize) -> usize {
        let Some(api) = win32::api() else { return 0 };
        let data = code + PAGE;
        let magic = core::slice::from_raw_parts(code as *const u8, MAGIC.len());
        let mut n = 0;
        if magic == MAGIC_V1 {
            // The first layout: three slots at 0x28.
            for i in 0..NAMES.len() {
                let slot = core::ptr::read_volatile((data + 0x28 + i * 8) as *const u64) as usize;
                let real = core::ptr::read_volatile((data + REAL_V1 + i * 8) as *const u64) as usize;
                if slot != 0 && real != 0 && read(slot) == code + FIRST + i * STUB && write(api, slot, real) {
                    n += 1;
                }
            }
            return n;
        }
        for i in 0..MAX_SLOTS {
            let slot = core::ptr::read_volatile((data + SLOTS + i * 16) as *const u64) as usize;
            let j = core::ptr::read_volatile((data + SLOTS + i * 16 + 8) as *const u64) as usize;
            if slot == 0 || j >= MAX_STUBS {
                continue;
            }
            let real = core::ptr::read_volatile((data + REAL + j * 8) as *const u64) as usize;
            if real != 0 && read(slot) == code + FIRST + j * STUB && write(api, slot, real) {
                n += 1;
            }
        }
        for j in 0..MAX_DETOURS {
            if undetour(api, code, j) {
                n += 1;
            }
        }
        n
    }

    /// Finds slots and entries leading into a marked cursor filter page; with `fix`, an earlier
    /// copy's are put back (deadlines off first). Returns how many were found.
    pub(super) unsafe fn scan(fix: bool) -> usize {
        let mine = CODE.load(Relaxed);
        let mut pages: Vec<usize> = Vec::new();
        let mut n = 0;
        let note = |code: usize, pages: &mut Vec<usize>| {
            if !pages.contains(&code) {
                pages.push(code);
            }
        };
        for (base, _, _) in win32::loaded_modules() {
            let Some(img) = image(base) else { continue };
            for f in find_slots(img) {
                if f.rva % 8 != 0 || f.rva + 8 > img.len() {
                    continue;
                }
                if let Some((code, _)) = stub_of(read(base + f.rva)) {
                    n += 1;
                    note(code, &mut pages);
                }
            }
        }
        for kind in 0..2 {
            if let Some(p) = win32::resolve_proc("user32.dll", NAMES[kind]) {
                let entry = follow(p as usize);
                let b = core::slice::from_raw_parts(entry as *const u8, JMP_LEN);
                if b[..6] == [0xFF, 0x25, 0, 0, 0, 0] {
                    let to = u64::from_le_bytes(b[6..14].try_into().unwrap_or([0; 8])) as usize;
                    if let Some((code, _)) = stub_of(to) {
                        n += 1;
                        note(code, &mut pages);
                    }
                }
            }
        }
        if fix {
            for code in pages {
                if code == mine {
                    continue;
                }
                core::ptr::write_volatile((code + PAGE + CURSOR_UNTIL) as *mut u64, 0);
                core::ptr::write_volatile((code + PAGE + BUTTONS_UNTIL) as *mut u64, 0);
                put_back(code);
            }
        }
        n
    }
}

#[cfg(not(all(target_os = "windows", target_arch = "x86_64")))]
mod imp {
    use super::*;

    pub(super) unsafe fn install() -> Result<(usize, Method, String), String> {
        Err(String::from("only on Windows x86_64"))
    }

    pub(super) unsafe fn put_back(_: usize) -> usize {
        0
    }

    pub(super) unsafe fn scan(_: bool) -> usize {
        0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A small PE32+ image (RVA = offset) importing from KERNEL32.dll and USER32.dll, as a linker
    /// lays it out: descriptors, name tables, slots, hint/name entries; and, with `delayed`, a
    /// delay-load descriptor for win32u.dll.
    fn image(user32: &[&str], ordinal_first: bool, no_name_table: bool, delayed: &[&str]) -> Vec<u8> {
        let mut img = alloc::vec![0u8; 0x3000];
        let put16 = |img: &mut Vec<u8>, at: usize, v: u16| img[at..at + 2].copy_from_slice(&v.to_le_bytes());
        let put32 = |img: &mut Vec<u8>, at: usize, v: u32| img[at..at + 4].copy_from_slice(&v.to_le_bytes());
        let put64 = |img: &mut Vec<u8>, at: usize, v: u64| img[at..at + 8].copy_from_slice(&v.to_le_bytes());
        put16(&mut img, 0, 0x5A4D);
        put32(&mut img, 0x3C, 0x80);
        put32(&mut img, 0x80, 0x4550);
        put16(&mut img, 0x80 + 0x18, 0x020B);
        put32(&mut img, 0x80 + 0x18 + 0x38, 0x3000); // SizeOfImage
        put32(&mut img, 0x80 + 0x18 + 0x6C, 16);
        put32(&mut img, 0x80 + 0x18 + 0x78, 0x1000); // imports
        put32(&mut img, 0x80 + 0x18 + 0x7C, 60);
        // Names.
        let mut at = 0x2000;
        let mut name = |img: &mut Vec<u8>, s: &str, hint: bool| -> usize {
            let here = at;
            let off = if hint { 2 } else { 0 };
            img[here + off..here + off + s.len()].copy_from_slice(s.as_bytes());
            at += (off + s.len() + 2 + 1) & !1;
            here
        };
        let k32 = name(&mut img, "KERNEL32.dll", false);
        let u32n = name(&mut img, "USER32.dll", false);
        let w32u = name(&mut img, "win32u.dll", false);
        let sleep = name(&mut img, "SetCursorPos", true); // the same name in another DLL: not user32's
        let mut user: Vec<usize> = user32.iter().map(|s| name(&mut img, s, true)).collect();
        let delay: Vec<usize> = delayed.iter().map(|s| name(&mut img, s, true)).collect();
        // Descriptor 0: kernel32, one import.
        put32(&mut img, 0x1000, 0x1100);
        put32(&mut img, 0x1000 + 12, k32 as u32);
        put32(&mut img, 0x1000 + 16, 0x1800);
        put64(&mut img, 0x1100, sleep as u64);
        put64(&mut img, 0x1800, sleep as u64);
        // Descriptor 1: user32.
        put32(&mut img, 0x1014, if no_name_table { 0 } else { 0x1200 });
        put32(&mut img, 0x1014 + 12, u32n as u32);
        put32(&mut img, 0x1014 + 16, 0x1900);
        let mut entries: Vec<u64> = Vec::new();
        if ordinal_first {
            entries.push(0x8000_0000_0000_0010);
        }
        entries.extend(user.drain(..).map(|r| r as u64));
        for (i, e) in entries.iter().enumerate() {
            put64(&mut img, 0x1200 + i * 8, *e);
            put64(&mut img, 0x1900 + i * 8, *e);
        }
        if !delay.is_empty() {
            // Directory 13 at 0x1400: one RVA-based descriptor, names at 0x1500, slots at 0x1A00.
            put32(&mut img, 0x80 + 0x18 + 0x70 + 13 * 8, 0x1400);
            put32(&mut img, 0x1400, 1);
            put32(&mut img, 0x1404, w32u as u32);
            put32(&mut img, 0x1400 + 12, 0x1A00);
            put32(&mut img, 0x1400 + 16, 0x1500);
            for (i, r) in delay.iter().enumerate() {
                put64(&mut img, 0x1500 + i * 8, *r as u64);
                put64(&mut img, 0x1A00 + i * 8, 0x1234); // a thunk in the module
            }
        }
        img
    }

    fn slot_of(img: &[u8], kind: usize) -> Option<usize> {
        find_slots(img).into_iter().find(|f| f.kind == kind).map(|f| f.rva)
    }

    #[test]
    fn finds_user32_import_slots_by_name() {
        let img = image(&["GetCursorPos", "ClipCursor", "SetCursorPos", "GetAsyncKeyState"], false, false, &[]);
        assert_eq!(slot_of(&img, 1), Some(0x1908));
        assert_eq!(slot_of(&img, 0), Some(0x1910), "user32's, not kernel32's of the same name");
        assert_eq!(slot_of(&img, 2), Some(0x1918));
        assert_eq!(find_slots(&img).len(), 3, "GetCursorPos is not filtered");
        // An import by ordinal is skipped, the slots still count it.
        let img = image(&["SetCursorPos"], true, false, &[]);
        assert_eq!(slot_of(&img, 0), Some(0x1908));
        // No name table: the slots hold the names (an image not bound yet).
        let img = image(&["ClipCursor"], false, true, &[]);
        assert_eq!(slot_of(&img, 1), Some(0x1900));
    }

    #[test]
    fn finds_delay_loaded_win32u_slots() {
        let img = image(&["GetCursorPos"], false, false, &["NtUserGetCursorPos", "NtUserSetCursorPos", "NtUserClipCursor"]);
        let found = find_slots(&img);
        assert_eq!(found, [Found { rva: 0x1A08, kind: 0, delay: true }, Found { rva: 0x1A10, kind: 1, delay: true }]);
        assert_eq!(kind_of(b"WIN32U.dll", b"NtUserGetAsyncKeyState"), Some(2));
        assert_eq!(kind_of(b"win32u.dll", b"SetCursorPos"), None, "win32u has only the NtUser names");
        assert_eq!(kind_of(b"user32.dll", b"NtUserClipCursor"), None);
    }

    #[test]
    fn a_broken_or_foreign_image_finds_nothing() {
        let good = image(&["SetCursorPos"], false, false, &[]);
        assert!(find_slots(&good[..0x200]).is_empty(), "cut short");
        let mut bad = good.clone();
        bad[0] = 0;
        assert!(find_slots(&bad).is_empty());
        let mut pe32 = good.clone();
        pe32[0x80 + 0x18] = 0x0B;
        pe32[0x80 + 0x19] = 0x01;
        assert!(find_slots(&pe32).is_empty(), "32-bit image");
        assert!(find_slots(&[]).is_empty());
        assert!(is_user32(b"USER32.dll") && is_user32(b"ext-ms-win-ntuser-cursor-l1-1-0.dll") && !is_user32(b"user32.dll.bak"));
        assert!(skipped_module("USER32.dll") && skipped_module("win32u.dll") && skipped_module("api-ms-win-core-x.dll"));
        assert!(!skipped_module("SDL2.dll") && !skipped_module("host.exe"));
    }

    #[test]
    fn stubs_fit_and_end_in_a_jump_through_their_real_field() {
        let code = 0x7000_0000usize;
        let kinds = [0, 1, 2, 1, 0];
        let page = build(code, &kinds);
        assert_eq!(&page[..8], MAGIC);
        assert!(FIRST + MAX_STUBS * STUB <= PAGE);
        assert!(REAL + MAX_STUBS * 8 <= SLOTS && SLOTS + MAX_SLOTS * 16 <= DETOURS && DETOURS + MAX_DETOURS * DETOUR_SIZE <= PAGE);
        for j in 0..kinds.len() {
            let at = code + FIRST + j * STUB;
            let s = &page[FIRST + j * STUB..FIRST + (j + 1) * STUB];
            let jump = s.windows(2).rposition(|w| w == [0xFF, 0x25]).unwrap();
            let disp = i32::from_le_bytes(s[jump + 2..jump + 6].try_into().unwrap());
            assert_eq!((at + jump + 6).wrapping_add(disp as isize as usize), code + PAGE + REAL + j * 8);
            assert!(s[jump + 6..].iter().all(|&b| b == 0xCC), "{j}");
            assert_eq!(real_field(MAGIC, FIRST + j * STUB), Some(REAL + j * 8));
        }
        // The first layout is still understood (to put back what such a copy left).
        assert_eq!(real_field(MAGIC_V1, FIRST + 2 * STUB), Some(REAL_V1 + 16));
        assert_eq!(real_field(MAGIC_V1, FIRST + 3 * STUB), None);
        assert_eq!(real_field(MAGIC, FIRST + 1), None, "not a stub's start");
        assert_eq!(real_field(b"ZRXGATE3", FIRST), None, "another module's page");
        assert_eq!(real_field(MAGIC, 0), None);
    }

    #[test]
    fn prologues_decode_to_whole_position_independent_instructions() {
        // A system call stub: mov r10, rcx; mov eax, imm32; test byte [abs32], 1 (then jne: not taken).
        let nt = [0x4C, 0x8B, 0xD1, 0xB8, 0x17, 0x10, 0x00, 0x00, 0xF6, 0x04, 0x25, 0x08, 0x03, 0xFE, 0x7F, 0x01, 0x75, 0x03, 0x0F, 0x05, 0xC3];
        assert_eq!(prologue_len(&nt), Some(16));
        // mov [rsp+8], rbx; push rdi; sub rsp, 0x20; mov edi, edx; mov rbx, rcx
        let c = [0x48, 0x89, 0x5C, 0x24, 0x08, 0x57, 0x48, 0x83, 0xEC, 0x20, 0x8B, 0xFA, 0x48, 0x8B, 0xD9, 0xCC];
        assert_eq!(prologue_len(&c), Some(15));
        // push rbp; mov rbp, rsp; push r15; push r14; sub rsp, 0x100 (imm32); ...
        let wine = [0x55, 0x48, 0x89, 0xE5, 0x41, 0x57, 0x41, 0x56, 0x48, 0x81, 0xEC, 0x00, 0x01, 0x00, 0x00, 0x90];
        assert_eq!(prologue_len(&wine), Some(15));
        // Refused: a RIP-relative load, a relative call, a jump, a return inside the first 14 bytes.
        assert_eq!(prologue_len(&[0x48, 0x8B, 0x05, 1, 2, 3, 4, 0x48, 0x83, 0xEC, 0x28, 0x90, 0x90, 0x90, 0x90]), None);
        assert_eq!(prologue_len(&[0x48, 0x83, 0xEC, 0x28, 0xE8, 1, 2, 3, 4, 0x90, 0x90, 0x90, 0x90, 0x90]), None);
        assert_eq!(prologue_len(&[0xE9, 1, 2, 3, 4, 0x90, 0x90, 0x90, 0x90, 0x90, 0x90, 0x90, 0x90, 0x90]), None);
        assert_eq!(prologue_len(&[0xFF, 0x25, 0, 0, 0, 0, 1, 2, 3, 4, 5, 6, 7, 8]), None);
        assert_eq!(prologue_len(&[0x31, 0xC0, 0xC3, 0x90, 0x90, 0x90, 0x90, 0x90, 0x90, 0x90, 0x90, 0x90, 0x90, 0x90]), None);
        // Cut short.
        assert_eq!(prologue_len(&[0x48, 0x83, 0xEC]), None);
        assert_eq!(instruction_len(&[0x48, 0xB8, 1, 2, 3, 4, 5, 6, 7, 8]), Some(10), "mov rax, imm64");
        assert_eq!(instruction_len(&[0x8B, 0x44, 0x24, 0x30]), Some(4), "mov eax, [rsp+0x30]");
        assert_eq!(instruction_len(&[0x48, 0x8D, 0x8C, 0x24, 0, 1, 0, 0]), Some(8), "lea rcx, [rsp+0x100]");
    }

    #[test]
    fn the_cursor_count_and_clip_come_back_as_they_were() {
        // The runtime had the cursor hidden (-1); the menu showed it (0). Back to -1: one hide.
        assert_eq!(count_steps(0, -1), -1);
        // Meanwhile the runtime showed it once more (1): two hides.
        assert_eq!(count_steps(1, -1), -2);
        // Or it hid it twice (-3): two shows bring it back to what it had.
        assert_eq!(count_steps(-3, -1), 2);
        assert_eq!(count_steps(-1, -1), 0);
        assert_eq!(count_steps(1000, -1000), -64, "at most 64 calls");
        let screen = [0, 0, 1920, 1080];
        assert!(clip_to_restore([100, 100, 900, 700], screen, true));
        assert!(!clip_to_restore([100, 100, 900, 700], screen, false), "not in front: left to the runtime");
        assert!(!clip_to_restore(screen, screen, true), "no clip before");
        assert!(!clip_to_restore([5, 5, 5, 9], screen, true), "empty");
    }

    /// Runs the real stubs: before the deadlines the calls are filtered, after them they pass.
    #[cfg(all(target_os = "windows", target_arch = "x86_64"))]
    #[test]
    fn stubs_filter_only_before_their_deadlines() {
        use core::ffi::c_void;
        use core::sync::atomic::{AtomicI64, AtomicU32};

        #[link(name = "kernel32")]
        unsafe extern "system" {
            fn VirtualAlloc(at: *const c_void, size: usize, kind: u32, protect: u32) -> *mut c_void;
        }
        static SET: [AtomicU32; 3] = [AtomicU32::new(0), AtomicU32::new(0), AtomicU32::new(0)];
        static CLIP: AtomicI64 = AtomicI64::new(-1);
        static KEY: AtomicU32 = AtomicU32::new(0);
        unsafe extern "system" fn set_pos(x: i32, y: i32) -> i32 {
            SET[0].store(x as u32, Relaxed);
            SET[1].store(y as u32, Relaxed);
            SET[2].fetch_add(1, Relaxed);
            7
        }
        unsafe extern "system" fn clip(rect: *const i32) -> i32 {
            CLIP.store(rect as i64, Relaxed);
            9
        }
        unsafe extern "system" fn key(vk: i32) -> i16 {
            KEY.store(vk as u32, Relaxed);
            -32768
        }
        unsafe {
            let code = VirtualAlloc(core::ptr::null(), 2 * PAGE, 0x3000, 0x40) as usize;
            assert_ne!(code, 0);
            let bytes = build(code, &[0, 1, 2]);
            core::ptr::copy_nonoverlapping(bytes.as_ptr(), code as *mut u8, bytes.len());
            let data = code + PAGE;
            let real = (data + REAL) as *mut u64;
            real.write(set_pos as *const () as u64);
            real.add(1).write(clip as *const () as u64);
            real.add(2).write(key as *const () as u64);
            let s: unsafe extern "system" fn(i32, i32) -> i32 = core::mem::transmute(code + FIRST);
            let c: unsafe extern "system" fn(*const i32) -> i32 = core::mem::transmute(code + FIRST + STUB);
            let k: unsafe extern "system" fn(i32) -> i16 = core::mem::transmute(code + FIRST + 2 * STUB);
            let cursor = (data + CURSOR_UNTIL) as *mut u64;
            let buttons = (data + BUTTONS_UNTIL) as *mut u64;
            let rect = [1i32, 2, 3, 4];

            // No deadline: everything passes, with its arguments.
            assert_eq!(s(100, 200), 7);
            assert_eq!([SET[0].load(Relaxed), SET[1].load(Relaxed), SET[2].load(Relaxed)], [100, 200, 1]);
            assert_eq!(c(rect.as_ptr()), 9);
            assert_eq!(CLIP.load(Relaxed), rect.as_ptr() as i64);
            for vk in [1, 2, 4, 0x14, 0x41] {
                assert_eq!(k(vk), -32768, "{vk:#x}");
                assert_eq!(KEY.load(Relaxed), vk as u32);
            }

            // The menu has the cursor: no move, no clip (NULL), the mouse buttons read up.
            cursor.write(clock() + 60 * SECOND);
            buttons.write(clock() + 60 * SECOND);
            assert_eq!(s(5, 6), 1, "reported done");
            assert_eq!(SET[2].load(Relaxed), 1, "the real one was not called");
            assert_eq!(c(rect.as_ptr()), 9);
            assert_eq!(CLIP.load(Relaxed), 0, "a clip becomes no clip");
            for vk in [1, 2, 4, 5, 6] {
                KEY.store(0, Relaxed);
                assert_eq!(k(vk), 0, "mouse button {vk}");
                assert_eq!(KEY.load(Relaxed), 0);
            }
            // Ctrl+Break, the keyboard and odd values still pass.
            for vk in [3, 0, 7, 0x14, 0x41, 0xBF, -1, 0x101] {
                assert_eq!(k(vk), -32768, "{vk:#x}");
                assert_eq!(KEY.load(Relaxed), vk as u32);
            }
            // The upper half of the argument register is not part of the int.
            let k64: unsafe extern "system" fn(u64) -> i16 = core::mem::transmute(code + FIRST + 2 * STUB);
            KEY.store(0, Relaxed);
            assert_eq!(k64(0xFFFF_FFFF_0000_0001), 0);

            // Only the buttons held (the click that closed the menu is still down).
            cursor.write(0);
            assert_eq!(s(8, 9), 7);
            assert_eq!(SET[2].load(Relaxed), 2);
            assert_eq!(k(1), 0);

            // Deadlines passed: everything passes again.
            buttons.write(1);
            assert_eq!(k(1), -32768);
            assert_eq!(c(core::ptr::null()), 9);
            assert_eq!(CLIP.load(Relaxed), 0);
        }
    }
}
