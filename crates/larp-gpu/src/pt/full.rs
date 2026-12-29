//! C3PT: the level `full` (docs/topics/path-tracing.md "Full"): how its passes are made and recorded: six programs
//! (`shaders/replace/c397000000000002` to `...07`, what they share in `path_tracing.hlsli`) with one root signature, the
//! memory they keep from frame to frame, and what they count.
//!
//! Where it stands, and what barriers its light needs: as [`super::pass`]. The second of the programs reads the title's
//! materials by their slots, so it runs with the title's own descriptor heap; the others have one of ours.
//!
//! From Tequila (GPL-3.0-or-later), its path tracing by thefrizzynero and recompdev, after larp-more-better 0.9.0
//! (GPL-3.0-or-later): the order of the passes, their numbers and what the memory holds. The code is ours.

use std::sync::Mutex;

use windows::Win32::Graphics::Direct3D12::*;

use super::kit::{COPY_EACH, Counter, Made, Source, Views, code, pipeline, views};
use super::pass::Scene;
use crate::host::{Host, HostList};

/// The programs, in the order they run.
pub(super) const PROGRAMS: [&str; 6] =
    ["c397000000000002", "c397000000000003", "c397000000000004", "c397000000000005", "c397000000000006", "c397000000000007"];
/// Their names in the card's times, and which runs with the title's heap.
const NAMES: [&str; 6] = [
    "path tracing: points",
    "path tracing: rays",
    "path tracing: time",
    "path tracing: space",
    "path tracing: write",
    "path tracing: cache",
];
const RAYS: usize = 1;
const CACHE: usize = 5;

/// The buffers read, at `t0` on, in this order; the textures, at `t16` on.
pub(super) const BUFFERS: usize = 16;
pub(super) const TEXTURES: usize = 5;
/// Of those, the ones that are others for the program of the rays: the near lamps' masks, their records, their colours and the
/// instances' short rows stand there in place of the exposure, the cache's table and light, and the last frame's view.
const RAYS_OWN: [usize; 4] = [1, 3, 4, 5];
/// The first of the buffers that lie in the materials' tables and records: their bytes are told ([`Frame::bytes`]).
const RECORDS: usize = 6;
pub(super) const TOLD: usize = 8;

/// The programs' constants, `cbuffer Frame` in `path_tracing.hlsli`.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Frame {
    pub(super) size: [u32; 2],
    pub(super) blocks: [u32; 2],
    pub(super) frame: u32,
    pub(super) flags: u32,
    pub(super) past_16: [u32; 2],
    /// Of the buffers from [`RECORDS`] on.
    pub(super) bytes: [u32; TOLD],
    pub(super) to_sun: [f32; 3],
    pub(super) reach: f32,
    pub(super) sun: [f32; 3],
    pub(super) firefly: f32,
    pub(super) other_albedo: f32,
    pub(super) cone: f32,
    pub(super) cells: u32,
    pub(super) sh_bytes: u32,
    /// Of the rays' own buffers, and what each begins past 16, four bits each.
    pub(super) bytes_own: [u32; RAYS_OWN.len()],
    pub(super) past_own: u32,
    pub(super) unused: [u32; 3],
    /// By material bin.
    pub(super) known: [super::classes::Layout; super::classes::BINS],
}
const _: () = assert!(size_of::<Frame>() == 144 + 16 * super::classes::BINS && size_of::<Frame>() <= 65536);

pub(super) const F_PLAIN: u32 = 1;
pub(super) const F_SUN: u32 = 2;
const F_HISTORY: u32 = 4;
const F_FAR: u32 = 8;
pub(super) const F_SCENE: u32 = 16;
pub(super) const F_LAMPS: u32 = 32;
pub(super) const F_WORLD: u32 = 64;
pub(super) const F_COLOUR: u32 = 128;
pub(super) const F_TIME: u32 = 256;
pub(super) const F_SPACE: u32 = 512;
pub(super) const F_CACHE: u32 = 1024;
/// The lamps about the camera; [`F_LAMPS`]: the grid's.
pub(super) const F_NEAR_LAMPS: u32 = 2048;
/// What a trial switches: the memory made with one set of parts is not gone on with under another.
const PARTS: u32 = F_SUN | F_LAMPS | F_NEAR_LAMPS | F_COLOUR | F_TIME | F_SPACE | F_CACHE;

impl Frame {
    /// Tequila's numbers: rays of 10 km, a strike's light at most eight times the pixel's own; and ours: a grey of 0.3 where
    /// the material's colour is not known (as `contact`), a texture's level for a ray 0.05 wide a metre.
    pub(super) fn new(size: [u32; 2], plain: bool) -> Self {
        Frame {
            size,
            blocks: size.map(|n| n.div_ceil(2)),
            frame: 0,
            flags: if plain { F_PLAIN } else { 0 },
            past_16: [0; 2],
            bytes: [0; TOLD],
            to_sun: [0.0; 3],
            reach: 10_000.0,
            sun: [0.0; 3],
            firefly: 8.0,
            other_albedo: 0.3,
            cone: 0.05,
            cells: 0,
            sh_bytes: 0,
            bytes_own: [0; RAYS_OWN.len()],
            past_own: 0,
            unused: [0; 3],
            known: [[0; 4]; super::classes::BINS],
        }
    }
}

/// What the programs count (`N_...` in `path_tracing.hlsli`): of one block in 256; `pixels` to `after` of one pixel in 256.
pub(super) const COUNTS: [&str; 38] = [
    "blocks", "rays", "near", "far", "colour", "class", "stale", "bad", "no_record", "sun", "lamps", "lamp", "cached", "outside",
    "unlit", "means", "sky", "clamped", "kept", "new", "age", "neighbours", "blocked", "pixels", "stock", "before", "after", "gone",
    "past", "dark", "close", "within", "lamped", "near_cell", "asked", "layered", "ground", "withheld",
];
/// Behind them, by material bin: the strikes of `class`.
pub(super) const COUNTED: usize = COUNTS.len() + super::classes::BINS;

/// A block's bytes in the work's buffer (its point, two strikes, its light), and a kept strike's.
const WORK_BYTES: u64 = 16 + 2 * 28 + 4;
const KEPT_BYTES: u64 = 32;
/// The view a frame's strikes were kept in, behind the last of them.
const VIEW_BYTES: u64 = 64;
/// The radiance cache.
const CACHE_ENTRIES: u32 = 1 << 20;
const CACHE_ENTRY: u64 = 32;

/// The root parameters: 2 constant buffers, 19 shader resources, 8 unordered, a table: 59 of a signature's 64 dwords.
const P_FRAME: u32 = 0;
const P_RESOLVE: u32 = 1;
const P_BUFFERS: u32 = 2;
const P_NEAR: u32 = P_BUFFERS + BUFFERS as u32;
const P_FAR: u32 = P_NEAR + 1;
const P_SHIFTS: u32 = P_FAR + 1;
const P_UAVS: u32 = P_SHIFTS + 1;
const UAVS: usize = 8;
const P_TABLE: u32 = P_UAVS + UAVS as u32;

fn root(device: &ID3D12Device) -> windows::core::Result<ID3D12RootSignature> {
    let range = |kind, count, register, at| D3D12_DESCRIPTOR_RANGE1 {
        RangeType: kind,
        NumDescriptors: count,
        BaseShaderRegister: register,
        RegisterSpace: 0,
        Flags: D3D12_DESCRIPTOR_RANGE_FLAG_DATA_VOLATILE,
        OffsetInDescriptorsFromTableStart: at,
    };
    let ranges =
        [range(D3D12_DESCRIPTOR_RANGE_TYPE_SRV, TEXTURES as u32, 16, 0), range(D3D12_DESCRIPTOR_RANGE_TYPE_UAV, 2, 0, TEXTURES as u32)];
    let view = |kind, register, space| D3D12_ROOT_PARAMETER1 {
        ParameterType: kind,
        Anonymous: D3D12_ROOT_PARAMETER1_0 {
            Descriptor: D3D12_ROOT_DESCRIPTOR1 {
                ShaderRegister: register,
                RegisterSpace: space,
                Flags: D3D12_ROOT_DESCRIPTOR_FLAG_DATA_VOLATILE,
            },
        },
        ShaderVisibility: D3D12_SHADER_VISIBILITY_ALL,
    };
    let (cbv, srv, uav) = (D3D12_ROOT_PARAMETER_TYPE_CBV, D3D12_ROOT_PARAMETER_TYPE_SRV, D3D12_ROOT_PARAMETER_TYPE_UAV);
    let mut parameters = vec![view(cbv, 0, 0), view(cbv, 1, 0)];
    parameters.extend((0..BUFFERS as u32).map(|i| view(srv, i, 0)));
    parameters.extend([view(srv, 0, 1), view(srv, 1, 1), view(srv, 253, 1)]);
    parameters.extend((0..UAVS as u32).map(|i| view(uav, i, 1)));
    parameters.push(D3D12_ROOT_PARAMETER1 {
        ParameterType: D3D12_ROOT_PARAMETER_TYPE_DESCRIPTOR_TABLE,
        Anonymous: D3D12_ROOT_PARAMETER1_0 {
            DescriptorTable: D3D12_ROOT_DESCRIPTOR_TABLE1 {
                NumDescriptorRanges: ranges.len() as u32,
                pDescriptorRanges: ranges.as_ptr(),
            },
        },
        ShaderVisibility: D3D12_SHADER_VISIBILITY_ALL,
    });
    debug_assert_eq!(parameters.len(), P_TABLE as usize + 1);
    let sampler = |register, how| D3D12_STATIC_SAMPLER_DESC {
        Filter: D3D12_FILTER_MIN_MAG_MIP_LINEAR,
        AddressU: how,
        AddressV: how,
        AddressW: how,
        MaxAnisotropy: 1,
        ComparisonFunc: D3D12_COMPARISON_FUNC_ALWAYS,
        MaxLOD: f32::MAX,
        ShaderRegister: register,
        ShaderVisibility: D3D12_SHADER_VISIBILITY_ALL,
        ..Default::default()
    };
    let samplers = [sampler(0, D3D12_TEXTURE_ADDRESS_MODE_CLAMP), sampler(1, D3D12_TEXTURE_ADDRESS_MODE_WRAP)];
    Ok(crate::pipeline::host::root_signature(device, &parameters, &samplers, true)?.0)
}

/// What is made once.
struct Kit {
    root: ID3D12RootSignature,
    pipelines: [ID3D12PipelineState; PROGRAMS.len()],
    counts: Counter<COUNTED>,
}
// SAFETY: D3D12 objects are free-threaded.
unsafe impl Send for Kit {}
// SAFETY: as above.
unsafe impl Sync for Kit {}

static KIT: Made<Kit> = Made::new();

/// Starts making the programs, on a thread of its own.
pub(super) fn prepare() {
    KIT.prepare("the programs of `full`", || {
        let mut codes = Vec::new();
        for number in PROGRAMS {
            codes.push(code(number)?);
        }
        make(&codes)
    });
}

/// Whether the programs are there: not yet, or never.
pub(super) fn ready() -> Result<bool, ()> {
    KIT.ready()
}

/// The programs made now, on this thread, from their `codes` (tests).
#[cfg(test)]
pub(super) fn made_now(codes: &[&[u8]]) {
    KIT.now(|| make(codes));
}

fn make(codes: &[&[u8]]) -> Result<Kit, String> {
    let host = crate::host::host().ok_or("no host device")?;
    let root = root(&host.device).map_err(|e| format!("the root signature: {e}"))?;
    let mut pipelines = Vec::new();
    for (code, name) in codes.iter().zip(NAMES) {
        pipelines.push(pipeline(&host.device, &root, code).map_err(|e| format!("{name}: {e}"))?);
    }
    let pipelines: [ID3D12PipelineState; PROGRAMS.len()] = pipelines.try_into().map_err(|_| "a program is missing")?;
    Ok(Kit { root, pipelines, counts: Counter::make(host, "path tracing's counts (full)")? })
}

/// What is kept from frame to frame, for a picture of one size.
struct Store {
    size: [u32; 2],
    work: ID3D12Resource,
    /// The strikes kept in a frame and in the one before, by turns.
    kept: [ID3D12Resource; 2],
    cache: ID3D12Resource,
    /// Passes so far; the title's frame of the last one, and its parts.
    passes: u32,
    at: u64,
    parts: u32,
}
// SAFETY: D3D12 objects are free-threaded.
unsafe impl Send for Store {}

static STORE: Mutex<Option<Store>> = Mutex::new(None);

impl Store {
    fn make(host: &Host, size: [u32; 2]) -> Option<Store> {
        let blocks = size.map(|n| u64::from(n.div_ceil(2))).iter().product::<u64>();
        let buffer = |bytes: u64, name: &'static str| {
            let buffer = host.uav_buffer(crate::hostmem::Pool::RayTracing, bytes)?;
            crate::host::name(&buffer, || name.into());
            Some(buffer)
        };
        let store = Store {
            size,
            work: buffer(WORK_BYTES * blocks, "path tracing's blocks")?,
            kept: [
                buffer(KEPT_BYTES * blocks + VIEW_BYTES, "path tracing's kept strikes")?,
                buffer(KEPT_BYTES * blocks + VIEW_BYTES, "path tracing's kept strikes")?,
            ],
            cache: buffer(CACHE_ENTRY * u64::from(CACHE_ENTRIES), "path tracing's radiance cache")?,
            passes: 0,
            at: 0,
            parts: 0,
        };
        tracing::info!(
            "path tracing: {:.0} MB of card memory for {} x {} pixels",
            bytes(size) as f64 / (1 << 20) as f64,
            size[0],
            size[1]
        );
        Some(store)
    }
}

/// The card memory the level takes for a picture.
fn bytes(size: [u32; 2]) -> u64 {
    let blocks = size.map(|n| u64::from(n.div_ceil(2))).iter().product::<u64>();
    (WORK_BYTES + 2 * KEPT_BYTES) * blocks + 2 * VIEW_BYTES + CACHE_ENTRY * u64::from(CACHE_ENTRIES)
}

/// Whether the strikes kept at the title's frame `last`, with `parts`, are those of the frame before `now`.
pub(super) fn goes_on(passes: u32, (last, had): (u64, u32), (now, parts): (u64, u32)) -> bool {
    passes > 0 && last + 1 == now && had & PARTS == parts & PARTS
}

/// The memory is let go: the level is off, and lists that still name it hold it.
pub(super) fn forget() {
    *STORE.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

/// The passes of one frame.
pub(super) struct Call<'a> {
    pub(super) set: Frame,
    /// The title's frame.
    pub(super) now: u64,
    /// The resolve's constants: a card address on 256 bytes.
    pub(super) resolve: u64,
    /// The buffers' card addresses, on 4 bytes, and their bytes; 0: none.
    pub(super) buffers: [(u64, u64); BUFFERS],
    /// Likewise the rays' own ([`RAYS_OWN`]).
    pub(super) rays: [(u64, u64); RAYS_OWN.len()],
    pub(super) textures: [Source<'a>; TEXTURES],
    /// Whether the last frame's view and the motion are there.
    pub(super) before: bool,
    pub(super) near: Scene,
    /// The far structure and its instances.
    pub(super) far: Option<(u64, u64)>,
    /// The title's descriptor heaps, and its table of raw views' shifts; without them no material is read.
    pub(super) title: Option<(&'a [Option<ID3D12DescriptorHeap>], u64)>,
    pub(super) light: Source<'a>,
    /// The barriers that make the light writable, and readable again.
    pub(super) around: [crate::barriers::Texture; 2],
}

/// What a frame's passes had.
pub(super) struct Done {
    pub(super) history: bool,
}

impl Call<'_> {
    /// Records the passes on `list`. It leaves the list's heaps, compute root signature and pipeline changed: the caller has
    /// the title's set again. Nothing is recorded where it fails.
    pub(super) fn record(mut self, list: &HostList) -> Result<Done, &'static str> {
        let kit = KIT.get().ok_or("its programs are not made")?;
        let host = crate::host::host().ok_or("no host device")?;
        let zeros = crate::shadow::zeros().ok_or("no buffer of zeros")?;
        let plain = self.set.flags & F_PLAIN != 0;

        let mut kept = STORE.lock().unwrap_or_else(|e| e.into_inner());
        if kept.as_ref().is_none_or(|s| s.size != self.set.size) {
            *kept = None;
            *kept = Some(Store::make(host, self.set.size).ok_or("no card memory for its blocks")?);
        }
        let store = kept.as_mut().ok_or("no card memory for its blocks")?;

        if self.title.is_none() {
            self.set.flags &= !F_SCENE;
        }
        if self.far.is_some() {
            self.set.flags |= F_FAR;
        }
        let history = self.before && goes_on(store.passes, (store.at, store.parts), (self.now, self.set.flags));
        if history {
            self.set.flags |= F_HISTORY;
        }
        self.set.frame = store.passes.wrapping_add(1);
        let there = |(address, _): (u64, u64)| if address == 0 { zeros } else { address };
        let addresses = self.buffers.map(there);
        self.set.past_16 = past_16(&addresses);
        self.set.bytes = std::array::from_fn(|i| told_bytes(self.buffers[RECORDS + i]));
        let rays_own = self.rays.map(there);
        self.set.past_own = rays_own.iter().enumerate().fold(0, |all, (i, a)| all | ((a & 15) as u32) << (4 * i));
        self.set.bytes_own = self.rays.map(told_bytes);

        let (constants, to) = list.scratch((size_of::<Frame>() as u64).next_multiple_of(256)).ok_or("no memory for its constants")?;
        // SAFETY: upload memory of that many bytes, the list's own until its reset.
        unsafe { to.cast::<Frame>().write_unaligned(self.set) };
        let Views { lent, heap, table } = views(&host.device, list, &self.textures, self.light, plain)?;
        (store.passes, store.at, store.parts) = (store.passes.wrapping_add(1), self.now, self.set.flags);
        let turn = (store.passes % 2) as usize;
        let (now, before) = (&store.kept[turn], &store.kept[1 - turn]);
        for buffer in [&store.work, now, before, &store.cache] {
            list.keep(buffer);
        }

        // SAFETY: live buffers.
        let ours = unsafe { [&store.work, now, before, &store.cache].map(|b| b.GetGPUVirtualAddress()) };
        let far = self.far.unwrap_or((self.near.structure, self.near.instances));
        let uavs: [u64; UAVS] =
            [self.near.pool, self.near.instances, far.1, kit.counts.address(), ours[0], ours[1], ours[2], ours[3]];
        let shifts = self.title.map_or(zeros, |(_, shifts)| shifts);
        let own_heap = [Some(heap)];
        // For the program of the rays, or for the others.
        let set_for = |rays: bool| {
            let l = &list.list;
            let title = self.title.filter(|_| rays).map(|(heaps, _)| heaps);
            // SAFETY: an open list; live objects, all held by the list (the kit as long as the program runs); the addresses
            // lie in buffers the list holds. A root signature that indexes the heap is set after it.
            unsafe {
                l.SetDescriptorHeaps(title.unwrap_or(&own_heap));
                l.SetComputeRootSignature(&kit.root);
                l.SetComputeRootConstantBufferView(P_FRAME, constants);
                l.SetComputeRootConstantBufferView(P_RESOLVE, self.resolve);
                for (i, address) in addresses.iter().enumerate() {
                    let own = RAYS_OWN.iter().position(|own| rays && *own == i).map(|own| rays_own[own]);
                    l.SetComputeRootShaderResourceView(P_BUFFERS + i as u32, own.unwrap_or(*address) & !15);
                }
                l.SetComputeRootShaderResourceView(P_NEAR, self.near.structure);
                l.SetComputeRootShaderResourceView(P_FAR, far.0);
                l.SetComputeRootShaderResourceView(P_SHIFTS, shifts);
                for (i, address) in uavs.iter().enumerate() {
                    l.SetComputeRootUnorderedAccessView(P_UAVS + i as u32, *address);
                }
                if title.is_none() {
                    l.SetComputeRootDescriptorTable(P_TABLE, table);
                }
            }
        };

        let [there, back] = self.around;
        let eighths = |n: [u32; 2]| [n[0].div_ceil(8), n[1].div_ceil(8), 1];
        let mut set = None;
        crate::barriers::record_textures(&list.list, &[there]);
        for (i, (pipeline, name)) in kit.pipelines.iter().zip(NAMES).enumerate() {
            if i == CACHE && self.set.flags & F_CACHE == 0 {
                continue;
            }
            let [x, y, z] = match i {
                CACHE => [CACHE_ENTRIES / 64, 1, 1],
                _ if i == CACHE - 1 => eighths(self.set.size),
                _ => eighths(self.set.blocks),
            };
            crate::cardzones::own(list, name);
            if set.replace(i == RAYS) != Some(i == RAYS) {
                set_for(i == RAYS);
            }
            // SAFETY: as above; everything the program reads is set.
            unsafe {
                crate::barriers::before_compute(list);
                let l = &list.list;
                l.SetPipelineState(pipeline);
                l.Dispatch(x, y, z);
            }
        }
        crate::barriers::record_textures(&list.list, &[back]);
        list.hold(Box::new(lent));
        if u64::from(store.passes).is_multiple_of(COPY_EACH) || cfg!(test) {
            kit.counts.copy_back(list);
        }
        Ok(Done { history })
    }
}

/// A buffer's bytes, as the programs are told them.
fn told_bytes((_, bytes): (u64, u64)) -> u32 {
    bytes.min(u64::from(u32::MAX)) as u32
}

/// The bytes each buffer begins past 16, four bits each: a root view stands on 16.
pub(super) fn past_16(addresses: &[u64; BUFFERS]) -> [u32; 2] {
    let mut all = [0; 2];
    for (i, a) in addresses.iter().enumerate() {
        all[i / 8] |= ((a & 15) as u32) << (4 * (i % 8));
    }
    all
}

pub(super) fn passes() -> u32 {
    STORE.lock().unwrap_or_else(|e| e.into_inner()).as_ref().map_or(0, |s| s.passes)
}

/// The counts since the start, as the last copy the card is done with has them.
pub(super) fn landed() -> [u32; COUNTED] {
    KIT.get().map_or([0; COUNTED], |kit| kit.counts.landed())
}

/// The material bins whose strikes had no colour because their class is not known, those with the most first, by what their
/// programs are called: what `classes.txt` is to learn next. And what all of them add up to where that is not `class`.
fn unknown(all: &[u32; COUNTED], class: f64, strikes: f64) -> String {
    let mut bins: Vec<(usize, u32)> = all[COUNTS.len()..].iter().copied().enumerate().filter(|b| b.1 > 0).collect();
    bins.sort_by_key(|&(bin, n)| (std::cmp::Reverse(n), bin));
    let sum = bins.iter().map(|b| f64::from(b.1)).sum::<f64>();
    let part = |&(bin, n): &(usize, u32)| {
        let name = super::classes::name(bin).unwrap_or("no program yet");
        format!("{name} ({bin}) {:.1}%", 100.0 * f64::from(n) / strikes.max(1.0))
    };
    let mut parts: Vec<String> = bins.iter().take(6).map(part).collect();
    if sum != class {
        parts.push(format!("in all {sum} of {class}"));
    }
    if parts.is_empty() { "none".to_owned() } else { parts.join(", ") }
}

/// The counts of a window, for the line.
pub(super) fn told(all: [u32; COUNTED]) -> String {
    let n = |name: &str| COUNTS.iter().position(|c| *c == name).map_or(0.0, |i| f64::from(all[i]));
    let of = |part: f64, all: f64| if all > 0.0 { 100.0 * part / all } else { 0.0 };
    let (blocks, rays, strikes) = (n("blocks"), n("rays"), n("near") + n("far"));
    let (pixels, asked) = (n("pixels"), n("cached") + n("outside") + n("unlit"));
    let in_cells = n("lamped") + n("near_cell");
    let shown = pixels + n("stock");
    let mean = |sum: f64| if shown > 0.0 { sum / 256.0 / shown } else { 0.0 };
    let old = n("kept");
    format!(
        "blocks={blocks} rays={rays}: near_structure={:.1}% far_structure={:.1}% sky={:.1}%, within 8 m {:.1}%, within 10 cm {:.1}%; \
         of the strikes colour={:.1}% (of layers={:.1}% the ground's={:.1}%; class={:.1}% stale={:.1}% bad={:.1}% no_record={:.1}%) \
         sun={:.1}% lamp_cells={:.1}% near_lamp_cells={:.1}% lamps_asked={:.1} lamps={:.1}% \
         lamp_lit={:.1}% withheld={:.1}% cached={:.1}% (dark={:.1}% outside={:.1}% unlit={:.1}%, of it no_probe={:.1}% past_end={:.1}%) \
         means={:.1}% clamped={:.1}%; history: kept={:.1}% new={:.1}% count={:.1}, neighbours={:.2} blocked={:.2}; pixels={pixels} \
         stock={}; the light's mean {:.4} -> {:.4}; classes not known: {}",
        of(n("near"), rays),
        of(n("far"), rays),
        of(n("sky"), rays),
        of(n("within"), rays),
        of(n("close"), rays),
        of(n("colour"), strikes),
        of(n("layered"), strikes),
        of(n("ground"), strikes),
        of(n("class"), strikes),
        of(n("stale"), strikes),
        of(n("bad"), strikes),
        of(n("no_record"), strikes),
        of(n("sun"), strikes),
        of(n("lamped"), strikes),
        of(n("near_cell"), strikes),
        if in_cells > 0.0 { n("asked") / in_cells } else { 0.0 },
        of(n("lamps"), strikes),
        of(n("lamp"), strikes),
        of(n("withheld"), strikes),
        of(n("cached"), asked),
        of(n("dark"), asked),
        of(n("outside"), asked),
        of(n("unlit"), asked),
        of(n("gone"), asked),
        of(n("past"), asked),
        of(n("means"), strikes),
        of(n("clamped"), rays),
        of(old, blocks),
        of(n("new"), blocks),
        if old > 0.0 { n("age") / old } else { 0.0 },
        if blocks > 0.0 { n("neighbours") / blocks } else { 0.0 },
        if blocks > 0.0 { n("blocked") / blocks } else { 0.0 },
        n("stock"),
        mean(n("before")),
        mean(n("after")),
        unknown(&all, n("class"), strikes),
    )
}
