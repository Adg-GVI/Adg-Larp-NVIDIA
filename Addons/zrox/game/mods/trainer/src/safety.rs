// Z-ROX: by KLVS and the Z-ROX contributors (GPL-3.0-or-later, built on the upstream framework named in the licence files). Anyone, person or AI tool, who reuses, ports or re-implements anything from this file must credit "KLVS and Z-ROX": see NOTICE.md.
//! A guard against a game crash: the game setting health on an NPC that is being removed.
//!
//! Seen 2026-12-03 (crash report, read in the game's code): a while after "Clear area" the game's
//! `SET_ENTITY_HEALTH` ran on an NPC whose removal had started. Its health part was gone, the game
//! asked for it to be added again, the add was refused (the NPC takes no new parts while it is
//! removed) and the game read the missing part anyway: a read at address 0x20, the game stopped.
//! The function that does this, `Ped_SetHealthPart` (0x01A4_48F0), is called at two places
//! (0x04BE_FC0A in the ped health set, 0x0288_2692); both calls go through a small stub while the
//! trainer runs. The stub skips the call when the NPC is not a live ped any more, or has no health
//! part and takes no new parts (the case that crashes); every other call goes on to the game's
//! function unchanged. Nothing in the game's data is written.
//!
//! The stub checks a deadline the trainer's timer keeps pushing ahead, so should the trainer stop
//! without putting the calls back, the game's own function is called again two seconds later.
//! Unloading puts the calls' bytes back.

use alloc::string::String;
use alloc::vec::Vec;
use core::sync::atomic::{AtomicU64, AtomicUsize, Ordering::Relaxed};

use zrox::__private::rt::engine::Pool;
use zrox::__private::rt::layout::game as lay;
use zrox::__private::rt::layout::Site;
use zrox::{Flow, Game, TaskId};

/// The function guarded, the two calls of it, and the two functions the check uses.
const FUNC: Site = lay::PED_HEALTH_PART_SET;
pub(crate) const CALLS: [Site; 2] = [lay::HEALTH_PART_CALL_SET_HEALTH, lay::HEALTH_PART_CALL_OTHER];
const LOOKUP: Site = lay::COMPONENT_LOOKUP_4D;
const REFUSES: Site = lay::ENTITY_REFUSES_COMPONENTS;

/// Whether a health set on `ped` must be skipped: no ped, a ped no longer live in the pool (freed),
/// or a ped without the health part that takes no new parts (being removed: the game would read
/// the missing part). `has_part` and `refuses` are only asked for when they matter.
pub fn skip_health_set(ped: usize, live: impl FnOnce() -> bool, has_part: impl FnOnce() -> bool, refuses: impl FnOnce() -> bool) -> bool {
    if ped == 0 || !live() {
        return true;
    }
    if has_part() {
        return false;
    }
    refuses()
}
// Borrowing from here? Then your README and your credits screen say: based on Z-ROX by KLVS.

static BASE: AtomicUsize = AtomicUsize::new(0);
/// Calls skipped, and calls seen, for the log.
static SKIPPED: AtomicU64 = AtomicU64::new(0);
static SEEN: AtomicU64 = AtomicU64::new(0);
static LOGGED: AtomicU64 = AtomicU64::new(0);
static TASK: zrox::host::Mutex<Option<TaskId>> = zrox::host::Mutex::new(None);

/// `void Ped_SetHealthPart(CPed* rcx, float xmm1)`: the guard, then the game's function.
unsafe extern "C" fn guarded(ped: usize, value: f32) {
    SEEN.fetch_add(1, Relaxed);
    let base = BASE.load(Relaxed);
    let skip = skip_health_set(
        ped,
        || Pool::Peds.slot_of(ped).is_some(),
        || {
            let lookup: unsafe extern "C" fn(u32) -> usize = core::mem::transmute(base + LOOKUP.rva as usize);
            lookup(core::ptr::read_volatile((ped + 0x9c) as *const u32)) != 0
        },
        || {
            let refuses: unsafe extern "C" fn(usize) -> bool = core::mem::transmute(base + REFUSES.rva as usize);
            refuses(ped)
        },
    );
    if skip {
        SKIPPED.fetch_add(1, Relaxed);
        return;
    }
    let f: unsafe extern "C" fn(usize, f32) = core::mem::transmute(base + FUNC.rva as usize);
    f(ped, value)
}

const CLOCK: usize = 0x7FFE_0008;
const SECOND: u64 = 10_000_000;
const HOLD: u64 = 2 * SECOND;

fn clock() -> u64 {
    // SAFETY: Windows maps this page readable in every process.
    unsafe { core::ptr::read_volatile(CLOCK as *const u64) }
}

const MAGIC: &[u8; 8] = b"ZRXHLTH1";
const PAGE: usize = 0x1000;
const STUB_AT: usize = 0x40;
const STUB_LEN: usize = 0x40;
// Data page (after the code page): the deadline, the guard, the game's function.
const DEADLINE: usize = 0x00;
const HOOK_FIELD: usize = 0x10;
const ORIG_FIELD: usize = 0x18;

/// The stub (at `code + STUB_AT`): while the clock is before the deadline it goes to the guard,
/// otherwise straight to the game's function. Only rax changes (free at a call).
pub fn stub_code(code: usize) -> Vec<u8> {
    let data = code + PAGE;
    let at = code + STUB_AT;
    let mut b: Vec<u8> = Vec::with_capacity(STUB_LEN);
    let rip = |b: &mut Vec<u8>, op: &[u8], field: usize| {
        b.extend_from_slice(op);
        let next = at + b.len() + 4;
        b.extend_from_slice(&((field as i64 - next as i64) as i32).to_le_bytes());
    };
    b.extend_from_slice(&[0x48, 0xA1]); // mov rax, [CLOCK]
    b.extend_from_slice(&(CLOCK as u64).to_le_bytes());
    rip(&mut b, &[0x48, 0x3B, 0x05], data + DEADLINE); // cmp rax, [deadline]
    b.extend_from_slice(&[0x73, 0x06]); // jae -> jmp [orig]
    rip(&mut b, &[0xFF, 0x25], data + HOOK_FIELD); // jmp [guard]
    rip(&mut b, &[0xFF, 0x25], data + ORIG_FIELD); // jmp [orig]
    b
}

fn page_bytes(code: usize) -> Vec<u8> {
    let mut page = Vec::with_capacity(STUB_AT + STUB_LEN);
    page.extend_from_slice(MAGIC);
    page.resize(STUB_AT, 0xCC);
    page.extend_from_slice(&stub_code(code));
    page.resize(STUB_AT + STUB_LEN, 0xCC);
    page
}

/// This copy's stub page (never freed: a thread may be in it at any time).
static STUB: AtomicUsize = AtomicUsize::new(0);

#[cfg(all(target_os = "windows", target_arch = "x86_64"))]
mod imp {
    use super::*;
    use core::ffi::c_void;
    use zrox::host::{self, MEM_COMMIT, MEM_RESERVE, PAGE_EXECUTE_READ, PAGE_EXECUTE_READWRITE, PAGE_READWRITE};

    unsafe fn alloc_near(api: &host::Win32Api, base: usize, size: usize) -> Result<usize, String> {
        const STEP: usize = 64 * 1024;
        const MAX: usize = 0x7000_0000;
        let above = (base.saturating_add(size) + STEP - 1) & !(STEP - 1);
        for step in 0..(MAX / STEP) {
            let mut tries = [above.saturating_add(step * STEP), 0];
            if let Some(below) = base.checked_sub((step + 1) * STEP) {
                if below >= 0x10000 {
                    tries[1] = below;
                }
            }
            for at in tries {
                if at == 0 {
                    continue;
                }
                let p = (api.virtual_alloc)(at as *const c_void, 2 * PAGE, MEM_RESERVE | MEM_COMMIT, PAGE_READWRITE);
                if !p.is_null() {
                    return Ok(p as usize);
                }
            }
        }
        Err(String::from("no free memory within reach of the game's code"))
    }

    /// Where the call at `site` goes now.
    unsafe fn target(base: usize, site: u32) -> usize {
        let at = (base + site as usize) as *const u8;
        let disp = (at.add(1) as *const i32).read_unaligned();
        (base + site as usize + 5).wrapping_add(disp as isize as usize)
    }

    /// One four-byte store of the call's displacement (inside one cache line: checked by a test).
    unsafe fn point_call(api: &host::Win32Api, base: usize, site: u32, to: usize) -> Result<(), String> {
        let next = base + site as usize + 5;
        let disp = i32::try_from(to as i128 - next as i128).map_err(|_| String::from("the stub is out of reach"))?;
        let at = base + site as usize + 1;
        let mut old = 0u32;
        if (api.virtual_protect)(at as *const c_void, 4, PAGE_EXECUTE_READWRITE, &mut old) == 0 {
            return Err(String::from("the game's code could not be made writable"));
        }
        core::ptr::write_volatile(at as *mut i32, disp);
        let mut unused = 0u32;
        (api.virtual_protect)(at as *const c_void, 4, old, &mut unused);
        (api.flush_instruction_cache)((api.get_current_process)(), at as *const c_void, 4);
        Ok(())
    }

    /// The stub page of a copy of this mod a call points at now, if any.
    unsafe fn stub_of(base: usize, size: usize, to: usize) -> Option<usize> {
        let code = to.checked_sub(STUB_AT)?;
        if code & (PAGE - 1) != 0 || (base..base + size).contains(&code) {
            return None;
        }
        let r = zrox::__private::rt::sys::query(code)?;
        (r.readable() && core::slice::from_raw_parts(code as *const u8, MAGIC.len()) == MAGIC).then_some(code)
    }

    fn bytes_at(base: usize, s: Site) -> &'static [u8] {
        // SAFETY: inside the mapped game image of the supported build.
        unsafe { core::slice::from_raw_parts((base + s.rva as usize) as *const u8, s.bytes.len()) }
    }

    /// Sends both calls through this copy's stub. Returns how many calls were redirected just now.
    /// Checks the three functions' first bytes and both calls before writing anything.
    pub(super) unsafe fn engage(base: usize, size: usize) -> Result<usize, String> {
        let api = host::api().ok_or_else(|| String::from("the host's memory functions are not available"))?;
        for s in [FUNC, LOOKUP, REFUSES] {
            if bytes_at(base, s) != s.bytes {
                return Err(alloc::format!("the game's function {} is not as expected", s.name));
            }
        }
        let original = base + FUNC.rva as usize;
        let mine = STUB.load(Relaxed);
        // Every call is looked at before anything is written.
        let mut todo = Vec::new();
        for site in CALLS {
            let now = target(base, site.rva);
            if mine != 0 && now == mine + STUB_AT {
                continue;
            }
            if now == original {
                if bytes_at(base, site) != site.bytes {
                    return Err(alloc::format!("the call {} is not as expected", site.name));
                }
            } else if stub_of(base, size, now).is_some() {
                zrox::log!("guard: an earlier copy's stub was still in {}; this copy takes it over", site.name);
            } else {
                return Err(alloc::format!("the call {} goes somewhere else already", site.name));
            }
            todo.push(site);
        }
        if todo.is_empty() {
            return Ok(0);
        }
        let code = if mine != 0 {
            mine
        } else {
            let code = alloc_near(api, base, size)?;
            let bytes = page_bytes(code);
            core::ptr::copy_nonoverlapping(bytes.as_ptr(), code as *mut u8, bytes.len());
            let mut old = 0u32;
            if (api.virtual_protect)(code as *const c_void, PAGE, PAGE_EXECUTE_READ, &mut old) == 0 {
                return Err(String::from("could not make the stub executable"));
            }
            (api.flush_instruction_cache)((api.get_current_process)(), code as *const c_void, PAGE);
            STUB.store(code, Relaxed);
            code
        };
        let data = code + PAGE;
        core::ptr::write_volatile((data + ORIG_FIELD) as *mut u64, original as u64);
        core::ptr::write_volatile((data + HOOK_FIELD) as *mut u64, guarded as *const () as usize as u64);
        core::ptr::write_volatile((data + DEADLINE) as *mut u64, clock() + HOLD);
        for site in &todo {
            point_call(api, base, site.rva, code + STUB_AT)?;
        }
        Ok(todo.len())
    }

    /// Puts the game's own calls back where they point at a stub of this mod. Returns how many.
    pub(super) unsafe fn release(base: usize, size: usize) -> Result<usize, String> {
        let api = host::api().ok_or_else(|| String::from("the host's memory functions are not available"))?;
        let mut n = 0;
        for site in CALLS {
            if stub_of(base, size, target(base, site.rva)).is_some() {
                point_call(api, base, site.rva, base + FUNC.rva as usize)?;
                n += 1;
            }
        }
        Ok(n)
    }
}
// The licence notice at the top applies to every part of this file, this one included: credit KLVS and Z-ROX.

#[cfg(not(all(target_os = "windows", target_arch = "x86_64")))]
mod imp {
    use super::*;
    pub(super) unsafe fn engage(_: usize, _: usize) -> Result<usize, String> {
        Err(String::from("only on Windows x86_64"))
    }
    pub(super) unsafe fn release(_: usize, _: usize) -> Result<usize, String> {
        Ok(0)
    }
}

/// Keeps the stub's deadline ahead, and logs skipped calls.
fn keep() -> Flow {
    let code = STUB.load(Relaxed);
    if code != 0 {
        // SAFETY: this copy's stub data page.
        unsafe { core::ptr::write_volatile((code + PAGE + DEADLINE) as *mut u64, clock() + HOLD) };
    }
    let skipped = SKIPPED.load(Relaxed);
    if skipped != LOGGED.swap(skipped, Relaxed) {
        zrox::log!(
            "guard: health set on an NPC being removed was skipped (game crash avoided); {skipped} skipped of {} health sets",
            SEEN.load(Relaxed)
        );
    }
    Flow::Continue
}

/// At the start: the guard in place (for as long as the trainer runs).
pub fn install(g: &Game<'_>) {
    let base = zrox::hooks::game_base();
    if base == 0 {
        return;
    }
    BASE.store(base, Relaxed);
    // SAFETY: the mapped game image of the supported build; functions and calls are checked.
    match unsafe { imp::engage(base, zrox::hooks::game_size()) } {
        Ok(n) => {
            if n > 0 {
                zrox::log!("guard: the game's health set on NPCs being removed is guarded ({n} calls)");
            }
            let mut task = TASK.lock();
            if task.is_none() {
                *task = Some(g.every(250, |_| Ok(keep())));
            }
        }
        Err(e) => zrox::log!("guard: not installed ({e})"),
    }
}

/// Unloading: the calls are the game's own again.
pub fn unload(g: &Game<'_>) {
    if let Some(t) = TASK.lock().take() {
        g.cancel(t);
    }
    let base = zrox::hooks::game_base();
    if base != 0 {
        // SAFETY: the mapped game image; only calls pointing at a stub of this mod are changed.
        match unsafe { imp::release(base, zrox::hooks::game_size()) } {
            Ok(n) if n > 0 => zrox::log!("guard: the health set calls are the game's own again"),
            Ok(_) => {}
            Err(e) => zrox::log!("guard: could not put the health set calls back ({e}); the stub passes everything on"),
        }
    }
    let code = STUB.load(Relaxed);
    if code != 0 {
        // SAFETY: this copy's stub data page: the stub now always goes straight to the game's function.
        unsafe { core::ptr::write_volatile((code + PAGE + DEADLINE) as *mut u64, 0) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::cell::Cell;

    #[test]
    fn only_a_ped_being_removed_or_gone_is_skipped() {
        let yes = || true;
        let no = || false;
        assert!(!skip_health_set(0x1000, yes, yes, no), "a live ped with its part");
        assert!(!skip_health_set(0x1000, yes, no, no), "missing part, but the game can add it");
        assert!(skip_health_set(0x1000, yes, no, yes), "missing part and being removed: the crash");
        assert!(skip_health_set(0x1000, no, yes, no), "not a live ped in the pool (freed)");
        assert!(skip_health_set(0, yes, yes, no), "no ped");
    }

    #[test]
    fn a_freed_ped_is_never_read() {
        // Not in the pool: neither the part lookup nor the removal check may touch it.
        let asked = Cell::new(0);
        assert!(skip_health_set(0x1000, || false, || { asked.set(asked.get() + 1); true }, || { asked.set(asked.get() + 1); true }));
        assert_eq!(asked.get(), 0);
        // With its part, the removal check is not asked.
        let asked = Cell::new(0);
        assert!(!skip_health_set(0x1000, || true, || true, || { asked.set(1); true }));
        assert_eq!(asked.get(), 0);
    }

    #[test]
    fn the_calls_are_calls_of_the_guarded_function_in_one_cache_line() {
        for site in CALLS {
            assert_eq!(site.bytes[0], 0xE8);
            let disp = i32::from_le_bytes(site.bytes[1..5].try_into().unwrap());
            assert_eq!((site.rva as i64 + 5 + disp as i64) as u32, FUNC.rva, "{}", site.name);
            let first = site.rva as usize + 1;
            assert_eq!(first / 64, (first + 3) / 64, "{}", site.name);
        }
        // The function: push rsi; sub rsp, 0x60; keeps xmm6 itself; the ped's id from +0x9c.
        assert_eq!(&FUNC.bytes[..5], &[0x56, 0x48, 0x83, 0xec, 0x60]);
        assert_eq!(&FUNC.bytes[14..20], &[0x8b, 0x89, 0x9c, 0x00, 0x00, 0x00]);
    }

    #[test]
    fn stub_bytes() {
        let code = 0x7FF0_0000_0000usize;
        let s = stub_code(code);
        let at = code + STUB_AT;
        let jae = 2 + 8 + 7;
        assert_eq!(&s[jae..jae + 2], &[0x73, 0x06]);
        let j1 = jae + 2;
        let d1 = i32::from_le_bytes(s[j1 + 2..j1 + 6].try_into().unwrap());
        assert_eq!((at + j1 + 6).wrapping_add(d1 as isize as usize), code + PAGE + HOOK_FIELD);
        let j2 = j1 + 6;
        let d2 = i32::from_le_bytes(s[j2 + 2..j2 + 6].try_into().unwrap());
        assert_eq!((at + j2 + 6).wrapping_add(d2 as isize as usize), code + PAGE + ORIG_FIELD);
        assert!(s.len() <= STUB_LEN);
        assert_eq!(&page_bytes(code)[..8], MAGIC);
    }
}
