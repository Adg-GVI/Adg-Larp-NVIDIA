//! Host textures for the textures the title places, cut from heaps that
//! stay.
//!
//! A committed texture is an allocation of the graphics kernel's on
//! Microsoft's runtime, and the title places textures by the thousand a
//! second while it streams: a capture of a drive had 171,774 of them in
//! 150 s at 0.31 ms each on the title's render thread, 72% of the time of
//! its long frames. A texture placed in a heap that
//! is there already asks the kernel for nothing.
//!
//! The heaps and their pieces are D3D12 Memory Allocator's (`d3d12ma/`,
//! built by `build.rs`), behind the functions here: heaps of [`BLOCK`]
//! bytes in two pools of the layer's, by what they may hold
//! (`d3d12ma/shim.cpp` has why the pools are the layer's and their heaps of
//! one size), and a piece taken back when the host destroys the texture
//! placed in it (the piece is the texture's private data).
//!
//! Whether a heap may be made for a texture is the budget's word
//! (`crate::cardmem::may_grow`): while the card's use with one more heap is
//! at or under the target, it may; from there a texture takes free space of
//! the heaps there are, which `crate::mips` holds free by dropping kept
//! textures. A texture that finds no room there has a heap made all the
//! same, counted: it is one the title shows. A texture larger than a heap
//! has a heap of its own, counted.
//!
//! A texture that takes 128 KiB or less at the default 64 KiB is placed
//! on 4 KiB instead where the host allows it and it then takes less
//! (`d3d12ma/shim.cpp` `on_4k`): the title streams tens of thousands of
//! textures smaller than 64 KiB, and at the default each takes that. They
//! have heaps of their own, so that their coming and going leaves the
//! larger textures' heaps whole spaces.
//! Counted with the budget's line (`crate::cardmem`).
//!
//! CGBJ C3DROPIT, the cut `tex` (docs/topics/dropit-ports.md "Third: long frames while the city
//! streams in"; after LarpCeption f23fa82, from NoxVI, `LARP_TEXHEAP_FAST`, GPL-3.0): the device's
//! sizes of a description are kept per thread ([`sizes_of`]), and the budget is asked only where
//! the heaps there are have no room. A texture lands where it would without it.
//!
//! The layer lets a texture go only once the submissions that name
//! it have finished, so a piece is not taken again while the card may use
//! it. A piece holds what the texture before it held: the levels a
//! placement shows are uploaded before they are read
//! (`crate::texevents`).

use std::cell::{Cell, RefCell};
use std::ffi::c_void;
use std::sync::OnceLock;

use windows::Win32::Graphics::Direct3D12::{
    D3D12_RESOURCE_ALLOCATION_INFO, D3D12_RESOURCE_DESC, D3D12_RESOURCE_STATES, ID3D12Device, ID3D12Resource,
};
use windows::Win32::Graphics::Dxgi::{CreateDXGIFactory2, DXGI_CREATE_FACTORY_FLAGS, IDXGIAdapter, IDXGIFactory4};
use windows::core::{HRESULT, Interface};

unsafe extern "C" {
    fn larp_d3d12ma_create(device: *mut c_void, adapter: *mut c_void, block: u64, heaps: *mut *mut c_void) -> HRESULT;
    fn larp_d3d12ma_texture(
        heaps: *mut c_void,
        device: *mut c_void,
        desc: *const D3D12_RESOURCE_DESC,
        state: i32,
        grow: i32,
        texture: *mut *mut c_void,
        bytes: *mut u64,
        how: *mut u32,
        saved: *mut u64,
    ) -> HRESULT;
    fn larp_d3d12ma_sizes(device: *mut c_void, desc: *const D3D12_RESOURCE_DESC, sizes: *mut Sizes) -> HRESULT;
    fn larp_d3d12ma_texture_sized(
        heaps: *mut c_void,
        device: *mut c_void,
        desc: *const D3D12_RESOURCE_DESC,
        state: i32,
        sizes: *const Sizes,
        late: extern "C" fn(u64) -> i32,
        texture: *mut *mut c_void,
        bytes: *mut u64,
        how: *mut u32,
        saved: *mut u64,
    ) -> HRESULT;
    fn larp_d3d12ma_bytes(heaps: *mut c_void, all: *mut u64, taken: *mut u64);
    fn larp_d3d12ma_blocks(heaps: *mut c_void, count: *mut u64, bytes: *mut u64);
}

/// The size of a heap of the pools': textures of up to this are cut from
/// such heaps (the allocator's own default size for its heaps).
pub(crate) const BLOCK: u64 = 64 << 20;

/// The allocator and its pools (the shim's `Heaps`), kept for the run.
struct Allocator(*mut c_void);
// SAFETY: D3D12 Memory Allocator's allocator is made for use from any
// thread (its own locks).
unsafe impl Send for Allocator {}
// SAFETY: as above.
unsafe impl Sync for Allocator {}

static ALLOCATOR: OnceLock<Option<Allocator>> = OnceLock::new();

fn allocator(host: &crate::host::Host) -> Option<&'static Allocator> {
    ALLOCATOR
        .get_or_init(|| {
            // SAFETY: plain queries and object creation; the allocator
            // holds the device and the adapter it is given.
            let made = unsafe {
                (|| -> windows::core::Result<Allocator> {
                    let adapter: IDXGIAdapter = CreateDXGIFactory2::<IDXGIFactory4>(DXGI_CREATE_FACTORY_FLAGS(0))?
                        .EnumAdapterByLuid(host.device.GetAdapterLuid())?;
                    let mut allocator = std::ptr::null_mut();
                    larp_d3d12ma_create(host.device.as_raw(), adapter.as_raw(), BLOCK, &mut allocator).ok()?;
                    Ok(Allocator(allocator))
                })()
            };
            match made {
                Ok(allocator) => {
                    tracing::info!(
                        "placed textures: host textures cut from D3D12 Memory Allocator's heaps of {} MB in the \
                         layer's pools, a heap made while the card's budget allows",
                        BLOCK >> 20
                    );
                    Some(allocator)
                }
                Err(e) => {
                    tracing::error!(error = %e, "placed textures: no allocator for their host textures: none is made");
                    None
                }
            }
        })
        .as_ref()
}

/// The device's sizes of a description: at the default alignment, and on 4 KiB where it may be
/// placed so (`d3d12ma/shim.cpp` `Sizes`).
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Sizes {
    whole: D3D12_RESOURCE_ALLOCATION_INFO,
    small: D3D12_RESOURCE_ALLOCATION_INFO,
    has_small: i32,
}

impl Sizes {
    /// What a texture of them takes, where it is placed as they say.
    fn bytes(&self) -> u64 {
        if self.has_small != 0 { self.small.SizeInBytes } else { self.whole.SizeInBytes }
    }
}

/// Descriptions a thread keeps the sizes of.
const KEPT_SIZES: usize = 128;

thread_local! {
    /// The last description's sizes by the description's hash; made at a thread's first.
    static SIZES: RefCell<Vec<Option<(D3D12_RESOURCE_DESC, Sizes)>>> = const { RefCell::new(Vec::new()) };
    /// The description [`bytes_for`] was last asked of, until a texture of it is made ([`counted`]).
    static ESTIMATED: Cell<Option<D3D12_RESOURCE_DESC>> = const { Cell::new(None) };
    /// What [`placed_bytes`] says.
    static PLACED: Cell<Option<u64>> = const { Cell::new(None) };
}

/// The place of `d`'s sizes among the kept.
fn size_place(d: &D3D12_RESOURCE_DESC) -> usize {
    let fields = [
        d.Dimension.0 as u64,
        d.Alignment,
        d.Width,
        u64::from(d.Height),
        u64::from(d.DepthOrArraySize),
        u64::from(d.MipLevels),
        d.Format.0 as u64,
        u64::from(d.SampleDesc.Count),
        u64::from(d.SampleDesc.Quality),
        d.Layout.0 as u64,
        d.Flags.0 as u64,
    ];
    let hash = fields.iter().fold(0xcbf2_9ce4_8422_2325u64, |h, v| (h ^ v).wrapping_mul(0x100_0000_01b3));
    (hash ^ (hash >> 32)) as usize % KEPT_SIZES
}

/// The device's sizes of `desc`, from this thread's memory if it asked for them before. They depend
/// on the description alone. `None`: the device takes no such description (not kept). `count`: in the
/// line's `sizes` ([`counted`]).
fn sizes_of(device: &ID3D12Device, desc: &D3D12_RESOURCE_DESC, count: bool) -> Option<Sizes> {
    let add = |n: crate::texcut::N, by: u64| if count { crate::texcut::add(n, by) };
    use crate::texcut::N;
    SIZES.with_borrow_mut(|kept| {
        if kept.is_empty() {
            kept.resize(KEPT_SIZES, None);
        }
        let place = &mut kept[size_place(desc)];
        add(N::SizesWanted, 1);
        if let Some((_, sizes)) = place.as_ref().filter(|(d, _)| d == desc) {
            add(N::SizesKept, 1);
            return Some(*sizes);
        }
        add(N::SizesAsked, 1);
        let mut sizes = Sizes::default();
        // SAFETY: a live device, a whole description, sizes of ours to write to.
        unsafe { larp_d3d12ma_sizes(device.as_raw(), desc, &mut sizes) }.ok().ok()?;
        *place = Some((*desc, sizes));
        Some(sizes)
    })
}

/// What a texture of `desc` will take of a heap ([`sizes_of`]).
pub(crate) fn bytes_for(host: &crate::host::Host, desc: &D3D12_RESOURCE_DESC) -> Option<u64> {
    let sizes = sizes_of(&host.device, desc, true);
    ESTIMATED.set(sizes.is_some().then_some(*desc));
    sizes.map(|s| s.bytes())
}

/// Whether the sizes looked up to make a texture of `desc` are counted: not where this thread has
/// just looked them up for that texture's estimate ([`bytes_for`]), which counted them. The memory
/// has them then whatever it is worth, and one texture counts once.
fn counted(desc: &D3D12_RESOURCE_DESC) -> bool {
    ESTIMATED.take().as_ref() != Some(desc)
}

/// The bytes of the piece this thread's last [`texture`] was placed in, if it was made with the cut
/// `tex` (else the caller asks the device, as before).
pub(crate) fn placed_bytes() -> Option<u64> {
    PLACED.get()
}

/// The budget's word, asked by the shim where no heap has room: whether a heap of `bytes` may be made.
extern "C" fn may_grow(bytes: u64) -> i32 {
    crate::texcut::add(crate::texcut::N::BudgetAsked, 1);
    i32::from(crate::cardmem::may_grow(bytes))
}

/// A host texture of `desc` (the host's layout) in `state`, placed in a
/// piece of a heap of the allocator's (module comment: whether one may be
/// made for it). `None`, said once, if the allocator or the host refuses
/// it.
#[track_caller]
pub(crate) fn texture(
    host: &crate::host::Host,
    desc: *const D3D12_RESOURCE_DESC,
    state: D3D12_RESOURCE_STATES,
) -> Option<ID3D12Resource> {
    let allocator = allocator(host)?;
    let mut texture = std::ptr::null_mut();
    let (mut bytes, mut how, mut saved) = (0u64, 0u32, 0u64);
    let sizes = if crate::texcut::on() {
        // SAFETY: a whole description the caller holds.
        let desc = unsafe { &*desc };
        sizes_of(&host.device, desc, counted(desc))
    } else {
        None
    };
    let made = if let Some(sizes) = &sizes {
        // SAFETY: the allocator and the device are live; `desc` as above, and `sizes` its own; the
        // out pointers are ours.
        unsafe {
            larp_d3d12ma_texture_sized(
                allocator.0,
                host.device.as_raw(),
                desc,
                state.0,
                sizes,
                may_grow,
                &mut texture,
                &mut bytes,
                &mut how,
                &mut saved,
            )
        }
    } else {
        let grow = crate::cardmem::may_grow(BLOCK);
        // SAFETY: the allocator and the device are live; `desc` is a whole
        // description the caller holds; the out pointers are ours.
        unsafe {
            larp_d3d12ma_texture(
                allocator.0,
                host.device.as_raw(),
                desc,
                state.0,
                grow.into(),
                &mut texture,
                &mut bytes,
                &mut how,
                &mut saved,
            )
        }
    };
    PLACED.set(sizes.map(|_| bytes));
    if made.is_err() || texture.is_null() {
        static SAID: std::sync::Once = std::sync::Once::new();
        SAID.call_once(|| {
            tracing::error!(
                error = %windows::core::Error::from(made),
                bytes,
                "placed textures: a host texture could not be placed in a heap: none is made (said once)"
            );
        });
        return None;
    }
    match how & 3 {
        1 => crate::cardmem::add(crate::cardmem::PAST_TARGET, 1),
        2 => crate::cardmem::add(crate::cardmem::OWN_HEAP, 1),
        _ => {}
    }
    crate::cardmem::add(crate::cardmem::PLACED, 1);
    if how & 4 != 0 {
        crate::cardmem::add(crate::cardmem::PLACED_SMALL, 1);
        crate::cardmem::add(crate::cardmem::PLACED_SMALL_SAVED, saved);
    }
    crate::made::at("texture placed in a heap", bytes);
    // SAFETY: a reference the call gave us.
    Some(unsafe { ID3D12Resource::from_raw(texture) })
}

/// The bytes of the heaps on the card and, of them, those in pieces taken
/// (the allocator's own counts); `None` before the first texture. A piece
/// given back is free space of its heap, for the next texture: the heap
/// itself goes back to the system only when it is empty, so letting
/// textures go lowers the second figure and, as a rule, not the card's
/// memory in use.
pub(crate) fn bytes() -> Option<[u64; 2]> {
    let allocator = ALLOCATOR.get()?.as_ref()?;
    let (mut heaps, mut taken) = (0u64, 0u64);
    // SAFETY: the allocator is live for the run; the out pointers are ours.
    unsafe { larp_d3d12ma_bytes(allocator.0, &mut heaps, &mut taken) };
    Some([heaps, taken])
}

/// The pools' heaps, their count and bytes, and the bytes of all the
/// allocator's heaps (the rest are heaps of one texture); `None` before
/// the first texture. A pass over the heaps: for a line, not a frame.
pub(crate) fn blocks() -> Option<[u64; 3]> {
    let allocator = ALLOCATOR.get()?.as_ref()?;
    let (mut count, mut pooled, mut all, mut taken) = (0u64, 0u64, 0u64, 0u64);
    // SAFETY: the allocator is live for the run; the out pointers are ours.
    unsafe {
        larp_d3d12ma_blocks(allocator.0, &mut count, &mut pooled);
        larp_d3d12ma_bytes(allocator.0, &mut all, &mut taken);
    }
    Some([count, pooled, all])
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::Graphics::Direct3D12::*;
    use windows::Win32::Graphics::Dxgi::Common::*;

    fn desc(format: DXGI_FORMAT, size: (u64, u32), layers: u16, mips: u16, flags: D3D12_RESOURCE_FLAGS) -> D3D12_RESOURCE_DESC {
        D3D12_RESOURCE_DESC {
            Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE2D,
            Alignment: 0,
            Width: size.0,
            Height: size.1,
            DepthOrArraySize: layers,
            MipLevels: mips,
            Format: format,
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            Layout: D3D12_TEXTURE_LAYOUT_UNKNOWN,
            Flags: flags,
        }
    }

    /// CGBJ C3DROPIT: the sizes kept are the device's, the first time and from memory, and a texture
    /// placed with them takes what the device says of it, as one placed without them.
    #[test]
    fn sizes_from_memory_are_the_devices_and_place_the_same() {
        let card = crate::ported::testcard::Card::new();
        let device = &card.device;
        let mut heaps = std::ptr::null_mut();
        // SAFETY: plain queries and object creation, as [`allocator`]'s (kept for the test program).
        unsafe {
            let adapter: IDXGIAdapter = CreateDXGIFactory2::<IDXGIFactory4>(DXGI_CREATE_FACTORY_FLAGS(0))
                .and_then(|f| f.EnumAdapterByLuid(device.GetAdapterLuid()))
                .expect("the card's adapter");
            larp_d3d12ma_create(device.as_raw(), adapter.as_raw(), BLOCK, &mut heaps).ok().expect("an allocator");
        }
        let none = D3D12_RESOURCE_FLAG_NONE;
        let descs = [
            desc(DXGI_FORMAT_BC7_UNORM, (1024, 1024), 1, 11, none),
            desc(DXGI_FORMAT_BC7_UNORM, (64, 64), 1, 7, none),
            desc(DXGI_FORMAT_BC1_UNORM, (256, 256), 1, 9, none),
            desc(DXGI_FORMAT_BC5_UNORM, (4096, 2048), 6, 5, none),
            desc(DXGI_FORMAT_R8G8B8A8_UNORM, (33, 17), 3, 1, none),
            desc(DXGI_FORMAT_R16G16B16A16_FLOAT, (1920, 1080), 1, 1, D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET),
        ];
        extern "C" fn yes(_: u64) -> i32 {
            1
        }
        let made = |d: &D3D12_RESOURCE_DESC, sizes: Option<&Sizes>| {
            let (mut texture, mut bytes, mut how, mut saved) = (std::ptr::null_mut(), 0, 0, 0);
            let at = device.as_raw();
            let state = D3D12_RESOURCE_STATE_COPY_DEST.0;
            // SAFETY: as [`texture`]'s.
            unsafe {
                match sizes {
                    Some(s) => larp_d3d12ma_texture_sized(
                        heaps, at, d, state, s, yes, &mut texture, &mut bytes, &mut how, &mut saved,
                    ),
                    None => larp_d3d12ma_texture(heaps, at, d, state, 1, &mut texture, &mut bytes, &mut how, &mut saved),
                }
            }
            .ok()
            .expect("placed");
            // SAFETY: a reference the call gave us.
            let texture = unsafe { ID3D12Resource::from_raw(texture) };
            // SAFETY: plain queries.
            let says = unsafe { device.GetResourceAllocationInfo(0, &[texture.GetDesc()]).SizeInBytes };
            (bytes, says, how & 6, saved)
        };
        let mut small = 0;
        for d in &descs {
            let first = sizes_of(device, d, true).expect("sizes");
            assert_eq!(sizes_of(device, d, true), Some(first), "from memory: {d:?}");
            // SAFETY: a plain query.
            assert_eq!(first.whole, unsafe { device.GetResourceAllocationInfo(0, &[*d]) });
            let (with, without) = (made(d, Some(&first)), made(d, None));
            assert_eq!(with, without, "{d:?}");
            assert_eq!((with.0, with.1), (first.bytes(), first.bytes()), "{d:?}");
            small += first.has_small;
        }
        assert!(small > 0, "some are placed on 4 KiB");
        let bad = desc(DXGI_FORMAT_BC7_UNORM, (1 << 20, 4), 1, 1, none);
        assert!(sizes_of(device, &bad, true).is_none() && sizes_of(device, &bad, true).is_none(), "not kept");
        // A texture whose estimate was just looked up is not counted again; the next one is.
        ESTIMATED.set(Some(descs[0]));
        assert!(!counted(&descs[0]) && counted(&descs[0]));
        ESTIMATED.set(Some(descs[0]));
        assert!(counted(&descs[1]) && counted(&descs[0]), "another texture's estimate");
    }
}
