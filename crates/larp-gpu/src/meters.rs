//! Ours (not larp's; C2METER, brought to core 3 by C3EXTRAS): picture meters, on by default,
//! `VICTORY_METERS=0` off: numbers about every second's picture, so a run's picture faults are
//! measured over the whole run instead of judged from a few shots (docs/decisions.md 2026-12-05
//! "Picture faults are measured over the whole run"; docs/topics/picture-meters.md).
//!
//! **On the card**, once a second, in a list of its own sent as a flight at the title's present
//! ([`at_present`], before the copy into the swap chain's buffer or frame generation's present):
//! one dispatch of ours reads the title's picture (the plane it shows first) through a shader
//! view and writes a small image of [`WIDTH`] columns (the picture's shape kept; 344x144 for a
//! 2.39:1 picture), each pixel the mean colour of its box of the picture, the mean |Laplacian|
//! of the picture's luma over the box at full resolution (fine detail), and the box's NaN/Inf
//! texels (a float picture only: a UNORM picture has none by construction). It is copied into
//! read-back memory (8 bytes a pixel, ~400 KB) and read once that list has run: nothing waits
//! for the card.
//!
//! **On a thread of its own** (`picture meters`, normal priority), never on the title's path:
//! [`measure`] gives each sample's meters; every five seconds the line "picture meters" gives the
//! window's medians and its worst sample (key=value, `probes\runlog.py` `mt_*`):
//! - `dark_pct`: pixels with luma at most [`DARK`] (sRGB-encoded 16/255);
//! - `dark_area_pct` and its box: the largest 4-connected area of such pixels, as % of the picture
//!   (box: left-right, top-bottom in % of the picture);
//! - `white_pct`, `white_area_pct` and box: pixels with every channel at [`WHITE`] or more (clipped);
//! - `l5`, `l50`, `l95`: luma percentiles (0-255);
//! - `contrast`: the mean of 8x8-pixel tiles' luma standard deviation (0-255);
//! - `detail` per screen ninth (rows top to bottom, columns left to right) and `detail_mean`: the
//!   mean |4c - n - s - e - w| of the picture's luma (0-1 scale, times 1000) at full resolution;
//! - `streak`: the largest gradient orientation anisotropy of the 8x4 tiles that have texture (1 =
//!   every gradient along one direction: stripes), `streak_tiles` how many reach 0.9;
//! - `nan`: NaN or infinite texels of the picture (a float picture only);
//! - `colour_pct`, `colour_area_pct` and box: colour outliers, pixels whose chroma lies far from
//!   the median of an even ring around them (a patch of foreign colour on one surface: rb6's lime
//!   blocks on the sea), the HUD left out (`colour_outliers`).
//!
//! A sample whose dark or white area appears or grows past [`ALARM_PCT`] of the picture (by half
//! again or more), or whose colour area does past [`COLOUR_ALARM_PCT`], is logged with its box
//! ("picture meters: alarm"; core 3 has no pixel watch yet).
//! `VICTORY_METERS_SAVE=<n>` saves every n s the small image (PNG) and its detail (16-bit PNG)
//! to `VICTORY_METERS_DIR` (default `meters\run-<unix s>` in `LARP_DATA_DIR`), at most 30 MB a run.

use std::sync::Mutex;
use std::sync::OnceLock;
use std::time::{Duration, Instant};

use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::Common::*;

/// Columns of the small image.
pub(crate) const WIDTH: u32 = 344;
/// The most rows of the small image (a picture taller than 344:256 is squeezed to them).
const MOST_ROWS: u32 = 256;
/// Luma at or below this (0-255, sRGB-encoded) is near black.
pub(crate) const DARK: u8 = 16;
/// Every channel at or above this (0-255) is clipped white.
pub(crate) const WHITE: u8 = 250;
/// A dark or white area of this % of the picture or more that appeared or grew by half asks the
/// pixel watch for points inside it.
pub(crate) const ALARM_PCT: f32 = 2.0;
/// The most bytes of saved images a run.
const SAVE_BUDGET: u64 = 30 << 20;

/// Whether the meters run (on unless `VICTORY_METERS=0`; C2METER round 2: a sample costs 0.1 ms of card
/// and about 0.02 ms of the present's thread a second, docs/topics/picture-meters.md "Picture meters"), read once.
pub(crate) fn on() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| !std::env::var("VICTORY_METERS").is_ok_and(|v| v.trim() == "0"))
}

/// C3FPV: `VICTORY_METERS_FRAMES=1`: a sample of every present, not one a second, for a fault of a
/// single frame (docs/topics/picture-meters.md "Every frame"). Read once.
fn every_frame() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var("VICTORY_METERS_FRAMES").is_ok_and(|v| v.trim() == "1"))
}

/// Samples that may be on the card at once: one, or with [`every_frame`] as many as frames in flight and to spare.
const LANES: usize = 8;

fn lanes() -> usize {
    if every_frame() { LANES } else { 1 }
}

/// The small image's rows for a picture of `w` x `h`.
pub(crate) fn rows_for(w: u32, h: u32) -> u32 {
    ((u64::from(WIDTH) * u64::from(h) + u64::from(w) / 2) / u64::from(w.max(1))).clamp(1, u64::from(MOST_ROWS)) as u32
}

/// Our dispatch: the picture (t0, a shader view), the small image (u0, a root view), the sizes.
const SHADER: &str = r#"
#define RS "RootConstants(num32BitConstants=8, b0), DescriptorTable(SRV(t0)), UAV(u0)"
cbuffer C : register(b0) { uint inW; uint inH; uint outW; uint outH; uint encode; uint p0; uint p1; uint p2; };
Texture2D<float4> pic : register(t0);
RWByteAddressBuffer outb : register(u0);
float luma(float3 c) { return dot(c, float3(0.2126, 0.7152, 0.0722)); }
float3 enc(float3 c) {
    c = saturate(c);
    float3 lo = c * 12.92;
    float3 hi = 1.055 * pow(c, 1.0 / 2.4) - 0.055;
    return float3(c.r <= 0.0031308 ? lo.r : hi.r, c.g <= 0.0031308 ? lo.g : hi.g, c.b <= 0.0031308 ? lo.b : hi.b);
}
bool bad(float4 v) { return any(isnan(v)) || any(isinf(v)); }
float lum_at(int x, int y) {
    int2 p = clamp(int2(x, y), int2(0, 0), int2(int(inW) - 1, int(inH) - 1));
    float4 v = pic.Load(int3(p, 0));
    if (bad(v)) return 0;
    float3 c = encode != 0 ? enc(v.rgb) : saturate(v.rgb);
    return luma(c);
}
[RootSignature(RS)]
[numthreads(8, 8, 1)]
void main(uint3 id : SV_DispatchThreadID) {
    if (id.x >= outW || id.y >= outH) return;
    uint x0 = id.x * inW / outW, x1 = max(x0 + 1, (id.x + 1) * inW / outW);
    uint y0 = id.y * inH / outH, y1 = max(y0 + 1, (id.y + 1) * inH / outH);
    float3 sum = 0;
    float lap = 0;
    uint n = 0, nan = 0;
    for (uint y = y0; y < y1; y++) {
        for (uint x = x0; x < x1; x++) {
            float4 v = pic.Load(int3(x, y, 0));
            if (bad(v)) { nan++; continue; }
            float3 c = encode != 0 ? enc(v.rgb) : saturate(v.rgb);
            sum += c;
            n++;
            float l = luma(c);
            lap += abs(4.0 * l - lum_at(x, y - 1) - lum_at(x, y + 1) - lum_at(x - 1, y) - lum_at(x + 1, y));
        }
    }
    float3 m = n > 0 ? sum / n : 0;
    uint3 b = (uint3)round(saturate(m) * 255.0);
    uint rgba = b.r | (b.g << 8) | (b.b << 16) | (255u << 24);
    uint l16 = n > 0 ? (uint)min(lap / n * 4096.0, 65535.0) : 0;
    outb.Store2((id.y * outW + id.x) * 8, uint2(rgba, l16 | (min(nan, 65535u) << 16)));
}
"#;

/// Our objects on the card, made at the first sample.
struct Gpu {
    root: ID3D12RootSignature,
    pso: ID3D12PipelineState,
    heap: ID3D12DescriptorHeap,
    out: ID3D12Resource,
    back: ID3D12Resource,
    map: usize,
}

// SAFETY: free-threaded D3D12 objects; the mapping is read under `STATE`'s lock.
unsafe impl Send for Gpu {}
// SAFETY: as above.
unsafe impl Sync for Gpu {}

/// Bytes of the small image on the card: 8 a pixel.
const OUT_BYTES: u64 = (WIDTH as u64) * (MOST_ROWS as u64) * 8;

static GPU: [OnceLock<Option<Gpu>>; LANES] = [const { OnceLock::new() }; LANES];

fn gpu(device: &ID3D12Device, lane: usize) -> Option<&'static Gpu> {
    GPU[lane].get_or_init(|| match make(device) {
        Ok(g) => Some(g),
        Err(e) => {
            tracing::warn!(error = %e, "picture meters: our objects not made: the meters are off");
            None
        }
    })
    .as_ref()
}

/// Our objects once made; until then (the first call) they are made on a thread of their own,
/// not on the present's (a compile of ~50 ms in the test build).
fn gpu_ready(lane: usize) -> Option<&'static Gpu> {
    if let Some(g) = GPU[lane].get() {
        return g.as_ref();
    }
    static STARTED: std::sync::Once = std::sync::Once::new();
    STARTED.call_once(|| {
        let _ = std::thread::Builder::new().name("picture meters' objects".into()).spawn(|| {
            if let Some(host) = crate::host::host() {
                for lane in 0..lanes() {
                    gpu(&host.device, lane);
                }
            }
        });
    });
    None
}

fn make(device: &ID3D12Device) -> windows::core::Result<Gpu> {
    let code = crate::host::compile(SHADER, windows::core::s!("main"), windows::core::s!("cs_5_1"))?;
    // SAFETY: plain creation from our compiled code (its root signature inside).
    unsafe {
        let root: ID3D12RootSignature = device.CreateRootSignature(0, &code)?;
        let pso: ID3D12PipelineState = device.CreateComputePipelineState(&D3D12_COMPUTE_PIPELINE_STATE_DESC {
            pRootSignature: std::mem::transmute_copy(&root),
            CS: D3D12_SHADER_BYTECODE { pShaderBytecode: code.as_ptr().cast(), BytecodeLength: code.len() },
            ..Default::default()
        })?;
        let heap: ID3D12DescriptorHeap = device.CreateDescriptorHeap(&D3D12_DESCRIPTOR_HEAP_DESC {
            Type: D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV,
            NumDescriptors: 1,
            Flags: D3D12_DESCRIPTOR_HEAP_FLAG_SHADER_VISIBLE,
            NodeMask: 0,
        })?;
        let buffer = |kind: D3D12_HEAP_TYPE, flags: D3D12_RESOURCE_FLAGS, state: D3D12_RESOURCE_STATES| -> windows::core::Result<ID3D12Resource> {
            let heap = D3D12_HEAP_PROPERTIES { Type: kind, ..Default::default() };
            let desc = D3D12_RESOURCE_DESC {
                Dimension: D3D12_RESOURCE_DIMENSION_BUFFER,
                Width: OUT_BYTES,
                Height: 1,
                DepthOrArraySize: 1,
                MipLevels: 1,
                SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                Layout: D3D12_TEXTURE_LAYOUT_ROW_MAJOR,
                Flags: flags,
                ..Default::default()
            };
            let mut made: Option<ID3D12Resource> = None;
            device.CreateCommittedResource(&heap, D3D12_HEAP_FLAG_NONE, &desc, state, None, &mut made)?;
            made.ok_or_else(windows::core::Error::empty)
        };
        let out = buffer(D3D12_HEAP_TYPE_DEFAULT, D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS, D3D12_RESOURCE_STATE_COMMON)?;
        let back = buffer(D3D12_HEAP_TYPE_READBACK, D3D12_RESOURCE_FLAG_NONE, D3D12_RESOURCE_STATE_COPY_DEST)?;
        let mut data = std::ptr::null_mut();
        back.Map(0, None, Some(&mut data))?;
        if data.is_null() {
            return Err(windows::core::Error::empty());
        }
        tracing::info!(width = WIDTH, "picture meters: on (VICTORY_METERS=0: off): a small image of the picture each second, measured on a thread of ours");
        Ok(Gpu { root, pso, heap, out, back, map: data as usize })
    }
}

/// The format our view reads the picture through: its encoded values (an sRGB picture's bytes
/// as they are), and whether they are linear floats to encode first. `None`: not read.
pub(crate) fn view_format(d: &D3D12_RESOURCE_DESC) -> Option<(DXGI_FORMAT, bool)> {
    let f = view(d)?;
    Some(match f {
        DXGI_FORMAT_R8G8B8A8_UNORM_SRGB => (DXGI_FORMAT_R8G8B8A8_UNORM, false),
        DXGI_FORMAT_B8G8R8A8_UNORM_SRGB => (DXGI_FORMAT_B8G8R8A8_UNORM, false),
        DXGI_FORMAT_R16G16B16A16_FLOAT | DXGI_FORMAT_R11G11B10_FLOAT | DXGI_FORMAT_R32G32B32A32_FLOAT => (f, true),
        _ => (f, false),
    })
}

/// The format a picture is read through by a shader view (a typeless one typed), `None` for
/// one not read (not a single 2D texture, or a format the meters do not decode).
fn view(d: &D3D12_RESOURCE_DESC) -> Option<DXGI_FORMAT> {
    if d.Dimension != D3D12_RESOURCE_DIMENSION_TEXTURE2D
        || d.DepthOrArraySize != 1
        || d.SampleDesc.Count != 1
        || d.Flags.contains(D3D12_RESOURCE_FLAG_DENY_SHADER_RESOURCE)
    {
        return None;
    }
    match d.Format.0 {
        9 => Some(DXGI_FORMAT_R16G16B16A16_FLOAT),
        23 => Some(DXGI_FORMAT_R10G10B10A2_UNORM),
        27 => Some(DXGI_FORMAT_R8G8B8A8_UNORM),
        90 => Some(DXGI_FORMAT_B8G8R8A8_UNORM),
        10 | 11 | 13 | 24 | 26 | 28 | 29 | 31 | 67 | 87 | 91 => Some(d.Format),
        _ => None,
    }
}

/// A sample on the card, not yet read.
struct Pending {
    rows: u32,
    frame: u64,
    flown: Option<u64>,
}

struct State {
    pending: Option<Pending>,
    last: Option<Instant>,
}

static STATE: [Mutex<State>; LANES] = [const { Mutex::new(State { pending: None, last: None }) }; LANES];

/// The lane this present's sample goes in, if it takes one (once a second, none on the card; with
/// [`every_frame`] any lane that is free).
fn wanted() -> Option<usize> {
    if !on() {
        return None;
    }
    (0..lanes()).find(|&lane| {
        STATE[lane].lock().is_ok_and(|s| {
            s.pending.is_none() && (every_frame() || s.last.is_none_or(|t| t.elapsed() >= Duration::from_secs(1)))
        })
    })
}

/// Presents that had no free lane with [`every_frame`]: frames not measured.
static MISSED: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// The samples' own list, made at the first, reset only once the sample in it was read (its
/// flight has finished: [`wanted`] says no while one is pending).
struct OwnList(crate::host::HostList);
// SAFETY: a host list of free-threaded D3D12 objects, used under `LIST`'s lock by the present's
// thread alone.
unsafe impl Send for OwnList {}
static LIST: [Mutex<Option<OwnList>>; LANES] = [const { Mutex::new(None) }; LANES];

/// At each of the title's presents (`crate::host` `present`, marked C3EXTRAS), before the
/// picture is copied or handed to frame generation: reads a sample the card has run, and once a
/// second records one of `shown` (the title's picture, a host texture in its title layout) into
/// our list, sent as a flight (not waited for). Its layout is bracketed for a shader read by
/// larp's own `crate::barriers::bracket`.
pub(crate) fn at_present(host: &crate::host::Host, shown: &crate::resource::HostTexture, frame: u64) {
    if !on() {
        return;
    }
    poll(crate::host::submissions().1);
    let Some(lane) = wanted() else {
        if every_frame() {
            MISSED.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        }
        return;
    };
    // SAFETY: a plain query of a live texture.
    let desc = unsafe { shown.texture.GetDesc() };
    if view_format(&desc).is_none() || (desc.Width as u32) < WIDTH || desc.Height < 16 || gpu_ready(lane).is_none() {
        return;
    }
    let mut slot = LIST[lane].lock().unwrap_or_else(|e| e.into_inner());
    if slot.is_none() {
        match host.new_closed_list() {
            Ok(list) => *slot = Some(OwnList(list)),
            Err(e) => {
                tracing::warn!(error = %e, "picture meters: no list of ours; the meters are off");
                return;
            }
        }
    }
    let Some(OwnList(own)) = slot.as_ref() else { return };
    own.reset();
    let list = &own.list;
    crate::cardzones::layer(list, false, "layer: picture meters");
    let (there, back) = crate::barriers::bracket(shown, crate::barriers::ACCESS_SHADER_RESOURCE);
    crate::barriers::record_textures(list, &there);
    // (In the layout for shader reads now: no legacy transition of the picture.)
    let recorded = record(lane, &host.device, list, &shown.texture, D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE, frame);
    crate::barriers::record_textures(list, &back);
    crate::cardzones::layer_close(list);
    own.close();
    if recorded {
        sent(lane, host.execute_flight(own));
    } else {
        // (Nothing of ours in it: not sent; the next sample resets it.)
        STATE[lane].lock().unwrap_or_else(|e| e.into_inner()).pending = None;
    }
}

/// Records the sample of `picture` (in `state` now, left in it) into the picture's open `list`.
/// False if nothing was recorded.
fn record(lane: usize, device: &ID3D12Device, list: &ID3D12GraphicsCommandList, picture: &ID3D12Resource, state: D3D12_RESOURCE_STATES, frame: u64) -> bool {
    // SAFETY: a plain query of a live texture.
    let desc = unsafe { picture.GetDesc() };
    let Some((format, encode)) = view_format(&desc) else { return false };
    let (w, h) = (desc.Width as u32, desc.Height);
    if w < WIDTH || h < 16 {
        return false;
    }
    let Some(g) = gpu_ready(lane) else { return false };
    let Ok(mut s) = STATE[lane].lock() else { return false };
    let rows = rows_for(w, h);
    record_into(device, list, g, picture, state, format, encode, (w, h), rows);
    s.pending = Some(Pending { rows, frame, flown: None });
    s.last = Some(Instant::now());
    true
}

/// The dispatch and the copy into read-back memory.
#[allow(clippy::too_many_arguments)]
fn record_into(device: &ID3D12Device, list: &ID3D12GraphicsCommandList, g: &Gpu, picture: &ID3D12Resource, state: D3D12_RESOURCE_STATES, format: DXGI_FORMAT, encode: bool, (w, h): (u32, u32), rows: u32) {
    const READ: D3D12_RESOURCE_STATES = D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE;
    let srv = D3D12_SHADER_RESOURCE_VIEW_DESC {
        Format: format,
        ViewDimension: D3D12_SRV_DIMENSION_TEXTURE2D,
        Shader4ComponentMapping: D3D12_DEFAULT_SHADER_4_COMPONENT_MAPPING,
        Anonymous: D3D12_SHADER_RESOURCE_VIEW_DESC_0 { Texture2D: D3D12_TEX2D_SRV { MipLevels: 1, ..Default::default() } },
    };
    let bytes = u64::from(WIDTH) * u64::from(rows) * 8;
    // SAFETY: an open list; live objects; our heap's one slot, not read by the card now (a
    // sample at most every second, the last one read before this).
    unsafe {
        device.CreateShaderResourceView(picture, Some(&srv), g.heap.GetCPUDescriptorHandleForHeapStart());
        if state != READ {
            list.ResourceBarrier(&[transition(picture, state, READ)]);
        }
        list.SetDescriptorHeaps(&[Some(g.heap.clone())]);
        list.SetComputeRootSignature(&g.root);
        list.SetPipelineState(&g.pso);
        let words = [w, h, WIDTH, rows, u32::from(encode), 0, 0, 0];
        list.SetComputeRoot32BitConstants(0, 8, words.as_ptr().cast(), 0);
        list.SetComputeRootDescriptorTable(1, g.heap.GetGPUDescriptorHandleForHeapStart());
        // (The buffer rests in the common state between lists: promoted to unordered access here.)
        list.SetComputeRootUnorderedAccessView(2, g.out.GetGPUVirtualAddress());
        list.Dispatch(WIDTH.div_ceil(8), rows.div_ceil(8), 1);
        let mut after = vec![transition(&g.out, D3D12_RESOURCE_STATE_UNORDERED_ACCESS, D3D12_RESOURCE_STATE_COPY_SOURCE)];
        if state != READ {
            after.push(transition(picture, READ, state));
        }
        list.ResourceBarrier(&after);
        list.CopyBufferRegion(&g.back, 0, &g.out, 0, bytes);
        list.ResourceBarrier(&[transition(&g.out, D3D12_RESOURCE_STATE_COPY_SOURCE, D3D12_RESOURCE_STATE_COMMON)]);
    }
}

fn transition(resource: &ID3D12Resource, before: D3D12_RESOURCE_STATES, after: D3D12_RESOURCE_STATES) -> D3D12_RESOURCE_BARRIER {
    D3D12_RESOURCE_BARRIER {
        Type: D3D12_RESOURCE_BARRIER_TYPE_TRANSITION,
        Flags: D3D12_RESOURCE_BARRIER_FLAG_NONE,
        Anonymous: D3D12_RESOURCE_BARRIER_0 {
            Transition: std::mem::ManuallyDrop::new(D3D12_RESOURCE_TRANSITION_BARRIER {
                // SAFETY: borrowed for the barrier's recording (no reference taken).
                pResource: unsafe { std::mem::transmute_copy(resource) },
                Subresource: D3D12_RESOURCE_BARRIER_ALL_SUBRESOURCES,
                StateBefore: before,
                StateAfter: after,
            }),
        },
    }
}

/// The submission the sample went in (0: it ran before the call returned).
fn sent(lane: usize, flown: u64) {
    if let Ok(mut s) = STATE[lane].lock()
        && let Some(p) = s.pending.as_mut()
    {
        p.flown = Some(flown);
    }
}

/// A sample read back: the small image (RGB), its fine detail (mean |Laplacian| x 4096 a pixel)
/// and the picture's NaN/Inf texels.
pub(crate) struct Sample {
    pub(crate) w: u32,
    pub(crate) h: u32,
    pub(crate) rgb: Vec<u8>,
    pub(crate) lap: Vec<u16>,
    pub(crate) nan: u64,
    pub(crate) frame: u64,
}

/// Reads a sample the card has run (`finished`: submissions finished so far) and hands it to the
/// meters' thread.
pub(crate) fn poll(finished: u64) {
    if !on() {
        return;
    }
    for lane in 0..lanes() {
        poll_lane(lane, finished);
    }
}

fn poll_lane(lane: usize, finished: u64) {
    let Ok(mut s) = STATE[lane].lock() else { return };
    let Some(p) = s.pending.as_ref() else { return };
    let (rows, frame) = (p.rows, p.frame);
    if p.flown.is_none_or(|flown| flown > finished) {
        return;
    }
    s.pending = None;
    let Some(g) = gpu_ready(lane) else { return };
    // (Only the copy here, on the present's thread; unpacked on the meters' thread.)
    let raw = copy_out(g.map as *const u8, WIDTH, rows, frame);
    drop(s);
    hand(raw);
}

/// The sample in read-back memory at `map`.
/// A sample's words as the card wrote them (two a pixel), copied out of the read-back memory.
struct Raw {
    w: u32,
    h: u32,
    words: Vec<u32>,
    frame: u64,
}

fn copy_out(map: *const u8, w: u32, h: u32, frame: u64) -> Raw {
    let n = (w * h) as usize;
    // SAFETY: the read-back buffer holds `OUT_BYTES` >= n * 8 bytes the card has written.
    let words = unsafe { std::slice::from_raw_parts(map.cast::<u32>(), n * 2) }.to_vec();
    Raw { w, h, words, frame }
}

#[cfg(test)]
fn read(map: *const u8, w: u32, h: u32, frame: u64) -> Sample {
    unpack(&copy_out(map, w, h, frame))
}

fn unpack(raw: &Raw) -> Sample {
    let (w, h, frame) = (raw.w, raw.h, raw.frame);
    let n = (w * h) as usize;
    let mut rgb = Vec::with_capacity(n * 3);
    let mut lap = Vec::with_capacity(n);
    let mut nan = 0u64;
    for p in raw.words.chunks_exact(2) {
        rgb.extend_from_slice(&p[0].to_le_bytes()[..3]);
        lap.push(p[1] as u16);
        nan += u64::from(p[1] >> 16);
    }
    Sample { w, h, rgb, lap, nan, frame }
}

/// The meters of one sample.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Meters {
    pub(crate) dark_pct: f32,
    pub(crate) dark_area_pct: f32,
    /// Left, right, top, bottom in % of the picture.
    pub(crate) dark_box: [f32; 4],
    pub(crate) white_pct: f32,
    pub(crate) white_area_pct: f32,
    pub(crate) white_box: [f32; 4],
    pub(crate) l5: f32,
    pub(crate) l50: f32,
    pub(crate) l95: f32,
    pub(crate) contrast: f32,
    /// By ninth, rows top to bottom, columns left to right: mean |Laplacian| x 1000.
    pub(crate) detail: [f32; 9],
    pub(crate) detail_mean: f32,
    pub(crate) streak: f32,
    pub(crate) streak_tiles: u32,
    pub(crate) nan: u64,
    /// Colour outliers ([`colour_outliers`]): their share, their largest area and its box.
    pub(crate) colour_pct: f32,
    pub(crate) colour_area_pct: f32,
    pub(crate) colour_box: [f32; 4],
}

/// The colour meter's ring (pixels of the small image from the pixel, Chebyshev distance): its
/// chroma's median is the pixel's surroundings.
const COLOUR_RING: usize = 6;
/// A colour outlier's chroma lies this far (Cb, Cr of encoded values, 0-1) from its ring's median,
const COLOUR_FAR: f32 = 0.05;
/// its own chroma is at least this (not grey),
const COLOUR_SAT: f32 = 0.04;
/// and its ring is even: the ring's median distance from its median chroma is below this (a
/// patch on one surface, water or road, not an edge between two: foliage against the sky).
const COLOUR_EVEN: f32 = 0.02;
/// A colour area of this % of the picture or more that appeared or grew by half asks the pixel
/// watch (rb6's beach climb shot: 0.14 %; the other bench shots of rb6 up to 0.19 %).
pub(crate) const COLOUR_ALARM_PCT: f32 = 0.12;
/// Parts of the picture the colour meter leaves out, in fractions (left, top, right, bottom): the
/// title's HUD (the panel top left, the minimap bottom left, the icons bottom right).
const HUD: [[f32; 4]; 3] = [[0.0, 0.0, 0.18, 0.25], [0.0, 0.7, 0.2, 1.0], [0.97, 0.9, 1.0, 1.0]];

/// The colour outliers of a small image (`w` x `h`, 8-bit encoded RGB): a pixel whose chroma
/// lies [`COLOUR_FAR`] or more from the median of an even ring around it (docs/topics/
/// picture-meters.md "The colour meter"): rb6's lime and pale-blue blocks on the sea. The mask.
fn colour_outliers(w: usize, h: usize, rgb: &[u8]) -> Vec<bool> {
    let n = w * h;
    let mut cb = Vec::with_capacity(n);
    let mut cr = Vec::with_capacity(n);
    for p in rgb.chunks_exact(3).take(n) {
        let (r, g, b) = (f32::from(p[0]) / 255.0, f32::from(p[1]) / 255.0, f32::from(p[2]) / 255.0);
        let y = 0.2126 * r + 0.7152 * g + 0.0722 * b;
        cb.push((b - y) / 1.8556);
        cr.push((r - y) / 1.5748);
    }
    let r = COLOUR_RING as isize;
    let mut ring: Vec<(isize, isize)> = Vec::new();
    for d in -r..=r {
        for o in [(-r, d), (r, d), (d, -r), (d, r)] {
            if !ring.contains(&o) {
                ring.push(o);
            }
        }
    }
    let mut out = vec![false; n];
    let (mut rb, mut rr) = (Vec::with_capacity(ring.len()), Vec::with_capacity(ring.len()));
    let mut sorted = Vec::with_capacity(ring.len());
    // (The median of an even count: the mean of the middle two, as the calibration's.)
    let mut mid = |v: &[f32]| {
        sorted.clear();
        sorted.extend_from_slice(v);
        let k = sorted.len() / 2;
        let (below, at, _) = sorted.select_nth_unstable_by(k, f32::total_cmp);
        let at = *at;
        if v.len().is_multiple_of(2) { (below.iter().copied().fold(f32::MIN, f32::max) + at) / 2.0 } else { at }
    };
    for y in 0..h {
        for x in 0..w {
            let i = y * w + x;
            let (fx, fy) = (x as f32 / w as f32, y as f32 / h as f32);
            if HUD.iter().any(|b| fx >= b[0] && fx < b[2] && fy >= b[1] && fy < b[3]) || cb[i].hypot(cr[i]) <= COLOUR_SAT {
                continue;
            }
            rb.clear();
            rr.clear();
            for &(dy, dx) in &ring {
                // (The picture's edge repeated, as the calibration's padding did.)
                let yy = (y as isize + dy).clamp(0, h as isize - 1) as usize;
                let xx = (x as isize + dx).clamp(0, w as isize - 1) as usize;
                rb.push(cb[yy * w + xx]);
                rr.push(cr[yy * w + xx]);
            }
            let (mb, mr) = (mid(&rb), mid(&rr));
            if (cb[i] - mb).hypot(cr[i] - mr) <= COLOUR_FAR {
                continue;
            }
            let spread: Vec<f32> = rb.iter().zip(&rr).map(|(b, r)| (b - mb).hypot(r - mr)).collect();
            out[i] = mid(&spread) < COLOUR_EVEN;
        }
    }
    out
}

fn luma(p: &[u8]) -> f32 {
    0.2126 * f32::from(p[0]) + 0.7152 * f32::from(p[1]) + 0.0722 * f32::from(p[2])
}

/// The largest 4-connected area of `mask` (`w` wide): its pixels and box (left, right, top, bottom
/// pixels, inclusive).
fn largest_area(mask: &[bool], w: usize) -> (usize, [usize; 4]) {
    let h = mask.len() / w.max(1);
    let mut seen = vec![false; mask.len()];
    let mut best = (0, [0; 4]);
    let mut stack = Vec::new();
    for start in 0..mask.len() {
        if !mask[start] || seen[start] {
            continue;
        }
        seen[start] = true;
        stack.push(start);
        let (mut n, mut b) = (0, [w, 0, h, 0]);
        while let Some(i) = stack.pop() {
            n += 1;
            let (x, y) = (i % w, i / w);
            b = [b[0].min(x), b[1].max(x), b[2].min(y), b[3].max(y)];
            let mut push = |j: usize| {
                if mask[j] && !seen[j] {
                    seen[j] = true;
                    stack.push(j);
                }
            };
            if x > 0 {
                push(i - 1);
            }
            if x + 1 < w {
                push(i + 1);
            }
            if y > 0 {
                push(i - w);
            }
            if y + 1 < h {
                push(i + w);
            }
        }
        if n > best.0 {
            best = (n, b);
        }
    }
    best
}

/// Columns and rows of the streak meter's tiles.
const STREAK_TILES: (usize, usize) = (8, 4);
/// A tile has texture when its mean squared gradient (luma 0-255, per pixel) is at least this.
const TEXTURED: f32 = 16.0;

/// The meters of a small image `rgb` (`w` x `h`, 8-bit RGB), its fine detail `lap` (mean
/// |Laplacian| x 4096 a pixel) and the picture's NaN/Inf texels `nan`.
pub(crate) fn measure(w: usize, h: usize, rgb: &[u8], lap: &[u16], nan: u64) -> Meters {
    let n = w * h;
    if n == 0 || rgb.len() < n * 3 {
        return Meters::default();
    }
    let l: Vec<f32> = rgb.chunks_exact(3).take(n).map(luma).collect();
    let pct = |k: usize| 100.0 * k as f32 / n as f32;
    let box_pct = |b: [usize; 4]| [100.0 * b[0] as f32 / w as f32, 100.0 * (b[1] + 1) as f32 / w as f32, 100.0 * b[2] as f32 / h as f32, 100.0 * (b[3] + 1) as f32 / h as f32];
    let dark: Vec<bool> = l.iter().map(|&v| v <= f32::from(DARK)).collect();
    let white: Vec<bool> = rgb.chunks_exact(3).take(n).map(|p| p.iter().all(|&c| c >= WHITE)).collect();
    let (dark_n, white_n) = (dark.iter().filter(|&&d| d).count(), white.iter().filter(|&&d| d).count());
    let (dark_area, dark_box) = largest_area(&dark, w);
    let (white_area, white_box) = largest_area(&white, w);
    let mut sorted = l.clone();
    sorted.sort_by(f32::total_cmp);
    let rank = |p: f32| sorted[((p * (n - 1) as f32).round() as usize).min(n - 1)];
    // Local contrast: 8x8 tiles' standard deviation, averaged.
    let (mut contrast, mut tiles) = (0.0f64, 0u32);
    for ty in (0..h).step_by(8) {
        for tx in (0..w).step_by(8) {
            let (mut s, mut s2, mut k) = (0.0f64, 0.0f64, 0.0f64);
            for y in ty..(ty + 8).min(h) {
                for x in tx..(tx + 8).min(w) {
                    let v = f64::from(l[y * w + x]);
                    s += v;
                    s2 += v * v;
                    k += 1.0;
                }
            }
            if k > 1.0 {
                contrast += ((s2 / k - (s / k).powi(2)).max(0.0)).sqrt();
                tiles += 1;
            }
        }
    }
    let contrast = if tiles > 0 { (contrast / f64::from(tiles)) as f32 } else { 0.0 };
    // Detail by ninth.
    let mut detail = [0.0f32; 9];
    let mut counts = [0u32; 9];
    let mut all = 0.0f64;
    for y in 0..h {
        for x in 0..w {
            let v = f32::from(lap.get(y * w + x).copied().unwrap_or(0)) / 4096.0 * 1000.0;
            let k = (y * 3 / h) * 3 + x * 3 / w;
            detail[k] += v;
            counts[k] += 1;
            all += f64::from(v);
        }
    }
    for (d, c) in detail.iter_mut().zip(counts) {
        *d /= c.max(1) as f32;
    }
    // Streaks: the structure tensor of each tile's luma gradients.
    let (cols, rows) = STREAK_TILES;
    let (mut streak, mut streak_tiles) = (0.0f32, 0u32);
    for r in 0..rows {
        for c in 0..cols {
            let (x0, x1) = ((c * w / cols).max(1), ((c + 1) * w / cols).min(w - 1));
            let (y0, y1) = ((r * h / rows).max(1), ((r + 1) * h / rows).min(h - 1));
            let (mut jxx, mut jyy, mut jxy, mut k) = (0.0f64, 0.0f64, 0.0f64, 0.0f64);
            for y in y0..y1 {
                for x in x0..x1 {
                    let gx = f64::from(l[y * w + x + 1] - l[y * w + x - 1]) / 2.0;
                    let gy = f64::from(l[(y + 1) * w + x] - l[(y - 1) * w + x]) / 2.0;
                    jxx += gx * gx;
                    jyy += gy * gy;
                    jxy += gx * gy;
                    k += 1.0;
                }
            }
            let energy = jxx + jyy;
            if k == 0.0 || energy / k < f64::from(TEXTURED) {
                continue;
            }
            let a = (((jxx - jyy).powi(2) + 4.0 * jxy * jxy).sqrt() / energy) as f32;
            streak = streak.max(a);
            if a >= 0.9 {
                streak_tiles += 1;
            }
        }
    }
    let colour = colour_outliers(w, h, rgb);
    let colour_n = colour.iter().filter(|&&c| c).count();
    let (colour_area, colour_box) = largest_area(&colour, w);
    Meters {
        colour_pct: pct(colour_n),
        colour_area_pct: pct(colour_area),
        colour_box: if colour_area > 0 { box_pct(colour_box) } else { [0.0; 4] },
        dark_pct: pct(dark_n),
        dark_area_pct: pct(dark_area),
        dark_box: if dark_area > 0 { box_pct(dark_box) } else { [0.0; 4] },
        white_pct: pct(white_n),
        white_area_pct: pct(white_area),
        white_box: if white_area > 0 { box_pct(white_box) } else { [0.0; 4] },
        l5: rank(0.05),
        l50: rank(0.5),
        l95: rank(0.95),
        contrast,
        detail,
        detail_mean: (all / n as f64) as f32,
        streak,
        streak_tiles,
        nan,
    }
}

// ---- the meters' thread ----

fn hand(sample: Raw) {
    static TX: OnceLock<Option<Mutex<std::sync::mpsc::Sender<Raw>>>> = OnceLock::new();
    let tx = TX.get_or_init(|| {
        let (tx, rx) = std::sync::mpsc::channel::<Raw>();
        std::thread::Builder::new().name("picture meters".into()).spawn(move || serve(&rx)).ok()?;
        Some(Mutex::new(tx))
    });
    if let Some(tx) = tx {
        let _ = tx.lock().unwrap_or_else(|e| e.into_inner()).send(sample);
    }
}

/// The window's samples.
#[derive(Default)]
struct Window {
    began: Option<Instant>,
    samples: Vec<(u64, Meters)>,
    /// The CPU's time measuring them (µs).
    measure_us: u64,
}

fn serve(rx: &std::sync::mpsc::Receiver<Raw>) {
    let mut window = Window::default();
    let mut before: Option<Meters> = None;
    let mut saver = Saver::new();
    let started = Instant::now();
    while let Ok(raw) = rx.recv() {
        let began = Instant::now();
        let s = unpack(&raw);
        let m = measure(s.w as usize, s.h as usize, &s.rgb, &s.lap, s.nan);
        window.measure_us += began.elapsed().as_micros() as u64;
        // (Core 3 has no pixel watch yet: the alarm is logged with its box.)
        if let Some((kind, b)) = alarm(before.as_ref(), &m) {
            tracing::info!(
                "picture meters: alarm: a {kind} appeared or grew in frame {}, box {:.1}-{:.1},{:.1}-{:.1} (% of the picture)",
                s.frame,
                b[0],
                b[1],
                b[2],
                b[3]
            );
        }
        if every_frame() {
            saver.black(&s, &m);
        } else {
            saver.maybe(&s, started.elapsed().as_secs());
        }
        window.began.get_or_insert_with(Instant::now);
        window.samples.push((s.frame, m.clone()));
        before = Some(m);
        if window.began.is_some_and(|b| b.elapsed() >= Duration::from_secs(5)) {
            tracing::info!("{}", line(&window));
            if every_frame() {
                let (first, last) = window.samples.iter().fold((u64::MAX, 0), |(a, b), s| (a.min(s.0), b.max(s.0)));
                tracing::info!(
                    "picture meters: every frame (VICTORY_METERS_FRAMES): frames {first}-{last}, {} measured, {} not since the start",
                    window.samples.len(),
                    MISSED.load(std::sync::atomic::Ordering::Relaxed)
                );
            }
            window = Window::default();
        }
    }
}

/// A dark or white area that appeared or grew past [`ALARM_PCT`]: which, and its box.
pub(crate) fn alarm(before: Option<&Meters>, now: &Meters) -> Option<(&'static str, [f32; 4])> {
    let grew = |was: Option<f32>, is: f32| is >= ALARM_PCT && was.is_none_or(|w| is >= w * 1.5);
    if grew(before.map(|b| b.dark_area_pct), now.dark_area_pct) {
        return Some(("dark area", now.dark_box));
    }
    if grew(before.map(|b| b.white_area_pct), now.white_area_pct) {
        return Some(("white area", now.white_box));
    }
    // (The colour area's own floor: rb6's sea blocks were 0.14 % of the small image.)
    if now.colour_area_pct >= COLOUR_ALARM_PCT && before.is_none_or(|b| now.colour_area_pct >= b.colour_area_pct * 1.5) {
        return Some(("colour area", now.colour_box));
    }
    None
}

fn median(mut v: Vec<f32>) -> f32 {
    if v.is_empty() {
        return 0.0;
    }
    v.sort_by(f32::total_cmp);
    v[v.len() / 2]
}

/// The window's line: medians, then the worst sample's dark and white areas with their boxes.
fn line(w: &Window) -> String {
    let ms: Vec<&Meters> = w.samples.iter().map(|(_, m)| m).collect();
    let med = |f: &dyn Fn(&Meters) -> f32| median(ms.iter().map(|m| f(m)).collect());
    let worst_dark = ms.iter().max_by(|a, b| a.dark_area_pct.total_cmp(&b.dark_area_pct));
    let worst_white = ms.iter().max_by(|a, b| a.white_area_pct.total_cmp(&b.white_area_pct));
    let worst_colour = ms.iter().max_by(|a, b| a.colour_area_pct.total_cmp(&b.colour_area_pct));
    let bx = |b: [f32; 4]| format!("{:.0}-{:.0},{:.0}-{:.0}", b[0], b[1], b[2], b[3]);
    let detail: Vec<String> = (0..9).map(|k| format!("{:.1}", med(&|m| m.detail[k]))).collect();
    let frames = w.samples.first().map_or(0, |s| s.0);
    format!(
        "picture meters (C2METER, VICTORY_METERS; 5 s from frame {frames}): samples={} mt_dark_pct={:.2} mt_dark_area_pct={:.2} \
         mt_dark_area_max={:.2} dark_box_worst={} mt_white_pct={:.2} mt_white_area_pct={:.2} mt_white_area_max={:.2} white_box_worst={} \
         mt_l5={:.1} mt_l50={:.1} mt_l95={:.1} mt_contrast={:.2} mt_detail_mean={:.1} detail_ninths={} mt_detail_top={:.1} \
         mt_detail_mid={:.1} mt_detail_low={:.1} mt_streak={:.2} mt_streak_max={:.2} mt_streak_tiles={:.0} mt_nan={} mt_measure_us={} \
         mt_colour_pct={:.2} mt_colour_area_pct={:.2} mt_colour_area_max={:.2} colour_box_worst={}",
        ms.len(),
        med(&|m| m.dark_pct),
        med(&|m| m.dark_area_pct),
        worst_dark.map_or(0.0, |m| m.dark_area_pct),
        worst_dark.map_or_else(|| "-".to_owned(), |m| bx(m.dark_box)),
        med(&|m| m.white_pct),
        med(&|m| m.white_area_pct),
        worst_white.map_or(0.0, |m| m.white_area_pct),
        worst_white.map_or_else(|| "-".to_owned(), |m| bx(m.white_box)),
        med(&|m| m.l5),
        med(&|m| m.l50),
        med(&|m| m.l95),
        med(&|m| m.contrast),
        med(&|m| m.detail_mean),
        detail.join("/"),
        med(&|m| (m.detail[0] + m.detail[1] + m.detail[2]) / 3.0),
        med(&|m| (m.detail[3] + m.detail[4] + m.detail[5]) / 3.0),
        med(&|m| (m.detail[6] + m.detail[7] + m.detail[8]) / 3.0),
        med(&|m| m.streak),
        ms.iter().map(|m| m.streak).fold(0.0f32, f32::max),
        med(&|m| m.streak_tiles as f32),
        ms.iter().map(|m| m.nan).sum::<u64>(),
        w.measure_us / ms.len().max(1) as u64,
        med(&|m| m.colour_pct),
        med(&|m| m.colour_area_pct),
        worst_colour.map_or(0.0, |m| m.colour_area_pct),
        worst_colour.filter(|m| m.colour_area_pct > 0.0).map_or_else(|| "-".to_owned(), |m| bx(m.colour_box)),
    )
}

// ---- saved images (VICTORY_METERS_SAVE) ----

struct Saver {
    every: u64,
    dir: Option<std::path::PathBuf>,
    next: u64,
    bytes: u64,
    full_told: bool,
}

impl Saver {
    fn new() -> Saver {
        let every = std::env::var("VICTORY_METERS_SAVE").ok().and_then(|v| v.trim().parse::<u64>().ok()).unwrap_or(0);
        let dir = (every > 0).then(|| {
            std::env::var_os("VICTORY_METERS_DIR").filter(|d| !d.is_empty()).map_or_else(
                || {
                    let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
                    let data = std::env::var_os("LARP_DATA_DIR").map_or_else(|| std::path::PathBuf::from("."), std::path::PathBuf::from);
                    data.join("meters").join(format!("run-{secs}"))
                },
                std::path::PathBuf::from,
            )
        });
        if let Some(d) = &dir {
            match std::fs::create_dir_all(d) {
                Ok(()) => tracing::info!(dir = %d.display(), every, "picture meters: the small images are saved (VICTORY_METERS_SAVE), 30 MB at most"),
                Err(e) => tracing::warn!(dir = %d.display(), error = %e, "picture meters: no folder for the small images"),
            }
        }
        Saver { every, dir, next: 0, bytes: 0, full_told: false }
    }

    /// C3FPV ([`every_frame`]): a line for each frame whose luma's middle is near black, and its small
    /// image where `VICTORY_METERS_SAVE` and its folder are set.
    fn black(&mut self, s: &Sample, m: &Meters) {
        if m.l50 > f32::from(DARK) {
            return;
        }
        tracing::info!(
            "picture meters: frame {} is near black: luma 5/50/95 % {:.1} {:.1} {:.1} of 255, dark {:.1} %, NaN {}",
            s.frame,
            m.l5,
            m.l50,
            m.l95,
            m.dark_pct,
            m.nan
        );
        let Some(dir) = &self.dir else { return };
        if self.bytes >= SAVE_BUDGET {
            return;
        }
        let rgb = png(s.w, s.h, &s.rgb, 2, 8);
        self.bytes += rgb.len() as u64;
        if let Err(e) = std::fs::write(dir.join(format!("black-f{}.png", s.frame)), rgb) {
            tracing::warn!(error = %e, frame = s.frame, "picture meters: a small image not saved");
        }
    }

    fn maybe(&mut self, s: &Sample, secs: u64) {
        let Some(dir) = &self.dir else { return };
        if secs < self.next {
            return;
        }
        self.next = secs + self.every;
        if self.bytes >= SAVE_BUDGET {
            if !std::mem::replace(&mut self.full_told, true) {
                tracing::info!("picture meters: 30 MB of small images saved: no more this run");
            }
            return;
        }
        let rgb = png(s.w, s.h, &s.rgb, 2, 8);
        let lap: Vec<u8> = s.lap.iter().flat_map(|v| v.to_be_bytes()).collect();
        let lap = png(s.w, s.h, &lap, 0, 16);
        for (name, bytes) in [(format!("meters-{secs:05}s-f{}.png", s.frame), rgb), (format!("meters-{secs:05}s-f{}-detail.png", s.frame), lap)] {
            self.bytes += bytes.len() as u64;
            if let Err(e) = std::fs::write(dir.join(&name), bytes) {
                tracing::warn!(error = %e, name, "picture meters: a small image not saved");
            }
        }
    }
}

/// A PNG of `w` x `h` pixels of colour type `kind` (2 RGB, 0 grey) and `depth` bits a channel;
/// `data` its rows (big-endian for 16 bits).
pub(crate) fn png(w: u32, h: u32, data: &[u8], kind: u8, depth: u8) -> Vec<u8> {
    let channels = if kind == 2 { 3 } else { 1 };
    let row = w as usize * channels * usize::from(depth / 8);
    let mut raw = Vec::with_capacity((row + 1) * h as usize);
    for line in data.chunks_exact(row.max(1)).take(h as usize) {
        raw.push(0);
        raw.extend_from_slice(line);
    }
    let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
    let mut header = Vec::new();
    header.extend(w.to_be_bytes());
    header.extend(h.to_be_bytes());
    header.extend([depth, kind, 0, 0, 0]);
    chunk(&mut out, b"IHDR", &header);
    let mut compressed = vec![0u8; zlib_rs::compress_bound(raw.len())];
    let (idat, _) = zlib_rs::compress_slice(&mut compressed, &raw, zlib_rs::DeflateConfig::new(6));
    chunk(&mut out, b"IDAT", idat);
    chunk(&mut out, b"IEND", &[]);
    out
}

fn chunk(png: &mut Vec<u8>, kind: &[u8; 4], data: &[u8]) {
    png.extend((data.len() as u32).to_be_bytes());
    let start = png.len();
    png.extend(kind);
    png.extend(data);
    let mut crc = !0u32;
    for &b in &png[start..] {
        crc ^= u32::from(b);
        for _ in 0..8 {
            crc = (crc >> 1) ^ (0xedb8_8320 & (crc & 1).wrapping_neg());
        }
    }
    png.extend((!crc).to_be_bytes());
}

#[cfg(test)]
mod tests {
    use super::*;

    fn image(w: usize, h: usize, f: impl Fn(usize, usize) -> u8) -> Vec<u8> {
        let mut v = Vec::with_capacity(w * h * 3);
        for y in 0..h {
            for x in 0..w {
                let c = f(x, y);
                v.extend([c, c, c]);
            }
        }
        v
    }

    /// The left half black, the right half mid grey: dark share 50 %, one area, its box the left
    /// half; nothing white; the median between.
    #[test]
    fn half_black_is_half_dark_with_its_box() {
        let (w, h) = (344, 144);
        let rgb = image(w, h, |x, _| if x < w / 2 { 0 } else { 128 });
        let m = measure(w, h, &rgb, &vec![0; w * h], 0);
        assert!((m.dark_pct - 50.0).abs() < 0.01, "{m:?}");
        assert!((m.dark_area_pct - 50.0).abs() < 0.01, "{m:?}");
        assert_eq!(m.dark_box, [0.0, 50.0, 0.0, 100.0], "{m:?}");
        assert_eq!((m.white_pct, m.white_area_pct), (0.0, 0.0));
        assert!(m.l5 < 1.0 && m.l95 > 127.0, "{m:?}");
    }

    /// Two dark squares: the area is the larger one's, its box that square's.
    #[test]
    fn the_largest_dark_area_is_one_connected_piece() {
        let (w, h) = (100, 50);
        let rgb = image(w, h, |x, y| if (10..20).contains(&x) && (10..20).contains(&y) || (50..80).contains(&x) && (5..35).contains(&y) { 3 } else { 200 });
        let m = measure(w, h, &rgb, &vec![0; w * h], 0);
        assert!((m.dark_pct - 100.0 * 1000.0 / 5000.0).abs() < 0.01, "{m:?}");
        assert!((m.dark_area_pct - 100.0 * 900.0 / 5000.0).abs() < 0.01, "{m:?}");
        assert_eq!(m.dark_box, [50.0, 80.0, 10.0, 70.0], "{m:?}");
    }

    /// Vertical stripes: every textured tile's gradients point one way (streak ~1); a checker
    /// board's do not (streak low); flat grey: no texture, no streak, no detail.
    #[test]
    fn stripes_streak_and_flat_grey_has_no_detail() {
        let (w, h) = (344, 144);
        let stripes = measure(w, h, &image(w, h, |x, _| if x / 3 % 2 == 0 { 40 } else { 200 }), &vec![0; w * h], 0);
        assert!(stripes.streak > 0.95 && stripes.streak_tiles == 32, "{stripes:?}");
        let checker = measure(w, h, &image(w, h, |x, y| if (x / 3 + y / 3) % 2 == 0 { 40 } else { 200 }), &vec![0; w * h], 0);
        assert!(checker.streak < 0.5, "{checker:?}");
        let grey = measure(w, h, &image(w, h, |_, _| 128), &vec![0; w * h], 0);
        assert_eq!((grey.streak, grey.streak_tiles, grey.detail_mean, grey.contrast), (0.0, 0, 0.0, 0.0), "{grey:?}");
        assert_eq!(grey.detail, [0.0; 9]);
    }

    /// Detail by ninth follows the full-resolution detail the card gave each pixel.
    #[test]
    fn detail_goes_by_ninths() {
        let (w, h) = (90, 30);
        let lap: Vec<u16> = (0..w * h).map(|i| if i % w >= 60 && i / w < 10 { 4096 } else { 0 }).collect();
        let m = measure(w, h, &image(w, h, |_, _| 100), &lap, 0);
        assert_eq!(m.detail[2], 1000.0, "{m:?}");
        assert_eq!(m.detail.iter().filter(|&&d| d == 0.0).count(), 8, "{m:?}");
    }

    /// An area that appears past 2 % asks for a watch; one that stays does not.
    #[test]
    fn an_area_that_appears_or_grows_alarms() {
        let mut a = Meters { dark_area_pct: 5.0, dark_box: [1.0, 2.0, 3.0, 4.0], ..Meters::default() };
        assert_eq!(alarm(None, &a), Some(("dark area", [1.0, 2.0, 3.0, 4.0])));
        assert_eq!(alarm(Some(&a.clone()), &a), None);
        let before = a.clone();
        a.dark_area_pct = 8.0;
        assert!(alarm(Some(&before), &a).is_some());
        let w = Meters { white_area_pct: 3.0, ..Meters::default() };
        assert_eq!(alarm(None, &w).map(|a| a.0), Some("white area"));
        let c = Meters { colour_area_pct: 0.2, colour_box: [5.0, 6.0, 7.0, 8.0], ..Meters::default() };
        assert_eq!(alarm(None, &c), Some(("colour area", [5.0, 6.0, 7.0, 8.0])));
        assert_eq!(alarm(Some(&c.clone()), &c), None);
        // (A dark area goes first.)
        let both = Meters { dark_area_pct: 5.0, ..c };
        assert_eq!(alarm(None, &both).map(|a| a.0), Some("dark area"));
    }

    /// rb6's sea blocks, drawn: a lime block on a blue-grey sea is a colour area of its own size
    /// and box; the plain sea, and a sea beside a green field (an edge, not a patch), are none.
    #[test]
    fn a_colour_block_on_an_even_surface_is_a_colour_area() {
        let (w, h) = (344, 144);
        let sea = [110u8, 130, 150];
        let lime = [150u8, 200, 90];
        let field = [70u8, 120, 40];
        let paint = |f: &dyn Fn(usize, usize) -> [u8; 3]| -> Vec<u8> { (0..w * h).flat_map(|i| f(i % w, i / w)).collect() };
        let block = paint(&|x, y| if (200..210).contains(&x) && (100..105).contains(&y) { lime } else { sea });
        let m = measure(w, h, &block, &vec![0; w * h], 0);
        let one = 100.0 / (w * h) as f32;
        assert!((m.colour_area_pct - 50.0 * one).abs() < one / 2.0, "{m:?}");
        assert!((m.colour_pct - 50.0 * one).abs() < one / 2.0, "{m:?}");
        assert_eq!(m.colour_box.map(|v| (v * 10.0).round() / 10.0), [58.1, 61.0, 69.4, 72.9], "{m:?}");
        let plain = measure(w, h, &paint(&|_, _| sea), &vec![0; w * h], 0);
        assert_eq!((plain.colour_pct, plain.colour_area_pct), (0.0, 0.0), "{plain:?}");
        let edge = measure(w, h, &paint(&|x, _| if x < w / 2 { sea } else { field }), &vec![0; w * h], 0);
        assert_eq!(edge.colour_pct, 0.0, "{edge:?}");
    }

    /// On the card: a 3440x1440 picture, its left half black and its right half white, through
    /// our dispatch and read back; the meters say so, and what one sample costs: the CPU's
    /// recording, the card's time (timestamps), the CPU's measure on our thread.
    ///
    /// larp has no test device of its own and `crate::host::host()` starts the whole layer (the
    /// driver profile, PIX, Streamline's hooks), so the test makes a device on the default
    /// adapter (the card) and a queue of its own. A machine without one fails the test.
    #[test]
    fn meters_on_the_card_and_their_cost() {
        let device: ID3D12Device = {
            let mut d: Option<ID3D12Device> = None;
            // SAFETY: plain creation on the default adapter.
            unsafe { windows::Win32::Graphics::Direct3D12::D3D12CreateDevice(None, windows::Win32::Graphics::Direct3D::D3D_FEATURE_LEVEL_12_0, &mut d) }
                .expect("a D3D12 device on the card");
            d.unwrap()
        };
        let device = &device;
        // SAFETY: plain creation.
        let queue: ID3D12CommandQueue = unsafe {
            device.CreateCommandQueue(&D3D12_COMMAND_QUEUE_DESC { Type: D3D12_COMMAND_LIST_TYPE_DIRECT, ..Default::default() })
        }
        .unwrap();
        let (w, h) = (3440u32, 1440u32);
        // SAFETY: plain creations and recordings of our own objects, waited for.
        unsafe {
            let tex_desc = D3D12_RESOURCE_DESC {
                Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE2D,
                Width: u64::from(w),
                Height: h,
                DepthOrArraySize: 1,
                MipLevels: 1,
                Format: DXGI_FORMAT_R10G10B10A2_UNORM,
                SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                Flags: D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET,
                ..Default::default()
            };
            let heap = D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_DEFAULT, ..Default::default() };
            let mut picture: Option<ID3D12Resource> = None;
            device.CreateCommittedResource(&heap, D3D12_HEAP_FLAG_NONE, &tex_desc, D3D12_RESOURCE_STATE_RENDER_TARGET, None, &mut picture).unwrap();
            let picture = picture.unwrap();
            let rtvs: ID3D12DescriptorHeap = device.CreateDescriptorHeap(&D3D12_DESCRIPTOR_HEAP_DESC { Type: D3D12_DESCRIPTOR_HEAP_TYPE_RTV, NumDescriptors: 1, ..Default::default() }).unwrap();
            let rtv = rtvs.GetCPUDescriptorHandleForHeapStart();
            device.CreateRenderTargetView(&picture, None, rtv);
            let alloc: ID3D12CommandAllocator = device.CreateCommandAllocator(D3D12_COMMAND_LIST_TYPE_DIRECT).unwrap();
            let list: ID3D12GraphicsCommandList = device.CreateCommandList(0, D3D12_COMMAND_LIST_TYPE_DIRECT, &alloc, None).unwrap();
            let queries: ID3D12QueryHeap = {
                let mut q: Option<ID3D12QueryHeap> = None;
                device.CreateQueryHeap(&D3D12_QUERY_HEAP_DESC { Type: D3D12_QUERY_HEAP_TYPE_TIMESTAMP, Count: 2, NodeMask: 0 }, &mut q).unwrap();
                q.unwrap()
            };
            let stamps: ID3D12Resource = {
                let heap = D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_READBACK, ..Default::default() };
                let desc = D3D12_RESOURCE_DESC {
                    Dimension: D3D12_RESOURCE_DIMENSION_BUFFER,
                    Width: 16,
                    Height: 1,
                    DepthOrArraySize: 1,
                    MipLevels: 1,
                    SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                    Layout: D3D12_TEXTURE_LAYOUT_ROW_MAJOR,
                    ..Default::default()
                };
                let mut made: Option<ID3D12Resource> = None;
                device.CreateCommittedResource(&heap, D3D12_HEAP_FLAG_NONE, &desc, D3D12_RESOURCE_STATE_COPY_DEST, None, &mut made).unwrap();
                made.unwrap()
            };
            list.ClearRenderTargetView(rtv, &[1.0, 1.0, 1.0, 1.0], None);
            list.ClearRenderTargetView(rtv, &[0.0, 0.0, 0.0, 1.0], Some(&[windows::Win32::Foundation::RECT { left: 0, top: 0, right: (w / 2) as i32, bottom: h as i32 }]));
            list.EndQuery(&queries, D3D12_QUERY_TYPE_TIMESTAMP, 0);
            // (Its objects made first, once a run: the recording's own cost timed.)
            let made = Instant::now();
            assert!(gpu(device, 0).is_some(), "the meters' objects");
            let make_ms = made.elapsed().as_secs_f64() * 1000.0;
            let began = Instant::now();
            assert!(record(0, device, &list, &picture, D3D12_RESOURCE_STATE_RENDER_TARGET, 1), "the sample is recorded");
            let cpu_record = began.elapsed();
            list.EndQuery(&queries, D3D12_QUERY_TYPE_TIMESTAMP, 1);
            // (The recording's cost once warm: the median of 20 more, after the timed one.)
            let mut again: Vec<f64> = (0..20)
                .map(|_| {
                    let began = Instant::now();
                    record(0, device, &list, &picture, D3D12_RESOURCE_STATE_RENDER_TARGET, 1);
                    began.elapsed().as_secs_f64() * 1000.0
                })
                .collect();
            again.sort_by(f64::total_cmp);
            let warm_ms = again[again.len() / 2];
            list.ResolveQueryData(&queries, D3D12_QUERY_TYPE_TIMESTAMP, 0, 2, &stamps, 0);
            list.Close().unwrap();
            let fence: ID3D12Fence = device.CreateFence(0, D3D12_FENCE_FLAG_NONE).unwrap();
            queue.ExecuteCommandLists(&[Some(windows::core::Interface::cast(&list).unwrap())]);
            queue.Signal(&fence, 1).unwrap();
            let start = Instant::now();
            while fence.GetCompletedValue() < 1 {
                assert!(start.elapsed().as_secs() < 20, "the card did not finish");
                std::thread::yield_now();
            }
            let freq = queue.GetTimestampFrequency().unwrap();
            let mut at = std::ptr::null_mut();
            stamps.Map(0, None, Some(&mut at)).unwrap();
            let t = std::slice::from_raw_parts(at.cast::<u64>(), 2);
            let card_ms = (t[1] - t[0]) as f64 * 1000.0 / freq as f64;
            let g = gpu(device, 0).unwrap();
            let rows = rows_for(w, h);
            assert_eq!(rows, 144);
            // (The copy out of read-back memory is on the present's thread, `poll`: timed, the median of 5.)
            let mut reads: Vec<f64> = (0..5)
                .map(|_| {
                    let began = Instant::now();
                    let s = copy_out(g.map as *const u8, WIDTH, rows, 1);
                    std::hint::black_box(&s);
                    began.elapsed().as_secs_f64() * 1000.0
                })
                .collect();
            reads.sort_by(f64::total_cmp);
            let read_ms = reads[reads.len() / 2];
            let s = read(g.map as *const u8, WIDTH, rows, 1);
            STATE[0].lock().unwrap().pending = None;
            let began = Instant::now();
            let m = measure(s.w as usize, s.h as usize, &s.rgb, &s.lap, s.nan);
            let cpu_measure = began.elapsed();
            eprintln!(
                "picture meters' cost a sample: objects made once {make_ms:.1} ms; the CPU's recording {:.3} ms (warm, median of 20: {warm_ms:.3} ms), \
                 the copy out of read-back memory (present's thread, median of 5) {read_ms:.3} ms, the card {card_ms:.3} ms, the measure on our thread {:.3} ms; {m:?}",
                cpu_record.as_secs_f64() * 1000.0,
                cpu_measure.as_secs_f64() * 1000.0
            );
            assert!((m.dark_pct - 50.0).abs() < 0.5, "{m:?}");
            assert!((m.white_pct - 50.0).abs() < 0.5, "{m:?}");
            assert_eq!(m.dark_box, [0.0, 50.0, 0.0, 100.0], "{m:?}");
            assert_eq!(m.nan, 0);
            // The edge between the halves is the one detail: the middle column's ninths.
            assert!(m.detail[1] > 0.0 && m.detail[0] == 0.0 && m.detail[2] == 0.0, "{m:?}");
            assert!(card_ms < 0.2, "the card's time a sample: {card_ms} ms");
        }
    }
}
