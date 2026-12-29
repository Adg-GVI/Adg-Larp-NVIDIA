//! C3DLSS5: DLSS 5, NVIDIA's 3D-guided neural rendering, on the
//! picture the title's tone mapping made (off by default; the layer's
//! settings, [`set`]).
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
//! The model works on what a display shows. So it runs behind the draw that
//! makes that picture, the title's composite pass ([`TONE_MAPS`]: exposure,
//! bloom, local tone mapping, looks and the display's curve, 3440x1440 to
//! R10G10B10A2 on this PC), and before anything of the interface is drawn
//! over it. Until C3D5 (2026-12-23) it ran on DLSS's linear picture, behind
//! an exposure we metered and a curve of ours that stood for all that, and
//! the model was shown a picture 3.5 times as bright as the player's (run
//! c3d5a: 0.487 against 0.138 of full scale): the title brings each pixel's
//! surroundings toward mid grey by its own tables, by place and hour, and
//! nothing fixed before it says what will be shown.
//!
//! 1. Where DLSS evaluated into the title's list (`crate::dlss` `dispatch`),
//!    and only there (the title's own upscaler and FSR get none), the
//!    render-size depth and motion vectors it took are kept ([`given`]):
//!    the title may use their memory again before its tone mapping;
//! 2. behind the composite pass's draw (`crate::draw`), if its one target is
//!    of DLSS's output size, `encode` copies the picture for the model and
//!    writes the control mask (all ones: the effect everywhere, as the
//!    settings ask). Of an HDR picture it is shown the SDR rendition (below);
//! 3. NGX evaluates DLSSNR from that into a texture of ours;
//! 4. `decode` brings the result to the picture's format (HDR: through the
//!    gain map, below) and it is copied over the picture. It sums how far
//!    the picture moved, at every 8th pixel of every 8th row.
//!
//! # HDR pictures (C3HDR5)
//!
//! The model knows SDR pictures alone. So an HDR one is taken apart as gain
//! map formats do (ISO 21496-1, Google's libultrahdr): into an SDR rendition
//! and, for each pixel, the gain that makes the HDR picture of it. The model
//! works on the rendition, and the ORIGINAL picture's gain is put on what
//! comes back: highlights keep the light the title gave them, and what the
//! model changes in them changes in proportion.
//!
//! - The picture's light ([`Coding`]), as run c3hdr5b recorded it where the
//!   title was told its display is in HDR: linear, in ACEScg's primaries
//!   (AP1), 1 as one of the title's nits, in R11G11B10_FLOAT. The title's last
//!   pass (`PS_BlitHDRACES`) makes HDR10 of it, behind the interface. It is
//!   taken in the title's own paper white (`crate::hdr::levels`) and in BT.709.
//! - The rendition: that light as it is up to half of paper white, so the
//!   model sees the levels an SDR display shows; above, the brightest channel
//!   goes through libultrahdr's tone curve (Reinhard's, extended) from there
//!   to 1 at the title's peak, the others with it (no hue moves).
//! - The gain is one number a pixel, 1 up to half of paper white. The formats
//!   store it in 8 bits beside a JPEG; here both passes work it out from the
//!   original picture in full floats.
//! - The way back is `picture + (model's light - rendition's light) * gain`:
//!   the model's picture times the gain, and exactly the title's where the
//!   model changed nothing, light outside BT.709 included. The target's six
//!   and five bits are rounded to by chance in proportion (a fixed pattern),
//!   so a change smaller than a step is there on average, and none is added.
//!
//! The sums are read back some frames later ([`measured`]) for the log and
//! the menu's line: "on" is what the picture shows, not that NGX was called.
//!
//! Our textures (the model's input and output and the result at the
//! output's size, the mask at the inputs' size) allow simultaneous access,
//! so they stay in the common layout for every use; global barriers order
//! the passes, NGX and what follows. Root signature, pipelines and
//! the shader-visible heap are ours; the title's next draw or dispatch sets
//! its own again (`crate::draw::State::after_foreign`, as after NGX).
//!
//! The feature is made on the list where it is first needed, for the
//! output's size (again when it changes), with preset B, the light network
//! RTX Remix picks (`LARP_DLSS5_PRESET`: another, by its number). Its
//! parameter map comes from NGX's capability parameters, as NVIDIA's helper
//! asks. A creation NGX refuses is not tried again for the same size; 30
//! failed evaluations in a row give it up for the run. Either is said once,
//! and the picture stays as the title made it.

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
/// The title's composite pass: its pixel shaders' hashes (`PS_Composite`
/// and its variants with motion blur, noise, a dirt mask and masked looks,
/// shaders.rpf).
const TONE_MAPS: [&str; 12] = [
    "7c649c422f6208e4",
    "6318f669e4f17d65",
    "21da915f3071c7a5",
    "5970ee6dbc47ec61",
    "bfd618d6a92d6fbd",
    "04162eaed327d750",
    "0d516ef9c316e80e",
    "edc1d860ca8cdb6f",
    "be9c4e3519c1360a",
    "31d25b75128c30a0",
    "7e423c68e6346a24",
    "7a5b7c591df68abf",
];
/// DLSS evaluations in a row with no composite pass behind them after which
/// that is said.
const UNSEEN: u32 = 600;

/// Whether the pixel shader `hash` is the title's composite pass.
pub(crate) fn tone_maps(hash: &str) -> bool {
    hash.get(..16).is_some_and(|h| TONE_MAPS.iter().any(|t| t.eq_ignore_ascii_case(h)))
}

/// The network asked for: `LARP_DLSS5_PRESET` (0 the runtime's own choice,
/// 1 to 7 A to G), else [`PRESET_B`].
fn preset() -> i32 {
    static PRESET: OnceLock<i32> = OnceLock::new();
    *PRESET.get_or_init(|| {
        std::env::var("LARP_DLSS5_PRESET").ok().and_then(|v| v.trim().parse().ok()).filter(|n| (0..=7).contains(n)).unwrap_or(PRESET_B)
    })
}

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
    map.set_i32(c"DLSSNR.Hint.Render.Preset", preset());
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
    uint flags;       // the picture: 0 a display's values, 1 light (linear, AP1, in nits), 2 light in R11G11B10_FLOAT
    uint serial;      // the run's number
    float scale;      // `fill`, `change`: how much
    float white;      // HDR: the title's paper white, in nits
    float headroom;   // HDR: the title's peak, in paper whites
};
Texture2D<float4> picture : register(t0);
RWTexture2D<float4> result : register(u0);
RWTexture2D<float4> model_in : register(u1);
RWTexture2D<float4> mask : register(u2);
RWTexture2D<float4> model_out : register(u3);
// 0: sum of |the picture after - before| * 4096, as the model sees them; 4: sum of its level before * 4096; 8: pixels in
// all sums; 12: serial. HDR: 16: pixels brighter than paper white; 20: the brightest channel, in nits; 24: sum of the
// luminance before, in eighths of a nit; 28: after.
RWByteAddressBuffer meters : register(u4);

static const uint STEP = 8;  // every 8th pixel of every 8th row is metered
static const float KNEE = 0.5;  // HDR: up to here (in paper whites) the rendition is the picture

bool3 not_finite(float3 c) {
    return (asuint(c) & 0x7F800000) == 0x7F800000;
}
float3 to_display(float3 c) {
    return c <= 0.0031308 ? c * 12.92 : 1.055 * pow(max(c, 1.0e-8), 1.0 / 2.4) - 0.055;
}
float3 to_linear(float3 c) {
    return c <= 0.04045 ? c / 12.92 : pow(max((c + 0.055) / 1.055, 1.0e-8), 2.4);
}
// AP1 light (ACEScg, its white at D60) in BT.709 (D65) and back, the white adapted by Bradford's matrix.
static const float3x3 TO_709 = {
    1.705051, -0.621792, -0.083259,
    -0.130256, 1.140805, -0.010548,
    -0.024003, -0.128969, 1.152972
};
static const float3x3 TO_AP1 = {
    0.613097, 0.339523, 0.047379,
    0.070194, 0.916354, 0.013452,
    0.020616, 0.109570, 0.869815
};
// An HDR picture's light, in paper whites and BT.709 (a colour outside it has a channel below 0).
float3 light(float3 c) {
    return mul(TO_709, c) / white;
}
float chance(float2 p) {
    return min(frac(52.9829189 * frac(dot(p, float2(0.06711056, 0.00583715)))), 0.99);
}
// `n` as R11G11B10_FLOAT holds it (six, six and five bits): the step below or above, the nearer the likelier, and
// a value the format has as it is. (The card's own rounding would go one way over a whole surface.)
float3 in_small_floats(uint2 p, float3 n) {
    n = clamp(n, 0.0, 64512.0);
    int3 e = max(int3(asuint(n) >> 23) - 127, -14) - int3(6, 6, 5);
    float3 steps = asfloat(uint3(e + 127) << 23);
    float2 at = float2(p);
    float3 by = float3(chance(at), chance(at + float2(47.0, 17.0)), chance(at + float2(23.0, 71.0)));
    return min(floor(n / steps + by) * steps, 64512.0);
}
// The picture's values `c` at `p` with light `d` (as above) more: in the picture's own primaries, so that no light more
// is exactly `c`.
float3 with_light(uint2 p, float3 c, float3 d) {
    float3 n = c + mul(TO_AP1, d) * white;
    return flags == 2 ? in_small_floats(p, n) : n;
}
float most(float3 x) {
    return max(x.r, max(x.g, x.b));
}
// The gain map at light `x`: how much brighter it is than its SDR rendition, which is x / gain.
float gain(float3 x) {
    float m = most(x);
    if (m <= KNEE) return 1.0;
    float t = (m - KNEE) / (1.0 - KNEE);
    float end = max((headroom - KNEE) / (1.0 - KNEE), 1.0);
    return m / (t >= end ? 1.0 : KNEE + (1.0 - KNEE) * t * (1.0 + t / (end * end)) / (1.0 + t));
}
float3 title_picture(uint2 p) {
    float3 c = picture[p].rgb;
    return not_finite(c) ? 0.0 : c;
}

[numthreads(8, 8, 1)]
void encode(uint3 id : SV_DispatchThreadID) {
    uint2 p = id.xy;
    if (all(p == 0)) {
        meters.Store4(0, uint4(0, 0, 0, serial));
        meters.Store4(16, uint4(0, 0, 0, 0));
    }
    if (all(p < mask_size)) mask[p] = float4(1.0, 1.0, 1.0, 1.0);
    if (any(p >= size)) return;
    float3 s = title_picture(p);
    if (flags != 0) {
        float3 x = light(s);
        s = to_display(saturate(x / gain(x)));
    }
    model_in[p] = float4(saturate(s), 1.0);
}

[numthreads(8, 8, 1)]
void decode(uint3 id : SV_DispatchThreadID) {
    uint2 p = id.xy;
    if (any(p >= size)) return;
    float3 before = model_in[p].rgb;
    float3 s = model_out[p].rgb;
    s = any(not_finite(s)) ? before : saturate(s);
    bool metered = all(p % STEP == STEP / 2);
    uint was;
    float3 after = s;
    if (flags != 0) {
        float3 c = title_picture(p);
        float3 x = light(c);
        float3 d = (to_linear(s) - to_linear(before)) * gain(x);
        after = with_light(p, c, d);
        if (metered) {
            const float3 luminance = float3(0.2126, 0.7152, 0.0722);
            float2 nits = clamp(float2(dot(x, luminance), dot(x + d, luminance)) * white, 0.0, 3000.0);
            if (most(c) > white) meters.InterlockedAdd(16, 1, was);
            meters.InterlockedMax(20, uint(clamp(most(c), 0.0, 1.0e6) + 0.5), was);
            meters.InterlockedAdd(24, uint(nits.x * 8.0 + 0.5), was);
            meters.InterlockedAdd(28, uint(nits.y * 8.0 + 0.5), was);
        }
    }
    result[p] = float4(after, picture[p].a);
    if (metered) {
        meters.InterlockedAdd(0, uint(dot(abs(s - before), 1.0 / 3.0) * 4096.0 + 0.5), was);
        meters.InterlockedAdd(4, uint(dot(before, 1.0 / 3.0) * 4096.0 + 0.5), was);
        meters.InterlockedAdd(8, 1, was);
    }
}

// The tests' model: every value of its input times `scale`.
[numthreads(8, 8, 1)]
void change(uint3 id : SV_DispatchThreadID) {
    uint2 p = id.xy;
    if (all(p < size)) model_out[p] = float4(model_in[p].rgb * scale, 1.0);
}

// The tests' picture: a colour ramp with some detail, `scale` bright.
[numthreads(8, 8, 1)]
void fill(uint3 id : SV_DispatchThreadID) {
    uint2 p = id.xy;
    if (any(p >= size)) return;
    float2 u = float2(p) / float2(size);
    float d = 0.5 + 0.5 * sin(float(p.x) * 0.07) * sin(float(p.y) * 0.05);
    result[p] = float4(float3(0.2 + 0.8 * u.x, 0.3 + 0.5 * u.y, 0.25) * (0.5 + 0.5 * d) * scale, 1.0);
}
"#;

/// The passes' entries, in the order of [`Pass::pipelines`].
const ENTRIES: [windows::core::PCSTR; 4] =
    [windows::core::s!("encode"), windows::core::s!("decode"), windows::core::s!("fill"), windows::core::s!("change")];
const ENCODE: usize = 0;
const DECODE: usize = 1;
#[cfg(test)]
const FILL: usize = 2;
#[cfg(test)]
const CHANGE: usize = 3;

/// The constants (`cbuffer Constants`).
#[repr(C)]
#[derive(Clone, Copy)]
struct Constants {
    size: [u32; 2],
    mask_size: [u32; 2],
    flags: u32,
    serial: u32,
    scale: f32,
    white: f32,
    headroom: f32,
}
const CONSTANTS: u32 = (size_of::<Constants>() / 4) as u32;
const _: () = assert!(CONSTANTS == 9);

/// How the picture the composite pass made holds its light (the shader's `flags`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Coding {
    /// SDR: a display's values.
    Display = 0,
    /// HDR: linear light in AP1, 1 as one of the title's nits.
    Light = 1,
    /// The same in R11G11B10_FLOAT, the title's own target (run c3hdr5b).
    SmallLight = 2,
}

/// The coding of a composite pass's picture of `format` (as [`viewed`]), where the title was told its display is in HDR
/// or not. None: a target no float under HDR, which the title has not shown: what it holds is not known.
/// (Not `crate::hdr::presenting_pq`: that says what the last present was, none before the first.)
fn coding(format: DXGI_FORMAT, hdr: bool) -> Option<Coding> {
    match format {
        _ if !hdr => Some(Coding::Display),
        DXGI_FORMAT_R11G11B10_FLOAT => Some(Coding::SmallLight),
        DXGI_FORMAT_R16G16B16A16_FLOAT | DXGI_FORMAT_R32G32B32A32_FLOAT => Some(Coding::Light),
        _ => None,
    }
}

/// A picture's light: its coding, and the title's levels.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Light {
    coding: Coding,
    levels: crate::hdr::Levels,
}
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
    /// The picture's format, and `result`'s.
    format: DXGI_FORMAT,
    model_in: ID3D12Resource,
    model_out: ID3D12Resource,
    mask: ID3D12Resource,
    result: ID3D12Resource,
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
    /// The meters' sums.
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

    /// Our textures for a picture of `size` and `format` and inputs of
    /// `mask_size`: the ones there are if they fit, else new ones.
    fn kit(&self, device: &ID3D12Device, size: [u32; 2], mask_size: [u32; 2], format: DXGI_FORMAT) -> Option<Kit> {
        let mut kit = self.kit.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(k) = kit.as_ref()
            && k.size == size
            && k.mask_size == mask_size
            && k.format == format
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
                result: texture(device, size, format)?,
                format,
            })
        })();
        match made {
            Ok(k) => {
                tracing::info!(
                    picture = format_args!("{}x{}", size[0], size[1]),
                    inputs = format_args!("{}x{}", mask_size[0], mask_size[1]),
                    format = format.0,
                    "DLSS 5: textures made for the model's input, output, control mask and result"
                );
                *kit = Some(k.clone());
                Some(k)
            }
            Err(e) => {
                give_up(format!("its textures for {}x{}, format {} ({e})", size[0], size[1], format.0));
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
                    preset = ["default", "A", "B", "C", "D", "E", "F", "G"][preset() as usize],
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
    /// The picture's mean level as the model saw it, 0 to 1 (a display's
    /// values), and how far the passes moved it on average.
    pub(crate) level: f32,
    pub(crate) change: f32,
    /// The pixels metered.
    pub(crate) pixels: u32,
    /// Of an HDR picture (all 0 of another): the share of its pixels brighter than paper white, its brightest channel,
    /// and its mean luminance before and after, in nits.
    pub(crate) above_white: f32,
    pub(crate) brightest: u32,
    pub(crate) nits: [f32; 2],
}

/// The meters `words` of run `serial`; none if they are another run's or
/// hold no pixel.
fn measure(words: [u32; (METERS / 4) as usize], serial: u32) -> Option<Measured> {
    let pixels = words[2];
    let mean = |sum: u32, unit: f64| (f64::from(sum) / unit / f64::from(pixels)) as f32;
    (words[3] == serial && pixels > 0).then(|| Measured {
        level: mean(words[1], 4096.0),
        change: mean(words[0], 4096.0),
        pixels,
        above_white: mean(words[4], 1.0),
        brightest: words[5],
        nits: [mean(words[6], 8.0), mean(words[7], 8.0)],
    })
}

/// The pixels a picture of `size` has metered.
fn metered(size: [u32; 2]) -> u32 {
    let side = |n: u32| (n + STEP / 2 - 1) / STEP;
    side(size[0]) * side(size[1])
}

/// `format` as shaders view it: the plain form of a typeless or sRGB one
/// (the composite pass writes a display's values itself).
fn viewed(format: DXGI_FORMAT) -> DXGI_FORMAT {
    match format {
        DXGI_FORMAT_R8G8B8A8_TYPELESS | DXGI_FORMAT_R8G8B8A8_UNORM_SRGB => DXGI_FORMAT_R8G8B8A8_UNORM,
        DXGI_FORMAT_R10G10B10A2_TYPELESS => DXGI_FORMAT_R10G10B10A2_UNORM,
        DXGI_FORMAT_R16G16B16A16_TYPELESS => DXGI_FORMAT_R16G16B16A16_FLOAT,
        f => f,
    }
}

/// Whether shaders on the host can load `format` and store to it through a
/// typed unordered access view.
fn loads_and_stores(device: &ID3D12Device, format: DXGI_FORMAT) -> bool {
    let mut support = D3D12_FEATURE_DATA_FORMAT_SUPPORT { Format: format, ..Default::default() };
    // SAFETY: a plain query into a struct of its size.
    let asked = unsafe {
        device.CheckFeatureSupport(D3D12_FEATURE_FORMAT_SUPPORT, (&raw mut support).cast(), size_of_val(&support) as u32)
    };
    asked.is_ok()
        && support.Support1.0 & D3D12_FORMAT_SUPPORT1_SHADER_LOAD.0 != 0
        && support.Support1.0 & D3D12_FORMAT_SUPPORT1_TYPED_UNORDERED_ACCESS_VIEW.0 != 0
        && support.Support2.0 & D3D12_FORMAT_SUPPORT2_UAV_TYPED_STORE.0 != 0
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
    /// DLSS's depth and motion vectors, readable by shaders.
    pub(crate) depth: *mut c_void,
    pub(crate) vectors: *mut c_void,
    /// The part of depth and motion vectors that holds this frame.
    pub(crate) inputs: [u32; 2],
    /// The size of DLSS's picture.
    pub(crate) output: [u32; 2],
    /// What turns the motion vectors into pixels of the inputs.
    pub(crate) vectors_scale: [f32; 2],
    pub(crate) reset: bool,
    /// The context's FFX_DEPTH_INVERTED.
    pub(crate) depth_inverted: bool,
}

/// What the model takes beside the picture: depth and motion vectors in
/// their state of rest, readable by compute shaders, and what
/// [`Taken`] says of them.
#[derive(Clone)]
struct Guides {
    copies: Arc<crate::dlssfg::InputCopies>,
    inputs: [u32; 2],
    output: [u32; 2],
    vectors_scale: [f32; 2],
    depth_inverted: bool,
    /// The frame they were taken in.
    frame: u64,
}

/// One run of our passes: its number, its views' place in the heap, and its constants.
struct Turn {
    serial: u32,
    slot: u32,
    constants: Constants,
}

impl Turn {
    /// The next run, on `picture` with `kit`'s textures: its views written.
    fn new(device: &ID3D12Device, pass: &Pass, kit: &Kit, picture: &ID3D12Resource, light: Light) -> Turn {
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
        // SAFETY: slots of our heap and live resources.
        unsafe {
            device.CreateShaderResourceView(picture, Some(&srv(kit.format)), cpu(0));
            device.CreateUnorderedAccessView(&kit.result, None::<&ID3D12Resource>, Some(&uav(kit.format)), cpu(1));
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
        crate::shows::wrote(cpu(0), Some(picture), "as DLSS 5's view of the title's picture");
        crate::shows::wrote(cpu(1), Some(&kit.result), "as DLSS 5's view of its result");
        crate::shows::wrote(cpu(2), Some(&kit.model_in), "as DLSS 5's view of the model's input");
        crate::shows::wrote(cpu(3), Some(&kit.mask), "as DLSS 5's view of its control mask");
        crate::shows::wrote(cpu(4), Some(&kit.model_out), "as DLSS 5's view of the model's output");
        crate::shows::wrote(cpu(5), Some(&pass.meters), "as DLSS 5's view of its meters");
        let constants = Constants {
            size: kit.size,
            mask_size: kit.mask_size,
            flags: light.coding as u32,
            serial,
            scale: 1.0,
            white: light.levels.white,
            headroom: light.levels.peak / light.levels.white,
        };
        Turn { serial, slot, constants }
    }

    /// Records `pipeline` over every pixel of `size`.
    fn dispatch(&self, list: &ID3D12GraphicsCommandList, pass: &Pass, pipeline: &ID3D12PipelineState, size: [u32; 2]) {
        let table = D3D12_GPU_DESCRIPTOR_HANDLE { ptr: pass.gpu + u64::from(self.slot * pass.step) };
        // SAFETY: an open list; our heap, root signature and pipeline, live
        // as long as the process; constants of the root signature's count.
        unsafe {
            list.SetDescriptorHeaps(&[Some(pass.views.clone())]);
            list.SetComputeRootSignature(&pass.root);
            list.SetPipelineState(pipeline);
            list.SetComputeRoot32BitConstants(0, CONSTANTS, (&raw const self.constants).cast(), 0);
            list.SetComputeRootDescriptorTable(1, table);
            list.Dispatch(size[0].div_ceil(8), size[1].div_ceil(8), 1);
        }
    }
}

/// Records `encode`, the feature's evaluation and `decode` into open list
/// `list` (its `ID3D12GraphicsCommandList7` form `list7`), from and back into
/// `picture`, which a use before left in `layout`. NGX's result.
#[allow(clippy::too_many_arguments)]
fn run(
    device: &ID3D12Device,
    list: &ID3D12GraphicsCommandList,
    list7: &ID3D12GraphicsCommandList7,
    pass: &Pass,
    kit: &Kit,
    feature: &Feature,
    ngx: &Ngx,
    guides: &Guides,
    picture: &ID3D12Resource,
    layout: u32,
    light: Light,
    reset: bool,
) -> u32 {
    let [Some(encode), Some(decode)] = [ENCODE, DECODE].map(|e| pass.pipeline(device, e)) else {
        return 0xBAD0_0000;
    };
    let turn = Turn::new(device, pass, kit, picture, light);
    let serial = turn.serial;
    let whole = [kit.size[0].max(kit.mask_size[0]), kit.size[1].max(kit.mask_size[1])];
    let first = [0; 6];
    let [read, unread] = crate::barriers::around(picture, first, layout, crate::barriers::ACCESS_SHADER_RESOURCE);
    let [write, unwritten] = crate::barriers::around(picture, first, layout, crate::barriers::ACCESS_COPY_DEST);
    crate::barriers::record_textures(list, &[read]);
    flush(list7);
    turn.dispatch(list, pass, encode, whole);
    flush(list7);
    let result = {
        let _held = crate::dlss::lock();
        let map = Map { params: feature.params as *mut Params, layout: ngx.layout };
        let [w, h] = kit.size;
        let [iw, ih] = guides.inputs;
        let none = std::ptr::null_mut();
        map.set_resource(c"DLSSNR.Color", kit.model_in.as_raw());
        map.set_resource(c"DLSSNR.Output", kit.model_out.as_raw());
        map.set_resource(c"DLSSNR.Backbuffer", none);
        map.set_resource(c"DLSSNR.MVec", guides.copies.vectors.as_raw());
        map.set_resource(c"DLSSNR.Depth", guides.copies.depth.as_raw());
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
        map.set_i32(c"DLSSNR.DepthInverted", i32::from(guides.depth_inverted));
        map.set_i32(c"DLSSNR.Enabled", 1);
        map.set_i32(c"DLSSNR.UICorrection", 0);
        map.set_f32(c"DLSSNR.Intensity", knob(Knob::Intensity));
        map.set_f32(c"DLSSNR.MVecScaleX", guides.vectors_scale[0]);
        map.set_f32(c"DLSSNR.MVecScaleY", guides.vectors_scale[1]);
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
        turn.dispatch(list, pass, decode, kit.size);
        flush(list7);
        // SAFETY: an open list; the picture in a copy's layout for the copy
        // of our result, of its size and format's family, over it.
        unsafe {
            crate::barriers::record_textures(list, &[unread, write]);
            let location = |texture: &ID3D12Resource| D3D12_TEXTURE_COPY_LOCATION {
                pResource: std::mem::transmute_copy(texture),
                Type: D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX,
                Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 { SubresourceIndex: 0 },
            };
            list.CopyTextureRegion(&location(picture), 0, 0, 0, &location(&kit.result), None);
            crate::barriers::record_textures(list, &[unwritten]);
        }
        // SAFETY: the meters' buffer whole, into this run's place of the
        // read-back buffer; global barriers order the copy.
        unsafe { list.CopyBufferRegion(&pass.back, u64::from(serial % RUNS) * METERS, &pass.meters, 0, METERS) };
        flush(list7);
        if let Some(m) = serial.checked_sub(READ_AFTER).and_then(|s| pass.measured(s)) {
            say_measured(m, kit.size, light);
        }
    } else {
        crate::barriers::record_textures(list, &[unread]);
    }
    result
}

// ---------------------------------------------------------------------------
// In the title's list
// ---------------------------------------------------------------------------

/// Since the last report: evaluations, failures, and composite passes DLSS 5
/// was asked for but could not run on (not available, given up, a resource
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

/// A run's meters came back: kept for [`status`], said at the 60th and every
/// [`SAY_EVERY`] after.
fn say_measured(m: Measured, size: [u32; 2], light: Light) {
    *MEASURED.lock().unwrap_or_else(|e| e.into_inner()) = Some(m);
    let n = MEASURES.fetch_add(1, Relaxed) + 1;
    if n == 60 || n % SAY_EVERY == 0 {
        tracing::info!(
            change_percent = format_args!("{:.2}", m.change * 100.0),
            level = format_args!("{:.3}", m.level),
            pixels = m.pixels,
            pixels_expected = metered(size),
            evaluations = n,
            "DLSS 5: what it did to the picture (the shown picture's mean change, of full scale)"
        );
        if light.coding != Coding::Display {
            tracing::info!(
                coding = ?light.coding,
                white_nits = light.levels.white,
                peak_nits = light.levels.peak,
                above_white_percent = format_args!("{:.2}", m.above_white * 100.0),
                brightest_nits = m.brightest,
                mean_nits_before = format_args!("{:.2}", m.nits[0]),
                mean_nits_after = format_args!("{:.2}", m.nits[1]),
                "DLSS 5: the HDR picture it worked on, through its SDR rendition and gain map"
            );
        }
    }
}

/// What DLSS took last ([`given`]).
static GUIDES: Mutex<Option<Guides>> = Mutex::new(None);
/// The title's reset came with a dispatch no evaluation took yet.
static RESET: AtomicBool = AtomicBool::new(false);
/// Dispatches since the last composite pass seen.
static WAITING: AtomicU32 = AtomicU32::new(0);

/// Whether DLSS 5 is asked for and nothing is known against it: it takes
/// each frame's depth and motion vectors ([`given`]).
pub(crate) fn takes_inputs() -> bool {
    asked() && GIVEN_UP.get().is_none() && ANSWER.get().is_none_or(|a| a.available)
}

/// DLSS evaluated into `list` (`crate::dlss` `dispatch`): where DLSS 5 is
/// asked for, the depth and motion vectors it took are copied for the
/// composite pass of the frame ([`record`]). One pair of copies: the lists
/// run in the title's order, whatever order they are recorded in.
pub(crate) fn given(list: &HostList, taken: &Taken) {
    if !takes_inputs() {
        return;
    }
    // SAFETY: the host textures DLSS just read, alive while the title's
    // resources are, through this call.
    let [depth, vectors] = [&taken.depth, &taken.vectors].map(|p| unsafe { ID3D12Resource::from_raw_borrowed(p) });
    let (Some(depth), Some(vectors)) = (depth, vectors) else { return };
    let Some(copies) = crate::dlssfg::copy_inputs(list, depth, vectors) else { return };
    if taken.reset {
        RESET.store(true, Relaxed);
    }
    *GUIDES.lock().unwrap_or_else(|e| e.into_inner()) = Some(Guides {
        copies,
        inputs: taken.inputs,
        output: taken.output,
        vectors_scale: taken.vectors_scale,
        depth_inverted: taken.depth_inverted,
        frame: crate::frame::current(),
    });
    if WAITING.fetch_add(1, Relaxed) + 1 == UNSEEN {
        tracing::warn!(
            output = format_args!("{}x{}", taken.output[0], taken.output[1]),
            "DLSS 5: asked for, and {UNSEEN} of DLSS's pictures in a row had no composite pass of the title's behind them: \
             the picture stays as it is (another program tone maps, or into another size)"
        );
    }
}

/// The title's composite pass was drawn on `list` into its one target, title
/// resource `target` (`crate::draw`): where DLSS 5 is asked for and the
/// picture is DLSS's of this frame, it is recorded behind the draw (module
/// comment), and the title's state is set again by its next draw or dispatch.
pub(crate) fn record(list: &HostList, state: &mut crate::draw::State, target: usize) {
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
    let frame = crate::frame::current();
    let guides = GUIDES.lock().unwrap_or_else(|e| e.into_inner()).clone();
    // (The two lists may be recorded on two threads, either first.)
    let Some(guides) = guides.filter(|g| g.frame.abs_diff(frame) <= 1) else { return skip() };
    let (Some(ngx), Some(core), Some(host)) = (crate::dlss::ngx(), CORE.get(), crate::host::host()) else {
        return skip();
    };
    let Some(shown) = crate::resource::host_copy_made(target as crate::object::This) else { return skip() };
    let picture = &shown.texture;
    // SAFETY: a live resource.
    let desc = unsafe { picture.GetDesc() };
    let size = [desc.Width as u32, desc.Height];
    if size != guides.output {
        // Another view's (a phone's camera, a security screen).
        return skip();
    }
    WAITING.store(0, Relaxed);
    if desc.Dimension != D3D12_RESOURCE_DIMENSION_TEXTURE2D || desc.DepthOrArraySize != 1 || desc.SampleDesc.Count != 1 {
        give_up(format!("the picture is no plain 2D texture ({desc:?})"));
        return skip();
    }
    let format = viewed(desc.Format);
    if !loads_and_stores(&host.device, format) {
        give_up(format!("shaders cannot read and write the picture's format {} on this host", desc.Format.0));
        return skip();
    }
    let Some(coding) = coding(format, crate::hdr::on()) else {
        give_up(format!("the title renders HDR, and its picture is no light in floats (format {})", desc.Format.0));
        return skip();
    };
    let Some(pass) = pass(&host.device) else { return skip() };
    let Some(kit) = pass.kit(&host.device, size, guides.inputs, format) else { return skip() };
    let raw = list.list.as_raw();
    let Some(feature) = pass.feature(ngx, core, raw, size) else {
        // A failed creation may have set NGX's state on the list.
        state.after_foreign(list);
        return skip();
    };
    // History is reset where the title resets it, and where the last
    // evaluation was not the frame before (off, or the output's size
    // changed).
    let last = LAST.swap(frame, Relaxed);
    let size_key = u64::from(size[0]) << 32 | u64::from(size[1]);
    let reset =
        RESET.swap(false, Relaxed) | (last == 0 || frame > last + 1) | (LAST_SIZE.swap(size_key, Relaxed) != size_key);
    crate::cardzones::own(list, "layer: DLSS 5 on the title's tone-mapped picture");
    #[cfg(feature = "diagnostics")]
    list.note_op(|| "DLSS 5 (ours): the title's tone-mapped picture through NVIDIA's DLSSNR".to_owned());
    let layout = crate::barriers::LAYOUT_RENDER_TARGET;
    let light = Light { coding, levels: crate::hdr::levels() };
    let result = run(&host.device, &list.list, list.list.seven(), pass, &kit, &feature, ngx, &guides, picture, layout, light, reset);
    state.after_foreign(list);
    list.keep(&kit.model_in);
    list.keep(&kit.model_out);
    list.keep(&kit.mask);
    list.keep(&kit.result);
    list.hold(Box::new((feature, guides.copies.clone())));
    if succeeded(result) {
        EVALUATED.fetch_add(1, Relaxed);
        FAILING.store(0, Relaxed);
        if !SAID_FIRST.swap(true, Relaxed) {
            tracing::info!(
                output = format_args!("{}x{}", size[0], size[1]),
                format = desc.Format.0,
                inputs = format_args!("{}x{}", guides.inputs[0], guides.inputs[1]),
                hdr = crate::hdr::on(),
                coding = ?light.coding,
                white_nits = light.levels.white,
                peak_nits = light.levels.peak,
                intensity = knob(Knob::Intensity),
                structure = knob(Knob::Structure),
                tone = knob(Knob::Tone),
                model = knob(Knob::Model),
                characters = knob(Knob::Characters),
                "DLSS 5: first evaluation recorded on the title's tone-mapped picture"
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
    if !matches!(crate::dlss::upscaler(), crate::dlss::DLSS | crate::dlss::DLSS_RR) {
        return "Runs on DLSS's picture: choose DLSS as the upscaler.".to_owned();
    }
    let last = LAST.load(Relaxed);
    if last != 0 && crate::frame::current() <= last + 2 {
        let key = LAST_SIZE.load(Relaxed);
        let moved = MEASURED.lock().unwrap_or_else(|e| e.into_inner()).map_or(String::new(), |m| {
            format!(", changing the picture by {:.1}% on average", m.change * 100.0)
        });
        format!("On: NVIDIA's DLSSNR on the finished picture, {}x{}{moved}.", key >> 32, key & 0xFFFF_FFFF)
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
        "  DLSS 5 (NVIDIA's DLSSNR on the tone-mapped picture) per frame: {:.2} evaluated, {:.2} failed, {:.2} asked but not \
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
        let words = [4096, 4096 * 5, 10, 7, 3, 900, 8 * 250, 8 * 240];
        let m = measure(words, 7).expect("run 7's");
        assert_eq!(m.pixels, 10);
        assert!((m.change - 0.1).abs() < 1e-6 && (m.level - 0.5).abs() < 1e-6);
        assert!((m.above_white - 0.3).abs() < 1e-6 && m.brightest == 900 && m.nits == [25.0, 24.0]);
        assert_eq!(measure(words, 8), None);
        assert_eq!(measure([0, 0, 0, 7, 0, 0, 0, 0], 7), None);
        for n in 1..40u32 {
            assert_eq!(metered([n, 8]), (0..n).filter(|p| p % STEP == STEP / 2).count() as u32);
        }
    }

    /// The title's composite pass is known by its 16 hex digits, whatever
    /// follows them; no other program is.
    #[test]
    fn the_composite_pass_is_known_by_its_hash() {
        assert!(tone_maps("7c649c422f6208e4") && tone_maps("7A5B7C591DF68ABF36a0659b"));
        assert!(!tone_maps("7c649c422f6208e") && !tone_maps("7affbd5bbaa830f3") && !tone_maps(""));
    }

    /// The picture's light goes by its format, and only where the title was told of HDR.
    #[test]
    fn a_pictures_coding_is_its_formats_under_hdr() {
        for format in [DXGI_FORMAT_R10G10B10A2_UNORM, DXGI_FORMAT_R16G16B16A16_FLOAT, DXGI_FORMAT_R8G8B8A8_UNORM] {
            assert_eq!(coding(format, false), Some(Coding::Display));
        }
        assert_eq!(coding(DXGI_FORMAT_R11G11B10_FLOAT, true), Some(Coding::SmallLight));
        assert_eq!(coding(viewed(DXGI_FORMAT_R16G16B16A16_TYPELESS), true), Some(Coding::Light));
        assert_eq!(coding(viewed(DXGI_FORMAT_R10G10B10A2_TYPELESS), true), None);
        assert_eq!(coding(DXGI_FORMAT_R8G8B8A8_UNORM, true), None);
    }

    /// The shader's arithmetic again, for what the card should give.
    mod mirror {
        pub(super) const TO_709: [[f64; 3]; 3] =
            [[1.705051, -0.621792, -0.083259], [-0.130256, 1.140805, -0.010548], [-0.024003, -0.128969, 1.152972]];
        pub(super) const TO_AP1: [[f64; 3]; 3] =
            [[0.613097, 0.339523, 0.047379], [0.070194, 0.916354, 0.013452], [0.020616, 0.109570, 0.869815]];
        pub(super) fn mul(m: [[f64; 3]; 3], v: [f64; 3]) -> [f64; 3] {
            m.map(|r| r[0] * v[0] + r[1] * v[1] + r[2] * v[2])
        }
        pub(super) fn display(x: f64) -> f64 {
            if x <= 0.0031308 { x * 12.92 } else { 1.055 * x.powf(1.0 / 2.4) - 0.055 }
        }
        pub(super) fn linear(s: f64) -> f64 {
            if s <= 0.04045 { s / 12.92 } else { ((s + 0.055) / 1.055).powf(2.4) }
        }
        /// Google's `ReinhardMap(y, H)` = y (1 + y / H^2) / (1 + y), from the knee at a half on.
        pub(super) fn gain(x: [f64; 3], headroom: f64) -> f64 {
            let m = x[0].max(x[1]).max(x[2]);
            if m <= 0.5 {
                return 1.0;
            }
            let (t, end) = ((m - 0.5) / 0.5, ((headroom - 0.5) / 0.5).max(1.0));
            m / if t >= end { 1.0 } else { 0.5 + 0.5 * t * (1.0 + t / (end * end)) / (1.0 + t) }
        }
    }

    /// `f` as half floats hold it, and back.
    fn half(f: f32) -> u16 {
        let b = f.to_bits();
        let sign = (b >> 16 & 0x8000) as u16;
        let v = f.abs();
        if v < 6.103_515_6e-5 {
            return sign | (v * 16_777_216.0).round_ties_even() as u16;
        }
        let rounded = (b & 0x7FFF_FFFF) + 0x0FFF + (b >> 13 & 1);
        sign | ((rounded >> 13) - (112 << 10)) as u16
    }
    fn unhalf(h: u16) -> f32 {
        let v = u32::from(h & 0x7FFF);
        let f = if v < 0x400 { v as f32 / 16_777_216.0 } else { f32::from_bits((v + (112 << 10)) << 13) };
        if h & 0x8000 != 0 { -f } else { f }
    }
    /// A word of R11G11B10_FLOAT: halves without a sign and their last four or five bits.
    fn small(rgb: [f32; 3]) -> u32 {
        let [r, g, b] = rgb.map(|f| u32::from(half(f.max(0.0))));
        r >> 4 | (g >> 4) << 11 | (b >> 5) << 22
    }
    fn unsmall(w: u32) -> [f32; 3] {
        [(w & 0x7FF) << 4, (w >> 11 & 0x7FF) << 4, (w >> 22) << 5].map(|h| unhalf(h as u16))
    }

    /// The matrices are each other's inverse and keep white, and the small floats' words read back as written.
    #[test]
    fn the_tests_own_arithmetic_holds() {
        for v in [[1.0, 1.0, 1.0], [0.9, 0.2, 0.1], [0.0, 0.3, 1.0]] {
            let back = mirror::mul(mirror::TO_709, mirror::mul(mirror::TO_AP1, v));
            assert!((0..3).all(|i| (back[i] - v[i]).abs() < 1.0e-5), "{v:?}: {back:?}");
        }
        assert!(mirror::mul(mirror::TO_AP1, [1.0; 3]).iter().all(|c| (c - 1.0).abs() < 2.0e-6));
        for v in [[968.0, 1.0, 0.0], [300.0, 0.015625, 64512.0], [65024.0, 1.984375, 0.5]] {
            assert_eq!(unsmall(small(v)), v);
        }
    }

    /// On the card, our two passes around a model of the test's own, on HDR pictures as the title makes them (light in AP1,
    /// in R11G11B10_FLOAT) and in halves, from black to 4000 nits, greys and strong colours, some outside BT.709:
    /// - what the model is shown is the SDR rendition: the picture itself up to half of paper white, never above 1;
    /// - a model that changes nothing leaves the picture exactly as it was, highlights and all;
    /// - one that darkens it by a fifth darkens each highlight in proportion, through the original's gain, as the same
    ///   arithmetic on the processor says, to a step of the format, and on average without the steps;
    /// - the meters say what the picture holds.
    #[test]
    fn an_hdr_picture_keeps_its_light_through_the_gain_map_on_the_card() {
        const SIZE: [u32; 2] = [256, 128];
        let levels = crate::hdr::Levels { white: 300.0, peak: 1000.0 };
        let headroom = f64::from(levels.peak / levels.white);
        // Strong colours, in light of BT.709; the last two lie outside it.
        const COLOURS: [[f64; 3]; 8] = [
            [1.0, 1.0, 1.0],
            [1.0, 0.1, 0.05],
            [0.1, 1.0, 0.1],
            [0.05, 0.1, 1.0],
            [1.0, 0.7, 0.5],
            [0.4, 0.6, 1.0],
            [-0.05, 1.0, -0.02],
            [1.0, -0.04, 0.1],
        ];
        let nits_at = |x: u32| if x == 0 { 0.0 } else { 0.01 * 400_000f64.powf(f64::from(x) / f64::from(SIZE[0] - 1)) };
        for (kind, format, bytes) in
            [(Coding::SmallLight, DXGI_FORMAT_R11G11B10_FLOAT, 4u32), (Coding::Light, DXGI_FORMAT_R16G16B16A16_FLOAT, 8)]
        {
            let mut card = crate::ported::testcard::Card::new();
            let device = card.device.clone();
            let list7: ID3D12GraphicsCommandList7 = card.list.cast().expect("ID3D12GraphicsCommandList7");
            let pass = Pass::new(&device).expect("our heap and root signature");
            let kit = pass.kit(&device, SIZE, [64, 64], format).expect("our textures");
            let picture = texture(&device, SIZE, format).expect("a picture");
            // The picture's values as its format holds them, in nits and AP1.
            let mut texels = vec![0u8; (SIZE[0] * SIZE[1] * bytes) as usize];
            let mut held = Vec::new();
            for y in 0..SIZE[1] {
                for x in 0..SIZE[0] {
                    let light = mirror::mul(mirror::TO_AP1, COLOURS[(y / 16) as usize].map(|c| c * nits_at(x))).map(|n| n as f32);
                    let at = ((y * SIZE[0] + x) * bytes) as usize;
                    held.push(if kind == Coding::SmallLight {
                        let word = small(light);
                        texels[at..at + 4].copy_from_slice(&word.to_le_bytes());
                        unsmall(word).map(f64::from)
                    } else {
                        let halves = light.map(half);
                        for (i, h) in halves.into_iter().chain([half(0.5)]).enumerate() {
                            texels[at + 2 * i..at + 2 * i + 2].copy_from_slice(&h.to_le_bytes());
                        }
                        halves.map(|h| f64::from(unhalf(h)))
                    });
                }
            }
            // Between a texture and a buffer of its rows (256 texels of 4 or 8 bytes: a pitch D3D12 takes).
            let pitch = SIZE[0] * bytes;
            let rows = |buffer: &ID3D12Resource, format| D3D12_TEXTURE_COPY_LOCATION {
                // SAFETY: borrowed for the copy's recording.
                pResource: unsafe { std::mem::transmute_copy(buffer) },
                Type: D3D12_TEXTURE_COPY_TYPE_PLACED_FOOTPRINT,
                Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 {
                    PlacedFootprint: D3D12_PLACED_SUBRESOURCE_FOOTPRINT {
                        Offset: 0,
                        Footprint: D3D12_SUBRESOURCE_FOOTPRINT {
                            Format: format,
                            Width: SIZE[0],
                            Height: SIZE[1],
                            Depth: 1,
                            RowPitch: if format == DXGI_FORMAT_R16G16B16A16_FLOAT { SIZE[0] * 8 } else { pitch },
                        },
                    },
                },
            };
            let whole = |texture: &ID3D12Resource| D3D12_TEXTURE_COPY_LOCATION {
                // SAFETY: as above.
                pResource: unsafe { std::mem::transmute_copy(texture) },
                Type: D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX,
                Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 { SubresourceIndex: 0 },
            };
            let (up, mapped, _) = card.shared(texels.len() as u64);
            let (down, out, _) = card.shared(texels.len() as u64);
            let (seen, shown, _) = card.shared(u64::from(SIZE[0] * SIZE[1] * 8));
            // SAFETY: the mapping holds the texels; an open list, live resources in the common layout.
            unsafe {
                std::ptr::copy_nonoverlapping(texels.as_ptr(), mapped, texels.len());
                card.list.CopyTextureRegion(&whole(&picture), 0, 0, 0, &rows(&up, format), None);
            }
            card.run();
            let light = Light { coding: kind, levels };
            for scale in [1.0f32, 0.8] {
                let mut turn = Turn::new(&device, &pass, &kit, &picture, light);
                turn.constants.scale = scale;
                for (entry, size) in [(ENCODE, SIZE), (CHANGE, SIZE), (DECODE, SIZE)] {
                    turn.dispatch(&card.list, &pass, pass.pipeline(&device, entry).expect("a pipeline"), size);
                    flush(&list7);
                }
                // SAFETY: an open list, live resources in the common layout, buffers of the rows' size.
                unsafe {
                    card.list.CopyTextureRegion(&rows(&down, format), 0, 0, 0, &whole(&kit.result), None);
                    card.list.CopyTextureRegion(&rows(&seen, DXGI_FORMAT_R16G16B16A16_FLOAT), 0, 0, 0, &whole(&kit.model_in), None);
                    card.list.CopyBufferRegion(&pass.back, u64::from(turn.serial % RUNS) * METERS, &pass.meters, 0, METERS);
                }
                card.run();
                // SAFETY: the mappings, whole; the card is done with them.
                let (after, model) = unsafe {
                    (
                        std::slice::from_raw_parts(out, texels.len()),
                        std::slice::from_raw_parts(shown.cast::<[u16; 4]>(), held.len()),
                    )
                };
                let half_at = |b: &[u8], at: usize| unhalf(u16::from_le_bytes([b[at], b[at + 1]]));
                let mut worst = 0.0f64;
                // Of what is brighter than a nit: what came back over what should have, by channel.
                let mut sums = [[0.0f64; 2]; 3];
                for (i, own) in held.iter().enumerate() {
                    let at = i * bytes as usize;
                    let x = &mirror::mul(mirror::TO_709, *own).map(|n| n / 300.0);
                    let gain = mirror::gain(*x, headroom);
                    let sdr = x.map(|v| (v / gain).clamp(0.0, 1.0));
                    // What the model is shown.
                    for c in 0..3 {
                        let got = f64::from(unhalf(model[i][c]));
                        let want = mirror::display(sdr[c]);
                        assert!((got - want).abs() < 2.0e-3, "{kind:?} texel {i} ({x:?}): the model is shown {got}, not {want}");
                        assert!((0.0..=1.0).contains(&got));
                    }
                    // What comes back: the light the model's change is worth, more or less.
                    let more = sdr.map(|v| (mirror::linear(mirror::display(v) * f64::from(scale)) - v) * gain);
                    let more = mirror::mul(mirror::TO_AP1, more).map(|v| v * 300.0);
                    let most = own[0].max(own[1]).max(own[2]);
                    let got = if kind == Coding::SmallLight {
                        unsmall(u32::from_le_bytes([after[at], after[at + 1], after[at + 2], after[at + 3]])).map(f64::from)
                    } else {
                        assert_eq!(half_at(after, at + 6), 0.5, "alpha");
                        [0, 1, 2].map(|c| f64::from(half_at(after, at + 2 * c)))
                    };
                    for c in 0..3 {
                        let (was, got, want) = (own[c], got[c], own[c] + more[c]);
                        // A step of the format there, and the model's halves (0.2 % of the brightest channel).
                        let step = if kind == Coding::SmallLight { [64.0, 64.0, 32.0][c] } else { 1024.0 };
                        let step = 2.0f64.powf(want.abs().max(6.2e-5).log2().floor()) / step;
                        let off = (got - want).abs() / (step + most * 2.0e-3 + 1.0e-4);
                        worst = worst.max(off);
                        let fine = if scale == 1.0 { got == was } else { off <= 1.0 };
                        assert!(fine, "{kind:?} x{scale} texel {i} ({own:?}) channel {c}: {got} of {was}, not {want}");
                        if want > 1.0 {
                            sums[c][0] += got / want;
                            sums[c][1] += 1.0;
                        }
                    }
                }
                let mean = sums.map(|[got, n]| got / n);
                assert!(mean.iter().all(|m| (m - 1.0).abs() < 1.5e-3), "{kind:?} x{scale}: on average {mean:?} of what it should be");
                let m = pass.measured(turn.serial).expect("the run's meters");
                eprintln!("{kind:?} x{scale}: worst {worst:.5} of a step and the halves; on average {mean:?}; {m:?}");
                let metered_light: Vec<_> = (0..SIZE[1])
                    .flat_map(|y| (0..SIZE[0]).map(move |x| (x, y)))
                    .filter(|(x, y)| x % STEP == STEP / 2 && y % STEP == STEP / 2)
                    .map(|(x, y)| held[(y * SIZE[0] + x) as usize])
                    .collect();
                assert_eq!(m.pixels as usize, metered_light.len());
                let most = |x: &[f64; 3]| x[0].max(x[1]).max(x[2]);
                let above = metered_light.iter().filter(|x| most(x) > 300.0).count() as f32 / m.pixels as f32;
                let brightest = metered_light.iter().map(most).fold(0.0, f64::max);
                assert!((m.above_white - above).abs() < 0.01, "{} above paper white, not {above}", m.above_white);
                assert!((f64::from(m.brightest) - brightest).abs() < brightest * 0.01, "{} nits, not {brightest}", m.brightest);
                if scale == 1.0 {
                    assert!(m.change < 1.0e-3 && (m.nits[0] - m.nits[1]).abs() < 0.2, "nothing was changed: {m:?}");
                } else {
                    // A fifth off a display's value is 40 % off its light, here as in the highlights.
                    let kept = m.nits[1] / m.nits[0];
                    assert!((0.55..0.7).contains(&kept), "the light left of a picture darkened by a fifth: {kept}");
                }
            }
        }
    }

    /// On the card: NGX finds NVIDIA's DLSSNR runtime, answers its
    /// availability, makes the feature for this PC's picture (3440x1440
    /// from 2288x960 inputs) and runs it with our passes over twelve frames
    /// of a test picture in the title's format, R10G10B10A2. Prints the
    /// card's time for the model and for the whole. The model is shown the
    /// picture's own level; at intensity 0 the picture comes back as it was
    /// to a step of its format, also an HDR one (light in the title's
    /// R11G11B10_FLOAT), and at intensity 1 it moves
    /// far more. With LARP_STREAMLINE_DIR set NGX is started by Streamline,
    /// as in the game, where the runtime was not found until 2026-12-10.
    #[test]
    #[ignore = "the card and NVIDIA's runtimes: LARP_DLSS_PATH (DLSS), LARP_DLSS5_PATH (DLSSNR), LARP_STREAMLINE_DIR (as the game); --test-threads 1"]
    fn dlss5_answers_and_runs_on_the_card() {
        const LAYOUT: u32 = crate::barriers::LAYOUT_UNORDERED_ACCESS;
        // An SDR picture's format and an HDR one's.
        const PICTURES: [DXGI_FORMAT; 2] = [DXGI_FORMAT_R10G10B10A2_UNORM, DXGI_FORMAT_R11G11B10_FLOAT];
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
        let size = [3440u32, 1440];
        let inputs = [2288u32, 960];
        assert!(PICTURES.iter().all(|f| loads_and_stores(device, *f)));
        let kits = PICTURES.map(|f| pass.kit(device, size, inputs, f).expect("our textures"));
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
            let pictures = PICTURES.map(|f| make(size, f, D3D12_RESOURCE_STATE_UNORDERED_ACCESS));
            let guides = Guides {
                copies: Arc::new(crate::dlssfg::InputCopies {
                    depth: make(inputs, DXGI_FORMAT_R32_FLOAT, D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE),
                    vectors: make(inputs, DXGI_FORMAT_R16G16_FLOAT, D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE),
                    made_for: [(0, 0, 0); 2],
                }),
                inputs,
                output: size,
                vectors_scale: [1.0, 1.0],
                depth_inverted: true,
                frame: 0,
            };
            let queue: ID3D12CommandQueue = device
                .CreateCommandQueue(&D3D12_COMMAND_QUEUE_DESC { Type: D3D12_COMMAND_LIST_TYPE_DIRECT, ..Default::default() })
                .expect("a queue");
            let allocator: ID3D12CommandAllocator =
                device.CreateCommandAllocator(D3D12_COMMAND_LIST_TYPE_DIRECT).expect("an allocator");
            let list: ID3D12GraphicsCommandList =
                device.CreateCommandList(0, D3D12_COMMAND_LIST_TYPE_DIRECT, &allocator, None).expect("a list");
            let list7: ID3D12GraphicsCommandList7 = list.cast().expect("ID3D12GraphicsCommandList7");
            let fence: ID3D12Fence = device.CreateFence(0, D3D12_FENCE_FLAG_NONE).expect("a fence");
            let sent = std::cell::Cell::new(0u64);
            let submit = || {
                list.Close().expect("the list closes");
                queue.ExecuteCommandLists(&[Some(list.cast::<ID3D12CommandList>().expect("a command list"))]);
                sent.set(sent.get() + 1);
                queue.Signal(&fence, sent.get()).expect("a signal");
                let began = std::time::Instant::now();
                while fence.GetCompletedValue() < sent.get() {
                    assert!(began.elapsed().as_secs() < 30, "the card did not finish in 30 s");
                    std::thread::sleep(std::time::Duration::from_millis(1));
                }
                if let Err(e) = device.GetDeviceRemovedReason() {
                    panic!("the device was removed: {e}");
                }
                allocator.Reset().expect("the allocator resets");
                list.Reset(&allocator, None).expect("the list resets");
            };
            // The feature, on a list of its own.
            let feature = pass.feature(ngx, core, list.as_raw(), size).expect("NGX makes the DLSSNR feature");
            submit();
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
            let mut stamps: Option<ID3D12QueryHeap> = None;
            device
                .CreateQueryHeap(
                    &D3D12_QUERY_HEAP_DESC { Type: D3D12_QUERY_HEAP_TYPE_TIMESTAMP, Count: 2, NodeMask: 0 },
                    &mut stamps,
                )
                .expect("a query heap");
            let stamps = stamps.expect("a query heap");
            let times = back(2 * 8);
            let frequency = queue.GetTimestampFrequency().expect("the queue's clock") as f64;
            // The time between the two stamps of the list just run, in ms.
            let took = || {
                let mut at = std::ptr::null_mut();
                times.Map(0, None, Some(&mut at)).expect("the times map");
                let t = std::slice::from_raw_parts(at.cast::<u64>(), 2);
                let ms = (t[1].wrapping_sub(t[0])) as f64 / frequency * 1000.0;
                times.Unmap(0, None);
                ms
            };
            let median = |mut v: Vec<f64>| {
                v.sort_by(|a, b| a.total_cmp(b));
                v[v.len() / 2]
            };
            // The test picture, by our `fill`, as bright as `scale` says.
            let fill = pass.pipeline(device, FILL).expect("the fill pipeline");
            let filled = |picture: &ID3D12Resource, scale: f32| {
                let slot = pass.next.fetch_add(1, Relaxed) % RUNS * PER_RUN;
                let cpu = D3D12_CPU_DESCRIPTOR_HANDLE { ptr: pass.cpu + ((slot + 1) * pass.step) as usize };
                device.CreateUnorderedAccessView(picture, None::<&ID3D12Resource>, None, cpu);
                let constants =
                    Constants { size, mask_size: inputs, flags: 0, serial: 0, scale, white: 1.0, headroom: 1.0 };
                list.SetDescriptorHeaps(&[Some(pass.views.clone())]);
                list.SetComputeRootSignature(&pass.root);
                list.SetPipelineState(fill);
                list.SetComputeRoot32BitConstants(0, CONSTANTS, (&raw const constants).cast(), 0);
                list.SetComputeRootDescriptorTable(1, D3D12_GPU_DESCRIPTOR_HANDLE { ptr: pass.gpu + u64::from(slot * pass.step) });
                list.Dispatch(size[0].div_ceil(8), size[1].div_ceil(8), 1);
                flush(&list7);
            };
            // The picture as it is on the card, and one of ours to compare.
            let pitch = u64::from(size[0] * 4).next_multiple_of(256);
            let read = back(pitch * u64::from(size[1]));
            let texels = |hdr: bool| -> Vec<[f32; 3]> {
                let picture = &pictures[usize::from(hdr)];
                let [there, home] = crate::barriers::around(picture, [0; 6], LAYOUT, crate::barriers::ACCESS_COPY_SOURCE);
                crate::barriers::record_textures(&list, &[there]);
                let dst = D3D12_TEXTURE_COPY_LOCATION {
                    pResource: std::mem::transmute_copy(&read),
                    Type: D3D12_TEXTURE_COPY_TYPE_PLACED_FOOTPRINT,
                    Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 {
                        PlacedFootprint: D3D12_PLACED_SUBRESOURCE_FOOTPRINT {
                            Offset: 0,
                            Footprint: D3D12_SUBRESOURCE_FOOTPRINT {
                                Format: PICTURES[usize::from(hdr)],
                                Width: size[0],
                                Height: size[1],
                                Depth: 1,
                                RowPitch: pitch as u32,
                            },
                        },
                    },
                };
                let src = D3D12_TEXTURE_COPY_LOCATION {
                    pResource: std::mem::transmute_copy(picture),
                    Type: D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX,
                    Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 { SubresourceIndex: 0 },
                };
                list.CopyTextureRegion(&dst, 0, 0, 0, &src, None);
                crate::barriers::record_textures(&list, &[home]);
                submit();
                let mut at = std::ptr::null_mut();
                read.Map(0, None, Some(&mut at)).expect("the picture maps");
                let words = std::slice::from_raw_parts(at.cast::<u32>(), (pitch / 4 * u64::from(size[1])) as usize);
                let mut out = Vec::new();
                for y in (0..size[1] as usize).step_by(7) {
                    for x in (0..size[0] as usize).step_by(11) {
                        let w = words[y * (pitch / 4) as usize + x];
                        // (HDR: in the 1000 nits of the title's peak.)
                        out.push(if hdr {
                            unsmall(w).map(|v| v / 1000.0)
                        } else {
                            [w & 1023, w >> 10 & 1023, w >> 20 & 1023].map(|v| v as f32 / 1023.0)
                        });
                    }
                }
                read.Unmap(0, None);
                out
            };
            // Twelve frames at an intensity: what the meters say of the last,
            // the times of all, and how far the read-back is from the fill.
            const FRAMES: u32 = 12;
            let at = |intensity: f64, scale: f32, coding: Coding| {
                let light = Light { coding, levels: crate::hdr::Levels { white: 300.0, peak: 1000.0 } };
                let hdr = coding != Coding::Display;
                let (picture, kit) = (&pictures[usize::from(hdr)], &kits[usize::from(hdr)]);
                set(Knob::Intensity, Some(intensity));
                filled(picture, scale);
                let before = texels(hdr);
                let mut ms = Vec::new();
                for frame in 0..FRAMES {
                    filled(picture, scale);
                    list.EndQuery(&stamps, D3D12_QUERY_TYPE_TIMESTAMP, 0);
                    let result = run(device, &list, &list7, pass, kit, &feature, ngx, &guides, picture, LAYOUT, light, frame == 0);
                    assert!(succeeded(result), "NGX's evaluation failed: {result:#x}");
                    list.EndQuery(&stamps, D3D12_QUERY_TYPE_TIMESTAMP, 1);
                    list.ResolveQueryData(&stamps, D3D12_QUERY_TYPE_TIMESTAMP, 0, 2, &times, 0);
                    submit();
                    ms.push(took());
                }
                let m = pass.measured(pass.next.load(Relaxed) - 1).expect("the last run's meters");
                assert_eq!(m.pixels, metered(size), "pixels metered");
                let after = texels(hdr);
                let far = before.iter().zip(&after).flat_map(|(b, a)| (0..3).map(move |i| (b[i] - a[i]).abs()));
                let (sum, most) = far.fold((0.0, 0.0f32), |(sum, most), d| (sum + f64::from(d), most.max(d)));
                let mean = sum / (before.len() * 3) as f64;
                let level = before.iter().flatten().map(|v| f64::from(*v)).sum::<f64>() / (before.len() * 3) as f64;
                eprintln!(
                    "DLSS 5 at intensity {intensity}, picture x{scale}, {coding:?}: {m:?}; read back: level before {level:.4}, moved \
                     {mean:.5} on average, {most:.5} at most; {:.3} ms with our passes",
                    median(ms)
                );
                (m, level, mean, most)
            };
            // The model's own time.
            let _ = at(1.0, 0.5, Coding::Display);
            let mut alone = Vec::new();
            for _ in 0..FRAMES {
                list.EndQuery(&stamps, D3D12_QUERY_TYPE_TIMESTAMP, 0);
                {
                    let _held = crate::dlss::lock();
                    let map = Map { params: feature.params as *mut Params, layout: ngx.layout };
                    map.set_i32(c"DLSSNR.Reset", 0);
                    let result = (ngx.evaluate)(list.as_raw(), feature.handle as *const c_void, map.params, std::ptr::null());
                    assert!(succeeded(result), "NGX's evaluation failed: {result:#x}");
                }
                list.EndQuery(&stamps, D3D12_QUERY_TYPE_TIMESTAMP, 1);
                list.ResolveQueryData(&stamps, D3D12_QUERY_TYPE_TIMESTAMP, 0, 2, &times, 0);
                submit();
                alone.push(took());
            }
            eprintln!(
                "DLSS 5 on the card, {size:?} from {inputs:?} inputs, preset {}: the model alone {:.3} ms (median of {FRAMES})",
                preset(),
                median(alone)
            );
            let (none, full, dim) = (at(0.0, 0.5, Coding::Display), at(1.0, 0.5, Coding::Display), at(1.0, 0.1, Coding::Display));
            // Light up to 900 nits.
            let (hdr, hdr_full) = (at(0.0, 900.0, Coding::SmallLight), at(1.0, 900.0, Coding::SmallLight));
            set(Knob::Intensity, None);
            // One step of the format, and half a step more for the halves the
            // model's textures hold.
            assert!(none.3 < 1.6 / 1023.0, "intensity 0 moved the picture: {none:?}");
            // (A step of the blue between 512 and 1000 nits is 16.)
            assert!(hdr.3 < 16.1 / 1000.0 && hdr.2 < 1.0e-4, "intensity 0 moved an HDR picture: {hdr:?}");
            assert!(full.2 > none.2.max(1.0e-4) * 5.0, "the model's work does not reach the picture: {full:?} against {none:?}");
            assert!(hdr_full.2 > hdr.2.max(1.0e-4) * 5.0, "nor an HDR one: {hdr_full:?} against {hdr:?}");
            for m in [&none, &full, &dim] {
                assert!((f64::from(m.0.level) - m.1).abs() < 0.01, "the model was shown another level than the picture's: {m:?}");
            }
            drop(feature);
        }
    }
}
