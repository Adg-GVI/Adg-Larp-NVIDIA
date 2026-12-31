//! C3RR (docs/topics/ray-reconstruction.md): the title's G-buffer, watched while DLSS Ray
//! Reconstruction is the upscaler (`crate::rr`): its guides (diffuse and specular albedo,
//! normals, roughness) come from the targets of the title's opaque deferred pass.
//! Ported from larp-more-better's `gbuffer.rs` (GPL-3.0-or-later).
//!
//! The set (`known-pipelines.bin`: 5,427 opaque deferred pipelines declare
//! it) is `[29, 28, 28, 28, 34, 28]` with depth: RGBA8 sRGB, RGBA8 x3,
//! RG16F, RGBA8. Read from its pixel shaders' translations:
//!
//! - 0 (sRGB): `base * (1 - metalness)`, the diffuse albedo.
//! - 1: red smoothness (`1 - roughness`); green, blue, alpha a 24-bit
//!   octahedral world normal, 12 bits a side, low byte in green.
//! - 2: `sqrt(1 - sqrt(1 - F0))` per channel: the specular albedo, encoded.
//! - 4 (RG16F): motion vectors; 3 and 5: no guide.
//!
//! Slots 0 to 2 go through [`crate::rrdecode`] before they are handed to
//! ray reconstruction.

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering::Relaxed};

use crate::object::This;

// DXGI formats of the title's deferred pass.
const RGBA8_UNORM: u32 = 28;
const RGBA8_UNORM_SRGB: u32 = 29;
const RG16_FLOAT: u32 = 34;
/// The G-buffer's colour targets.
const COLOUR_TARGETS: usize = 6;
/// The slot of the motion vectors.
const MOTION_SLOT: usize = 4;
/// The slots the guides are read from: albedo, normals with smoothness,
/// specular.
const GUIDE_SLOTS: [usize; 3] = [0, 1, 2];

/// Frames a G-buffer seen stays good for the upscaling (its targets are the
/// same textures from frame to frame; this drops a set the title stopped
/// binding: a menu, a load).
pub(crate) const FRESH_FRAMES: u64 = 1;

/// C3LIGHT: frames old the dispatch's own pass may be. The title records a frame's passes beside the last one's upscaling, and
/// the count of frames (`crate::frame::current`) goes on as its waits end: a frame's own G-buffer can be counted two frames
/// before its upscaling. In c3light11 and c3light12 that left 42 of 33,204 and 140 of 38,228 upscalings without their guides:
/// single frames made with the last frame's surfaces. `LARP_RR_LATE_GUIDES=0` has [`FRESH_FRAMES`] alone again.
/// (This and [`Sighting::since`] are Beer 0.15.5's as LMB-Smoove has them, GPL-3.0-or-later.)
const OWN_FRAMES: u64 = 2;
/// The same of a pass bound since the upscaling before: it can only be this one's.
const SINCE_FRAMES: u64 = 8;

/// Upscalings that asked for their guides so far: tells a pass bound since the last one.
static LOOKUPS: AtomicU64 = AtomicU64::new(0);

fn late_guides() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var("LARP_RR_LATE_GUIDES").map_or(true, |v| v.trim() != "0"))
}

/// Whether a render target set (eight colour formats, then depth's) is the
/// title's G-buffer: RGBA8 (sRGB or not) in slots 0 to 3 and 5, RG16F in
/// slot 4, nothing in 6 and 7, with depth. Its blended decal pipelines draw
/// into six RGBA8 targets instead.
pub(crate) fn is_gbuffer(formats: &[u32; 9]) -> bool {
    let rgba8 = |f: u32| f == RGBA8_UNORM || f == RGBA8_UNORM_SRGB;
    (0..COLOUR_TARGETS).all(|s| {
        if s == MOTION_SLOT {
            formats[s] == RG16_FLOAT
        } else {
            rgba8(formats[s])
        }
    }) && formats[COLOUR_TARGETS..8].iter().all(|&f| f == 0)
        && formats[8] != 0
}

/// Whether a G-buffer seen at frame `seen` of `size` can guide an upscaling
/// at frame `now` of a `render`-sized scene.
pub(crate) fn usable(
    seen: u64,
    now: u64,
    size: [u32; 2],
    render: [u32; 2],
) -> Result<(), &'static str> {
    if now.saturating_sub(seen) > FRESH_FRAMES {
        return Err("no G-buffer bound in the last frames");
    }
    if size[0] < render[0] || size[1] < render[1] {
        return Err("the G-buffer is smaller than the scene");
    }
    Ok(())
}

/// Each guide is read over the active render rectangle.
pub(crate) fn guides_cover(sizes: [Option<[u64; 2]>; 3], render: [u32; 2]) -> bool {
    sizes.into_iter().all(|size| {
        size.is_some_and(|[width, height]| width >= u64::from(render[0]) && height >= u64::from(render[1]))
    })
}

/// Binds are watched (ray reconstruction was asked for and can run).
static WATCHING: AtomicBool = AtomicBool::new(false);

pub(crate) fn watch(on: bool) {
    WATCHING.store(on, Relaxed);
}

/// Whether render target binds are to be shown to [`targets_bound`].
pub(crate) fn watching() -> bool {
    WATCHING.load(Relaxed)
}

/// The last G-buffer bound: the title resources in the guide slots, whether
/// the albedo target was bound sRGB, its size and the frame.
struct Seen {
    slots: [usize; 3],
    albedo_srgb: bool,
    size: [u32; 2],
    frame: u64,
    vectors: usize,
    depth: usize,
    /// [`LOOKUPS`] when it was bound.
    mark: u64,
}

const KEPT: usize = 8;

static SEEN: Mutex<Vec<Seen>> = Mutex::new(Vec::new());

/// Render targets were bound (`crate::draw`): `formats` as [`is_gbuffer`]
/// takes them, `slots` the title's resources in the colour slots (0 where
/// none). Kept if they are the G-buffer.
pub(crate) fn targets_bound(formats: &[u32; 9], slots: &[usize; 8], depth: usize) {
    if !watching() || !is_gbuffer(formats) {
        return;
    }
    let Some(first) = crate::resource::host_resource(slots[0] as This) else {
        return;
    };
    // SAFETY: a live texture.
    let desc = unsafe { first.GetDesc() };
    let seen = Seen {
        slots: GUIDE_SLOTS.map(|s| slots[s]),
        albedo_srgb: formats[0] == RGBA8_UNORM_SRGB,
        size: [desc.Width as u32, desc.Height],
        frame: crate::frame::current(),
        vectors: slots[MOTION_SLOT],
        depth,
        mark: LOOKUPS.load(Relaxed),
    };
    let mut all = SEEN.lock().unwrap_or_else(|e| e.into_inner());
    if all.is_empty() {
        tracing::info!(size = ?seen.size, ?formats, "DLSS Ray Reconstruction: the title's G-buffer found (its guides come from it)");
    }
    let larger_current = all.iter().any(|kept| {
        (seen.size[0] < kept.size[0] || seen.size[1] < kept.size[1])
            && seen.frame.saturating_sub(kept.frame) < REPLACED_AFTER
    });
    let larger_current = larger_current || protect_own(&seen, &all);
    if !larger_current {
        for (target, &resource) in GUIDE_TARGETS.iter().zip(&seen.slots) {
            target.store(resource, Relaxed);
        }
    }
    #[cfg(feature = "monitors")]
    crate::rr::layoutwatch::bound(seen.frame, seen.size, seen.slots, seen.vectors, seen.depth, larger_current);
    keep(&mut all, seen);
}

fn area(size: [u32; 2]) -> u64 {
    u64::from(size[0]) * u64::from(size[1])
}

fn keep(all: &mut Vec<Seen>, seen: Seen) {
    if let Some(at) = all
        .iter()
        .position(|s| s.size == seen.size && s.vectors == seen.vectors && s.depth == seen.depth)
    {
        all[at] = seen;
        return;
    }
    if all.len() >= KEPT
        && let Some((at, evicted)) = all.iter().enumerate().min_by_key(|(_, s)| (s.frame, area(s.size)))
    {
        if evicted.frame == seen.frame && area(evicted.size) > area(seen.size) {
            return;
        }
        all.swap_remove(at);
    }
    all.push(seen);
}

/// Forgets the G-buffer seen: at the title's frame reset and when its upscaler context goes, the
/// targets are made again (a stale one kept ray reconstruction off).
pub(crate) fn clear() {
    let mut seen = SEEN.lock().unwrap_or_else(|e| e.into_inner());
    OWN_AT.store(0, Relaxed);
    for target in &GUIDE_TARGETS {
        target.store(0, Relaxed);
    }
    seen.clear();
}

fn pairs(seen: (usize, usize), dispatch: (usize, usize)) -> bool {
    let one = |seen: usize, named: usize| {
        seen != 0 && (seen == named || crate::resource::same_backing(seen as This, named as This))
    };
    one(seen.0, dispatch.0) && one(seen.1, dispatch.1)
}

#[derive(Clone, Copy)]
struct Sighting {
    frame: u64,
    size: [u32; 2],
    own: bool,
    /// Bound since the upscaling before.
    since: bool,
}

fn pick(seen: &[Sighting], now: u64, render: [u32; 2]) -> Result<usize, &'static str> {
    let fresh = |s: &Sighting| usable(s.frame, now, s.size, render).is_ok();
    let best = seen
        .iter()
        .enumerate()
        .filter(|(_, s)| s.own && fresh(s))
        .min_by_key(|(_, s)| (now.saturating_sub(s.frame), u64::from(s.size[0]) * u64::from(s.size[1])));
    if let Some((at, _)) = best {
        return Ok(at);
    }
    if seen.is_empty() {
        return Err("no G-buffer bound yet");
    }
    if let Some(s) = seen.iter().filter(|s| s.own).max_by_key(|s| s.frame) {
        return usable(s.frame, now, s.size, render).and(Err("no G-buffer bound in the last frames"));
    }
    seen.iter()
        .enumerate()
        .filter(|(_, s)| fresh(s))
        .min_by_key(|(_, s)| (now.saturating_sub(s.frame), std::cmp::Reverse(area(s.size))))
        .map(|(at, _)| at)
        .ok_or("no G-buffer pass wrote the dispatch's motion vectors and depth")
}

/// The dispatch's own pass where [`pick`] found it too old by the count: the newest bound since the upscaling before, else, on a
/// frame that goes on from the last (no `reset`), one [`OWN_FRAMES`] old. Never a pass that is not its own.
fn late(seen: &[Sighting], now: u64, render: [u32; 2], reset: bool) -> Option<usize> {
    let most = |s: &Sighting| {
        if s.since {
            SINCE_FRAMES
        } else if reset {
            FRESH_FRAMES
        } else {
            OWN_FRAMES
        }
    };
    seen.iter()
        .enumerate()
        .filter(|(_, s)| s.own && now.saturating_sub(s.frame) <= most(s) && s.size[0] >= render[0] && s.size[1] >= render[1])
        .max_by_key(|(_, s)| (s.since, s.frame))
        .map(|(at, _)| at)
}

static GUIDE_TARGETS: [AtomicUsize; 3] = [const { AtomicUsize::new(0) }; 3];

// C3HUNT. A larger auxiliary view can bind before the scene's final barrier.
// Only trust the actual vectors/depth match from the most recent lookup.
// All changes to the stamp and target triple are under SEEN.
static OWN_AT: AtomicU64 = AtomicU64::new(0);
#[cfg(feature = "monitors")]
pub(crate) static OWN_RETAINED: AtomicU64 = AtomicU64::new(0);

fn other_view(incoming: &Seen, own: &Seen, at: u64) -> bool {
    at != 0 && incoming.frame.saturating_sub(at) <= OWN_FRAMES
        && incoming.frame.saturating_sub(own.frame) <= OWN_FRAMES
        && incoming.slots != own.slots
        && (incoming.vectors, incoming.depth) != (own.vectors, own.depth)
}

fn protect_own(incoming: &Seen, all: &[Seen]) -> bool {
    let at = OWN_AT.load(Relaxed);
    if at == 0 { return false; }
    let current = protected();
    if incoming.slots == current { return false; }
    #[cfg(feature = "monitors")]
    let enabled = crate::trial::on(crate::trial::Name::RrOwn, true);
    #[cfg(not(feature = "monitors"))]
    let enabled = true;
    if enabled && all.iter().any(|s| s.slots == current && other_view(incoming, s, at)) {
        #[cfg(feature = "monitors")]
        OWN_RETAINED.fetch_add(1, Relaxed);
        return true;
    }
    OWN_AT.store(0, Relaxed);
    false
}

pub(crate) fn protected() -> [usize; 3] {
    GUIDE_TARGETS.each_ref().map(|t| t.load(Relaxed))
}

/// Whether the guides are read from title texture `resource` (one bound in a guide slot of the
/// G-buffer kept, while binds are watched): its contents are kept past the title's own last use
/// (`crate::barriers`).
pub(crate) fn guides_read(resource: usize) -> bool {
    watching() && resource != 0 && GUIDE_TARGETS.iter().any(|target| target.load(Relaxed) == resource)
}

/// Frames the largest G-buffer seen is kept over smaller ones ([`targets_bound`]).
const REPLACED_AFTER: u64 = 2;

/// The G-buffer targets the guides come from.
pub(crate) struct Guides {
    /// Title resources: albedo, normals with smoothness, specular.
    pub targets: [This; 3],
    /// The albedo target was bound sRGB (read through an sRGB view).
    pub albedo_srgb: bool,
    /// The pass wrote the dispatch's own motion vectors and depth; else the freshest, largest
    /// pass was taken.
    pub own: bool,
    /// C3LIGHT: too old by the count of frames, and its own all the same ([`late`]).
    pub late: bool,
    #[cfg(feature = "monitors")]
    pub before_pick: [usize; 3],
    #[cfg(feature = "monitors")]
    pub bound: (u64, [u32; 2], usize, usize),
}

/// The guides for a `render`-sized scene; why not if there are none.
pub(crate) fn guides(render: [u32; 2], vectors: usize, depth: usize, reset: bool) -> Result<Guides, &'static str> {
    let mark = LOOKUPS.fetch_add(1, Relaxed);
    let all = SEEN.lock().unwrap_or_else(|e| e.into_inner());
    let sightings: Vec<Sighting> = all
        .iter()
        .map(|s| Sighting {
            frame: s.frame,
            size: s.size,
            own: pairs((s.vectors, s.depth), (vectors, depth)),
            since: s.mark >= mark,
        })
        .collect();
    let now = crate::frame::current();
    let (at, late) = match pick(&sightings, now, render) {
        Ok(at) => (at, false),
        Err(why) => match late(&sightings, now, render, reset).filter(|_| late_guides()) {
            Some(at) => (at, true),
            None => {
                missed(&sightings, now, reset, why);
                return Err(why);
            }
        },
    };
    let seen = &all[at];
    let targets = seen.slots.map(|s| s as This);
    if targets.iter().any(|&t| !crate::resource::is_resource(t)) {
        return Err("a G-buffer target of a guide is gone");
    }
    #[cfg(feature = "monitors")]
    let before_pick = protected();
    OWN_AT.store(if sightings[at].own { now } else { 0 }, Relaxed);
    for (target, &resource) in GUIDE_TARGETS.iter().zip(&seen.slots) {
        target.store(resource, Relaxed);
    }
    Ok(Guides {
        targets,
        #[cfg(feature = "monitors")]
        before_pick,
        #[cfg(feature = "monitors")]
        bound: (seen.frame, seen.size, seen.vectors, seen.depth),
        albedo_srgb: seen.albedo_srgb,
        own: sightings[at].own,
        late,
    })
}

/// C3LIGHT: a dispatch without a G-buffer: how old its own newest pass is. (The first 16, then at each doubling.)
fn missed(seen: &[Sighting], now: u64, reset: bool, why: &str) {
    static MISSED: AtomicU64 = AtomicU64::new(0);
    let missed = MISSED.fetch_add(1, Relaxed) + 1;
    if missed <= 16 || missed.is_power_of_two() {
        let own = seen.iter().filter(|s| s.own).max_by_key(|s| s.frame);
        let (age, since) = (own.map(|s| now.saturating_sub(s.frame)), own.is_some_and(|s| s.since));
        tracing::info!(?age, since, reset, passes = seen.len(), why, missed, "DLSS Ray Reconstruction: no G-buffer for a dispatch");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_larger_view_cannot_replace_recent_dispatch_guides() {
        let own = pass(4201, [2864, 1200], 10);
        let mut other = pass(4201, [2880, 1216], 20);
        assert!(other_view(&other, &own, 4200));
        assert!(!other_view(&other, &own, 0));
        assert!(!other_view(&other, &own, 4198));
        other.frame += 3;
        assert!(!other_view(&other, &own, 4204));
        other.frame = 4201;
        other.vectors = own.vectors;
        other.depth = own.depth;
        assert!(!other_view(&other, &own, 4201));
    }

    #[test]
    fn every_guide_must_cover_both_render_dimensions() {
        let render = [2560, 1440];
        let full = Some([2560, 1440]);
        assert!(guides_cover([full; 3], render));
        assert!(!guides_cover([full, Some([2559, 1440]), full], render));
        assert!(!guides_cover([full, full, Some([2560, 1439])], render));
        assert!(!guides_cover([full, full, None], render));
    }

    #[test]
    fn the_gbuffer_is_recognised() {
        let mut f = [29, 28, 28, 28, 34, 28, 0, 0, 45];
        assert!(is_gbuffer(&f));
        f[0] = 28;
        assert!(is_gbuffer(&f));
        // Without depth, a seventh target, RG16F last, the decals' six
        // RGBA8, the lit scene's targets: not it.
        assert!(!is_gbuffer(&[29, 28, 28, 28, 34, 28, 0, 0, 0]));
        assert!(!is_gbuffer(&[29, 28, 28, 28, 34, 28, 28, 0, 45]));
        assert!(!is_gbuffer(&[28, 28, 28, 28, 28, 34, 0, 0, 45]));
        assert!(!is_gbuffer(&[29, 28, 28, 28, 28, 28, 0, 0, 45]));
        assert!(!is_gbuffer(&[10, 42, 0, 0, 0, 0, 0, 0, 45]));
    }

    #[test]
    fn a_gbuffer_guides_while_fresh_and_large_enough() {
        assert!(usable(100, 100, [1707, 960], [1707, 960]).is_ok());
        assert!(usable(100, 100 + FRESH_FRAMES, [2560, 1440], [1707, 960]).is_ok());
        assert!(usable(100, 101 + FRESH_FRAMES, [2560, 1440], [1707, 960]).is_err());
        assert!(usable(100, 100, [1280, 720], [1707, 960]).is_err());
    }

    #[test]
    fn a_pass_pairs_only_by_the_dispatchs_vectors_and_depth() {
        assert!(pairs((0x40, 0x80), (0x40, 0x80)));
        assert!(!pairs((0x40, 0x81), (0x40, 0x80)));
        assert!(!pairs((0x41, 0x80), (0x40, 0x80)));
        assert!(!pairs((0x41, 0x81), (0x40, 0x80)));
        assert!(!pairs((0, 0x80), (0, 0x80)));
    }

    #[test]
    fn an_own_pass_beats_a_newer_or_larger_pass_that_is_not_own() {
        let render = [1707, 960];
        let at = |frame, size, own| Sighting { frame, size, own, since: false };
        assert_eq!(pick(&[at(100, [2560, 1440], false), at(100, [1707, 960], true)], 100, render), Ok(1));
        assert_eq!(pick(&[at(100, [3840, 2160], false), at(100, [2560, 1440], true)], 100, render), Ok(1));
        assert_eq!(pick(&[at(99, [2560, 1440], true), at(100, [2560, 1440], false)], 100, render), Ok(0));
        assert_eq!(pick(&[at(100, [2560, 1440], false), at(99, [1707, 960], true), at(100, [512, 512], false)], 100, render), Ok(1));
    }

    #[test]
    fn without_any_own_pass_the_freshest_largest_fitting_pass_is_taken() {
        let render = [1707, 960];
        let at = |frame, size, own| Sighting { frame, size, own, since: false };
        let probe = at(100, [512, 512], false);
        let mirror = at(100, [1707, 960], false);
        let resolve = at(100, [2560, 1440], false);
        let last = at(99, [3840, 2160], false);
        assert_eq!(pick(&[probe, mirror, resolve, last], 100, render), Ok(2));
        assert_eq!(pick(&[probe, last], 100, render), Ok(1));
        assert!(pick(&[probe], 100, render).is_err());
        assert!(pick(&[at(98, [2560, 1440], false)], 100, render).is_err());
        assert!(pick(&[resolve, at(98, [2560, 1440], true)], 100, render).is_err());
        assert!(pick(&[resolve, at(100, [1280, 720], true)], 100, render).is_err());
    }

    #[test]
    fn a_dispatch_takes_only_a_fresh_pass_of_its_own_vectors_and_depth() {
        let render = [1707, 960];
        let at = |frame, size, own| Sighting { frame, size, own, since: false };
        let mirror = at(100, [2560, 1440], false);
        let scene = at(100, [2560, 1440], true);
        let probe = at(100, [512, 512], false);
        assert_eq!(pick(&[mirror, scene, probe], 100, render), Ok(1));
        assert!(pick(&[], 100, render).is_err());
        assert_eq!(pick(&[at(99, [2560, 1440], true), at(100, [1707, 960], true)], 100, render), Ok(1));
        assert_eq!(pick(&[at(100, [2560, 1440], true), at(100, [1707, 960], true)], 100, render), Ok(1));
        assert_eq!(pick(&[at(100 - FRESH_FRAMES, [1707, 960], true)], 100, render), Ok(0));
        assert!(pick(&[at(99 - FRESH_FRAMES, [1707, 960], true)], 100, render).is_err());
        assert!(pick(&[at(100, [1280, 720], true)], 100, render).is_err());
    }

    /// c3light12: the count went on by two between a frame's G-buffer and its upscaling.
    #[test]
    fn c3light_a_pass_counted_too_early_is_still_its_dispatchs_own() {
        let render = [2288, 960];
        let at = |frame, size, own, since| Sighting { frame, size, own, since };
        assert_eq!(late(&[at(98, render, true, false)], 100, render, false), Some(0));
        assert_eq!(late(&[at(97, render, true, false)], 100, render, false), None);
        // Bound since the last upscaling it is this one's however far the count went, also at a cut.
        assert_eq!(late(&[at(95, render, true, true)], 100, render, true), Some(0));
        assert_eq!(late(&[at(98, render, true, false)], 100, render, true), None);
        assert_eq!(late(&[at(98, render, true, false), at(97, render, true, true)], 100, render, false), Some(1));
        assert_eq!(late(&[at(98, render, false, true), at(98, [1144, 480], true, true)], 100, render, false), None);
    }

    fn pass(frame: u64, size: [u32; 2], vectors: usize) -> Seen {
        Seen { slots: [vectors + 1, vectors + 2, vectors + 3], albedo_srgb: true, size, frame, vectors, depth: vectors + 4, mark: 0 }
    }

    #[test]
    fn smaller_passes_of_the_same_frame_never_evict_the_scenes_gbuffer() {
        let mut all = Vec::new();
        keep(&mut all, pass(100, [2560, 1440], 0x1000));
        for probe in 0..2 * KEPT {
            keep(&mut all, pass(100, [512 + 64 * probe as u32, 512], 0x2000 + 0x10 * probe));
        }
        assert_eq!(all.len(), KEPT);
        assert!(all.iter().any(|s| s.vectors == 0x1000 && s.size == [2560, 1440]));
        assert!(!all.iter().any(|s| s.vectors == 0x2000));

        keep(&mut all, pass(100, [64, 64], 0x4000));
        assert!(!all.iter().any(|s| s.vectors == 0x4000));
        assert!(all.iter().any(|s| s.vectors == 0x1000));

        keep(&mut all, pass(100, [2560, 1440], 0x1000));
        assert_eq!(all.len(), KEPT);
        assert_eq!(all.iter().filter(|s| s.vectors == 0x1000).count(), 1);
    }

    #[test]
    fn a_newer_frame_evicts_the_oldest_then_the_smallest_pass() {
        let mut all = Vec::new();
        keep(&mut all, pass(99, [2560, 1440], 0x1000));
        for probe in 1..KEPT {
            keep(&mut all, pass(100, [512, 512], 0x2000 + 0x10 * probe));
        }
        keep(&mut all, pass(101, [256, 256], 0x3000));
        assert!(!all.iter().any(|s| s.vectors == 0x1000));
        assert!(all.iter().any(|s| s.vectors == 0x3000));

        let mut all = Vec::new();
        for probe in 0..KEPT {
            keep(&mut all, pass(100, [256 + 64 * probe as u32, 256], 0x2000 + 0x10 * probe));
        }
        keep(&mut all, pass(100, [2560, 1440], 0x1000));
        assert!(all.iter().any(|s| s.vectors == 0x1000));
        assert!(!all.iter().any(|s| s.vectors == 0x2000));
        assert_eq!(all.len(), KEPT);
    }
}
