//! C3LIVE: the title's own pictures handed out while it runs (docs/topics/live.md "The picture").
//!
//! At each present the title's picture, and the interface it gives as a plane of its own, are made smaller by a compute
//! pass of ours into a list of its own, sent as a flight like the picture meters' ([`crate::meters`]). A thread of ours
//! waits for the card and hands the bytes to the [`Sink`] at once. Two kinds: the feed, each n-th present whole and small;
//! and a still, one part of one present, up to pixel for pixel. Nothing is made and no present is looked at until
//! [`start`]. What frame generation puts between two presents is not in it: these are the title's pictures alone.

use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
use std::sync::mpsc::{Receiver, SyncSender};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::Common::*;

/// The feed's largest picture, and a still's.
pub const FEED_MOST: [u32; 2] = [1280, 720];
pub const STILL_MOST: [u32; 2] = [3840, 2160];
/// Feed pictures on the card at once; one lane more is the stills'.
const LANES: usize = 6;

#[path = "livefilm.rs"]
pub mod film;

/// A present of the title's, as it is made.
#[derive(Clone, Copy, Debug)]
pub struct Shown {
    pub number: u64,
    /// [`now_us`] then.
    pub at_us: u64,
    pub picture: [u32; 2],
    /// Pipelines being made (above 0: draws may be missing from the picture), and the title's draws since the start.
    pub making: u64,
    pub drawn: u64,
}

/// A picture read back.
#[derive(Debug)]
pub struct Frame {
    /// The present it is of ([`Shown::number`]), and when that was made.
    pub number: u64,
    pub at_us: u64,
    /// When it lay in our memory.
    pub read_us: u64,
    /// The still asked for; 0: the feed's.
    pub still: u64,
    pub size: [u32; 2],
    /// The whole picture's size, and the part of it this shows: x, y, width, height.
    pub picture: [u32; 2],
    pub part: [u32; 4],
    /// RGBA, 8 bits each, rows without a gap.
    pub pixels: Vec<u8>,
}

/// Who takes the pictures.
pub trait Sink: Sync {
    /// On the title's present, before it goes on: to be short.
    fn presented(&self, shown: &Shown);
    /// On our reading thread.
    fn frame(&self, frame: Frame);
}

/// A still: the part of the picture (left, top, right, bottom, 0 to 1), its size (0: pixel for pixel), with the
/// interface or without.
#[derive(Clone, Copy, Debug)]
pub struct Still {
    pub id: u64,
    pub part: [f32; 4],
    pub size: [u32; 2],
    pub interface: bool,
    /// Of the finished screen instead: larp's own menu, stats and gauges over it.
    pub screen: bool,
}

/// The feed: each `every`-th present (0: none), `width` wide.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Feed {
    pub every: u32,
    pub width: u32,
    pub interface: bool,
}

static SINK: OnceLock<&'static dyn Sink> = OnceLock::new();
static FEED: Mutex<Feed> = Mutex::new(Feed { every: 0, width: 640, interface: true });
static STILLS: Mutex<VecDeque<Still>> = Mutex::new(VecDeque::new());
/// Presents the feed wanted and had no free lane for.
static MISSED: AtomicU64 = AtomicU64::new(0);

/// The finished screen for a still: whether one is wanted, and the copy made of the back buffer with the present it is of,
/// taken at the next one.
static SCREEN_WANTED: AtomicBool = AtomicBool::new(false);
static SCREEN: Mutex<Option<Screen>> = Mutex::new(None);

struct Screen {
    texture: ID3D12Resource,
    /// The present it was copied at; 0: taken since.
    of: Option<Shown>,
}
// SAFETY: a free-threaded D3D12 object.
unsafe impl Send for Screen {}

/// Microseconds since our clock began: every time in here.
pub fn now_us() -> u64 {
    static BEGAN: OnceLock<Instant> = OnceLock::new();
    BEGAN.get_or_init(Instant::now).elapsed().as_micros() as u64
}

/// From here on `sink` is told of every present.
pub fn start(sink: &'static dyn Sink) {
    now_us();
    let _ = SINK.set(sink);
}

pub fn set_feed(feed: Feed) {
    *FEED.lock().unwrap_or_else(|e| e.into_inner()) = Feed { width: feed.width.clamp(64, FEED_MOST[0]), ..feed };
}

pub fn feed() -> Feed {
    *FEED.lock().unwrap_or_else(|e| e.into_inner())
}

/// Asks for a still of a present from now on. False: too many wait already.
pub fn ask_still(still: Still) -> bool {
    let mut stills = STILLS.lock().unwrap_or_else(|e| e.into_inner());
    if stills.len() >= 16 {
        return false;
    }
    stills.push_back(still);
    if still.screen {
        SCREEN_WANTED.store(true, Relaxed);
    }
    true
}

/// Presents the feed had no free lane for, since the start.
pub fn missed() -> u64 {
    MISSED.load(Relaxed)
}

/// The size a part `[w, h]` of a picture is given out in: as asked, never over `most`, the shape kept where only the
/// width was asked for.
fn out_size(part: [u32; 2], asked: [u32; 2], most: [u32; 2]) -> [u32; 2] {
    let [w, h] = part.map(|v| v.max(1));
    let mut out = match asked {
        [0, 0] => [w, h],
        [aw, 0] => [aw, ((u64::from(aw) * u64::from(h) + u64::from(w) / 2) / u64::from(w)) as u32],
        both => both,
    };
    if out[0] > most[0] {
        out = [most[0], (u64::from(out[1]) * u64::from(most[0]) / u64::from(out[0])) as u32];
    }
    if out[1] > most[1] {
        out = [(u64::from(out[0]) * u64::from(most[1]) / u64::from(out[1])) as u32, most[1]];
    }
    out.map(|v| v.max(1))
}

/// The pixels of a part given from 0 to 1: x, y, width, height, inside the picture.
fn part_of(picture: [u32; 2], part: [f32; 4]) -> [u32; 4] {
    let at = |v: f32, size: u32| ((v.clamp(0.0, 1.0) * size as f32).round() as u32).min(size);
    let (x0, x1) = (at(part[0].min(part[2]), picture[0]), at(part[0].max(part[2]), picture[0]));
    let (y0, y1) = (at(part[1].min(part[3]), picture[1]), at(part[1].max(part[3]), picture[1]));
    let (x, y) = (x0.min(picture[0].saturating_sub(1)), y0.min(picture[1].saturating_sub(1)));
    [x, y, (x1 - x0).clamp(1, picture[0] - x), (y1 - y0).clamp(1, picture[1] - y)]
}

/// Each pixel out is the mean of the picture's pixels it covers (the nearest one where there are fewer), the interface laid
/// over them by its alpha as the present lays it (`crate::planes`). A pixel that is no number comes out magenta.
const SHADER: &str = r#"
#define RS "RootConstants(num32BitConstants=12, b0), DescriptorTable(SRV(t0, numDescriptors=2)), UAV(u0)"
cbuffer C : register(b0) { uint inX; uint inY; uint inW; uint inH; uint outW; uint outH; uint encode; uint laid; uint overW; uint overH; uint allW; uint allH; };
Texture2D<float4> pic : register(t0);
Texture2D<float4> plane : register(t1);
RWByteAddressBuffer outb : register(u0);
float3 enc(float3 c) {
    c = saturate(c);
    float3 lo = c * 12.92;
    float3 hi = 1.055 * pow(c, 1.0 / 2.4) - 0.055;
    return float3(c.r <= 0.0031308 ? lo.r : hi.r, c.g <= 0.0031308 ? lo.g : hi.g, c.b <= 0.0031308 ? lo.b : hi.b);
}
[RootSignature(RS)]
[numthreads(8, 8, 1)]
void main(uint3 id : SV_DispatchThreadID) {
    if (id.x >= outW || id.y >= outH) return;
    uint x0 = id.x * inW / outW, x1 = max(x0 + 1, (id.x + 1) * inW / outW);
    uint y0 = id.y * inH / outH, y1 = max(y0 + 1, (id.y + 1) * inH / outH);
    float3 sum = 0;
    uint n = 0, wrong = 0;
    [loop] for (uint y = y0; y < y1; y++) {
        [loop] for (uint x = x0; x < x1; x++) {
            uint2 p = uint2(inX + x, inY + y);
            float4 v = pic.Load(int3(p, 0));
            if (any(isnan(v)) || any(isinf(v))) { wrong++; continue; }
            float3 c = encode != 0 ? enc(v.rgb) : saturate(v.rgb);
            if (laid != 0) {
                float4 o = saturate(plane.Load(int3(p.x * overW / allW, p.y * overH / allH, 0)));
                c = saturate(c * (1.0 - o.a) + o.rgb);
            }
            sum += c;
            n++;
        }
    }
    uint3 b = wrong > 0 ? uint3(255, 0, 255) : (uint3)round(saturate(sum / max(n, 1u)) * 255.0);
    outb.Store((id.y * outW + id.x) * 4, b.r | (b.g << 8) | (b.b << 16) | (255u << 24));
}
"#;

struct Program {
    root: ID3D12RootSignature,
    pso: ID3D12PipelineState,
}

/// One picture's way from the card: its views, the small picture there and in memory the CPU reads.
struct Lane {
    heap: ID3D12DescriptorHeap,
    step: usize,
    out: ID3D12Resource,
    back: ID3D12Resource,
    map: usize,
    most: [u32; 2],
    /// Its list, made at its first picture. Used by the present's thread alone, and only while the lane is not busy.
    list: Mutex<Option<OwnList>>,
    /// From the recording until its bytes were copied out.
    busy: AtomicBool,
}

struct OwnList(crate::host::HostList);
// SAFETY: a host list of free-threaded D3D12 objects, used under its lock.
unsafe impl Send for OwnList {}

struct Made {
    program: Program,
    /// The last is the stills'.
    lanes: Vec<Lane>,
    waits: SyncSender<Waiting>,
    /// The film's, made when the first one is asked for; their numbers go on after `lanes`.
    film: OnceLock<Vec<Lane>>,
}

impl Made {
    fn lane(&self, index: usize) -> &Lane {
        if index > LANES
            && let Some(film) = self.film.get()
        {
            return &film[index - LANES - 1];
        }
        &self.lanes[index]
    }
}

// SAFETY: free-threaded D3D12 objects; a lane's mapping is read only while it is busy, by the reading thread.
unsafe impl Send for Made {}
// SAFETY: as above.
unsafe impl Sync for Made {}

/// A picture sent to the card.
struct Waiting {
    lane: usize,
    /// The submission it is in (0: it ran before the call returned).
    flown: u64,
    frame: Frame,
}

static MADE: OnceLock<Option<Made>> = OnceLock::new();

/// Our objects; until they are there (the first call) made on a thread of their own, not on the present's.
fn made() -> Option<&'static Made> {
    if let Some(made) = MADE.get() {
        return made.as_ref();
    }
    static STARTED: std::sync::Once = std::sync::Once::new();
    STARTED.call_once(|| {
        let _ = std::thread::Builder::new().name("live picture".into()).spawn(|| {
            let Some(host) = crate::host::host() else { return };
            // (As many as there can be lanes: never full.)
            let (waits, taken) = std::sync::mpsc::sync_channel(LANES + 16);
            let objects = || -> windows::core::Result<Made> {
                let program = program(&host.device)?;
                let mut lanes = Vec::new();
                for i in 0..=LANES {
                    lanes.push(lane(&host.device, if i < LANES { FEED_MOST } else { STILL_MOST })?);
                }
                Ok(Made {
                    program,
                    lanes,
                    waits,
                    film: OnceLock::new(),
                })
            };
            let all = objects().map_err(|e| tracing::error!(error = %e, "live: the feed's objects were not made: no pictures")).ok();
            if let Some(made) = MADE.get_or_init(|| all) {
                tracing::info!("live: the picture feed is ready");
                read(made, &taken);
            }
        });
    });
    None
}

fn program(device: &ID3D12Device) -> windows::core::Result<Program> {
    let code = crate::host::compile(SHADER, windows::core::s!("main"), windows::core::s!("cs_5_1"))?;
    // SAFETY: plain creation from our compiled code (its root signature inside).
    unsafe {
        let root: ID3D12RootSignature = device.CreateRootSignature(0, &code)?;
        let pso: ID3D12PipelineState = device.CreateComputePipelineState(&D3D12_COMPUTE_PIPELINE_STATE_DESC {
            pRootSignature: std::mem::transmute_copy(&root),
            CS: D3D12_SHADER_BYTECODE { pShaderBytecode: code.as_ptr().cast(), BytecodeLength: code.len() },
            ..Default::default()
        })?;
        Ok(Program { root, pso })
    }
}

fn lane(device: &ID3D12Device, most: [u32; 2]) -> windows::core::Result<Lane> {
    let bytes = u64::from(most[0]) * u64::from(most[1]) * 4;
    let buffer = |kind: D3D12_HEAP_TYPE, flags: D3D12_RESOURCE_FLAGS, state: D3D12_RESOURCE_STATES| -> windows::core::Result<ID3D12Resource> {
        let heap = D3D12_HEAP_PROPERTIES { Type: kind, ..Default::default() };
        let desc = D3D12_RESOURCE_DESC {
            Dimension: D3D12_RESOURCE_DIMENSION_BUFFER,
            Width: bytes,
            Height: 1,
            DepthOrArraySize: 1,
            MipLevels: 1,
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            Layout: D3D12_TEXTURE_LAYOUT_ROW_MAJOR,
            Flags: flags,
            ..Default::default()
        };
        let mut made: Option<ID3D12Resource> = None;
        // SAFETY: plain creation.
        unsafe { device.CreateCommittedResource(&heap, D3D12_HEAP_FLAG_NONE, &desc, state, None, &mut made)? };
        made.ok_or_else(windows::core::Error::empty)
    };
    let out = buffer(D3D12_HEAP_TYPE_DEFAULT, D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS, D3D12_RESOURCE_STATE_COMMON)?;
    let back = buffer(D3D12_HEAP_TYPE_READBACK, D3D12_RESOURCE_FLAG_NONE, D3D12_RESOURCE_STATE_COPY_DEST)?;
    // SAFETY: plain creations, and a map of the whole read-back buffer for as long as it lives.
    unsafe {
        let heap: ID3D12DescriptorHeap = device.CreateDescriptorHeap(&D3D12_DESCRIPTOR_HEAP_DESC {
            Type: D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV,
            NumDescriptors: 2,
            Flags: D3D12_DESCRIPTOR_HEAP_FLAG_SHADER_VISIBLE,
            NodeMask: 0,
        })?;
        let step = device.GetDescriptorHandleIncrementSize(D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV) as usize;
        let mut data = std::ptr::null_mut();
        back.Map(0, None, Some(&mut data))?;
        if data.is_null() {
            return Err(windows::core::Error::empty());
        }
        Ok(Lane { heap, step, out, back, map: data as usize, most, list: Mutex::new(None), busy: AtomicBool::new(false) })
    }
}

/// Whether the finished screen is wanted: the present then calls [`copy_screen`].
pub(crate) fn screen_wanted() -> bool {
    SCREEN_WANTED.load(Relaxed)
}

/// The present whose finished screen was copied last and not taken since.
#[cfg(test)]
pub(crate) fn screen_of() -> Option<u64> {
    Some(SCREEN.lock().unwrap_or_else(|e| e.into_inner()).as_ref()?.of?.number)
}

/// Copies the finished back buffer, in the copy source state, on the present's own list.
pub(crate) fn copy_screen(device: &ID3D12Device, list: &ID3D12GraphicsCommandList, back: &ID3D12Resource, number: u64) {
    SCREEN_WANTED.store(false, Relaxed);
    let mut screen = SCREEN.lock().unwrap_or_else(|e| e.into_inner());
    // SAFETY: plain queries of live textures, a plain creation, and a copy between two of one description on an open list.
    unsafe {
        let desc = back.GetDesc();
        let same = |s: &Screen| {
            let d = s.texture.GetDesc();
            (d.Width, d.Height, d.Format) == (desc.Width, desc.Height, desc.Format)
        };
        if !screen.as_ref().is_some_and(same) {
            let heap = D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_DEFAULT, ..Default::default() };
            // (Simultaneous access: written by one list and read by a later one without a barrier of ours.)
            let desc = D3D12_RESOURCE_DESC { Flags: D3D12_RESOURCE_FLAG_ALLOW_SIMULTANEOUS_ACCESS, Alignment: 0, ..desc };
            let mut made: Option<ID3D12Resource> = None;
            let result = device.CreateCommittedResource(&heap, D3D12_HEAP_FLAG_NONE, &desc, D3D12_RESOURCE_STATE_COMMON, None, &mut made);
            let Some(texture) = made else {
                tracing::error!(?result, "live: no texture for the finished screen");
                return;
            };
            *screen = Some(Screen { texture, of: None });
        }
        let Some(screen) = screen.as_mut() else { return };
        list.CopyResource(&screen.texture, back);
        screen.of = Some(Shown { number, at_us: now_us(), picture: [desc.Width as u32, desc.Height], making: 0, drawn: 0 });
    }
}

/// At each of the title's presents (`crate::host` `present`), beside the picture meters.
pub(crate) fn at_present(host: &crate::host::Host, shown: &crate::resource::HostTexture, over: Option<&crate::resource::HostTexture>, number: u64) {
    let Some(sink) = SINK.get() else { return };
    // SAFETY: a plain query of a live texture.
    let desc = unsafe { shown.texture.GetDesc() };
    let picture = [desc.Width as u32, desc.Height];
    let now = Shown { number, at_us: now_us(), picture, making: crate::pipeline::making(), drawn: crate::draw::drawn() };
    sink.presented(&now);
    let Some(made) = made() else { return };
    if crate::meters::view_format(&desc).is_none() {
        static ONCE: std::sync::Once = std::sync::Once::new();
        ONCE.call_once(|| tracing::error!(format = desc.Format.0, "live: a picture of this format is not read"));
        return;
    }
    let free = |lane: &Lane| !lane.busy.load(std::sync::atomic::Ordering::Acquire);
    if free(&made.lanes[LANES]) {
        let mut screen = SCREEN.lock().unwrap_or_else(|e| e.into_inner());
        let copied = screen.as_ref().and_then(|s| Some((s.texture.clone(), s.of?)));
        let asked = {
            let mut stills = STILLS.lock().unwrap_or_else(|e| e.into_inner());
            let next = stills.iter().position(|s| !s.screen || copied.is_some());
            let asked = next.and_then(|i| stills.remove(i));
            // (Another of the screen waits: it is copied again.)
            if asked.is_some_and(|s| s.screen) && stills.iter().any(|s| s.screen) {
                SCREEN_WANTED.store(true, Relaxed);
            }
            asked
        };
        if let Some(still) = asked {
            let of = copied.filter(|_| still.screen);
            let now = of.as_ref().map_or(now, |c| c.1);
            let part = part_of(now.picture, still.part);
            let size = out_size([part[2], part[3]], still.size, STILL_MOST);
            match &of {
                Some((texture, _)) => {
                    if let Some(screen) = screen.as_mut() {
                        screen.of = None;
                    }
                    take(host, made, LANES, Source::Screen(texture), &now, part, size, still.id);
                }
                None => {
                    take(host, made, LANES, Source::Title(shown, over.filter(|_| still.interface)), &now, part, size, still.id);
                }
            }
        }
    }
    film::at_present(host, made, shown, over, &now);
    let feed = feed();
    if feed.every == 0 || !number.is_multiple_of(u64::from(feed.every)) {
        return;
    }
    let Some(lane) = (0..LANES).find(|&i| free(&made.lanes[i])) else {
        MISSED.fetch_add(1, Relaxed);
        return;
    };
    let size = out_size(picture, [feed.width, 0], FEED_MOST);
    take(host, made, lane, Source::Title(shown, over.filter(|_| feed.interface)), &now, [0, 0, picture[0], picture[1]], size, 0);
}

/// Where a picture is taken from.
enum Source<'a> {
    /// The title's picture, and its interface over it.
    Title(&'a crate::resource::HostTexture, Option<&'a crate::resource::HostTexture>),
    /// Our copy of the finished screen.
    Screen(&'a ID3D12Resource),
}

/// Records one picture into the lane's list and sends it, not waited for. Whether it is on its way.
#[allow(clippy::too_many_arguments)]
fn take(host: &crate::host::Host, made: &Made, index: usize, from: Source<'_>, now: &Shown, part: [u32; 4], size: [u32; 2], still: u64) -> bool {
    let lane = made.lane(index);
    let mut slot = lane.list.lock().unwrap_or_else(|e| e.into_inner());
    if slot.is_none() {
        match host.new_closed_list() {
            Ok(list) => *slot = Some(OwnList(list)),
            Err(e) => {
                tracing::error!(error = %e, "live: no list of ours: this picture is left out");
                return false;
            }
        }
    }
    let Some(OwnList(own)) = slot.as_ref() else { return false };
    own.reset();
    let list = &own.list;
    crate::cardzones::layer(list, false, "layer: live picture");
    match from {
        Source::Title(shown, over) => {
            let (mut there, mut back) = crate::barriers::bracket(shown, crate::barriers::ACCESS_SHADER_RESOURCE);
            if let Some(over) = over {
                let (to, from) = crate::barriers::bracket(over, crate::barriers::ACCESS_SHADER_RESOURCE);
                there.extend(to);
                back.extend(from);
            }
            crate::barriers::record_textures(list, &there);
            record(&host.device, list, &made.program, lane, &shown.texture, over.map(|o| &o.texture), part, size);
            crate::barriers::record_textures(list, &back);
        }
        Source::Screen(texture) => record(&host.device, list, &made.program, lane, texture, None, part, size),
    }
    crate::cardzones::layer_close(list);
    own.close();
    lane.busy.store(true, std::sync::atomic::Ordering::Release);
    let flown = host.execute_flight(own);
    let frame = Frame { number: now.number, at_us: now.at_us, read_us: 0, still, size, picture: now.picture, part, pixels: Vec::new() };
    // (One place for each lane: never full.)
    made.waits.try_send(Waiting { lane: index, flown, frame }).is_ok()
}

/// The dispatch and the copy into memory the CPU reads. Both pictures are in a layout shaders read.
#[allow(clippy::too_many_arguments)]
fn record(device: &ID3D12Device, list: &ID3D12GraphicsCommandList, program: &Program, lane: &Lane, picture: &ID3D12Resource, over: Option<&ID3D12Resource>, part: [u32; 4], size: [u32; 2]) {
    // SAFETY: plain queries of live textures.
    let (desc, laid) = unsafe { (picture.GetDesc(), over.map(|o| o.GetDesc())) };
    let Some((format, encode)) = crate::meters::view_format(&desc) else { return };
    let laid = laid.and_then(|d| Some((crate::meters::view_format(&d)?.0, d.Width as u32, d.Height)));
    let over = over.filter(|_| laid.is_some());
    let view = |format: DXGI_FORMAT| D3D12_SHADER_RESOURCE_VIEW_DESC {
        Format: format,
        ViewDimension: D3D12_SRV_DIMENSION_TEXTURE2D,
        Shader4ComponentMapping: D3D12_DEFAULT_SHADER_4_COMPONENT_MAPPING,
        Anonymous: D3D12_SHADER_RESOURCE_VIEW_DESC_0 { Texture2D: D3D12_TEX2D_SRV { MipLevels: 1, ..Default::default() } },
    };
    let (over_format, over_w, over_h) = laid.unwrap_or((DXGI_FORMAT_R8G8B8A8_UNORM, 1, 1));
    let words = [
        part[0], part[1], part[2], part[3], size[0], size[1], u32::from(encode), u32::from(over.is_some()), over_w, over_h,
        desc.Width as u32, desc.Height,
    ];
    let bytes = u64::from(size[0]) * u64::from(size[1]) * 4;
    // SAFETY: an open list; live objects; the lane's views, which the card does not read now (it is not busy).
    unsafe {
        let mut at = lane.heap.GetCPUDescriptorHandleForHeapStart();
        device.CreateShaderResourceView(picture, Some(&view(format)), at);
        at.ptr += lane.step;
        device.CreateShaderResourceView(over, Some(&view(over_format)), at);
        list.SetDescriptorHeaps(&[Some(lane.heap.clone())]);
        list.SetComputeRootSignature(&program.root);
        list.SetPipelineState(&program.pso);
        list.SetComputeRoot32BitConstants(0, words.len() as u32, words.as_ptr().cast(), 0);
        list.SetComputeRootDescriptorTable(1, lane.heap.GetGPUDescriptorHandleForHeapStart());
        // (The buffer rests in the common state between lists: promoted to unordered access here.)
        list.SetComputeRootUnorderedAccessView(2, lane.out.GetGPUVirtualAddress());
        list.Dispatch(size[0].div_ceil(8), size[1].div_ceil(8), 1);
        list.ResourceBarrier(&[transition(&lane.out, D3D12_RESOURCE_STATE_UNORDERED_ACCESS, D3D12_RESOURCE_STATE_COPY_SOURCE)]);
        list.CopyBufferRegion(&lane.back, 0, &lane.out, 0, bytes);
        list.ResourceBarrier(&[transition(&lane.out, D3D12_RESOURCE_STATE_COPY_SOURCE, D3D12_RESOURCE_STATE_COMMON)]);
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

/// The lane's bytes, once the card has written them.
fn copy_out(lane: &Lane, size: [u32; 2]) -> Vec<u8> {
    debug_assert!(size[0] <= lane.most[0] && size[1] <= lane.most[1]);
    // SAFETY: the mapping holds the lane's largest picture, `out_size` keeps under it, and the card is done with it.
    unsafe { std::slice::from_raw_parts(lane.map as *const u8, size[0] as usize * size[1] as usize * 4) }.to_vec()
}

/// The reading thread: each picture in the order they were sent, looked for every half millisecond.
fn read(made: &Made, taken: &Receiver<Waiting>) {
    let Some(sink) = SINK.get() else { return };
    while let Ok(mut w) = taken.recv() {
        while crate::host::submissions().1 < w.flown {
            std::thread::sleep(Duration::from_micros(500));
        }
        let lane = made.lane(w.lane);
        w.frame.pixels = copy_out(lane, w.frame.size);
        lane.busy.store(false, std::sync::atomic::Ordering::Release);
        w.frame.read_us = now_us();
        if w.frame.still == film::FILM {
            film::written(&w.frame);
            continue;
        }
        sink.frame(w.frame);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ported::testcard::Card;

    #[test]
    fn sizes_and_parts() {
        assert_eq!(out_size([3840, 2160], [640, 0], FEED_MOST), [640, 360]);
        assert_eq!(out_size([3440, 1440], [640, 0], FEED_MOST), [640, 268]);
        assert_eq!(out_size([200, 100], [0, 0], STILL_MOST), [200, 100]);
        assert_eq!(out_size([5120, 2160], [0, 0], STILL_MOST), [3840, 1620]);
        assert_eq!(out_size([10, 10], [400, 400], STILL_MOST), [400, 400]);
        assert_eq!(part_of([3840, 2160], [0.0, 0.0, 1.0, 1.0]), [0, 0, 3840, 2160]);
        assert_eq!(part_of([1000, 1000], [0.75, 0.5, 0.25, 1.5]), [250, 500, 500, 500]);
        // A point is one pixel of the picture, also at its far edge.
        assert_eq!(part_of([100, 100], [1.0, 1.0, 1.0, 1.0]), [99, 99, 1, 1]);
    }

    /// On the card: a picture whose left half is black and right half white, an interface over its lower half (half red,
    /// weighted by its alpha), taken whole and small, and one part of it pixel for pixel.
    #[test]
    fn a_picture_and_its_interface_on_the_card() {
        let mut card = Card::new();
        let texture = |w: u32, h: u32| -> ID3D12Resource {
            let heap = D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_DEFAULT, ..Default::default() };
            let desc = D3D12_RESOURCE_DESC {
                Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE2D,
                Width: u64::from(w),
                Height: h,
                DepthOrArraySize: 1,
                MipLevels: 1,
                Format: DXGI_FORMAT_R8G8B8A8_UNORM,
                SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                Flags: D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET,
                ..Default::default()
            };
            let mut made: Option<ID3D12Resource> = None;
            // SAFETY: plain creation.
            unsafe { card.device.CreateCommittedResource(&heap, D3D12_HEAP_FLAG_NONE, &desc, D3D12_RESOURCE_STATE_RENDER_TARGET, None, &mut made) }.unwrap();
            made.unwrap()
        };
        let (picture, over) = (texture(1920, 1080), texture(960, 540));
        let program = program(&card.device).expect("the program");
        let lane = lane(&card.device, FEED_MOST).expect("a lane");
        // SAFETY: plain creations and recordings of our own objects, waited for.
        unsafe {
            let rtvs: ID3D12DescriptorHeap = card
                .device
                .CreateDescriptorHeap(&D3D12_DESCRIPTOR_HEAP_DESC { Type: D3D12_DESCRIPTOR_HEAP_TYPE_RTV, NumDescriptors: 2, ..Default::default() })
                .unwrap();
            let first = rtvs.GetCPUDescriptorHandleForHeapStart();
            let step = card.device.GetDescriptorHandleIncrementSize(D3D12_DESCRIPTOR_HEAP_TYPE_RTV) as usize;
            let second = D3D12_CPU_DESCRIPTOR_HANDLE { ptr: first.ptr + step };
            card.device.CreateRenderTargetView(&picture, None, first);
            card.device.CreateRenderTargetView(&over, None, second);
            let rect = |left, top, right, bottom| windows::Win32::Foundation::RECT { left, top, right, bottom };
            card.list.ClearRenderTargetView(first, &[1.0, 1.0, 1.0, 1.0], None);
            card.list.ClearRenderTargetView(first, &[0.0, 0.0, 0.0, 1.0], Some(&[rect(0, 0, 960, 1080)]));
            card.list.ClearRenderTargetView(second, &[0.0, 0.0, 0.0, 0.0], None);
            card.list.ClearRenderTargetView(second, &[0.5, 0.0, 0.0, 0.5], Some(&[rect(0, 270, 960, 540)]));
            for of in [&picture, &over] {
                card.list.ResourceBarrier(&[transition(of, D3D12_RESOURCE_STATE_RENDER_TARGET, D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE)]);
            }
        }
        let mut shot = |over: Option<&ID3D12Resource>, part: [u32; 4], size: [u32; 2]| {
            record(&card.device, &card.list, &program, &lane, &picture, over, part, size);
            card.run();
            let pixels = copy_out(&lane, size);
            move |x: u32, y: u32| -> [u8; 3] {
                let i = ((y * size[0] + x) * 4) as usize;
                [pixels[i], pixels[i + 1], pixels[i + 2]]
            }
        };
        let near = |a: [u8; 3], b: [u8; 3]| a.iter().zip(b).all(|(a, b)| a.abs_diff(b) <= 1);
        let whole = shot(Some(&over), [0, 0, 1920, 1080], [640, 360]);
        assert_eq!((whole(0, 0), whole(319, 179), whole(320, 0), whole(639, 179)), ([0; 3], [0; 3], [255; 3], [255; 3]));
        assert!(near(whole(0, 180), [128, 0, 0]) && near(whole(639, 359), [255, 128, 128]), "{:?} {:?}", whole(0, 180), whole(639, 359));
        let without = shot(None, [0, 0, 1920, 1080], [640, 360]);
        assert_eq!((without(0, 359), without(639, 359)), ([0; 3], [255; 3]));
        // Pixel for pixel round the edge between the halves.
        let part = shot(None, [950, 100, 20, 10], [20, 10]);
        assert_eq!((part(9, 5), part(10, 5)), ([0; 3], [255; 3]));
        // Larger than it is: each pixel ten times.
        let large = shot(None, [950, 100, 20, 10], [200, 100]);
        assert_eq!((large(99, 50), large(100, 50)), ([0; 3], [255; 3]));
    }
}
