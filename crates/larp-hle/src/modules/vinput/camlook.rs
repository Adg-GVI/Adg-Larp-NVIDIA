//! Mouse look: the mouse turns the active camera by an angle, `mouse
//! degrees` (keymap, 0.025) a count times `mouse sensitivity`, with no
//! stick, dead zone, smoothing or acceleration in between, and the camera
//! knows it is being looked around with, as with the stick. Build 1.0.2.1
//! only; every hook is checked byte for byte first, and the stick keeps the
//! mouse anywhere else.
//!
//! Where the turn goes in (found by recording the camera's memory every
//! frame while the stick turned it, run camrec1 of 2026-11-29, and the
//! machine code around it):
//!
//! * The gameplay director (vtable image+0x65b6020, built by image+0x5bcc730,
//!   torn down by image+0x420e480) holds its active camera at +0x910; the
//!   on-foot and boat camera is class 0x1f13c983 (vtable image+0x65b60b0)
//!   and keeps an orientation block at +0x1250.
//! * Cameras turn through a look helper (the block's at +0xa70, so the
//!   camera's +0x1cc0; another kind of camera has one at +0x2d0 of its own,
//!   image+0x3220c70). Each frame the camera's update calls the helper's
//!   rebuild (image+0xe4e3d0, at image+0x420a142 and image+0x3220cd3),
//!   which makes the frame turn at the helper's +0 (yaw) and +4 (pitch),
//!   radians, from the look stick, and then two things the rest of the
//!   camera reads to know the player is looking around: the byte at +0x94
//!   ("look input present this frame", `seta [rsi+0x94]` at
//!   image+0x140e4e56d) and, while the stick is pushed, the title's clock at
//!   +0x90 ("last look input", `mov [rsi+0x90], eax` at image+0xe4e5fb, the
//!   clock at image+0xabbef40). The camera's passes then add the frame turn
//!   to its angles (image+0x8f3960: `vmovaps xmm0, [rbx+0xa70]`).
//! * The mouse's turn is added to the frame turn right after the rebuild,
//!   and the two marks are set as the stick sets them. The first version
//!   added the turn later (at the pre-pass) and left the marks alone: the
//!   camera then believed nobody was looking around and its follow logic
//!   pulled it back behind the player while the mouse turned it, the "drag
//!   back" the user felt.
//! * The mouse's counts are taken at that moment (not at the title's read
//!   of the pad, earlier in the frame), so each frame turns by exactly what
//!   the hand did up to the camera's own update.
//!
//! Every look helper the title rebuilds is turned, as the stick turns every
//! one: the counts are taken once a frame (the title's clock) and each
//! helper rebuilt in that frame gets the same turn ([`frame_turn`]). Before
//! 2026-12-04 only a helper inside the director's active camera was turned;
//! vehicle cameras keep theirs elsewhere, so in a vehicle the mouse fell
//! back to being the right stick (Darner's tree turns every helper:
//! `docs/topics/controls.md` "Mouse look").
//!
//! In a vehicle the title's follow camera re-centres behind it
//! (`camFollowAutoCenter`'s update, image+0xb69900, called only by
//! image+0x7c5dc0): while the mouse is the input in use, that update is
//! skipped and the camera held where the mouse left it
//! (`VICTORY_VEHICLE_AUTO_CENTER`, [`AutoCenter`]).
//!
//! What did not work (runs camlook1..6), for whoever comes next: adding to
//! the value passed to 0x37fbf0, to the target at +0x1c70, to the angle
//! fields at +0x1c60, or to the output of 0x8f3960: none moved the camera.
//!
//! `VICTORY_CAMERA_LOOK=0` turns it off (the mouse is the right stick, as
//! before); F9 switches it in game. While a selection wheel is held, a
//! prompt wants the right stick held, or the stick-hold key is down, the
//! mouse is the right stick instead ([`super::kbm`]).

use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};

/// The director's vtable, its active camera, the gameplay camera's vtable.
const DIRECTOR_VT: usize = 0x65b_6020;
const ACTIVE_CAMERA: usize = 0x910;
const CAMERA_VT: usize = 0x65b_60b0;
/// How far into the active camera object a look helper of its own may lie
/// (the gameplay camera's is at +0x1cc0).
const CAMERA_SPAN: usize = 0x4000;

/// The director's constructor and destructor: where it is caught.
const DIRECTOR_CTOR: usize = 0x5bc_c730;
const DIRECTOR_CTOR_HEAD: [u8; 6] = [0x41, 0x57, 0x41, 0x56, 0x41, 0x55];
const DIRECTOR_DTOR: usize = 0x420_e480;
const DIRECTOR_DTOR_HEAD: [u8; 5] = [0x41, 0x56, 0x56, 0x57, 0x53];

/// The look helper's rebuild (image+0xe4e3d0: helper, flag): push r15,
/// r14, rsi, rdi, rbp, rbx; sub rsp, 0x58. The pushes (8 bytes) are taken.
const REBUILD_FN: usize = 0xe4_e3d0;
const REBUILD_HEAD: [u8; 12] = [0x41, 0x57, 0x41, 0x56, 0x56, 0x57, 0x55, 0x53, 0x48, 0x83, 0xec, 0x58];
const REBUILD_STOLEN: usize = 8;

/// In the helper: the frame turn (yaw, pitch; f32 radians), the time of
/// the last look input (the title's clock), look input present (byte).
const TURN: usize = 0;
/// The look stick's squared length (the rebuild writes it from the stick at
/// helper+0x10; the follow logic reads it as "how hard the player looks").
const LOOK_SIZE: usize = 0x8c;
const LAST_INPUT: usize = 0x90;
const PRESENT: usize = 0x94;

/// `camFollowAutoCenter`'s update (this, reset flag): push rsi, rdi, rbx;
/// sub rsp, 0x20 (7 bytes taken). Its reset (image+0xb6a630) resets four
/// damped springs (image+0x1453e9e70 / image+0x14076ff70: +0 value, +4
/// speed 0, +0x10 target, +0x18 1.0) at +0x80 (heading), +0x9c (pitch),
/// +0x48 and +0x64; the update reads the angles through the pointers at
/// +0xd8 and +0xe0 and writes its result (heading, pitch, 0, 0) through the
/// pointer at +0xe8 and at +0xf0.
const AUTO_CENTER_FN: usize = 0xb6_9900;
const AUTO_CENTER_HEAD: [u8; 7] = [0x56, 0x57, 0x53, 0x48, 0x83, 0xec, 0x20];
static AUTO_CENTER_ORIGINAL: AtomicUsize = AtomicUsize::new(0);
/// Updates skipped (held where the mouse left the camera), for the log.
static CENTRES_HELD: AtomicU64 = AtomicU64::new(0);

/// What a vehicle's follow camera does when the player stops looking
/// around (`VICTORY_VEHICLE_AUTO_CENTER`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum AutoCenter {
    /// `mouse` (the default): it stays where the mouse left it while the
    /// keyboard and mouse are in use; with a pad it re-centres.
    Mouse,
    /// `off`: never re-centres in a vehicle.
    Never,
    /// `on`: the title's own (re-centres).
    Title,
}

impl AutoCenter {
    pub(crate) fn parse(v: Option<&str>) -> AutoCenter {
        match v.map(|v| v.trim().to_ascii_lowercase()).as_deref() {
            Some("on" | "1" | "title") => AutoCenter::Title,
            Some("off" | "0" | "never") => AutoCenter::Never,
            _ => AutoCenter::Mouse,
        }
    }
}

/// The mode now (set from the switch, and again when the menu changes it).
static AUTO_CENTER: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);

pub(crate) fn set_auto_center(mode: AutoCenter) {
    let v = match mode {
        AutoCenter::Mouse => 0,
        AutoCenter::Never => 1,
        AutoCenter::Title => 2,
    };
    if AUTO_CENTER.swap(v, Ordering::Relaxed) != v {
        tracing::info!(?mode, "camera look: vehicle camera auto-centre");
    }
}

fn auto_center() -> AutoCenter {
    match AUTO_CENTER.load(Ordering::Relaxed) {
        1 => AutoCenter::Never,
        2 => AutoCenter::Title,
        _ => AutoCenter::Mouse,
    }
}
/// The title's clock that the rebuild stamps +0x90 with.
const CLOCK: usize = 0xabb_ef40;

static IMAGE: AtomicUsize = AtomicUsize::new(0);
/// The live director (0: none).
static DIRECTOR: AtomicUsize = AtomicUsize::new(0);
static REBUILD_ORIGINAL: AtomicUsize = AtomicUsize::new(0);
/// The director's hooks are in.
static CAUGHT: AtomicBool = AtomicBool::new(false);
/// Camera look on (F9 switches it).
static ENABLED: AtomicBool = AtomicBool::new(true);
/// Helpers the mouse turned, and of them those of a camera of another class
/// than the gameplay camera's (for the log).
static TURNED: AtomicU64 = AtomicU64::new(0);
static TURNED_OTHER: AtomicU64 = AtomicU64::new(0);

/// The trampolines of the director's constructor (0) and destructor (1).
#[unsafe(no_mangle)]
static mut VICTORY_CAMLOOK_TRAMPOLINES: [usize; 2] = [0; 2];

/// Whether camera look is wanted (`VICTORY_CAMERA_LOOK`, on unless `0`).
pub(crate) fn on() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var("VICTORY_CAMERA_LOOK").map_or(true, |v| v.trim() != "0"))
}

/// Whether camera look is in and switched on now.
pub(crate) fn enabled() -> bool {
    on() && ENABLED.load(Ordering::Relaxed) && CAUGHT.load(Ordering::Relaxed) && REBUILD_ORIGINAL.load(Ordering::Relaxed) != 0
}

/// The settings menu's CAMERA LOOK: on or off (as F9 switches it).
pub(crate) fn set_enabled(on: bool) {
    if ENABLED.swap(on, Ordering::Relaxed) != on {
        tracing::info!(on, "camera look (settings menu)");
    }
}

/// F9: camera look off and on.
pub(crate) fn toggle() {
    let on = !ENABLED.fetch_xor(true, Ordering::Relaxed);
    tracing::info!(on, "camera look (F9)");
}

/// Puts the hooks in the title's image at `base` (before it runs).
#[cfg(all(windows, target_arch = "x86_64"))]
pub(crate) fn install(base: usize) {
    IMAGE.store(base, Ordering::Relaxed);
    set_auto_center(AutoCenter::parse(std::env::var("VICTORY_VEHICLE_AUTO_CENTER").ok().as_deref()));
    // The vehicle camera's re-centring: wanted with or without mouse look.
    // SAFETY: the title's own code, not running yet; checked first.
    match unsafe { super::detour::detour_indexed(base + AUTO_CENTER_FN, &AUTO_CENTER_HEAD, AUTO_CENTER_HEAD.len(), auto_center_hook as *const () as usize, None) } {
        Ok(t) => AUTO_CENTER_ORIGINAL.store(t, Ordering::Relaxed),
        Err(why) => tracing::warn!(why, "camera look: the vehicle camera's auto-centre is not hooked; the title's own"),
    }
    if !on() {
        return;
    }
    let sites: [(usize, &[u8]); 2] = [(DIRECTOR_CTOR, &DIRECTOR_CTOR_HEAD), (DIRECTOR_DTOR, &DIRECTOR_DTOR_HEAD)];
    let mut caught = true;
    for (i, (func, head)) in sites.into_iter().enumerate() {
        // SAFETY: the title's own code, not running yet; checked first.
        match unsafe { super::detour::detour_indexed(base + func, head, head.len(), site_entry as *const () as usize, Some(i as u32)) } {
            // SAFETY: written once per site before the title runs.
            Ok(t) => unsafe { (*(&raw mut VICTORY_CAMLOOK_TRAMPOLINES))[i] = t },
            Err(why) => {
                tracing::warn!(why, func = format_args!("{func:#x}"), "camera look: the director is not caught; off");
                caught = false;
            }
        }
    }
    // SAFETY: as above; the six pushes are taken.
    match unsafe { super::detour::detour_indexed(base + REBUILD_FN, &REBUILD_HEAD, REBUILD_STOLEN, rebuild_hook as *const () as usize, None) } {
        Ok(t) => REBUILD_ORIGINAL.store(t, Ordering::Relaxed),
        Err(why) => {
            tracing::warn!(why, "camera look: the look helper is not hooked; off");
            return;
        }
    }
    CAUGHT.store(caught, Ordering::Relaxed);
    if caught {
        tracing::info!("camera look: on (VICTORY_CAMERA_LOOK=0 turns it off; F9 in game)");
        log_now_and_then();
    }
}

#[cfg(not(all(windows, target_arch = "x86_64")))]
pub(crate) fn install(_: usize) {}

/// Every 30 s while the mouse turned a camera: how many frames it did, and
/// how many of those were a camera of another class than the gameplay
/// camera's (at most 40 lines).
fn log_now_and_then() {
    std::thread::Builder::new()
        .name("camera look log".into())
        .spawn(|| {
            let (mut last, mut lines) = (0, 0);
            while lines < 40 {
                std::thread::sleep(std::time::Duration::from_secs(30));
                let now = TURNED.load(Ordering::Relaxed);
                if now != last {
                    let other = TURNED_OTHER.swap(0, Ordering::Relaxed);
                    let held = CENTRES_HELD.swap(0, Ordering::Relaxed);
                    tracing::info!(
                        helpers = now - last,
                        outside_active_camera = other,
                        vehicle_centres_held = held,
                        "camera look: look helpers the mouse turned (30 s)"
                    );
                    lines += 1;
                }
                last = now;
            }
        })
        .ok();
}

/// From the common entry: the director's constructor (0) or destructor (1)
/// was entered with `this`.
extern "system" fn built(index: u32, this: usize) {
    match index {
        0 => DIRECTOR.store(this, Ordering::Relaxed),
        _ => {
            let _ = DIRECTOR.compare_exchange(this, 0, Ordering::Relaxed, Ordering::Relaxed);
        }
    }
}

/// Both director hooks jump here with their index in `eax`: the argument
/// registers kept, [`built`] told, then on into that function's trampoline.
#[cfg(all(windows, target_arch = "x86_64"))]
#[unsafe(naked)]
unsafe extern "system" fn site_entry() {
    std::arch::naked_asm!(
        "push rax",
        "push rcx",
        "push rdx",
        "push r8",
        "push r9",
        "sub rsp, 0x60",
        "movdqu [rsp + 0x20], xmm0",
        "movdqu [rsp + 0x30], xmm1",
        "movdqu [rsp + 0x40], xmm2",
        "movdqu [rsp + 0x50], xmm3",
        "mov rdx, rcx",
        "mov ecx, eax",
        "call {built}",
        "movdqu xmm0, [rsp + 0x20]",
        "movdqu xmm1, [rsp + 0x30]",
        "movdqu xmm2, [rsp + 0x40]",
        "movdqu xmm3, [rsp + 0x50]",
        "add rsp, 0x60",
        "pop r9",
        "pop r8",
        "pop rdx",
        "pop rcx",
        "pop rax",
        "lea r11, [rip + {tramp}]",
        "jmp qword ptr [r11 + rax * 8]",
        built = sym built,
        tramp = sym VICTORY_CAMLOOK_TRAMPOLINES,
    );
}

/// Reads a value of this process without faulting.
#[cfg(windows)]
fn read<T: Copy + Default>(at: usize) -> Option<T> {
    use windows_sys::Win32::System::Diagnostics::Debug::ReadProcessMemory;
    use windows_sys::Win32::System::Threading::GetCurrentProcess;
    let mut v = T::default();
    let mut got = 0;
    // SAFETY: the system copies from our own address space or fails.
    let ok = unsafe { ReadProcessMemory(GetCurrentProcess(), at as *const _, (&raw mut v).cast(), size_of::<T>(), &mut got) };
    (ok != 0 && got == size_of::<T>()).then_some(v)
}

#[cfg(not(windows))]
fn read<T: Copy + Default>(_: usize) -> Option<T> {
    None
}

/// The title's game clock (milliseconds, image+0xabbef40), once its image
/// is mapped: it stands still while the title pauses ([`super::kbm`] gives
/// the mouse to the menus and the map then).
#[cfg_attr(test, allow(dead_code))]
pub(crate) fn title_clock() -> Option<u32> {
    read::<u32>(crate::runtime::main_image()? + CLOCK)
}

/// The director's active camera (any class), and whether it is the
/// gameplay camera's class.
fn active_camera() -> Option<(usize, bool)> {
    let base = IMAGE.load(Ordering::Relaxed);
    let director = DIRECTOR.load(Ordering::Relaxed);
    if base == 0 || director == 0 || read::<usize>(director)? != base + DIRECTOR_VT {
        return None;
    }
    let camera = read::<usize>(director + ACTIVE_CAMERA)?;
    if camera == 0 {
        return None;
    }
    Some((camera, read::<usize>(camera)? == base + CAMERA_VT))
}

/// The look helper's rebuild (image+0xe4e3d0): the game's code first; then
/// the mouse's turn of this frame ([`frame_turn`]) is added to the frame
/// turn it made, and the helper is marked as looked around with, as the
/// stick marks it.
unsafe extern "system" fn rebuild_hook(helper: usize, flag: usize) {
    // SAFETY: the trampoline to the title's own function; same arguments.
    let original: unsafe extern "system" fn(usize, usize) = unsafe { std::mem::transmute(REBUILD_ORIGINAL.load(Ordering::Relaxed)) };
    unsafe { original(helper, flag) };
    if !ENABLED.load(Ordering::Relaxed) {
        return;
    }
    // The settings menu has the mouse: its movement is dropped.
    if super::gameinput::settings_menu_open() {
        return;
    }
    let clock = read::<u32>(IMAGE.load(Ordering::Relaxed) + CLOCK);
    let Some(turn) = frame_turn(helper, clock) else { return };
    // Where the helper lies: in the director's active camera (and of which
    // class), or elsewhere (a vehicle's camera, one blending). Once each.
    let inside = active_camera().filter(|(camera, _)| (*camera..*camera + CAMERA_SPAN).contains(&helper));
    let kind = match inside {
        Some((_, true)) => 0,
        Some((_, false)) => 1,
        None => 2,
    };
    static SEEN: [AtomicBool; 3] = [AtomicBool::new(false), AtomicBool::new(false), AtomicBool::new(false)];
    if !SEEN[kind].swap(true, Ordering::Relaxed) {
        tracing::info!(
            gameplay_camera = kind == 0,
            in_active_camera = kind != 2,
            at = format_args!("{:#x}", inside.map_or(helper, |(camera, _)| helper - camera)),
            "camera look: the mouse turns a look helper"
        );
    }
    // SAFETY: the helper the title's code just rebuilt.
    if unsafe { apply(helper, turn, clock) } {
        TURNED.fetch_add(1, Ordering::Relaxed);
        if kind == 2 {
            TURNED_OTHER.fetch_add(1, Ordering::Relaxed);
        }
    }
}

/// The mouse's turn for `helper` at the title's `clock`: the counts are
/// taken at the first rebuild of a frame and every other helper rebuilt in
/// the same frame gets the same turn (cameras blending, a vehicle's camera
/// and its rig: each reads the stick whole); a helper rebuilt twice in one
/// frame, or with no clock, takes the counts again.
fn frame_turn(helper: usize, clock: Option<u32>) -> Option<(f64, f64)> {
    struct Tick {
        clock: u32,
        turn: (f64, f64),
        helpers: Vec<usize>,
    }
    static TICK: std::sync::Mutex<Option<Tick>> = std::sync::Mutex::new(None);
    let mut tick = TICK.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    if let (Some(clock), Some(t)) = (clock, tick.as_mut())
        && t.clock == clock
        && !t.helpers.contains(&helper)
        && t.helpers.len() < 16
    {
        t.helpers.push(helper);
        return Some(t.turn);
    }
    let turn = super::kbm::camera_turn()?;
    *tick = clock.map(|clock| Tick { clock, turn, helpers: vec![helper] });
    Some(turn)
}

/// `camFollowAutoCenter`'s update (image+0xb69900): skipped while the
/// player is in a vehicle and [`AutoCenter`] wants the camera held (not on
/// a reset, which the title asks for when a camera starts): the camera's
/// result is then its current heading and pitch and its springs rest
/// there, so it stays where the mouse left it.
unsafe extern "system" fn auto_center_hook(this: usize, reset: usize) {
    if reset & 0xff == 0 && hold_centre() && this >= 0x1_0000 {
        // SAFETY: the title's camera object, laid out as its update reads it.
        if unsafe { hold(this) } {
            CENTRES_HELD.fetch_add(1, Ordering::Relaxed);
            static ONCE: AtomicBool = AtomicBool::new(false);
            if !ONCE.swap(true, Ordering::Relaxed) {
                tracing::info!("camera look: a vehicle camera held where the mouse left it (no auto-centre)");
            }
            return;
        }
    }
    // SAFETY: the trampoline to the title's own function; same arguments.
    let original: unsafe extern "system" fn(usize, usize) = unsafe { std::mem::transmute(AUTO_CENTER_ORIGINAL.load(Ordering::Relaxed)) };
    unsafe { original(this, reset) };
}

/// Whether a vehicle camera is held now.
fn hold_centre() -> bool {
    let in_vehicle = super::kbm::player_in_vehicle();
    match auto_center() {
        AutoCenter::Title => false,
        AutoCenter::Never => in_vehicle,
        AutoCenter::Mouse => in_vehicle && super::kbm::keyboard_in_use(),
    }
}

/// Holds the auto-centre at its current angles (what its update would make
/// were the player looking around for ever). False when a pointer is not
/// one (the title's update runs then).
///
/// # Safety
/// `this` is a `camFollowAutoCenter` (at least 0x100 bytes).
unsafe fn hold(this: usize) -> bool {
    let ok = |p: usize| p >= 0x1_0000 && p >> 47 == 0 && p & 3 == 0;
    // SAFETY: as the caller says; pointers checked before use.
    unsafe {
        let (h, p) = (*((this + 0xd8) as *const usize), *((this + 0xe0) as *const usize));
        if !ok(h) || !ok(p) {
            return false;
        }
        let (heading, pitch) = (*(h as *const f32), *(p as *const f32));
        if !heading.is_finite() || !pitch.is_finite() {
            return false;
        }
        let out = [heading, pitch, 0.0f32, 0.0];
        let to = *((this + 0xe8) as *const usize);
        if ok(to) {
            (to as *mut [f32; 4]).write_unaligned(out);
        }
        ((this + 0xf0) as *mut [f32; 4]).write_unaligned(out);
        let reset = |at: usize, v: f32| {
            let s = (this + at) as *mut f32;
            *s = v;
            *s.add(1) = 0.0;
            *s.add(4) = v;
            *s.add(6) = 1.0;
        };
        reset(0x48, 0.0);
        reset(0x64, 0.0);
        reset(0x80, heading);
        reset(0x9c, pitch);
    }
    true
}

/// Adds `turn` (right, up: radians, the mouse moved right and up) to the
/// helper's frame turn and marks it looked around with at `clock`: the
/// stick right lowers the yaw, up raises the pitch. Nothing for no turn.
///
/// # Safety
/// `helper` is a look helper (at least 0x98 bytes, writable).
unsafe fn apply(helper: usize, turn: (f64, f64), clock: Option<u32>) -> bool {
    if turn == (0.0, 0.0) {
        return false;
    }
    let frame = (helper + TURN) as *mut f32;
    // SAFETY: as the caller says.
    unsafe {
        *frame -= turn.0 as f32;
        *frame.add(1) += turn.1 as f32;
        // As a stick pushed all the way: the follow logic reads this as
        // the player looking around (Darner's hook sets it too).
        *((helper + LOOK_SIZE) as *mut f32) = 1.0;
        *((helper + PRESENT) as *mut u8) = 1;
        if let Some(clock) = clock {
            *((helper + LAST_INPUT) as *mut u32) = clock;
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    /// The hook tests share the hooks' globals: one at a time.
    static HOOKS: Mutex<()> = Mutex::new(());

    fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
        m.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// A stand-in for the rebuild with its real first bytes, hooked: it
    /// writes the stick's frame turn and clears the look mark as the
    /// title's does for a stick at rest. After it the mouse's turn is in
    /// the frame turn and the helper is marked looked around with, with the
    /// title's clock; a helper outside the active camera is left as the
    /// title made it.
    #[cfg(all(windows, target_arch = "x86_64"))]
    #[test]
    fn the_mouse_turns_the_active_cameras_helper_and_marks_it() {
        let _one = lock(&HOOKS);
        let _mouse = super::super::kbm::test_globals();
        use windows_sys::Win32::System::Memory::{MEM_COMMIT, MEM_RESERVE, PAGE_EXECUTE_READWRITE, VirtualAlloc};
        let mut code = REBUILD_HEAD.to_vec();
        // mov dword [rcx], 0xbc23d70a (-0.01); mov dword [rcx+4], 0x3ba3d70a (0.005);
        // mov byte [rcx+0x94], 0
        code.extend_from_slice(&[0xc7, 0x01, 0x0a, 0xd7, 0x23, 0xbc]);
        code.extend_from_slice(&[0xc7, 0x41, 0x04, 0x0a, 0xd7, 0xa3, 0x3b]);
        code.extend_from_slice(&[0xc6, 0x81, 0x94, 0x00, 0x00, 0x00, 0x00]);
        // add rsp, 0x58; pop rbx, rbp, rdi, rsi, r14, r15; ret
        code.extend_from_slice(&[0x48, 0x83, 0xc4, 0x58, 0x5b, 0x5d, 0x5f, 0x5e, 0x41, 0x5e, 0x41, 0x5f, 0xc3]);
        let p = unsafe { VirtualAlloc(std::ptr::null(), 0x1000, MEM_RESERVE | MEM_COMMIT, PAGE_EXECUTE_READWRITE) } as usize;
        unsafe { (p as *mut u8).copy_from_nonoverlapping(code.as_ptr(), code.len()) };
        let t = unsafe { super::super::detour::detour_indexed(p, &REBUILD_HEAD, REBUILD_STOLEN, rebuild_hook as *const () as usize, None) }.unwrap();
        REBUILD_ORIGINAL.store(t, Ordering::Relaxed);
        let rebuild: extern "system" fn(usize, u32) = unsafe { std::mem::transmute(p) };

        // The title: an image whose clock reads 777000, a director whose
        // active camera is a gameplay camera with its helper at +0x1cc0.
        let mut clock = Box::new(777_000u32);
        let base = (&*clock as *const u32 as usize).wrapping_sub(CLOCK);
        let mut camera = vec![0usize; 0x800];
        let cam = camera.as_mut_ptr() as usize;
        camera[0] = base.wrapping_add(CAMERA_VT);
        let mut director = vec![0usize; 0x200];
        director[0] = base.wrapping_add(DIRECTOR_VT);
        director[ACTIVE_CAMERA / 8] = cam;
        IMAGE.store(base, Ordering::Relaxed);
        DIRECTOR.store(director.as_ptr() as usize, Ordering::Relaxed);
        ENABLED.store(true, Ordering::Relaxed);
        let helper = cam + 0x1cc0;
        let f32_at = |at: usize| unsafe { *(at as *const f32) };

        // The mouse moved right 0.02 and up 0.03 (radians) since last frame.
        super::super::kbm::test_camera_counts(Some((0.02, 0.03)));
        rebuild(helper, 0);
        assert!((f32_at(helper) + 0.03).abs() < 1e-7, "yaw {}", f32_at(helper));
        assert!((f32_at(helper + 4) - 0.035).abs() < 1e-7, "pitch {}", f32_at(helper + 4));
        assert_eq!(unsafe { *((helper + PRESENT) as *const u8) }, 1);
        assert_eq!(unsafe { *((helper + LAST_INPUT) as *const u32) }, 777_000);

        // No movement: the title's own values stand.
        super::super::kbm::test_camera_counts(Some((0.0, 0.0)));
        unsafe { *((helper + LAST_INPUT) as *mut u32) = 5 };
        rebuild(helper, 0);
        assert!((f32_at(helper) + 0.01).abs() < 1e-7 && (f32_at(helper + 4) - 0.005).abs() < 1e-7);
        assert_eq!(unsafe { *((helper + PRESENT) as *const u8) }, 0);
        assert_eq!(unsafe { *((helper + LAST_INPUT) as *const u32) }, 5);

        // The mouse is the stick's now (a wheel, a held-stick prompt): no turn.
        super::super::kbm::test_camera_counts(None);
        rebuild(helper, 0);
        assert_eq!(unsafe { *((helper + PRESENT) as *const u8) }, 0);

        // A helper of another object (a vehicle's camera) in the same frame:
        // the same turn as the first helper of the frame, not new counts.
        super::super::kbm::test_camera_counts(Some((0.1, 0.0)));
        rebuild(helper, 0);
        assert!((f32_at(helper) + 0.11).abs() < 1e-7, "yaw {}", f32_at(helper));
        super::super::kbm::test_camera_counts(Some((0.5, 0.0)));
        let mut other = vec![0usize; 0x800];
        let oh = other.as_mut_ptr() as usize + 0x1cc0;
        rebuild(oh, 0);
        assert!((f32_at(oh) + 0.11).abs() < 1e-7, "the frame's turn: {}", f32_at(oh));
        assert_eq!(unsafe { *((oh + PRESENT) as *const u8) }, 1);
        assert_eq!(f32_at(oh + LOOK_SIZE), 1.0);
        // The next frame: new counts.
        *clock = 777_033;
        rebuild(oh, 0);
        assert!((f32_at(oh) + 0.51).abs() < 1e-7, "next frame: {}", f32_at(oh));
        // Switched off (F9): untouched.
        ENABLED.store(false, Ordering::Relaxed);
        rebuild(helper, 0);
        assert!((f32_at(helper) + 0.01).abs() < 1e-7);
        ENABLED.store(true, Ordering::Relaxed);

        super::super::kbm::test_camera_counts_clear();
        DIRECTOR.store(0, Ordering::Relaxed);
        IMAGE.store(0, Ordering::Relaxed);
        drop((other, director, camera, clock));
    }

    /// The hold: the result is the current angles and the springs rest
    /// there; a pointer that is not one leaves the title's update to run.
    #[test]
    fn a_held_auto_centre_rests_at_the_current_angles() {
        let angles = Box::new([0.7f32, -0.2]);
        let mut out = Box::new([9.0f32; 4]);
        let mut ac = vec![0x40a0_0000_40a0_0000u64; 0x30];
        let base = ac.as_mut_ptr() as usize;
        unsafe {
            *((base + 0xd8) as *mut usize) = angles.as_ptr() as usize;
            *((base + 0xe0) as *mut usize) = angles.as_ptr() as usize + 4;
            *((base + 0xe8) as *mut usize) = out.as_mut_ptr() as usize;
        }
        assert!(unsafe { hold(base) });
        assert_eq!(*out, [0.7, -0.2, 0.0, 0.0]);
        let f = |at: usize| unsafe { *((base + at) as *const f32) };
        assert_eq!((f(0xf0), f(0xf4)), (0.7, -0.2));
        assert_eq!((f(0x80), f(0x84), f(0x90), f(0x98)), (0.7, 0.0, 0.7, 1.0));
        assert_eq!((f(0x9c), f(0xac)), (-0.2, -0.2));
        assert_eq!((f(0x48), f(0x58), f(0x64)), (0.0, 0.0, 0.0));
        unsafe { *((base + 0xe0) as *mut usize) = 8 };
        assert!(!unsafe { hold(base) }, "not a pointer");
        assert_eq!(AutoCenter::parse(None), AutoCenter::Mouse);
        assert_eq!(AutoCenter::parse(Some("off")), AutoCenter::Never);
        assert_eq!(AutoCenter::parse(Some("on")), AutoCenter::Title);
    }

    /// A stand-in with a real prologue, hooked through the common entry:
    /// its arguments arrive and its result returns as without the hook, and
    /// the director is noted (index 0) and let go (index 1).
    #[cfg(all(windows, target_arch = "x86_64"))]
    #[test]
    fn the_director_is_caught_and_arguments_kept() {
        let _one = lock(&HOOKS);
        use windows_sys::Win32::System::Memory::{MEM_COMMIT, MEM_RESERVE, PAGE_EXECUTE_READWRITE, VirtualAlloc};
        // push rsi; push rdi; sub rsp, 0x28 | lea rax, [rcx + rdx]; add rsp, 0x28; pop rdi; pop rsi; ret
        let code: [u8; 18] = [0x56, 0x57, 0x48, 0x83, 0xec, 0x28, 0x48, 0x8d, 0x04, 0x11, 0x48, 0x83, 0xc4, 0x28, 0x5f, 0x5e, 0xc3, 0xcc];
        let mut fns = [0usize; 2];
        for (i, f) in fns.iter_mut().enumerate() {
            let p = unsafe { VirtualAlloc(std::ptr::null(), 0x1000, MEM_RESERVE | MEM_COMMIT, PAGE_EXECUTE_READWRITE) } as usize;
            unsafe { (p as *mut u8).copy_from_nonoverlapping(code.as_ptr(), code.len()) };
            let t = unsafe { super::super::detour::detour_indexed(p, &code[..6], 6, site_entry as *const () as usize, Some(i as u32)) }.unwrap();
            unsafe { (*(&raw mut VICTORY_CAMLOOK_TRAMPOLINES))[i] = t };
            *f = p;
        }
        let ctor: extern "system" fn(usize, usize) -> usize = unsafe { std::mem::transmute(fns[0]) };
        let dtor: extern "system" fn(usize, usize) -> usize = unsafe { std::mem::transmute(fns[1]) };
        assert_eq!(ctor(0x1000, 0x234), 0x1234);
        assert_eq!(DIRECTOR.load(Ordering::Relaxed), 0x1000);
        assert_eq!(dtor(0x2000, 1), 0x2001);
        assert_eq!(DIRECTOR.load(Ordering::Relaxed), 0x1000, "another object's destructor");
        assert_eq!(dtor(0x1000, 1), 0x1001);
        assert_eq!(DIRECTOR.load(Ordering::Relaxed), 0);
    }

    /// Everything camera look relies on, checked in the game file when it is
    /// here: the hooked functions' first bytes; the director's camera read
    /// and class check; the camera update's call of the rebuild before its
    /// passes; the rebuild's marks (the look byte, the clock at +0x90 from
    /// image+0xabbef40); the angles' read of the frame turn; the other
    /// camera kind's call of the rebuild.
    #[test]
    fn the_layout_is_1_0_2_1s() {
        let Ok(exe) = std::fs::read(std::path::Path::new(&std::env::var_os("VICTORY_GAME_DIR").unwrap_or_else(|| "E:\\GTA 6".into())).join("game_scarlett_master.exe")) else { return };
        let u32_at = |o: usize| u32::from_le_bytes(exe[o..o + 4].try_into().unwrap()) as usize;
        let u16_at = |o: usize| u16::from_le_bytes(exe[o..o + 2].try_into().unwrap()) as usize;
        let pe = u32_at(0x3c);
        let sections = pe + 24 + u16_at(pe + 20);
        let file = |rva: usize| {
            (0..u16_at(pe + 6))
                .map(|i| sections + 40 * i)
                .find(|&s| (u32_at(s + 12)..u32_at(s + 12) + u32_at(s + 16)).contains(&rva))
                .map(|s| rva - u32_at(s + 12) + u32_at(s + 20))
                .unwrap()
        };
        let bytes = |rva: usize, want: &[u8]| {
            let o = file(rva);
            assert_eq!(&exe[o..o + want.len()], want, "at image+{rva:#x}");
        };
        let call_to = |at: usize, to: usize| {
            let o = file(at);
            assert_eq!(exe[o], 0xe8, "call at image+{at:#x}");
            let rel = i32::from_le_bytes(exe[o + 1..o + 5].try_into().unwrap());
            assert_eq!((at + 5) as i64 + i64::from(rel), to as i64, "call at image+{at:#x}");
        };
        bytes(DIRECTOR_CTOR, &DIRECTOR_CTOR_HEAD);
        bytes(DIRECTOR_DTOR, &DIRECTOR_DTOR_HEAD);
        bytes(REBUILD_FN, &REBUILD_HEAD);
        // The vehicle camera's auto-centre: its head, its only call, and the
        // angles' pointers it reads first (mov rax, [rcx + 0xd8]).
        bytes(AUTO_CENTER_FN, &AUTO_CENTER_HEAD);
        call_to(0x7c_5ee1, AUTO_CENTER_FN);
        bytes(0xb6_9907, &[0x48, 0x8b, 0x81, 0xd8, 0x00, 0x00, 0x00]);
        // The director: mov rcx, [rsi + 0x910], then the class check.
        bytes(0x20b_8477, &[0x48, 0x8b, 0x8e, 0x10, 0x09, 0x00, 0x00]);
        bytes(0x20b_848a, &[0xba, 0x83, 0xc9, 0x13, 0x1f]);
        // The camera's update: lea rcx, [rsi + 0xa70]; the rebuild; then the
        // pre-pass and the turn function, which read the frame turn.
        bytes(0x420_a125, &[0x48, 0x8d, 0x8e, 0x70, 0x0a, 0x00, 0x00]);
        call_to(0x420_a142, REBUILD_FN);
        call_to(0x420_a32c, 0x8f_36c0);
        call_to(0x420_a33d, 0x37_fbf0);
        // The other camera kind's helper: its rebuild call.
        call_to(0x322_0cd3, REBUILD_FN);
        // The rebuild's marks: seta [rsi + 0x94]; mov eax, [clock];
        // mov [rsi + 0x90], eax.
        bytes(0xe4_e56d, &[0x0f, 0x97, 0x86, 0x94, 0x00, 0x00, 0x00]);
        bytes(0xe4_e5fb, &[0x8b, 0x05]);
        let o = file(0xe4_e5fd);
        let rel = i32::from_le_bytes(exe[o..o + 4].try_into().unwrap());
        assert_eq!(0xe4_e601 + i64::from(rel), CLOCK as i64, "the clock");
        bytes(0xe4_e601, &[0x89, 0x86, 0x90, 0x00, 0x00, 0x00]);
        // The angles read the frame turn: vmovaps xmm0, [rbx + 0xa70].
        bytes(0x8f_39aa, &[0xc5, 0xf8, 0x28, 0x83, 0x70, 0x0a, 0x00, 0x00]);
    }
}
