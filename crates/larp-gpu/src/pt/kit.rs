//! C3PT: what the passes of both levels are made with: things made once on a thread of their own, counts the card writes and
//! the CPU reads, a descriptor heap lent to a list until it has run, and the views in it.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
use std::sync::{Arc, Mutex, OnceLock};

use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::Common::*;

use crate::descriptor::View;
use crate::host::{Host, HostList};

/// Something made once, on a thread of its own, or why it could not be.
pub(super) struct Made<T: 'static> {
    made: OnceLock<Result<T, String>>,
    started: AtomicBool,
}

impl<T: Send + Sync + 'static> Made<T> {
    pub(super) const fn new() -> Self {
        Made { made: OnceLock::new(), started: AtomicBool::new(false) }
    }

    /// Starts making it. `what`: for the log.
    pub(super) fn prepare(&'static self, what: &'static str, make: fn() -> Result<T, String>) {
        if self.made.get().is_some() || self.started.swap(true, Relaxed) {
            return;
        }
        let run = move || {
            let made = make();
            match &made {
                Ok(_) => tracing::info!("path tracing: {what} is made"),
                Err(why) => tracing::error!("path tracing: {what} is not there in this run: {why}"),
            }
            let _ = self.made.set(made);
        };
        if std::thread::Builder::new().name("larp-pt-compile".into()).spawn(run).is_err() {
            let _ = self.made.set(Err("no thread to make it on".to_owned()));
        }
    }

    /// Whether it is there: not yet, or never.
    pub(super) fn ready(&self) -> Result<bool, ()> {
        match self.made.get() {
            None => Ok(false),
            Some(Ok(_)) => Ok(true),
            Some(Err(_)) => Err(()),
        }
    }

    pub(super) fn get(&self) -> Option<&T> {
        self.made.get()?.as_ref().ok()
    }

    /// Made now, on this thread (tests).
    #[cfg(test)]
    pub(super) fn now(&self, make: impl FnOnce() -> Result<T, String>) {
        if let Err(why) = self.made.get_or_init(make) {
            panic!("{why}");
        }
    }
}

/// The counts' copies read back in turn, and the passes between two.
const COPIES: u64 = 8;
pub(super) const COPY_EACH: u64 = 8;

/// What a pass counts on the card, `N` words that go round at 2^32: the buffer it adds to, and copies of it.
pub(super) struct Counter<const N: usize> {
    buffer: ID3D12Resource,
    copies: ID3D12Resource,
    /// The copies' bytes, mapped as long as the program runs.
    mapped: usize,
    /// Copies recorded, and the last one the card is done with.
    copied: AtomicU64,
    landed: Arc<AtomicU64>,
}
// SAFETY: D3D12 objects are free-threaded; the mapped bytes are read only where the card is done with them
// ([`Counter::landed`]).
unsafe impl<const N: usize> Send for Counter<N> {}
// SAFETY: as above.
unsafe impl<const N: usize> Sync for Counter<N> {}

/// Copy `.0` is there once the list that makes it is done.
struct Landing(u64, Arc<AtomicU64>);
impl Drop for Landing {
    fn drop(&mut self) {
        self.1.fetch_max(self.0, Relaxed);
    }
}

impl<const N: usize> Counter<N> {
    const BYTES: u64 = 4 * N as u64;
    /// A place for one copy (copies of buffers go by 4 bytes; kept apart for the reader).
    const PLACE: u64 = Self::BYTES.next_multiple_of(64);

    pub(super) fn make(host: &Host, name: &'static str) -> Result<Self, String> {
        let buffer = host.uav_buffer(crate::hostmem::Pool::RayTracing, Self::BYTES).ok_or("no buffer for the counts")?;
        crate::host::name(&buffer, || name.into());
        let copies =
            host.read_back_buffer(crate::hostmem::Pool::ReadBack, Self::PLACE * COPIES).ok_or("no buffer for the counts' copies")?;
        let mut mapped = std::ptr::null_mut();
        // SAFETY: a readback buffer of ours, never unmapped.
        unsafe { copies.Map(0, None, Some(&mut mapped)) }.map_err(|e| format!("the counts' copies: {e}"))?;
        Ok(Counter { buffer, copies, mapped: mapped as usize, copied: AtomicU64::new(0), landed: Arc::default() })
    }

    pub(super) fn address(&self) -> u64 {
        // SAFETY: a live buffer.
        unsafe { self.buffer.GetGPUVirtualAddress() }
    }

    /// Copies the counts, once the dispatches recorded on `list` so far are done.
    pub(super) fn copy_back(&self, list: &HostList) {
        let n = self.copied.fetch_add(1, Relaxed) + 1;
        let (uav, source) = (D3D12_RESOURCE_STATE_UNORDERED_ACCESS, D3D12_RESOURCE_STATE_COPY_SOURCE);
        // SAFETY: an open list; the counts were written through unordered access in it (which promotes a buffer to that
        // state) and are again below; the copy's place is one the card finished with long ago.
        unsafe {
            let l = &list.list;
            l.ResourceBarrier(&[crate::host::transition(&self.buffer, uav, source)]);
            l.CopyBufferRegion(&self.copies, (n % COPIES) * Self::PLACE, &self.buffer, 0, Self::BYTES);
            l.ResourceBarrier(&[crate::host::transition(&self.buffer, source, uav)]);
        }
        list.hold(Box::new(Landing(n, self.landed.clone())));
    }

    /// The counts since the start as the last copy the card is done with has them.
    pub(super) fn landed(&self) -> [u32; N] {
        let n = self.landed.load(Relaxed);
        if n == 0 {
            return [0; N];
        }
        let base = self.mapped + ((n % COPIES) * Self::PLACE) as usize;
        // SAFETY: inside our mapped buffer; the card is done with this copy and comes to its place again only [`COPIES`]
        // copies later.
        std::array::from_fn(|i| unsafe { ((base + 4 * i) as *const u32).read_volatile() })
    }
}

/// The views a lent heap has room for.
const LENT: usize = 8;
const UAVS: usize = 2;

/// A descriptor heap for one pass, taken back when the list that names it has run.
pub(super) struct Lent(Option<ID3D12DescriptorHeap>);
// SAFETY: D3D12 objects are free-threaded.
unsafe impl Send for Lent {}

static FREE: Mutex<Vec<Lent>> = Mutex::new(Vec::new());

impl Lent {
    fn take(device: &ID3D12Device) -> Option<(Lent, ID3D12DescriptorHeap)> {
        let free = FREE.lock().unwrap_or_else(|e| e.into_inner()).pop();
        let lent = match free {
            Some(lent) => lent,
            None => {
                let desc = D3D12_DESCRIPTOR_HEAP_DESC {
                    Type: D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV,
                    NumDescriptors: LENT as u32,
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

/// A texture a pass reads or writes.
#[derive(Clone, Copy, Default)]
pub(super) enum Source<'a> {
    #[default]
    None,
    /// As the title describes it.
    Title(&'a View),
    /// A whole texture, in this format.
    #[cfg_attr(not(test), allow(dead_code))]
    Ours(&'a ID3D12Resource, DXGI_FORMAT),
}

/// The views of one pass: a table of `N` textures, then the light in its two forms, one of them null.
pub(super) struct Views {
    pub(super) lent: Lent,
    pub(super) heap: ID3D12DescriptorHeap,
    pub(super) table: D3D12_GPU_DESCRIPTOR_HANDLE,
}

/// Makes the [`Views`]; `list` holds what they name. `plain`: which form of the light is the one there.
pub(super) fn views<const N: usize>(
    device: &ID3D12Device,
    list: &HostList,
    textures: &[Source<'_>; N],
    light: Source<'_>,
    plain: bool,
) -> Result<Views, &'static str> {
    const { assert!(N + UAVS <= LENT) };
    let (lent, heap) = Lent::take(device).ok_or("no descriptor heap")?;
    // SAFETY: plain queries.
    let (step, cpu, table) = unsafe {
        (
            device.GetDescriptorHandleIncrementSize(D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV) as usize,
            heap.GetCPUDescriptorHandleForHeapStart(),
            heap.GetGPUDescriptorHandleForHeapStart(),
        )
    };
    let at = |i: usize| D3D12_CPU_DESCRIPTOR_HANDLE { ptr: cpu.ptr + i * step };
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
    for (i, source) in textures.iter().enumerate() {
        match *source {
            // (A slot of a lent heap holds the view of the pass before: a null one where this has none.)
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
    let (used, other, null) = if plain { (1, 0, DXGI_FORMAT_R32_UINT) } else { (0, 1, DXGI_FORMAT_R16G16B16A16_FLOAT) };
    // SAFETY: as above.
    unsafe {
        device.CreateUnorderedAccessView(None::<&ID3D12Resource>, None::<&ID3D12Resource>, Some(&uav(null)), at(N + other));
    }
    match light {
        Source::None => return Err("no light to write"),
        Source::Title(view) => {
            let (kept, _) = crate::descriptor::host::make(view, at(N + used)).ok_or("the light cannot be written")?;
            list.keep(&kept.ok_or("the light has no texture")?);
        }
        Source::Ours(texture, format) => {
            // SAFETY: as above.
            unsafe { device.CreateUnorderedAccessView(texture, None::<&ID3D12Resource>, Some(&uav(format)), at(N + used)) };
            list.keep(texture);
        }
    }
    Ok(Views { lent, heap, table })
}

/// A compute pipeline of a program of ours, by the number its file is named by.
pub(super) fn pipeline(device: &ID3D12Device, root: &ID3D12RootSignature, code: &[u8]) -> Result<ID3D12PipelineState, String> {
    let desc = D3D12_COMPUTE_PIPELINE_STATE_DESC {
        // SAFETY: a borrowed pointer the description never releases.
        pRootSignature: unsafe { std::mem::transmute_copy(root) },
        CS: D3D12_SHADER_BYTECODE { pShaderBytecode: code.as_ptr().cast(), BytecodeLength: code.len() },
        ..Default::default()
    };
    // SAFETY: the code's own bytes; a plain creation.
    unsafe { device.CreateComputePipelineState::<ID3D12PipelineState>(&desc) }.map_err(|e| format!("the pipeline: {e}"))
}

/// The compiled code of the program `number` in the set.
pub(super) fn code(number: &str) -> Result<&'static [u8], String> {
    crate::shader_replace::ours(number).ok_or_else(|| format!("no {number}.compute.dxil in the set"))
}
