//! Keeps the controller away from the game while the menu is open.
//!
//! Disabling the game's actions from a mod's step comes too late: the game has read the pad earlier
//! in the same frame, so at low frame rates a press still opened the phone or the map. This gate sits
//! where the game stores what it read from the pad: the 17 calls of its pad update (14 buttons, two
//! triggers, the left stick). While the menu holds the input, those calls go through small stubs that
//! pass zero instead of the value; the right stick (looking around) is left alone. The host's keyboard
//! stand-in for a pad (arrows = D-pad, Tab = View ...) arrives through the same calls, so it is held
//! back too.
//!
//! The calls are redirected only while the menu holds the input and are put back when it lets go, so
//! the game's code is stock whenever the menu is closed and other mods that check those calls (the
//! keyboard and mouse example) find what they expect. Each stub checks a deadline the menu keeps
//! pushing ahead: should the mod stop without letting go, the game has its controller back three
//! seconds later. The stubs stay allocated for good; a thread may be inside one at any time.
//!
//! What a stub holds back is also kept (the buttons), so a menu with no other way to read the
//! controller can still be driven by it.

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use core::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicUsize, Ordering::Relaxed};

/// The game's functions that store one button, one trigger, the left stick (supported build).
const WRITE_BUTTON: u32 = 0x0439_EEB0;
const WRITE_TRIGGER: u32 = 0x0439_EEF0;
const WRITE_LEFT_STICK: u32 = 0x001F_EC90;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Kind {
    /// `fn(device, index: u32, pressed: u32)`: `pressed` (r8d) becomes 0.
    Button,
    /// `fn(device, axis: u32, raw: f32, deadzone: f32, limit: f32)`: `raw` (xmm2) becomes 0.
    Trigger,
    /// `fn(device, x: f32, y: f32)`: both (xmm1, xmm2) become 0.
    Stick,
}

/// The calls in the game's pad update: where, which function it calls in a stock game, what it is.
const SITES: [(u32, u32, Kind); 17] = [
    (0x007A_4339, WRITE_BUTTON, Kind::Button),
    (0x007A_4350, WRITE_BUTTON, Kind::Button),
    (0x007A_4364, WRITE_BUTTON, Kind::Button),
    (0x007A_4378, WRITE_BUTTON, Kind::Button),
    (0x007A_438C, WRITE_BUTTON, Kind::Button),
    (0x007A_43A0, WRITE_BUTTON, Kind::Button),
    (0x007A_43B4, WRITE_BUTTON, Kind::Button),
    (0x007A_43CB, WRITE_BUTTON, Kind::Button),
    (0x007A_43E2, WRITE_BUTTON, Kind::Button),
    (0x007A_43F6, WRITE_BUTTON, Kind::Button),
    (0x007A_440A, WRITE_BUTTON, Kind::Button),
    (0x007A_4421, WRITE_BUTTON, Kind::Button),
    (0x007A_4438, WRITE_BUTTON, Kind::Button),
    (0x007A_444E, WRITE_BUTTON, Kind::Button),
    (0x007A_4494, WRITE_TRIGGER, Kind::Trigger),
    (0x007A_44DD, WRITE_TRIGGER, Kind::Trigger),
    (0x007A_4671, WRITE_LEFT_STICK, Kind::Stick),
];

/// Each call's stock bytes (`call rel32` to the game's function), for the self-check.
pub(crate) fn stock_calls() -> Vec<(u32, [u8; 5])> {
    SITES
        .iter()
        .map(|&(site, to, _)| {
            let rel = (to as i64 - (site as i64 + 5)) as i32;
            let r = rel.to_le_bytes();
            (site, [0xE8, r[0], r[1], r[2], r[3]])
        })
        .collect()
}

/// What a gate's code page starts with: how a copy of the mod knows the gate of an earlier copy.
const MAGIC: &[u8; 8] = b"ZRXGATE3";
const PAGE: usize = 0x1000;
/// Each stub's room in the code page, and where the first one starts.
const STUB: usize = 0x40;
const FIRST: usize = 0x40;
// The data page (right after the code page).
/// The game gets zero while the system's clock is before this.
const DEADLINE: usize = 0x00;
/// The clock at the last button the game stored.
const STAMP: usize = 0x08;
/// What the game was given for each button index since the last read (`[u32; 16]`).
const RAW: usize = 0x10;
/// Where each stub goes on to: what its call called before (`[u64; SITES.len()]`).
const TARGETS: usize = 0x80;
/// The triggers get [`FORCE`] while the system's clock is before this (a test's held triggers).
const FORCE_UNTIL: usize = 0x200;
/// The values axis 0 and 1 get then (`[f32; 2]`).
const FORCE: usize = 0x208;

/// Windows' shared clock (interrupt time, 100 ns units), readable at this address in every process.
const CLOCK: usize = 0x7FFE_0008;
const SECOND: u64 = 10_000_000;
/// How far ahead the deadline is pushed on every menu step.
const HOLD: u64 = 3 * SECOND;
/// Buttons older than this are not a controller being held.
const FRESH: u64 = SECOND;
/// How long, after the menu let go, a button that is still down is kept from the game.
const GRACE_MS: u64 = 1000;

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

    /// `rax` = the clock; flags = clock compared with the deadline.
    fn clock(&mut self, data: usize) {
        self.put(&[0x48, 0xA1]); // mov rax, [CLOCK]
        self.put(&(CLOCK as u64).to_le_bytes());
        self.rip(&[0x48, 0x3B, 0x05], data + DEADLINE); // cmp rax, [deadline]
    }
}

/// One stub at address `at`: zero the value while the deadline is ahead, then go on to slot `slot`.
fn stub(kind: Kind, at: usize, data: usize, slot: usize) -> Vec<u8> {
    let mut a = Asm { at, bytes: Vec::with_capacity(STUB) };
    match kind {
        Kind::Button => {
            a.rip(&[0x48, 0x8D, 0x05], data + RAW); // lea rax, [raw]
            a.put(&[0x89, 0xD2]); // mov edx, edx
            a.put(&[0x83, 0xFA, 0x10]); // cmp edx, 16
            a.put(&[0x73, 0x04]); // jae +4
            a.put(&[0x44, 0x09, 0x04, 0x90]); // or [rax + rdx*4], r8d
            a.clock(data);
            a.rip(&[0x48, 0x89, 0x05], data + STAMP); // mov [stamp], rax (flags kept)
            a.put(&[0x73, 0x03]); // jae +3
            a.put(&[0x45, 0x31, 0xC0]); // xor r8d, r8d
        }
        Kind::Trigger => {
            // A trigger held for a test ([`force_triggers`]): while the clock is before the force
            // deadline, axis 0 / 1 get the value set for them (r11 is free at a call).
            a.put(&[0x48, 0xA1]); // mov rax, [CLOCK]
            a.put(&(CLOCK as u64).to_le_bytes());
            a.rip(&[0x48, 0x3B, 0x05], data + FORCE_UNTIL); // cmp rax, [force_until]
            a.put(&[0x73, 0x14]); // jae +20 (past the force)
            a.put(&[0x89, 0xD2]); // mov edx, edx
            a.put(&[0x83, 0xFA, 0x02]); // cmp edx, 2
            a.put(&[0x73, 0x0D]); // jae +13
            a.rip(&[0x4C, 0x8D, 0x1D], data + FORCE); // lea r11, [force]
            a.put(&[0xC4, 0xC1, 0x7A, 0x10, 0x14, 0x93]); // vmovss xmm2, [r11 + rdx*4]
            a.rip(&[0x48, 0x3B, 0x05], data + DEADLINE); // cmp rax, [deadline] (rax = the clock)
            a.put(&[0x73, 0x04]); // jae +4
            a.put(&[0xC5, 0xE8, 0x57, 0xD2]); // vxorps xmm2, xmm2, xmm2
        }
        Kind::Stick => {
            a.clock(data);
            a.put(&[0x73, 0x08]); // jae +8
            a.put(&[0xC5, 0xF0, 0x57, 0xC9]); // vxorps xmm1, xmm1, xmm1
            a.put(&[0xC5, 0xE8, 0x57, 0xD2]); // vxorps xmm2, xmm2, xmm2
        }
    }
    a.rip(&[0xFF, 0x25], data + TARGETS + slot * 8); // jmp [target]
    debug_assert!(a.bytes.len() <= STUB);
    a.bytes.resize(STUB, 0xCC);
    a.bytes
}

/// The code page for a gate at address `code` (its data page follows it).
fn build(code: usize, kinds: &[Kind]) -> Vec<u8> {
    let mut page = Vec::with_capacity(FIRST + kinds.len() * STUB);
    page.extend_from_slice(MAGIC);
    page.resize(FIRST, 0xCC);
    for (i, &kind) in kinds.iter().enumerate() {
        page.extend_from_slice(&stub(kind, code + FIRST + i * STUB, code + PAGE, i));
    }
    page
}

/// The game's button indices (2..=15) as the usual controller bits (XInput's).
const XINPUT_OF_INDEX: [u16; 16] = [
    0, 0, 0x0100, 0x0200, 0x8000, 0x2000, 0x1000, 0x4000, 0x0020, 0x0040, 0x0080, 0x0010, 0x0001, 0x0008, 0x0002,
    0x0004,
];

/// The code page of the gate, once made (never freed).
static GATE: AtomicUsize = AtomicUsize::new(0);
static ENGAGED: AtomicBool = AtomicBool::new(false);
/// Set when the game is not the one the sites were found in: no further tries.
static FAILED: AtomicBool = AtomicBool::new(false);
static GRACE_UNTIL: AtomicU64 = AtomicU64::new(0);
static SEEN_STAMP: AtomicU64 = AtomicU64::new(0);
static SEEN_BUTTONS: AtomicU32 = AtomicU32::new(0);

/// Called on every step of a mod with a menu: `hold` while the menu is open and takes the game's
/// input. After the menu lets go, a button that is still down stays away from the game until it is
/// released (the press that closed the menu must not also act in the game), for a second at most.
pub(crate) fn update(now_ms: u64, hold: bool) {
    if hold {
        GRACE_UNTIL.store(now_ms + GRACE_MS, Relaxed);
        engage();
    } else if now_ms < FORCING_UNTIL_MS.load(Relaxed) {
        // Triggers held for a test: the calls stay redirected, the game gets its values.
        if !ENGAGED.load(Relaxed) {
            redirect_only();
        }
    } else if ENGAGED.load(Relaxed) {
        if now_ms < GRACE_UNTIL.load(Relaxed) && buttons().is_some_and(|b| b != 0) {
            push_deadline();
        } else {
            release();
        }
    }
}

/// The buttons the game's pad update saw since the last look (the usual controller bits), while the
/// gate holds them back. `None` when the gate is not holding or no pad update came for a second.
pub(crate) fn buttons() -> Option<u16> {
    let code = GATE.load(Relaxed);
    if code == 0 || !ENGAGED.load(Relaxed) {
        return None;
    }
    let data = code + PAGE;
    // SAFETY: the gate's data page, allocated readable and writable for good.
    unsafe {
        let stamp = core::ptr::read_volatile((data + STAMP) as *const u64);
        if clock().saturating_sub(stamp) > FRESH {
            return None;
        }
        if stamp != SEEN_STAMP.swap(stamp, Relaxed) {
            let mut bits = 0u16;
            for (i, bit) in XINPUT_OF_INDEX.iter().enumerate() {
                let slot = &*((data + RAW + i * 4) as *const AtomicU32);
                if slot.swap(0, Relaxed) != 0 {
                    bits |= bit;
                }
            }
            SEEN_BUTTONS.store(bits as u32, Relaxed);
        }
    }
    Some(SEEN_BUTTONS.load(Relaxed) as u16)
}

/// Called when the mod starts. A copy that was replaced while its menu was open could not put the
/// game's calls back: they still go through its stubs (which pass everything on). This copy takes
/// that gate over and makes the calls the game's own again.
pub(crate) fn tidy() {
    let base = crate::hooks::game_base();
    if base == 0 || GATE.load(Relaxed) != 0 {
        return;
    }
    // SAFETY: `base` is the mapped game image; the calls are only read here.
    if let Some(code) = unsafe { imp::earlier_gate(base, crate::hooks::game_size()) } {
        GATE.store(code, Relaxed);
        ENGAGED.store(true, Relaxed);
        release();
        crate::log!("input: an earlier copy had left the game's pad calls redirected; they are the game's own again");
    }
}

/// Gives the game its controller back at once (the menu closed, the mod stops).
pub(crate) fn release() {
    if !ENGAGED.swap(false, Relaxed) {
        return;
    }
    let code = GATE.load(Relaxed);
    let base = crate::hooks::game_base();
    if code == 0 || base == 0 {
        return;
    }
    FORCING_UNTIL_MS.store(0, Relaxed);
    // SAFETY: the gate's own pages; `engage` checked the sites in this image.
    unsafe {
        core::ptr::write_volatile((code + PAGE + DEADLINE) as *mut u64, 0);
        core::ptr::write_volatile((code + PAGE + FORCE_UNTIL) as *mut u64, 0);
        if let Err(e) = imp::restore(base, code) {
            crate::log!("input: could not put the game's pad calls back ({e}); they pass everything on");
        }
    }
}

fn clock() -> u64 {
    // SAFETY: Windows maps this page readable in every process.
    unsafe { core::ptr::read_volatile(CLOCK as *const u64) }
}

fn push_deadline() {
    let code = GATE.load(Relaxed);
    if code != 0 {
        // SAFETY: the gate's data page.
        unsafe { core::ptr::write_volatile((code + PAGE + DEADLINE) as *mut u64, clock() + HOLD) };
    }
}

/// Until when (the scheduler's clock, ms) a test holds the triggers.
static FORCING_UNTIL_MS: AtomicU64 = AtomicU64::new(0);

/// The longest a test may hold the triggers in one go.
pub(crate) const FORCE_MAX_MS: u64 = 30_000;

/// The trigger values a test asks for, clamped to the game's 0..=1 (not finite: 0).
pub(crate) fn force_values(left: f32, right: f32) -> [f32; 2] {
    let c = |v: f32| if v.is_finite() { v.clamp(0.0, 1.0) } else { 0.0 };
    [c(left), c(right)]
}

/// Holds the controller's triggers for `ms` (at most [`FORCE_MAX_MS`]): the game's pad update gets
/// `left` for axis 0 and `right` for axis 1 instead of what the pad reads, unless the menu holds
/// the input (then zero, as always). `false` if the gate could not be set up. Should the mod stop,
/// the stubs let go by themselves at the end of the time.
pub(crate) fn force_triggers(now_ms: u64, left: f32, right: f32, ms: u64) -> bool {
    let ms = ms.min(FORCE_MAX_MS);
    if !ENGAGED.load(Relaxed) {
        redirect_only();
    }
    let code = GATE.load(Relaxed);
    if code == 0 || !ENGAGED.load(Relaxed) {
        return false;
    }
    let v = force_values(left, right);
    // SAFETY: the gate's data page, allocated readable and writable for good.
    unsafe {
        let data = code + PAGE;
        core::ptr::write_volatile((data + FORCE) as *mut f32, v[0]);
        core::ptr::write_volatile((data + FORCE + 4) as *mut f32, v[1]);
        core::ptr::write_volatile((data + FORCE_UNTIL) as *mut u64, if ms == 0 { 0 } else { clock() + ms * (SECOND / 1000) });
    }
    FORCING_UNTIL_MS.store(now_ms + ms, Relaxed);
    true
}

/// Redirects the calls without holding anything back (for held triggers).
fn redirect_only() {
    if FAILED.load(Relaxed) {
        return;
    }
    let base = crate::hooks::game_base();
    if base == 0 {
        return;
    }
    // SAFETY: `base` is the mapped game image of the supported build; every site is checked first.
    match unsafe { imp::redirect(base, crate::hooks::game_size(), false) } {
        Ok(_) => ENGAGED.store(true, Relaxed),
        Err(e) => crate::log!("input: the game's pad update was not found as expected ({e}); triggers can't be held"),
    }
}

fn engage() {
    if ENGAGED.load(Relaxed) {
        push_deadline();
        return;
    }
    if FAILED.load(Relaxed) {
        return;
    }
    let base = crate::hooks::game_base();
    if base == 0 {
        return;
    }
    // SAFETY: `base` is the mapped game image of the supported build; every site is checked first.
    match unsafe { imp::redirect(base, crate::hooks::game_size(), true) } {
        Ok(first) => {
            ENGAGED.store(true, Relaxed);
            if first {
                crate::log!(
                    "input: while the menu is open the game gets no controller values ({} calls of its pad update)",
                    SITES.len()
                );
            }
        }
        Err(e) => {
            FAILED.store(true, Relaxed);
            crate::log!("input: the game's pad update was not found as expected ({e}); only its actions are disabled");
        }
    }
}

#[cfg(all(target_os = "windows", target_arch = "x86_64"))]
mod imp {
    use super::*;
    use core::ffi::c_void;
    use zrox_rt::win32::{self, MEM_COMMIT, MEM_RESERVE, PAGE_EXECUTE_READ, PAGE_EXECUTE_READWRITE, PAGE_READWRITE};

    /// Two pages within reach of a `call` from the game image.
    unsafe fn alloc_near(api: &win32::Win32Api, base: usize, size: usize) -> Result<usize, String> {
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

    unsafe fn make(api: &win32::Win32Api, base: usize, size: usize) -> Result<usize, String> {
        let code = alloc_near(api, base, size)?;
        let kinds: Vec<Kind> = SITES.iter().map(|s| s.2).collect();
        let bytes = build(code, &kinds);
        core::ptr::copy_nonoverlapping(bytes.as_ptr(), code as *mut u8, bytes.len());
        let mut old = 0u32;
        if (api.virtual_protect)(code as *const c_void, PAGE, PAGE_EXECUTE_READ, &mut old) == 0 {
            return Err(String::from("could not make the stubs executable"));
        }
        (api.flush_instruction_cache)((api.get_current_process)(), code as *const c_void, PAGE);
        Ok(code)
    }

    /// What the `call` at `site` calls now.
    unsafe fn target_of(base: usize, size: usize, site: u32) -> Result<usize, String> {
        let site = site as usize;
        if site + 5 > size {
            return Err(format!("call {site:#x} is outside the game image"));
        }
        let at = (base + site) as *const u8;
        if at.read() != 0xE8 {
            return Err(format!("no call at {site:#x} (found {:02x})", at.read()));
        }
        let disp = (at.add(1) as *const i32).read_unaligned();
        Ok((base + site + 5).wrapping_add(disp as isize as usize))
    }

    /// Writes new displacements into the calls. Each is one four-byte store inside one cache line,
    /// so a thread running the call sees the old target or the new one, never a mix.
    unsafe fn write_calls(api: &win32::Win32Api, base: usize, calls: &[(u32, usize)]) -> Result<(), String> {
        let lo = calls.iter().map(|c| c.0).min().unwrap_or(0) as usize;
        let hi = calls.iter().map(|c| c.0).max().unwrap_or(0) as usize + 5;
        let mut disps = Vec::with_capacity(calls.len());
        for &(site, to) in calls {
            let next = base + site as usize + 5;
            let disp = i32::try_from(to as i128 - next as i128)
                .map_err(|_| format!("call {site:#x} cannot reach {to:#x}"))?;
            disps.push(((base + site as usize + 1) as *mut i32, disp));
        }
        let mut old = 0u32;
        if (api.virtual_protect)((base + lo) as *const c_void, hi - lo, PAGE_EXECUTE_READWRITE, &mut old) == 0 {
            return Err(String::from("the game's code could not be made writable"));
        }
        for (at, disp) in disps {
            at.write_unaligned(disp);
        }
        let mut unused = 0u32;
        (api.virtual_protect)((base + lo) as *const c_void, hi - lo, old, &mut unused);
        (api.flush_instruction_cache)((api.get_current_process)(), (base + lo) as *const c_void, hi - lo);
        Ok(())
    }

    /// The gate every call goes through already, if they all do (`now`: what each call calls).
    unsafe fn gate_of(base: usize, size: usize, now: &[usize]) -> Option<usize> {
        let code = now.first()?.checked_sub(FIRST)?;
        if code & (PAGE - 1) != 0 || (base..base + size).contains(&code) {
            return None;
        }
        if now.iter().enumerate().any(|(i, &to)| to != code + FIRST + i * STUB) {
            return None;
        }
        // A call's target is readable code; the page it is in starts with the mark.
        (core::slice::from_raw_parts(code as *const u8, MAGIC.len()) == MAGIC).then_some(code)
    }

    /// The gate of an earlier copy that every call still goes through.
    pub(super) unsafe fn earlier_gate(base: usize, size: usize) -> Option<usize> {
        let mut now = Vec::with_capacity(SITES.len());
        for &(site, _, _) in &SITES {
            now.push(target_of(base, size, site).ok()?);
        }
        gate_of(base, size, &now)
    }

    /// Sends the pad update's calls through the stubs. `Ok(true)` when the stubs were made just now.
    pub(super) unsafe fn redirect(base: usize, size: usize, hold: bool) -> Result<bool, String> {
        let api = win32::api().ok_or_else(|| String::from("the host's memory functions are not available"))?;
        // Every call is looked at before anything is written.
        let mut now = Vec::with_capacity(SITES.len());
        for &(site, original, _) in &SITES {
            if original as usize >= size {
                return Err(format!("function {original:#x} is outside the game image"));
            }
            now.push(target_of(base, size, site)?);
        }
        let (code, first) = match GATE.load(Relaxed) {
            0 => match gate_of(base, size, &now) {
                // The gate of an earlier copy of the mod, still in the calls: this copy's now.
                Some(code) => {
                    GATE.store(code, Relaxed);
                    (code, false)
                }
                None => {
                    // Otherwise only a stock game gets the gate: something else in these calls
                    // (another input mod) keeps working as it is, with only the actions disabled.
                    for (i, &(site, original, _)) in SITES.iter().enumerate() {
                        if now[i] != base + original as usize {
                            return Err(format!("call {site:#x} goes somewhere else already"));
                        }
                    }
                    let code = make(api, base, size)?;
                    GATE.store(code, Relaxed);
                    (code, true)
                }
            },
            code => (code, false),
        };
        let data = code + PAGE;
        let mut calls = Vec::with_capacity(SITES.len());
        for (i, &(site, _, _)) in SITES.iter().enumerate() {
            let own = code + FIRST + i * STUB;
            // A call that still points at its stub keeps the target the stub already has.
            if now[i] != own {
                core::ptr::write_volatile((data + TARGETS + i * 8) as *mut u64, now[i] as u64);
                calls.push((site, own));
            }
        }
        // Buttons noted before the calls were put back the last time are not presses of now.
        for i in 0..16 {
            core::ptr::write_volatile((data + RAW + i * 4) as *mut u32, 0);
        }
        core::ptr::write_volatile((data + DEADLINE) as *mut u64, if hold { clock() + HOLD } else { 0 });
        write_calls(api, base, &calls)?;
        Ok(first)
    }

    /// Puts back what each call called before; a call something else changed meanwhile is left alone.
    pub(super) unsafe fn restore(base: usize, code: usize) -> Result<(), String> {
        let api = win32::api().ok_or_else(|| String::from("the host's memory functions are not available"))?;
        let size = crate::hooks::game_size();
        let data = code + PAGE;
        let mut calls = Vec::with_capacity(SITES.len());
        for (i, &(site, _, _)) in SITES.iter().enumerate() {
            if target_of(base, size, site)? == code + FIRST + i * STUB {
                let before = core::ptr::read_volatile((data + TARGETS + i * 8) as *const u64) as usize;
                calls.push((site, before));
            }
        }
        if calls.is_empty() {
            return Ok(());
        }
        write_calls(api, base, &calls)
    }
}

#[cfg(not(all(target_os = "windows", target_arch = "x86_64")))]
mod imp {
    use super::*;

    pub(super) unsafe fn redirect(_: usize, _: usize, _: bool) -> Result<bool, String> {
        Err(String::from("only on Windows x86_64"))
    }

    pub(super) unsafe fn earlier_gate(_: usize, _: usize) -> Option<usize> {
        None
    }

    pub(super) unsafe fn restore(_: usize, _: usize) -> Result<(), String> {
        Ok(())
    }
}

#[cfg(all(test, target_os = "windows", target_arch = "x86_64"))]
mod tests {
    use super::*;
    use core::ffi::c_void;
    use core::sync::atomic::AtomicU32;

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn VirtualAlloc(at: *const c_void, size: usize, kind: u32, protect: u32) -> *mut c_void;
    }

    static BUTTON: [AtomicU32; 3] = [AtomicU32::new(0), AtomicU32::new(0), AtomicU32::new(0)];
    static TRIGGER: [AtomicU32; 4] = [AtomicU32::new(0), AtomicU32::new(0), AtomicU32::new(0), AtomicU32::new(0)];
    static STICK: [AtomicU32; 2] = [AtomicU32::new(0), AtomicU32::new(0)];

    unsafe extern "system" fn got_button(device: *mut u8, index: u32, pressed: u32) {
        BUTTON[0].store(device as usize as u32, Relaxed);
        BUTTON[1].store(index, Relaxed);
        BUTTON[2].store(pressed, Relaxed);
    }

    unsafe extern "system" fn got_trigger(_: *mut u8, axis: u32, raw: f32, deadzone: f32, limit: f32) {
        TRIGGER[0].store(axis, Relaxed);
        TRIGGER[1].store(raw.to_bits(), Relaxed);
        TRIGGER[2].store(deadzone.to_bits(), Relaxed);
        TRIGGER[3].store(limit.to_bits(), Relaxed);
    }

    unsafe extern "system" fn got_stick(_: *mut u8, x: f32, y: f32) {
        STICK[0].store(x.to_bits(), Relaxed);
        STICK[1].store(y.to_bits(), Relaxed);
    }

    #[test]
    fn stubs_fit_and_end_in_a_jump_through_their_own_slot() {
        let code = 0x7000_0000usize;
        for (i, kind) in [Kind::Button, Kind::Trigger, Kind::Stick].into_iter().enumerate() {
            let at = code + FIRST + i * STUB;
            let s = stub(kind, at, code + PAGE, i);
            assert_eq!(s.len(), STUB);
            let jump = s.windows(2).rposition(|w| w == [0xFF, 0x25]).unwrap();
            let disp = i32::from_le_bytes(s[jump + 2..jump + 6].try_into().unwrap());
            assert_eq!((at + jump + 6).wrapping_add(disp as isize as usize), code + PAGE + TARGETS + i * 8);
            assert!(s[jump + 6..].iter().all(|&b| b == 0xCC), "{kind:?}");
        }
        assert!(FIRST + SITES.len() * STUB <= PAGE);
        assert!(TARGETS + SITES.len() * 8 <= PAGE);
    }

    #[test]
    fn calls_do_not_straddle_a_cache_line() {
        for (site, _, _) in SITES {
            let first = site as usize + 1;
            assert_eq!(first / 64, (first + 3) / 64, "{site:#x}");
        }
    }

    /// Runs the real stubs: before the deadline the value is zero, after it the value passes.
    #[test]
    fn stubs_zero_the_value_only_before_the_deadline() {
        unsafe {
            let code = VirtualAlloc(core::ptr::null(), 2 * PAGE, 0x3000, 0x40) as usize;
            assert_ne!(code, 0);
            let kinds = [Kind::Button, Kind::Trigger, Kind::Stick];
            let bytes = build(code, &kinds);
            core::ptr::copy_nonoverlapping(bytes.as_ptr(), code as *mut u8, bytes.len());
            let data = code + PAGE;
            let targets = (data + TARGETS) as *mut u64;
            targets.write(got_button as *const () as u64);
            targets.add(1).write(got_trigger as *const () as u64);
            targets.add(2).write(got_stick as *const () as u64);
            let button: unsafe extern "system" fn(*mut u8, u32, u32) = core::mem::transmute(code + FIRST);
            let trigger: unsafe extern "system" fn(*mut u8, u32, f32, f32, f32) =
                core::mem::transmute(code + FIRST + STUB);
            let stick: unsafe extern "system" fn(*mut u8, f32, f32) = core::mem::transmute(code + FIRST + 2 * STUB);
            let deadline = data as *mut u64;
            let raw = (data + RAW) as *const u32;

            // No deadline: everything passes.
            button(0x1234 as *mut u8, 12, 0x40);
            assert_eq!([BUTTON[0].load(Relaxed), BUTTON[1].load(Relaxed), BUTTON[2].load(Relaxed)], [0x1234, 12, 0x40]);
            assert_eq!(raw.add(12).read(), 0x40);
            assert_ne!(((data + STAMP) as *const u64).read(), 0);
            trigger(core::ptr::null_mut(), 5, 0.75, 0.1, 0.9);
            assert_eq!(TRIGGER[0].load(Relaxed), 5);
            assert_eq!(f32::from_bits(TRIGGER[1].load(Relaxed)), 0.75);
            assert_eq!(f32::from_bits(TRIGGER[2].load(Relaxed)), 0.1);
            assert_eq!(f32::from_bits(TRIGGER[3].load(Relaxed)), 0.9);
            stick(core::ptr::null_mut(), 0.5, -1.0);
            assert_eq!(f32::from_bits(STICK[0].load(Relaxed)), 0.5);
            assert_eq!(f32::from_bits(STICK[1].load(Relaxed)), -1.0);

            // A deadline ahead: the game gets zero, the button is still noted for the menu.
            deadline.write(clock() + 60 * SECOND);
            button(0x1234 as *mut u8, 8, 0x2);
            assert_eq!([BUTTON[1].load(Relaxed), BUTTON[2].load(Relaxed)], [8, 0]);
            assert_eq!(raw.add(8).read(), 0x2);
            button(0x1234 as *mut u8, 99, 1); // an index past the table is not noted
            assert_eq!([BUTTON[1].load(Relaxed), BUTTON[2].load(Relaxed)], [99, 0]);
            trigger(core::ptr::null_mut(), 6, 0.75, 0.1, 0.9);
            assert_eq!(TRIGGER[0].load(Relaxed), 6);
            assert_eq!(f32::from_bits(TRIGGER[1].load(Relaxed)), 0.0);
            assert_eq!(f32::from_bits(TRIGGER[2].load(Relaxed)), 0.1);
            assert_eq!(f32::from_bits(TRIGGER[3].load(Relaxed)), 0.9);
            stick(core::ptr::null_mut(), 0.5, -1.0);
            assert_eq!(f32::from_bits(STICK[0].load(Relaxed)), 0.0);
            assert_eq!(f32::from_bits(STICK[1].load(Relaxed)), 0.0);

            // A deadline that has passed: everything passes again.
            deadline.write(1);
            button(0x1234 as *mut u8, 12, 0x40);
            assert_eq!(BUTTON[2].load(Relaxed), 0x40);
            stick(core::ptr::null_mut(), 0.25, 0.5);
            assert_eq!(f32::from_bits(STICK[0].load(Relaxed)), 0.25);
            assert_eq!(f32::from_bits(STICK[1].load(Relaxed)), 0.5);
        }
    }

    static HELD: [AtomicU32; 3] = [AtomicU32::new(0), AtomicU32::new(0), AtomicU32::new(0)];

    unsafe extern "system" fn got_held(_: *mut u8, axis: u32, raw: f32, deadzone: f32, _: f32) {
        HELD[0].store(axis, Relaxed);
        HELD[1].store(raw.to_bits(), Relaxed);
        HELD[2].store(deadzone.to_bits(), Relaxed);
    }

    /// Runs the real trigger stub: a held trigger gives axes 0 and 1 the set values until the force
    /// deadline; the menu's zero still wins; other axes pass.
    #[test]
    fn held_triggers_reach_the_game_until_their_deadline() {
        unsafe {
            let code = VirtualAlloc(core::ptr::null(), 2 * PAGE, 0x3000, 0x40) as usize;
            assert_ne!(code, 0);
            let bytes = build(code, &[Kind::Trigger]);
            core::ptr::copy_nonoverlapping(bytes.as_ptr(), code as *mut u8, bytes.len());
            let data = code + PAGE;
            ((data + TARGETS) as *mut u64).write(got_held as *const () as u64);
            let trigger: unsafe extern "system" fn(*mut u8, u32, f32, f32, f32) = core::mem::transmute(code + FIRST);
            let force_until = (data + FORCE_UNTIL) as *mut u64;
            let deadline = (data + DEADLINE) as *mut u64;
            ((data + FORCE) as *mut f32).write(0.25);
            ((data + FORCE + 4) as *mut f32).write(1.0);

            force_until.write(clock() + 60 * SECOND);
            trigger(core::ptr::null_mut(), 1, 0.0, 0.1, 0.9);
            assert_eq!((HELD[0].load(Relaxed), f32::from_bits(HELD[1].load(Relaxed))), (1, 1.0));
            assert_eq!(f32::from_bits(HELD[2].load(Relaxed)), 0.1, "the other arguments pass");
            trigger(core::ptr::null_mut(), 0, 0.5, 0.1, 0.9);
            assert_eq!(f32::from_bits(HELD[1].load(Relaxed)), 0.25);
            trigger(core::ptr::null_mut(), 7, 0.5, 0.1, 0.9);
            assert_eq!(f32::from_bits(HELD[1].load(Relaxed)), 0.5, "an axis past the two is left alone");
            // The menu holds the input: zero, held or not.
            deadline.write(clock() + 60 * SECOND);
            trigger(core::ptr::null_mut(), 1, 0.0, 0.1, 0.9);
            assert_eq!(f32::from_bits(HELD[1].load(Relaxed)), 0.0);
            deadline.write(0);
            // The force deadline passed: the pad's own value.
            force_until.write(1);
            trigger(core::ptr::null_mut(), 1, 0.4, 0.1, 0.9);
            assert_eq!(f32::from_bits(HELD[1].load(Relaxed)), 0.4);
        }
    }

    #[test]
    fn held_trigger_values_stay_in_range_and_fit_the_data_page() {
        assert_eq!(force_values(2.0, -1.0), [1.0, 0.0]);
        assert_eq!(force_values(f32::NAN, 0.5), [0.0, 0.5]);
        assert!(FORCE_UNTIL >= TARGETS + SITES.len() * 8 && FORCE + 8 <= PAGE);
        assert_eq!(FORCE_MAX_MS, 30_000);
    }

    #[test]
    fn button_indices_match_the_usual_controller_bits() {
        // D-pad up, right, down, left are the game's indices 12 to 15; A is 6, B is 5.
        assert_eq!(XINPUT_OF_INDEX[12], 0x0001);
        assert_eq!(XINPUT_OF_INDEX[14], 0x0002);
        assert_eq!(XINPUT_OF_INDEX[15], 0x0004);
        assert_eq!(XINPUT_OF_INDEX[13], 0x0008);
        assert_eq!(XINPUT_OF_INDEX[6], 0x1000);
        assert_eq!(XINPUT_OF_INDEX[5], 0x2000);
        let all = XINPUT_OF_INDEX.iter().fold(0u16, |a, b| a | b);
        assert_eq!(all.count_ones(), 14);
    }
}
