//! Sharpening of the upscaled picture, one strength for whichever upscaler
//! answers the title's (the layer's settings, [`ask`]): FSR sharpens with
//! its own RCAS, given the strength in its dispatch (`crate::fsr`); DLSS
//! has no sharpening of its own, so a pass of ours runs on DLSS's output,
//! in the title's list where the dispatch stands. With the title's own
//! upscaler nothing is sharpened.
//!
//! The title sharpens neither: its FidelityFX dispatch asks for none (the
//! FSR object's sharpness, 0 from its constructor), and its own sharpening
//! pass runs only below upscaler mode 2, so never with TAA2 (6) or
//! FidelityFX (7). Off
//! by default, as on the console.
//!
//! # The filter
//!
//! C3FIDELITY: AMD's RCAS (`sharpen/rcas.hlsl`, which says whose what
//! is), on the brightness of a texel and its four neighbours, held near the
//! darkest and the brightest of the five. It has no scale: the same strength
//! does the same at any hour. Until 2026-12-27 it was NVIDIA Image Scaling,
//! whose limits are absolute: at the light of a night (EV about 0) it does
//! most, and the rims it draws break a thin bright line that is not quite
//! level into beads (run fidnight1: docs/topics/fidelity-ports.md
//! "Sharpening").
//!
//! The mode follows the context's FFX_HDR. With it the upscaler's output
//! is linear and scene-referred (the title's tone mapping comes after it).
//! Without it the input is in [0, 1], as FSR takes it, and so is what comes
//! out.
//!
//! # The pass ([`record`])
//!
//! The program is compiled by `D3DCompile` at the first pass
//! (`crate::host::compile`, cs_5_1). It reads one texture and writes
//! another; DLSS wrote the title's output, so the output's first
//! subresource is copied into a texture of ours (made for its size and
//! format, again when they change) and the program writes from that back
//! into the output. The output stands in the unordered access layout the
//! title hands it in (`crate::dlss` `output`): it is taken to the copy's
//! layout and back around the copy, and the program writes it there. Our
//! texture rests in the common layout, which holds the shader's read, and
//! is taken to the copy's layout and back around the copy; those barriers
//! order the copy after the previous pass's read and before this one's.
//! Root signature, pipeline and the shader-visible heap of the two views
//! are ours; the title's next draw or dispatch sets its own again
//! (`crate::draw::State::after_foreign`, as after NGX).
//!
//! A failure (the compiler, the host's objects, a format the host cannot
//! sample or store) is said once and gives the pass up for the run: the
//! picture stays as DLSS made it.

use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering::Relaxed};
use std::sync::{Mutex, OnceLock};

use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::core::Interface;

use crate::barriers::{ACCESS_COPY_DEST, ACCESS_COPY_SOURCE, LAYOUT_COMMON, LAYOUT_UNORDERED_ACCESS};
use crate::host::HostList;

/// The strength asked for, 0 (off) to 1, as an `f32`'s bits.
static ASKED: AtomicU32 = AtomicU32::new(0);

/// Asks for a strength, 0 (off) to 1; taken at the next dispatch.
pub fn ask(strength: f64) {
    let s = if strength.is_finite() { strength.clamp(0.0, 1.0) as f32 } else { 0.0 };
    ASKED.store(s.to_bits(), Relaxed);
}

/// The strength asked for, 0 (off) to 1.
pub fn strength() -> f32 {
    f32::from_bits(ASKED.load(Relaxed))
}

const RCAS: &str = include_str!("sharpen/rcas.hlsl");
/// Texels of one of its groups, across and down, and the words of its constants ([`words`]).
const GROUP: u32 = 8;
const WORDS: usize = 4;
/// The pass's name among the card's times (`crate::cardzones`).
const ZONE: &str = "layer: RCAS sharpening of DLSS's picture";

/// What `sharpen/rcas.hlsl` is told for a `width` x `height` texture: its size, the share of AMD's strongest lobe, and
/// how far light may go past the five texels' own. (By AMD's own number n, what a texel is more than its four neighbours
/// grows by 3/4 n / (1 - 3/4 n) of itself: 3 at the most, and half of that comes in the last fifth. So it is turned
/// round, as Fidelity-Hustler has it: half the strength is half of the most.)
fn words(strength: f32, width: u32, height: u32) -> [u32; WORDS] {
    let s = strength.clamp(0.0, 1.0);
    [width, height, (4.0 * s / (1.0 + 3.0 * s)).to_bits(), (0.25 * s).to_bits()]
}

/// Views in our heap, used as a ring: a pass writes two (our texture's
/// shader view, the output's unordered access view), which last until its
/// list has run.
const VIEWS: u32 = 64;

/// The first subresource, as a barrier's range.
const FIRST: [u32; 6] = [0; 6];

/// Why the pass was given up for the run.
static GIVEN_UP: OnceLock<String> = OnceLock::new();
/// The frame of the last DLSS evaluation ([`record`]; 0: none yet) and
/// whether it was HDR.
static LAST_DLSS: AtomicU64 = AtomicU64::new(0);
static HDR: AtomicBool = AtomicBool::new(false);
/// Passes recorded since the last report; copies of the output made since
/// the start.
static PASSES: AtomicU64 = AtomicU64::new(0);
static MADE: AtomicU64 = AtomicU64::new(0);

fn give_up(why: String) {
    if GIVEN_UP.set(why.clone()).is_ok() {
        tracing::warn!("sharpening: given up for the run; DLSS's picture is not sharpened: {why}");
    }
}

/// The program's source: its file behind what it works on.
fn source(hdr: bool) -> String {
    format!("#define LIGHT {}\n{RCAS}", u8::from(hdr))
}

/// One pass over DLSS's picture: from `output` by way of `copy` back into it.
struct Work<'a> {
    output: &'a ID3D12Resource,
    copy: &'a ID3D12Resource,
    pipeline: &'a ID3D12PipelineState,
    strength: f32,
}

/// What the pass records with: the heap of its views, the root signature,
/// a pipeline for each mode (SDR, linear HDR; made at its first pass, None
/// if it could not be), and our texture.
struct Pass {
    views: ID3D12DescriptorHeap,
    cpu: usize,
    gpu: u64,
    step: u32,
    next: AtomicU32,
    root: ID3D12RootSignature,
    pipelines: [OnceLock<Option<ID3D12PipelineState>>; 2],
    copy: Mutex<Option<ID3D12Resource>>,
}

// SAFETY: D3D12 objects are free-threaded.
unsafe impl Send for Pass {}
// SAFETY: as above.
unsafe impl Sync for Pass {}

fn pass(device: &ID3D12Device) -> Option<&'static Pass> {
    static PASS: OnceLock<Option<Pass>> = OnceLock::new();
    PASS.get_or_init(|| Pass::new(device).map_err(|e| give_up(format!("its heap or root signature ({e})"))).ok())
        .as_ref()
}

impl Pass {
    fn new(device: &ID3D12Device) -> windows::core::Result<Pass> {
        let kind = D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV;
        let range = |kind, at| D3D12_DESCRIPTOR_RANGE {
            RangeType: kind,
            NumDescriptors: 1,
            BaseShaderRegister: 0,
            RegisterSpace: 0,
            OffsetInDescriptorsFromTableStart: at,
        };
        // t0, then u0.
        let ranges = [range(D3D12_DESCRIPTOR_RANGE_TYPE_SRV, 0), range(D3D12_DESCRIPTOR_RANGE_TYPE_UAV, 1)];
        let params = [
            crate::host::root_param_constants(0, WORDS as u32),
            D3D12_ROOT_PARAMETER {
                ParameterType: D3D12_ROOT_PARAMETER_TYPE_DESCRIPTOR_TABLE,
                Anonymous: D3D12_ROOT_PARAMETER_0 {
                    DescriptorTable: D3D12_ROOT_DESCRIPTOR_TABLE {
                        NumDescriptorRanges: ranges.len() as u32,
                        pDescriptorRanges: ranges.as_ptr(),
                    },
                },
                ShaderVisibility: D3D12_SHADER_VISIBILITY_ALL,
            },
        ];
        let desc = D3D12_ROOT_SIGNATURE_DESC {
            NumParameters: params.len() as u32,
            pParameters: params.as_ptr(),
            Flags: D3D12_ROOT_SIGNATURE_FLAG_NONE,
            ..Default::default()
        };
        // SAFETY: the description points at the live parameters and ranges;
        // the blob's bytes are used before it is dropped; plain heap
        // creation and queries.
        unsafe {
            let mut blob: Option<windows::Win32::Graphics::Direct3D::ID3DBlob> = None;
            D3D12SerializeRootSignature(&desc, D3D_ROOT_SIGNATURE_VERSION_1, &mut blob, None)?;
            let blob = blob.ok_or_else(windows::core::Error::empty)?;
            let bytes = std::slice::from_raw_parts(blob.GetBufferPointer().cast::<u8>(), blob.GetBufferSize());
            let root: ID3D12RootSignature = device.CreateRootSignature(0, bytes)?;
            let views: ID3D12DescriptorHeap = device.CreateDescriptorHeap(&D3D12_DESCRIPTOR_HEAP_DESC {
                Type: kind,
                NumDescriptors: VIEWS,
                Flags: D3D12_DESCRIPTOR_HEAP_FLAG_SHADER_VISIBLE,
                NodeMask: 0,
            })?;
            Ok(Pass {
                cpu: views.GetCPUDescriptorHandleForHeapStart().ptr,
                gpu: views.GetGPUDescriptorHandleForHeapStart().ptr,
                step: device.GetDescriptorHandleIncrementSize(kind),
                views,
                next: AtomicU32::new(0),
                root,
                pipelines: [OnceLock::new(), OnceLock::new()],
                copy: Mutex::new(None),
            })
        }
    }

    /// The pipeline of the linear HDR mode (`hdr`) or the SDR one.
    fn pipeline(&self, device: &ID3D12Device, hdr: bool) -> Option<&ID3D12PipelineState> {
        self.pipelines[usize::from(hdr)]
            .get_or_init(|| {
                let made = self.make(device, hdr);
                made.map_err(|e| give_up(format!("its pipeline, HDR {hdr} ({e})"))).ok()
            })
            .as_ref()
    }

    fn make(&self, device: &ID3D12Device, hdr: bool) -> windows::core::Result<ID3D12PipelineState> {
        use windows::core::s;
        let code = crate::host::compile(&source(hdr), s!("main"), s!("cs_5_1"))?;
        // SAFETY: the description points at the live code and root
        // signature through the call.
        unsafe {
            device.CreateComputePipelineState(&D3D12_COMPUTE_PIPELINE_STATE_DESC {
                pRootSignature: std::mem::transmute_copy(&self.root),
                CS: D3D12_SHADER_BYTECODE { pShaderBytecode: code.as_ptr().cast(), BytecodeLength: code.len() },
                ..Default::default()
            })
        }
    }

    /// Our texture for an output of `desc`: the one there is if it has the
    /// output's size and format, else a new one in the common layout.
    fn copy(&self, device: &ID3D12Device, desc: &D3D12_RESOURCE_DESC, hdr: bool) -> Option<ID3D12Resource> {
        let mut copy = self.copy.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(c) = copy.as_ref() {
            // SAFETY: a live resource.
            let d = unsafe { c.GetDesc() };
            if (d.Width, d.Height, d.Format) == (desc.Width, desc.Height, desc.Format) {
                return Some(c.clone());
            }
        }
        if desc.Dimension != D3D12_RESOURCE_DIMENSION_TEXTURE2D || desc.DepthOrArraySize != 1 || desc.SampleDesc.Count != 1 {
            give_up(format!("the output is no plain 2D texture ({desc:?})"));
            return None;
        }
        if !usable(device, desc.Format) {
            give_up(format!("the output's format {} cannot be sampled and stored by shaders on this host", desc.Format.0));
            return None;
        }
        let made_desc = D3D12_RESOURCE_DESC {
            MipLevels: 1,
            Alignment: 0,
            Layout: D3D12_TEXTURE_LAYOUT_UNKNOWN,
            Flags: D3D12_RESOURCE_FLAG_NONE,
            ..*desc
        };
        let heap = D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_DEFAULT, ..Default::default() };
        let mut made: Option<ID3D12Resource> = None;
        // SAFETY: plain creation of a texture; the common state is the
        // common layout.
        let result = unsafe {
            device.CreateCommittedResource(
                &heap,
                D3D12_HEAP_FLAG_NONE,
                &made_desc,
                D3D12_RESOURCE_STATE_COMMON,
                None,
                &mut made,
            )
        };
        let made = match (result, made) {
            (Ok(()), Some(t)) => t,
            (result, _) => {
                give_up(format!("a copy of the output ({}x{}, format {}: {result:?})", desc.Width, desc.Height, desc.Format.0));
                return None;
            }
        };
        crate::hostmem::committed(crate::hostmem::Pool::Sharpen, &heap, &made);
        MADE.fetch_add(1, Relaxed);
        tracing::info!(
            size = format_args!("{}x{}", desc.Width, desc.Height),
            format = desc.Format.0,
            mode = if hdr { "linear HDR" } else { "SDR" },
            strength = strength(),
            "sharpening: AMD's RCAS on DLSS's picture; a copy of the output made for its size and format"
        );
        *copy = Some(made.clone());
        Some(made)
    }

    /// Records `work` into `l`, an open list the output stands in the
    /// unordered access layout of, before and after; the list keeps the copy
    /// (the caller), and its heaps, root signature and pipeline are ours
    /// behind it.
    fn write(&self, device: &ID3D12Device, l: &ID3D12GraphicsCommandList, work: &Work) {
        let Work { output, copy, .. } = *work;
        // SAFETY: a live resource.
        let desc = unsafe { output.GetDesc() };
        let (width, height) = (desc.Width as u32, desc.Height);
        let slot = self.next.fetch_add(1, Relaxed) % (VIEWS / 2) * 2;
        let cpu = |at: u32| D3D12_CPU_DESCRIPTOR_HANDLE { ptr: self.cpu + ((slot + at) * self.step) as usize };
        let read = D3D12_SHADER_RESOURCE_VIEW_DESC {
            Format: desc.Format,
            ViewDimension: D3D12_SRV_DIMENSION_TEXTURE2D,
            Shader4ComponentMapping: D3D12_DEFAULT_SHADER_4_COMPONENT_MAPPING,
            Anonymous: D3D12_SHADER_RESOURCE_VIEW_DESC_0 {
                Texture2D: D3D12_TEX2D_SRV { MostDetailedMip: 0, MipLevels: 1, ..Default::default() },
            },
        };
        let write = D3D12_UNORDERED_ACCESS_VIEW_DESC {
            Format: desc.Format,
            ViewDimension: D3D12_UAV_DIMENSION_TEXTURE2D,
            Anonymous: D3D12_UNORDERED_ACCESS_VIEW_DESC_0 { Texture2D: D3D12_TEX2D_UAV { MipSlice: 0, PlaneSlice: 0 } },
        };
        let location = |texture: &ID3D12Resource| D3D12_TEXTURE_COPY_LOCATION {
            // SAFETY: a borrowed pointer the location never releases.
            pResource: unsafe { std::mem::transmute_copy(texture) },
            Type: D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX,
            Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 { SubresourceIndex: 0 },
        };
        let [output_there, output_back] = crate::barriers::around(output, FIRST, LAYOUT_UNORDERED_ACCESS, ACCESS_COPY_SOURCE);
        let [copy_there, copy_back] = crate::barriers::around(copy, FIRST, LAYOUT_COMMON, ACCESS_COPY_DEST);
        // SAFETY: an open list; slots of our heap; the output, live, and our
        // texture, which the list keeps; our heap, root signature and
        // pipeline, live as long as the process; constants of the root
        // signature's count.
        unsafe {
            device.CreateShaderResourceView(copy, Some(&read), cpu(0));
            crate::shows::wrote(cpu(0), Some(copy), "as the sharpening's view of its copy of the upscaled picture");
            device.CreateUnorderedAccessView(output, None::<&ID3D12Resource>, Some(&write), cpu(1));
            crate::shows::wrote(cpu(1), Some(output), "as the sharpening's view of the upscaled picture");
            crate::barriers::record_textures(l, &[output_there, copy_there]);
            l.CopyTextureRegion(&location(copy), 0, 0, 0, &location(output), None);
            crate::barriers::record_textures(l, &[output_back, copy_back]);
            l.SetDescriptorHeaps(&[Some(self.views.clone())]);
            l.SetComputeRootSignature(&self.root);
            l.SetPipelineState(work.pipeline);
            let words = words(work.strength, width, height);
            l.SetComputeRoot32BitConstants(0, WORDS as u32, words.as_ptr().cast(), 0);
            l.SetComputeRootDescriptorTable(1, D3D12_GPU_DESCRIPTOR_HANDLE { ptr: self.gpu + u64::from(slot * self.step) });
            l.Dispatch(width.div_ceil(GROUP), height.div_ceil(GROUP), 1);
        }
    }
}

/// Whether shaders on the host can sample `format` and store to it through
/// a typed unordered access view.
fn usable(device: &ID3D12Device, format: DXGI_FORMAT) -> bool {
    let mut support = D3D12_FEATURE_DATA_FORMAT_SUPPORT { Format: format, ..Default::default() };
    // SAFETY: a plain query into a struct of its size.
    let asked = unsafe {
        device.CheckFeatureSupport(D3D12_FEATURE_FORMAT_SUPPORT, (&raw mut support).cast(), size_of_val(&support) as u32)
    };
    asked.is_ok()
        && support.Support1.0 & D3D12_FORMAT_SUPPORT1_SHADER_SAMPLE.0 != 0
        && support.Support1.0 & D3D12_FORMAT_SUPPORT1_TYPED_UNORDERED_ACCESS_VIEW.0 != 0
        && support.Support2.0 & D3D12_FORMAT_SUPPORT2_UAV_TYPED_STORE.0 != 0
}

/// A DLSS evaluation was recorded into `list` (`crate::dlss` `dispatch`),
/// writing `output` (the host texture of the title's output) in linear HDR
/// (`hdr`, the context's FFX_HDR) or not: where a strength is asked, the
/// pass is recorded behind it (module comment), and the title's state is
/// set again by its next draw or dispatch.
pub(crate) fn record(list: &HostList, state: &mut crate::draw::State, output: *mut c_void, hdr: bool) {
    LAST_DLSS.store(crate::frame::current().max(1), Relaxed);
    HDR.store(hdr, Relaxed);
    let strength = strength();
    if strength <= 0.0 || GIVEN_UP.get().is_some() {
        return;
    }
    // SAFETY: the host texture of the title's output, alive while the
    // title's resource is, through this call.
    let Some(output) = (unsafe { ID3D12Resource::from_raw_borrowed(&output) }) else { return };
    let Some(host) = crate::host::host() else { return };
    let Some(pass) = pass(&host.device) else { return };
    let Some(pipeline) = pass.pipeline(&host.device, hdr) else { return };
    // SAFETY: a live resource.
    let desc = unsafe { output.GetDesc() };
    let Some(copy) = pass.copy(&host.device, &desc, hdr) else { return };
    crate::cardzones::own(list, ZONE);
    #[cfg(feature = "diagnostics")]
    list.note_op(|| "sharpening by RCAS (ours): DLSS's output copied, sharpened back into it".to_owned());
    pass.write(&host.device, &list.list, &Work { output, copy: &copy, pipeline, strength });
    list.keep(&copy);
    state.after_foreign(list);
    PASSES.fetch_add(1, Relaxed);
}

/// For the settings menu: which sharpener runs, or why none.
pub fn status() -> String {
    if strength() <= 0.0 {
        return "Off.".to_owned();
    }
    if let Some(why) = GIVEN_UP.get() {
        return format!("Sharpening failed: {why}.");
    }
    match crate::dlss::upscaler() {
        crate::dlss::DLSS | crate::dlss::DLSS_RR if LAST_DLSS.load(Relaxed) != 0 => {
            let mode = if HDR.load(Relaxed) { "linear HDR" } else { "SDR" };
            format!("AMD's RCAS on DLSS's picture ({mode}).")
        }
        crate::dlss::DLSS | crate::dlss::DLSS_RR => "AMD's RCAS on DLSS's picture.".to_owned(),
        crate::dlss::FSR => "FSR's own sharpening (RCAS).".to_owned(),
        _ => "The title's own upscaler is not sharpened.".to_owned(),
    }
}

/// The report's line (diagnostics builds), once DLSS has evaluated.
#[cfg(feature = "diagnostics")]
pub(crate) fn report(frames: f64) {
    if LAST_DLSS.load(Relaxed) == 0 {
        return;
    }
    tracing::debug!(
        "  sharpening of DLSS's picture per frame: {:.2} passes; strength {:.2}; since the start {} copies of the \
         output made{}",
        PASSES.swap(0, Relaxed) as f64 / frames,
        strength(),
        MADE.load(Relaxed),
        GIVEN_UP.get().map_or(String::new(), |why| format!("; given up: {why}")),
    );
}

#[cfg(test)]
mod tests;
