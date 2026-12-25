//! CGBJ C3RR (docs/topics/ray-reconstruction.md): the reflections' hit distance for DLSS Ray
//! Reconstruction (`DLSSD.SpecularHitDistance`): how far each reflected ray went, by which it moves
//! a reflection with its own depth instead of the surface's.
//!
//! The title keeps it for a moment only: when its reflections' temporal resolve
//! (`CS_TemporalResolve2_Opaque_FrameStatistics`, [`RESOLVE`]) runs, the view 16 dwords into its
//! second root table is an RGBA16F texture whose active region holds the signed distance in metres
//! in red, written by `CS_SpatialFilter`; its memory is used again later in the frame. At the
//! console's half size reflections the region is the texture's first quarter. [`snapshot`] copies
//! that region into a texture of ours at the resolve's dispatch. The copy and the decode that
//! reads it ([`taken`]) run on the one direct queue in the title's order, so each frame's decode
//! reads its own frame's copy although the next frame may be recorded by then.
//!
//! Ported from larp-more-better's `rrhit.rs` (GPL-3.0-or-later; its own source:
//! rickestrickster/larp v1.3.0-rr-release, `dlssrr.rs` `snapshot_hit_distance`). Left
//! out: the camera they read from the resolve's constants, which is the frame before's
//! (docs/topics/ray-reconstruction.md "What it is given").

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
use std::sync::{Mutex, OnceLock};

use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::Common::*;

use crate::host::HostList;
use crate::object::This;

/// The program whose dispatch the distance is taken at.
pub(crate) const RESOLVE: &str = "71883e40620a567a";
/// In its root tables, the table and the dwords into it: the view of the distance, and of the
/// constants that begin with the reflections' width and height (`f32`).
pub(crate) const VIEW: (usize, u64) = (1, 16);
pub(crate) const SIZE_CONSTANTS: (usize, u64) = (0, 1032);
/// Our copy's state between lists.
const REST: D3D12_RESOURCE_STATES = D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE;
/// Frames between a copy and the decode that may take it: the recording threads read the frame's
/// number at different times, and a menu or a load has no resolve.
const FRESH_FRAMES: u64 = 2;

/// Our copy, and the frame it was last recorded in.
struct Taken {
    texture: ID3D12Resource,
    size: [u32; 2],
    frame: u64,
}
// SAFETY: D3D12 objects are free-threaded.
unsafe impl Send for Taken {}

static TAKEN: Mutex<Option<Taken>> = Mutex::new(None);

/// What came of the resolves seen since the last telling ([`counted`]).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Got {
    /// Copied, the region named by the resolve's constants; the same by the size named last (the
    /// constants could not be read), or as the title's quality has it where none was named yet.
    Named,
    Assumed,
    /// No such view in the table, no texture of that kind, a layout no copy reads, or no copy.
    NoView,
    NoTexture,
    Layout,
    NotMade,
}
const GOTS: usize = 6;
static COUNTS: [AtomicU64; GOTS] = [const { AtomicU64::new(0) }; GOTS];

fn count(got: Got) {
    COUNTS[got as usize].fetch_add(1, Relaxed);
}

/// The counts since the last call, in [`Got`]'s order.
pub(crate) fn counted() -> [u64; GOTS] {
    COUNTS.each_ref().map(|c| c.swap(0, Relaxed))
}

/// `LARP_RR_HIT_DISTANCE=0`: Ray Reconstruction runs without it.
pub(crate) fn wanted() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var("LARP_RR_HIT_DISTANCE").map_or(true, |v| !matches!(v.trim(), "0" | "off")))
}

/// Whether the title's reflections are drawn at the render's own size: at global illumination
/// quality `ultra` only, else at half ([`crate::rr::reflections_full`]).
pub(crate) static FULL: AtomicBool = AtomicBool::new(false);
/// CGBJ C3RAW: they are at any quality, as raw reflections ask for it (`crate::rrraw`).
pub(crate) static FULL_RAW: AtomicBool = AtomicBool::new(false);

pub(crate) fn full() -> bool {
    FULL.load(Relaxed) || FULL_RAW.load(Relaxed)
}

/// The region of a texture of `source` pixels that holds this frame's distances: the size the
/// resolve's constants name (`named`), if it lies in the texture; without readable constants (they
/// lie in a buffer the GPU owns) the one named `last`, else `render`'s if `full`, else half of it.
fn region(source: [u32; 2], named: Option<[f32; 2]>, last: Option<[u32; 2]>, render: [u32; 2], full: bool) -> Option<[u32; 2]> {
    let within = |[w, h]: [u32; 2]| (w >= 1 && h >= 1 && w <= source[0] && h <= source[1]).then_some([w, h]);
    match named {
        Some(size) if size.iter().all(|v| v.is_finite() && *v >= 1.0 && *v < 16384.0) => within(size.map(|v| v.round() as u32)),
        Some(_) => None,
        None => within(last.unwrap_or(if full { render } else { render.map(|v| v.div_ceil(2)) })),
    }
}

/// The bytes of the title's constants at `address` as words, if the CPU has them.
fn words<const N: usize>(address: u64, size: u32) -> Option<[u32; N]> {
    let bytes = N * 4;
    if address == 0 || (size as usize) < bytes || crate::regions::touches_taken(address as usize, bytes) {
        return None;
    }
    let mut out = [0u32; N];
    // SAFETY: the array's own bytes; every value of a `u32` is one.
    let raw = unsafe { std::slice::from_raw_parts_mut(out.as_mut_ptr().cast::<u8>(), bytes) };
    crate::host::read_into(address as *const u8, raw).then_some(out)
}

/// The region's size the last readable constants named.
static LAST_SIZE: Mutex<Option<[u32; 2]>> = Mutex::new(None);

/// The resolve is about to be dispatched on `list`: `source` is the title texture its view of the
/// distance names (0: none found), `size` the constants that begin with the reflections' size.
pub(crate) fn snapshot(list: &HostList, source: usize, size: Option<(u64, u32)>) {
    if source == 0 {
        return count(Got::NoView);
    }
    let Some((copy, _)) = crate::resource::host_side(source as This) else {
        return count(Got::NoTexture);
    };
    // SAFETY: a live texture's description.
    let desc = unsafe { copy.texture.GetDesc() };
    let plain = desc.Dimension == D3D12_RESOURCE_DIMENSION_TEXTURE2D
        && desc.DepthOrArraySize == 1
        && desc.SampleDesc.Count == 1
        && matches!(desc.Format, DXGI_FORMAT_R16G16B16A16_FLOAT | DXGI_FORMAT_R16G16B16A16_TYPELESS);
    if !plain {
        return count(Got::NoTexture);
    }
    // The resolve's shader reads the texture now, and what the host has for a layout shaders read
    // a texture in holds a copy's read as well (`crate::barriers` `side`), but the direct queue's
    // SHADER_RESOURCE, which the title may name.
    if let Some(layout) = list.stated_here(&copy)
        && crate::barriers::layout_holds(layout) & 0x800 == 0
    {
        return count(Got::Layout);
    }
    let named = size.and_then(|(address, size)| words::<2>(address, size)).map(|w| w.map(f32::from_bits));
    let from = [desc.Width as u32, desc.Height];
    let mut last = LAST_SIZE.lock().unwrap_or_else(|e| e.into_inner());
    let Some(active) = region(from, named, *last, crate::dlss::render_told(), full()) else {
        return count(Got::NoTexture);
    };
    if named.is_some() {
        *last = Some(active);
    }
    drop(last);
    let Some(ours) = ours(active) else {
        return count(Got::NotMade);
    };
    let at = |texture: &ID3D12Resource| D3D12_TEXTURE_COPY_LOCATION {
        // SAFETY: a borrowed pointer the location never releases.
        pResource: unsafe { std::mem::transmute_copy(texture) },
        Type: D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX,
        Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 { SubresourceIndex: 0 },
    };
    let part = D3D12_BOX { left: 0, top: 0, front: 0, right: active[0], bottom: active[1], back: 1 };
    // (The title's own barrier may have been narrowed to compute at an earlier dispatch of its
    // chain, `crate::barriers::chain`: the copy waits for the compute work itself.)
    crate::barriers::compute_to_copy(list);
    // SAFETY: an open list; both textures live and held by the list; ours goes from its state of
    // rest to the copy's and back.
    unsafe {
        list.list.ResourceBarrier(&[crate::host::transition(&ours, REST, D3D12_RESOURCE_STATE_COPY_DEST)]);
        list.list.CopyTextureRegion(&at(&ours), 0, 0, 0, &at(&copy.texture), Some(&part));
        list.list.ResourceBarrier(&[crate::host::transition(&ours, D3D12_RESOURCE_STATE_COPY_DEST, REST)]);
    }
    list.keep(&ours);
    list.hold(Box::new(copy));
    count(if named.is_some() { Got::Named } else { Got::Assumed });
    static SAID: OnceLock<()> = OnceLock::new();
    SAID.get_or_init(|| {
        tracing::info!(
            region = format_args!("{}x{}", active[0], active[1]),
            texture = format_args!("{}x{} format {}", from[0], from[1], desc.Format.0),
            named = named.is_some(),
            constants = ?size.map(|(address, size)| (size, crate::regions::touches_taken(address as usize, 8))),
            "DLSS Ray Reconstruction: the reflections' hit distance is taken at their temporal resolve"
        );
    });
}

/// Our texture for a region of `size`: the one there is, else a new one (a list that still copies
/// into the old one, or reads it, holds it).
fn ours(size: [u32; 2]) -> Option<ID3D12Resource> {
    let frame = crate::frame::current();
    let mut taken = TAKEN.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(t) = taken.as_mut()
        && t.size == size
    {
        t.frame = t.frame.max(frame);
        return Some(t.texture.clone());
    }
    let device = &crate::host::host()?.device;
    let desc = D3D12_RESOURCE_DESC {
        Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE2D,
        Width: u64::from(size[0]),
        Height: size[1],
        DepthOrArraySize: 1,
        MipLevels: 1,
        Format: DXGI_FORMAT_R16G16B16A16_FLOAT,
        SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
        ..Default::default()
    };
    let heap = D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_DEFAULT, ..Default::default() };
    let mut made: Option<ID3D12Resource> = None;
    // SAFETY: plain creation into our own out value.
    unsafe { device.CreateCommittedResource(&heap, D3D12_HEAP_FLAG_NONE, &desc, REST, None, &mut made) }.ok()?;
    let texture = made?;
    crate::hostmem::committed(crate::hostmem::Pool::Reconstruction, &heap, &texture);
    let old = taken.replace(Taken { texture: texture.clone(), size, frame });
    drop(taken);
    drop(old);
    Some(texture)
}

/// Our copy for the decode of the frame being recorded: its texture (RGBA16F, the distance in red)
/// and size, if a resolve ran in the last frames.
pub(crate) fn taken() -> Option<Snapshot> {
    if !wanted() {
        return None;
    }
    let now = crate::frame::current();
    let taken = TAKEN.lock().unwrap_or_else(|e| e.into_inner());
    taken
        .as_ref()
        .filter(|t| t.frame.abs_diff(now) <= FRESH_FRAMES)
        .map(|t| Snapshot { texture: t.texture.clone(), size: t.size, format: DXGI_FORMAT_R16G16B16A16_FLOAT })
}

pub(crate) struct Snapshot {
    pub(crate) texture: ID3D12Resource,
    pub(crate) size: [u32; 2],
    pub(crate) format: DXGI_FORMAT,
}

/// The upscaler's context went: our texture goes.
pub(crate) fn clear() {
    let old = TAKEN.lock().unwrap_or_else(|e| e.into_inner()).take();
    drop(old);
    *LAST_SIZE.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_region_is_the_named_size_or_as_the_quality_has_it() {
        let region = |source, named, last, render| super::region(source, named, last, render, false);
        let half = [1152, 480];
        // Named by the constants, as long as the texture holds it.
        assert_eq!(region([2304, 960], Some([1152.0, 480.0]), None, [2304, 960]), Some(half));
        assert_eq!(region([2304, 960], Some([2304.0, 960.0]), Some(half), [2304, 960]), Some([2304, 960]));
        assert_eq!(region([1152, 480], Some([2304.0, 960.0]), None, [2304, 960]), None);
        assert_eq!(region([2304, 960], Some([f32::NAN, 480.0]), None, [2304, 960]), None);
        assert_eq!(region([2304, 960], Some([0.0, 480.0]), None, [2304, 960]), None);
        // Not readable: the size named last, else the console's half.
        assert_eq!(region([2304, 960], None, Some([2304, 960]), [2304, 960]), Some([2304, 960]));
        assert_eq!(region([2304, 960], None, None, [2304, 960]), Some(half));
        assert_eq!(region([2304, 960], None, None, [0, 0]), None);
        assert_eq!(super::region([2304, 960], None, None, [2304, 960], true), Some([2304, 960]));
        assert_eq!(super::region([2304, 960], Some([1152.0, 480.0]), None, [2304, 960], true), Some(half));
    }
}
