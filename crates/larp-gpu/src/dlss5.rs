//! CGBJ C3DLSS5: DLSS 5, NVIDIA's 3D-guided neural rendering, on DLSS's
//! upscaled picture (off by default; the layer's settings, [`set`]).
//!
//! # Where it comes from
//!
//! NVIDIA calls the feature DLSSNR. Streamline declares it
//! (`kFeatureDLSS_NR` = 1004, 2.14.x) but ships no plugin for it; NVIDIA's
//! RTX Remix (open source) runs it through NGX directly, and its build
//! takes NVIDIA's package `rtx-remix-ngx_sdk_dlnr` (version 2) from
//! NVIDIA's public package store: the NGX headers of the feature
//! (`nvsdk_ngx_defs_dlssnr.h`, the Vulkan helper) and its runtime,
//! `nvngx_dlssnr.dll` 310.9.16, signed by NVIDIA. This module is the D3D12
//! form of the same calls, beside DLSS super resolution on the NGX core
//! [`crate::dlss`] already loads: the feature is NGX's number 18 (its
//! former `Reserved18`), its parameters are named in the header, and NGX
//! finds the runtime in the folder `LARP_DLSS5_PATH` names, which is added
//! to its search paths at init ([`runtime_folder`]): by Streamline, which
//! starts NGX first and whose folders are then the process's
//! (`crate::streamline` `ngx_folders`), and by [`crate::dlss`] where there
//! is no Streamline. Nothing of NVIDIA's is part of this program. Where it
//! was found and what was checked: `docs/topics/core3-additions.md`
//! "DLSS 5".
//!
//! # The pass ([`record`])
//!
//! Where DLSS evaluated into the title's list (`crate::dlss` `dispatch`),
//! and only there: the title's own upscaler and FSR get none. As NVIDIA's
//! own integration does it (RTX Remix's `dispatchDlssNR`), the feature runs
//! at the output size on the upscaled colour, with the render-size depth
//! and motion vectors DLSS took, and in SDR: the model works on display
//! values. With the context's FFX_HDR the upscaled colour is linear and
//! the title's tone mapping comes after it, so
//!
//! 1. the picture's exposure: the title's exposure texture over its
//!    pre-exposure where it hands one over; else, as NVIDIA meters the
//!    picture before the model, ours: `meter` sums the logarithm of the
//!    luminance of every 64th pixel, `settle` takes the exposure that
//!    brings their mean to mid grey (0.18), a tenth of the way a frame, at
//!    once after a reset. This title hands none over (its context asks the
//!    upscaler to find the exposure, its pre-exposure is 1);
//! 2. `encode` maps the exposed colour to a display's values: the ACES
//!    curve and the sRGB encoding, as RTX Remix's fast tone mapping does.
//!    The encoding matters: the model takes what it is given as shown on a
//!    display, and linear values look to it like a picture far too dark.
//!    It also writes the control mask (all ones: the effect everywhere, as
//!    the settings ask);
//! 3. NGX evaluates DLSSNR from that into a texture of ours;
//! 4. `decode` undoes it into the title's output: the model's colour,
//!    linear, times what the curve took from the title's own colour at that
//!    pixel (so a pixel the model leaves alone comes back as it was),
//!    keeping the title's colour where it was bright and in the curve's
//!    shoulder (RTX Remix's highlight recovery and its thresholds). It sums
//!    how far the shown picture moved, at the metered pixels.
//!
//! The sums and the exposure are read back some frames later ([`measured`])
//! for the log and the menu's line: "on" is what the picture shows, not
//! that NGX was called.
//!
//! Without FFX_HDR the colour is clamped into [0, 1] and written back as
//! the model gives it. Our three textures (the model's input and output at
//! the output size, the mask at the inputs' size) allow simultaneous
//! access, so they stay in the common layout for every use; global barriers
//! order the passes, NGX and what follows. Root signature, pipelines and
//! the shader-visible heap are ours; the title's next draw or dispatch sets
//! its own again (`crate::draw::State::after_foreign`, as after NGX).
//!
//! The feature is made on the list where it is first needed, for the
//! output's size (again when it changes), with preset B, the light network
//! RTX Remix picks. Its parameter map comes from NGX's capability
//! parameters, as NVIDIA's helper asks. A creation NGX refuses is not tried
//! again for the same size; 30 failed evaluations in a row give it up for
//! the run. Either is said once, and the picture stays as DLSS made it.

use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering::Relaxed};
use std::sync::{Arc, Mutex, OnceLock};

use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::core::Interface;

use crate::dlss::{DestroyParams, GetParams, Map, Ngx, Params, succeeded};
use crate::host::HostList;

/// `NVSDK_NGX_Feature_DLSSNR` (`NVSDK_NGX_Feature_Reserved18`).
const FEATURE: i32 = 18;
/// `NVSDK_NGX_DLSSNR_Hint_Render_Preset_B`: the light network.
const PRESET_B: i32 = 2;
/// `NVSDK_NGX_DLSSNR_Mask_Blend_Mode`: none, and the least of the two masks.
const BLEND_NONE: i32 = 0;
const BLEND_MIN: i32 = 2;
/// Failed evaluations in a row that give the feature up for the run.
const FAILURES: u32 = 30;
/// How far our metered exposure goes to its target in a frame, in stops.
const ADAPT: f32 = 0.1;

// ---------------------------------------------------------------------------
// Settings
// ---------------------------------------------------------------------------

/// What the layer's settings set (`larp_game::settings` `Target::Dlss5`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Knob {
    /// Off (0) or on (1).
    On,
    /// The effect overall, 0 to 1 (`DLSSNR.Intensity`).
    Intensity,
    /// Changes to detail, shadows and materials, 0 to 1
    /// (`DLSSNR.LocalStructureStrength`).
    Structure,
    /// Changes to lightness, darkness and colour, 0 to 1
    /// (`DLSSNR.LocalToneStrength`).
    Tone,
    /// The model: 0, 1 or 2 (RTX Remix's "Model A", "B", "C"; `DLSSNR.Style`).
    Model,
    /// Characters found by the model's own mask changed by this much, 0
    /// to 1 (`DLSSNR.SkinStructureStrength`); below 0, no such mask.
    Characters,
}

/// The defaults (RTX Remix's): off, intensity 1, structure 0.7, tone 0.3,
/// model A, characters 0.5.
const DEFAULTS: [f32; 6] = [0.0, 1.0, 0.7, 0.3, 0.0, 0.5];

/// The values asked, as `f32` bits, in [`Knob`]'s order.
static ASKED: [AtomicU32; 6] = [
    AtomicU32::new(0),
    AtomicU32::new(0x3F80_0000),
    AtomicU32::new(0x3F33_3333),
    AtomicU32::new(0x3E99_999A),
    AtomicU32::new(0),
    AtomicU32::new(0x3F00_0000),
];

/// Sets a knob (`None`: its default); taken at the next evaluation.
pub fn set(knob: Knob, value: Option<f64>) {
    let i = knob as usize;
    let v = value.filter(|v| v.is_finite()).map_or(DEFAULTS[i], |v| v as f32);
    let v = match knob {
        Knob::On => f32::from(v >= 0.5),
        Knob::Model => v.round().clamp(0.0, 2.0),
        Knob::Characters if v < 0.0 => -1.0,
        _ => v.clamp(0.0, 1.0),
    };
    ASKED[i].store(v.to_bits(), Relaxed);
}

fn knob(knob: Knob) -> f32 {
    f32::from_bits(ASKED[knob as usize].load(Relaxed))
}

/// Whether DLSS 5 is asked for.
pub fn asked() -> bool {
    knob(Knob::On) >= 0.5
}

// ---------------------------------------------------------------------------
// NGX: the runtime's folder, its answer, the feature
// ---------------------------------------------------------------------------

/// The folder of NVIDIA's DLSSNR runtime (`nvngx_dlssnr.dll`), from
/// `LARP_DLSS5_PATH`: added to NGX's search paths at init
/// (`crate::dlss` `prepare`).
pub(crate) fn runtime_folder() -> Option<String> {
    std::env::var("LARP_DLSS5_PATH").ok().map(|p| p.trim().to_owned()).filter(|p| !p.is_empty())
}

/// What NGX's capability parameters said of DLSSNR at init.
struct Answer {
    available: bool,
    line: String,
}

static ANSWER: OnceLock<Answer> = OnceLock::new();

/// The core's functions DLSS's [`Ngx`] does not keep.
struct Core {
    get_capability: GetParams,
    destroy: DestroyParams,
}

static CORE: OnceLock<Core> = OnceLock::new();

/// NGX's capability parameters at init (`crate::dlss` `prepare`): whether
/// DLSSNR is there, said in the log.
pub(crate) fn capabilities(map: &Map, get_capability: GetParams, destroy: DestroyParams) {
    let _ = CORE.set(Core { get_capability, destroy });
    let available = map.get_i32(c"DLSSNR.Available");
    let old_driver = map.get_i32(c"DLSSNR.NeedsUpdatedDriver");
    let major = map.get_u32(c"DLSSNR.MinDriverVersionMajor");
    let minor = map.get_u32(c"DLSSNR.MinDriverVersionMinor");
    let init = map.get_i32(c"DLSSNR.FeatureInitResult");
    let folder = runtime_folder();
    let ok = available == Some(1) && old_driver.is_none_or(|v| v == 0);
    let line = format!(
        "DLSSNR.Available {available:?}, FeatureInitResult {}, NeedsUpdatedDriver {old_driver:?}, driver at least \
         {}; runtime folder {}",
        init.map_or("none".to_owned(), |r| format!("{:#x}", r as u32)),
        match (major, minor) {
            (Some(a), Some(b)) => format!("{a}.{b}"),
            _ => "not said".to_owned(),
        },
        folder.as_deref().unwrap_or("none (LARP_DLSS5_PATH unset; NGX's own folders)"),
    );
    if ok {
        tracing::info!("DLSS 5: available (NVIDIA's DLSSNR through NGX): {line}");
    } else {
        tracing::info!("DLSS 5: not available: {line}");
    }
    let _ = ANSWER.set(Answer { available: ok, line });
}

/// A DLSSNR feature and the parameter map it is evaluated with. Released
/// when the last share goes: ours, and each host list's that evaluated it.
struct Feature {
    handle: usize,
    params: usize,
    size: [u32; 2],
}

// SAFETY: two integers that name NGX objects; they are used under the NGX
// lock (`crate::dlss::lock`).
unsafe impl Send for Feature {}
// SAFETY: as above.
unsafe impl Sync for Feature {}

impl Drop for Feature {
    fn drop(&mut self) {
        let (Some(ngx), Some(core)) = (crate::dlss::ngx(), CORE.get()) else { return };
        let _held = crate::dlss::lock();
        // SAFETY: a handle and a map from the core, used by nothing that is
        // still to run (every list that evaluated it held a share).
        unsafe {
            let result = (ngx.release)(self.handle as *mut c_void);
            if !succeeded(result) {
                tracing::warn!(result = format_args!("{result:#x}"), "DLSS 5: a feature could not be released");
            }
            (core.destroy)(self.params as *mut Params);
        }
        RELEASED.fetch_add(1, Relaxed);
    }
}

/// Makes a feature on open list `list` for an output of `size`. Err: NGX's
/// result.
fn make_feature(ngx: &Ngx, core: &Core, list: *mut c_void, size: [u32; 2]) -> Result<Feature, u32> {
    let _held = crate::dlss::lock();
    let mut params = std::ptr::null_mut();
    // SAFETY: the export; it writes the map's pointer.
    let result = unsafe { (core.get_capability)(&mut params) };
    if !succeeded(result) || params.is_null() {
        return Err(result);
    }
    let map = Map { params, layout: ngx.layout };
    map.set_u32(c"CreationNodeMask", 1);
    map.set_u32(c"VisibilityNodeMask", 1);
    map.set_u32(c"DLSSNR.Width", size[0]);
    map.set_u32(c"DLSSNR.Height", size[1]);
    map.set_i32(c"DLSSNR.Hint.Render.Preset", PRESET_B);
    let mut handle = std::ptr::null_mut();
    if let Some(host) = crate::host::host() {
        host.log_video_memory("right before the DLSS 5 feature is made");
    }
    // SAFETY: an open host list, a map of the core's and its out pointer.
    let result = unsafe { (ngx.create)(list, FEATURE, params, &mut handle) };
    if let Some(host) = crate::host::host() {
        host.log_video_memory("right after the DLSS 5 feature is made");
    }
    if !succeeded(result) || handle.is_null() {
        // SAFETY: a map from `get_capability`.
        unsafe { (core.destroy)(params) };
        return Err(result);
    }
    MADE.fetch_add(1, Relaxed);
    Ok(Feature { handle: handle as usize, params: params as usize, size })
}

// ---------------------------------------------------------------------------
// The passes of ours
// ---------------------------------------------------------------------------

const SOURCE: &str = r#"
cbuffer Constants : register(b0) {
    uint2 size;       // the picture's
    uint2 mask_size;  // the inputs'
    float scale;      // one over the pre-exposure
    uint flags;       // 1: linear HDR; 2: an exposure texture; 4: a reset
    uint serial;      // the run's number
    float adapt;      // the metered exposure's step to its target
};
Texture2D<float4> exposure_texture : register(t0);
RWTexture2D<float4> picture : register(u0);
RWTexture2D<float4> model_in : register(u1);
RWTexture2D<float4> mask : register(u2);
RWTexture2D<float4> model_out : register(u3);
// 0: sum of (log2 luminance + 20) * 64; 4: pixels in it; 8: the exposure;
// 12: 1 once there is one; 16: sum of |shown after - before| * 4096;
// 20: sum of the shown level before * 4096; 24: pixels in both; 28: serial.
RWByteAddressBuffer meters : register(u4);

static const uint STEP = 8;  // every 8th pixel of every 8th row is metered

float exposure() {
    if (flags & 2) {
        float t = exposure_texture.Load(int3(0, 0, 0)).r;
        return t > 0.0 && t < 1.0e30 ? scale * t : scale;
    }
    return asfloat(meters.Load(8));
}
bool3 not_finite(float3 c) {
    return (asuint(c) & 0x7F800000) == 0x7F800000;
}
float3 aces(float3 x) {
    return saturate((x * (2.51 * x + 0.03)) / (x * (2.43 * x + 0.59) + 0.14));
}
float3 to_display(float3 c) {
    return c <= 0.0031308 ? c * 12.92 : 1.055 * pow(max(c, 1.0e-8), 1.0 / 2.4) - 0.055;
}
float3 to_linear(float3 c) {
    return c <= 0.04045 ? c / 12.92 : pow(max((c + 0.055) / 1.055, 1.0e-8), 2.4);
}
float3 shown(float3 c, float e) {
    c = not_finite(c) ? 0.0 : max(c, 0.0);
    return (flags & 1) ? to_display(aces(c * e)) : saturate(c);
}
float level(float3 c) {
    return dot(c, float3(0.2126, 0.7152, 0.0722));
}

[numthreads(8, 8, 1)]
void meter(uint3 id : SV_DispatchThreadID) {
    uint2 p = id.xy * STEP + STEP / 2;
    if (any(p >= size)) return;
    float3 c = picture[p].rgb;
    if (any(not_finite(c))) return;
    float l = level(max(c, 0.0));
    if (l < 1.0e-6) return;  // black says nothing of the light
    uint was;
    meters.InterlockedAdd(0, uint((clamp(log2(l), -20.0, 20.0) + 20.0) * 64.0 + 0.5), was);
    meters.InterlockedAdd(4, 1, was);
}

[numthreads(1, 1, 1)]
void settle(uint3 id : SV_DispatchThreadID) {
    uint n = meters.Load(4);
    bool known = meters.Load(12) == 1;
    float e = known ? asfloat(meters.Load(8)) : scale;
    if (n > 0) {
        float target = 0.18 / exp2(float(meters.Load(0)) / float(n) / 64.0 - 20.0);
        e = known && !(flags & 4) ? exp2(lerp(log2(e), log2(target), adapt)) : target;
        known = true;
    }
    meters.Store4(0, uint4(0, 0, asuint(e), known ? 1 : 0));
    meters.Store4(16, uint4(0, 0, 0, serial));
}

[numthreads(8, 8, 1)]
void encode(uint3 id : SV_DispatchThreadID) {
    uint2 p = id.xy;
    if (all(p < mask_size)) mask[p] = float4(1.0, 1.0, 1.0, 1.0);
    if (any(p >= size)) return;
    model_in[p] = float4(shown(picture[p].rgb, exposure()), 1.0);
}

[numthreads(8, 8, 1)]
void decode(uint3 id : SV_DispatchThreadID) {
    uint2 p = id.xy;
    if (any(p >= size)) return;
    float4 c = picture[p];
    float3 s = model_out[p].rgb;
    float e = exposure();
    float3 r = c.rgb;
    if (!any(not_finite(s)) && !any(not_finite(c.rgb))) {
        s = saturate(s);
        r = s;
        if (flags & 1) {
            float3 x = max(c.rgb, 0.0) * e;
            float3 curved = aces(x);
            r = to_linear(s) * (x / max(curved, 1.0e-6)) / e;
            float3 before = to_display(curved);
            float bright = smoothstep(1.0, 8.0, max(max(x.r, x.g), x.b));
            float shoulder = smoothstep(0.75, 0.99, max(max(before.r, before.g), before.b));
            r = min(lerp(r, c.rgb, bright * shoulder), 65504.0);
        }
        picture[p] = float4(r, c.a);
    }
    if (all(p % STEP == STEP / 2)) {
        float3 before = shown(c.rgb, e);
        float3 moved = abs(shown(r, e) - before);
        uint was;
        meters.InterlockedAdd(16, uint(dot(moved, 1.0 / 3.0) * 4096.0 + 0.5), was);
        meters.InterlockedAdd(20, uint(dot(before, 1.0 / 3.0) * 4096.0 + 0.5), was);
        meters.InterlockedAdd(24, 1, was);
    }
}

// The tests' picture: a colour ramp with some detail, `scale` bright.
[numthreads(8, 8, 1)]
void fill(uint3 id : SV_DispatchThreadID) {
    uint2 p = id.xy;
    if (any(p >= size)) return;
    float2 u = float2(p) / float2(size);
    float d = 0.5 + 0.5 * sin(float(p.x) * 0.07) * sin(float(p.y) * 0.05);
    picture[p] = float4(float3(0.2 + 0.8 * u.x, 0.3 + 0.5 * u.y, 0.25) * (0.5 + d) * scale, 1.0);
}
"#;

/// The passes' entries, in the order of [`Pass::pipelines`].
const ENTRIES: [windows::core::PCSTR; 5] = [
    windows::core::s!("encode"),
    windows::core::s!("decode"),
    windows::core::s!("meter"),
    windows::core::s!("settle"),
    windows::core::s!("fill"),
];
const ENCODE: usize = 0;
const DECODE: usize = 1;
const METER: usize = 2;
const SETTLE: usize = 3;
#[cfg(test)]
const FILL: usize = 4;

/// The constants (`cbuffer Constants`).
#[repr(C)]
#[derive(Clone, Copy)]
struct Constants {
    size: [u32; 2],
    mask_size: [u32; 2],
    scale: f32,
    flags: u32,
    serial: u32,
    adapt: f32,
}
const CONSTANTS: u32 = (size_of::<Constants>() / 4) as u32;
const _: () = assert!(CONSTANTS == 8);
const HDR: u32 = 1;
const EXPOSURE: u32 = 2;
const RESET: u32 = 4;
/// Every how many pixels one is metered, each way (the shader's `STEP`).
const STEP: u32 = 8;

/// Views of one run: t0, then u0 to u4.
const PER_RUN: u32 = 6;
/// Runs whose views and read-back are kept apart (rings).
const RUNS: u32 = 16;
/// The runs after which a run's read-back is read: more than the title has
/// in flight.
const READ_AFTER: u32 = 8;
/// Bytes of the meters' buffer (the shader's `meters`).
const METERS: u64 = 32;

/// Why DLSS 5 was given up for the run.
static GIVEN_UP: OnceLock<String> = OnceLock::new();

fn give_up(why: String) {
    if GIVEN_UP.set(why.clone()).is_ok() {
        tracing::warn!("DLSS 5: given up for the run; the picture stays as DLSS made it: {why}");
    }
}

/// Our textures for one picture size and inputs' size.
#[derive(Clone)]
struct Kit {
    size: [u32; 2],
    mask_size: [u32; 2],
    model_in: ID3D12Resource,
    model_out: ID3D12Resource,
    mask: ID3D12Resource,
}

/// What the passes record with: the heap of their views, the root
/// signature, a pipeline for each entry (made at its first use), our
/// textures, and the feature.
struct Pass {
    views: ID3D12DescriptorHeap,
    cpu: usize,
    gpu: u64,
    step: u32,
    next: AtomicU32,
    root: ID3D12RootSignature,
    pipelines: [OnceLock<Option<ID3D12PipelineState>>; ENTRIES.len()],
    /// The meters' sums and the exposure, kept from run to run.
    meters: ID3D12Resource,
    /// Each run's meters, read back, and where they are mapped.
    back: ID3D12Resource,
    map: usize,
    kit: Mutex<Option<Kit>>,
    feature: Mutex<Option<Arc<Feature>>>,
    /// The output size the last refused creation was for.
    refused: Mutex<Option<[u32; 2]>>,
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
        let ranges = [
            D3D12_DESCRIPTOR_RANGE {
                RangeType: D3D12_DESCRIPTOR_RANGE_TYPE_SRV,
                NumDescriptors: 1,
                BaseShaderRegister: 0,
                RegisterSpace: 0,
                OffsetInDescriptorsFromTableStart: 0,
            },
            D3D12_DESCRIPTOR_RANGE {
                RangeType: D3D12_DESCRIPTOR_RANGE_TYPE_UAV,
                NumDescriptors: 5,
                BaseShaderRegister: 0,
                RegisterSpace: 0,
                OffsetInDescriptorsFromTableStart: 1,
            },
        ];
        let params = [
            crate::host::root_param_constants(0, CONSTANTS),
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
            NumStaticSamplers: 0,
            pStaticSamplers: std::ptr::null(),
            Flags: D3D12_ROOT_SIGNATURE_FLAG_NONE,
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
                NumDescriptors: PER_RUN * RUNS,
                Flags: D3D12_DESCRIPTOR_HEAP_FLAG_SHADER_VISIBLE,
                NodeMask: 0,
            })?;
            let meters = buffer(device, D3D12_HEAP_TYPE_DEFAULT, METERS)?;
            let back = buffer(device, D3D12_HEAP_TYPE_READBACK, METERS * u64::from(RUNS))?;
            let mut map = std::ptr::null_mut();
            back.Map(0, None, Some(&mut map))?;
            Ok(Pass {
                meters,
                back,
                map: map as usize,
                cpu: views.GetCPUDescriptorHandleForHeapStart().ptr,
                gpu: views.GetGPUDescriptorHandleForHeapStart().ptr,
                step: device.GetDescriptorHandleIncrementSize(kind),
                views,
                next: AtomicU32::new(0),
                root,
                pipelines: [const { OnceLock::new() }; ENTRIES.len()],
                kit: Mutex::new(None),
                feature: Mutex::new(None),
                refused: Mutex::new(None),
            })
        }
    }

    /// The meters of run `serial`, if the card has run it and no later run
    /// has taken its place.
    fn measured(&self, serial: u32) -> Option<Measured> {
        let at = (self.map + (u64::from(serial % RUNS) * METERS) as usize) as *const u32;
        // SAFETY: the read-back buffer's mapping, kept for the process, and
        // a run's place in it.
        measure(std::array::from_fn(|i| unsafe { at.add(i).read_volatile() }), serial)
    }

    /// The pipeline of entry `entry` ([`ENTRIES`]).
    fn pipeline(&self, device: &ID3D12Device, entry: usize) -> Option<&ID3D12PipelineState> {
        self.pipelines[entry]
            .get_or_init(|| {
                let made = crate::host::compile(SOURCE, ENTRIES[entry], windows::core::s!("cs_5_1")).and_then(|code| {
                    // SAFETY: the description points at the live code and
                    // root signature through the call.
                    unsafe {
                        device.CreateComputePipelineState(&D3D12_COMPUTE_PIPELINE_STATE_DESC {
                            pRootSignature: std::mem::transmute_copy(&self.root),
                            CS: D3D12_SHADER_BYTECODE { pShaderBytecode: code.as_ptr().cast(), BytecodeLength: code.len() },
                            ..Default::default()
                        })
                    }
                });
                made.map_err(|e| give_up(format!("its pipeline {entry} ({e})"))).ok()
            })
            .as_ref()
    }

    /// Our textures for a picture of `size` and inputs of `mask_size`: the
    /// ones there are if they fit, else new ones.
    fn kit(&self, device: &ID3D12Device, size: [u32; 2], mask_size: [u32; 2]) -> Option<Kit> {
        let mut kit = self.kit.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(k) = kit.as_ref()
            && k.size == size
            && k.mask_size == mask_size
        {
            return Some(k.clone());
        }
        let made = (|| -> windows::core::Result<Kit> {
            Ok(Kit {
                size,
                mask_size,
                model_in: texture(device, size, DXGI_FORMAT_R16G16B16A16_FLOAT)?,
                model_out: texture(device, size, DXGI_FORMAT_R16G16B16A16_FLOAT)?,
                mask: texture(device, mask_size, DXGI_FORMAT_R8G8B8A8_UNORM)?,
            })
        })();
        match made {
            Ok(k) => {
                tracing::info!(
                    picture = format_args!("{}x{}", size[0], size[1]),
                    inputs = format_args!("{}x{}", mask_size[0], mask_size[1]),
                    "DLSS 5: textures made for the model's input, output and control mask"
                );
                *kit = Some(k.clone());
                Some(k)
            }
            Err(e) => {
                give_up(format!("its textures for {}x{} ({e})", size[0], size[1]));
                None
            }
        }
    }

    /// The feature for an output of `size`, made on `list` if there is none
    /// for that size. None: refused (said once).
    fn feature(&self, ngx: &Ngx, core: &Core, list: *mut c_void, size: [u32; 2]) -> Option<Arc<Feature>> {
        let mut slot = self.feature.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(f) = slot.as_ref()
            && f.size == size
        {
            return Some(f.clone());
        }
        let mut refused = self.refused.lock().unwrap_or_else(|e| e.into_inner());
        if *refused == Some(size) {
            return None;
        }
        match make_feature(ngx, core, list, size) {
            Ok(f) => {
                tracing::info!(
                    output = format_args!("{}x{}", size[0], size[1]),
                    preset = "B",
                    "DLSS 5: feature made (NVIDIA's DLSSNR)"
                );
                let f = Arc::new(f);
                // The old one's share goes; lists that ran it hold theirs.
                *slot = Some(f.clone());
                *refused = None;
                Some(f)
            }
            Err(result) => {
                *refused = Some(size);
                tracing::warn!(
                    result = format_args!("{result:#x}"),
                    output = format_args!("{}x{}", size[0], size[1]),
                    "DLSS 5: NGX refused to make the feature; not tried again for this size"
                );
                None
            }
        }
    }
}

/// A texture of ours in the common layout, for every use there
/// (simultaneous access).
fn texture(device: &ID3D12Device, size: [u32; 2], format: DXGI_FORMAT) -> windows::core::Result<ID3D12Resource> {
    let desc = D3D12_RESOURCE_DESC {
        Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE2D,
        Alignment: 0,
        Width: u64::from(size[0]),
        Height: size[1],
        DepthOrArraySize: 1,
        MipLevels: 1,
        Format: format,
        SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
        Layout: D3D12_TEXTURE_LAYOUT_UNKNOWN,
        Flags: D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS | D3D12_RESOURCE_FLAG_ALLOW_SIMULTANEOUS_ACCESS,
    };
    let heap = D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_DEFAULT, ..Default::default() };
    let mut made: Option<ID3D12Resource> = None;
    // SAFETY: plain creation of a texture.
    unsafe {
        device.CreateCommittedResource(&heap, D3D12_HEAP_FLAG_NONE, &desc, D3D12_RESOURCE_STATE_COMMON, None, &mut made)?;
    }
    let made = made.ok_or_else(windows::core::Error::empty)?;
    crate::hostmem::committed(crate::hostmem::Pool::Dlss5, &heap, &made);
    Ok(made)
}

/// A buffer of ours: on the card, written by shaders, or read back.
fn buffer(device: &ID3D12Device, kind: D3D12_HEAP_TYPE, bytes: u64) -> windows::core::Result<ID3D12Resource> {
    let back = kind == D3D12_HEAP_TYPE_READBACK;
    let desc = D3D12_RESOURCE_DESC {
        Dimension: D3D12_RESOURCE_DIMENSION_BUFFER,
        Width: bytes,
        Height: 1,
        DepthOrArraySize: 1,
        MipLevels: 1,
        SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
        Layout: D3D12_TEXTURE_LAYOUT_ROW_MAJOR,
        Flags: if back { D3D12_RESOURCE_FLAG_NONE } else { D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS },
        ..Default::default()
    };
    let heap = D3D12_HEAP_PROPERTIES { Type: kind, ..Default::default() };
    let state = if back { D3D12_RESOURCE_STATE_COPY_DEST } else { D3D12_RESOURCE_STATE_COMMON };
    let mut made: Option<ID3D12Resource> = None;
    // SAFETY: plain creation of a buffer (zeroed by the system).
    unsafe { device.CreateCommittedResource(&heap, D3D12_HEAP_FLAG_NONE, &desc, state, None, &mut made)? };
    let made = made.ok_or_else(windows::core::Error::empty)?;
    crate::hostmem::committed(crate::hostmem::Pool::Dlss5, &heap, &made);
    Ok(made)
}

/// What a run did to the picture, from its meters.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Measured {
    /// The exposure the curve took the title's colours at (none metered
    /// yet, or the title's own texture: what the buffer holds).
    pub(crate) exposure: f32,
    /// The picture's mean level as the model saw it, 0 to 1 (a display's
    /// values), and how far the passes moved it on average.
    pub(crate) level: f32,
    pub(crate) change: f32,
    /// The pixels metered.
    pub(crate) pixels: u32,
}

/// The meters `words` of run `serial`; none if they are another run's or
/// hold no pixel.
fn measure(words: [u32; 8], serial: u32) -> Option<Measured> {
    let pixels = words[6];
    (words[7] == serial && pixels > 0).then(|| Measured {
        exposure: f32::from_bits(words[2]),
        level: (f64::from(words[5]) / 4096.0 / f64::from(pixels)) as f32,
        change: (f64::from(words[4]) / 4096.0 / f64::from(pixels)) as f32,
        pixels,
    })
}

/// The pixels a picture of `size` has metered.
fn metered(size: [u32; 2]) -> u32 {
    let side = |n: u32| (n + STEP / 2 - 1) / STEP;
    side(size[0]) * side(size[1])
}

/// Whether shaders on the host can read and write `format` through a
/// typed unordered access view.
fn loads_and_stores(device: &ID3D12Device, format: DXGI_FORMAT) -> bool {
    let mut support = D3D12_FEATURE_DATA_FORMAT_SUPPORT { Format: format, ..Default::default() };
    // SAFETY: a plain query into a struct of its size.
    let asked = unsafe {
        device.CheckFeatureSupport(D3D12_FEATURE_FORMAT_SUPPORT, (&raw mut support).cast(), size_of_val(&support) as u32)
    };
    asked.is_ok()
        && support.Support1.0 & D3D12_FORMAT_SUPPORT1_TYPED_UNORDERED_ACCESS_VIEW.0 != 0
        && support.Support2.0 & D3D12_FORMAT_SUPPORT2_UAV_TYPED_LOAD.0 != 0
        && support.Support2.0 & D3D12_FORMAT_SUPPORT2_UAV_TYPED_STORE.0 != 0
}

/// Whether shaders can load `format` through a shader resource view.
fn loadable(device: &ID3D12Device, format: DXGI_FORMAT) -> bool {
    let mut support = D3D12_FEATURE_DATA_FORMAT_SUPPORT { Format: format, ..Default::default() };
    // SAFETY: as in `loads_and_stores`.
    let asked = unsafe {
        device.CheckFeatureSupport(D3D12_FEATURE_FORMAT_SUPPORT, (&raw mut support).cast(), size_of_val(&support) as u32)
    };
    asked.is_ok() && support.Support1.0 & D3D12_FORMAT_SUPPORT1_SHADER_LOAD.0 != 0
}

/// Everything before and after, for every resource: between our passes,
/// NGX and what follows (our textures stay in the common layout, the
/// title's output in the unordered access one).
fn flush(list7: &ID3D12GraphicsCommandList7) {
    let barrier = D3D12_GLOBAL_BARRIER {
        SyncBefore: D3D12_BARRIER_SYNC_ALL,
        SyncAfter: D3D12_BARRIER_SYNC_ALL,
        AccessBefore: D3D12_BARRIER_ACCESS_COMMON,
        AccessAfter: D3D12_BARRIER_ACCESS_COMMON,
    };
    let group = D3D12_BARRIER_GROUP {
        Type: D3D12_BARRIER_TYPE_GLOBAL,
        NumBarriers: 1,
        Anonymous: D3D12_BARRIER_GROUP_0 { pGlobalBarriers: &barrier },
    };
    // SAFETY: an open list and a group pointing at a live barrier.
    unsafe { list7.Barrier(&[group]) };
}

/// What `crate::dlss` `dispatch` hands over after DLSS evaluated: host
/// resources (borrowed for the call) and the dispatch's values.
pub(crate) struct Taken {
    /// The title's output, DLSS's picture, in the unordered access layout.
    pub(crate) picture: *mut c_void,
    /// DLSS's depth and motion vectors, readable by shaders.
    pub(crate) depth: *mut c_void,
    pub(crate) vectors: *mut c_void,
    /// The title's exposure texture, if it gave one.
    pub(crate) exposure: Option<*mut c_void>,
    /// The part of depth and motion vectors that holds this frame.
    pub(crate) inputs: [u32; 2],
    /// What turns the motion vectors into pixels of the inputs.
    pub(crate) vectors_scale: [f32; 2],
    pub(crate) pre_exposure: f32,
    pub(crate) reset: bool,
    /// The context's FFX_HDR and FFX_DEPTH_INVERTED.
    pub(crate) hdr: bool,
    pub(crate) depth_inverted: bool,
}

/// Records `encode`, the feature's evaluation and `decode` into open list
/// `list` (its `ID3D12GraphicsCommandList7` form `list7`). NGX's result.
#[allow(clippy::too_many_arguments)]
fn run(
    device: &ID3D12Device,
    list: &ID3D12GraphicsCommandList,
    list7: &ID3D12GraphicsCommandList7,
    pass: &Pass,
    kit: &Kit,
    feature: &Feature,
    ngx: &Ngx,
    taken: &Taken,
    picture: &ID3D12Resource,
    format: DXGI_FORMAT,
    reset: bool,
) -> u32 {
    let [Some(encode), Some(decode), Some(meter), Some(settle)] = [ENCODE, DECODE, METER, SETTLE].map(|e| pass.pipeline(device, e))
    else {
        return 0xBAD0_0000;
    };
    let serial = pass.next.fetch_add(1, Relaxed);
    let slot = serial % RUNS * PER_RUN;
    let cpu = |at: u32| D3D12_CPU_DESCRIPTOR_HANDLE { ptr: pass.cpu + ((slot + at) * pass.step) as usize };
    let uav = |format| D3D12_UNORDERED_ACCESS_VIEW_DESC {
        Format: format,
        ViewDimension: D3D12_UAV_DIMENSION_TEXTURE2D,
        Anonymous: D3D12_UNORDERED_ACCESS_VIEW_DESC_0 { Texture2D: D3D12_TEX2D_UAV { MipSlice: 0, PlaneSlice: 0 } },
    };
    let srv = |format| D3D12_SHADER_RESOURCE_VIEW_DESC {
        Format: format,
        ViewDimension: D3D12_SRV_DIMENSION_TEXTURE2D,
        Shader4ComponentMapping: D3D12_DEFAULT_SHADER_4_COMPONENT_MAPPING,
        Anonymous: D3D12_SHADER_RESOURCE_VIEW_DESC_0 {
            Texture2D: D3D12_TEX2D_SRV { MostDetailedMip: 0, MipLevels: 1, ..Default::default() },
        },
    };
    // SAFETY: the title's exposure texture, alive through the call.
    let exposure = taken.exposure.as_ref().and_then(|e| unsafe { ID3D12Resource::from_raw_borrowed(e) }).and_then(|e| {
        // SAFETY: a live resource.
        let d = unsafe { e.GetDesc() };
        (d.Dimension == D3D12_RESOURCE_DIMENSION_TEXTURE2D && loadable(device, d.Format)).then_some((e, d.Format))
    });
    let mut flags = 0;
    if taken.hdr {
        flags |= HDR;
    }
    if exposure.is_some() {
        flags |= EXPOSURE;
    }
    if reset {
        flags |= RESET;
    }
    let constants = Constants {
        size: kit.size,
        mask_size: kit.mask_size,
        scale: if taken.pre_exposure.is_finite() && taken.pre_exposure > 0.0 { 1.0 / taken.pre_exposure } else { 1.0 },
        flags,
        serial,
        adapt: ADAPT,
    };
    let table = D3D12_GPU_DESCRIPTOR_HANDLE { ptr: pass.gpu + u64::from(slot * pass.step) };
    let groups = |size: [u32; 2]| (size[0].div_ceil(8), size[1].div_ceil(8));
    let start = |pipeline: &ID3D12PipelineState| {
        // SAFETY: an open list; our heap, root signature and pipeline, live
        // as long as the process; constants of the root signature's count.
        unsafe {
            list.SetDescriptorHeaps(&[Some(pass.views.clone())]);
            list.SetComputeRootSignature(&pass.root);
            list.SetPipelineState(pipeline);
            list.SetComputeRoot32BitConstants(0, CONSTANTS, (&raw const constants).cast(), 0);
            list.SetComputeRootDescriptorTable(1, table);
        }
    };
    // SAFETY: slots of our heap and live resources.
    unsafe {
        match exposure {
            Some((e, f)) => device.CreateShaderResourceView(e, Some(&srv(f)), cpu(0)),
            None => device.CreateShaderResourceView(None::<&ID3D12Resource>, Some(&srv(DXGI_FORMAT_R32_FLOAT)), cpu(0)),
        }
        device.CreateUnorderedAccessView(picture, None::<&ID3D12Resource>, Some(&uav(format)), cpu(1));
        device.CreateUnorderedAccessView(&kit.model_in, None::<&ID3D12Resource>, Some(&uav(DXGI_FORMAT_R16G16B16A16_FLOAT)), cpu(2));
        device.CreateUnorderedAccessView(&kit.mask, None::<&ID3D12Resource>, Some(&uav(DXGI_FORMAT_R8G8B8A8_UNORM)), cpu(3));
        device.CreateUnorderedAccessView(&kit.model_out, None::<&ID3D12Resource>, Some(&uav(DXGI_FORMAT_R16G16B16A16_FLOAT)), cpu(4));
        let raw = D3D12_UNORDERED_ACCESS_VIEW_DESC {
            Format: DXGI_FORMAT_R32_TYPELESS,
            ViewDimension: D3D12_UAV_DIMENSION_BUFFER,
            Anonymous: D3D12_UNORDERED_ACCESS_VIEW_DESC_0 {
                Buffer: D3D12_BUFFER_UAV {
                    NumElements: (METERS / 4) as u32,
                    Flags: D3D12_BUFFER_UAV_FLAG_RAW,
                    ..Default::default()
                },
            },
        };
        device.CreateUnorderedAccessView(&pass.meters, None::<&ID3D12Resource>, Some(&raw), cpu(5));
    }
    crate::shows::wrote(cpu(1), Some(picture), "as DLSS 5's view of the upscaled picture");
    crate::shows::wrote(cpu(2), Some(&kit.model_in), "as DLSS 5's view of the model's input");
    crate::shows::wrote(cpu(3), Some(&kit.mask), "as DLSS 5's view of its control mask");
    crate::shows::wrote(cpu(4), Some(&kit.model_out), "as DLSS 5's view of the model's output");
    crate::shows::wrote(cpu(5), Some(&pass.meters), "as DLSS 5's view of its meters");
    let whole = [kit.size[0].max(kit.mask_size[0]), kit.size[1].max(kit.mask_size[1])];
    flush(list7);
    start(meter);
    let (x, y) = groups(kit.size.map(|n| n.div_ceil(STEP)));
    // SAFETY: an open list with our pipeline bound.
    unsafe { list.Dispatch(x, y, 1) };
    flush(list7);
    start(settle);
    // SAFETY: as above.
    unsafe { list.Dispatch(1, 1, 1) };
    flush(list7);
    start(encode);
    let (x, y) = groups(whole);
    // SAFETY: an open list with our pipeline bound.
    unsafe { list.Dispatch(x, y, 1) };
    flush(list7);
    let result = {
        let _held = crate::dlss::lock();
        let map = Map { params: feature.params as *mut Params, layout: ngx.layout };
        let [w, h] = kit.size;
        let [iw, ih] = taken.inputs;
        let none = std::ptr::null_mut();
        map.set_resource(c"DLSSNR.Color", kit.model_in.as_raw());
        map.set_resource(c"DLSSNR.Output", kit.model_out.as_raw());
        map.set_resource(c"DLSSNR.Backbuffer", none);
        map.set_resource(c"DLSSNR.MVec", taken.vectors);
        map.set_resource(c"DLSSNR.Depth", taken.depth);
        map.set_resource(c"DLSSNR.BidirectionalDistortionField", none);
        map.set_resource(c"DLSSNR.ControlMask", kit.mask.as_raw());
        map.set_resource(c"DLSSNR.UI", none);
        map.set_resource(c"DLSSNR.UIAlpha", none);
        let characters = knob(Knob::Characters);
        map.set_f32(c"DLSSNR.LocalToneStrength", knob(Knob::Tone));
        map.set_f32(c"DLSSNR.LocalStructureStrength", knob(Knob::Structure));
        map.set_u32(c"DLSSNR.Style", knob(Knob::Model) as u32);
        map.set_i32(c"DLSSNR.UseAutoMask", i32::from(characters >= 0.0));
        map.set_i32(c"DLSSNR.MaskBlendMode", if characters >= 0.0 { BLEND_MIN } else { BLEND_NONE });
        map.set_f32(c"DLSSNR.SkinStructureStrength", characters.max(0.0));
        map.set_i32(c"DLSSNR.Reset", i32::from(reset));
        map.set_i32(c"DLSSNR.DepthInverted", i32::from(taken.depth_inverted));
        map.set_i32(c"DLSSNR.Enabled", 1);
        map.set_i32(c"DLSSNR.UICorrection", 0);
        map.set_f32(c"DLSSNR.Intensity", knob(Knob::Intensity));
        map.set_f32(c"DLSSNR.MVecScaleX", taken.vectors_scale[0]);
        map.set_f32(c"DLSSNR.MVecScaleY", taken.vectors_scale[1]);
        let rects: [(&std::ffi::CStr, &std::ffi::CStr, &std::ffi::CStr, &std::ffi::CStr, [u32; 2]); 7] = [
            (c"DLSSNR.ColorSubrectBaseX", c"DLSSNR.ColorSubrectBaseY", c"DLSSNR.ColorSubrectWidth", c"DLSSNR.ColorSubrectHeight", [w, h]),
            (c"DLSSNR.OutputSubrectBaseX", c"DLSSNR.OutputSubrectBaseY", c"DLSSNR.OutputSubrectWidth", c"DLSSNR.OutputSubrectHeight", [w, h]),
            (c"DLSSNR.BackbufferSubrectBaseX", c"DLSSNR.BackbufferSubrectBaseY", c"DLSSNR.BackbufferSubrectWidth", c"DLSSNR.BackbufferSubrectHeight", [0, 0]),
            (c"DLSSNR.MVecSubrectBaseX", c"DLSSNR.MVecSubrectBaseY", c"DLSSNR.MVecSubrectWidth", c"DLSSNR.MVecSubrectHeight", [iw, ih]),
            (c"DLSSNR.DepthSubrectBaseX", c"DLSSNR.DepthSubrectBaseY", c"DLSSNR.DepthSubrectWidth", c"DLSSNR.DepthSubrectHeight", [iw, ih]),
            (
                c"DLSSNR.ControlMaskSubrectBaseX",
                c"DLSSNR.ControlMaskSubrectBaseY",
                c"DLSSNR.ControlMaskSubrectWidth",
                c"DLSSNR.ControlMaskSubrectHeight",
                kit.mask_size,
            ),
            (c"DLSSNR.UISubrectBaseX", c"DLSSNR.UISubrectBaseY", c"DLSSNR.UISubrectWidth", c"DLSSNR.UISubrectHeight", [0, 0]),
        ];
        for (x, y, width, height, size) in rects {
            map.set_u32(x, 0);
            map.set_u32(y, 0);
            map.set_u32(width, size[0]);
            map.set_u32(height, size[1]);
        }
        for name in [
            c"DLSSNR.UIAlphaSubrectBaseX",
            c"DLSSNR.UIAlphaSubrectBaseY",
            c"DLSSNR.UIAlphaSubrectWidth",
            c"DLSSNR.UIAlphaSubrectHeight",
            c"DLSSNR.BidirectionalDistortionFieldSubrectBaseX",
            c"DLSSNR.BidirectionalDistortionFieldSubrectBaseY",
            c"DLSSNR.BidirectionalDistortionFieldSubrectWidth",
            c"DLSSNR.BidirectionalDistortionFieldSubrectHeight",
        ] {
            map.set_u32(name, 0);
        }
        // SAFETY: an open list, a live feature and its map.
        unsafe { (ngx.evaluate)(list.as_raw(), feature.handle as *const c_void, map.params, std::ptr::null()) }
    };
    flush(list7);
    if succeeded(result) {
        start(decode);
        let (x, y) = groups(kit.size);
        // SAFETY: an open list with our pipeline bound.
        unsafe { list.Dispatch(x, y, 1) };
        flush(list7);
        // SAFETY: the meters' buffer whole, into this run's place of the
        // read-back buffer; global barriers order the copy.
        unsafe { list.CopyBufferRegion(&pass.back, u64::from(serial % RUNS) * METERS, &pass.meters, 0, METERS) };
        flush(list7);
        if let Some(m) = serial.checked_sub(READ_AFTER).and_then(|s| pass.measured(s)) {
            say_measured(m, kit.size);
        }
    }
    result
}

// ---------------------------------------------------------------------------
// In the title's list
// ---------------------------------------------------------------------------

/// Since the last report: evaluations, failures, and dispatches DLSS 5 was
/// asked for but could not run on (not available, given up, a resource
/// missing). Since the start: features made and released.
static EVALUATED: AtomicU64 = AtomicU64::new(0);
static FAILED: AtomicU64 = AtomicU64::new(0);
static SKIPPED: AtomicU64 = AtomicU64::new(0);
static MADE: AtomicU64 = AtomicU64::new(0);
static RELEASED: AtomicU64 = AtomicU64::new(0);
/// Failed evaluations in a row.
static FAILING: AtomicU32 = AtomicU32::new(0);
/// The frame of the last evaluation (0: none yet), and the size it was at.
static LAST: AtomicU64 = AtomicU64::new(0);
static LAST_SIZE: AtomicU64 = AtomicU64::new(0);
static SAID_FIRST: AtomicBool = AtomicBool::new(false);
/// The newest run's meters that came back, and how many did since the start.
static MEASURED: Mutex<Option<Measured>> = Mutex::new(None);
static MEASURES: AtomicU64 = AtomicU64::new(0);
/// Every how many measures one is said in the log.
const SAY_EVERY: u64 = 600;

/// A run's meters came back: kept for [`status`], said at the 60th (the
/// exposure has settled) and every [`SAY_EVERY`] after.
fn say_measured(m: Measured, size: [u32; 2]) {
    *MEASURED.lock().unwrap_or_else(|e| e.into_inner()) = Some(m);
    let n = MEASURES.fetch_add(1, Relaxed) + 1;
    if n == 60 || n % SAY_EVERY == 0 {
        tracing::info!(
            change_percent = format_args!("{:.2}", m.change * 100.0),
            level = format_args!("{:.3}", m.level),
            exposure = m.exposure,
            pixels = m.pixels,
            pixels_expected = metered(size),
            evaluations = n,
            "DLSS 5: what it did to the picture (the shown picture's mean change, of full scale)"
        );
    }
}

/// DLSS evaluated into `list` (`crate::dlss` `dispatch`): where DLSS 5 is
/// asked for, it is recorded behind it (module comment), and the title's
/// state is set again by its next draw or dispatch.
pub(crate) fn record(list: &HostList, state: &mut crate::draw::State, taken: &Taken) {
    if !asked() {
        return;
    }
    let skip = || {
        SKIPPED.fetch_add(1, Relaxed);
    };
    if GIVEN_UP.get().is_some() {
        return skip();
    }
    if let Some(a) = ANSWER.get().filter(|a| !a.available) {
        static SAID: AtomicBool = AtomicBool::new(false);
        if !SAID.swap(true, Relaxed) {
            tracing::warn!("DLSS 5: asked for, and not available: the picture stays as DLSS made it: {}", a.line);
        }
        return skip();
    }
    let (Some(ngx), Some(core), Some(host)) = (crate::dlss::ngx(), CORE.get(), crate::host::host()) else {
        return skip();
    };
    if taken.depth.is_null() || taken.vectors.is_null() {
        return skip();
    }
    // SAFETY: the host texture of the title's output, alive while the
    // title's resource is, through this call.
    let Some(picture) = (unsafe { ID3D12Resource::from_raw_borrowed(&taken.picture) }) else { return skip() };
    // SAFETY: a live resource.
    let desc = unsafe { picture.GetDesc() };
    if desc.Dimension != D3D12_RESOURCE_DIMENSION_TEXTURE2D || desc.DepthOrArraySize != 1 || desc.SampleDesc.Count != 1 {
        give_up(format!("the output is no plain 2D texture ({desc:?})"));
        return skip();
    }
    if !loads_and_stores(&host.device, desc.Format) {
        give_up(format!("shaders cannot read and write the output's format {} on this host", desc.Format.0));
        return skip();
    }
    let size = [desc.Width as u32, desc.Height];
    let Some(pass) = pass(&host.device) else { return skip() };
    let Some(kit) = pass.kit(&host.device, size, taken.inputs) else { return skip() };
    let raw = list.list.as_raw();
    let Some(feature) = pass.feature(ngx, core, raw, size) else {
        // A failed creation may have set NGX's state on the list.
        state.after_foreign(list);
        return skip();
    };
    // History is reset where the title resets it, and where the last
    // evaluation was not the frame before (off, or the output's size
    // changed).
    let frame = crate::frame::current();
    let last = LAST.swap(frame, Relaxed);
    let size_key = u64::from(size[0]) << 32 | u64::from(size[1]);
    let reset = taken.reset || last == 0 || frame > last + 1 || LAST_SIZE.swap(size_key, Relaxed) != size_key;
    crate::cardzones::own(list, "layer: DLSS 5 on DLSS's picture");
    #[cfg(feature = "diagnostics")]
    list.note_op(|| "DLSS 5 (ours): DLSS's picture through NVIDIA's DLSSNR".to_owned());
    let result = run(&host.device, &list.list, list.list.seven(), pass, &kit, &feature, ngx, taken, picture, desc.Format, reset);
    state.after_foreign(list);
    list.keep(&kit.model_in);
    list.keep(&kit.model_out);
    list.keep(&kit.mask);
    list.hold(Box::new(feature));
    if succeeded(result) {
        EVALUATED.fetch_add(1, Relaxed);
        FAILING.store(0, Relaxed);
        if !SAID_FIRST.swap(true, Relaxed) {
            tracing::info!(
                output = format_args!("{}x{}", size[0], size[1]),
                inputs = format_args!("{}x{}", taken.inputs[0], taken.inputs[1]),
                hdr = taken.hdr,
                exposure_texture = taken.exposure.is_some(),
                pre_exposure = taken.pre_exposure,
                intensity = knob(Knob::Intensity),
                structure = knob(Knob::Structure),
                tone = knob(Knob::Tone),
                model = knob(Knob::Model),
                characters = knob(Knob::Characters),
                "DLSS 5: first evaluation recorded on DLSS's picture"
            );
        }
    } else {
        FAILED.fetch_add(1, Relaxed);
        let failing = FAILING.fetch_add(1, Relaxed) + 1;
        if failing == 1 {
            tracing::warn!(result = format_args!("{result:#x}"), "DLSS 5: an evaluation failed (said at the first of a row)");
        }
        if failing >= FAILURES {
            give_up(format!("{FAILURES} evaluations failed in a row (the last {result:#x})"));
        }
    }
}

/// For the settings menu: whether DLSS 5 runs, or why not.
pub fn status() -> String {
    if !asked() {
        return "Off.".to_owned();
    }
    if let Some(why) = GIVEN_UP.get() {
        return format!("Failed: {why}.");
    }
    match ANSWER.get() {
        None => return "Not available: NGX was not started (DLSS is not the upscaler, or NGX failed).".to_owned(),
        Some(a) if !a.available => return format!("Not available: {}.", a.line),
        Some(_) => {}
    }
    if crate::dlss::upscaler() != crate::dlss::DLSS {
        return "Runs on DLSS's picture: choose DLSS as the upscaler.".to_owned();
    }
    let last = LAST.load(Relaxed);
    if last != 0 && crate::frame::current() <= last + 2 {
        let key = LAST_SIZE.load(Relaxed);
        let moved = MEASURED.lock().unwrap_or_else(|e| e.into_inner()).map_or(String::new(), |m| {
            format!(", changing the picture by {:.1}% on average", m.change * 100.0)
        });
        format!("On: NVIDIA's DLSSNR on DLSS's picture, {}x{}{moved}.", key >> 32, key & 0xFFFF_FFFF)
    } else {
        "On; waiting for DLSS's next picture.".to_owned()
    }
}

/// The report's line (diagnostics builds), once DLSS 5 was asked for.
#[cfg(feature = "diagnostics")]
pub(crate) fn report(frames: f64) {
    if !asked() && MADE.load(Relaxed) == 0 {
        return;
    }
    let per = |v: &AtomicU64| v.swap(0, Relaxed) as f64 / frames;
    tracing::debug!(
        "  DLSS 5 (NVIDIA's DLSSNR on DLSS's picture) per frame: {:.2} evaluated, {:.2} failed, {:.2} asked but not \
         run; since the start {} features made, {} released{}",
        per(&EVALUATED),
        per(&FAILED),
        per(&SKIPPED),
        MADE.load(Relaxed),
        RELEASED.load(Relaxed),
        GIVEN_UP.get().map_or(String::new(), |why| format!("; given up: {why}")),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The meters' words as a measure: another run's, or none metered, are
    /// none; the count is the shader's (pixel 4 of every 8, each way).
    #[test]
    fn the_meters_are_read_as_the_shader_writes_them() {
        let words = [0, 0, 2.0f32.to_bits(), 1, 4096, 4096 * 5, 10, 7];
        let m = measure(words, 7).expect("run 7's");
        assert_eq!((m.exposure, m.pixels), (2.0, 10));
        assert!((m.change - 0.1).abs() < 1e-6 && (m.level - 0.5).abs() < 1e-6);
        assert_eq!(measure(words, 8), None);
        assert_eq!(measure([0, 0, 0, 0, 0, 0, 0, 7], 7), None);
        for n in 1..40u32 {
            assert_eq!(metered([n, 8]), (0..n).filter(|p| p % STEP == STEP / 2).count() as u32);
        }
    }

    fn half(bits: u16) -> f32 {
        let sign = if bits & 0x8000 != 0 { -1.0 } else { 1.0 };
        let exp = i32::from((bits >> 10) & 0x1F);
        let man = f32::from(bits & 0x3FF);
        sign * match exp {
            0 => man * 2f32.powi(-24),
            31 => f32::NAN,
            e => (1.0 + man / 1024.0) * 2f32.powi(e - 15),
        }
    }

    /// On the card: NGX finds NVIDIA's DLSSNR runtime, answers its
    /// availability, makes the feature for a 3840x2160 picture with
    /// 1920x1080 inputs, and runs it with our passes over twelve frames of
    /// a test picture; the picture read back is finite and changed. Prints
    /// the card's time for the model and for our passes. Then that the
    /// model's work reaches the picture: at intensity 1 it moves far more
    /// than at intensity 0 (our passes alone), and a picture 40 times as
    /// bright is shown to the model at the same level. With
    /// LARP_STREAMLINE_DIR set NGX is started by Streamline, as in the
    /// game, where the runtime was not found until 2026-12-10.
    #[test]
    #[ignore = "the card and NVIDIA's runtimes: LARP_DLSS_PATH (DLSS), LARP_DLSS5_PATH (DLSSNR), LARP_STREAMLINE_DIR (as the game); --test-threads 1"]
    fn dlss5_answers_and_runs_on_the_card() {
        let host = crate::host::host().expect("a host device");
        let device = &host.device;
        let prepared = crate::dlss::prepare();
        eprintln!("NGX: {prepared:?}; Streamline up: {}", crate::streamline::active());
        if std::env::var_os("LARP_STREAMLINE_DIR").is_some() {
            assert!(crate::streamline::active(), "Streamline is not up: {:?}", crate::streamline::status());
        }
        let answer = ANSWER.get().expect("NGX's capability parameters were read");
        eprintln!("DLSS 5: available {}: {}", answer.available, answer.line);
        assert!(answer.available, "DLSSNR is not available: {}", answer.line);
        let ngx = crate::dlss::ngx().expect("NGX ready (DLSS available: LARP_DLSS_PATH)");
        let core = CORE.get().expect("NGX's core functions");
        let pass = pass(device).expect("our heap and root signature");
        let size = [3840u32, 2160];
        let inputs = [1920u32, 1080];
        let kit = pass.kit(device, size, inputs).expect("our textures");
        // SAFETY: plain object creation; the test's own queue, lists and
        // fence; each list is closed before it runs and waited for.
        unsafe {
            let make = |size: [u32; 2], format: DXGI_FORMAT, state: D3D12_RESOURCE_STATES| -> ID3D12Resource {
                let desc = D3D12_RESOURCE_DESC {
                    Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE2D,
                    Width: u64::from(size[0]),
                    Height: size[1],
                    DepthOrArraySize: 1,
                    MipLevels: 1,
                    Format: format,
                    SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                    Flags: D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS,
                    ..Default::default()
                };
                let heap = D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_DEFAULT, ..Default::default() };
                let mut made: Option<ID3D12Resource> = None;
                device.CreateCommittedResource(&heap, D3D12_HEAP_FLAG_NONE, &desc, state, None, &mut made).expect("a texture");
                made.expect("a texture")
            };
            let picture = make(size, DXGI_FORMAT_R16G16B16A16_FLOAT, D3D12_RESOURCE_STATE_UNORDERED_ACCESS);
            let depth = make(inputs, DXGI_FORMAT_R32_FLOAT, D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE);
            let vectors = make(inputs, DXGI_FORMAT_R16G16_FLOAT, D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE);
            let queue: ID3D12CommandQueue = device
                .CreateCommandQueue(&D3D12_COMMAND_QUEUE_DESC { Type: D3D12_COMMAND_LIST_TYPE_DIRECT, ..Default::default() })
                .expect("a queue");
            let allocator: ID3D12CommandAllocator =
                device.CreateCommandAllocator(D3D12_COMMAND_LIST_TYPE_DIRECT).expect("an allocator");
            let list: ID3D12GraphicsCommandList =
                device.CreateCommandList(0, D3D12_COMMAND_LIST_TYPE_DIRECT, &allocator, None).expect("a list");
            let list7: ID3D12GraphicsCommandList7 = list.cast().expect("ID3D12GraphicsCommandList7");
            let fence: ID3D12Fence = device.CreateFence(0, D3D12_FENCE_FLAG_NONE).expect("a fence");
            let mut sent = 0u64;
            let submit = |sent: &mut u64| {
                list.Close().expect("the list closes");
                queue.ExecuteCommandLists(&[Some(list.cast::<ID3D12CommandList>().expect("a command list"))]);
                *sent += 1;
                queue.Signal(&fence, *sent).expect("a signal");
                let began = std::time::Instant::now();
                while fence.GetCompletedValue() < *sent {
                    assert!(began.elapsed().as_secs() < 30, "the card did not finish in 30 s");
                    std::thread::sleep(std::time::Duration::from_millis(1));
                }
                if let Err(e) = device.GetDeviceRemovedReason() {
                    panic!("the device was removed: {e}");
                }
                allocator.Reset().expect("the allocator resets");
                list.Reset(&allocator, None).expect("the list resets");
            };
            // The test picture, by our `fill`.
            let fill = pass.pipeline(device, FILL).expect("the fill pipeline");
            let slot = pass.next.fetch_add(1, Relaxed) % RUNS * PER_RUN;
            let cpu = D3D12_CPU_DESCRIPTOR_HANDLE { ptr: pass.cpu + ((slot + 1) * pass.step) as usize };
            device.CreateUnorderedAccessView(&picture, None::<&ID3D12Resource>, None, cpu);
            let constants = Constants { size, mask_size: inputs, scale: 1.0, flags: 0, serial: 0, adapt: ADAPT };
            list.SetDescriptorHeaps(&[Some(pass.views.clone())]);
            list.SetComputeRootSignature(&pass.root);
            list.SetPipelineState(fill);
            list.SetComputeRoot32BitConstants(0, CONSTANTS, (&raw const constants).cast(), 0);
            list.SetComputeRootDescriptorTable(1, D3D12_GPU_DESCRIPTOR_HANDLE { ptr: pass.gpu + u64::from(slot * pass.step) });
            list.Dispatch(size[0].div_ceil(8), size[1].div_ceil(8), 1);
            // The feature, made on the same list.
            let feature = pass.feature(ngx, core, list.as_raw(), size).expect("NGX makes the DLSSNR feature");
            submit(&mut sent);
            // Twelve frames, each timed: before our first pass, before NGX,
            // after NGX, after our second pass.
            const FRAMES: u32 = 12;
            let mut stamps: Option<ID3D12QueryHeap> = None;
            device
                .CreateQueryHeap(
                    &D3D12_QUERY_HEAP_DESC { Type: D3D12_QUERY_HEAP_TYPE_TIMESTAMP, Count: 4, NodeMask: 0 },
                    &mut stamps,
                )
                .expect("a query heap");
            let stamps = stamps.expect("a query heap");
            let back = |bytes: u64| -> ID3D12Resource {
                let desc = D3D12_RESOURCE_DESC {
                    Dimension: D3D12_RESOURCE_DIMENSION_BUFFER,
                    Width: bytes,
                    Height: 1,
                    DepthOrArraySize: 1,
                    MipLevels: 1,
                    SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                    Layout: D3D12_TEXTURE_LAYOUT_ROW_MAJOR,
                    ..Default::default()
                };
                let heap = D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_READBACK, ..Default::default() };
                let mut made: Option<ID3D12Resource> = None;
                device
                    .CreateCommittedResource(&heap, D3D12_HEAP_FLAG_NONE, &desc, D3D12_RESOURCE_STATE_COPY_DEST, None, &mut made)
                    .expect("a read-back buffer");
                made.expect("a read-back buffer")
            };
            let times = back(4 * 8);
            let frequency = queue.GetTimestampFrequency().expect("the queue's clock") as f64;
            let taken = Taken {
                picture: picture.as_raw(),
                depth: depth.as_raw(),
                vectors: vectors.as_raw(),
                exposure: None,
                inputs,
                vectors_scale: [1.0, 1.0],
                pre_exposure: 1.0,
                reset: false,
                hdr: true,
                depth_inverted: true,
            };
            let mut model_ms = Vec::new();
            let mut ours_ms = Vec::new();
            for frame in 0..FRAMES {
                // The picture as `fill` makes it, each frame (the model
                // works on it in place).
                list.SetDescriptorHeaps(&[Some(pass.views.clone())]);
                list.SetComputeRootSignature(&pass.root);
                list.SetPipelineState(fill);
                list.SetComputeRoot32BitConstants(0, CONSTANTS, (&raw const constants).cast(), 0);
                list.SetComputeRootDescriptorTable(1, D3D12_GPU_DESCRIPTOR_HANDLE { ptr: pass.gpu + u64::from(slot * pass.step) });
                list.Dispatch(size[0].div_ceil(8), size[1].div_ceil(8), 1);
                flush(&list7);
                list.EndQuery(&stamps, D3D12_QUERY_TYPE_TIMESTAMP, 0);
                let result = run(device, &list, &list7, pass, &kit, &feature, ngx, &taken, &picture, DXGI_FORMAT_R16G16B16A16_FLOAT, frame == 0);
                assert!(succeeded(result), "NGX's evaluation failed: {result:#x}");
                list.EndQuery(&stamps, D3D12_QUERY_TYPE_TIMESTAMP, 3);
                list.ResolveQueryData(&stamps, D3D12_QUERY_TYPE_TIMESTAMP, 0, 4, &times, 0);
                submit(&mut sent);
                let mut at = std::ptr::null_mut();
                times.Map(0, None, Some(&mut at)).expect("the times map");
                let t = std::slice::from_raw_parts(at.cast::<u64>(), 4);
                let whole = (t[3].wrapping_sub(t[0])) as f64 / frequency * 1000.0;
                times.Unmap(0, None);
                ours_ms.push(whole);
            }
            // The model's own time: the frames again with the evaluation
            // alone between the stamps.
            for _ in 0..FRAMES {
                list.EndQuery(&stamps, D3D12_QUERY_TYPE_TIMESTAMP, 1);
                {
                    let _held = crate::dlss::lock();
                    let map = Map { params: feature.params as *mut Params, layout: ngx.layout };
                    map.set_i32(c"DLSSNR.Reset", 0);
                    let result = (ngx.evaluate)(list.as_raw(), feature.handle as *const c_void, map.params, std::ptr::null());
                    assert!(succeeded(result), "NGX's evaluation failed: {result:#x}");
                }
                list.EndQuery(&stamps, D3D12_QUERY_TYPE_TIMESTAMP, 2);
                list.ResolveQueryData(&stamps, D3D12_QUERY_TYPE_TIMESTAMP, 1, 2, &times, 8);
                submit(&mut sent);
                let mut at = std::ptr::null_mut();
                times.Map(0, None, Some(&mut at)).expect("the times map");
                let t = std::slice::from_raw_parts(at.cast::<u64>(), 4);
                model_ms.push((t[2].wrapping_sub(t[1])) as f64 / frequency * 1000.0);
                times.Unmap(0, None);
            }
            // The picture after the last frame of our passes and the model
            // (the model-alone frames wrote only its own output): read back
            // after one more full frame.
            list.SetDescriptorHeaps(&[Some(pass.views.clone())]);
            list.SetComputeRootSignature(&pass.root);
            list.SetPipelineState(fill);
            list.SetComputeRoot32BitConstants(0, CONSTANTS, (&raw const constants).cast(), 0);
            list.SetComputeRootDescriptorTable(1, D3D12_GPU_DESCRIPTOR_HANDLE { ptr: pass.gpu + u64::from(slot * pass.step) });
            list.Dispatch(size[0].div_ceil(8), size[1].div_ceil(8), 1);
            flush(&list7);
            let result = run(device, &list, &list7, pass, &kit, &feature, ngx, &taken, &picture, DXGI_FORMAT_R16G16B16A16_FLOAT, false);
            assert!(succeeded(result), "NGX's evaluation failed: {result:#x}");
            let pitch = u64::from(size[0]) * 8;
            let read = back(pitch * u64::from(size[1]));
            let [there, home] = crate::barriers::around(&picture, [0; 6], crate::barriers::LAYOUT_UNORDERED_ACCESS, crate::barriers::ACCESS_COPY_SOURCE);
            crate::barriers::record_textures(&list, &[there]);
            let dst = D3D12_TEXTURE_COPY_LOCATION {
                pResource: std::mem::transmute_copy(&read),
                Type: D3D12_TEXTURE_COPY_TYPE_PLACED_FOOTPRINT,
                Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 {
                    PlacedFootprint: D3D12_PLACED_SUBRESOURCE_FOOTPRINT {
                        Offset: 0,
                        Footprint: D3D12_SUBRESOURCE_FOOTPRINT {
                            Format: DXGI_FORMAT_R16G16B16A16_FLOAT,
                            Width: size[0],
                            Height: size[1],
                            Depth: 1,
                            RowPitch: pitch as u32,
                        },
                    },
                },
            };
            let src = D3D12_TEXTURE_COPY_LOCATION {
                pResource: std::mem::transmute_copy(&picture),
                Type: D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX,
                Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 { SubresourceIndex: 0 },
            };
            list.CopyTextureRegion(&dst, 0, 0, 0, &src, None);
            crate::barriers::record_textures(&list, &[home]);
            submit(&mut sent);
            let mut at = std::ptr::null_mut();
            read.Map(0, None, Some(&mut at)).expect("the picture maps");
            let texels = std::slice::from_raw_parts(at.cast::<u16>(), (pitch / 2 * u64::from(size[1])) as usize);
            // The fill's colour at each sampled texel, against what came back.
            let (mut finite, mut sampled, mut change) = (0u64, 0u64, 0f64);
            for y in (0..size[1]).step_by(37) {
                for x in (0..size[0]).step_by(41) {
                    let i = (y as usize * size[0] as usize + x as usize) * 4;
                    let got = [half(texels[i]), half(texels[i + 1]), half(texels[i + 2])];
                    let u = [x as f32 / size[0] as f32, y as f32 / size[1] as f32];
                    let d = 0.5 + 0.5 * (x as f32 * 0.07).sin() * (y as f32 * 0.05).sin();
                    let want = [(0.2 + 0.8 * u[0]) * (0.5 + d), (0.3 + 0.5 * u[1]) * (0.5 + d), 0.25 * (0.5 + d)];
                    sampled += 1;
                    if got.iter().all(|v| v.is_finite()) {
                        finite += 1;
                        change += got.iter().zip(want).map(|(g, w)| f64::from((g - w).abs())).sum::<f64>() / 3.0;
                    }
                }
            }
            read.Unmap(0, None);
            let median = |v: &mut Vec<f64>| {
                v.sort_by(|a, b| a.total_cmp(b));
                v[v.len() / 2]
            };
            eprintln!(
                "DLSS 5 on the card, 3840x2160 from 1920x1080 inputs, preset B: the model alone {:.3} ms (median of \
                 {FRAMES}), the model with our two passes {:.3} ms; first frame with ours {:.3} ms",
                median(&mut model_ms),
                median(&mut ours_ms.clone()),
                ours_ms[0],
            );
            eprintln!(
                "DLSS 5: {finite} of {sampled} sampled texels finite; mean change from the test picture {:.4}",
                change / finite.max(1) as f64
            );
            assert_eq!(finite, sampled, "the picture has texels that are not finite");
            assert!(change / finite as f64 > 1e-4, "the picture came back unchanged");
            // What the meters say, at an intensity and a brightness.
            let mut at = |intensity: f64, bright: f32| {
                set(Knob::Intensity, Some(intensity));
                let constants = Constants { scale: bright, ..constants };
                for frame in 0..FRAMES {
                    list.SetDescriptorHeaps(&[Some(pass.views.clone())]);
                    list.SetComputeRootSignature(&pass.root);
                    list.SetPipelineState(fill);
                    list.SetComputeRoot32BitConstants(0, CONSTANTS, (&raw const constants).cast(), 0);
                    // (Views of a slot of its own: the runs go round the heap.)
                    let slot = pass.next.fetch_add(1, Relaxed) % RUNS * PER_RUN;
                    let cpu = D3D12_CPU_DESCRIPTOR_HANDLE { ptr: pass.cpu + ((slot + 1) * pass.step) as usize };
                    device.CreateUnorderedAccessView(&picture, None::<&ID3D12Resource>, None, cpu);
                    list.SetComputeRootDescriptorTable(1, D3D12_GPU_DESCRIPTOR_HANDLE { ptr: pass.gpu + u64::from(slot * pass.step) });
                    list.Dispatch(size[0].div_ceil(8), size[1].div_ceil(8), 1);
                    flush(&list7);
                    let result = run(device, &list, &list7, pass, &kit, &feature, ngx, &taken, &picture, DXGI_FORMAT_R16G16B16A16_FLOAT, frame == 0);
                    assert!(succeeded(result), "NGX's evaluation failed: {result:#x}");
                    submit(&mut sent);
                }
                let m = pass.measured(pass.next.load(Relaxed) - 1).expect("the last run's meters");
                eprintln!("DLSS 5 at intensity {intensity}, picture x{bright}: {m:?}");
                assert_eq!(m.pixels, metered(size), "pixels metered");
                m
            };
            let (none, full, bright) = (at(0.0, 1.0), at(1.0, 1.0), at(1.0, 40.0));
            set(Knob::Intensity, None);
            // (Measured 2026-12-10: 0.0002 at intensity 0, 0.0027 at 1. The
            // ramp holds nothing the model knows, so the ratio counts; how
            // far it moves a scene is the game's log line to say.)
            assert!(none.change < 0.001, "our passes alone moved the picture: {none:?}");
            assert!(full.change > none.change * 5.0, "the model's work does not reach the picture: {full:?} against {none:?}");
            assert!((bright.level - full.level).abs() < 0.01, "the model is shown another level for a brighter picture");
            drop(feature);
        }
    }
}
