//! The title's pause map with the mouse: the mouse moves the map's own
//! white cursor, and the left stick (W/A/S/D) pans the map under it, as
//! the title's pad does. `docs/topics/controls.md` "Map cursor".
//!
//! The map's input handler (class vtable image+0x61bae50; its update,
//! slot 7 at image+0x2322ea0) puts its cursor at the centre every frame:
//! it calls its set-cursor function (image+0x23246d0: handler, a pointer
//! to the cursor as fractions of the map's view, x right and y down) with
//! (0.5, 0.5) at image+0x2323392. That function keeps the fractions at
//! handler+0xa8, turns them into the view's pixels (view size times the
//! fractions, handler+0x140/+0x144), and the update then picks what lies
//! under those pixels (image+0x2324f00: the map camera's screen-to-world,
//! image+0x2a7eb60) for the waypoint and the blip under the cursor. So
//! handing that function the mouse's fractions moves the cursor and what
//! it targets together.
//!
//! Hooked: the set-cursor function. While the map is up (its handler bound:
//! handler+0x3c and handler+0x48 set, as Darner's tree reads them) and the
//! mouse has moved since it opened, the title's fractions are replaced by
//! the mouse's cursor ([`move_by`]); the map camera's "no snapping" byte
//! (map camera+0x48b; image+0x22da940 holds the cursor on a blip within
//! its snap radius only while it is 0) is set, else the cursor sticks to
//! blips; and the cursor is shown (handler+0x159, image+0x23240c0).
//!
//! The mouse's cursor moves by raw counts, 1920 counts across the view at
//! speed 1 (`VICTORY_MAP_CURSOR_SPEED`), starting at the centre each time
//! the map opens. Build 1.0.2.1 only: each place is checked byte for byte.
//!
//! CGBJ C3MAPCUR (the user, 2026-12-06: "when I try to set a waypoint in the first image location,
//! it sets at second image loc ... it needs to always be accurate"): the set-cursor function makes
//! the fractions pixels with one size (image+0x22da840: the device's, the output's), and every
//! user of those pixels projects them with the map camera's own viewport (camera+0x19a44 and
//! +0x19a48: the pick image+0x2324f00 through image+0x2a7d690, `2 * px / width - 1`; the blip
//! test image+0x2324d50; the camera's cursor). Where the two differ (a render size under the
//! output: 2580x1080 under 3440x1440 at 0.75), the pick lands at that ratio of the cursor's
//! distance from the top left corner. The hook hands the function the fractions times camera over
//! device, so the pixels are the camera's, and puts the fractions back (handler+0xa8).
//!
//! CGBJ C3MAPRETICLE (the user, 2026-12-06, third report: the destination lands down-right of the
//! white reticle, blips hover only with the reticle far up-left of them): the pick (image+0x2324f00),
//! the blip test (image+0x2324d50) and the blips' icons (image+0x2a7d600: projection / camera+
//! 0x19a44) all use the cursor's pixels in the view (3440x1440), so they agree with each other. The
//! white reticle does not: the set-cursor function hands the pixels to the map camera
//! (image+0x2a7ebe0 -> camera+0x10+0x19a48), and the map renderer finds the reticle's world point on
//! the GPU (image+0x2a696e0 -> image+0x2a69120: constants pixels and 1 / the depth view's size,
//! `[[renderer+0x7b8]+8]+0x38` u16 pair >> its mip `([renderer+0x7b8]+0x12 >> 1) & 15`), so its uv is
//! pixels / texture size. The texture has the display mode's size (larp reports 3840x2160 to the
//! title, larp_gpu::dxgi), so the reticle sat at 3440/3840 x 1440/2160 = (0.896, 0.667) of the
//! cursor's distance from the top left: the user's shot, reticle (1938, 826) and destination about
//! (2239, 1233) on 3440x1440. The hook on image+0x2a69120 (both its callers pass handler+0x140
//! pixels: the reticle, and the query image+0x2a7ebc0 from image+0x2324150) scales the pixels by
//! texture over view, so the uv is the cursor's fraction. Check: every half second with the cursor
//! still, the reticle's world point (renderer+0x880) is projected back with the icons' projection
//! and its distance from the cursor's fraction (handler+0xa8) counted in view pixels.

use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicUsize, Ordering};

/// The set-cursor function: push rsi, rdi, rbx; sub rsp, 0x50 (7 bytes).
const SET_CURSOR_FN: usize = 0x232_46d0;
const SET_CURSOR_HEAD: [u8; 7] = [0x56, 0x57, 0x53, 0x48, 0x83, 0xec, 0x50];
/// The map's input handler class.
const HANDLER_VT: usize = 0x61b_ae50;
/// The handler's map camera: `get(holder at handler+0x30)`.
const GET_MAP_CAMERA: usize = 0x232_4020;
/// Shows the cursor: `(handler, 1)` sets handler+0x159.
const SET_SHOWN: usize = 0x232_40c0;
const SHOWN: usize = 0x159;
/// In the map camera: nonzero, no snapping to blips.
const NO_SNAP: usize = 0x48b;
/// (C3MAPCUR) The size the set-cursor function makes pixels with: `(any, *mut [f32; 2])`.
const VIEW_SIZE_FN: usize = 0x22d_a840;
const VIEW_SIZE_HEAD: [u8; 9] = [0x56, 0x57, 0x53, 0x48, 0x83, 0xec, 0x30, 0x31, 0xc0];
/// (C3MAPCRASH) The size function's first argument, as the set-cursor function makes it
/// (image+0x2324770): `scene(holder)`, the holder's object at +0x10 if its class check (vtable
/// +0x18) passes, else 0. The size function walks that object's parents (+0x70, image+0x144f21d00)
/// to the root, so a null one faults (the user's map crash, 2026-12-06: read of 0x70 there).
const VIEW_SCENE_FN: usize = 0x232_43c0;
const VIEW_SCENE_HEAD: [u8; 7] = [0x56, 0x57, 0x48, 0x83, 0xec, 0x28, 0xe8];
/// The holder's object the scene getter reads first (`mov rax, [rcx + 0x10]`, image+0x80b2c0).
const HOLDER_OBJECT: usize = 0x10;
/// (C3MAPHOVER) The map's hover radius, squared, in the view's pixels: `[[image+0x74fc260] +
/// 0x154]` squared (image+0x2324580). Each map frame the blip test (image+0x2324d50, from the
/// update image+0x2322ea0 with the cursor's pixels at handler+0x140) projects every blip and
/// hovers the nearest within it; Set Destination then takes the hovered blip, not the point
/// under the cursor. A pad's cursor snaps onto that blip (map camera+0x48b, [`NO_SNAP`]), so a
/// pad player sees what is picked; the mouse's does not move (no snap: it stuck to blips). The
/// user's play (2026-12-06 18:58): the cursor ~180 px up-left of an Ammu-Nation, which became
/// the destination. While the mouse drives the cursor the radius is a blip's icon
/// ([`HOVER_FRACTION`] of the view's height, `VICTORY_MAP_HOVER`).
const HOVER_RADIUS_FN: usize = 0x232_4580;
const HOVER_RADIUS_HEAD: [u8; 20] = [
    0x48, 0x8b, 0x05, 0xd9, 0x7c, 0x1d, 0x05, 0xc5, 0xfa, 0x10, 0x80, 0x54, 0x01, 0x00, 0x00, 0xc5, 0xfa, 0x59, 0xc0, 0xc3,
];
/// The map tuning's pointer and the radius in it.
const MAP_TUNING: usize = 0x74f_c260;
const HOVER_RADIUS: usize = 0x154;
/// A blip's icon is ~62 px tall at 1440 (the user's shots): about half of it.
const HOVER_FRACTION: f32 = 0.03;
/// (C3MAPCUR) The map camera behind the handler's camera holder (`[holder object + 0x1c0]`), and
/// its viewport's width and height there.
const RENDER_CAMERA: usize = 0x1c0;
const VIEWPORT: usize = 0x19a44;
/// (C3MAPCUR) The handler's fractions.
const FRACTIONS: usize = 0xa8;
/// (C3MAPRETICLE) The map renderer's depth pick: `(renderer, *const [f32; 4] pixels, buffer)`;
/// pushes and `sub rsp, 0x98` (15 bytes).
const DEPTH_PICK_FN: usize = 0x2a6_9120;
const DEPTH_PICK_HEAD: [u8; 15] = [0x41, 0x57, 0x41, 0x56, 0x56, 0x57, 0x55, 0x53, 0x48, 0x81, 0xec, 0x98, 0x00, 0x00, 0x00];
/// The renderer's depth view, the view's resource and mip byte, the resource's size (u16 pair).
const PICK_VIEW: usize = 0x7b8;
const VIEW_RESOURCE: usize = 0x8;
const VIEW_MIP: usize = 0x12;
const RESOURCE_SIZE: usize = 0x38;
/// The reticle's world point the renderer read back (x, y at +0x880, z at +0x888).
const RETICLE_WORLD: usize = 0x880;
/// The icons' projection: `(camera, *const aligned [f32; 4] world, *mut [f32; 2])`, the point's
/// fraction of the camera's view (pixels / camera+0x19a44).
const PROJECT_FN: usize = 0x2a7_d600;
const PROJECT_HEAD: [u8; 19] = [
    0x56, 0x48, 0x83, 0xec, 0x40, 0xc5, 0xf8, 0x29, 0x74, 0x24, 0x30, 0xc5, 0xfb, 0x10, 0xb1, 0x44, 0x9a, 0x01, 0x00,
];
/// (C3MAPDEST) Set Destination with a world point: `(handler, *const [f32; 4] world)` (from the
/// depth query's result, image+0x2325160); pushes and `sub rsp, 0xb8` (12 bytes).
const SET_DEST_FN: usize = 0x232_5400;
const SET_DEST_HEAD: [u8; 12] = [0x41, 0x56, 0x56, 0x57, 0x53, 0x48, 0x81, 0xec, 0xb8, 0x00, 0x00, 0x00];
/// In the map camera: the query's pixels (+0x10+0x199fc), its result (+0x10+0x19a10), the
/// reticle's pixels (+0x10+0x19a48), the view's size (+0x19a44) and the perspective flag of the
/// pick (+0x1abf4).
const CAMERA_QUERY_PX: usize = 0x10 + 0x199fc;
const CAMERA_QUERY_WORLD: usize = 0x10 + 0x19a10;
const CAMERA_RETICLE_PX: usize = 0x10 + 0x19a48;
const CAMERA_SIZE: usize = 0x19a44;
const CAMERA_PERSPECTIVE: usize = 0x1abf4;
/// The reticle is checked with the cursor this long still, at most this often.
const STILL_MS: u64 = 300;
const CHECK_EVERY_MS: u64 = 500;

/// Counts across the view at speed 1.
const COUNTS_ACROSS: f32 = 1920.0;
const COUNTS_DOWN: f32 = 1080.0;
/// The map is up while its update set the cursor this recently.
const LIVE_MS: u64 = 250;

static IMAGE: AtomicUsize = AtomicUsize::new(0);
static ORIGINAL: AtomicUsize = AtomicUsize::new(0);
/// When the map's update last set the cursor ([`clock_ms`]; 0 never).
static LAST: AtomicU64 = AtomicU64::new(0);
/// The mouse's cursor (f32 bits) and whether it moved since the map opened.
static X: AtomicU32 = AtomicU32::new(0x3f00_0000);
static Y: AtomicU32 = AtomicU32::new(0x3f00_0000);
static MOVED: AtomicBool = AtomicBool::new(false);
/// The cursor's speed (f32 bits; 1.0).
static SPEED: AtomicU32 = AtomicU32::new(0x3f80_0000);
/// Frames of this opening, and those with the mouse's cursor (for the log).
static FRAMES: AtomicU64 = AtomicU64::new(0);
static OURS: AtomicU64 = AtomicU64::new(0);
/// (C3MAPCUR) The scale was logged this opening.
static SCALE_SAID: AtomicBool = AtomicBool::new(false);
/// (C3MAPCUR) The title's size function has the bytes this build's has ([`install`]).
static VIEW_SIZE_OK: AtomicBool = AtomicBool::new(false);
/// (C3MAPHOVER) The view's height in pixels as the size function last gave it (f32 bits; 0 none),
/// the hover radius as a fraction of it (f32 bits), and whether the radii were said this opening.
static VIEW_H: AtomicU32 = AtomicU32::new(0);
static HOVER: AtomicU32 = AtomicU32::new(HOVER_FRACTION.to_bits());
static HOVER_SAID: AtomicBool = AtomicBool::new(false);
/// (C3MAPRETICLE) The view's width as the size function last gave it (f32 bits; 0 none).
static VIEW_W: AtomicU32 = AtomicU32::new(0);
/// The depth pick's trampoline, whether its pixels are scaled (`VICTORY_MAP_RETICLE`), the
/// renderer it last ran for, and whether its sizes were said this opening.
static DEPTH_ORIGINAL: AtomicUsize = AtomicUsize::new(0);
/// (C3MAPDEST) Set Destination's trampoline.
static DEST_ORIGINAL: AtomicUsize = AtomicUsize::new(0);
static RETICLE_ON: AtomicBool = AtomicBool::new(true);
static RENDERER: AtomicUsize = AtomicUsize::new(0);
static RETICLE_SAID: AtomicBool = AtomicBool::new(false);
/// The icons' projection has this build's bytes.
static PROJECT_OK: AtomicBool = AtomicBool::new(false);
/// When the mouse last moved the cursor, and the reticle was last checked ([`clock_ms`]).
static LAST_MOVE: AtomicU64 = AtomicU64::new(0);
static LAST_CHECK: AtomicU64 = AtomicU64::new(0);
/// This opening's checks: count, the summed and largest distance (tenths of a view pixel).
static CHECKS: AtomicU64 = AtomicU64::new(0);
static OFF_SUM: AtomicU64 = AtomicU64::new(0);
static OFF_MAX: AtomicU64 = AtomicU64::new(0);

/// (C3MAPRETICLE) What the depth pick's pixels are multiplied by so its uv (pixels / texture) is
/// the cursor's fraction (pixels / view): texture over view per axis; `None` when they agree
/// within half a pixel or a size is not a plausible one.
fn reticle_scale(view: (f32, f32), texture: (u32, u32)) -> Option<(f32, f32)> {
    let ok = |v: f32| v.is_finite() && (64.0..=16384.0).contains(&v);
    let texture = (texture.0 as f32, texture.1 as f32);
    if ![view.0, view.1, texture.0, texture.1].into_iter().all(ok) {
        return None;
    }
    if (view.0 - texture.0).abs() < 0.5 && (view.1 - texture.1).abs() < 0.5 {
        return None;
    }
    Some((texture.0 / view.0, texture.1 / view.1))
}

/// (C3MAPRETICLE) The depth view's size as the title's depth pick computes it: the resource's u16
/// width and height shifted down by the view's mip, at least 1.
fn depth_size(renderer: usize) -> Option<(u32, u32)> {
    let view = read::<usize>(renderer + PICK_VIEW).filter(|&v| v >= 0x1_0000)?;
    let resource = read::<usize>(view + VIEW_RESOURCE).filter(|&r| r >= 0x1_0000)?;
    let packed = read::<u32>(resource + RESOURCE_SIZE)?;
    let mip = (read::<u8>(view + VIEW_MIP)? >> 1) & 0xf;
    Some(mip_size(packed, mip))
}

fn mip_size(packed: u32, mip: u8) -> (u32, u32) {
    (((packed & 0xffff) >> mip).max(1), ((packed >> 16) >> mip).max(1))
}

/// (C3MAPRETICLE) The view's size in pixels as the size function last gave it.
fn view_size() -> (f32, f32) {
    (f32::from_bits(VIEW_W.load(Ordering::Relaxed)), f32::from_bits(VIEW_H.load(Ordering::Relaxed)))
}

/// (C3MAPCUR) What the fractions are multiplied by so the pixels are the map camera's: camera over
/// device per axis; `None` when they agree within half a pixel or a size is not a plausible one.
fn pick_scale(device: (f32, f32), camera: (f32, f32)) -> Option<(f32, f32)> {
    let ok = |v: f32| v.is_finite() && (64.0..=16384.0).contains(&v);
    if ![device.0, device.1, camera.0, camera.1].into_iter().all(ok) {
        return None;
    }
    if (device.0 - camera.0).abs() < 0.5 && (device.1 - camera.1).abs() < 0.5 {
        return None;
    }
    Some((camera.0 / device.0, camera.1 / device.1))
}

fn clock_ms() -> u64 {
    static START: std::sync::LazyLock<std::time::Instant> = std::sync::LazyLock::new(std::time::Instant::now);
    START.elapsed().as_millis() as u64 + 1
}

/// Whether the hook is in (else the older map mode of [`super::kbm`]).
pub(crate) fn installed() -> bool {
    ORIGINAL.load(Ordering::Relaxed) != 0
}

/// Whether the map is up now (its update set the cursor lately).
pub(crate) fn live() -> bool {
    let last = LAST.load(Ordering::Relaxed);
    let up = last != 0 && clock_ms().saturating_sub(last) < LIVE_MS;
    if !up && last != 0 && LAST.compare_exchange(last, 0, Ordering::Relaxed, Ordering::Relaxed).is_ok() {
        let checks = CHECKS.swap(0, Ordering::Relaxed);
        let sum = OFF_SUM.swap(0, Ordering::Relaxed);
        let max = OFF_MAX.swap(0, Ordering::Relaxed);
        tracing::info!(
            frames = FRAMES.swap(0, Ordering::Relaxed),
            mouse_frames = OURS.swap(0, Ordering::Relaxed),
            reticle_checks = checks,
            reticle_off_mean_px = if checks == 0 { f32::NAN } else { sum as f32 / 10.0 / checks as f32 },
            reticle_off_max_px = max as f32 / 10.0,
            reticle_scaled = RETICLE_ON.load(Ordering::Relaxed),
            "map cursor: the map closed (reticle_off: the reticle's world point projected back, from the cursor, in view pixels; C3MAPRETICLE)"
        );
    }
    up
}

/// The cursor's speed (`VICTORY_MAP_CURSOR_SPEED`, 0.1 to 8).
pub(crate) fn set_speed(speed: f32) {
    let speed = if speed.is_finite() { speed.clamp(0.1, 8.0) } else { 1.0 };
    SPEED.store(speed.to_bits(), Ordering::Relaxed);
}

/// The mouse moved `dx`, `dy` counts (y down) while the map is up.
pub(crate) fn move_by(dx: i32, dy: i32) {
    if (dx, dy) == (0, 0) {
        return;
    }
    let speed = f32::from_bits(SPEED.load(Ordering::Relaxed));
    let (x, y) = cursor();
    let (x, y) = step((x, y), dx, dy, speed);
    X.store(x.to_bits(), Ordering::Relaxed);
    Y.store(y.to_bits(), Ordering::Relaxed);
    MOVED.store(true, Ordering::Relaxed);
    LAST_MOVE.store(clock_ms(), Ordering::Relaxed);
}

fn step(at: (f32, f32), dx: i32, dy: i32, speed: f32) -> (f32, f32) {
    (
        (at.0 + dx as f32 * speed / COUNTS_ACROSS).clamp(0.0, 1.0),
        (at.1 + dy as f32 * speed / COUNTS_DOWN).clamp(0.0, 1.0),
    )
}

pub(crate) fn cursor() -> (f32, f32) {
    (f32::from_bits(X.load(Ordering::Relaxed)), f32::from_bits(Y.load(Ordering::Relaxed)))
}

/// Puts the hook in the title's image at `base` (before it runs).
#[cfg(all(windows, target_arch = "x86_64"))]
pub(crate) fn install(base: usize) {
    if std::env::var("VICTORY_MAP_CURSOR").is_ok_and(|v| v.trim() == "0") {
        tracing::info!("map cursor: off (VICTORY_MAP_CURSOR=0); the mouse is the left stick on the map");
        return;
    }
    IMAGE.store(base, Ordering::Relaxed);
    // (C3MAPCUR) The size function the pick's correction calls, checked before it is called.
    let head = read::<[u8; 9]>(base + VIEW_SIZE_FN);
    let scene_head = read::<[u8; 7]>(base + VIEW_SCENE_FN);
    let ok = head == Some(VIEW_SIZE_HEAD) && scene_head == Some(VIEW_SCENE_HEAD);
    VIEW_SIZE_OK.store(ok, Ordering::Relaxed);
    if !ok {
        tracing::warn!(?head, ?scene_head, "map cursor: the title's view size functions are not this build's; the map's pick is not corrected");
    }
    if let Some(speed) = std::env::var("VICTORY_MAP_CURSOR_SPEED").ok().and_then(|v| v.trim().parse::<f32>().ok()) {
        set_speed(speed);
    }
    // SAFETY: the title's own code, not running yet; checked first.
    match unsafe { super::detour::detour_indexed(base + SET_CURSOR_FN, &SET_CURSOR_HEAD, SET_CURSOR_HEAD.len(), set_cursor_hook as *const () as usize, None) } {
        Ok(t) => {
            ORIGINAL.store(t, Ordering::Relaxed);
            tracing::info!("map cursor: on (the mouse moves the map's cursor; VICTORY_MAP_CURSOR=0 turns it off)");
        }
        Err(why) => {
            tracing::warn!(why, "map cursor: the map's cursor is not hooked; the mouse is the left stick there");
            return;
        }
    }
    install_reticle(base);
    install_ring(base);
    // (C3MAPHOVER) The hover radius while the mouse drives the cursor.
    if let Some(f) = std::env::var("VICTORY_MAP_HOVER").ok().and_then(|v| v.trim().parse::<f32>().ok()) {
        HOVER.store(f.clamp(0.0, 1.0).to_bits(), Ordering::Relaxed);
    }
    if read::<[u8; 20]>(base + HOVER_RADIUS_FN) != Some(HOVER_RADIUS_HEAD) {
        tracing::warn!("map cursor: the map's hover radius is not this build's; blips near the mouse's cursor are picked as on a pad");
        return;
    }
    let original = AtomicUsize::new(0);
    // SAFETY: the title's code, not running yet, checked above; the moved `mov rax, [rip + d]`
    // has its displacement at 3, which the detour moves with it; the hook never calls on.
    match unsafe { larp_loader::detour(base + HOVER_RADIUS_FN, &HOVER_RADIUS_HEAD[..7], &[3], hover_radius_hook as *const () as usize, &original) } {
        Ok(()) => tracing::info!(
            fraction = f32::from_bits(HOVER.load(Ordering::Relaxed)),
            "map cursor: while the mouse drives the cursor a blip is picked within a fraction of the view's height of it \
             (C3MAPHOVER, VICTORY_MAP_HOVER; the pad keeps the title's radius)"
        ),
        Err(e) => tracing::warn!(error = %e, "map cursor: the map's hover radius is not hooked; blips near the mouse's cursor are picked"),
    }
}

/// (C3MAPRETICLE) The depth pick's hook and the icons' projection the check calls.
#[cfg(all(windows, target_arch = "x86_64"))]
fn install_reticle(base: usize) {
    PROJECT_OK.store(read::<[u8; 19]>(base + PROJECT_FN) == Some(PROJECT_HEAD), Ordering::Relaxed);
    if !PROJECT_OK.load(Ordering::Relaxed) {
        tracing::warn!("map cursor: the icons' projection is not this build's; the reticle is not checked");
    }
    if std::env::var("VICTORY_MAP_RETICLE").is_ok_and(|v| v.trim() == "0") {
        RETICLE_ON.store(false, Ordering::Relaxed);
    }
    // SAFETY: the title's own code, not running yet; checked byte for byte first; the moved bytes
    // are pushes and a `sub`.
    match unsafe { super::detour::detour_indexed(base + DEPTH_PICK_FN, &DEPTH_PICK_HEAD, DEPTH_PICK_HEAD.len(), depth_pick_hook as *const () as usize, None) } {
        Ok(t) => {
            DEPTH_ORIGINAL.store(t, Ordering::Relaxed);
            tracing::info!(
                scaled = RETICLE_ON.load(Ordering::Relaxed),
                "map cursor: the reticle's depth pick reads the cursor at its fraction of the depth texture \
                 (C3MAPRETICLE, VICTORY_MAP_RETICLE=0 off)"
            );
        }
        Err(why) => tracing::warn!(why, "map cursor: the reticle's depth pick is not hooked; the reticle sits off the cursor where the depth texture's size is not the view's"),
    }
    // SAFETY: as above: the title's code, not running yet, checked byte for byte; pushes and a `sub`.
    match unsafe { super::detour::detour_indexed(base + SET_DEST_FN, &SET_DEST_HEAD, SET_DEST_HEAD.len(), set_dest_hook as *const () as usize, None) } {
        Ok(t) => {
            DEST_ORIGINAL.store(t, Ordering::Relaxed);
            tracing::info!("map cursor: Set Destination is watched (C3MAPDEST: a line for each destination set on the map)");
        }
        Err(why) => tracing::warn!(why, "map cursor: Set Destination is not watched"),
    }
}

type SetDest = unsafe extern "system" fn(usize, *const [f32; 4]);

/// (C3MAPDEST) In place of image+0x2325400: one line naming the destination's world point and
/// where the title's projection puts it, against the cursor, the reticle and the query, then on.
unsafe extern "system" fn set_dest_hook(handler: usize, world: *const [f32; 4]) {
    let base = IMAGE.load(Ordering::Relaxed);
    if base != 0 && !world.is_null() {
        // SAFETY: the title's four floats.
        dest_line(base, handler, unsafe { *world });
    }
    // SAFETY: the trampoline to the title's own function; same arguments.
    let original: SetDest = unsafe { std::mem::transmute(DEST_ORIGINAL.load(Ordering::Relaxed)) };
    unsafe { original(handler, world) }
}

/// (C3MAPDEST) The title's projection of a world point: its fraction of the camera's view.
fn project(base: usize, camera: usize, w: [f32; 3]) -> [f32; 2] {
    if !PROJECT_OK.load(Ordering::Relaxed) || !w.iter().all(|v| v.is_finite()) {
        return [f32::NAN; 2];
    }
    let point = Aligned([w[0], w[1], w[2], 1.0]);
    let mut q = [f32::NAN; 2];
    // SAFETY: the title's projection (checked at install) on the camera its own pick uses; it
    // reads the aligned point and writes two floats.
    unsafe {
        let f: unsafe extern "system" fn(usize, *const [f32; 4], *mut [f32; 2]) = std::mem::transmute(base + PROJECT_FN);
        f(camera, &point.0, &mut q);
    }
    q
}

fn dest_line(base: usize, handler: usize, world: [f32; 4]) {
    let camera = map_scene(base, handler).and_then(|s| read::<usize>(s + RENDER_CAMERA)).filter(|&c| c >= 0x1_0000);
    let nan2 = [f32::NAN; 2];
    let nan3 = [f32::NAN; 3];
    let cursor = read::<[f32; 2]>(handler + FRACTIONS).unwrap_or(nan2);
    let px = view_px(handler).unwrap_or(nan2);
    let dest = [world[0], world[1], world[2]];
    let renderer = RENDERER.load(Ordering::Relaxed);
    let reticle = if renderer == 0 { nan3 } else { read::<[f32; 3]>(renderer + RETICLE_WORLD).unwrap_or(nan3) };
    let (dest_q, reticle_q, size, query_px, reticle_px, query_world, perspective) = match camera {
        Some(c) => (
            project(base, c, dest),
            project(base, c, reticle),
            read::<[f32; 2]>(c + CAMERA_SIZE).unwrap_or(nan2),
            read::<[f32; 2]>(c + CAMERA_QUERY_PX).unwrap_or(nan2),
            read::<[f32; 2]>(c + CAMERA_RETICLE_PX).unwrap_or(nan2),
            read::<[f32; 3]>(c + CAMERA_QUERY_WORLD).unwrap_or(nan3),
            read::<u8>(c + CAMERA_PERSPECTIVE).map_or(-1, i32::from),
        ),
        None => (nan2, nan2, nan2, nan2, nan2, nan3, -1),
    };
    // The camera the set-cursor function hands the pixels to (image+0x2324020 on the holder, as
    // it calls it), against the pick's (the scene getter's): the same object or not.
    let handed = read::<usize>(handler + 0x30).filter(|&h| h >= 0x1_0000).map_or(0, |holder| {
        // SAFETY: the title's getter on the handler's holder, as its set-cursor function calls it.
        let object = unsafe {
            let get: unsafe extern "system" fn(usize) -> usize = std::mem::transmute(base + GET_MAP_CAMERA);
            get(holder)
        };
        if object < 0x1_0000 { 0 } else { read::<usize>(object + RENDER_CAMERA).unwrap_or(0) }
    });
    tracing::info!(
        same_camera = camera == Some(handed),
        cursor = ?cursor,
        cursor_px = ?px,
        camera_size = ?size,
        dest = ?dest,
        dest_at = ?dest_q,
        reticle = ?reticle,
        reticle_at = ?reticle_q,
        query_px = ?query_px,
        query_world = ?query_world,
        reticle_px = ?reticle_px,
        perspective,
        mouse = MOVED.load(Ordering::Relaxed),
        "map cursor: a destination set (C3MAPDEST: world points and where the title's projection puts them, fractions of the view)"
    );
}

type DepthPick = unsafe extern "system" fn(usize, *const [f32; 4], usize);

/// (C3MAPRETICLE) In place of image+0x2a69120: the pixels scaled by texture over view.
unsafe extern "system" fn depth_pick_hook(renderer: usize, at: *const [f32; 4], buffer: usize) {
    // SAFETY: the trampoline to the title's own function; same arguments.
    let original: DepthPick = unsafe { std::mem::transmute(DEPTH_ORIGINAL.load(Ordering::Relaxed)) };
    RENDERER.store(renderer, Ordering::Relaxed);
    let texture = depth_size(renderer);
    let view = view_size();
    let scale = texture.and_then(|t| reticle_scale(view, t));
    if view.0 > 0.0 && !RETICLE_SAID.swap(true, Ordering::Relaxed) {
        tracing::info!(
            texture_w = texture.map_or(0, |t| t.0),
            texture_h = texture.map_or(0, |t| t.1),
            view_w = view.0,
            view_h = view.1,
            scale_x = scale.map_or(1.0, |s| s.0),
            scale_y = scale.map_or(1.0, |s| s.1),
            scaled = RETICLE_ON.load(Ordering::Relaxed) && scale.is_some(),
            "map cursor: the reticle's depth texture and the cursor's view (C3MAPRETICLE: the pick's uv is pixels / texture)"
        );
    }
    match scale.filter(|_| RETICLE_ON.load(Ordering::Relaxed) && !at.is_null()) {
        Some((sx, sy)) => {
            // SAFETY: the caller's four floats (pixels, then two the title does not read here).
            let mut p = unsafe { *at };
            p[0] *= sx;
            p[1] *= sy;
            let p = Aligned(p);
            unsafe { original(renderer, &p.0, buffer) }
        }
        None => unsafe { original(renderer, at, buffer) },
    }
}

/// Sixteen bytes aligned, as the title's `vmovaps` loads them.
#[repr(C, align(16))]
struct Aligned([f32; 4]);

/// (C3MAPRETICLE) With the cursor still: the reticle's world point projected back to the view
/// (the icons' projection), its distance from the cursor's fraction in view pixels, counted.
fn reticle_check(base: usize, handler: usize) {
    if !PROJECT_OK.load(Ordering::Relaxed) {
        return;
    }
    let renderer = RENDERER.load(Ordering::Relaxed);
    let now = clock_ms();
    if renderer == 0
        || now.saturating_sub(LAST_MOVE.load(Ordering::Relaxed)) < STILL_MS
        || now.saturating_sub(LAST_CHECK.load(Ordering::Relaxed)) < CHECK_EVERY_MS
    {
        return;
    }
    LAST_CHECK.store(now, Ordering::Relaxed);
    let Some(camera) = map_scene(base, handler).and_then(|s| read::<usize>(s + RENDER_CAMERA)).filter(|&c| c >= 0x1_0000) else { return };
    let Some(world) = read::<[f32; 3]>(renderer + RETICLE_WORLD).filter(|w| w.iter().all(|v| v.is_finite()) && *w != [0.0; 3]) else { return };
    let Some(f) = read::<[f32; 2]>(handler + FRACTIONS) else { return };
    let point = Aligned([world[0], world[1], world[2], 1.0]);
    let mut q = [f32::NAN; 2];
    // SAFETY: the title's projection (checked at install) on the camera its own pick uses, on the
    // map's thread; it reads the aligned point and writes two floats.
    unsafe {
        let project: unsafe extern "system" fn(usize, *const [f32; 4], *mut [f32; 2]) = std::mem::transmute(base + PROJECT_FN);
        project(camera, &point.0, &mut q);
    }
    let (w, h) = view_size();
    let off = ((q[0] - f[0]) * w).hypot((q[1] - f[1]) * h);
    if !off.is_finite() {
        return;
    }
    let tenths = (off * 10.0).round() as u64;
    if CHECKS.fetch_add(1, Ordering::Relaxed) == 0 {
        tracing::info!(
            cursor_x = f[0],
            cursor_y = f[1],
            reticle_x = q[0],
            reticle_y = q[1],
            off_px = off,
            world_x = world[0],
            world_y = world[1],
            world_z = world[2],
            "map cursor: the reticle checked against the cursor (fractions of the view; C3MAPRETICLE)"
        );
    }
    OFF_SUM.fetch_add(tenths, Ordering::Relaxed);
    OFF_MAX.fetch_max(tenths, Ordering::Relaxed);
}

#[cfg(not(all(windows, target_arch = "x86_64")))]
fn install_reticle(_: usize) {}

/// (C3MAPHOVER) The hover radius squared: the title's, or while the mouse drives the cursor at
/// most `fraction` of the view's height (`view_h`, 0 unknown: 1080).
fn hover_radius_sq(theirs: f32, mouse: bool, view_h: f32, fraction: f32) -> f32 {
    if !mouse {
        return theirs * theirs;
    }
    let h = if view_h.is_finite() && view_h >= 64.0 { view_h } else { 1080.0 };
    let ours = fraction * h;
    let r = if theirs.is_finite() && theirs >= 0.0 { theirs.min(ours) } else { ours };
    r * r
}

/// (C3MAPHOVER) In place of image+0x2324580 (no arguments; the radius squared in `xmm0`).
extern "system" fn hover_radius_hook() -> f32 {
    let base = IMAGE.load(Ordering::Relaxed);
    let theirs = read::<usize>(base + MAP_TUNING)
        .filter(|&t| t >= 0x1_0000)
        .and_then(|t| read::<f32>(t + HOVER_RADIUS))
        .unwrap_or(f32::NAN);
    let mouse = MOVED.load(Ordering::Relaxed) && LAST.load(Ordering::Relaxed) != 0;
    let view_h = f32::from_bits(VIEW_H.load(Ordering::Relaxed));
    let fraction = f32::from_bits(HOVER.load(Ordering::Relaxed));
    let r2 = hover_radius_sq(theirs, mouse, view_h, fraction);
    if mouse && !HOVER_SAID.swap(true, Ordering::Relaxed) {
        tracing::info!(
            title_px = theirs,
            ours_px = r2.sqrt(),
            view_h,
            "map cursor: the hover radius (C3MAPHOVER): the title's in the view's pixels, and the mouse's"
        );
    }
    // No tuning to read (the title's own read would fault): NaN, which the blip test's `jc` takes
    // as out of reach, so no blip is picked.
    r2
}

#[cfg(not(all(windows, target_arch = "x86_64")))]
pub(crate) fn install(_: usize) {}

/// Reads a value of this process without faulting.
#[cfg(windows)]
fn read<T: Copy + Default>(at: usize) -> Option<T> {
    use windows_sys::Win32::System::Diagnostics::Debug::ReadProcessMemory;
    use windows_sys::Win32::System::Threading::GetCurrentProcess;
    if at < 0x1_0000 || at >> 47 != 0 {
        return None;
    }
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

/// (C3MAPRING) The white ring is the title's UI prefab `map_scripted/controls/map_cursor`
/// (`data.rpf/data/ui/ui_content.rpf`): a Viewbox stretched over the screen holding a 3840x2160
/// canvas, the ring's panel at Left/Top = the handler's `ScreenPositionX/Y` (+0x140/+0x144,
/// observable floats the title sets through image+0x23247b0, which tells the UI). The Viewbox
/// fits the 16:9 canvas by height, centred, so on 3440x1440 the ring sat at the view's pixels x
/// 2/3 + (440, 0) while the pick, hover and destinations were at the pixels (the user's plays
/// 2026-12-06 14:55, 15:18, 15:40: destinations on the cursor to 1e-5, the ring off). Patching
/// the prefab as it is read never ran (no read of it was seen in DirectStorage or the title's
/// inflate). So the title's five readers of those pixels (pick, query, hover, drag start, the
/// cursor's fractions) read them from a slot of ours, and the observables are given the ring's
/// place on the canvas: (pixels - offset) / scale.
const RING_READERS: [(usize, u8); 5] = [
    (0x232_2fec, 0x86), // update: the hover test's pixels (vmovsd xmm0, [rsi+0x140])
    (0x232_40fa, 0x87), // image+0x23240d0: the pixels kept at a drag's start ([rdi+0x140])
    (0x232_415d, 0xb1), // image+0x2324150: the depth query (vmovsd xmm6, [rcx+0x140])
    (0x232_4356, 0x87), // image+0x2324330: the pixels over the size, the cursor's fractions
    (0x232_4f1d, 0x87), // image+0x2324f00: the pick ([rdi+0x140])
];
/// image+0x2324770(holder, &out, &fractions): out = the view's size x fractions (the set-cursor
/// function's own call); image+0x23247b0(&observable, value): `xor r8d, r8d; jmp` the setter.
const CURSOR_PX_FN: usize = 0x232_4770;
const CURSOR_PX_HEAD: [u8; 7] = [0x56, 0x57, 0x53, 0x48, 0x83, 0xec, 0x30];
const OBSERVABLE_FN: usize = 0x232_47b0;
const OBSERVABLE_HEAD: [u8; 4] = [0x45, 0x31, 0xc0, 0xe9];
/// The prefab's canvas.
const RING_CANVAS: (f32, f32) = (3840.0, 2160.0);

/// The view's pixels the title's readers take (two floats), 0 before [`install_ring`].
static RING_SLOT: AtomicUsize = AtomicUsize::new(0);
/// The observables are given the canvas place (all five readers moved).
static RING_ON: AtomicBool = AtomicBool::new(false);
static RING_SAID: AtomicBool = AtomicBool::new(false);
static RING_HANDLER: AtomicUsize = AtomicUsize::new(0);
static RING_OTHER_SAID: AtomicBool = AtomicBool::new(false);

/// A reader's bytes: `vmovsd xmm, [reg + 0x140]` with its ModRM byte.
fn reader_bytes(modrm: u8) -> [u8; 8] {
    [0xc5, 0xfb, 0x10, modrm, 0x40, 0x01, 0x00, 0x00]
}

/// The same load from `slot`, RIP-relative from the instruction at `site` (eight bytes too).
fn slot_bytes(modrm: u8, site: usize, slot: usize) -> Option<[u8; 8]> {
    let rel = i32::try_from(slot as i64 - (site as i64 + 8)).ok()?;
    let r = rel.to_le_bytes();
    Some([0xc5, 0xfb, 0x10, (modrm & 0x38) | 0x05, r[0], r[1], r[2], r[3]])
}

/// Where the ring's panel goes on the 3840x2160 canvas for the view's pixels `px` on a `w` x `h`
/// screen: the Viewbox draws canvas point c at c x scale + offset.
fn ring_canvas(px: [f32; 2], (w, h): (f32, f32)) -> [f32; 2] {
    let s = (w / RING_CANVAS.0).min(h / RING_CANVAS.1);
    let (ox, oy) = ((w - RING_CANVAS.0 * s) / 2.0, (h - RING_CANVAS.1 * s) / 2.0);
    [(px[0] - ox) / s, (px[1] - oy) / s]
}

/// The view's pixels the title's readers use (the slot once installed, else the handler's).
fn view_px(handler: usize) -> Option<[f32; 2]> {
    match RING_SLOT.load(Ordering::Relaxed) {
        0 => read::<[f32; 2]>(handler + 0x140),
        slot => read::<[f32; 2]>(slot),
    }
}

/// (C3MAPRING) Moves the title's five readers of the cursor's pixels to our slot.
#[cfg(all(windows, target_arch = "x86_64"))]
fn install_ring(base: usize) {
    if std::env::var("VICTORY_MAP_RING").is_ok_and(|v| v.trim() == "0") {
        tracing::info!("map cursor: the ring is drawn where the title puts it (VICTORY_MAP_RING=0)");
        return;
    }
    let sites_ok = RING_READERS.iter().all(|&(at, modrm)| read::<[u8; 8]>(base + at) == Some(reader_bytes(modrm)));
    if !sites_ok
        || read::<[u8; 7]>(base + CURSOR_PX_FN) != Some(CURSOR_PX_HEAD)
        || read::<[u8; 4]>(base + OBSERVABLE_FN) != Some(OBSERVABLE_HEAD)
    {
        tracing::warn!("map cursor: the cursor's readers are not this build's; the ring stays where the title puts it (C3MAPRING)");
        return;
    }
    let slot = match larp_loader::near_data(base + RING_READERS[0].0, 16) {
        Ok(s) => s,
        Err(e) => {
            tracing::warn!(error = %e, "map cursor: no slot near the title's code; the ring stays where the title puts it");
            return;
        }
    };
    // The slot is kept from here on: a reader moved to it reads the pixels.
    RING_SLOT.store(slot, Ordering::Relaxed);
    let mut moved = 0;
    for &(at, modrm) in &RING_READERS {
        let Some(new) = slot_bytes(modrm, base + at, slot) else { break };
        // SAFETY: the title's code, not running yet, its bytes checked above; one instruction for
        // another of the same length that loads the same register.
        match unsafe { larp_loader::patch(base + at, &reader_bytes(modrm), &new) } {
            Ok(()) => moved += 1,
            Err(e) => {
                tracing::warn!(error = %e, at = format_args!("{:#x}", at), "map cursor: a cursor reader not moved");
                break;
            }
        }
    }
    RING_ON.store(moved == RING_READERS.len(), Ordering::Relaxed);
    tracing::info!(
        moved,
        on = moved == RING_READERS.len(),
        "map cursor: the title's readers of the cursor's pixels read our slot; the ring's panel is given its place on the \
         crosshair's 3840x2160 canvas (C3MAPRING, VICTORY_MAP_RING=0 off)"
    );
}

#[cfg(not(all(windows, target_arch = "x86_64")))]
fn install_ring(_: usize) {}

/// (C3MAPRING) After the title's set-cursor function: the pixels it stored go to the slot, and
/// the observables get the ring's canvas place (the title's setter, so the UI is told).
unsafe fn ring_after(base: usize, handler: usize) {
    let slot = RING_SLOT.load(Ordering::Relaxed);
    if slot == 0 {
        return;
    }
    let Some(view) = read::<[f32; 2]>(handler + 0x140) else { return };
    // SAFETY: our slot, two floats.
    unsafe { *(slot as *mut [f32; 2]) = view };
    let last = RING_HANDLER.swap(handler, Ordering::Relaxed);
    if last != 0 && last != handler && !RING_OTHER_SAID.swap(true, Ordering::Relaxed) {
        tracing::warn!(
            first = format_args!("{last:#x}"),
            now = format_args!("{handler:#x}"),
            "map cursor: two map handlers set a cursor; the slot holds the last one's pixels (C3MAPRING)"
        );
    }
    if !RING_ON.load(Ordering::Relaxed) {
        return;
    }
    let (Some(fractions), Some(holder)) = (read::<[f32; 2]>(handler + 0xa8), read::<usize>(handler + 0x30)) else {
        return;
    };
    let mut size = [0f32; 2];
    // SAFETY: the title's own function with the argument its set-cursor function just gave it;
    // fractions (1, 1) give the view's size.
    unsafe {
        let px: unsafe extern "system" fn(usize, *mut [f32; 2], *const [f32; 2]) = std::mem::transmute(base + CURSOR_PX_FN);
        px(holder, &mut size, &[1.0, 1.0]);
    }
    if !(size[0] > 0.0 && size[1] > 0.0) {
        return;
    }
    // The ring in the screen's pixels: the cursor's fractions of the view (C3MAPCUR may give the
    // pick other ones).
    let ring = [fractions[0] * size[0], fractions[1] * size[1]];
    let canvas = ring_canvas(ring, (size[0], size[1]));
    if (canvas[0] - view[0]).abs() < 0.01 && (canvas[1] - view[1]).abs() < 0.01 {
        return;
    }
    // SAFETY: the title's setter of its observable floats, on the handler's own two.
    unsafe {
        let set: unsafe extern "system" fn(usize, f32) = std::mem::transmute(base + OBSERVABLE_FN);
        set(handler + 0x140, canvas[0]);
        set(handler + 0x144, canvas[1]);
    }
    if bound(base, handler) && !RING_SAID.swap(true, Ordering::Relaxed) {
        tracing::info!(
            view_w = size[0],
            view_h = size[1],
            ring_x = ring[0],
            ring_y = ring[1],
            canvas_x = canvas[0],
            canvas_y = canvas[1],
            stored_x = read::<f32>(handler + 0x140).unwrap_or(f32::NAN),
            stored_y = read::<f32>(handler + 0x144).unwrap_or(f32::NAN),
            "map cursor: the ring's panel placed on the crosshair's canvas (C3MAPRING: the view's pixels -> canvas)"
        );
    }
}

/// Whether `handler` is the map's input handler, bound (the map is up).
fn bound(base: usize, handler: usize) -> bool {
    read::<usize>(handler) == Some(base + HANDLER_VT)
        && read::<u8>(handler + 0x3c).is_some_and(|b| b != 0)
        && read::<usize>(handler + 0x48).is_some_and(|p| p >= 0x1_0000)
}

type SetCursor = unsafe extern "system" fn(usize, *const [f32; 2]);

/// The set-cursor function: the title's fractions, or the mouse's while
/// the map is up and the mouse moved on it; then (C3MAPRETICLE) the reticle checked.
unsafe extern "system" fn set_cursor_hook(handler: usize, at: *const [f32; 2]) {
    // SAFETY: the same arguments the title passed.
    unsafe { set_cursor(handler, at) };
    let base = IMAGE.load(Ordering::Relaxed);
    if base != 0 {
        // SAFETY: the handler the title just set the cursor of.
        unsafe { ring_after(base, handler) };
    }
    if base != 0 && LAST.load(Ordering::Relaxed) != 0 && bound(base, handler) {
        reticle_check(base, handler);
    }
}

unsafe fn set_cursor(handler: usize, at: *const [f32; 2]) {
    // SAFETY: the trampoline to the title's own function; same arguments.
    let original: SetCursor = unsafe { std::mem::transmute(ORIGINAL.load(Ordering::Relaxed)) };
    let base = IMAGE.load(Ordering::Relaxed);
    if base == 0 || !bound(base, handler) {
        return unsafe { original(handler, at) };
    }
    let now = clock_ms();
    let last = LAST.swap(now, Ordering::Relaxed);
    if last == 0 || now.saturating_sub(last) >= LIVE_MS {
        X.store(0.5f32.to_bits(), Ordering::Relaxed);
        Y.store(0.5f32.to_bits(), Ordering::Relaxed);
        MOVED.store(false, Ordering::Relaxed);
        FRAMES.store(0, Ordering::Relaxed);
        OURS.store(0, Ordering::Relaxed);
        SCALE_SAID.store(false, Ordering::Relaxed);
        RING_SAID.store(false, Ordering::Relaxed);
        HOVER_SAID.store(false, Ordering::Relaxed);
        // (C3MAPRETICLE) The renderer of an earlier opening may be gone: the depth pick names
        // this one's.
        RENDERER.store(0, Ordering::Relaxed);
        RETICLE_SAID.store(false, Ordering::Relaxed);
        LAST_CHECK.store(0, Ordering::Relaxed);
        tracing::info!("map cursor: the map is up; the mouse moves its cursor, the left stick (W/A/S/D) the map");
    }
    FRAMES.fetch_add(1, Ordering::Relaxed);
    // (C3MAPCUR) The pixels in the map camera's viewport, for the title's own fractions too (its
    // centre with the pad picked off centre as well).
    let scale = view_scale(base, handler);
    let scaled = |f: [f32; 2]| -> [f32; 2] { scale.map_or(f, |(sx, sy)| [f[0] * sx, f[1] * sy]) };
    if !MOVED.load(Ordering::Relaxed) || super::gameinput::settings_menu_open() {
        if at.is_null() || scale.is_none() {
            return unsafe { original(handler, at) };
        }
        // SAFETY: the title's two fractions.
        let theirs = unsafe { *at };
        unsafe { original(handler, &scaled(theirs)) };
        put_fractions(handler, theirs);
        return;
    }
    let (x, y) = cursor();
    let ours = [x, y];
    // SAFETY: the title's functions on its own handler and map camera, on
    // the thread that runs its map; the pointers are checked first.
    unsafe {
        if read::<u8>(handler + SHOWN) == Some(0) {
            let show: unsafe extern "system" fn(usize, usize) = std::mem::transmute(base + SET_SHOWN);
            show(handler, 1);
        }
        if let Some(holder) = read::<usize>(handler + 0x30).filter(|&h| h >= 0x1_0000) {
            let get: unsafe extern "system" fn(usize) -> usize = std::mem::transmute(base + GET_MAP_CAMERA);
            let camera = get(holder);
            if read::<u8>(camera + NO_SNAP).is_some() {
                *((camera + NO_SNAP) as *mut u8) = 2;
            }
        }
        original(handler, &scaled(ours));
    }
    put_fractions(handler, ours);
    if OURS.fetch_add(1, Ordering::Relaxed) == 0 {
        // Where the view put it: the pixels the update picks under (to tell
        // a cursor drawn off its target from one that targets wrong).
        tracing::info!(
            x,
            y,
            view_x = view_px(handler).map_or(f32::NAN, |p| p[0]),
            view_y = view_px(handler).map_or(f32::NAN, |p| p[1]),
            "map cursor: the mouse moved the map's cursor (fractions of the view; the view's pixels)"
        );
    }
}

/// (C3MAPCUR) Camera over device for the open map (logged once an opening), `None` when they agree.
fn view_scale(base: usize, handler: usize) -> Option<(f32, f32)> {
    if !VIEW_SIZE_OK.load(Ordering::Relaxed) {
        return None;
    }
    let holder = read::<usize>(handler + 0x30).filter(|&h| h >= 0x1_0000)?;
    let scene = map_scene(base, handler)?;
    let mut device = [0f32; 2];
    // SAFETY: the title's size function (checked at install) with the argument the title's own
    // set-cursor function gives it; it fills two floats.
    unsafe {
        let size: unsafe extern "system" fn(usize, *mut [f32; 2]) = std::mem::transmute(base + VIEW_SIZE_FN);
        size(scene, &mut device);
    }
    VIEW_W.store(device[0].to_bits(), Ordering::Relaxed);
    VIEW_H.store(device[1].to_bits(), Ordering::Relaxed);
    // SAFETY: the title's getter of the holder's map object, as its own pick calls it.
    let object = unsafe {
        let get: unsafe extern "system" fn(usize) -> usize = std::mem::transmute(base + GET_MAP_CAMERA);
        get(holder)
    };
    let camera = read::<usize>(object + RENDER_CAMERA).filter(|&c| c >= 0x1_0000)?;
    let viewport = (read::<f32>(camera + VIEWPORT)?, read::<f32>(camera + VIEWPORT + 4)?);
    let scale = pick_scale((device[0], device[1]), viewport);
    if !SCALE_SAID.swap(true, Ordering::Relaxed) {
        tracing::info!(
            device_w = device[0],
            device_h = device[1],
            camera_w = viewport.0,
            camera_h = viewport.1,
            corrected = scale.is_some(),
            "map cursor: the cursor's pixel size and the map camera's viewport (corrected: the pick lands under the cursor)"
        );
    }
    scale
}

/// The map's scene, as the title's pick (image+0x2324f00) and set-cursor path get it: the scene
/// getter on the handler's holder; `None` when it gives none.
fn map_scene(base: usize, handler: usize) -> Option<usize> {
    if !VIEW_SIZE_OK.load(Ordering::Relaxed) {
        return None;
    }
    let holder = read::<usize>(handler + 0x30).filter(|&h| h >= 0x1_0000)?;
    // (C3MAPCRASH) The size function's first argument as the title makes it: the scene getter on
    // the holder (it calls through the holder's object's vtable, so that is checked first), and
    // no call when it gives none (the size function walks the scene's parents).
    let object = read::<usize>(holder + HOLDER_OBJECT).filter(|&o| o >= 0x1_0000)?;
    read::<usize>(object).filter(|&vt| vt >= 0x1_0000)?;
    // SAFETY: the title's getter (checked at install) on the holder its set-cursor function passes
    // it, on the map's thread; its object and vtable read above.
    let scene = unsafe {
        let get: unsafe extern "system" fn(usize) -> usize = std::mem::transmute(base + VIEW_SCENE_FN);
        get(holder)
    };
    (scene >= 0x1_0000).then_some(scene)
}

/// (C3MAPCUR) The handler's fractions as the cursor is drawn from: back to the unscaled ones.
fn put_fractions(handler: usize, f: [f32; 2]) {
    if read::<[f32; 2]>(handler + FRACTIONS).is_some() {
        // SAFETY: the handler's own field, read just now; the map's thread.
        unsafe { *((handler + FRACTIONS) as *mut [f32; 2]) = f };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// (C3MAPCUR) Camera over device: the 0.75 render size under 3440x1440 picks at 3/4 of the
    /// device's pixels; equal sizes and stray values change nothing.
    #[test]
    fn the_pick_uses_the_map_cameras_viewport() {
        assert_eq!(pick_scale((3440.0, 1440.0), (2580.0, 1080.0)), Some((0.75, 0.75)));
        assert_eq!(pick_scale((3440.0, 1440.0), (3440.0, 1440.0)), None);
        assert_eq!(pick_scale((3440.0, 1440.0), (3440.2, 1439.8)), None, "within half a pixel");
        assert_eq!(pick_scale((0.0, 1440.0), (2580.0, 1080.0)), None);
        assert_eq!(pick_scale((3440.0, 1440.0), (f32::NAN, 1080.0)), None);
    }

    /// (C3MAPRETICLE) The depth pick's uv (pixels / texture) becomes the cursor's fraction (pixels
    /// / view): with the 3840x2160 texture under a 3440x1440 view the reticle sat at (0.896, 0.667)
    /// of the cursor's distance from the top left; scaled, the uv is the fraction. The user's shot:
    /// the reticle at (1938, 826) is where uv = cursor / texture puts the destination's pixels
    /// (about 2239 x 1233).
    #[test]
    fn the_reticle_is_picked_at_the_cursors_fraction_of_the_depth_texture() {
        let view = (3440.0, 1440.0);
        let (sx, sy) = reticle_scale(view, (3840, 2160)).unwrap();
        let cursor = (2239.0f32, 1233.0f32);
        let uv = (cursor.0 * sx / 3840.0, cursor.1 * sy / 2160.0);
        assert!((uv.0 - cursor.0 / view.0).abs() < 1e-6 && (uv.1 - cursor.1 / view.1).abs() < 1e-6, "{uv:?}");
        // Unscaled, the reticle shows at uv of the view: the user's shot within its marker's size.
        let shown = (cursor.0 / 3840.0 * view.0, cursor.1 / 2160.0 * view.1);
        assert!((shown.0 - 1938.0).abs() < 70.0 && (shown.1 - 826.0).abs() < 10.0, "{shown:?}");
        assert_eq!(reticle_scale(view, (3440, 1440)), None);
        assert_eq!(reticle_scale((0.0, 1440.0), (3840, 2160)), None);
        assert_eq!(reticle_scale(view, (0, 2160)), None);
        // The view's size as the title shifts it by the mip, at least 1.
        assert_eq!(mip_size(3840 | (2160 << 16), 0), (3840, 2160));
        assert_eq!(mip_size(3840 | (2160 << 16), 1), (1920, 1080));
        assert_eq!(mip_size(1 | (1 << 16), 3), (1, 1));
    }

    /// (C3MAPHOVER) The pad keeps the title's radius; the mouse's is a fraction of the view's
    /// height, never above the title's (the user's Ammu-Nation ~180 px away was picked).
    #[test]
    fn the_mouse_picks_a_blip_only_near_its_cursor() {
        assert_eq!(hover_radius_sq(200.0, false, 1440.0, 0.03), 40_000.0);
        let r = hover_radius_sq(200.0, true, 1440.0, 0.03).sqrt();
        assert!((r - 43.2).abs() < 0.01, "{r}");
        assert!(r < 180.0, "the Ammu-Nation is out of reach");
        assert_eq!(hover_radius_sq(20.0, true, 1440.0, 0.03), 400.0, "never above the title's");
        assert!((hover_radius_sq(200.0, true, 0.0, 0.03).sqrt() - 32.4).abs() < 0.01, "unknown height: 1080");
        assert!((hover_radius_sq(f32::NAN, true, 1440.0, 0.03).sqrt() - 43.2).abs() < 0.01);
    }

    /// The cursor moves by counts at its speed and stays on the view.
    #[test]
    fn the_cursor_moves_by_counts_and_stays_on_the_view() {
        let at = step((0.5, 0.5), 192, -108, 1.0);
        assert!((at.0 - 0.6).abs() < 1e-6 && (at.1 - 0.4).abs() < 1e-6, "{at:?}");
        assert_eq!(step((0.5, 0.5), 192, 0, 2.0).0, 0.7);
        assert_eq!(step((0.9, 0.1), 5000, -5000, 1.0), (1.0, 0.0));
    }

    /// The map's code as 1.0.2.1 has it: the hooked head, the update's call
    /// of the set-cursor function with the centre, the handler class's
    /// update slot, the snap check of the map camera's byte.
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
        bytes(SET_CURSOR_FN, &SET_CURSOR_HEAD);
        call_to(0x232_3392, SET_CURSOR_FN);
        // The class's update slot (+0x38) is the map's update.
        let o = file(HANDLER_VT + 0x38);
        let slot = u64::from_le_bytes(exe[o..o + 8].try_into().unwrap());
        assert_eq!(slot, 0x1_4000_0000 + 0x232_2ea0);
        // The snap: cmp byte [rcx + 0x48b], 0 in image+0x22da940.
        bytes(0x22d_a95c, &[0x80, 0xb9, 0x8b, 0x04, 0x00, 0x00, 0x00]);
        // The cursor shown: lea of handler+0x159.
        bytes(SET_SHOWN, &[0x48, 0x81, 0xc1, 0x59, 0x01, 0x00, 0x00]);
        // (C3MAPCUR) The size function's head; the pick's camera load (mov rcx, [rax + 0x1c0])
        // and handler+0x140 read; the screen-to-world's divisions by the viewport's width and
        // height (vdivss xmm1, [rcx + 0x19a44]; vdivss xmm2, [rcx + 0x19a48]).
        bytes(VIEW_SIZE_FN, &VIEW_SIZE_HEAD);
        // (C3MAPCRASH) The scene getter, its read of the holder's object, and the set-cursor
        // path's call of the getter then of the size function with the getter's result.
        bytes(VIEW_SCENE_FN, &VIEW_SCENE_HEAD);
        call_to(0x232_43c6, 0x80_b2c0);
        bytes(0x80_b2c0, &[0x48, 0x8b, 0x41, HOLDER_OBJECT as u8, 0xc3]);
        call_to(0x232_477d, VIEW_SCENE_FN);
        bytes(0x232_4787, &[0x48, 0x89, 0xc1]);
        call_to(0x232_478d, VIEW_SIZE_FN);
        // (C3MAPHOVER) The radius function, and the blip test's call of it after its blips and
        // the update's call of the blip test.
        bytes(HOVER_RADIUS_FN, &HOVER_RADIUS_HEAD);
        call_to(0x232_4ec1, HOVER_RADIUS_FN);
        call_to(0x232_3009, 0x232_4d50);
        let o = file(HOVER_RADIUS_FN + 3);
        let disp = i32::from_le_bytes(exe[o..o + 4].try_into().unwrap());
        assert_eq!((HOVER_RADIUS_FN + 7) as i64 + i64::from(disp), MAP_TUNING as i64);
        bytes(0x232_4f1d, &[0xc5, 0xfb, 0x10, 0x87, 0x40, 0x01, 0x00, 0x00]);
        bytes(0x232_4f25, &[0x48, 0x8b, 0x88, 0xc0, 0x01, 0x00, 0x00]);
        bytes(0x2a7_d822, &[0xc5, 0xf2, 0x5e, 0x89, 0x44, 0x9a, 0x01, 0x00]);
        bytes(0x2a7_d82e, &[0xc5, 0xea, 0x5e, 0x91, 0x48, 0x9a, 0x01, 0x00]);
        // (C3MAPRETICLE) The depth pick's head and its two callers (the reticle, the query); its
        // reads of the depth view (mov rcx, [rcx + 0x7b8]), the view's resource and mip byte and
        // the resource's size (mov rax, [rcx + 8]; movzx ecx, byte [rcx + 0x12]; vmovd xmm0,
        // [rax + 0x38]); the reticle's world point kept at renderer+0x880; the set-cursor
        // function's hand-off of the pixels to the camera; the icons' projection's head.
        bytes(DEPTH_PICK_FN, &DEPTH_PICK_HEAD);
        call_to(0x2a6_9789, DEPTH_PICK_FN);
        call_to(0x2a6_5aef, DEPTH_PICK_FN);
        bytes(0x2a6_9132, &[0x48, 0x8b, 0x89, 0xb8, 0x07, 0x00, 0x00]);
        bytes(0x2a6_914b, &[0x48, 0x8b, 0x41, 0x08, 0x0f, 0xb6, 0x49, 0x12, 0xc5, 0xf9, 0x6e, 0x40, 0x38]);
        bytes(0x2a6_97a9, &[0xc5, 0xf8, 0x13, 0x86, 0x80, 0x08, 0x00, 0x00]);
        call_to(0x232_4757, 0x2a7_ebe0);
        bytes(PROJECT_FN, &PROJECT_HEAD);
        // (C3MAPDEST) Set Destination's head and its call with the query's result; the query
        // result's store (vmovaps [rdi + 0x19a10]) and the query's pixels (vmovsd [rdi + 0x199fc]).
        bytes(SET_DEST_FN, &SET_DEST_HEAD);
        call_to(0x232_51c5, SET_DEST_FN);
        bytes(0x2a6_5ac0, &[0xc5, 0xf8, 0x29, 0x87, 0x10, 0x9a, 0x01, 0x00]);
        bytes(0x2a6_5ad1, &[0xc5, 0xfb, 0x10, 0x87, 0xfc, 0x99, 0x01, 0x00]);
        // (C3MAPRING) The five readers of the cursor's pixels, the size-by-fractions function
        // and its call in the set-cursor function, the observable setter and the set-cursor
        // function's two calls of it, then its hand-off's read of the pixels (vmovsd xmm0, [rsi]).
        for &(at, modrm) in &RING_READERS {
            bytes(at, &reader_bytes(modrm));
        }
        bytes(CURSOR_PX_FN, &CURSOR_PX_HEAD);
        bytes(OBSERVABLE_FN, &OBSERVABLE_HEAD);
        call_to(0x232_470f, OBSERVABLE_FN);
        call_to(0x232_4720, OBSERVABLE_FN);
        bytes(0x232_474a, &[0xc5, 0xfb, 0x10, 0x06]);
    }

    /// (C3MAPRING) The crosshair's 3840x2160 canvas in a Viewbox on 3440x1440: scale 2/3, centred
    /// 440 px in; the canvas place drawn back through the Viewbox is the view's pixels.
    #[test]
    fn the_ring_is_placed_on_the_canvas_where_the_viewbox_draws_the_cursor() {
        let c = ring_canvas([2691.0, 1212.0], (3440.0, 1440.0));
        assert!((c[0] - 3376.5).abs() < 1e-3 && (c[1] - 1818.0).abs() < 1e-3, "{c:?}");
        for (px, view) in [([0.0, 0.0], (3440.0, 1440.0)), ([1720.0, 720.0], (3440.0, 1440.0)), ([100.0, 900.0], (1920.0, 1200.0))] {
            let c = ring_canvas(px, view);
            let s = (view.0 / 3840f32).min(view.1 / 2160.0);
            let back = [c[0] * s + (view.0 - 3840.0 * s) / 2.0, c[1] * s + (view.1 - 2160.0 * s) / 2.0];
            assert!((back[0] - px[0]).abs() < 1e-2 && (back[1] - px[1]).abs() < 1e-2, "{px:?} {view:?} -> {back:?}");
        }
        // 16:9 needs nothing.
        assert_eq!(ring_canvas([1920.0, 1080.0], (3840.0, 2160.0)), [1920.0, 1080.0]);
    }

    /// (C3MAPRING) A reader moved to the slot keeps its register and length: [rsi + 0x140] to
    /// [rip + rel32], xmm6 stays xmm6; out of reach gives none.
    #[test]
    fn a_moved_reader_loads_the_same_register_from_the_slot() {
        assert_eq!(slot_bytes(0x86, 0x1000, 0x2008), Some([0xc5, 0xfb, 0x10, 0x05, 0x00, 0x10, 0x00, 0x00]));
        assert_eq!(slot_bytes(0xb1, 0x2008, 0x1000), Some([0xc5, 0xfb, 0x10, 0x35, 0xf0, 0xef, 0xff, 0xff]));
        assert_eq!(slot_bytes(0x87, 0, 0x1_0000_0000), None);
        assert_eq!(reader_bytes(0xb1), [0xc5, 0xfb, 0x10, 0xb1, 0x40, 0x01, 0x00, 0x00]);
    }
}
