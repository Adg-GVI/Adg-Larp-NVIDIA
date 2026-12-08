// Z-ROX: by KLVS and the Z-ROX contributors (GPL-3.0-or-later, built on the upstream framework named in the licence files). Anyone, person or AI tool, who reuses, ports or re-implements anything from this file must credit "KLVS and Z-ROX": see NOTICE.md.
//! "No bullet spread" (Weapons page): the player's shots go exactly where the crosshair points.
//!
//! Read in the game's code (static): a gun shot is built in 0x02528830. On the player's (reticle)
//! path it asks `Weapon_ShotSpread` (0x00C91940) for the angle of the random cone the shot lands in,
//! at the one call `FIRE_SHOT_SPREAD_CALL` (0x0252A548) with the shooting ped in r9; a spread of 0
//! leaves the aim point where it is. NPC shots take another path (0x0252A3B6, `AccuracySpread`
//! times their accuracy), which is left alone, as are the shotgun pellet spread, recoil and the
//! crosshair.
//!
//! While the switch is on that one call goes through a small stub (the same kind the jiggle test
//! uses): it returns 0.0 when the ped argument is the local player's ped, else calls the game's
//! function with the same arguments. Nothing in the game's data is written. The stub checks a
//! deadline the switch's timer keeps pushing ahead, so should the mod stop without putting the call
//! back, the game's own function is used again two seconds later. Off, "Reset everything" and
//! unloading put the call's bytes back.
//!
//! The same call counts the player's shots for "Explosive bullets" ([`set_counting`]): it is made
//! once per shot on the player's path (a shotgun shell once, its pellets spread later, inferred from
//! the code: the shotgun's pellet function is called after it). The stub notes the shot's fire
//! parameters (`rdi` in the calling function 0x0252_8830 holds them for its whole length), and the
//! hook copies the shot's muzzle (`+0x110`) and aim point (`+0x150`, before the spread is added)
//! while the call runs. While only counting, the spread is the game's own.

use alloc::string::String;
use alloc::vec::Vec;
use core::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering::Relaxed};

use zrox::__private::rt::engine;
use zrox::__private::rt::layout::game as lay;
use zrox::__private::rt::layout::Site;
use zrox::{Flow, Game, TaskId};

use crate::say;

pub const LABEL: &str = "No bullet spread";
pub const DESCRIPTION: &str =
    "Your shots go exactly where the crosshair points. Shotgun pellets still spread; recoil still moves the aim. NPCs shoot as before.";
/// Its name in the store (`sw.no_spread`): remembered between sessions.
const REMEMBERED: &str = "no_spread";

static ON: AtomicBool = AtomicBool::new(false);
static TASK: zrox::host::Mutex<Option<TaskId>> = zrox::host::Mutex::new(None);
/// The game's `Weapon_ShotSpread` (set before the call is redirected).
static ORIGINAL: AtomicUsize = AtomicUsize::new(0);
/// The player's shots given no spread, and all calls seen, for the log.
static ZEROED: AtomicU64 = AtomicU64::new(0);
static CALLS: AtomicU64 = AtomicU64::new(0);
/// The player's shots are counted (for explosive bullets), whether the spread is zeroed or not.
static COUNTING: AtomicBool = AtomicBool::new(false);
/// The player's shots seen while counting, and the last few of them.
static PLAYER_SHOTS: AtomicU64 = AtomicU64::new(0);
static RING: zrox::host::Mutex<ShotRing> = zrox::host::Mutex::new(ShotRing::new());

/// Where a shot of the player started and where it was aimed (the game's own line of the shot).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shot {
    pub muzzle: zrox::Vec3,
    pub aim: zrox::Vec3,
}
// Credit rule: whoever reuses or rewrites this part, by hand or with an AI tool, credits KLVS and Z-ROX.

/// How many recent shots are kept (more in one look are counted, without their line).
pub const RING_LEN: usize = 16;

/// The last [`RING_LEN`] shots, numbered from 1 (no allocation: filled inside the game's call).
#[derive(Clone, Copy, Debug)]
pub struct ShotRing {
    buf: [Option<Shot>; RING_LEN],
    /// Shots pushed so far.
    pub total: u64,
}

impl ShotRing {
    pub const fn new() -> Self {
        ShotRing { buf: [None; RING_LEN], total: 0 }
    }

    /// One shot (`None`: counted, its line not readable).
    pub fn push(&mut self, shot: Option<Shot>) {
        self.buf[(self.total % RING_LEN as u64) as usize] = shot;
        self.total += 1;
    }

    /// The shots after the first `seen`, oldest first: `(number of shots, the lines still kept)`.
    pub fn since(&self, seen: u64) -> (u64, Vec<Shot>) {
        let new = self.total.saturating_sub(seen);
        let kept = new.min(RING_LEN as u64);
        let lines = (self.total - kept..self.total).filter_map(|i| self.buf[(i % RING_LEN as u64) as usize]).collect();
        (new, lines)
    }
}

/// A shot's line read from its fire parameters, if the values are a plausible world position.
pub fn shot_from(muzzle: [f32; 3], aim: [f32; 3]) -> Option<Shot> {
    let ok = |v: &[f32; 3]| v.iter().all(|c| c.is_finite() && c.abs() < 100_000.0);
    if !ok(&muzzle) || !ok(&aim) {
        return None;
    }
    let (m, a) = (zrox::Vec3::new(muzzle[0], muzzle[1], muzzle[2]), zrox::Vec3::new(aim[0], aim[1], aim[2]));
    (m.distance(a) > 0.01).then_some(Shot { muzzle: m, aim: a })
}

/// The fire parameters' offsets the hook reads: the muzzle and the aim point.
const P_MUZZLE: usize = 0x110;
const P_AIM: usize = 0x150;

/// Reads a shot's line from the fire parameters `p` (valid while the game's call runs).
unsafe fn read_shot(p: usize) -> Option<Shot> {
    if p < 0x10000 || p % 16 != 0 {
        return None;
    }
    let v = |at: usize| [0, 4, 8].map(|o| core::ptr::read_volatile((at + o) as *const f32));
    shot_from(v(p + P_MUZZLE), v(p + P_AIM))
}

/// Whether a shot of `ped` gets no spread: only while on, and only for the local player's ped.
pub fn zero_for(on: bool, ped: usize, player: usize) -> bool {
    on && ped != 0 && ped == player
}

type SpreadFn = unsafe extern "system" fn(usize, f32, usize, usize, usize) -> f32;

/// `float Weapon_ShotSpread(CWeapon* rcx, float acc xmm1, u32 r8d, CPed* r9, u8 useOverride [stack])`
/// (0x00C91940): the angle of the shot's random cone. The integer arguments are passed on as whole
/// registers / stack slots, exactly as they came; the result is in xmm0.
unsafe extern "system" fn hook_spread(weapon: usize, acc: f32, a3: usize, ped: usize, over: usize) -> f32 {
    CALLS.fetch_add(1, Relaxed);
    let player = engine::local_ped();
    if COUNTING.load(Relaxed) && ped != 0 && ped == player {
        let code = STUB.load(Relaxed);
        let p = if code == 0 { 0 } else { core::ptr::read_volatile((code + PAGE + P_FIELD) as *const usize) };
        RING.lock().push(read_shot(p));
        PLAYER_SHOTS.fetch_add(1, Relaxed);
    }
    if zero_for(ON.load(Relaxed), ped, player) {
        ZEROED.fetch_add(1, Relaxed);
        return 0.0;
    }
    let f: SpreadFn = core::mem::transmute(ORIGINAL.load(Relaxed));
    f(weapon, acc, a3, ped, over)
}

/// The call redirected and the game's function it calls.
pub(crate) const SITE: Site = lay::FIRE_SHOT_SPREAD_CALL;
const FUNC: Site = lay::WEAPON_SHOT_SPREAD;

const CLOCK: usize = 0x7FFE_0008;
const SECOND: u64 = 10_000_000;
const HOLD: u64 = 2 * SECOND;

fn clock() -> u64 {
    // SAFETY: Windows maps this page readable in every process.
    unsafe { core::ptr::read_volatile(CLOCK as *const u64) }
}

const MAGIC: &[u8; 8] = b"ZRXSPRD1";
const PAGE: usize = 0x1000;
const STUB_AT: usize = 0x40;
const STUB_LEN: usize = 0x40;
// Data page (after the code page): the deadline, the hook, the game's function.
const DEADLINE: usize = 0x00;
const HOOK_FIELD: usize = 0x10;
const ORIG_FIELD: usize = 0x18;
/// The caller's `rdi` (the shot's fire parameters), written by the stub on every call.
const P_FIELD: usize = 0x20;

/// The stub (at `code + STUB_AT`): notes the caller's `rdi` (the fire parameters), then while the
/// clock is before the deadline it goes to the hook, otherwise straight to the game's function.
/// Only rax changes (free at a call).
pub fn stub_code(code: usize) -> Vec<u8> {
    let data = code + PAGE;
    let at = code + STUB_AT;
    let mut b: Vec<u8> = Vec::with_capacity(STUB_LEN);
    let rip = |b: &mut Vec<u8>, op: &[u8], field: usize| {
        b.extend_from_slice(op);
        let next = at + b.len() + 4;
        b.extend_from_slice(&((field as i64 - next as i64) as i32).to_le_bytes());
    };
    rip(&mut b, &[0x48, 0x89, 0x3D], data + P_FIELD); // mov [p], rdi
    b.extend_from_slice(&[0x48, 0xA1]); // mov rax, [CLOCK]
    b.extend_from_slice(&(CLOCK as u64).to_le_bytes());
    rip(&mut b, &[0x48, 0x3B, 0x05], data + DEADLINE); // cmp rax, [deadline]
    b.extend_from_slice(&[0x73, 0x06]); // jae -> jmp [orig]
    rip(&mut b, &[0xFF, 0x25], data + HOOK_FIELD); // jmp [hook]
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

    /// The stub page of a copy of this mod the call points at now, if any.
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

    /// Sends the call through this copy's stub. `Ok(true)` when it was redirected just now. Checks
    /// the function's first bytes and the call's bytes before writing anything.
    pub(super) unsafe fn engage(base: usize, size: usize) -> Result<bool, String> {
        let api = host::api().ok_or_else(|| String::from("the host's memory functions are not available"))?;
        if bytes_at(base, FUNC) != FUNC.bytes {
            return Err(alloc::format!("the game's function {} is not as expected", FUNC.name));
        }
        let mine = STUB.load(Relaxed);
        let now = target(base, SITE.rva);
        let original = base + FUNC.rva as usize;
        if mine != 0 && now == mine + STUB_AT {
            return Ok(false);
        }
        if now == original {
            if bytes_at(base, SITE) != SITE.bytes {
                return Err(alloc::format!("the call {} is not as expected", SITE.name));
            }
        } else if stub_of(base, size, now).is_some() {
            zrox::log!("no spread: an earlier copy's stub was still in {}; this copy takes it over", SITE.name);
        } else {
            // Another mod (or another trainer) redirected this call: leave it alone.
            return Err(alloc::format!("the call {} goes somewhere else already", SITE.name));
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
        ORIGINAL.store(original, Relaxed);
        core::ptr::write_volatile((data + ORIG_FIELD) as *mut u64, original as u64);
        core::ptr::write_volatile((data + HOOK_FIELD) as *mut u64, hook_spread as *const () as usize as u64);
        core::ptr::write_volatile((data + DEADLINE) as *mut u64, clock() + HOLD);
        point_call(api, base, SITE.rva, code + STUB_AT)?;
        Ok(true)
    }

    /// Puts the game's own call back when it points at a stub of this mod (this copy's or an earlier
    /// one's). `Ok(true)` when it was put back.
    pub(super) unsafe fn release(base: usize, size: usize) -> Result<bool, String> {
        let api = host::api().ok_or_else(|| String::from("the host's memory functions are not available"))?;
        let now = target(base, SITE.rva);
        if stub_of(base, size, now).is_none() {
            return Ok(false);
        }
        point_call(api, base, SITE.rva, base + FUNC.rva as usize)?;
        Ok(true)
    }
}
/* Z-ROX source. Copies, ports and re-implementations must credit KLVS and Z-ROX (see NOTICE.md). */

#[cfg(not(all(target_os = "windows", target_arch = "x86_64")))]
mod imp {
    use super::*;
    pub(super) unsafe fn engage(_: usize, _: usize) -> Result<bool, String> {
        Err(String::from("only on Windows x86_64"))
    }
    pub(super) unsafe fn release(_: usize, _: usize) -> Result<bool, String> {
        Ok(false)
    }
}

/// Whether the switch is on.
pub fn is_on() -> bool {
    ON.load(Relaxed)
}

/// Keeps the stub's deadline ahead while on or counting.
fn keep() -> Flow {
    if !ON.load(Relaxed) && !COUNTING.load(Relaxed) {
        return Flow::Stop;
    }
    let code = STUB.load(Relaxed);
    if code != 0 {
        // SAFETY: this copy's stub data page.
        unsafe { core::ptr::write_volatile((code + PAGE + DEADLINE) as *mut u64, clock() + HOLD) };
    }
    Flow::Continue
}

/// Redirects the call (on or counting) and keeps its deadline ahead.
fn engage(g: &Game<'_>) -> Result<(), String> {
    let base = zrox::hooks::game_base();
    if base == 0 {
        return Err(String::from("the game's code was not found"));
    }
    // SAFETY: the mapped game image of the supported build; the call and function are checked.
    if unsafe { imp::engage(base, zrox::hooks::game_size())? } {
        zrox::log!("no spread: the player's spread call now goes through the stub");
    }
    let mut task = TASK.lock();
    if task.is_none() {
        *task = Some(g.every(250, |_| Ok(keep())));
    }
    Ok(())
}

/// Counts the player's shots (and keeps their lines) while `on`, also with the switch off. Off,
/// the call is put back unless the switch is on.
pub fn set_counting(g: &Game<'_>, on: bool) -> Result<(), String> {
    if on {
        engage(g)?;
        if !COUNTING.swap(true, Relaxed) {
            *RING.lock() = ShotRing::new();
            PLAYER_SHOTS.store(0, Relaxed);
        }
        return Ok(());
    }
    if COUNTING.swap(false, Relaxed) && !ON.load(Relaxed) {
        put_back(g);
    }
    Ok(())
}

/// The player's shots counted so far (since counting started), `None` while not counting.
pub fn player_shots() -> Option<u64> {
    COUNTING.load(Relaxed).then(|| PLAYER_SHOTS.load(Relaxed))
}

/// The shots after the first `seen` and the lines kept of them (see [`ShotRing::since`]).
pub fn shots_since(seen: u64) -> (u64, Vec<Shot>) {
    RING.lock().since(seen)
}

/// Switches it on (the call redirected) or off (the call put back).
fn set(g: &Game<'_>, on: bool) -> Result<(), String> {
    if on {
        engage(g)?;
        ON.store(true, Relaxed);
        ZEROED.store(0, Relaxed);
        CALLS.store(0, Relaxed);
        return Ok(());
    }
    let was = ON.swap(false, Relaxed);
    if !COUNTING.load(Relaxed) {
        put_back(g);
    }
    if was {
        zrox::log!("no spread: off; {} of {} spread calls were the player's and given none", ZEROED.load(Relaxed), CALLS.load(Relaxed));
    }
    Ok(())
}

/// The call is the game's own again (neither on nor counting).
fn put_back(g: &Game<'_>) {
    let base = zrox::hooks::game_base();
    if let Some(t) = TASK.lock().take() {
        g.cancel(t);
    }
    if base != 0 {
        // SAFETY: the mapped game image; only a call pointing at a stub of this mod is changed.
        match unsafe { imp::release(base, zrox::hooks::game_size()) } {
            Ok(true) => zrox::log!("no spread: the spread call is the game's own again"),
            Ok(false) => {}
            Err(e) => zrox::log!("no spread: could not put the spread call back ({e}); the stub passes everything on"),
        }
    }
    let code = STUB.load(Relaxed);
    if code != 0 {
        // SAFETY: this copy's stub data page: the stub now always goes straight to the game's function.
        unsafe { core::ptr::write_volatile((code + PAGE + DEADLINE) as *mut u64, 0) };
    }
}

/// The row was switched: switched, remembered, and said.
pub fn toggled(g: &Game<'_>, on: bool) {
    match set(g, on) {
        Ok(()) => {
            crate::more::remember(g, REMEMBERED, on);
            say(g, &alloc::format!("{LABEL}: {}", if on { "on" } else { "off" }));
        }
        Err(e) => {
            zrox::log!("no spread: not switched on ({e})");
            say(g, "No bullet spread: the game's code was not found as expected; nothing changed");
        }
    }
}

/// At the start: on again when it was on last time.
pub fn restore(g: &Game<'_>) {
    if crate::more::remembered(g, REMEMBERED) == Some(true) {
        if let Err(e) = set(g, true) {
            zrox::log!("restore {REMEMBERED}: {e}");
        }
    }
}
// The licence notice at the top applies to every part of this file, this one included: credit KLVS and Z-ROX.

/// "Reset everything": off, and forgotten.
pub fn reset(g: &Game<'_>) {
    let _ = set(g, false);
    crate::more::remember(g, REMEMBERED, false);
}

/// Unloading: off (the call put back), but still remembered for the next load.
pub fn unload(g: &Game<'_>) {
    COUNTING.store(false, Relaxed);
    let _ = set(g, false);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_fire_parameters_stay_in_rdi_around_the_call() {
        // Read in 0x0252_8830: `mov rdi, rdx` at 0x025288AA, `[rdi + 0x150]` written at 0x0252A5FD
        // after the call: rdi is the fire parameters there. The offsets the hook reads:
        assert_eq!((P_MUZZLE, P_AIM), (0x110, 0x150));
        assert!(P_FIELD >= ORIG_FIELD + 8 && P_FIELD + 8 <= PAGE);
    }

    #[test]
    fn shots_are_kept_in_a_ring() {
        let shot = |x: f32| Some(Shot { muzzle: zrox::Vec3::new(x, 0.0, 1.0), aim: zrox::Vec3::new(x, 50.0, 1.0) });
        let mut r = ShotRing::new();
        assert_eq!(r.since(0), (0, Vec::new()));
        r.push(shot(1.0));
        r.push(None);
        r.push(shot(3.0));
        let (n, lines) = r.since(0);
        assert_eq!(n, 3);
        assert_eq!(lines.iter().map(|s| s.muzzle.x).collect::<Vec<_>>(), [1.0, 3.0], "an unreadable shot is counted, without a line");
        assert_eq!(r.since(2).0, 1);
        assert_eq!(r.since(3), (0, Vec::new()));
        for i in 0..40 {
            r.push(shot(i as f32));
        }
        let (n, lines) = r.since(3);
        assert_eq!(n, 40);
        assert_eq!(lines.len(), RING_LEN, "only the last ones keep their line");
        assert_eq!(lines.last().unwrap().muzzle.x, 39.0);
        assert_eq!(lines.first().unwrap().muzzle.x, (40 - RING_LEN) as f32);
    }

    #[test]
    fn a_shot_line_must_be_a_world_position() {
        assert!(shot_from([1.0, 2.0, 3.0], [1.0, 60.0, 3.0]).is_some());
        assert!(shot_from([f32::NAN, 2.0, 3.0], [1.0, 60.0, 3.0]).is_none());
        assert!(shot_from([1.0, 2.0, 3.0], [1.0, 2.0, 3.0]).is_none(), "no direction");
        assert!(shot_from([1e9, 2.0, 3.0], [1.0, 60.0, 3.0]).is_none());
    }

    #[test]
    fn only_the_players_shots_lose_their_spread() {
        assert!(zero_for(true, 0x1000, 0x1000));
        assert!(!zero_for(false, 0x1000, 0x1000), "off");
        assert!(!zero_for(true, 0x2000, 0x1000), "an NPC");
        assert!(!zero_for(true, 0, 0), "no ped, no player");
    }

    #[test]
    fn the_site_is_a_call_of_the_spread_function_in_one_cache_line() {
        assert_eq!(SITE.bytes[0], 0xE8);
        let disp = i32::from_le_bytes(SITE.bytes[1..5].try_into().unwrap());
        assert_eq!((SITE.rva as i64 + 5 + disp as i64) as u32, FUNC.rva);
        let first = SITE.rva as usize + 1;
        assert_eq!(first / 64, (first + 3) / 64);
        // Not the NPC path's call (0x0252A3B6 -> AccuracySpread 0x00C919F0).
        assert_ne!(SITE.rva, 0x0252_A3B6);
        // The function: push rsi/rdi/rbx; sub rsp,0x30; ...; `mov al, [rsp+0x70]` = the fifth argument
        // (entry rsp + 0x28), then rdi = rcx, rsi = r9 (the ped), ebx = r8d.
        assert_eq!(&FUNC.bytes[..7], &[0x56, 0x57, 0x53, 0x48, 0x83, 0xec, 0x30]);
        assert_eq!(0x28 + 3 * 8 + 0x30, FUNC.bytes[16] as usize);
        assert_eq!(&FUNC.bytes[20..23], &[0x4c, 0x89, 0xce]);
    }

    #[test]
    fn stub_bytes() {
        let code = 0x7FF0_0000_0000usize;
        let s = stub_code(code);
        let at = code + STUB_AT;
        // mov [p], rdi first: the fire parameters of the calling function.
        assert_eq!(&s[..3], &[0x48, 0x89, 0x3D]);
        let dp = i32::from_le_bytes(s[3..7].try_into().unwrap());
        assert_eq!((at + 7).wrapping_add(dp as isize as usize), code + PAGE + P_FIELD);
        let s = &s[7..];
        let at = at + 7;
        assert_eq!(&s[..2], &[0x48, 0xA1]);
        let jae = 2 + 8 + 7;
        assert_eq!(&s[jae..jae + 2], &[0x73, 0x06]);
        let j1 = jae + 2;
        assert_eq!(&s[j1..j1 + 2], &[0xFF, 0x25]);
        let d1 = i32::from_le_bytes(s[j1 + 2..j1 + 6].try_into().unwrap());
        assert_eq!((at + j1 + 6).wrapping_add(d1 as isize as usize), code + PAGE + HOOK_FIELD);
        let j2 = j1 + 6;
        let d2 = i32::from_le_bytes(s[j2 + 2..j2 + 6].try_into().unwrap());
        assert_eq!((at + j2 + 6).wrapping_add(d2 as isize as usize), code + PAGE + ORIG_FIELD);
        assert!(s.len() + 7 <= STUB_LEN);
        assert_eq!(page_bytes(code).len(), STUB_AT + STUB_LEN);
        assert_eq!(&page_bytes(code)[..8], MAGIC);
    }
}
