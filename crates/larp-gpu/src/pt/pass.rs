//! C3PT: how the path tracing's pass is made and recorded: its program (`shaders/replace/c397000000000001.compute.hlsl`)
//! with a root signature of its own, a descriptor heap lent to a list until it has run, and what it counts.
//!
//! It stands in a list of the title's right before a dispatch of the title's, and writes a texture the title is about to read:
//! two barriers take that texture from the layout it is read in to unordered access and back ([`Call::record`]). Everything
//! else it only reads.

use std::sync::atomic::{AtomicU64, Ordering::Relaxed};

use windows::Win32::Graphics::Direct3D12::*;
use windows::core::s;

use super::kit::{COPY_EACH, Counter, Made, Source, Views, code, pipeline, views};
use crate::host::HostList;

/// The number the program's file is named by: ours, of no program of the title's.
pub(super) const PROGRAM: &str = "c397000000000001";

/// The program's constants, `cbuffer Set` there.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct Set {
    pub(super) size: [u32; 2],
    pub(super) frame: u32,
    pub(super) flags: u32,
    pub(super) radius: f32,
    pub(super) strength: f32,
    pub(super) least: f32,
    pub(super) bounce: f32,
    pub(super) reach: f32,
    pub(super) albedo: f32,
    pub(super) fade: [f32; 2],
    pub(super) to_sun: [f32; 3],
    pub(super) firefly: f32,
    pub(super) sun: [f32; 3],
    pub(super) bias: u32,
    pub(super) sh_bytes: u32,
    pub(super) cells: u32,
}
const SET_WORDS: usize = size_of::<Set>() / 4;
const _: () = assert!(SET_WORDS == 22);

pub(super) const FLAG_PLAIN: u32 = 1;
pub(super) const FLAG_CACHE: u32 = 2;
pub(super) const FLAG_SUN: u32 = 4;

/// The buffers read, at `t0` on, and the textures, behind them.
pub(super) const BUFFERS: usize = 5;
pub(super) const TEXTURES: usize = 4;

/// What the program counts, of one pixel in 256; the light before and after in 1/256.
pub(super) const COUNTS: [&str; 12] =
    ["pixels", "rays", "hits", "lit", "outside", "unlit", "sun", "clamped", "no_normal", "leaves", "before", "after"];

/// The root parameters, in this order: 22 constants, 10 addresses, a table: 43 of a signature's 64 dwords.
const ROOT: &str = r#"
#define RS "RootConstants(num32BitConstants=22, b0), CBV(b1), SRV(t0), SRV(t1), SRV(t2), SRV(t3), SRV(t4), " \
  "SRV(t0, space=1), UAV(u0, space=1), UAV(u1, space=1), UAV(u2, space=1), " \
  "DescriptorTable(SRV(t5, numDescriptors=4), UAV(u0, numDescriptors=2)), " \
  "StaticSampler(s0, filter=FILTER_MIN_MAG_MIP_LINEAR, addressU=TEXTURE_ADDRESS_CLAMP, " \
  "addressV=TEXTURE_ADDRESS_CLAMP, addressW=TEXTURE_ADDRESS_CLAMP)"
[RootSignature(RS)]
[numthreads(1, 1, 1)]
void main() {}
"#;
const P_SET: u32 = 0;
const P_RESOLVE: u32 = 1;
const P_BUFFERS: u32 = 2;
const P_SCENE: u32 = P_BUFFERS + BUFFERS as u32;
const P_POOL: u32 = P_SCENE + 1;
const P_INSTANCES: u32 = P_POOL + 1;
const P_COUNTS: u32 = P_INSTANCES + 1;
const P_TABLE: u32 = P_COUNTS + 1;

/// What is made once.
struct Kit {
    root: ID3D12RootSignature,
    pipeline: ID3D12PipelineState,
    counts: Counter<{ COUNTS.len() }>,
}
// SAFETY: D3D12 objects are free-threaded.
unsafe impl Send for Kit {}
// SAFETY: as above.
unsafe impl Sync for Kit {}

static KIT: Made<Kit> = Made::new();

/// Starts making the program, on a thread of its own.
pub(super) fn prepare() {
    KIT.prepare("the program of `contact`", || make(code(PROGRAM)?));
}

/// Whether the program is there: not yet, or never.
pub(super) fn ready() -> Result<bool, ()> {
    KIT.ready()
}

/// The program made now, on this thread, from `code` (tests).
#[cfg(test)]
pub(super) fn made_now(code: &[u8]) {
    KIT.now(|| make(code));
}

fn make(code: &[u8]) -> Result<Kit, String> {
    let host = crate::host::host().ok_or("no host device")?;
    let failed = |e: windows::core::Error| format!("the root signature: {e}");
    let signature = crate::host::compile(ROOT, s!("main"), s!("cs_5_1")).map_err(failed)?;
    // SAFETY: the compiled code, with the root signature inside it.
    let root: ID3D12RootSignature = unsafe { host.device.CreateRootSignature(0, &signature) }.map_err(failed)?;
    let pipeline = pipeline(&host.device, &root, code)?;
    Ok(Kit { root, pipeline, counts: Counter::make(host, "path tracing's counts")? })
}

/// The structure the rays go through: its card address, its instance array's and the positions' pool.
#[derive(Clone, Copy, Debug)]
pub(super) struct Scene {
    pub(super) structure: u64,
    pub(super) instances: u64,
    pub(super) pool: u64,
}

/// One pass.
pub(super) struct Call<'a> {
    pub(super) set: Set,
    /// The resolve's constants: a card address on 256 bytes.
    pub(super) resolve: u64,
    /// The buffers' card addresses, on 4 bytes; 0: none.
    pub(super) buffers: [u64; BUFFERS],
    pub(super) textures: [Source<'a>; TEXTURES],
    pub(super) scene: Scene,
    /// The light, in the one of the two forms its [`FLAG_PLAIN`] names.
    pub(super) light: Source<'a>,
    /// The barriers that make the light writable, and readable again.
    pub(super) around: [crate::barriers::Texture; 2],
}

impl Call<'_> {
    /// Records the pass on `list`. It leaves the list's heaps, compute root signature and pipeline changed: the caller has
    /// the title's set again. Nothing is recorded where it fails.
    pub(super) fn record(mut self, list: &HostList) -> Result<(), &'static str> {
        let kit = KIT.get().ok_or("its program is not made")?;
        let device = &crate::host::host().ok_or("no host device")?.device;
        let zeros = crate::shadow::zeros().ok_or("no buffer of zeros")?;
        let plain = self.set.flags & FLAG_PLAIN != 0;
        let Views { lent, heap, table } = views(device, list, &self.textures, self.light, plain)?;
        let addresses = self.buffers.map(|b| if b == 0 { zeros } else { b });
        self.set.bias = bias(&addresses);
        let [there, back] = self.around;
        let n = PASSES.fetch_add(1, Relaxed) + 1;
        crate::cardzones::own(list, "path tracing: contact");
        crate::barriers::record_textures(&list.list, &[there]);
        // SAFETY: an open list; live objects, all held by the list (the kit as long as the program runs); the constants are
        // words of ours; the addresses lie in buffers the list holds.
        unsafe {
            crate::barriers::before_compute(list);
            let l = &list.list;
            l.SetDescriptorHeaps(&[Some(heap)]);
            l.SetComputeRootSignature(&kit.root);
            l.SetPipelineState(&kit.pipeline);
            l.SetComputeRoot32BitConstants(P_SET, SET_WORDS as u32, std::ptr::from_ref(&self.set).cast(), 0);
            l.SetComputeRootConstantBufferView(P_RESOLVE, self.resolve);
            for (i, address) in addresses.iter().enumerate() {
                l.SetComputeRootShaderResourceView(P_BUFFERS + i as u32, address & !15);
            }
            l.SetComputeRootShaderResourceView(P_SCENE, self.scene.structure);
            l.SetComputeRootUnorderedAccessView(P_POOL, self.scene.pool);
            l.SetComputeRootUnorderedAccessView(P_INSTANCES, self.scene.instances);
            l.SetComputeRootUnorderedAccessView(P_COUNTS, kit.counts.address());
            l.SetComputeRootDescriptorTable(P_TABLE, table);
            l.Dispatch(self.set.size[0].div_ceil(8), self.set.size[1].div_ceil(8), 1);
        }
        crate::barriers::record_textures(&list.list, &[back]);
        list.hold(Box::new(lent));
        if n.is_multiple_of(COPY_EACH) || cfg!(test) {
            kit.counts.copy_back(list);
        }
        Ok(())
    }
}

/// The bytes each buffer begins past 16, four bits each: a root view stands on 16 (`crate::draw` `view_bias`).
pub(super) fn bias(addresses: &[u64; BUFFERS]) -> u32 {
    addresses.iter().enumerate().fold(0, |all, (i, a)| all | ((a & 15) as u32) << (4 * i))
}

/// Passes recorded.
static PASSES: AtomicU64 = AtomicU64::new(0);

pub(super) fn passes() -> u64 {
    PASSES.load(Relaxed)
}

/// The counts since the start, as the last copy the card is done with has them.
pub(super) fn landed() -> [u32; COUNTS.len()] {
    KIT.get().map_or([0; COUNTS.len()], |kit| kit.counts.landed())
}
