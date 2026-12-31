//! C3EHOOK: where the time of the title's ray-tracing scene item goes (`FUN_14093cd10`, `c3bv boost:` `instances_own`;
//! docs/topics/enginehook-ports.md "The scene item").
//!
//! The item is one function, `FUN_1416ef290`, on one recording thread. Three things in it are calls of their own, each made from
//! one or two places alone, and are timed there:
//!
//! - `walk`: `FUN_143261fd0`, once a scene: every object of the frame looked up, its structure found or asked for, its
//!   instances written;
//! - `child`: `FUN_143266060`, once a scene that has any: the scene's second round;
//! - `builds`: `FUN_143260db0`, once a frame: the bottom levels built and updated and the top levels, our own recording of them
//!   included (`c3bv rtread:` `ms`).
//!
//! The rest of `instances_own` is the copies between them. The line `c3ehook scene:` has all of it a frame, every 5 s, with the
//! walk of the sun's scene (C3LIGHT's sun by rays) beside the others'.
//!
//! The line `c3ehook trees:` tells which trees and bending bodies have their structure updated for the sun alone. The scenes are
//! walked in the order they were made in. The function for such an object (`FUN_143269cd0`) updates a structure where it meets the
//! object first and takes it as it is in every later scene; so what the sun's scene updates is the sun's alone only where that
//! scene comes after the others, which `sun_at` says. By distance, since only the far ones could be let stand for a frame.
//!
//! Only with `LARP_SIXTY`: without it no call is changed.

use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering::Relaxed};
use std::time::Instant;

use larp_gpu::threadset::each_step;
use larp_loader::callhook::{Regs, redirect_call};

/// The build whose places these are (its BLAKE3).
const BUILD: &str = "b99f876b74d4a77f03af5f878223b27bd647b5c35a79d5decd9f716504239e93";

/// The calls: where, their five bytes, what they call, and which of [`TIMES`] they are.
const CALLS: [(usize, [u8; 5], usize, usize); 4] = [
    (0x16E_FAB6, [0xE8, 0x15, 0x25, 0xB7, 0x01], 0x326_1FD0, 0),
    (0x16F_014C, [0xE8, 0x0F, 0x5F, 0xB7, 0x01], 0x326_6060, 1),
    (0x16F_20DA, [0xE8, 0xD1, 0xEC, 0xB6, 0x01], 0x326_0DB0, 2),
    (0x16F_221B, [0xE8, 0x90, 0xEB, 0xB6, 0x01], 0x326_0DB0, 2),
];
const NAMES: [&str; 3] = ["walk", "child", "builds"];

/// The function for a tree or a bending body, its two calls in the walk; its update of a structure, and that call.
const BENDING: usize = 0x326_9CD0;
const BENDING_CALLS: [(usize, [u8; 5]); 2] =
    [(0x326_306E, [0xE8, 0x5D, 0x6C, 0, 0]), (0x326_4DDF, [0xE8, 0xEC, 0x4E, 0, 0])];
const UPDATE: usize = 0x4EE_12F0;
const UPDATE_CALL: usize = 0x326_A93F;
/// In that function's frame, from its stack pointer: the object's place, from the camera, as three f32.
const FROM_CAMERA: usize = 0x100;

/// The scenes: their array, how many, the size of one; and the pointer to the sun's.
const SCENES: usize = 0x840_A500;
const SCENE_COUNT: usize = 0x840_A4F4;
const SCENE_SIZE: usize = 0x460;
const SUN_SCENE: usize = 0x84D_5F40;

/// Of a scene: how many objects its two lists hold (u32; each list's address lies behind its count).
const HELD: [usize; 2] = [0xAC, 0x9C];

static TARGET: [AtomicUsize; 3] = [const { AtomicUsize::new(0) }; 3];

struct Times {
    calls: AtomicU64,
    ns: AtomicU64,
    longest: AtomicU64,
}

static TIMES: [Times; 3] =
    [const { Times { calls: AtomicU64::new(0), ns: AtomicU64::new(0), longest: AtomicU64::new(0) } }; 3];
/// What the two lists of the scenes held, as the walk began.
static OBJECTS: [AtomicU64; 2] = [const { AtomicU64::new(0) }; 2];
static FRAME: AtomicU64 = AtomicU64::new(0);

static BASE: AtomicUsize = AtomicUsize::new(0);
/// Whether the scene being walked is the sun's (0 or 1): one thread walks them, one after another.
static IN_SUN: AtomicUsize = AtomicUsize::new(0);
/// The sun's part of `walk`, in ns.
static SUN_WALK: AtomicU64 = AtomicU64::new(0);
/// Trees and bending bodies put into the others' scenes and into the sun's.
static PLACED: [AtomicU64; 2] = [const { AtomicU64::new(0) }; 2];
/// Of these, the structures updated there, by distance: up to [`BANDS`], and beyond.
static UPDATED: [[AtomicU64; 4]; 2] = [const { [const { AtomicU64::new(0) }; 4] }; 2];
const BANDS: [f32; 3] = [32.0, 64.0, 128.0];

/// A word of the title's image; 0 before [`install`].
fn word<T: Copy + Default>(rva: usize) -> T {
    match BASE.load(Relaxed) {
        0 => T::default(),
        // SAFETY: an aligned word of the mapped image, which the title writes whole.
        base => unsafe { ((base + rva) as *const T).read_volatile() },
    }
}

/// `builds` has five arguments, the fifth on the stack; the other two have one. (For them the rest is what the registers and
/// the caller's own stack hold, passed on unread.)
type Called = extern "system" fn(u64, u64, u64, u64, u64) -> u64;

fn timed(which: usize, [a, b, c, d, e]: [u64; 5]) -> u64 {
    // SAFETY: the function the call named, set before the call was changed; it gets the arguments it would have had.
    let called: Called = unsafe { std::mem::transmute(TARGET[which].load(Relaxed)) };
    let from = Instant::now();
    let answer = called(a, b, c, d, e);
    let ns = from.elapsed().as_nanos() as u64;
    let of = &TIMES[which];
    of.calls.fetch_add(1, Relaxed);
    of.ns.fetch_add(ns, Relaxed);
    of.longest.fetch_max(ns, Relaxed);
    answer
}

extern "system" fn walk(scene: u64, b: u64, c: u64, d: u64, e: u64) -> u64 {
    for (total, held) in OBJECTS.iter().zip(HELD) {
        // SAFETY: the scene the title is about to walk; it reads the same fields.
        total.fetch_add(u64::from(unsafe { *((scene as usize + held) as *const u32) }), Relaxed);
    }
    let sun = usize::from(scene != 0 && scene as usize == word::<usize>(SUN_SCENE));
    IN_SUN.store(sun, Relaxed);
    let from = Instant::now();
    let answer = timed(0, [scene, b, c, d, e]);
    if sun == 1 {
        SUN_WALK.fetch_add(from.elapsed().as_nanos() as u64, Relaxed);
    }
    answer
}

type Bending = extern "system" fn(u64, u64, u64, u64, u64, u64, u64, u64) -> u64;
static BENDING_AT: AtomicUsize = AtomicUsize::new(0);

/// Four of the eight arguments lie on the stack; each is passed on as the eight bytes that stand there.
#[allow(clippy::too_many_arguments)]
extern "system" fn bending(a: u64, b: u64, c: u64, d: u64, e: u64, f: u64, g: u64, h: u64) -> u64 {
    // SAFETY: the function the call named, set before the call was changed, with the arguments it would have had.
    let called: Bending = unsafe { std::mem::transmute(BENDING_AT.load(Relaxed)) };
    let answer = called(a, b, c, d, e, f, g, h);
    if answer as u8 != 0 {
        PLACED[IN_SUN.load(Relaxed)].fetch_add(1, Relaxed);
    }
    answer
}

fn band([x, y, z]: [f32; 3]) -> usize {
    let far = x * x + y * y + z * z;
    BANDS.iter().position(|b| far < b * b).unwrap_or(BANDS.len())
}

unsafe extern "C" fn updated(regs: *mut Regs) {
    // SAFETY: the saved registers of the call in `BENDING`; behind its return address lies that function's frame, which holds
    // the object's place by then.
    let place = unsafe { ((&raw const (*regs).ret as usize + 8 + FROM_CAMERA) as *const [f32; 3]).read() };
    UPDATED[IN_SUN.load(Relaxed)][band(place)].fetch_add(1, Relaxed);
}

extern "system" fn child(a: u64, b: u64, c: u64, d: u64, e: u64) -> u64 {
    timed(1, [a, b, c, d, e])
}

extern "system" fn builds(a: u64, b: u64, c: u64, d: u64, e: u64) -> u64 {
    timed(2, [a, b, c, d, e])
}

/// # Safety
/// `base` is the mapped title image, and no title code runs yet.
pub unsafe fn install(hash: &str, base: usize) {
    if larp_gpu::sixty::on() == 0 || !hash.eq_ignore_ascii_case(BUILD) {
        return;
    }
    let hooks: [Called; 3] = [walk, child, builds];
    for (at, old, target, which) in CALLS {
        TARGET[which].store(base + target, Relaxed);
        // SAFETY: a direct call of this build, compared before the write; the hook passes all its arguments on.
        if let Err(e) = unsafe { larp_loader::call_site(base + at, &old, hooks[which] as usize) } {
            tracing::warn!("the scene item's times: {at:#x} not placed: {e}; {} is not whole", NAMES[which]);
        }
    }
    BENDING_AT.store(base + BENDING, Relaxed);
    BASE.store(base, Relaxed);
    for (at, old) in BENDING_CALLS {
        // SAFETY: a direct call of this build, compared before the write; the hook passes all its arguments on.
        if let Err(e) = unsafe { larp_loader::call_site(base + at, &old, bending as *const () as usize) } {
            tracing::warn!("the scene item's trees: {at:#x} not placed: {e}");
        }
    }
    // SAFETY: a direct call of this build, compared before the write; no title code runs yet.
    if let Err(e) = unsafe { redirect_call(base + UPDATE_CALL, base + UPDATE, updated) } {
        tracing::warn!("the scene item's trees: {UPDATE_CALL:#x} not placed: {e}");
    }
    each_step(line);
}

fn line() {
    let now = larp_gpu::frame::current();
    let frames = now.saturating_sub(FRAME.swap(now, Relaxed)).max(1) as f64;
    if TIMES[0].calls.load(Relaxed) == 0 {
        return;
    }
    let parts: Vec<String> = NAMES
        .iter()
        .zip(&TIMES)
        .map(|(name, of)| {
            let [calls, ns, longest] = [&of.calls, &of.ns, &of.longest].map(|n| n.swap(0, Relaxed) as f64);
            format!("{name}={:.2} {name}_calls={:.1} {name}_longest={:.2}", ns / 1e6 / frames, calls / frames, longest / 1e6)
        })
        .collect();
    let [first, second] = OBJECTS.each_ref().map(|n| n.swap(0, Relaxed) as f64 / frames);
    let sun = SUN_WALK.swap(0, Relaxed) as f64 / 1e6 / frames;
    tracing::info!("c3ehook scene: {} walk_sun={sun:.2} objects={first:.0}+{second:.0} (ms, a frame)", parts.join(" "));
    let [others, suns] = [0, 1].map(|scene| {
        let placed = PLACED[scene].swap(0, Relaxed) as f64 / frames;
        let by = UPDATED[scene].each_ref().map(|n| n.swap(0, Relaxed) as f64 / frames);
        format!("placed={placed:.1} updated={:.1}/{:.1}/{:.1}/{:.1}", by[0], by[1], by[2], by[3])
    });
    let (scenes, sun) = (word::<u32>(SCENE_COUNT), word::<usize>(SUN_SCENE));
    let sun_at = match sun.checked_sub(BASE.load(Relaxed) + SCENES) {
        Some(at) if sun != 0 => (at / SCENE_SIZE).to_string(),
        _ => "none".into(),
    };
    tracing::info!("c3ehook trees: others: {others}; sun: {suns}; sun_at={sun_at} of {scenes} (a frame; to 32, 64, 128 m, beyond)");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_call_goes_where_it_says() {
        let trees = BENDING_CALLS.map(|(at, bytes)| (at, bytes, BENDING));
        for (at, bytes, target) in CALLS.iter().map(|&(at, bytes, target, _)| (at, bytes, target)).chain(trees) {
            assert_eq!(bytes[0], 0xE8);
            let by = i32::from_le_bytes(bytes[1..].try_into().unwrap());
            assert_eq!((at + 5).wrapping_add_signed(by as isize), target, "{at:#x}");
        }
    }

    #[test]
    fn a_tree_is_counted_by_its_distance() {
        assert_eq!([[3.0, 4.0, 0.0], [0.0, 0.0, -40.0], [60.0, 60.0, 0.0], [0.0, 128.0, 0.0]].map(band), [0, 1, 2, 3]);
        // As the call finds it: the saved registers, then the caller's frame.
        #[repr(C)]
        struct Stack {
            regs: Regs,
            frame: [f32; 0x44],
        }
        let regs = Regs { r11: 0, r10: 0, r9: 2, r8: 0, rdx: 0, rcx: 0, rax: 0, flags: 0, ret: 0 };
        let mut stack = Stack { regs, frame: [0.0; 0x44] };
        stack.frame[FROM_CAMERA / 4..][..3].copy_from_slice(&[0.0, 50.0, 0.0]);
        // SAFETY: the test's own registers and frame.
        unsafe { updated((&raw mut stack).cast()) };
        assert_eq!(UPDATED[0].each_ref().map(|n| n.load(Relaxed)), [0, 1, 0, 0]);
    }

    #[test]
    fn a_tree_is_passed_on_and_counted_where_it_was_placed() {
        extern "system" fn low_byte(a: u64, b: u64, c: u64, d: u64, e: u64, f: u64, g: u64, h: u64) -> u64 {
            assert_eq!([a, b, c, d, e, f, g], [1, 2, 3, 4, 5, 6, 7]);
            h
        }
        BENDING_AT.store(low_byte as *const () as usize, Relaxed);
        // Only the low byte is the title's answer.
        assert_eq!(bending(1, 2, 3, 4, 5, 6, 7, 0x100), 0x100);
        assert_eq!(PLACED[0].load(Relaxed), 0);
        assert_eq!(bending(1, 2, 3, 4, 5, 6, 7, 1), 1);
        assert_eq!(PLACED[0].load(Relaxed), 1);
    }

    #[test]
    fn a_call_is_passed_on_and_timed() {
        extern "system" fn sum(a: u64, b: u64, c: u64, d: u64, e: u64) -> u64 {
            a + 10 * b + 100 * c + 1000 * d + 10_000 * e
        }
        TARGET[1].store(sum as *const () as usize, Relaxed);
        assert_eq!(child(1, 2, 3, 4, 5), 54_321);
        assert_eq!(TIMES[1].calls.load(Relaxed), 1);
        assert!(TIMES[1].longest.load(Relaxed) <= TIMES[1].ns.load(Relaxed));
    }
}
