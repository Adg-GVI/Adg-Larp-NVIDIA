//! CGBJ C3RAW: how the raw reflections' programs (`super::shaders`) are recorded: one root
//! signature for all of them, descriptor heaps lent to a list until it has run, the ledger and the
//! planes.
//!
//! The ledger and the planes are only ever read and written through unordered access, so they need
//! no state: a barrier for all of it stands before each pass ([`Call::record`]). What the title
//! has bound is read through views made of the title's own descriptions
//! (`crate::descriptor::host` `make`), at the title's own dispatch, where its layouts allow it.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
use std::sync::{Arc, Mutex, OnceLock};

use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::core::s;

use super::shaders::{self, COUNTS, COUNTS_AT, KINDS, Kind, LEDGER_BYTES, PLANES, PLANES_UAV, SCALES, SET_WORDS, SRVS, Set, TOLD, UAVS};
use crate::descriptor::View;
use crate::host::HostList;

const READ: D3D12_RESOURCE_STATES =
    D3D12_RESOURCE_STATES(D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE.0 | D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE.0);
/// The ledger's copies read back in turn.
const COPIES: usize = 8;

/// What is made once.
struct Kit {
    root: ID3D12RootSignature,
    pipelines: Vec<ID3D12PipelineState>,
    ledger: ID3D12Resource,
    copies: ID3D12Resource,
    /// The copies' bytes, mapped as long as the program runs.
    mapped: usize,
}
// SAFETY: D3D12 objects are free-threaded; the mapped bytes are read only where the card is done
// with them ([`landed`]).
unsafe impl Send for Kit {}
// SAFETY: as above.
unsafe impl Sync for Kit {}

static KIT: OnceLock<Result<Kit, String>> = OnceLock::new();
static STARTED: AtomicBool = AtomicBool::new(false);

/// Starts making the programs, on a thread of its own.
pub(super) fn prepare() {
    if KIT.get().is_some() || STARTED.swap(true, Relaxed) {
        return;
    }
    let make = || {
        let _ = KIT.set(make());
    };
    if std::thread::Builder::new().name("larp-rr-raw-compile".into()).spawn(make).is_err() {
        let _ = KIT.set(Err("no thread to make them on".to_owned()));
    }
}

/// Whether the programs are there: not yet, or why they never will be.
pub(super) fn ready() -> Result<bool, &'static str> {
    match KIT.get() {
        None => Ok(false),
        Some(Ok(_)) => Ok(true),
        Some(Err(why)) => Err(why),
    }
}

/// The programs made now, on this thread (tests).
#[cfg(test)]
pub(super) fn made_now() {
    if let Err(why) = KIT.get_or_init(make) {
        panic!("{why}");
    }
}

fn make() -> Result<Kit, String> {
    let host = crate::host::host().ok_or("no host device")?;
    let device = &host.device;
    let mut root = None;
    let mut pipelines = Vec::with_capacity(KINDS.len());
    for (kind, _, own) in KINDS {
        let failed = |e| format!("{kind:?}: {e}");
        let code = crate::host::compile(&shaders::source(own), s!("main"), s!("cs_5_1")).map_err(failed)?;
        // SAFETY: the code's own bytes, the root signature inside it (the same in every one);
        // plain creations.
        unsafe {
            if root.is_none() {
                root = Some(device.CreateRootSignature::<ID3D12RootSignature>(0, &code).map_err(failed)?);
            }
            let desc = D3D12_COMPUTE_PIPELINE_STATE_DESC {
                pRootSignature: std::mem::transmute_copy(&root),
                CS: D3D12_SHADER_BYTECODE { pShaderBytecode: code.as_ptr().cast(), BytecodeLength: code.len() },
                ..Default::default()
            };
            pipelines.push(device.CreateComputePipelineState::<ID3D12PipelineState>(&desc).map_err(failed)?);
        }
    }
    let pool = crate::hostmem::Pool::Reconstruction;
    let ledger = host.uav_buffer(pool, LEDGER_BYTES).ok_or("no buffer for the ledger")?;
    crate::host::name(&ledger, || "raw reflections' ledger".into());
    let copies = host.read_back_buffer(pool, LEDGER_BYTES * COPIES as u64).ok_or("no buffer for the ledger's copies")?;
    let mut mapped = std::ptr::null_mut();
    // SAFETY: a readback buffer of ours, never unmapped.
    unsafe { copies.Map(0, None, Some(&mut mapped)) }.map_err(|e| format!("the ledger's copies: {e}"))?;
    tracing::info!("raw reflections: their {} programs are made", KINDS.len());
    Ok(Kit { root: root.ok_or("no root signature")?, pipelines, ledger, copies, mapped: mapped as usize })
}

/// The texture array of what is taken, a word a pixel and plane.
pub(super) struct Planes {
    pub(super) texture: ID3D12Resource,
    pub(super) size: [u32; 2],
}
// SAFETY: D3D12 objects are free-threaded.
unsafe impl Send for Planes {}
// SAFETY: as above.
unsafe impl Sync for Planes {}

static PLANES_NOW: Mutex<Option<Arc<Planes>>> = Mutex::new(None);

/// The planes for a scene of `size`: those there are, else new ones.
fn planes(size: [u32; 2]) -> Result<Arc<Planes>, &'static str> {
    let mut now = PLANES_NOW.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(planes) = now.as_ref()
        && planes.size == size
    {
        return Ok(planes.clone());
    }
    let texture = texture(size, DXGI_FORMAT_R32_UINT, PLANES.len() as u16, D3D12_RESOURCE_STATE_UNORDERED_ACCESS)?;
    crate::host::name(&texture, || "raw reflections' planes".into());
    let made = Arc::new(Planes { texture, size });
    let old = now.replace(made.clone());
    drop(now);
    drop(old);
    Ok(made)
}

/// The planes go (each list that names them holds a share until it has run).
pub(super) fn clear() {
    let old = PLANES_NOW.lock().unwrap_or_else(|e| e.into_inner()).take();
    drop(old);
}

pub(super) fn texture(
    size: [u32; 2],
    format: DXGI_FORMAT,
    layers: u16,
    state: D3D12_RESOURCE_STATES,
) -> Result<ID3D12Resource, &'static str> {
    const NONE: &str = "no memory for the planes";
    if size.contains(&0) {
        return Err("no size");
    }
    let host = crate::host::host().ok_or("no host device")?;
    let desc = D3D12_RESOURCE_DESC {
        Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE2D,
        Width: u64::from(size[0]),
        Height: size[1],
        DepthOrArraySize: layers,
        MipLevels: 1,
        Format: format,
        SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
        Flags: D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS,
        ..Default::default()
    };
    let heap = D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_DEFAULT, ..Default::default() };
    let mut made: Option<ID3D12Resource> = None;
    // SAFETY: plain creation into our own out value.
    unsafe { host.device.CreateCommittedResource(&heap, D3D12_HEAP_FLAG_NONE, &desc, state, None, &mut made) }
        .map_err(|_| NONE)?;
    let made = made.ok_or(NONE)?;
    crate::hostmem::committed(crate::hostmem::Pool::Reconstruction, &heap, &made);
    Ok(made)
}

/// A descriptor heap for one pass, taken back when the list that names it has run.
struct Lent(Option<ID3D12DescriptorHeap>);
// SAFETY: D3D12 objects are free-threaded.
unsafe impl Send for Lent {}

static FREE: Mutex<Vec<Lent>> = Mutex::new(Vec::new());
/// Heaps made, for the ten second line.
pub(super) static HEAPS: AtomicU64 = AtomicU64::new(0);

impl Lent {
    fn take(device: &ID3D12Device) -> Option<(Lent, ID3D12DescriptorHeap)> {
        let free = FREE.lock().unwrap_or_else(|e| e.into_inner()).pop();
        let lent = match free {
            Some(lent) => lent,
            None => {
                HEAPS.fetch_add(1, Relaxed);
                let desc = D3D12_DESCRIPTOR_HEAP_DESC {
                    Type: D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV,
                    NumDescriptors: (SRVS + UAVS) as u32,
                    Flags: D3D12_DESCRIPTOR_HEAP_FLAG_SHADER_VISIBLE,
                    NodeMask: 0,
                };
                // SAFETY: plain creation.
                Lent(Some(unsafe { device.CreateDescriptorHeap(&desc) }.ok()?))
            }
        };
        let heap = lent.0.clone()?;
        Some((lent, heap))
    }
}

impl Drop for Lent {
    fn drop(&mut self) {
        if let Some(heap) = self.0.take() {
            FREE.lock().unwrap_or_else(|e| e.into_inner()).push(Lent(Some(heap)));
        }
    }
}

/// What a pass reads or writes.
#[derive(Clone, Copy, Default)]
pub(super) enum Source<'a> {
    #[default]
    None,
    /// As the title describes it.
    Title(&'a View),
    /// A whole texture, in this format.
    Ours(&'a ID3D12Resource, DXGI_FORMAT),
}

/// The title's own dispatch at which a pass runs, where it read its groups from memory: the
/// addresses of its record and of its count of records.
#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub(crate) struct Gate {
    pub(crate) record: Option<u64>,
    pub(crate) count: Option<u64>,
}

/// One pass.
pub(super) struct Call<'a> {
    pub(super) kind: Kind,
    pub(super) set: Set,
    /// The title's constants at `b1` and `b2`: host addresses.
    pub(super) constants: [Option<u64>; 2],
    pub(super) gate: Gate,
    pub(super) srvs: [Source<'a>; SRVS],
    pub(super) uavs: [Source<'a>; PLANES_UAV],
}

impl<'a> Call<'a> {
    pub(super) fn new(kind: Kind, set: Set) -> Call<'a> {
        Call { kind, set, constants: [None; 2], gate: Gate::default(), srvs: Default::default(), uavs: Default::default() }
    }

    /// Records the pass on `list` for `groups` thread groups. It leaves the list's heaps, compute
    /// root signature and pipeline changed: the caller has the title's set again. Nothing is
    /// recorded where it fails.
    pub(super) fn record(self, list: &HostList, groups: [u32; 2]) -> Result<(), &'static str> {
        let Some(Ok(kit)) = KIT.get() else { return Err("its programs are not made") };
        let device = &crate::host::host().ok_or("no host device")?.device;
        let zeros = crate::shadow::zeros().ok_or("no buffer of zeros")?;
        let planes = planes(self.set.render)?;
        let (lent, heap) = Lent::take(device).ok_or("no descriptor heap")?;
        // SAFETY: plain queries.
        let (step, cpu, gpu) = unsafe {
            (
                device.GetDescriptorHandleIncrementSize(D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV) as usize,
                heap.GetCPUDescriptorHandleForHeapStart(),
                heap.GetGPUDescriptorHandleForHeapStart(),
            )
        };
        let at = |i: usize| D3D12_CPU_DESCRIPTOR_HANDLE { ptr: cpu.ptr + i * step };
        // (A slot of a lent heap holds the view of the pass before: a null one where this has none.)
        let srv = |format| D3D12_SHADER_RESOURCE_VIEW_DESC {
            Format: format,
            ViewDimension: D3D12_SRV_DIMENSION_TEXTURE2D,
            Shader4ComponentMapping: D3D12_DEFAULT_SHADER_4_COMPONENT_MAPPING,
            Anonymous: D3D12_SHADER_RESOURCE_VIEW_DESC_0 { Texture2D: D3D12_TEX2D_SRV { MipLevels: 1, ..Default::default() } },
        };
        let uav = |format| D3D12_UNORDERED_ACCESS_VIEW_DESC {
            Format: format,
            ViewDimension: D3D12_UAV_DIMENSION_TEXTURE2D,
            Anonymous: D3D12_UNORDERED_ACCESS_VIEW_DESC_0 { Texture2D: D3D12_TEX2D_UAV::default() },
        };
        for (i, source) in self.srvs.iter().enumerate() {
            match *source {
                // SAFETY: a null view into a slot of our heap, which no list still to run reads.
                Source::None => unsafe {
                    device.CreateShaderResourceView(None::<&ID3D12Resource>, Some(&srv(DXGI_FORMAT_R32_FLOAT)), at(i));
                },
                Source::Title(view) => {
                    let (kept, _) = crate::descriptor::host::make(view, at(i)).ok_or("a view the title reads is not made")?;
                    list.keep(&kept.ok_or("a view the title reads has no texture")?);
                }
                Source::Ours(texture, format) => {
                    // SAFETY: as above, of a live texture.
                    unsafe { device.CreateShaderResourceView(texture, Some(&srv(format)), at(i)) };
                    list.keep(texture);
                }
            }
        }
        for (i, source) in self.uavs.iter().enumerate() {
            match *source {
                // SAFETY: as above.
                Source::None => unsafe {
                    device.CreateUnorderedAccessView(
                        None::<&ID3D12Resource>,
                        None::<&ID3D12Resource>,
                        Some(&uav(DXGI_FORMAT_R32_FLOAT)),
                        at(SRVS + i),
                    );
                },
                Source::Title(view) => {
                    let (kept, _) =
                        crate::descriptor::host::make(view, at(SRVS + i)).ok_or("a view the title writes is not made")?;
                    list.keep(&kept.ok_or("a view the title writes has no texture")?);
                }
                Source::Ours(texture, format) => {
                    // SAFETY: as above.
                    unsafe { device.CreateUnorderedAccessView(texture, None::<&ID3D12Resource>, Some(&uav(format)), at(SRVS + i)) };
                    list.keep(texture);
                }
            }
        }
        let desc = D3D12_UNORDERED_ACCESS_VIEW_DESC {
            Format: DXGI_FORMAT_R32_UINT,
            ViewDimension: D3D12_UAV_DIMENSION_TEXTURE2DARRAY,
            Anonymous: D3D12_UNORDERED_ACCESS_VIEW_DESC_0 {
                Texture2DArray: D3D12_TEX2D_ARRAY_UAV { ArraySize: PLANES.len() as u32, ..Default::default() },
            },
        };
        let mut set = self.set;
        set.gate = if self.gate.record.is_some() { shaders::GATE_RECORD } else { 0 }
            | if self.gate.count.is_some() { shaders::GATE_COUNT } else { 0 };
        // SAFETY: an open list; live objects, all held by the list (the kit as long as the program
        // runs); the constants are words of ours.
        unsafe {
            device.CreateUnorderedAccessView(&planes.texture, None::<&ID3D12Resource>, Some(&desc), at(SRVS + PLANES_UAV));
            crate::cardzones::own(list, KINDS[self.kind as usize].1);
            crate::barriers::before_compute(list);
            let l = &list.list;
            l.SetDescriptorHeaps(&[Some(heap)]);
            l.SetComputeRootSignature(&kit.root);
            l.SetPipelineState(&kit.pipelines[self.kind as usize]);
            l.SetComputeRoot32BitConstants(0, SET_WORDS as u32, std::ptr::from_ref(&set).cast(), 0);
            l.SetComputeRootConstantBufferView(1, self.constants[0].unwrap_or(zeros));
            l.SetComputeRootConstantBufferView(2, self.constants[1].unwrap_or(zeros));
            l.SetComputeRootShaderResourceView(3, self.gate.record.unwrap_or(zeros));
            l.SetComputeRootShaderResourceView(4, self.gate.count.unwrap_or(zeros));
            l.SetComputeRootUnorderedAccessView(5, kit.ledger.GetGPUVirtualAddress());
            l.SetComputeRootDescriptorTable(6, gpu);
            l.Dispatch(groups[0], groups[1], 1);
        }
        list.hold(Box::new(lent));
        list.hold(Box::new(planes));
        Ok(())
    }
}

/// Outputs of the guides' decode go from [`READ`] to unordered access, or back (`done`).
pub(super) fn written(list: &HostList, outputs: &[&ID3D12Resource], done: bool) {
    let uav = D3D12_RESOURCE_STATE_UNORDERED_ACCESS;
    let (from, to) = if done { (uav, READ) } else { (READ, uav) };
    let barriers: Vec<_> = outputs.iter().map(|o| crate::host::transition(o, from, to)).collect();
    // SAFETY: an open list and live textures of ours, in the state named.
    unsafe { list.list.ResourceBarrier(&barriers) };
}

/// The ledger's copies: how many were recorded, and the last one the card is done with.
static COPIED: AtomicU64 = AtomicU64::new(0);
static LANDED: AtomicU64 = AtomicU64::new(0);

/// Copy `.0` is there once the list that makes it is done.
struct Landing(u64);
impl Drop for Landing {
    fn drop(&mut self) {
        LANDED.fetch_max(self.0, Relaxed);
    }
}

/// Copies the ledger out, to be read by [`landed`].
pub(super) fn copy_back(list: &HostList) {
    let Some(Ok(kit)) = KIT.get() else { return };
    let n = COPIED.fetch_add(1, Relaxed) + 1;
    let (uav, source) = (D3D12_RESOURCE_STATE_UNORDERED_ACCESS, D3D12_RESOURCE_STATE_COPY_SOURCE);
    // SAFETY: an open list; the ledger was written through unordered access in it (which promotes
    // a buffer to that state) and is again below; the copies' place is one the card finished with
    // long ago.
    unsafe {
        let l = &list.list;
        l.ResourceBarrier(&[crate::host::transition(&kit.ledger, uav, source)]);
        l.CopyBufferRegion(&kit.copies, (n % COPIES as u64) * LEDGER_BYTES, &kit.ledger, 0, LEDGER_BYTES);
        l.ResourceBarrier(&[crate::host::transition(&kit.ledger, source, uav)]);
    }
    list.hold(Box::new(Landing(n)));
}

/// The ledger's counts and what the title's constants said ([`SCALES`]), as the last copy the card is done with has them,
/// and that copy's number (0: none yet).
pub(super) fn landed() -> (u64, [u32; COUNTS.len()], [f32; TOLD]) {
    let n = LANDED.load(Relaxed);
    let mut counts = [0; COUNTS.len()];
    let mut told = [0.0; TOLD];
    if n > 0
        && let Some(Ok(kit)) = KIT.get()
    {
        let base = kit.mapped + (n % COPIES as u64) as usize * LEDGER_BYTES as usize;
        // SAFETY: inside our mapped buffer; the card is done with this copy and comes to its place
        // again only [`COPIES`] copies later.
        let word = |at: usize| unsafe { ((base + 4 * at) as *const u32).read_volatile() };
        for (i, c) in counts.iter_mut().enumerate() {
            *c = word(COUNTS_AT + i);
        }
        told = std::array::from_fn(|i| f32::from_bits(word(SCALES + i)));
    }
    (n, counts, told)
}
