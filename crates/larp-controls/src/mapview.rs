//! The map's cursor, its ring and what it picks in one place, whatever the picture's size and shape
//! (docs/topics/controls.md, "Map cursor"). Not from truekeys: larp draws at sizes the console
//! never does, and there the title mixes up four sizes. For the pad's cursor as for the mouse's.
//!
//! The map's input handler (class vtable image+0x61bae50) keeps its cursor as fractions of the view
//! (+0xa8) and, made by the set-cursor function (image+0x23246d0), as pixels (+0x140).
//!
//! - **The pick** (C3MAPCUR). Those pixels are made with the output's size (image+0x22da840), but
//!   read with the map camera's viewport (camera+0x19a44: the pick image+0x2324f00, the blip test
//!   image+0x2324d50). With a render size under the output a waypoint landed short of the cursor. So
//!   the function is given the fractions times camera over output, and the fractions put back.
//! - **The reticle's world point** (C3MAPRETICLE) comes from a depth texture of the display mode's
//!   size, at pixels / texture size (image+0x2a69120). Its pixels are scaled by texture over view.
//! - **The ring** (C3MAPRING) is a UI prefab on a 3840x2160 canvas fitted into the screen by its
//!   height, put at the same pixels, so off the cursor on any other shape. The title's five readers
//!   of the pixels read them from a place of ours, and the ring gets its place on the canvas.
//! - **The hover radius** (C3MAPHOVER). Set Destination takes the blip hovered, which a pad's cursor
//!   snaps onto; the mouse's does not, so a blip some way off took the waypoint. While the mouse has
//!   the cursor the radius is a blip's icon.

use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicUsize, Ordering};

use crate::peek;

/// The set-cursor function `(handler, &[f32; 2])`: pushes and `sub rsp, 0x50`.
const SET_CURSOR_FN: usize = 0x232_46d0;
const SET_CURSOR_HEAD: [u8; 7] = [0x56, 0x57, 0x53, 0x48, 0x83, 0xec, 0x50];
const HANDLER_VT: usize = 0x61b_ae50;
/// The handler's map camera: `get(holder at handler+0x30)`.
const GET_MAP_CAMERA: usize = 0x232_4020;
/// The size the set-cursor function makes pixels with: `(scene, &mut [f32; 2])`.
const VIEW_SIZE_FN: usize = 0x22d_a840;
const VIEW_SIZE_HEAD: [u8; 9] = [0x56, 0x57, 0x53, 0x48, 0x83, 0xec, 0x30, 0x31, 0xc0];
/// Its first argument, `scene(holder)`, as the title makes it (image+0x2324770). The size function
/// walks that object's parents, so a null one faults (C3MAPCRASH).
const VIEW_SCENE_FN: usize = 0x232_43c0;
const VIEW_SCENE_HEAD: [u8; 7] = [0x56, 0x57, 0x48, 0x83, 0xec, 0x28, 0xe8];
/// The holder's object the scene getter calls through.
const HOLDER_OBJECT: usize = 0x10;
/// `[map camera + 0x1c0]`: the render camera, with its viewport's width and height.
const RENDER_CAMERA: usize = 0x1c0;
const VIEWPORT: usize = 0x19a44;
const FRACTIONS: usize = 0xa8;
const PIXELS: usize = 0x140;

/// The hover radius squared, in pixels, of the map's tuning: `[[image+0x74fc260] + 0x154]`.
const HOVER_RADIUS_FN: usize = 0x232_4580;
const HOVER_RADIUS_HEAD: [u8; 20] = [
    0x48, 0x8b, 0x05, 0xd9, 0x7c, 0x1d, 0x05, 0xc5, 0xfa, 0x10, 0x80, 0x54, 0x01, 0x00, 0x00, 0xc5, 0xfa, 0x59, 0xc0, 0xc3,
];
const MAP_TUNING: usize = 0x74f_c260;
const HOVER_RADIUS: usize = 0x154;
/// A blip's icon is about 62 pixels high at 1440: half of it, of the view's height.
const HOVER_FRACTION: f32 = 0.03;

/// The map renderer's depth pick `(renderer, &[f32; 4] pixels, buffer)`: pushes and `sub rsp, 0x98`.
const DEPTH_PICK_FN: usize = 0x2a6_9120;
const DEPTH_PICK_HEAD: [u8; 15] = [0x41, 0x57, 0x41, 0x56, 0x56, 0x57, 0x55, 0x53, 0x48, 0x81, 0xec, 0x98, 0x00, 0x00, 0x00];
/// The renderer's depth view, the view's resource and mip byte, the resource's size (two u16).
const PICK_VIEW: usize = 0x7b8;
const VIEW_RESOURCE: usize = 0x8;
const VIEW_MIP: usize = 0x12;
const RESOURCE_SIZE: usize = 0x38;

/// The title's loads of the pixels, `vmovsd xmm, [reg + 0x140]`, with their ModRM byte.
const RING_READERS: [(usize, u8); 5] = [
    (0x232_2fec, 0x86), // update: the hover test
    (0x232_40fa, 0x87), // image+0x23240d0: kept at a drag's start
    (0x232_415d, 0xb1), // image+0x2324150: the depth query
    (0x232_4356, 0x87), // image+0x2324330: over the size, the cursor's fractions
    (0x232_4f1d, 0x87), // image+0x2324f00: the pick
];
/// `(holder, &mut pixels, &fractions)`: the view's size times the fractions.
const CURSOR_PX_FN: usize = 0x232_4770;
const CURSOR_PX_HEAD: [u8; 7] = [0x56, 0x57, 0x53, 0x48, 0x83, 0xec, 0x30];
/// `(&observable, f32)`: sets a float the UI watches.
const OBSERVABLE_FN: usize = 0x232_47b0;
const OBSERVABLE_HEAD: [u8; 4] = [0x45, 0x31, 0xc0, 0xe9];
/// The ring prefab's canvas (`map_scripted/controls/map_cursor`).
const RING_CANVAS: (f32, f32) = (3840.0, 2160.0);

static BASE: AtomicUsize = AtomicUsize::new(0);
static SET_CURSOR: AtomicUsize = AtomicUsize::new(0);
static DEPTH_PICK: AtomicUsize = AtomicUsize::new(0);
/// The size functions are this build's: they may be called.
static SIZES_OK: AtomicBool = AtomicBool::new(false);
/// The pixels the title's readers take (two floats), 0: the handler's own; and whether all five do.
static RING_SLOT: AtomicUsize = AtomicUsize::new(0);
static RING_ON: AtomicBool = AtomicBool::new(false);
/// The view's size as last asked for (f32 bits; 0 not yet).
static VIEW_W: AtomicU32 = AtomicU32::new(0);
static VIEW_H: AtomicU32 = AtomicU32::new(0);
/// When the map last set its cursor, and what was logged since it opened.
static LAST_MS: AtomicU64 = AtomicU64::new(0);
static SAID_VIEW: AtomicBool = AtomicBool::new(false);
static SAID_DEPTH: AtomicBool = AtomicBool::new(false);
/// A map that set no cursor for this long was closed.
const OPEN_MS: u64 = 250;

/// Whether the set-cursor function starts with our jump (its first bytes are not the title's).
pub fn cursor_hooked() -> bool {
    SET_CURSOR.load(Ordering::Relaxed) != 0
}

/// Puts the four in the title at `base`, before it runs.
pub unsafe fn install(base: usize) {
    BASE.store(base, Ordering::Relaxed);
    let has = |rva: usize, bytes: &[u8]| peek::copy(base + rva, bytes.len()).as_deref() == Some(bytes);
    if !has(VIEW_SIZE_FN, &VIEW_SIZE_HEAD) || !has(VIEW_SCENE_FN, &VIEW_SCENE_HEAD) {
        crate::problem("the map's size functions are not build 1.0.2.1's: waypoints land off the cursor on some picture sizes");
        return;
    }
    SIZES_OK.store(true, Ordering::Relaxed);
    let hook = |rva: usize, head: &[u8], rip: &[usize], to: *const (), original: &AtomicUsize, what: &str| {
        // Whole instructions, pushes and a `sub` but for the radius's RIP-relative load (`rip`).
        if let Err(why) = larp_loader::detour(base + rva, head, rip, to as usize, original) {
            crate::problem(&format!("{what}: {why}"));
        }
    };
    hook(SET_CURSOR_FN, &SET_CURSOR_HEAD, &[], set_cursor as *const (), &SET_CURSOR, "the map's cursor is not corrected");
    hook(DEPTH_PICK_FN, &DEPTH_PICK_HEAD, &[], depth_pick as *const (), &DEPTH_PICK, "the map's reticle is not corrected");
    if has(HOVER_RADIUS_FN, &HOVER_RADIUS_HEAD) {
        // Never called on: the hook reads the tuning itself.
        static UNUSED: AtomicUsize = AtomicUsize::new(0);
        hook(HOVER_RADIUS_FN, &HOVER_RADIUS_HEAD[..7], &[3], hover_radius as *const (), &UNUSED, "blips off the mouse's cursor are picked");
    } else {
        crate::problem("the map's hover radius is not build 1.0.2.1's: blips off the mouse's cursor are picked");
    }
    if cursor_hooked() {
        install_ring(base);
    }
}

/// A reader's bytes.
fn reader_bytes(modrm: u8) -> [u8; 8] {
    [0xc5, 0xfb, 0x10, modrm, 0x40, 0x01, 0x00, 0x00]
}

/// The same load from `slot`, RIP-relative from the instruction at `site` (eight bytes too).
fn slot_bytes(modrm: u8, site: usize, slot: usize) -> Option<[u8; 8]> {
    let r = i32::try_from(slot as i64 - (site as i64 + 8)).ok()?.to_le_bytes();
    Some([0xc5, 0xfb, 0x10, (modrm & 0x38) | 0x05, r[0], r[1], r[2], r[3]])
}

unsafe fn install_ring(base: usize) {
    let has = |rva: usize, bytes: &[u8]| peek::copy(base + rva, bytes.len()).as_deref() == Some(bytes);
    if !RING_READERS.iter().all(|&(at, modrm)| has(at, &reader_bytes(modrm)))
        || !has(CURSOR_PX_FN, &CURSOR_PX_HEAD)
        || !has(OBSERVABLE_FN, &OBSERVABLE_HEAD)
    {
        crate::problem("the readers of the map's cursor are not build 1.0.2.1's: its ring is off it on some picture shapes");
        return;
    }
    let slot = match larp_loader::near_data(base + RING_READERS[0].0, 16) {
        Ok(slot) => slot,
        Err(why) => return crate::problem(&format!("the map's ring is not corrected: {why}")),
    };
    // Kept from here on: a reader moved to it reads the pixels.
    RING_SLOT.store(slot, Ordering::Relaxed);
    for &(at, modrm) in &RING_READERS {
        let Some(new) = slot_bytes(modrm, base + at, slot) else {
            return crate::problem("the map's ring is not corrected: the slot is out of reach");
        };
        // One instruction for another of the same length that loads the same register.
        if let Err(why) = larp_loader::patch(base + at, &reader_bytes(modrm), &new) {
            return crate::problem(&format!("the map's ring is not corrected: {why}"));
        }
    }
    RING_ON.store(true, Ordering::Relaxed);
}

fn plausible(sizes: [f32; 4]) -> bool {
    sizes.iter().all(|v| v.is_finite() && (64.0..=16384.0).contains(v))
}

/// `to` over `from` per axis: None when they agree within half a pixel or one is no plausible size.
fn over(to: (f32, f32), from: (f32, f32)) -> Option<(f32, f32)> {
    let same = (to.0 - from.0).abs() < 0.5 && (to.1 - from.1).abs() < 0.5;
    (plausible([to.0, to.1, from.0, from.1]) && !same).then(|| (to.0 / from.0, to.1 / from.1))
}

/// Where the ring goes on the canvas for the pixels `px` of a `w` x `h` screen: the canvas is
/// fitted into the screen, point c of it at c * scale + offset.
fn ring_canvas(px: [f32; 2], (w, h): (f32, f32)) -> [f32; 2] {
    let s = (w / RING_CANVAS.0).min(h / RING_CANVAS.1);
    let (ox, oy) = ((w - RING_CANVAS.0 * s) / 2.0, (h - RING_CANVAS.1 * s) / 2.0);
    [(px[0] - ox) / s, (px[1] - oy) / s]
}

/// The hover radius squared: the title's, or while the mouse has the cursor at most
/// [`HOVER_FRACTION`] of the view's height (0, unknown: 1080).
fn radius_squared(theirs: f32, mouse: bool, view_h: f32) -> f32 {
    if !mouse {
        return theirs * theirs;
    }
    let ours = HOVER_FRACTION * if view_h >= 64.0 { view_h } else { 1080.0 };
    let r = if theirs >= 0.0 { theirs.min(ours) } else { ours };
    r * r
}

/// The depth texture's size at the view's mip, from the two u16 the title reads.
fn mip_size(packed: u32, mip: u8) -> (f32, f32) {
    (((packed & 0xffff) >> mip).max(1) as f32, ((packed >> 16) >> mip).max(1) as f32)
}

/// Whether `handler` is the map's input handler with the map up.
fn bound(base: usize, handler: usize) -> bool {
    peek::r64(handler) == base + HANDLER_VT && peek::r8(handler + 0x3c) != 0 && peek::r64(handler + 0x48) >= 0x1_0000
}

/// The map camera's viewport over the view's size, for the open map; the view's size is kept.
unsafe fn view_scale(base: usize, handler: usize) -> Option<(f32, f32)> {
    let holder = peek::r64(handler + 0x30);
    let object = peek::r64(holder.checked_add(HOLDER_OBJECT)?);
    if holder < 0x1_0000 || object < 0x1_0000 || peek::r64(object) < 0x1_0000 {
        return None;
    }
    // The title's own getters as its set-cursor function and its pick call them, on the map's
    // thread, their objects looked at above.
    let get: unsafe extern "system" fn(usize) -> usize = std::mem::transmute(base + VIEW_SCENE_FN);
    let scene = get(holder);
    if scene < 0x1_0000 {
        return None;
    }
    let mut view = [0f32; 2];
    let size: unsafe extern "system" fn(usize, *mut [f32; 2]) = std::mem::transmute(base + VIEW_SIZE_FN);
    size(scene, &mut view);
    VIEW_W.store(view[0].to_bits(), Ordering::Relaxed);
    VIEW_H.store(view[1].to_bits(), Ordering::Relaxed);
    let get: unsafe extern "system" fn(usize) -> usize = std::mem::transmute(base + GET_MAP_CAMERA);
    let object = get(holder);
    let camera = if object < 0x1_0000 { 0 } else { peek::r64(object + RENDER_CAMERA) };
    if camera < 0x1_0000 {
        return None;
    }
    let viewport = (peek::rf32(camera + VIEWPORT), peek::rf32(camera + VIEWPORT + 4));
    let scale = over(viewport, (view[0], view[1]));
    if !SAID_VIEW.swap(true, Ordering::Relaxed) {
        tracing::info!(view = ?view, camera = ?viewport, corrected = scale.is_some(), "map: the size its cursor's pixels are made with, and the one they are read with");
    }
    scale
}

/// In place of the set-cursor function.
unsafe extern "system" fn set_cursor(handler: usize, at: *const [f32; 2]) {
    let original: unsafe extern "system" fn(usize, *const [f32; 2]) = std::mem::transmute(SET_CURSOR.load(Ordering::Relaxed));
    let base = BASE.load(Ordering::Relaxed);
    let mut scale = None;
    if bound(base, handler) {
        let now = crate::host::now_ms().max(1);
        if now.saturating_sub(LAST_MS.swap(now, Ordering::Relaxed)) > OPEN_MS {
            SAID_VIEW.store(false, Ordering::Relaxed);
            SAID_DEPTH.store(false, Ordering::Relaxed);
        }
        scale = view_scale(base, handler);
    }
    match scale {
        Some((sx, sy)) if !at.is_null() => {
            let wanted = *at;
            // Aligned as the callers' own.
            let scaled = Aligned([wanted[0] * sx, wanted[1] * sy, 0.0, 0.0]);
            original(handler, scaled.0.as_ptr().cast());
            *((handler + FRACTIONS) as *mut [f32; 2]) = wanted;
        }
        _ => original(handler, at),
    }
    place_ring(base, handler);
}

/// After the cursor was set: the pixels go to the readers' slot, the ring to its place on the canvas.
unsafe fn place_ring(base: usize, handler: usize) {
    let slot = RING_SLOT.load(Ordering::Relaxed);
    if slot == 0 {
        return;
    }
    let pixels = *((handler + PIXELS) as *const [f32; 2]);
    *(slot as *mut [f32; 2]) = pixels;
    let holder = peek::r64(handler + 0x30);
    if !RING_ON.load(Ordering::Relaxed) || holder < 0x1_0000 {
        return;
    }
    // The title's own function with the holder its set-cursor function just gave it.
    let mut size = [0f32; 2];
    let of_view: unsafe extern "system" fn(usize, *mut [f32; 2], *const [f32; 2]) = std::mem::transmute(base + CURSOR_PX_FN);
    of_view(holder, &mut size, &[1.0, 1.0]);
    if !(size[0] > 0.0 && size[1] > 0.0) {
        return;
    }
    let at = *((handler + FRACTIONS) as *const [f32; 2]);
    let canvas = ring_canvas([at[0] * size[0], at[1] * size[1]], (size[0], size[1]));
    if (canvas[0] - pixels[0]).abs() < 0.01 && (canvas[1] - pixels[1]).abs() < 0.01 {
        return;
    }
    let set: unsafe extern "system" fn(usize, f32) = std::mem::transmute(base + OBSERVABLE_FN);
    set(handler + PIXELS, canvas[0]);
    set(handler + PIXELS + 4, canvas[1]);
}

/// Sixteen bytes aligned, as the title loads them.
#[repr(C, align(16))]
struct Aligned([f32; 4]);

/// In place of the depth pick: the pixels scaled by texture over view.
unsafe extern "system" fn depth_pick(renderer: usize, at: *const [f32; 4], buffer: usize) {
    let original: unsafe extern "system" fn(usize, *const [f32; 4], usize) = std::mem::transmute(DEPTH_PICK.load(Ordering::Relaxed));
    let view = (f32::from_bits(VIEW_W.load(Ordering::Relaxed)), f32::from_bits(VIEW_H.load(Ordering::Relaxed)));
    let depth = peek::r64(renderer + PICK_VIEW);
    let resource = if depth < 0x1_0000 { 0 } else { peek::r64(depth + VIEW_RESOURCE) };
    let texture = if resource < 0x1_0000 {
        (0.0, 0.0)
    } else {
        mip_size(peek::r32(resource + RESOURCE_SIZE), (peek::r8(depth + VIEW_MIP) >> 1) & 0xf)
    };
    let scale = over(texture, view);
    if view.0 > 0.0 && !SAID_DEPTH.swap(true, Ordering::Relaxed) {
        tracing::info!(?texture, ?view, corrected = scale.is_some(), "map: the depth texture its reticle is found in, and the view");
    }
    match scale {
        Some((sx, sy)) if !at.is_null() => {
            let [x, y, z, w] = *at;
            original(renderer, &Aligned([x * sx, y * sy, z, w]).0, buffer);
        }
        _ => original(renderer, at, buffer),
    }
}

/// In place of the hover radius (no arguments; squared, in `xmm0`). With no tuning to read it is
/// not a number, which the blip test takes as out of reach.
extern "system" fn hover_radius() -> f32 {
    let tuning = peek::r64(BASE.load(Ordering::Relaxed) + MAP_TUNING);
    let theirs = if tuning < 0x1_0000 { f32::NAN } else { peek::rf32(tuning + HOVER_RADIUS) };
    radius_squared(theirs, crate::worldmap::mouse_has_cursor(), f32::from_bits(VIEW_H.load(Ordering::Relaxed)))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A render size of 0.75 under 3440x1440 is picked at 3/4 of the output's pixels.
    #[test]
    fn the_pick_uses_the_map_cameras_viewport() {
        assert_eq!(over((2580.0, 1080.0), (3440.0, 1440.0)), Some((0.75, 0.75)));
        assert_eq!(over((3440.2, 1439.8), (3440.0, 1440.0)), None, "within half a pixel");
        assert_eq!(over((2580.0, 1080.0), (0.0, 1440.0)), None);
        assert_eq!(over((f32::NAN, 1080.0), (3440.0, 1440.0)), None);
    }

    /// The user's shot of 2026-12-06: the reticle at (1938, 826) where the pixels over the 3840x2160
    /// texture put a destination at about (2239, 1233) of 3440x1440.
    #[test]
    fn the_reticle_is_found_at_the_cursors_fraction() {
        let view = (3440.0, 1440.0);
        let texture = mip_size(3840 | (2160 << 16), 0);
        let (sx, sy) = over(texture, view).unwrap();
        let uv = (2239.0 * sx / texture.0, 1233.0 * sy / texture.1);
        assert!((uv.0 - 2239.0 / view.0).abs() < 1e-6 && (uv.1 - 1233.0 / view.1).abs() < 1e-6, "{uv:?}");
        assert_eq!(mip_size(3840 | (2160 << 16), 1), (1920.0, 1080.0));
        assert_eq!(mip_size(1 | (1 << 16), 3), (1.0, 1.0));
    }

    /// The user's Ammu-Nation, some 180 pixels off the cursor, took the waypoint.
    #[test]
    fn the_mouse_picks_a_blip_only_near_its_cursor() {
        assert_eq!(radius_squared(200.0, false, 1440.0), 40_000.0);
        assert!((radius_squared(200.0, true, 1440.0).sqrt() - 43.2).abs() < 0.01);
        assert_eq!(radius_squared(20.0, true, 1440.0), 400.0, "never above the title's");
        assert!((radius_squared(200.0, true, 0.0).sqrt() - 32.4).abs() < 0.01, "unknown height: 1080");
        assert!((radius_squared(f32::NAN, true, 1440.0).sqrt() - 43.2).abs() < 0.01);
    }

    /// 3440x1440: the canvas at 2/3, 440 pixels in; drawn back, the ring is on the cursor.
    #[test]
    fn the_ring_is_drawn_on_the_cursor() {
        let c = ring_canvas([2691.0, 1212.0], (3440.0, 1440.0));
        assert!((c[0] - 3376.5).abs() < 1e-3 && (c[1] - 1818.0).abs() < 1e-3, "{c:?}");
        for (px, view) in [([0.0, 0.0], (3440.0, 1440.0)), ([100.0, 900.0], (1920.0, 1200.0))] {
            let c = ring_canvas(px, view);
            let s = (view.0 / 3840f32).min(view.1 / 2160.0);
            let back = [c[0] * s + (view.0 - 3840.0 * s) / 2.0, c[1] * s + (view.1 - 2160.0 * s) / 2.0];
            assert!((back[0] - px[0]).abs() < 1e-2 && (back[1] - px[1]).abs() < 1e-2, "{px:?} {view:?} -> {back:?}");
        }
        assert_eq!(ring_canvas([1920.0, 1080.0], (3840.0, 2160.0)), [1920.0, 1080.0], "16:9 needs nothing");
    }

    #[test]
    fn a_moved_reader_loads_the_same_register() {
        assert_eq!(slot_bytes(0x86, 0x1000, 0x2008), Some([0xc5, 0xfb, 0x10, 0x05, 0x00, 0x10, 0x00, 0x00]));
        assert_eq!(slot_bytes(0xb1, 0x2008, 0x1000), Some([0xc5, 0xfb, 0x10, 0x35, 0xf0, 0xef, 0xff, 0xff]));
        assert_eq!(slot_bytes(0x87, 0, 0x1_0000_0000), None);
    }
}
