//! The title's alias pool on the host: its resources' host copies share
//! memory where the title has them share physical pages.
//!
//! The title's render targets, the other textures its passes write and its
//! pass-lifetime buffers lie in one reservation, the alias pool, whose
//! address pages show few physical pages: resources whose passes do not
//! overlap are given the same pages.
//! A drive as a Series S had 1,739 MiB of addresses over 360 MiB of pages.
//! A host copy of memory of its own for each resource holds what the
//! addresses come to, not what the pages do: 1,072 MiB for the 530
//! resources used in one run, 1,645 for all 644.
//!
//! Here the pool's resources are placed in one heap, and two of them
//! overlap in it only if the title has them share a physical page. That
//! restriction is what makes the title's own records enough: the title
//! takes a resource into use by a barrier from the undefined layout, with
//! the discard flag or a clear behind it for a texture, and at that barrier
//! puts every resource that shares a page with it back to undefined
//! (`crate::barriers` passes them unchanged), which is what D3D12 asks of
//! resources that share memory. Two resources the title does not have
//! share get no such barriers between them, however far apart their passes
//! are, so they never overlap here. The title's pages cannot be followed
//! page by page: it gives a resource pages that are not next to each
//! other, and a placed resource is one range of its heap. So the layer
//! packs them itself under the restriction, which came to 387 MiB for
//! those 530 resources and 476 for the 644.
//!
//! **The members** are the title's objects at addresses in the pool
//! ([`member`], at `crate::resource` `create_at_address`; [`gone`] at their
//! end). The title places the pool and creates every object of it before
//! any is used, at start-up and again at a frame reset, where it frees the
//! reservation and takes a new one.
//!
//! **The layout** of a reservation is made at the first host copy asked
//! for in it ([`texture`], [`buffer`]): each member's size and alignment
//! from the device, the physical pages under it from `larp_hle`
//! (`crate::regions::pool_pages`), the members packed largest first at the
//! lowest offset where everything they would overlap shares a page with
//! them, and a heap of what that comes to. A host whose heaps hold one kind
//! of resource gets a heap for targets, one for other textures and one for
//! buffers. A member made after the layout, or whose description is not
//! the one laid out, gets memory of its own as before (counted).
//!
//! A placed resource holds its heap (private data), so a layout whose
//! reservation the title freed is dropped here and its heap goes with the
//! last resource in it.
//!
//! Sharing is on by default, on every card (`crate::cardmem::share_pool`;
//! `LARP_ALIAS_SHARE=0` gives each resource memory of its own): it saves
//! the card's memory and costs nothing else. What the live layouts save is
//! said every 30 s ([`share_line`], `docs/topics/card-memory.md`).
//!
//! Lock order: [`STATE`] is taken under a texture's own lock
//! (`crate::resource` `hosted`); a buffer's copy asks for its place with no
//! lock of `crate::shadow`'s held. Under it only the reservations' lock
//! (`crate::regions`) is taken, and `larp_hle`'s table of pages is
//! asked without waiting for it. A place is fixed per member and nothing
//! is reserved by asking: a copy made and let go unused (another thread's
//! was stored first) leaves nothing behind.

use std::collections::{BTreeMap, HashMap};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};

use windows::Win32::Graphics::Direct3D12::{
    D3D12_FEATURE_D3D12_OPTIONS, D3D12_FEATURE_DATA_D3D12_OPTIONS, D3D12_HEAP_DESC, D3D12_HEAP_FLAG_ALLOW_ONLY_BUFFERS,
    D3D12_HEAP_FLAG_ALLOW_ONLY_NON_RT_DS_TEXTURES, D3D12_HEAP_FLAG_ALLOW_ONLY_RT_DS_TEXTURES, D3D12_HEAP_FLAG_NONE,
    D3D12_HEAP_FLAGS, D3D12_HEAP_PROPERTIES, D3D12_HEAP_TYPE_DEFAULT, D3D12_RESOURCE_DESC, D3D12_RESOURCE_DIMENSION_BUFFER,
    D3D12_RESOURCE_FLAG_ALLOW_DEPTH_STENCIL, D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET, D3D12_RESOURCE_HEAP_TIER_2, ID3D12Heap,
    ID3D12Resource,
};

const PAGE: usize = 64 << 10;

/// A title object at an address of the pool.
struct Member {
    /// The object (several may be made at one address; the last is the
    /// member).
    object: usize,
    /// The end of its title memory.
    end: usize,
    /// Its host copy's description (a buffer's: its bytes on 64 KiB), and
    /// the formats a texture's host copy is made castable to
    /// (`crate::formatviews::casts_for`).
    desc: D3D12_RESOURCE_DESC,
    casts: Box<[u32]>,
}

/// Where a member's host copy lies.
struct Place {
    heap: usize,
    offset: u64,
    /// Its place among the members by address.
    rank: usize,
    desc: D3D12_RESOURCE_DESC,
}

/// A reservation's layout.
struct Layout {
    range: (usize, usize),
    /// Which placement of the pool it is of
    /// (`crate::regions::pool_placements`).
    placement: u64,
    heaps: Vec<ID3D12Heap>,
    places: HashMap<usize, Place>,
    /// Its members' bytes with memory of their own each, and its heaps'.
    own: u64,
    held: u64,
}

#[derive(Default)]
struct State {
    /// By address.
    members: BTreeMap<usize, Member>,
    layouts: Vec<Layout>,
    /// Reservations (with their placement) no heap could be made for: not
    /// tried again.
    refused: Vec<(usize, usize, u64)>,
}
// SAFETY: D3D12 objects are free-threaded.
unsafe impl Send for State {}

static STATE: Mutex<Option<State>> = Mutex::new(None);

fn state() -> std::sync::MutexGuard<'static, Option<State>> {
    STATE.lock().unwrap_or_else(|e| e.into_inner())
}

// Since the start.
const LAID_OUT: usize = 0;
const PLACED_TEXTURES: usize = 1;
const PLACED_BUFFERS: usize = 2;
/// A host copy asked for at a pool address that the layout does not have
/// (made after it), and one whose description is not the one laid out.
const LATE: usize = 3;
const UNLIKE: usize = 4;
/// The pages could not be asked without waiting; a heap was refused; a
/// placement was refused (the caller then makes the copy on its own).
const BUSY: usize = 5;
const NO_HEAP: usize = 6;
const REFUSED: usize = 7;
const COUNTS: usize = 8;
static COUNT: [AtomicU64; COUNTS] = [const { AtomicU64::new(0) }; COUNTS];
/// Of the layout made last: members, the bytes of a host copy each, the
/// heaps' bytes.
static LAST: [AtomicU64; 3] = [const { AtomicU64::new(0) }; 3];

/// The title made `object`, of host description `desc`, at `[address,
/// end)` (a buffer's: its bytes on 64 KiB): a member, if the address is in
/// the pool.
/// `casts`: the formats a texture's host copy is made castable to.
pub(crate) fn member(object: usize, address: usize, end: usize, desc: D3D12_RESOURCE_DESC, casts: Box<[u32]>) {
    if crate::regions::pool_range_of(address).is_none() {
        return;
    }
    state().get_or_insert_with(State::default).members.insert(address, Member { object, end, desc, casts });
}

/// `object` at `address` ended.
pub(crate) fn gone(object: usize, address: usize) {
    let mut g = state();
    let Some(s) = g.as_mut() else { return };
    if s.members.get(&address).is_some_and(|m| m.object == object) {
        s.members.remove(&address);
    }
}

/// Where the host copy of the texture at `address`, of host description
/// `desc`, is placed: the heap and the offset. `None`: it is made with
/// memory of its own.
pub(crate) fn texture(address: usize, desc: &D3D12_RESOURCE_DESC) -> Option<(ID3D12Heap, u64)> {
    let found = place(address, desc);
    if found.is_some() {
        COUNT[PLACED_TEXTURES].fetch_add(1, Relaxed);
    }
    found
}

/// As [`texture`], for the host copy of the buffer at `address` of `size`
/// bytes (on 64 KiB).
pub(crate) fn buffer(address: usize, size: u64) -> Option<(ID3D12Heap, u64)> {
    let found = place(address, &buffer_desc(size));
    if found.is_some() {
        COUNT[PLACED_BUFFERS].fetch_add(1, Relaxed);
    }
    found
}

/// A placement the host refused: the caller made the copy on its own.
pub(crate) fn refused() {
    COUNT[REFUSED].fetch_add(1, Relaxed);
}

/// The private data by which a copy holds its heap ([`hold`]): {8E0B2F64-6C1D-4E57-9A33-51D0C7A4E2B9}.
const KEY: windows::core::GUID = windows::core::GUID::from_u128(0x8e0b2f64_6c1d_4e57_9a33_51d0c7a4e2b9);

/// C3HUNT: the heaps of the live layouts, by address, at one moment ([`live_heaps`]).
pub(crate) struct LiveHeaps(Vec<usize>);

/// C3HUNT: [`LiveHeaps`] now.
pub(crate) fn live_heaps() -> LiveHeaps {
    let g = state();
    LiveHeaps(g.as_ref().map_or_else(Vec::new, |s| {
        live_layouts(s).flat_map(|l| &l.heaps).map(|h| windows::core::Interface::as_raw(h) as usize).collect()
    }))
}

impl LiveHeaps {
    /// Whether `resource` is a copy placed in a heap of a pool the title gave back.
    pub(crate) fn left_behind(&self, resource: &ID3D12Resource) -> bool {
        use windows::core::Interface;
        let mut heap: *mut std::ffi::c_void = std::ptr::null_mut();
        let mut size = size_of_val(&heap) as u32;
        // SAFETY: room for the pointer that is under this key, if anything is ([`hold`]).
        let found = unsafe { resource.GetPrivateData(&KEY, &mut size, Some((&raw mut heap).cast())) };
        if found.is_err() || heap.is_null() {
            return false;
        }
        // SAFETY: the host gave a reference with the pointer: let go here.
        drop(unsafe { ID3D12Heap::from_raw(heap) });
        !self.0.contains(&(heap as usize))
    }
}

/// The layouts of the pool the title has now.
fn live_layouts(s: &State) -> impl Iterator<Item = &Layout> {
    let (live, placement) = (crate::regions::pool_ranges(), crate::regions::pool_placements());
    s.layouts.iter().filter(move |l| l.placement == placement && live.contains(&l.range))
}

/// C3HUNT: the bytes of the heaps of pools the title gave back, which something placed in them still
/// holds (docs/topics/hle.md "What a frame reset costs").
pub(crate) fn left_over() -> u64 {
    let held = state().as_ref().map_or(0, |s| live_layouts(s).map(|l| l.held).sum::<u64>());
    crate::hostmem::card_bytes(crate::hostmem::Pool::AliasPool).saturating_sub(held)
}

/// `resource`, the host copy of the title object at `address` placed in
/// `heap`, holds it until the host destroys it.
/// `false` where it cannot be made to (said once): the caller lets the
/// resource go and makes the copy on its own.
pub(crate) fn hold(address: usize, resource: &ID3D12Resource, heap: &ID3D12Heap) -> bool {
    // SAFETY: a plain call on a live object; the host takes a reference of
    // its own to the heap and releases it when it destroys the resource.
    match unsafe { resource.SetPrivateDataInterface(&KEY, heap) } {
        Ok(()) => {
            #[cfg(feature = "monitors")] // C3HUNT
            crate::poolheld::placed(address, resource, heap);
            #[cfg(not(feature = "monitors"))]
            let _ = address;
            true
        }
        Err(e) => {
            static SAID: std::sync::Once = std::sync::Once::new();
            SAID.call_once(|| tracing::warn!(error = %e, "alias pool: a resource placed in its heap could not be made to hold the heap: made on its own (said once)"));
            false
        }
    }
}

/// The description of a host buffer of `size` bytes, as
/// `Host::uav_buffer_from` makes it.
pub(crate) fn buffer_desc(size: u64) -> D3D12_RESOURCE_DESC {
    use windows::Win32::Graphics::Direct3D12::{D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS, D3D12_TEXTURE_LAYOUT_ROW_MAJOR};
    use windows::Win32::Graphics::Dxgi::Common::DXGI_SAMPLE_DESC;
    D3D12_RESOURCE_DESC {
        Dimension: D3D12_RESOURCE_DIMENSION_BUFFER,
        Width: size.max(1),
        Height: 1,
        DepthOrArraySize: 1,
        MipLevels: 1,
        SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
        Layout: D3D12_TEXTURE_LAYOUT_ROW_MAJOR,
        Flags: D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS,
        ..Default::default()
    }
}

fn same(a: &D3D12_RESOURCE_DESC, b: &D3D12_RESOURCE_DESC) -> bool {
    (a.Dimension, a.Width, a.Height, a.DepthOrArraySize, a.MipLevels, a.Format, a.SampleDesc.Count, a.SampleDesc.Quality, a.Flags)
        == (b.Dimension, b.Width, b.Height, b.DepthOrArraySize, b.MipLevels, b.Format, b.SampleDesc.Count, b.SampleDesc.Quality, b.Flags)
}

/// C3RR: whether `desc` is as the targets Ray Reconstruction's guides are read from
/// (`crate::gbuffer`): RGBA8 of a scene's size, one level, layer and sample. In the pool's shared
/// heap another of its textures is drawn over them before the upscaler runs: while Ray
/// Reconstruction is taken they get memory of their own.
fn guide(desc: &D3D12_RESOURCE_DESC) -> bool {
    use windows::Win32::Graphics::Direct3D12::D3D12_RESOURCE_DIMENSION_TEXTURE2D;
    use windows::Win32::Graphics::Dxgi::Common::{
        DXGI_FORMAT_R8G8B8A8_TYPELESS, DXGI_FORMAT_R8G8B8A8_UNORM, DXGI_FORMAT_R8G8B8A8_UNORM_SRGB,
    };
    desc.Dimension == D3D12_RESOURCE_DIMENSION_TEXTURE2D
        && desc.Flags.contains(D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET)
        && (desc.MipLevels, desc.DepthOrArraySize, desc.SampleDesc.Count) == (1, 1, 1)
        && desc.Width >= 512
        && desc.Height >= 288
        && matches!(desc.Format, DXGI_FORMAT_R8G8B8A8_TYPELESS | DXGI_FORMAT_R8G8B8A8_UNORM | DXGI_FORMAT_R8G8B8A8_UNORM_SRGB)
}

fn place(address: usize, desc: &D3D12_RESOURCE_DESC) -> Option<(ID3D12Heap, u64)> {
    if crate::dlss::reconstructs() && guide(desc) {
        return None;
    }
    let range = crate::regions::pool_range_of(address)?;
    if !crate::cardmem::share_pool() {
        return None;
    }
    let placement = crate::regions::pool_placements();
    let mut g = state();
    let s = g.as_mut()?;
    if !s.layouts.iter().any(|l| l.range == range && l.placement == placement) {
        // The layouts of placements before this one go, and of reservations
        // the title freed: their heaps stay with what is still placed in
        // them.
        let live = crate::regions::pool_ranges();
        s.layouts.retain(|l| l.placement == placement && live.contains(&l.range));
        s.refused.retain(|r| r.2 == placement && live.contains(&(r.0, r.1)));
        if s.refused.contains(&(range.0, range.1, placement)) {
            return None;
        }
        match lay_out(&s.members, range, placement) {
            Ok(layout) => s.layouts.push(layout),
            Err(Why::Busy) => {
                COUNT[BUSY].fetch_add(1, Relaxed);
                return None;
            }
            Err(Why::NoHeap) => {
                COUNT[NO_HEAP].fetch_add(1, Relaxed);
                s.refused.push((range.0, range.1, placement));
                return None;
            }
        }
    }
    let layout = s.layouts.iter().find(|l| l.range == range && l.placement == placement)?;
    let Some(place) = layout.places.get(&address) else {
        COUNT[LATE].fetch_add(1, Relaxed);
        return None;
    };
    if !same(&place.desc, desc) {
        COUNT[UNLIKE].fetch_add(1, Relaxed);
        return None;
    }
    if own_by_trial(place.rank) {
        return None;
    }
    Some((layout.heaps[place.heap].clone(), place.offset))
}

/// C3HUNT: whether a trial gives the member of this rank memory of its own (`poolown=<from>+poolownto=<to>`).
fn own_by_trial(rank: usize) -> bool {
    use crate::trial::{Name, value};
    let Some(from) = value(Name::PoolOwn) else { return false };
    rank as f32 >= from && value(Name::PoolOwnTo).is_none_or(|to| (rank as f32) < to)
}

enum Why {
    Busy,
    NoHeap,
}

/// Which heap a resource of `desc` goes in on a host whose heaps hold one
/// kind: targets, other textures, buffers.
fn kind(desc: &D3D12_RESOURCE_DESC) -> usize {
    if desc.Dimension == D3D12_RESOURCE_DIMENSION_BUFFER {
        2
    } else if (desc.Flags & (D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET | D3D12_RESOURCE_FLAG_ALLOW_DEPTH_STENCIL)).0 != 0 {
        0
    } else {
        1
    }
}

/// The layout of reservation `range`, the pool's `placement`th, for
/// `members` (module comment).
fn lay_out(members: &BTreeMap<usize, Member>, range: (usize, usize), placement: u64) -> Result<Layout, Why> {
    let host = crate::host::host().ok_or(Why::NoHeap)?;
    let pages = crate::regions::pool_pages(range.0, range.1).ok_or(Why::Busy)?;
    // (The pages come in address order.)
    let under = |from: usize, to: usize| {
        let first = pages.partition_point(|p| p.0 < from & !(PAGE - 1));
        pages[first..].iter().take_while(move |p| p.0 < to).map(|p| p.1)
    };
    struct One {
        address: usize,
        desc: D3D12_RESOURCE_DESC,
        size: u64,
        alignment: u64,
        heap: usize,
    }
    let mut options = D3D12_FEATURE_DATA_D3D12_OPTIONS::default();
    // SAFETY: a plain query into a structure of the size given.
    let one_heap = unsafe {
        host.device.CheckFeatureSupport(
            D3D12_FEATURE_D3D12_OPTIONS,
            (&raw mut options).cast(),
            size_of::<D3D12_FEATURE_DATA_D3D12_OPTIONS>() as u32,
        )
    }
    .is_ok()
        && options.ResourceHeapTier.0 >= D3D12_RESOURCE_HEAP_TIER_2.0;
    let mut ones: Vec<One> = Vec::new();
    let mut by_page: HashMap<[usize; 2], Vec<usize>> = HashMap::new();
    let reconstructs = crate::dlss::reconstructs();
    for (&address, m) in members.range(range.0..range.1) {
        // C3RR: never placed ([`place`]).
        if reconstructs && guide(&m.desc) {
            continue;
        }
        // One the title gave no pages has no memory of the pool's.
        let mut any = false;
        for page in under(address, m.end) {
            by_page.entry(page).or_default().push(ones.len());
            any = true;
        }
        if !any {
            continue;
        }
        let (size, alignment) = if m.desc.Dimension == D3D12_RESOURCE_DIMENSION_BUFFER {
            (m.desc.Width.next_multiple_of(PAGE as u64), PAGE as u64)
        } else {
            // SAFETY: a plain query on a live device.
            let info = unsafe { host.device.GetResourceAllocationInfo(0, &[m.desc]) };
            if info.SizeInBytes == u64::MAX || info.Alignment == 0 {
                by_page.values_mut().for_each(|v| v.retain(|&i| i != ones.len()));
                continue;
            }
            // What it takes made castable, where the host says: no less
            // than that.
            let castable = castable_info(host, &m.desc, &m.casts);
            (
                info.SizeInBytes.max(castable.map_or(0, |c| c.0)),
                info.Alignment.max(castable.map_or(0, |c| c.1)).max(PAGE as u64),
            )
        };
        ones.push(One { address, desc: m.desc, size, alignment, heap: if one_heap { 0 } else { kind(&m.desc) } });
    }
    // The pages each two have in common (with itself: a member's own).
    let mut common: Vec<BTreeMap<usize, u32>> = vec![BTreeMap::new(); ones.len()];
    for there in by_page.values() {
        for &i in there {
            for &j in there {
                *common[i].entry(j).or_default() += 1;
            }
        }
    }
    let mut shares: Vec<Vec<bool>> = vec![vec![false; ones.len()]; ones.len()];
    for i in 0..ones.len() {
        for &j in common[i].keys() {
            shares[i][j] = i != j;
        }
    }
    let heaps_n = if one_heap { 1 } else { 3 };
    let items: Vec<Item> =
        ones.iter().map(|o| Item { size: o.size, alignment: o.alignment, heap: o.heap, address: o.address }).collect();
    let (offsets, placed) = pack(&items, &shares, heaps_n);
    #[cfg(feature = "monitors")] // C3HUNT
    if crate::trial::value(crate::trial::Name::PoolOwn).is_some() {
        for (i, o) in ones.iter().enumerate() {
            let object = members.get(&o.address).map_or(0, |m| m.object);
            let name = crate::object::title_name(object as crate::object::This).unwrap_or_default();
            let with = common[i].iter().filter(|c| *c.0 != i).map(|(j, n)| format!("{j}:{n}")).collect::<Vec<_>>().join(",");
            tracing::info!(
                "pool member (C3HUNT): rank={i} dim={} w={} h={} d={} mips={} fmt={} flags={:#x} heap={} from={:#x} size={:#x} title={:#x} object={object:#x} address={:#x} pages={} name=\"{name}\" with={with}",
                o.desc.Dimension.0, o.desc.Width, o.desc.Height, o.desc.DepthOrArraySize, o.desc.MipLevels, o.desc.Format.0, o.desc.Flags.0,
                o.heap, offsets[i], o.size, o.address - range.0, o.address, common[i].get(&i).copied().unwrap_or(0),
            );
        }
    }
    let flags: [D3D12_HEAP_FLAGS; 3] = if one_heap {
        [D3D12_HEAP_FLAG_NONE; 3]
    } else {
        [D3D12_HEAP_FLAG_ALLOW_ONLY_RT_DS_TEXTURES, D3D12_HEAP_FLAG_ALLOW_ONLY_NON_RT_DS_TEXTURES, D3D12_HEAP_FLAG_ALLOW_ONLY_BUFFERS]
    };
    let mut heaps: Vec<ID3D12Heap> = Vec::new();
    let mut held = 0u64;
    for (n, there) in placed.iter().enumerate() {
        let top = there.iter().map(|p| p.1).max().unwrap_or(0).max(PAGE as u64).next_multiple_of(PAGE as u64);
        let alignment = there.iter().map(|p| ones[p.2].alignment).max().unwrap_or(PAGE as u64);
        let desc = D3D12_HEAP_DESC {
            SizeInBytes: top.next_multiple_of(alignment),
            Properties: D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_DEFAULT, ..Default::default() },
            Alignment: alignment,
            Flags: flags[n],
        };
        let mut heap: Option<ID3D12Heap> = None;
        // SAFETY: plain creation.
        let made = unsafe { host.device.CreateHeap(&desc, &mut heap) };
        let Some(heap) = made.as_ref().ok().and(heap) else {
            tracing::warn!(
                error = ?made.err(),
                bytes = desc.SizeInBytes,
                "alias pool: no heap for its host copies: each gets memory of its own"
            );
            return Err(Why::NoHeap);
        };
        crate::hostmem::heap(crate::hostmem::Pool::AliasPool, &heap);
        #[cfg(feature = "monitors")] // C3HUNT
        crate::poolheld::heap(&heap, placement, range, desc.SizeInBytes);
        crate::host::name(&heap, || format!("the alias pool {:#x}+{:#x}, heap {n}", range.0, range.1 - range.0));
        held += desc.SizeInBytes;
        heaps.push(heap);
    }
    let own: u64 = ones.iter().map(|o| o.size).sum();
    COUNT[LAID_OUT].fetch_add(1, Relaxed);
    LAST[0].store(ones.len() as u64, Relaxed);
    LAST[1].store(own, Relaxed);
    LAST[2].store(held, Relaxed);
    tracing::debug!(
        "alias pool: {:#x}+{:#x} laid out on the host: {} members of {} with pages under them, {} MB with memory of its \
         own each, {} MB in {} heap(s), members overlapping only where the title has them share a page",
        range.0,
        range.1 - range.0,
        ones.len(),
        members.range(range.0..range.1).count(),
        own >> 20,
        held >> 20,
        heaps.len(),
    );
    let places = ones
        .iter()
        .enumerate()
        .map(|(i, o)| (o.address, Place { heap: o.heap, offset: offsets[i], rank: i, desc: o.desc }))
        .collect();
    Ok(Layout { range, placement, heaps, places, own, held })
}

/// A member to pack ([`pack`]): its bytes and alignment, its heap, and its
/// title address (the order among members of one size).
#[derive(Clone, Copy, Debug)]
struct Item {
    size: u64,
    alignment: u64,
    heap: usize,
    address: usize,
}

/// The members' offsets in their heaps, and what each heap holds
/// (`[from, to)` and the member): largest first, each at the lowest offset
/// (0, or the end of one placed) where everything placed that it would
/// overlap shares a page with it (`shares[i][j]`). Two members that share
/// no page never overlap (module comment, the restriction).
fn pack(items: &[Item], shares: &[Vec<bool>], heaps_n: usize) -> (Vec<u64>, Vec<Vec<(u64, u64, usize)>>) {
    let mut order: Vec<usize> = (0..items.len()).collect();
    order.sort_by_key(|&i| (std::cmp::Reverse(items[i].size), items[i].address));
    let mut placed: Vec<Vec<(u64, u64, usize)>> = vec![Vec::new(); heaps_n];
    let mut ends: Vec<Vec<u64>> = vec![vec![0]; heaps_n];
    let mut offsets = vec![0u64; items.len()];
    for &i in &order {
        let one = &items[i];
        let there = &mut placed[one.heap];
        // The highest end is always a place: everything lies below it.
        let at = ends[one.heap]
            .iter()
            .map(|&end| end.next_multiple_of(one.alignment))
            .find(|&at| there.iter().all(|&(from, to, j)| to <= at || from >= at + one.size || shares[i][j]))
            .unwrap_or(0);
        offsets[i] = at;
        there.push((at, at + one.size, i));
        let end = at + one.size;
        let ends = &mut ends[one.heap];
        if let Err(spot) = ends.binary_search(&end) {
            ends.insert(spot, end);
        }
    }
    (offsets, placed)
}

/// The size and alignment of a texture of `desc` made castable to `casts`,
/// where there are any and the host has the call that says.
fn castable_info(host: &crate::host::Host, desc: &D3D12_RESOURCE_DESC, casts: &[u32]) -> Option<(u64, u64)> {
    use windows::Win32::Graphics::Direct3D12::{D3D12_MIP_REGION, D3D12_RESOURCE_DESC1, ID3D12Device12};
    use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT;
    use windows::core::Interface;
    if casts.is_empty() {
        return None;
    }
    let device: ID3D12Device12 = host.device.cast().ok()?;
    let desc1 = D3D12_RESOURCE_DESC1 {
        Dimension: desc.Dimension,
        Alignment: desc.Alignment,
        Width: desc.Width,
        Height: desc.Height,
        DepthOrArraySize: desc.DepthOrArraySize,
        MipLevels: desc.MipLevels,
        Format: desc.Format,
        SampleDesc: desc.SampleDesc,
        Layout: desc.Layout,
        Flags: desc.Flags,
        SamplerFeedbackMipRegion: D3D12_MIP_REGION::default(),
    };
    let formats: Vec<DXGI_FORMAT> = casts.iter().map(|&f| DXGI_FORMAT(f as i32)).collect();
    let (count, list) = (formats.len() as u32, formats.as_ptr());
    // SAFETY: one description, its one list of `count` formats.
    let info = unsafe { device.GetResourceAllocationInfo3(0, 1, &desc1, Some(&count), Some(&list), None) };
    (info.SizeInBytes != u64::MAX && info.Alignment != 0).then_some((info.SizeInBytes, info.Alignment))
}

/// C3VRAM: the alias pool's line in every build, at INFO (`crate::hostmem`'s
/// cadence): whether its host copies share memory, and what the live
/// layouts save: their members' bytes with memory of their own each less
/// their heaps' (the device's own sizes for both), with the copies placed
/// and those made with memory of their own after all (each expected 0).
/// Not said before the title made the pool.
pub(crate) fn share_line() {
    let (members, layouts, own, held) = {
        let g = state();
        let Some(s) = g.as_ref() else { return };
        let laid: Vec<&Layout> = live_layouts(s).collect();
        (s.members.len(), laid.len(), laid.iter().map(|l| l.own).sum::<u64>(), laid.iter().map(|l| l.held).sum::<u64>())
    };
    let old = left_over(); // C3HUNT
    #[cfg(feature = "monitors")]
    crate::poolheld::report(old);
    let c: [u64; COUNTS] = std::array::from_fn(|i| COUNT[i].load(Relaxed));
    let on = crate::cardmem::share_pool();
    let mb = |b: u64| b >> 20;
    tracing::info!(
        "alias pool (C3VRAM): host copies share memory {} (LARP_ALIAS_SHARE=0 gives each its own); {members} title          objects in it; {layouts} live layout(s): {} MB with memory of its own each, {} MB in their heaps, {} MB saved;          host copies placed since the start {} textures, {} buffers; made with memory of their own after all: {} made          after the layout, {} of another description, {} refused by the host, {} heaps refused (each expected 0); heaps of pools given back still there {} MB          share_on={} share_layouts={layouts} share_own_mb={} share_heaps_mb={} share_saved_mb={} share_old_mb={} share_placed={}          share_own_after_all={}",
        if on { "on" } else { "off" },
        mb(own),
        mb(held),
        mb(own.saturating_sub(held)),
        c[PLACED_TEXTURES],
        c[PLACED_BUFFERS],
        c[LATE],
        c[UNLIKE],
        c[REFUSED],
        c[NO_HEAP],
        mb(old),
        u8::from(on),
        mb(own),
        mb(held),
        mb(own.saturating_sub(held)),
        mb(old),
        c[PLACED_TEXTURES] + c[PLACED_BUFFERS],
        c[LATE] + c[UNLIKE] + c[REFUSED],
    );
}

/// C3HUNT: whether the layout of `range`, the pool's `placement`th, is kept (it holds its heaps itself).
#[cfg(feature = "monitors")]
pub(crate) fn laid_out(range: (usize, usize), placement: u64) -> bool {
    state().as_ref().is_some_and(|s| s.layouts.iter().any(|l| l.range == range && l.placement == placement))
}

/// The diagnostics report's line.
#[cfg(feature = "diagnostics")]
pub(crate) fn report() {
    let c: [u64; COUNTS] = std::array::from_fn(|i| COUNT[i].load(Relaxed));
    let members = state().as_ref().map_or(0, |s| s.members.len());
    tracing::debug!(
        "memory of the alias pool, shared on the host (on: {}): {members} title objects in it now; layouts made {}, the last \
         of {} members, {} MB with memory of its own each, {} MB in its heaps; host copies placed in a heap since the start: \
         {} textures, {} buffers; made with memory of their own: {} not in the layout (made after it), {} of another \
         description than laid out, {} whose placement the host refused (each expected 0); layouts put off because the \
         pages' table was busy {}, heaps refused {}",
        u8::from(crate::cardmem::share_pool()),
        c[LAID_OUT],
        LAST[0].load(Relaxed),
        LAST[1].load(Relaxed) >> 20,
        LAST[2].load(Relaxed) >> 20,
        c[PLACED_TEXTURES],
        c[PLACED_BUFFERS],
        c[LATE],
        c[UNLIKE],
        c[REFUSED],
        c[BUSY],
        c[NO_HEAP],
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ported::testcard::Card;
    use windows::Win32::Graphics::Direct3D12::{
        D3D12_RESOURCE_DIMENSION_TEXTURE2D, D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET, D3D12_RESOURCE_STATE_COMMON,
        D3D12_RESOURCE_STATE_RENDER_TARGET,
    };
    use windows::Win32::Graphics::Dxgi::Common::{
        DXGI_FORMAT, DXGI_FORMAT_R11G11B10_FLOAT, DXGI_FORMAT_R16G16B16A16_FLOAT, DXGI_FORMAT_R8G8B8A8_UNORM,
        DXGI_SAMPLE_DESC,
    };

    fn target(width: u64, height: u32, format: DXGI_FORMAT) -> D3D12_RESOURCE_DESC {
        D3D12_RESOURCE_DESC {
            Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE2D,
            Width: width,
            Height: height,
            DepthOrArraySize: 1,
            MipLevels: 1,
            Format: format,
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            Flags: D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET,
            ..Default::default()
        }
    }

    /// C3RR: the G-buffer's targets of a scene, and neither the smaller ones nor the light's.
    #[test]
    fn ray_reconstructions_guides_are_known_by_their_shape() {
        assert!(guide(&target(2288, 960, DXGI_FORMAT_R8G8B8A8_UNORM)));
        assert!(!guide(&target(2288, 960, DXGI_FORMAT_R16G16B16A16_FLOAT)));
        assert!(!guide(&target(256, 256, DXGI_FORMAT_R8G8B8A8_UNORM)));
        assert!(!guide(&D3D12_RESOURCE_DESC { MipLevels: 3, ..target(2288, 960, DXGI_FORMAT_R8G8B8A8_UNORM) }));
        assert!(!guide(&buffer_desc(3 << 20)));
    }

    /// C3VRAM, on the card: render targets of a 3440x1440 view and two
    /// buffers, where the title has targets 0-1-2 share pages, 3 and 4
    /// share, and buffer 5 shares with nothing: the packing overlaps only
    /// members that share, the card places every one at its offset in one
    /// heap of the packing's size, and that heap is smaller than a copy of
    /// its own each (the saving `share_line` says).
    #[test]
    fn the_alias_pool_packs_only_sharers_together_and_the_card_places_them() {
        let card = Card::new();
        let descs = [
            target(3440, 1440, DXGI_FORMAT_R16G16B16A16_FLOAT),
            target(3440, 1440, DXGI_FORMAT_R11G11B10_FLOAT),
            target(1720, 720, DXGI_FORMAT_R8G8B8A8_UNORM),
            target(3440, 1440, DXGI_FORMAT_R8G8B8A8_UNORM),
            target(1720, 720, DXGI_FORMAT_R16G16B16A16_FLOAT),
            buffer_desc(3 << 20),
        ];
        let items: Vec<Item> = descs
            .iter()
            .enumerate()
            .map(|(i, d)| {
                // SAFETY: a plain query on a live device.
                let info = unsafe { card.device.GetResourceAllocationInfo(0, &[*d]) };
                Item { size: info.SizeInBytes, alignment: info.Alignment.max(PAGE as u64), heap: 0, address: i << 24 }
            })
            .collect();
        let groups: [&[usize]; 3] = [&[0, 1, 2], &[3, 4], &[5]];
        let mut shares = vec![vec![false; items.len()]; items.len()];
        for g in groups {
            for &i in g {
                for &j in g {
                    shares[i][j] = i != j;
                }
            }
        }
        let (offsets, placed) = pack(&items, &shares, 1);
        for i in 0..items.len() {
            for j in 0..items.len() {
                let (a, b) = ((offsets[i], offsets[i] + items[i].size), (offsets[j], offsets[j] + items[j].size));
                let overlap = i != j && a.0 < b.1 && b.0 < a.1;
                assert!(!overlap || shares[i][j], "{i} and {j} overlap and share no page: {a:?} {b:?}");
                assert_eq!(offsets[i] % items[i].alignment, 0);
            }
        }
        let own: u64 = items.iter().map(|i| i.size).sum();
        let top = placed[0].iter().map(|p| p.1).max().expect("placed").next_multiple_of(PAGE as u64);
        // The largest of each group, side by side.
        let most = |g: &[usize]| g.iter().map(|&i| items[i].size).max().unwrap_or(0);
        assert!(top < own, "the heap {top} is no smaller than a copy each {own}");
        assert!(top <= groups.iter().map(|g| most(g).next_multiple_of(PAGE as u64)).sum::<u64>() + (1 << 20));
        let heap_desc = D3D12_HEAP_DESC {
            SizeInBytes: top,
            Properties: D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_DEFAULT, ..Default::default() },
            Alignment: items.iter().map(|i| i.alignment).max().unwrap_or(PAGE as u64),
            Flags: D3D12_HEAP_FLAG_NONE,
        };
        let mut heap: Option<ID3D12Heap> = None;
        // SAFETY: plain creations on a live device, each resource placed
        // inside the heap at an offset the packing aligned.
        unsafe {
            card.device.CreateHeap(&heap_desc, &mut heap).expect("a heap");
            let heap = heap.expect("a heap");
            for (i, d) in descs.iter().enumerate() {
                let state =
                    if d.Dimension == D3D12_RESOURCE_DIMENSION_BUFFER { D3D12_RESOURCE_STATE_COMMON } else { D3D12_RESOURCE_STATE_RENDER_TARGET };
                let mut made: Option<ID3D12Resource> = None;
                card.device
                    .CreatePlacedResource(&heap, offsets[i], d, state, None, &mut made)
                    .unwrap_or_else(|e| panic!("member {i} placed at {:#x}: {e}", offsets[i]));
                assert!(made.is_some());
            }
        }
    }
}
