//! Keyboard key caps in place of the title's button icons
//! (`larp_formats::keyglyphs`, which says how).
//!
//! The title's interface library draws button prompts from one small
//! movie (`input_icons`, 38 icons drawn as vector shapes). The title reads
//! it from `data.rpf` through DirectStorage as a zlib stream; when what a
//! request inflates is that movie (by length and hash), it is replaced by
//! the same movie drawing, for every icon, the key bound to that button in
//! each of the key maps ([`super::kbm`]: on foot, car, motorbike, boat,
//! helicopter, plane; a map's own keys only where they differ from the
//! on-foot ones). Icons inline in text (help pop-ups: "Focus [LT] [RT] ...")
//! are the same symbols: the title's code builds the class name
//! `platform_<platform>.input_icons.Main_Button_<n>` (or one of the
//! `rockstar.input_icons.InputIcon*` wrappers) and makes an instance of
//! it, so they change too.
//!
//! The names are drawn in the title's own interface font (`robin_pro_bold`),
//! read once from its font library movie in the same archive; if that
//! cannot be read, in a small font of ours.
//!
//! Every icon keeps the pad's set as well, and shows one of the two by
//! the input in use, switching as it changes ([`input`], from
//! `gameinput`): the icons' code (a class of ours every icon class
//! extends, `victory::KeyIcon`) reads the platform name the title reports
//! (`Capabilities.os`, which the title's native getter makes anew from a
//! string in its image at every read), and this module sets that string's
//! case: `Xbsx` (the title's own) for the pad, `XBSX` for the on-foot keys,
//! another case per vehicle map (`kg::abc::PLATFORM_NAMES`). Every use of the
//! name in the title's movies lower-cases it first, so nothing else sees a
//! difference.
//!
//! More for the prompts, hooked in the title ([`install`]): text boxes as
//! wide as a wide key (SHIFT, SPACE), icon elements measured as wide as
//! their keys (the lists' "[SPACE] TURN OFF": the text after the icon starts
//! after it), and a count of the right stick's icons asking for the held
//! stick ([`held_stick_reads`]).
//!
//! `VICTORY_KEY_GLYPHS`: `solid` (or `1`, `on`) turns it on; unset or
//! anything else, off. The launcher sets `solid`.
//! `VICTORY_PAD_GLYPHS`: `xbox` (default) or `ds4`, the pad's set: the
//! title's own Xbox icons, or the DualShock 4's (cross, circle, square,
//! triangle, L1/R1, L2/R2, L3/R3, OPTIONS, SHARE).
//!
//! Whether the icons' code runs shows in the log: the native getter is
//! counted (a few bytes before it, [`count_reads`]), and every ten seconds
//! with reads `key glyphs: icon code read the platform name` says how
//! many (every icon on screen reads it every frame).

use std::sync::OnceLock;
use std::sync::atomic::{AtomicU8, AtomicU32, AtomicU64, AtomicUsize, Ordering};

use larp_formats::keyglyphs::{self as kg, PadInput};

use super::kbm::{self, Out, bits};

/// The font library movie's place in `data.rpf` of build 1.0.2.1
/// (`gfxfontlib_efigs`, 926,563 bytes inflated, in 64 KiB zlib streams
/// one after another, 16-byte aligned; found offline), and how many
/// packed bytes to read for it (up to the next file).
const FONT_LIBRARY_AT: u64 = 0x0adf_3000;
const FONT_LIBRARY_PACKED: usize = 0x9_0000;

/// Whether the caps are drawn (`VICTORY_KEY_GLYPHS`). On core 3 they are
/// unless it is `0` or `off` (the main tree's launcher set `solid`; larp's
/// sets nothing).
pub(crate) fn on() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| glyphs_wanted(std::env::var("VICTORY_KEY_GLYPHS").ok().as_deref()))
}

fn glyphs_wanted(value: Option<&str>) -> bool {
    !value.is_some_and(|v| matches!(v.trim().to_ascii_lowercase().as_str(), "0" | "off" | "no"))
}

/// The pad's set (`VICTORY_PAD_GLYPHS`): `xbox`, `ds4` (PlayStation), or
/// `auto` (the default): PlayStation's when a Sony pad has been seen by now
/// (`gameinput::sony`), else Xbox's (docs/topics/controls.md, "PlayStation
/// pads").
fn pad() -> kg::Pad {
    let wanted = std::env::var("VICTORY_PAD_GLYPHS").map(|v| v.trim().to_ascii_lowercase()).unwrap_or_default();
    pad_for(&wanted, super::gameinput::sony::seen().is_some())
}

fn pad_for(wanted: &str, sony_seen: bool) -> kg::Pad {
    let pad = match wanted {
        "ds4" | "dualshock" | "ps4" | "ps" | "playstation" => kg::Pad::Ds4,
        "xbox" => kg::Pad::Xbox,
        _ if sony_seen => kg::Pad::Ds4,
        _ => kg::Pad::Xbox,
    };
    if !matches!(wanted, "ds4" | "dualshock" | "ps4" | "ps" | "playstation" | "xbox") {
        tracing::info!(sony_seen, ?pad, "key glyphs: the pad's icons picked by the pad connected (VICTORY_PAD_GLYPHS auto)");
    }
    pad
}

/// The platform name's place in the title's image (1.0.2.1; read by the
/// native `Capabilities.os` getter at image+0x58035f0, registered under
/// "os" by image+0x5e9faa5).
const PLATFORM_NAME_AT: usize = 0x0677_8a46;

/// The set shown: 0 the pad's, 1 the keys; 255 not set yet.
static SHOWN: AtomicU8 = AtomicU8::new(255);

/// Sets the platform name's case so the icons show set `set`
/// (`kg::abc::PLATFORM_NAMES`); checked against what the image holds
/// there (the name in any case, ended).
fn show(set: u8) {
    if SHOWN.swap(set, Ordering::Relaxed) == set {
        return;
    }
    let Some(base) = crate::runtime::main_image() else {
        return;
    };
    let Some(name) = kg::abc::PLATFORM_NAMES.get(usize::from(set)) else {
        return;
    };
    if write_name(base + PLATFORM_NAME_AT, name.as_bytes()) {
        tracing::info!(
            set = if set == 0 { "pad" } else { "keys" },
            name,
            "key glyphs: icons switched"
        );
    }
}

#[cfg(windows)]
fn write_name(at: usize, name: &[u8]) -> bool {
    use windows_sys::Win32::System::Memory::{PAGE_READWRITE, VirtualProtect};
    static WARNED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    // SAFETY: inside the mapped image (the string's place in 1.0.2.1),
    // which is all committed; read before anything is written.
    unsafe {
        let now = std::slice::from_raw_parts(at as *const u8, name.len() + 1);
        if !now[..name.len()].eq_ignore_ascii_case(name) || now[name.len()] != 0 {
            if !WARNED.swap(true, Ordering::Relaxed) {
                tracing::warn!(found = ?now, "key glyphs: the platform name is not where 1.0.2.1 has it; icons stay the pad's");
            }
            return false;
        }
        let mut old = 0;
        if VirtualProtect(at as *const _, name.len(), PAGE_READWRITE, &mut old) == 0 {
            return false;
        }
        std::ptr::copy_nonoverlapping(name.as_ptr(), at as *mut u8, name.len());
        VirtualProtect(at as *const _, name.len(), old, &mut old);
    }
    true
}

#[cfg(not(windows))]
fn write_name(_: usize, _: &[u8]) -> bool {
    false
}

/// Reads of the platform name through the native getter.
static READS: AtomicU64 = AtomicU64::new(0);

/// The getter's last step in 1.0.2.1 (image+0x58035e0, called only by the
/// getter, image+0x580359a): a jump to image+0x58035f0 (the name's load,
/// also reached from elsewhere) and padding to it. Replaced by a count of
/// [`READS`] that falls through to image+0x58035f0.
const GETTER_TAIL_AT: usize = 0x0580_35e0;
const GETTER_TAIL: [u8; 16] = [
    0xe9, 0x0b, 0, 0, 0, 0xcc, 0xcc, 0xcc, 0xcc, 0xcc, 0xcc, 0xcc, 0xcc, 0xcc, 0xcc, 0xcc,
];

/// The counting tail: `mov rax, &READS; lock inc qword [rax]; jmp +0`.
fn counting_tail(counter: u64) -> [u8; 16] {
    let mut t = [0u8; 16];
    t[..2].copy_from_slice(&[0x48, 0xb8]);
    t[2..10].copy_from_slice(&counter.to_le_bytes());
    t[10..16].copy_from_slice(&[0xf0, 0x48, 0xff, 0x00, 0xeb, 0x00]);
    t
}

/// Counts the getter's reads, once; and logs them every ten seconds there
/// were some (at most 60 lines).
fn count_reads() {
    static DONE: std::sync::Once = std::sync::Once::new();
    DONE.call_once(|| {
        let Some(base) = crate::runtime::main_image() else { return };
        let tail = counting_tail(std::ptr::from_ref(&READS) as u64);
        if !write_code(base + GETTER_TAIL_AT, &GETTER_TAIL, &tail) {
            tracing::warn!("key glyphs: the platform name's getter is not as 1.0.2.1 has it; its reads are not counted");
            return;
        }
        std::thread::Builder::new()
            .name("key glyphs reads".into())
            .spawn(|| {
                let (mut last, mut lines) = (0, 0);
                while lines < 60 {
                    std::thread::sleep(std::time::Duration::from_secs(10));
                    let now = READS.load(Ordering::Relaxed);
                    if now != last {
                        let shown = if SHOWN.load(Ordering::Relaxed) == 1 { "keys" } else { "pad" };
                        tracing::info!(reads = now - last, shown, "key glyphs: icon code read the platform name (ten seconds)");
                        lines += 1;
                    }
                    last = now;
                }
            })
            .ok();
    });
}

#[cfg(windows)]
fn write_code(at: usize, was: &[u8], now: &[u8]) -> bool {
    use windows_sys::Win32::System::Diagnostics::Debug::FlushInstructionCache;
    use windows_sys::Win32::System::Memory::{PAGE_EXECUTE_READWRITE, VirtualProtect};
    use windows_sys::Win32::System::Threading::GetCurrentProcess;
    // SAFETY: inside the mapped image's code, all committed; checked to
    // hold what 1.0.2.1 has before anything is written.
    unsafe {
        if std::slice::from_raw_parts(at as *const u8, was.len()) != was {
            return false;
        }
        let mut old = 0;
        if VirtualProtect(at as *const _, now.len(), PAGE_EXECUTE_READWRITE, &mut old) == 0 {
            return false;
        }
        std::ptr::copy_nonoverlapping(now.as_ptr(), at as *mut u8, now.len());
        VirtualProtect(at as *const _, now.len(), old, &mut old);
        FlushInstructionCache(GetCurrentProcess(), at as *const _, now.len());
    }
    true
}

#[cfg(not(windows))]
fn write_code(_: usize, _: &[u8], _: &[u8]) -> bool {
    false
}

// --- Held-stick prompts: the icon movie's sign, counted. ---

/// `Capabilities.serverString`'s native getter in 1.0.2.1 (its entry in the
/// class's native table: image+0xabc9250, named at image+0xabc9260): push
/// r14, rsi, rdi, rbx; sub rsp, 0x38. Only the icon movie's chooser reads
/// it ([`kg::abc::HELD_STICK_READ`]).
const SIGN_GETTER: usize = 0x4d0_96d0;
const SIGN_GETTER_HEAD: [u8; 9] = [0x41, 0x56, 0x56, 0x57, 0x53, 0x48, 0x83, 0xec, 0x38];
const SIGN_GETTER_STOLEN: usize = 5;

/// Calls of the getter: right-stick icons drawn with keys, on screen.
static HELD_STICK_READS: AtomicU64 = AtomicU64::new(0);
static SIGN_TRAMPOLINE: AtomicUsize = AtomicUsize::new(0);

/// How often a prompt's right-stick icon has asked for the held stick (it
/// does every frame it is on screen with the keys shown).
pub(crate) fn held_stick_reads() -> u64 {
    HELD_STICK_READS.load(Ordering::Relaxed)
}

/// The getter's hook: one more read counted, then the getter.
#[cfg(all(windows, target_arch = "x86_64"))]
#[unsafe(naked)]
unsafe extern "system" fn sign_entry() {
    std::arch::naked_asm!(
        "lock inc qword ptr [rip + {reads}]",
        "jmp qword ptr [rip + {tramp}]",
        reads = sym HELD_STICK_READS,
        tramp = sym SIGN_TRAMPOLINE,
    );
}

// --- Inline icons as wide as their keys. ---

/// The title makes the icons of a piece of text (image+0x2a52d80: its
/// icons' numbers at the second argument, their count at +0x18; their
/// sizes to the tenth, (w, h) floats one after another, their count at
/// +0x30) and gives every icon a 64 x 64 box (`vmovlps` of the constant
/// 64.0 at image+0x615a3d8). The text's layout reserves the box, so a key
/// wider than the pad's square (SHIFT, SPACE) ran over the words beside
/// it. Pushes r15, r14, r13, r12, rsi, rdi, rbp, rbx (12 bytes) are taken.
const ICONS_FN: usize = 0x2a5_2d80;
const ICONS_HEAD: [u8; 19] = [
    0x41, 0x57, 0x41, 0x56, 0x41, 0x55, 0x41, 0x54, 0x56, 0x57, 0x55, 0x53, 0x48, 0x81, 0xec, 0xe8, 0x00, 0x00, 0x00,
];
const ICONS_STOLEN: usize = 12;
/// The inline object (class image+0x61a5900, made by image+0x5943ee0 with
/// the box at +0x40 and the gap each side at +0x74) is drawn the gap times
/// the scale into its box (its layout, slot 7, image+0x58ab7b0, sets +0x50;
/// its placing, slot 8, image+0x56ad550, draws there) and advances by
/// (2 gap + w) times the scale (slot 5, image+0x287ec0). The icon movie
/// starts a wide key where a single key starts in the square
/// (`kg::art::MARGIN`), so a box as wide as the key holds it with the gap
/// on both sides as it is; nothing is moved. (Until 2026-12-01 the keys
/// were centred on the square and slot 7 was patched to move a widened
/// box's icon half the extra in; the title's bars place an icon by its
/// left edge in a box of the square's width whatever the key, image+0x58c9570,
/// and there a centred SPACE reached into the word before it.)
static ICONS_ORIGINAL: AtomicUsize = AtomicUsize::new(0);
/// By key set and icon number: the box width (f32 bits; 0: the square) its
/// keys need.
static WIDTHS: [[AtomicU32; 64]; kg::abc::KEY_SETS] = [const { [const { AtomicU32::new(0) }; 64] }; kg::abc::KEY_SETS];
/// Boxes widened, for the log.
static WIDENED: AtomicU64 = AtomicU64::new(0);

/// The box width (an icon's keys reach `x0..x1` twips) as kept in
/// [`WIDTHS`]: whole pixels; 0 when the square fits.
fn box_width(x0: i32, x1: i32) -> f32 {
    let w = kg::inline_width(x0, x1);
    if w <= 64.5 { 0.0 } else { w.ceil() }
}

/// Every 30 s that some were: how many text boxes were widened, how many
/// icon elements were measured wider ([`MEASURED_WIDE`]), and how often a
/// held-stick prompt was on screen (at most 40 lines).
fn log_widened() {
    std::thread::Builder::new()
        .name("key glyphs boxes".into())
        .spawn(|| {
            let (mut last, mut last_measured, mut last_sign, mut lines) = (0, 0, 0, 0);
            while lines < 40 {
                std::thread::sleep(std::time::Duration::from_secs(30));
                let (now, measured, sign) = (
                    WIDENED.load(Ordering::Relaxed),
                    MEASURED_WIDE.load(Ordering::Relaxed),
                    HELD_STICK_READS.load(Ordering::Relaxed),
                );
                if now != last || measured != last_measured || sign != last_sign {
                    // CGBJ C3GLYPH: icon elements measured wide (`measured_wide`).
                    tracing::info!(
                        widened = now - last,
                        measured_wide = measured - last_measured,
                        held_stick_reads = sign - last_sign,
                        "key glyphs: text boxes widened for wide keys, icon elements measured wide, held-stick prompt reads (30 s)"
                    );
                    lines += 1;
                }
                (last, last_measured, last_sign) = (now, measured, sign);
            }
        })
        .ok();
}

/// The box widths of the key set shown, by icon number; None while the
/// pad's icons are shown (or none yet).
fn shown_widths() -> Option<&'static [AtomicU32; 64]> {
    let shown = SHOWN.load(Ordering::Relaxed);
    if shown == 0 || shown == 255 {
        return None;
    }
    // The key set shown (the on-foot one where the movie has no other).
    let set = match usize::from(shown) - 1 {
        s if s < usize::from(SETS.load(Ordering::Relaxed)) => s,
        _ => 0,
    };
    WIDTHS.get(set)
}

/// The title's icons of a piece of text were made: while the keys are
/// shown, each box as wide as its icon's keys.
///
/// # Safety
/// `list` and `sizes` are the title's icon list and size array (or 0).
unsafe fn widen(list: usize, sizes: usize) {
    if sizes == 0 || list == 0 {
        return;
    }
    let Some(widths) = shown_widths() else { return };
    // SAFETY: the title's structures, as the function just filled them.
    unsafe {
        let icons = *((list + 0x18) as *const i32);
        let made = *((sizes + 0x30) as *const i32);
        if made <= 0 || made != icons || made > 6 {
            return;
        }
        for i in 0..made as usize {
            let number = *((list + 4 * i) as *const i32);
            let Some(w) = usize::try_from(number).ok().and_then(|n| widths.get(n)) else { continue };
            let w = f32::from_bits(w.load(Ordering::Relaxed));
            let size = (sizes + 8 * i) as *mut f32;
            if w > 64.0 && *size == 64.0 && *size.add(1) == 64.0 {
                *size = w;
                WIDENED.fetch_add(1, Ordering::Relaxed);
            }
        }
    }
}

unsafe extern "system" fn icons_hook(
    a1: usize,
    list: usize,
    a3: usize,
    a4: usize,
    a5: usize,
    a6: usize,
    a7: usize,
    a8: usize,
    a9: usize,
    sizes: usize,
    a11: usize,
) {
    type Icons = unsafe extern "system" fn(usize, usize, usize, usize, usize, usize, usize, usize, usize, usize, usize);
    // SAFETY: the trampoline to the title's own function; same arguments.
    let original: Icons = unsafe { std::mem::transmute(ICONS_ORIGINAL.load(Ordering::Relaxed)) };
    unsafe {
        original(a1, list, a3, a4, a5, a6, a7, a8, a9, sizes, a11);
        widen(list, sizes);
    }
}

// --- Icon elements measured as wide as their keys (CGBJ C3GLYPH). ---

/// The title's icon element (vtable image+0x619d9a0; its draw, slot 9,
/// image+0x58c9570; its measure, slot 16, image+0x5c9b9b0) shows a token
/// string (`~INPUT_...~`, at +0x160) by itself, as list and bar prompts do
/// ("[SPACE] TURN OFF", "[F] VOLUME (LOW)": an icon element, then a text
/// element after it). Its size for the layout is its content size (+0x24c),
/// which image+0x1be3bb0 gets from image+0x1be4230: n icons are
/// `n * 64 + (n - 1) * (gap + 8)` wide whatever they show (scaled to the
/// element's height there). Its draw widens each icon's box to its keys
/// ([`widen`], through image+0x2a52d80), but the layout had already put the
/// text 64 after the icon's left edge: a SPACE cap ran over "TU".
///
/// Hooked where image+0x1be4230 stores that width (`add ecx, edx; mov
/// [r8], ecx`, at image+0x1be4717: `ecx` the gaps, `edx` 64 n, `rsi` the
/// icon list the title just filled, at its frame's +0x108): the width gets
/// what the keys shown need past 64 each ([`measure_extra`]). The draw
/// spreads the icons over the measured width less their boxes, so the gaps
/// stay as they were.
const MEASURE_AT: usize = 0x1be_4717;
const MEASURE_SITE: [u8; 18] = [
    0x01, 0xd1, // add ecx, edx
    0x41, 0x89, 0x08, // mov [r8], ecx
    0xc7, 0x07, 0x40, 0x00, 0x00, 0x00, // mov dword [rdi], 0x40
    0x48, 0x81, 0xc4, 0xb8, 0x01, 0x00, 0x00, // add rsp, 0x1b8
];
const MEASURE_STOLEN: usize = 5;
/// What sets `rsi` to the icon list before the resolver's call (image+0x1be4674:
/// `lea rsi, [rsp + 0x108]`); checked by the test of the sites.
#[cfg(test)]
const MEASURE_LIST_AT: (usize, [u8; 8]) = (0x1be_4674, [0x48, 0x8d, 0xb4, 0x24, 0x08, 0x01, 0x00, 0x00]);
/// The moved `add ecx, edx; mov [r8], ecx` and the jump back.
static MEASURE_TRAMPOLINE: AtomicUsize = AtomicUsize::new(0);
/// Icon elements measured wider than the title's 64 an icon: the counter a
/// run shows (`measured_wide` in the 30 s line).
static MEASURED_WIDE: AtomicU64 = AtomicU64::new(0);

/// What the keys shown need past the title's 64 an icon, for an icon list
/// of `n64 / 64` icons (title units; 0 for the pad's icons, a list that is
/// not that count, or keys that fit).
///
/// # Safety
/// `list` is the title's icon list (numbers, their count at +0x18) or 0.
unsafe fn wide_extra(list: usize, n64: u32) -> i32 {
    let Some(widths) = shown_widths() else { return 0 };
    if list == 0 || n64 == 0 || !n64.is_multiple_of(64) || n64 / 64 > 6 {
        return 0;
    }
    let n = (n64 / 64) as usize;
    // SAFETY: the title's list, as the resolver just filled it.
    unsafe {
        if *((list + 0x18) as *const i32) != n as i32 {
            return 0;
        }
        (0..n)
            .map(|i| *((list + 4 * i) as *const i32))
            .filter_map(|number| usize::try_from(number).ok().and_then(|at| widths.get(at)))
            .map(|w| f32::from_bits(w.load(Ordering::Relaxed)))
            .filter(|&w| w > 64.0)
            .map(|w| (w - 64.0).ceil() as i32)
            .sum()
    }
}

/// Called from [`measure_entry`]: the width to add, counted; the first few
/// logged with the icons and both widths.
unsafe extern "system" fn measure_extra(list: usize, n64: u32) -> i32 {
    // SAFETY: as [`wide_extra`] asks, from the title's own frame.
    let extra = unsafe { wide_extra(list, n64) };
    if extra > 0 && MEASURED_WIDE.fetch_add(1, Ordering::Relaxed) < 8 {
        // SAFETY: as above; the count was checked.
        let icons: Vec<i32> = (0..(n64 / 64) as usize).map(|i| unsafe { *((list + 4 * i) as *const i32) }).collect();
        tracing::info!(?icons, square = n64, extra, "key glyphs: an icon element measured as wide as its keys (title units of 64 an icon)");
    }
    extra
}

/// Jumped to in place of image+0x1be4717 (`ecx` the gaps, `edx` 64 n, `rsi`
/// the list, `r8` where the width goes, `rax` the result; the stack 16-byte
/// aligned there): `ecx += measure_extra(rsi, edx)`, then the moved
/// instructions, which add `edx` and store.
#[cfg(all(windows, target_arch = "x86_64"))]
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

/// Puts the prompts' hooks in the title's image at `base` (before it runs):
/// the held-stick sign's counter, the inline icons' widths and the icon
/// elements' measured widths.
#[cfg(all(windows, target_arch = "x86_64"))]
pub(crate) fn install(base: usize) {
    if !on() {
        return;
    }
    // SAFETY: the title's own code, not running yet; checked first.
    match unsafe {
        super::detour::detour_indexed(base + SIGN_GETTER, &SIGN_GETTER_HEAD, SIGN_GETTER_STOLEN, sign_entry as *const () as usize, None)
    } {
        Ok(t) => SIGN_TRAMPOLINE.store(t, Ordering::Relaxed),
        Err(why) => tracing::warn!(why, "key glyphs: the held-stick sign is not counted; prompts that want the stick held get the mouse as the stick"),
    }
    // SAFETY: as above.
    match unsafe { super::detour::detour_indexed(base + ICONS_FN, &ICONS_HEAD, ICONS_STOLEN, icons_hook as *const () as usize, None) } {
        Ok(t) => ICONS_ORIGINAL.store(t, Ordering::Relaxed),
        Err(why) => tracing::warn!(why, "key glyphs: the text icons are not hooked; wide keys keep the square's box"),
    }
    // CGBJ C3GLYPH: icon elements (list and bar prompts) measured as wide
    // as their keys. SAFETY: as above; no branch lands inside the moved
    // bytes (two whole instructions, no relative operand).
    match unsafe {
        super::detour::detour_indexed(base + MEASURE_AT, &MEASURE_SITE, MEASURE_STOLEN, measure_entry as *const () as usize, None)
    } {
        Ok(t) => MEASURE_TRAMPOLINE.store(t, Ordering::Relaxed),
        Err(why) => tracing::warn!(why, "key glyphs: the icon elements' measure is not hooked; text after a wide key in a list starts 64 after it"),
    }
}

#[cfg(not(all(windows, target_arch = "x86_64")))]
pub(crate) fn install(_: usize) {}

fn out(input: PadInput) -> Out {
    match input {
        PadInput::A => Out::Button(bits::A),
        PadInput::B => Out::Button(bits::B),
        PadInput::X => Out::Button(bits::X),
        PadInput::Y => Out::Button(bits::Y),
        PadInput::LB => Out::Button(bits::LB),
        PadInput::RB => Out::Button(bits::RB),
        PadInput::LS => Out::Button(bits::LS),
        PadInput::RS => Out::Button(bits::RS),
        PadInput::Menu => Out::Button(bits::MENU),
        PadInput::View => Out::Button(bits::VIEW),
        PadInput::DpadUp => Out::Button(bits::UP),
        PadInput::DpadDown => Out::Button(bits::DOWN),
        PadInput::DpadLeft => Out::Button(bits::LEFT),
        PadInput::DpadRight => Out::Button(bits::RIGHT),
        PadInput::LT => Out::LeftTrigger,
        PadInput::RT => Out::RightTrigger,
        PadInput::Stick(right, d) => Out::Stick(right, d),
    }
}

/// The key bound to `input` on foot, as the key hints name it.
#[cfg(test)]
fn key(map: &kbm::Map, input: PadInput) -> Option<String> {
    key_in(map, 0, input)
}

/// The key bound to `input` in map `mode` ([`kbm::MODES`]).
fn key_in(map: &kbm::Map, mode: usize, input: PadInput) -> Option<String> {
    map.key_for(mode, out(input)).map(str::to_owned)
}

/// Key sets in the movie, and which each map shows ([`kbm::MODES`] order).
static SETS: AtomicU8 = AtomicU8::new(1);
static SET_OF_MODE: [AtomicU8; 6] = [const { AtomicU8::new(0) }; 6];

/// Which key set each map shows, tried in this order until the movie has
/// room: one per map; on foot, the ground vehicles (the car's keys), the
/// air (the helicopter's); on foot and the vehicles (the car's); on foot.
const PLANS: [[u8; 6]; 4] = [[0, 1, 2, 3, 4, 5], [0, 1, 1, 1, 2, 2], [0, 1, 1, 1, 1, 1], [0; 6]];

/// The icon movie with keys for `map`, with as many key sets as fit (see
/// [`PLANS`]), and the plan used.
fn make_movie(original: &[u8], map: &kbm::Map, font: &kg::Font, pad: kg::Pad) -> Result<(kg::Movie, [u8; 6]), kg::Error> {
    let mut last = None;
    for plan in PLANS {
        let sets = usize::from(*plan.iter().max().unwrap_or(&0)) + 1;
        // Each set's keys are those of the first map that shows it.
        let mode_of = |s: usize| plan.iter().position(|&p| usize::from(p) == s).unwrap_or(0);
        match kg::patch_movie_sets(original, sets, &|s, input| key_in(map, mode_of(s), input), font, pad) {
            Ok(movie) => return Ok((movie, plan)),
            Err(e @ kg::Error::TooBig { .. }) => last = Some(e),
            Err(e) => return Err(e),
        }
    }
    Err(last.unwrap_or(kg::Error::Malformed("no plan")))
}

/// Inflates zlib streams one after another (each 16-byte aligned, each
/// but the last 64 KiB inflated), as the archive keeps a big file.
fn inflate_chain(packed: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut pos = 0;
    while pos < packed.len() {
        let mut chunk = vec![0; 1 << 16];
        let mut inflate = zlib_rs::Inflate::new(true, 15);
        let status = inflate.decompress(&packed[pos..], &mut chunk, zlib_rs::InflateFlush::Finish);
        if !matches!(status, Ok(zlib_rs::Status::StreamEnd)) {
            break;
        }
        let n = inflate.total_out() as usize;
        out.extend_from_slice(&chunk[..n]);
        pos = (pos + inflate.total_in() as usize).next_multiple_of(16);
        if n < 1 << 16 {
            break;
        }
    }
    out
}

/// The interface font, from the font library read by `read` (the
/// archive's bytes at an offset); our own if that fails.
fn font(read: &dyn Fn(u64, &mut [u8]) -> bool) -> kg::Font {
    let mut packed = vec![0; FONT_LIBRARY_PACKED];
    let library = if read(FONT_LIBRARY_AT, &mut packed) {
        inflate_chain(&packed)
    } else {
        Vec::new()
    };
    match kg::Font::from_movie(&library, kg::FONT_NAME) {
        Some(font) => font,
        None => {
            tracing::warn!(
                read = library.len(),
                "key glyphs: the interface font was not found; names in our own font"
            );
            kg::Font::builtin()
        }
    }
}

/// The movie with keys for the key map in use, made once.
fn patched(original: &[u8], read: &dyn Fn(u64, &mut [u8]) -> bool) -> Option<&'static kg::Movie> {
    static MOVIE: OnceLock<Option<kg::Movie>> = OnceLock::new();
    MOVIE
        .get_or_init(|| {
            let map = kbm::load();
            let font = font(read);
            let pad = pad();
            // As many key sets as fit ([`PLANS`]).
            match make_movie(original, &map, &font, pad) {
                Ok((movie, plan)) => {
                    SETS.store(movie.sets as u8, Ordering::Relaxed);
                    for (slot, &s) in SET_OF_MODE.iter().zip(&plan) {
                        slot.store(s, Ordering::Relaxed);
                    }
                    if on() && SHOWN.load(Ordering::Relaxed) != 255 {
                        reshow();
                    }
                    let shows: Vec<String> = kbm::MODES.iter().zip(&plan).map(|(m, s)| format!("{m}:{s}")).collect();
                    tracing::info!(
                        maps = %shows.join(", "),
                        sets = movie.sets,
                        set_icons = movie.set_icons,
                        icons = movie.icons,
                        shapes = movie.shapes,
                        font = movie.font,
                        pad = ?pad,
                        ds4 = movie.ds4,
                        exports_dropped = movie.exports_dropped,
                        used = movie.used,
                        room = original.len(),
                        held_stick = movie.held_stick,
                        "key glyphs: keys and pad icons drawn for the button icon movie"
                    );
                    let mut wide = Vec::new();
                    for &(set, number, x0, x1) in &movie.extents {
                        let w = box_width(x0, x1);
                        if let Some(slot) = WIDTHS.get(usize::from(set)).and_then(|s| s.get(usize::from(number)))
                            && w > 0.0
                        {
                            slot.store(w.to_bits(), Ordering::Relaxed);
                            wide.push(format!("set {set}/{number}:{w}"));
                        }
                    }
                    tracing::info!(wide = %wide.join(" "), "key glyphs: text boxes of icons wider than the square (icon: pixels of 64)");
                    count_reads();
                    log_widened();
                    Some(movie)
                }
                Err(e) => {
                    tracing::warn!(error = %e, "key glyphs: no keys; the button icons stay as they are");
                    None
                }
            }
        })
        .as_ref()
}

/// Bytes a zlib-only DirectStorage request just inflated, and a reader of
/// the file they came from: the button icon movie gets its keys.
pub(crate) fn inflated(bytes: &mut [u8], read: &dyn Fn(u64, &mut [u8]) -> bool) {
    if bytes.len() != kg::MOVIE_LEN || !bytes.starts_with(b"GFX") {
        return;
    }
    if !kg::is_icon_movie(bytes) {
        if on() {
            tracing::info!(
                hash = format_args!("{:#x}", kg::fnv1a(bytes)),
                "key glyphs: a movie of the icon movie's length, not it"
            );
        }
        return;
    }
    // The title reads its button icons as its start screen comes up: our
    // settings menu opens over it (docs/topics/controls.md, "Settings menu").
    #[cfg(windows)]
    crate::modules::vinput::glue::menu::open_at_start();
    if !on() {
        return;
    }
    tracing::info!("key glyphs: the button icon movie recognised as it was read");
    if let Some(movie) = patched(bytes, read) {
        bytes.copy_from_slice(&movie.bytes);
        tracing::info!("key glyphs: the button icon movie replaced by the one with keys");
    }
}

/// The input in use, as `gameinput` decides it: the icons show the keys
/// while the keyboard and mouse are, the pad's set while a pad is.
pub(super) fn input(keyboard: bool, mode: usize) {
    if on() {
        INPUT.store(if keyboard { 1 + mode.min(5) as u8 } else { 0 }, Ordering::Relaxed);
        reshow();
    }
}

/// The input in use as last told: 0 a pad, else 1 + the map.
static INPUT: AtomicU8 = AtomicU8::new(0);

/// Shows the set for the input in use: the pad's, or the key set the map's
/// plan names (the chooser falls back to the on-foot keys where an icon has
/// no keys of that set).
fn reshow() {
    let set = match INPUT.load(Ordering::Relaxed) {
        0 => 0,
        m => 1 + SET_OF_MODE.get(usize::from(m - 1)).map_or(0, |s| s.load(Ordering::Relaxed)),
    };
    show(set);
}

/// What [`export`] wrote.
#[allow(dead_code)] // the main tree's `victory` key picture export; larp's app has no such command
pub struct Exported {
    pub keys: usize,
    /// The title's interface font (else ours: no `data.rpf` read).
    pub game_font: bool,
}

/// Writes a picture of every key a keymap can bind, as the game's prompts
/// draw its cap, to `out`: `<name>.png` (`height` pixels high, transparent
/// round the cap) and `<name>.svg`, `<name>` as the keymap file names the
/// key (`W`, `LShift`, `Mouse1`, `WheelUp`, `PageUp`, `Numpad7`, `F13`),
/// and `keys.json` listing them (name, the cap's text, files, size). The
/// names are in the title's font when `game_dir` holds its `data.rpf`
/// (build 1.0.2.1), else in our own.
#[cfg(windows)]
#[allow(dead_code)] // the main tree's `victory` key picture export; larp's app has no such command
pub fn export(
    game_dir: Option<&std::path::Path>,
    out: &std::path::Path,
    height: u32,
) -> std::io::Result<Exported> {
    use std::os::windows::fs::FileExt;
    let archive = game_dir.and_then(|d| std::fs::File::open(d.join("data.rpf")).ok());
    let read = |at: u64, buf: &mut [u8]| {
        archive
            .as_ref()
            .is_some_and(|f| f.seek_read(buf, at).is_ok_and(|n| n == buf.len()))
    };
    let font = if archive.is_some() {
        font(&read)
    } else {
        kg::Font::builtin()
    };
    let game_font = font.name == kg::FONT_NAME;
    std::fs::create_dir_all(out)?;
    let mut index = String::from("[\n");
    let keys = kbm::bindable_keys();
    for (i, (name, cap)) in keys.iter().enumerate() {
        let shown = kg::token(cap);
        if let kg::Token::Text(t) = &shown
            && !font.has(t)
        {
            tracing::warn!(key = %name, cap, "key icons: the font lacks a letter of this cap");
        }
        let Some(p) = kg::key_picture(&font, cap, height) else {
            return Err(std::io::Error::other(format!("{name}: the cap did not read back")));
        };
        std::fs::write(out.join(format!("{name}.png")), png_rgba(p.width, p.height, &p.rgba))?;
        std::fs::write(out.join(format!("{name}.svg")), &p.svg)?;
        let json = |s: &str| s.replace('\\', "\\\\").replace('"', "\\\"");
        index += &format!(
            "  {{\"name\": \"{}\", \"cap\": \"{}\", \"png\": \"{}.png\", \"svg\": \"{}.svg\", \"width\": {}, \"height\": {}}}{}\n",
            json(name),
            json(cap),
            json(name),
            json(name),
            p.width,
            p.height,
            if i + 1 < keys.len() { "," } else { "" }
        );
    }
    index += "]\n";
    std::fs::write(out.join("keys.json"), index)?;
    Ok(Exported {
        keys: keys.len(),
        game_font,
    })
}

/// A PNG of `width * height` straight-alpha RGBA pixels.
#[allow(dead_code)] // the main tree's `victory` key picture export; larp's app has no such command
fn png_rgba(width: u32, height: u32, rgba: &[u8]) -> Vec<u8> {
    fn chunk(png: &mut Vec<u8>, kind: &[u8; 4], data: &[u8]) {
        png.extend((data.len() as u32).to_be_bytes());
        let start = png.len();
        png.extend(kind);
        png.extend(data);
        let mut crc = !0u32;
        for &b in &png[start..] {
            crc ^= u32::from(b);
            for _ in 0..8 {
                crc = (crc >> 1) ^ (0xedb8_8320 & (crc & 1).wrapping_neg());
            }
        }
        png.extend((!crc).to_be_bytes());
    }
    let row = width as usize * 4;
    let mut raw = Vec::with_capacity((row + 1) * height as usize);
    for line in rgba.chunks_exact(row.max(1)) {
        raw.push(0);
        raw.extend_from_slice(line);
    }
    let mut png = b"\x89PNG\r\n\x1a\n".to_vec();
    let mut header = Vec::new();
    header.extend(width.to_be_bytes());
    header.extend(height.to_be_bytes());
    header.extend([8, 6, 0, 0, 0]); // 8-bit RGBA
    chunk(&mut png, b"IHDR", &header);
    let mut packed = vec![0u8; zlib_rs::compress_bound(raw.len())];
    let (idat, _) = zlib_rs::compress_slice(&mut packed, &raw, zlib_rs::DeflateConfig::new(9));
    chunk(&mut png, b"IDAT", idat);
    chunk(&mut png, b"IEND", &[]);
    png
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Core 3: the keys are on the prompts unless switched off, and the
    /// pad's set is PlayStation's once a Sony pad was seen (or asked for).
    #[test]
    fn glyphs_are_on_by_default_and_the_pad_set_follows_the_pad() {
        assert!(glyphs_wanted(None));
        assert!(glyphs_wanted(Some("solid")) && glyphs_wanted(Some("1")) && glyphs_wanted(Some("on")));
        assert!(!glyphs_wanted(Some("0")) && !glyphs_wanted(Some(" OFF ")));
        assert!(matches!(pad_for("", false), kg::Pad::Xbox));
        assert!(matches!(pad_for("auto", true), kg::Pad::Ds4));
        assert!(matches!(pad_for("xbox", true), kg::Pad::Xbox));
        assert!(matches!(pad_for("ds4", false), kg::Pad::Ds4));
    }

    /// Every bindable key has a cap that draws, and no two keys of
    /// different caps share a file name.
    #[test]
    fn every_bindable_key_draws() {
        let font = kg::Font::builtin();
        let keys = kbm::bindable_keys();
        assert!(keys.len() > 110, "{}", keys.len());
        for (name, cap) in &keys {
            let p = kg::key_picture(&font, cap, 64).unwrap_or_else(|| panic!("{name}"));
            assert_eq!(p.rgba.len(), (p.width * p.height * 4) as usize, "{name}");
            assert!(p.rgba.chunks(4).any(|px| px[3] == 255), "{name}: nothing drawn");
        }
        let mut names: Vec<String> = keys.iter().map(|(n, _)| n.to_ascii_lowercase()).collect();
        names.sort();
        let len = names.len();
        names.dedup();
        assert_eq!(names.len(), len, "a name twice");
        let png = png_rgba(2, 1, &[1, 2, 3, 4, 5, 6, 7, 8]);
        assert!(png.starts_with(b"\x89PNG"));
    }

    /// A wide key's text box: the title's 64 x 64 box of each icon becomes
    /// as wide as the keys reach (SPACE wider, F the square) while the keys
    /// are shown. The movie starts a wide key where a single key starts in
    /// the square, so the box holds it with the box's gap to the words each
    /// side as the title draws it (the gap times the scale in): no shift.
    /// The tests that set [`SHOWN`] and [`WIDTHS`] take turns.
    static GLOBALS: std::sync::Mutex<()> = std::sync::Mutex::new(());

    #[test]
    fn wide_keys_get_wide_text_boxes() {
        let _turn = GLOBALS.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let font = kg::Font::builtin();
        // Single keys fit the square; SPACE does not.
        let art_w = |name: &str| kg::key_picture(&font, name, 64).unwrap().width;
        assert!(art_w("SPACE") > art_w("F"));
        assert_eq!(box_width(50, 1230), 0.0, "a single key: the square");
        // SPACE from the single key's margin (50 twips) to 2435: the box to
        // 50 past it, 124.25 pixels of 64, whole.
        let space = box_width(50, 2435);
        assert_eq!(space, 125.0);

        // The title's structures: two icons (numbers 30, 31), sizes 64 x 64.
        for slot in WIDTHS.iter().flatten() {
            slot.store(0, Ordering::Relaxed);
        }
        WIDTHS[0][30].store(space.to_bits(), Ordering::Relaxed);
        let mut list = [0i32; 8];
        list[0] = 30;
        list[1] = 31;
        list[6] = 2; // count at +0x18
        let mut sizes = [64.0f32; 14];
        sizes[12] = f32::from_bits(2); // count at +0x30
        let (l, s) = (list.as_mut_ptr() as usize, sizes.as_mut_ptr() as usize);
        SHOWN.store(0, Ordering::Relaxed);
        unsafe { widen(l, s) };
        assert_eq!(sizes[0], 64.0, "the pad's icons keep the square");
        SHOWN.store(1, Ordering::Relaxed);
        unsafe { widen(l, s) };
        assert_eq!((sizes[0], sizes[1], sizes[2], sizes[3]), (space, 64.0, 64.0, 64.0));
        // Counts that do not match: left alone (written through the pointers
        // the hook reads).
        unsafe {
            (s as *mut f32).write(64.0);
            (l as *mut i32).add(6).write(3);
            widen(l, s);
        }
        assert_eq!(sizes[0], 64.0);
        SHOWN.store(255, Ordering::Relaxed);
        WIDTHS[0][30].store(0, Ordering::Relaxed);
    }

    /// The user's list prompt of 2026-12-06: "[SPACE] TURN OFF" read "SPACE
    /// URN OFF", "[F] VOLUME (LOW)" was fine. The icon element's measure
    /// (image+0x1be4230) gave every icon 64 whatever its keys, and the
    /// text element after it started there. With the keys shown, a SPACE
    /// element now measures 125 (its box) and an F element 64; two icons
    /// add each one's extra; the pad's icons and lists of another count are
    /// left as the title measures them. (CGBJ C3GLYPH)
    #[test]
    fn icon_elements_are_measured_as_wide_as_their_keys() {
        let _turn = GLOBALS.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        for slot in WIDTHS.iter().flatten() {
            slot.store(0, Ordering::Relaxed);
        }
        let space = box_width(50, 2435);
        let shift = box_width(50, 2235);
        assert!(space > 64.0 && shift > 64.0, "{space} {shift}");
        WIDTHS[0][30].store(space.to_bits(), Ordering::Relaxed); // A: SPACE
        WIDTHS[0][34].store(shift.to_bits(), Ordering::Relaxed); // LB: SHIFT
        // Y (33): F, the square.
        let list_of = |numbers: &[i32]| {
            let mut l = [0i32; 8];
            l[..numbers.len()].copy_from_slice(numbers);
            l[6] = numbers.len() as i32;
            l
        };
        let extra = |l: &[i32; 8], n64: u32| unsafe { wide_extra(l.as_ptr() as usize, n64) };
        let (a, y, a_lb) = (list_of(&[30]), list_of(&[33]), list_of(&[30, 34]));

        SHOWN.store(0, Ordering::Relaxed);
        assert_eq!(extra(&a, 64), 0, "the pad's icons: the title's square");
        SHOWN.store(1, Ordering::Relaxed);
        assert_eq!(extra(&a, 64), space as i32 - 64);
        assert_eq!(64 + extra(&a, 64), 125, "SPACE: the text starts after its 125");
        assert_eq!(extra(&y, 64), 0, "F fits the square");
        assert_eq!(extra(&a_lb, 128), (space - 64.0 + shift - 64.0) as i32);
        // A count that is not the title's (64 n): left alone.
        assert_eq!(extra(&a, 128), 0);
        assert_eq!(extra(&a, 100), 0);
        assert_eq!(unsafe { wide_extra(0, 64) }, 0);
        // The hook as the title meets it (its registers, through the stub
        // and the moved instructions): the stored width grows by the extra.
        #[cfg(all(windows, target_arch = "x86_64"))]
        {
            MEASURE_TRAMPOLINE.store(measure_tail as *const () as usize, Ordering::Relaxed);
            let before = MEASURED_WIDE.load(Ordering::Relaxed);
            let width = |l: &[i32; 8], gaps: u32, n64: u32| unsafe { measure_harness(l.as_ptr() as usize, gaps, n64) };
            assert_eq!(width(&a, 0, 64), 125);
            assert_eq!(width(&y, 0, 64), 64);
            // Two icons, gaps (0 + 8) between: the title's 136, plus both extras.
            assert_eq!(width(&a_lb, 8, 128), 136 + (space - 64.0 + shift - 64.0) as u32);
            assert_eq!(MEASURED_WIDE.load(Ordering::Relaxed) - before, 2);
            SHOWN.store(0, Ordering::Relaxed);
            assert_eq!(width(&a, 0, 64), 64, "the pad's: as the title measures");
        }
        SHOWN.store(255, Ordering::Relaxed);
        for slot in WIDTHS.iter().flatten() {
            slot.store(0, Ordering::Relaxed);
        }
    }

    /// Enters [`measure_entry`] as image+0x1be4717 does: `rsi` the list,
    /// `ecx` the gaps, `edx` 64 n, `rax` the title's result (a mark), the
    /// stack 16-byte aligned. Returns what [`measure_tail`] stores.
    #[cfg(all(windows, target_arch = "x86_64"))]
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

    /// The moved instructions' stand-in: `add ecx, edx`, then the width out
    /// (or -1 if `rax` or `rsi` was not kept), back to the harness's caller.
    #[cfg(all(windows, target_arch = "x86_64"))]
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

    /// What the prompts' hooks rely on, in the game file when it is here:
    /// the getter's and the icon maker's first bytes, the icon maker's 64.0
    /// box, the getter's name.
    #[test]
    fn the_prompt_hooks_match_1_0_2_1() {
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
        bytes(SIGN_GETTER, &SIGN_GETTER_HEAD);
        bytes(ICONS_FN, &ICONS_HEAD);
        // CGBJ C3GLYPH: the icon elements' measure: the width's store, and
        // `rsi` set to the icon list before the resolver's call.
        bytes(MEASURE_AT, &MEASURE_SITE);
        bytes(MEASURE_LIST_AT.0, &MEASURE_LIST_AT.1);
        // The icons' box: 64.0.
        let o = file(0x615_a3d8);
        assert_eq!(f32::from_le_bytes(exe[o..o + 4].try_into().unwrap()), 64.0);
        // The getter's name in the class's table (its string).
        bytes(0x678_0f54, b"serverString\0");
    }

    #[test]
    fn the_counting_tail_falls_through() {
        let t = counting_tail(0x1122_3344_5566_7788);
        assert_eq!(t.len(), GETTER_TAIL.len());
        assert_eq!(&t[2..10], &0x1122_3344_5566_7788u64.to_le_bytes());
        // Ends with a jump of 0: on to the next byte, the name's load.
        assert_eq!(&t[14..], &[0xeb, 0x00]);
        // The original's jump lands there too: 5 + 0x0b = 16.
        assert_eq!(GETTER_TAIL[0], 0xe9);
        assert_eq!(
            5 + i32::from_le_bytes(GETTER_TAIL[1..5].try_into().unwrap()),
            16
        );
    }

    #[test]
    fn the_default_map_names_the_usual_keys() {
        let map = kbm::Map::defaults();
        let k = |p| key(&map, p).unwrap_or_default();
        // C3ATTACK: LMB is RT only with a gun; H (grab) is RT always.
        assert_eq!(k(PadInput::RT), "H");
        assert_eq!(k(PadInput::LT), "RMB");
        assert_eq!(k(PadInput::A), "SPACE");
        assert_eq!(k(PadInput::X), "R");
        assert_eq!(k(PadInput::Y), "F");
        assert_eq!(k(PadInput::B), "CTRL");
        assert_eq!(k(PadInput::Menu), "ESC");
        assert_eq!(k(PadInput::View), "P");
        assert_eq!(k(PadInput::DpadUp), "UP");
        assert_eq!(k(PadInput::DpadRight), "E");
        assert_eq!(k(PadInput::LS), "SHIFT");
        assert_eq!(k(PadInput::RS), "C");
        assert_eq!(k(PadInput::Stick(false, 0)), "W");
    }

    /// With the title's files (`VICTORY_GAME_DIR`): the icon movie in
    /// `data.rpf` (a zlib stream at a place found offline, build 1.0.2.1)
    /// is the one known; the interface font is read from the font library;
    /// the movie gets keys within its length that read back.
    /// `VICTORY_KEY_GLYPHS_DUMP=<dir>` writes the movies there for a look.
    #[test]
    fn the_titles_icon_movie_gets_keys() {
        let Some(dir) = std::env::var_os("VICTORY_GAME_DIR") else {
            eprintln!("VICTORY_GAME_DIR not set: skipped");
            return;
        };
        use std::os::windows::fs::FileExt;
        const MOVIE_AT: u64 = 0x117d_7000;
        let Ok(f) = std::fs::File::open(std::path::Path::new(&dir).join("data.rpf")) else {
            eprintln!("no data.rpf: skipped");
            return;
        };
        let read = |at: u64, buf: &mut [u8]| f.seek_read(buf, at).is_ok_and(|n| n == buf.len());
        let mut packed = vec![0; 12_288];
        assert!(read(MOVIE_AT, &mut packed));
        let movie = inflate_chain(&packed);
        assert!(kg::is_icon_movie(&movie));
        let font = font(&read);
        assert_eq!(font.name, kg::FONT_NAME);
        assert!(font.has("ABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789"));
        let map = kbm::Map::defaults();
        let patched =
            kg::patch_movie(&movie, &|p| key(&map, p), &font, kg::Pad::Xbox).expect("keys");
        let ds4 = kg::patch_movie(&movie, &|p| key(&map, p), &font, kg::Pad::Ds4).expect("ds4");
        eprintln!(
            "ds4: icons {} used {} exports dropped {}",
            ds4.ds4, ds4.used, ds4.exports_dropped
        );
        assert_eq!(ds4.ds4, 12);
        assert!(kg::verify(&ds4.bytes).expect("reads back").sprites >= 38 + 20);
        eprintln!(
            "icons {} shapes {} font {} used {} of {} ds4 {} exports dropped {}",
            patched.icons,
            patched.shapes,
            patched.font,
            patched.used,
            movie.len(),
            patched.ds4,
            patched.exports_dropped
        );
        assert_eq!(patched.bytes.len(), kg::MOVIE_LEN);
        assert_eq!(patched.icons, 38);
        let summary = kg::verify(&patched.bytes).expect("reads back");
        // Each icon, its pad set and its keys set.
        assert!(summary.sprites >= 38 + 20);
        // A key set per map, as the layer makes it: fits (dropping the
        // export table if it must), reads back, the named children there.
        for pad in [kg::Pad::Ds4, kg::Pad::Xbox] {
            let (per_map, plan) = make_movie(&movie, &map, &font, pad).expect("some key sets fit");
            eprintln!(
                "{pad:?}: plan {plan:?} sets {} set icons {} used {} of {} exports dropped {} held stick {}",
                per_map.sets,
                per_map.set_icons,
                per_map.used,
                movie.len(),
                per_map.exports_dropped,
                per_map.held_stick
            );
            // At least the vehicles' keys apart from the on-foot ones.
            assert!(per_map.sets >= 2, "{plan:?}");
            assert!(per_map.set_icons > 5);
            assert_eq!(per_map.held_stick, 9);
            kg::verify(&per_map.bytes).expect("reads back");
        }
        // Our own font fits too.
        let builtin = kg::patch_movie(
            &movie,
            &|p| key(&map, p),
            &kg::Font::builtin(),
            kg::Pad::Xbox,
        )
        .expect("keys");
        kg::verify(&builtin.bytes).expect("reads back");
        if let Some(out) = std::env::var_os("VICTORY_KEY_GLYPHS_DUMP") {
            let out = std::path::Path::new(&out);
            std::fs::write(out.join("input_icons.original.gfx"), &movie).unwrap();
            std::fs::write(out.join("input_icons.keys.gfx"), &patched.bytes).unwrap();
            std::fs::write(out.join("input_icons.builtin.gfx"), &builtin.bytes).unwrap();
            std::fs::write(out.join("input_icons.ds4.gfx"), &ds4.bytes).unwrap();
        }
    }
}
