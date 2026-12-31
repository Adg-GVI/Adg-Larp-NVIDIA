//! C3RR (docs/topics/ray-reconstruction.md): DLSS Ray Reconstruction (NGX's DLSSD) in place
//! of DLSS Super Resolution, where the settings ask for it (`crate::dlss` [`DLSS_RR`]).
//!
//! It takes what Super Resolution takes and, beside it, what the surfaces are: diffuse and
//! specular albedo and world normals with roughness, from the title's G-buffer
//! (`crate::gbuffer`, `crate::rrdecode`), how far the reflected rays went (`crate::rrhit`), and
//! the camera (`crate::dlssfg` [`camera_matrices`]). [`run`] records one dispatch of the title's
//! with it, or says that Super Resolution is to answer it:
//!
//! - a dispatch without its guides or its camera (a menu, a load) runs on the last ones, up to
//!   [`HOLD_FRAMES`] in a row, and from then on is Super Resolution's ([`Hold`]);
//! - a call that fails ends it for the run ([`BROKEN`]): Super Resolution answers the same
//!   dispatch.
//!
//! The design is larp-more-better's, the hold DropIt's (both GPL-3.0-or-later).
//!
//! [`DLSS_RR`]: crate::dlss::DLSS_RR
//! [`camera_matrices`]: crate::dlssfg::camera_matrices

use std::ffi::{CStr, c_void};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering::Relaxed};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Instant;

use windows::Win32::Graphics::Direct3D12::ID3D12Resource;
use windows::core::Interface;

use crate::dlss::{Frame, Map, Ngx, Params, succeeded};
use crate::rrdecode::Outputs;

#[cfg(feature = "monitors")]
pub(crate) mod layoutwatch;

/// `NVSDK_NGX_Feature_RayReconstruction`.
const FEATURE: i32 = 13;
/// The modes' model parameters (`nvsdk_ngx_defs_dlssd.h`).
const HINTS: [&CStr; 6] = [
    c"RayReconstruction.Hint.Render.Preset.DLAA",
    c"RayReconstruction.Hint.Render.Preset.UltraQuality",
    c"RayReconstruction.Hint.Render.Preset.Quality",
    c"RayReconstruction.Hint.Render.Preset.Balanced",
    c"RayReconstruction.Hint.Render.Preset.Performance",
    c"RayReconstruction.Hint.Render.Preset.UltraPerformance",
];
/// The models: NVIDIA's pick, D, E and F, the newest, which the library itself takes back to E on
/// a driver too old for it.
const DEFAULT_MODEL: u32 = 0;
const MODEL_D: u32 = 4;
const MODEL_F: u32 = 6;
/// Dispatches in a row that run on the last guides (half a second at 60 a second).
const HOLD_FRAMES: u32 = 30;
/// NVIDIA asks for at least so many jitter phases under Ray Reconstruction.
pub(crate) const LEAST_PHASES: i32 = 32;

/// The model for every mode: the trial's (`rrmodel`), `LARP_RR_PRESET` (`default`, `d`, `e`, `f`), else F.
fn model() -> u32 {
    static MODEL: OnceLock<u32> = OnceLock::new();
    let own = *MODEL.get_or_init(|| model_of(std::env::var("LARP_RR_PRESET").ok().as_deref()));
    match crate::trial::value(crate::trial::Name::RrModel).map(|v| v as u32) {
        Some(asked @ (DEFAULT_MODEL | MODEL_D..=MODEL_F)) => asked,
        _ => own,
    }
}

/// C3LIGHT: the model asked for is F.
pub(crate) fn newest_model() -> bool {
    model() == MODEL_F
}

fn model_of(text: Option<&str>) -> u32 {
    match text.map(|t| t.trim().to_ascii_lowercase()).as_deref() {
        Some("default" | "0") => DEFAULT_MODEL,
        Some("d" | "4") => MODEL_D,
        Some("e" | "5") => 5,
        _ => MODEL_F,
    }
}

fn model_name(model: u32) -> &'static str {
    match model {
        DEFAULT_MODEL => "NVIDIA's default",
        MODEL_D => "D",
        5 => "E",
        _ => "F",
    }
}

/// For a run that compares (`LARP_RR`): Ray Reconstruction and Super Resolution in turn, or, in
/// three, Ray Reconstruction on raw reflections (`crate::rrraw`), on the title's filtered ones and
/// Super Resolution.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Turns {
    None,
    /// `alternate:<seconds>`, `alternate3:<seconds>`: each so long, of 2 or 3.
    Seconds(f64, u64),
    /// `passes`, `passes3`: the benchmark's passes in turn, of 2 or 3.
    Passes(u64),
}

fn turns_of(text: &str) -> Turns {
    let seconds = |s: &str| s.parse::<f64>().ok().filter(|s| *s >= 1.0);
    let t = text.trim();
    match (t, t.strip_prefix("alternate:").and_then(seconds), t.strip_prefix("alternate3:").and_then(seconds)) {
        ("passes", ..) => Turns::Passes(2),
        ("passes3", ..) => Turns::Passes(3),
        (_, Some(each), _) => Turns::Seconds(each, 2),
        (_, _, Some(each)) => Turns::Seconds(each, 3),
        _ => Turns::None,
    }
}

impl Turns {
    /// Whether Ray Reconstruction answers now, `seconds` from the start or in the benchmark's
    /// pass `pass` (0: none), and whether its reflections may be raw.
    fn now(self, seconds: f64, pass: u32) -> (bool, bool) {
        let (at, of) = match self {
            Turns::None => return (true, true),
            Turns::Seconds(each, of) => ((seconds / each) as u64 % of, of),
            Turns::Passes(of) => (u64::from(pass.saturating_sub(1)) % of, of),
        };
        (at < of - 1, of == 2 || at == 0)
    }
}

/// The bench pass under way, from 1; 0 with none ([`bench_pass`]).
static PASS: AtomicU32 = AtomicU32::new(0);

/// A segment of bench pass `pass` begins (`crate::dlss` `bench_pass`).
pub(crate) fn bench_pass(pass: u32) {
    PASS.store(pass, Relaxed);
}

/// What this moment is for ([`Turns::now`]).
fn turns_now() -> (bool, bool) {
    static TURNS: OnceLock<(Turns, Instant)> = OnceLock::new();
    let (turns, began) = TURNS.get_or_init(|| {
        let turns = turns_of(&std::env::var("LARP_RR").unwrap_or_default());
        if turns != Turns::None {
            tracing::info!(?turns, "DLSS Ray Reconstruction: in turn with Super Resolution (LARP_RR)");
        }
        (turns, Instant::now())
    });
    turns.now(began.elapsed().as_secs_f64(), PASS.load(Relaxed))
}

/// Whether this moment is Ray Reconstruction's.
fn turn() -> bool {
    turns_now().0
}

/// C3RAW: whether it is one for raw reflections under it (`crate::rrraw`).
pub(crate) fn raw_turn() -> bool {
    turns_now() == (true, true)
}

/// What NGX's capability map says: ready, or why not.
pub(crate) fn capability(map: &Map, folder: Option<&str>) -> Result<(), String> {
    let available = map.get_i32(c"SuperSamplingDenoising.Available");
    if map.get_i32(c"SuperSamplingDenoising.NeedsUpdatedDriver").is_some_and(|v| v != 0) {
        return Err("it needs a newer driver".to_owned());
    }
    if available != Some(1) {
        return Err(format!(
            "not available (nvngx_dlssd.dll in {}? SuperSamplingDenoising.Available {available:?}, FeatureInitResult {:?})",
            folder.unwrap_or("the program's folder"),
            map.get_i32(c"SuperSamplingDenoising.FeatureInitResult")
        ));
    }
    Ok(())
}

/// The feature and the parameter map it is evaluated with; released when the last share goes, the
/// context's or that of a list that evaluated it.
pub(crate) struct Feature {
    handle: usize,
    params: usize,
    /// The render and output size and the model it was made for: another of any is another feature.
    render: [u32; 2],
    output: [u32; 2],
    model: u32,
    /// World space to the camera's and the camera's to clip space of the last evaluation: NGX is
    /// given their addresses, which stay as long as the map does.
    camera: Mutex<[[[f32; 4]; 4]; 2]>,
}

// (Two integers that name NGX objects, used under NGX's lock, and plain values: `Send`, `Sync`.)

impl Drop for Feature {
    fn drop(&mut self) {
        let Some(ngx) = crate::dlss::ngx() else { return };
        let _held = crate::dlss::lock();
        // SAFETY: a handle and a map of the core's, used by nothing that is still to run (every
        // list that evaluated it held a share).
        unsafe {
            let result = (ngx.release)(self.handle as *mut c_void);
            if !succeeded(result) {
                tracing::warn!(result = format_args!("{result:#x}"), "DLSS Ray Reconstruction: a feature could not be released");
            }
            (ngx.destroy)(self.params as *mut Params);
        }
    }
}

/// The guides of a dispatch.
#[derive(Clone)]
pub(crate) struct Guides {
    pub(crate) decoded: Arc<Outputs>,
    /// The hit distance is among them.
    pub(crate) hit: bool,
    pub(crate) camera: [[[f32; 4]; 4]; 2],
}

/// A run of dispatches without their guides (DropIt's `rrhold.rs`).
#[derive(Default)]
struct Hold {
    misses: u32,
    /// The last evaluation was Ray Reconstruction's, on guides of its own.
    live: bool,
}

impl Hold {
    /// A dispatch without its guides; `can`: the feature and the last guides fit it. Whether it
    /// runs on those.
    fn missed(&mut self, can: bool) -> bool {
        self.misses = self.misses.saturating_add(1);
        self.live &= can && self.misses <= HOLD_FRAMES;
        self.live
    }

    /// A dispatch on guides of its own. Whether what the feature remembers is of the frame before.
    fn evaluated(&mut self) -> bool {
        self.misses = 0;
        std::mem::replace(&mut self.live, true)
    }
}

/// Ray Reconstruction's side of a context the title made (`crate::dlss`).
pub(crate) struct Context {
    feature: Mutex<Option<Arc<Feature>>>,
    /// The sizes the last feature that could not be made was asked for.
    refused: Mutex<Option<([u32; 2], [u32; 2])>>,
    held: Mutex<(Hold, Option<Guides>)>,
    /// The last dispatch of the context was Ray Reconstruction's.
    last: AtomicBool,
}

/// The contexts there are.
static CONTEXTS: AtomicU32 = AtomicU32::new(0);
/// A call of NGX's failed: Super Resolution answers for the rest of the run.
static BROKEN: AtomicBool = AtomicBool::new(false);

impl Context {
    /// For a context the title makes while Ray Reconstruction is taken: the title's G-buffer is
    /// watched from here on.
    pub(crate) fn new() -> Context {
        CONTEXTS.fetch_add(1, Relaxed);
        crate::rrdecode::prepare();
        crate::gbuffer::watch(true);
        Context {
            feature: Mutex::new(None),
            refused: Mutex::new(None),
            held: Mutex::new((Hold::default(), None)),
            last: AtomicBool::new(false),
        }
    }

    /// Whether the dispatch before was Ray Reconstruction's: the one after it, Super Resolution's,
    /// starts its history anew. Asked once a dispatch that is not Ray Reconstruction's.
    pub(crate) fn taken_over(&self) -> bool {
        self.last.swap(false, Relaxed)
    }
}

impl Drop for Context {
    fn drop(&mut self) {
        if CONTEXTS.fetch_sub(1, Relaxed) == 1 {
            crate::gbuffer::watch(false);
            forget();
            crate::rrdecode::clear();
            crate::rrraw::clear(); // C3RAW
        }
    }
}

/// The title's frame reset makes its targets again: what was seen of the old ones is forgotten.
pub(crate) fn forget() {
    crate::gbuffer::clear();
    crate::rrhit::clear();
    crate::rrraw::forget(); // C3RAW
}

/// A dispatch of the title's, for Ray Reconstruction.
pub(crate) struct Asked<'a> {
    pub(crate) frame: &'a Frame,
    pub(crate) output: [u32; 2],
    /// The title's own motion vectors and depth textures: the G-buffer pass that wrote them is
    /// the one the guides are read from.
    pub(crate) vectors: usize,
    pub(crate) depth: usize,
    pub(crate) planes: [f32; 2],
    pub(crate) fov: f32,
    pub(crate) depth_inverted: bool,
    /// The create flags Super Resolution would have, but for the exposure (Ray Reconstruction
    /// has none of its own).
    pub(crate) flags: i32,
}

/// Why a dispatch was not Ray Reconstruction's on guides of its own, as [`COUNTS`] counts it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Miss {
    Camera,
    GBuffer,
    Layout,
    Decode,
}
const MISSES: [(Miss, &str); 4] =
    [(Miss::Camera, "camera"), (Miss::GBuffer, "G-buffer"), (Miss::Layout, "layout"), (Miss::Decode, "decode")];

/// Since the last line ([`say`]).
#[derive(Clone, Copy, Default)]
struct Counts {
    asked: u64,
    /// Run on guides of their own, held on the last ones, left to Super Resolution.
    ran: u64,
    held: u64,
    left: u64,
    /// Left by the comparing switch ([`turn`]).
    turned: u64,
    /// The dispatches without guides of their own by [`Miss`].
    missed: [u64; 4],
    /// Ran with the hit distance.
    hit: u64,
    /// The G-buffer pass was not the dispatch's own; a guide's layout was not named in the list
    /// and not a readable one as submitted.
    other_pass: u64,
    /// Their pass was counted too early ([`crate::gbuffer::Guides::late`]).
    late: u64,
    unnamed: u64,
}
static COUNTS: Mutex<(Option<Instant>, Counts)> = Mutex::new((None, Counts {
    asked: 0, ran: 0, held: 0, left: 0, turned: 0, missed: [0; 4], hit: 0, other_pass: 0, late: 0, unnamed: 0,
}));
/// Evaluated since the start, and the last reason a dispatch was left to Super Resolution.
static RAN: AtomicU64 = AtomicU64::new(0);
static WHY: Mutex<Option<&'static str>> = Mutex::new(None);

// C3HUNT. A request updates several fields before it has an answer. End
// the interval at a completed dispatch, including on the very first line.
impl Counts {
    fn complete(&self) -> bool {
        self.asked == self.ran + self.held + self.left
    }
}

/// Adds to the counts, and says them every ten seconds.
fn count(add: impl FnOnce(&mut Counts)) {
    let mut held = COUNTS.lock().unwrap_or_else(|e| e.into_inner());
    let (since, counts) = &mut *held;
    let began = *since.get_or_insert_with(Instant::now);
    add(counts);
    if began.elapsed().as_secs() < 10 || !counts.complete() {
        return;
    }
    let (n, seconds) = (std::mem::take(counts), began.elapsed().as_secs_f64());
    *since = Some(Instant::now());
    drop(held);
    say(&n, seconds);
}

fn say(n: &Counts, seconds: f64) {
    let missed: Vec<String> =
        MISSES.iter().filter(|(m, _)| n.missed[*m as usize] > 0).map(|(m, name)| format!("{name} {}", n.missed[*m as usize])).collect();
    let [named, assumed, no_view, no_texture, layout, not_made] = crate::rrhit::counted();
    tracing::info!(
        "DLSS Ray Reconstruction: {} dispatches in {seconds:.1} s: {} ran ({} with the hit distance), {} held, {} Super \
         Resolution's ({} by turn); without guides: {}; other pass {}, late {}, layout unnamed {}; hit distance copied {} \
         (its size read {named}), not: view {no_view}, texture {no_texture}, layout {layout}, copy {not_made}",
        n.asked,
        n.ran,
        n.hit,
        n.held,
        n.left,
        n.turned,
        if missed.is_empty() { "none".to_owned() } else { missed.join(", ") },
        n.other_pass,
        n.late,
        n.unnamed,
        named + assumed,
    );
    crate::rrraw::say(seconds); // C3RAW
    #[cfg(feature = "monitors")]
    layoutwatch::say(n.missed[Miss::Layout as usize]);
}

/// For the settings menu, while Ray Reconstruction is taken: how it stands.
pub(crate) fn status() -> String {
    let why = *WHY.lock().unwrap_or_else(|e| e.into_inner());
    match why {
        Some(why) => format!("DLSS answers, without Ray Reconstruction now: {why}."),
        None => format!("DLSS Ray Reconstruction answers. {}", crate::rrraw::status()),
    }
}

/// Who answers changed: said once a change, for [`status`] too.
fn answers(why: Option<&'static str>) {
    let was = std::mem::replace(&mut *WHY.lock().unwrap_or_else(|e| e.into_inner()), why);
    if was != why {
        match why {
            Some(why) => tracing::info!("DLSS Ray Reconstruction: Super Resolution answers now ({why})"),
            None => tracing::info!("DLSS Ray Reconstruction: answers"),
        }
    }
}

/// A call of NGX's failed.
fn broke(what: &str, result: u32) {
    if !BROKEN.swap(true, Relaxed) {
        tracing::error!(
            what,
            result = format_args!("{result:#x}"),
            "DLSS Ray Reconstruction: a call failed; DLSS Super Resolution answers for the rest of the run"
        );
    }
}

/// The guides of the dispatch, decoded on `list`; `touched`: something was recorded.
fn guides(list: &crate::host::HostList, asked: &Asked, depth: &ID3D12Resource, touched: &mut bool) -> Result<Guides, (Miss, &'static str)> {
    let camera = crate::dlssfg::camera_matrices(asked.planes, asked.fov, asked.depth_inverted)
        .ok_or((Miss::Camera, "no camera of the dispatch's"))?;
    let render = asked.frame.render;
    let found = crate::gbuffer::guides(render, asked.vectors, asked.depth, asked.frame.reset).map_err(|why| (Miss::GBuffer, why))?;
    if !found.own {
        count(|n| n.other_pass += 1);
    }
    if found.late {
        count(|n| n.late += 1); // C3LIGHT
    }
    let gone = (Miss::GBuffer, "a G-buffer target has no host copy");
    let copy = |i: usize| crate::resource::host_copy(found.targets[i]).ok_or(gone);
    let copies = [copy(0)?, copy(1)?, copy(2)?];
    let sizes = copies.each_ref().map(|c| {
        // SAFETY: a live texture's description.
        let d = unsafe { c.texture.GetDesc() };
        Some([d.Width, u64::from(d.Height)])
    });
    if !crate::gbuffer::guides_cover(sizes, render) {
        return Err((Miss::GBuffer, "a G-buffer target is smaller than the scene"));
    }
    // The layout each is in here: as the list's last barrier on it says, else as the lists
    // submitted left it. (The scene is lit from these targets before it is upscaled: one no
    // barrier of this list names is readable by now, whatever the last list submitted left.)
    let (mut there, mut back) = (Vec::new(), Vec::new());
    for (i, copy) in copies.iter().enumerate() {
        crate::list::uses(list, found.targets[i], NON_PIXEL_SHADER_RESOURCE);
        let undefined = (Miss::Layout, "a G-buffer target holds nothing here");
        let readable = |layout: u32| crate::barriers::layout_holds(layout) & NON_PIXEL_SHADER_RESOURCE != 0;
        match list.stated_here(copy) {
            Some(crate::barriers::LAYOUT_UNDEFINED) => {
                #[cfg(feature = "monitors")]
                layoutwatch::miss(list, &found, &copies, i, None);
                return Err(undefined);
            }
            Some(layout) if !readable(layout) => {
                let [to, from] =
                    crate::barriers::around(&copy.texture, crate::barriers::WHOLE, layout, crate::barriers::ACCESS_SHADER_RESOURCE);
                there.push(to);
                back.push(from);
            }
            Some(_) => {}
            None => {
                let layouts = copy.layouts();
                if layouts.iter().any(|(_, layout)| *layout == crate::barriers::LAYOUT_UNDEFINED) {
                    #[cfg(feature = "monitors")]
                    layoutwatch::miss(list, &found, &copies, i, layouts.iter().find(|p| p.1 == crate::barriers::LAYOUT_UNDEFINED).map(|p| p.0));
                    return Err(undefined);
                }
                if !layouts.iter().all(|(_, layout)| readable(*layout)) {
                    count(|n| n.unnamed += 1);
                }
            }
        }
    }
    #[cfg(feature = "monitors")]
    layoutwatch::ready(list, &found, &copies);
    if !there.is_empty() {
        crate::barriers::record_textures(&list.list, &there);
    }
    *touched = true;
    let raw = crate::rrraw::on(); // C3RAW
    let decoded = crate::rrdecode::record(
        list,
        copies.each_ref().map(|c| &c.texture),
        found.albedo_srgb,
        render,
        Some(depth),
        asked.planes,
        asked.depth_inverted,
        &camera,
        raw,
    );
    if !back.is_empty() {
        crate::barriers::record_textures(&list.list, &back);
    }
    list.hold(Box::new(copies));
    let (decoded, mut hit) = decoded.map_err(|why| (Miss::Decode, why))?;
    if raw {
        // C3RAW: the rays' own distances, and the surfaces of water and glass over the
        // scene's behind them. (The jitter as the title gives it.)
        let negated = if crate::dlss::jitter_negated() { -1.0 } else { 1.0 };
        let scene = crate::rrraw::Scene {
            render,
            title_depth: asked.depth,
            depth,
            camera: &camera,
            jitter: asked.frame.jitter.map(|v| v * negated),
        };
        hit = crate::rrraw::guides(list, &scene, &decoded);
    }
    Ok(Guides { decoded, hit, camera })
}

const NON_PIXEL_SHADER_RESOURCE: u32 = 0x40;

/// The title's global illumination quality is applied: whether its reflections are drawn at the
/// render's own size (`ultra`), which the hit distance's copy needs where the title's constants
/// cannot be read ([`crate::rrhit`]).
pub fn reflections_full(full: bool) {
    crate::rrhit::FULL.store(full, Relaxed);
}

/// Answers the title's dispatch with Ray Reconstruction. False: nothing was written to its
/// output, and Super Resolution is to answer it.
///
/// # Safety
/// As [`crate::dlss::evaluate`]: `list` is open and the frame's resources are live host textures,
/// `depth` its depth, in the layouts named there.
pub(crate) unsafe fn run(
    ngx: &Ngx,
    ctx: &Context,
    list: &crate::host::HostList,
    state: &mut crate::draw::State,
    asked: &Asked,
    depth: &ID3D12Resource,
) -> bool {
    count(|n| n.asked += 1);
    let render = asked.frame.render;
    let left = |why| {
        crate::rrraw::answered(false); // C3RAW
        crate::sunrays::upscaled(false); // C3LIGHT
        answers(Some(why));
        count(|n| n.left += 1);
        false
    };
    if BROKEN.load(Relaxed) {
        return left("a call of NVIDIA's failed");
    }
    if !turn() {
        count(|n| n.turned += 1);
        ctx.held.lock().unwrap_or_else(|e| e.into_inner()).0 = Hold::default();
        return left("its turn, LARP_RR");
    }
    if *ctx.refused.lock().unwrap_or_else(|e| e.into_inner()) == Some((render, asked.output)) {
        return left("NVIDIA's library does not make it at this size");
    }
    let mut touched = false;
    let fresh = guides(list, asked, depth, &mut touched);
    let mut held = ctx.held.lock().unwrap_or_else(|e| e.into_inner());
    let (hold, last) = &mut *held;
    let mut slot = ctx.feature.lock().unwrap_or_else(|e| e.into_inner());
    let fits = |f: &Arc<Feature>| f.render == render && f.output == asked.output && f.model == model();
    let (guides, reset, own) = match fresh {
        Ok(fresh) => {
            let kept = hold.evaluated();
            *last = Some(fresh.clone());
            (fresh, asked.frame.reset || !kept, true)
        }
        Err((miss, why)) => {
            count(|n| n.missed[miss as usize] += 1);
            // (A cut has nothing to do with the last guides.)
            let can = !asked.frame.reset && slot.as_ref().is_some_and(fits);
            match last.as_ref().filter(|_| hold.missed(can)) {
                Some(last) => (last.clone(), false, false),
                None => {
                    if touched {
                        state.after_foreign(list);
                    }
                    return left(why);
                }
            }
        }
    };
    let mut old = None;
    if !slot.as_ref().is_some_and(fits) {
        touched = true;
        let made = make(ngx, list.list.as_raw(), render, asked.output, asked.flags);
        old = slot.take();
        match made {
            Ok(made) => *slot = Some(Arc::new(made)),
            Err(result) => {
                *ctx.refused.lock().unwrap_or_else(|e| e.into_inner()) = Some((render, asked.output));
                *hold = Hold::default();
                broke("creating the feature", result);
            }
        }
    }
    let feature = slot.clone();
    drop(slot);
    drop(held);
    drop(old);
    let Some(feature) = feature else {
        if touched {
            state.after_foreign(list);
        }
        return left("a call of NVIDIA's failed");
    };
    #[cfg(feature = "monitors")] // C3GLIDE: a restart of ours; the title's are said in `dlss.rs`.
    if reset && !asked.frame.reset {
        tracing::info!("DLSS Ray Reconstruction: history restarted by us (the last frame was not its)");
    }
    let frame = Frame { reset, ..*asked.frame };
    crate::cardzones::own(list, "layer: DLSS Ray Reconstruction");
    // SAFETY: the caller's; the guides are textures of ours, readable and held by the list.
    let result = unsafe { evaluate(ngx, list.list.as_raw(), &feature, &frame, &guides) };
    state.after_foreign(list);
    // The list's run needs the feature and the guides: they go only after it.
    list.hold(Box::new(feature));
    list.hold(Box::new(guides.decoded));
    if !succeeded(result) {
        broke("evaluating", result);
        return left("a call of NVIDIA's failed");
    }
    ctx.last.store(true, Relaxed);
    RAN.fetch_add(1, Relaxed);
    crate::rrraw::answered(true); // C3RAW
    crate::sunrays::upscaled(true); // C3LIGHT
    answers(None);
    count(|n| {
        if own { n.ran += 1 } else { n.held += 1 }
        n.hit += u64::from(guides.hit);
    });
    true
}

/// Makes the feature on `list` for this render and output size; NGX's result where it does not.
pub(crate) fn make(ngx: &Ngx, list: *mut c_void, render: [u32; 2], output: [u32; 2], flags: i32) -> Result<Feature, u32> {
    let _zone = larp_tracy::zone!("upscaler: make the Ray Reconstruction feature");
    let _held = crate::dlss::lock();
    let mut params = std::ptr::null_mut();
    // SAFETY: the export; it writes the map's pointer.
    let result = unsafe { (ngx.allocate)(&mut params) };
    if !succeeded(result) || params.is_null() {
        return Err(result);
    }
    let map = Map { params, layout: ngx.layout };
    let quality = crate::dlss::perf_quality(render[0] as f32 / output[0].max(1) as f32);
    map.set_u32(c"CreationNodeMask", 1);
    map.set_u32(c"VisibilityNodeMask", 1);
    map.set_u32(c"Width", render[0]);
    map.set_u32(c"Height", render[1]);
    map.set_u32(c"OutWidth", output[0]);
    map.set_u32(c"OutHeight", output[1]);
    map.set_i32(c"PerfQualityValue", quality);
    map.set_i32(c"DLSS.Feature.Create.Flags", flags);
    map.set_i32(c"DLSS.Enable.Output.Subrects", 0);
    map.set_i32(c"FreeMemOnReleaseFeature", 1);
    // One pass for denoising and upscaling; roughness in the normals' alpha; the depth is the
    // card's own, not a linear one.
    map.set_i32(c"DLSS.Denoise.Mode", 1);
    map.set_u32(c"DLSS.Roughness.Mode", 1);
    map.set_u32(c"DLSS.Use.HW.Depth", 1);
    let model = model();
    for hint in HINTS {
        map.set_u32(hint, model);
    }
    let memory = |when| {
        if let Some(host) = crate::host::host() {
            host.log_video_memory(when);
        }
    };
    memory("right before the DLSS Ray Reconstruction feature is made");
    let mut handle = std::ptr::null_mut();
    // SAFETY: an open host list, a map of the core's and its out pointer.
    let result = unsafe { (ngx.create)(list, FEATURE, params, &mut handle) };
    memory("right after the DLSS Ray Reconstruction feature is made");
    if !succeeded(result) || handle.is_null() {
        // SAFETY: a map from `allocate`.
        unsafe { (ngx.destroy)(params) };
        return Err(result);
    }
    tracing::info!(
        render = format_args!("{}x{}", render[0], render[1]),
        output = format_args!("{}x{}", output[0], output[1]),
        mode = crate::dlss::mode_name(quality),
        preset = model_name(model),
        flags = format_args!("{flags:#x}"),
        "DLSS Ray Reconstruction: feature made"
    );
    Ok(Feature { handle: handle as usize, params: params as usize, render, output, model, camera: Mutex::new([[[0.0; 4]; 4]; 2]) })
}

/// Evaluates `feature` on `frame` and `guides` into `list`. NGX's result.
///
/// # Safety
/// As [`crate::dlss::evaluate`], and the guides are in a state a compute shader reads.
pub(crate) unsafe fn evaluate(ngx: &Ngx, list: *mut c_void, feature: &Feature, frame: &Frame, guides: &Guides) -> u32 {
    let map = Map { params: feature.params as *mut Params, layout: ngx.layout };
    let _held = crate::dlss::lock();
    crate::dlss::set_frame(&map, frame);
    let out = &guides.decoded;
    map.set_resource(c"DLSS.Input.DiffuseAlbedo", out.albedo.as_raw());
    map.set_resource(c"DLSS.Input.SpecularAlbedo", out.specular.as_raw());
    map.set_resource(c"GBuffer.Normals", out.normal_roughness.as_raw());
    let hit = if guides.hit { out.hit_distance.as_raw() } else { std::ptr::null_mut() };
    map.set_resource(c"DLSSD.SpecularHitDistance", hit);
    let mut camera = feature.camera.lock().unwrap_or_else(|e| e.into_inner());
    *camera = guides.camera;
    let [to_view, to_clip] = &mut *camera;
    map.set_pointer(c"WorldToViewMatrix", to_view.as_mut_ptr().cast());
    map.set_pointer(c"ViewToClipMatrix", to_clip.as_mut_ptr().cast());
    // SAFETY: the caller's; a live feature and its map, and the matrices are the feature's.
    unsafe { (ngx.evaluate)(list, feature.handle as *const c_void, map.params, std::ptr::null()) }
}

#[cfg(test)]
mod tests {
    #[test]
    fn rr_interval_ends_after_the_last_answer() {
        let mut counts = super::Counts { asked: 308, ran: 268, left: 39, ..Default::default() };
        assert!(!counts.complete());
        counts.held += 1;
        assert!(counts.complete());
        counts.asked += 1;
        counts.turned += 1;
        assert!(!counts.complete());
        counts.left += 1;
        assert!(counts.complete());
    }

    use super::*;

    #[test]
    fn a_short_gap_runs_on_the_last_guides_a_long_one_does_not() {
        let mut h = Hold::default();
        // Nothing ran yet: nothing to run on.
        assert!(!h.missed(true));
        assert!(!h.evaluated(), "the first starts its history");
        assert!(h.evaluated());
        for _ in 0..HOLD_FRAMES {
            assert!(h.missed(true));
        }
        assert!(!h.missed(true));
        // Left to Super Resolution: nothing is held until it ran again, with a history anew.
        assert!(!h.missed(true));
        assert!(!h.evaluated());
        assert!(h.missed(true));
        assert!(h.evaluated(), "a held gap keeps the history");
        // A feature of another size, or a cut.
        assert!(!h.missed(false));
        assert!(!h.evaluated());
    }

    #[test]
    fn the_model_is_f_unless_named() {
        assert_eq!([None, Some("F"), Some("what")].map(model_of), [MODEL_F; 3]);
        assert_eq!([Some("d"), Some(" E "), Some("default")].map(model_of), [MODEL_D, 5, DEFAULT_MODEL]);
    }

    #[test]
    fn turns_are_by_seconds_or_by_passes() {
        assert_eq!(["", "1", "alternate:", "alternate:0.5"].map(turns_of), [Turns::None; 4]);
        assert_eq!(["alternate:5", " passes "].map(turns_of), [Turns::Seconds(5.0, 2), Turns::Passes(2)]);
        assert_eq!(["alternate3:5", "passes3"].map(turns_of), [Turns::Seconds(5.0, 3), Turns::Passes(3)]);
        let (raw, filtered, without) = ((true, true), (true, false), (false, false));
        assert_eq!([0, 1, 2, 3].map(|p| Turns::Passes(2).now(0.0, p).0), [true, true, false, true]);
        assert!(Turns::Passes(2).now(0.0, 1).1, "raw or not as the settings have it");
        assert_eq!([0, 1, 2, 3, 4].map(|p| Turns::Passes(3).now(0.0, p)), [raw, raw, filtered, without, raw]);
        assert_eq!([0.0, 6.0, 11.0, 15.0].map(|s| Turns::Seconds(5.0, 3).now(s, 0)), [raw, filtered, without, raw]);
        assert_eq!([0.0, 6.0].map(|s| Turns::Seconds(5.0, 2).now(s, 0).0), [true, false]);
    }

    /// On the card: the feature is made at the sizes the title renders at and evaluated on the
    /// decode's own formats, and a flat still picture comes back as bright as it went in.
    #[test]
    #[ignore = "the card and NVIDIA's runtime: LARP_DLSS_PATH; LARP_STREAMLINE_DIR as in the game; --test-threads 1"]
    fn ray_reconstruction_keeps_a_still_picture_on_the_card() {
        use windows::Win32::Graphics::Direct3D12::*;
        use windows::Win32::Graphics::Dxgi::Common::*;
        const HALF: [u16; 4] = [0x34CD, 0x34CD, 0x34CD, 0x3C00]; // 0.3, 0.3, 0.3, 1
        let device = &crate::host::host().expect("a host device").device;
        eprintln!("NGX: {:?}; Streamline up: {}", crate::dlss::prepare(), crate::streamline::active());
        let ngx = crate::dlss::ngx().expect("NGX ready (DLSS available: LARP_DLSS_PATH)");
        assert!(ngx.rr, "Ray Reconstruction is there (nvngx_dlssd.dll in LARP_DLSS_PATH)");
        // SAFETY: plain object creation; the test's own queue, lists and fence; each list is
        // closed before it runs and waited for.
        unsafe {
            let queue: ID3D12CommandQueue = device
                .CreateCommandQueue(&D3D12_COMMAND_QUEUE_DESC { Type: D3D12_COMMAND_LIST_TYPE_DIRECT, ..Default::default() })
                .expect("a queue");
            let allocator: ID3D12CommandAllocator = device.CreateCommandAllocator(D3D12_COMMAND_LIST_TYPE_DIRECT).expect("an allocator");
            let list: ID3D12GraphicsCommandList =
                device.CreateCommandList(0, D3D12_COMMAND_LIST_TYPE_DIRECT, &allocator, None).expect("a list");
            let fence: ID3D12Fence = device.CreateFence(0, D3D12_FENCE_FLAG_NONE).expect("a fence");
            let mut sent = 0u64;
            let mut submit = || {
                list.Close().expect("the list closes");
                queue.ExecuteCommandLists(&[Some(list.cast::<ID3D12CommandList>().expect("a command list"))]);
                sent += 1;
                queue.Signal(&fence, sent).expect("a signal");
                let began = Instant::now();
                while fence.GetCompletedValue() < sent {
                    assert!(began.elapsed().as_secs() < 30, "the card did not finish in 30 s");
                    std::thread::sleep(std::time::Duration::from_millis(1));
                }
                device.GetDeviceRemovedReason().expect("the device is there");
                allocator.Reset().expect("the allocator resets");
                list.Reset(&allocator, None).expect("the list resets");
            };
            let made = |desc: &D3D12_RESOURCE_DESC, kind, state| -> ID3D12Resource {
                let heap = D3D12_HEAP_PROPERTIES { Type: kind, ..Default::default() };
                let mut made: Option<ID3D12Resource> = None;
                device.CreateCommittedResource(&heap, D3D12_HEAP_FLAG_NONE, desc, state, None, &mut made).expect("a resource");
                made.expect("a resource")
            };
            let buffer = |bytes: u64, kind, state| {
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
                made(&desc, kind, state)
            };
            let texture = |size: [u32; 2], format, state| {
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
                made(&desc, D3D12_HEAP_TYPE_DEFAULT, state)
            };
            let row = |w: u32, texel: u32| (w * texel).next_multiple_of(256);
            let placed = |buffer: &ID3D12Resource, size: [u32; 2], format, texel| D3D12_TEXTURE_COPY_LOCATION {
                pResource: std::mem::transmute_copy(buffer),
                Type: D3D12_TEXTURE_COPY_TYPE_PLACED_FOOTPRINT,
                Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 {
                    PlacedFootprint: D3D12_PLACED_SUBRESOURCE_FOOTPRINT {
                        Offset: 0,
                        Footprint: D3D12_SUBRESOURCE_FOOTPRINT { Format: format, Width: size[0], Height: size[1], Depth: 1, RowPitch: row(size[0], texel) },
                    },
                },
            };
            let whole = |texture: &ID3D12Resource| D3D12_TEXTURE_COPY_LOCATION {
                pResource: std::mem::transmute_copy(texture),
                Type: D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX,
                Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 { SubresourceIndex: 0 },
            };
            let read = D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE;
            for (render, output) in [([2288, 960], [3440, 1440]), ([1920, 1072], [1920, 1080]), ([3440, 1440], [3440, 1440])] {
                let rgba16 = DXGI_FORMAT_R16G16B16A16_FLOAT;
                // Each texture filled with one texel's bytes through an upload buffer of its own.
                let mut uploads = Vec::new();
                let filled = |uploads: &mut Vec<ID3D12Resource>, format, texel: &[u8]| {
                    let t = texture(render, format, D3D12_RESOURCE_STATE_COPY_DEST);
                    let pitch = row(render[0], texel.len() as u32);
                    let up = buffer(u64::from(pitch * render[1]), D3D12_HEAP_TYPE_UPLOAD, D3D12_RESOURCE_STATE_GENERIC_READ);
                    let mut at = std::ptr::null_mut();
                    up.Map(0, None, Some(&mut at)).expect("the upload maps");
                    let bytes = std::slice::from_raw_parts_mut(at.cast::<u8>(), (pitch * render[1]) as usize);
                    for line in bytes.chunks_exact_mut(pitch as usize) {
                        for t in line[..render[0] as usize * texel.len()].chunks_exact_mut(texel.len()) {
                            t.copy_from_slice(texel);
                        }
                    }
                    up.Unmap(0, None);
                    list.CopyTextureRegion(&whole(&t), 0, 0, 0, &placed(&up, render, format, texel.len() as u32), None);
                    list.ResourceBarrier(&[crate::host::transition(&t, D3D12_RESOURCE_STATE_COPY_DEST, read)]);
                    uploads.push(up);
                    t
                };
                let halves = |v: [u16; 4]| v.map(u16::to_le_bytes).concat();
                let color = filled(&mut uploads, rgba16, &halves(HALF));
                let depth = filled(&mut uploads, DXGI_FORMAT_R32_FLOAT, &0.01f32.to_le_bytes());
                let vectors = filled(&mut uploads, DXGI_FORMAT_R16G16_FLOAT, &[0; 4]);
                // Albedo 0.5, normals towards the camera with roughness 0.5, a little specular.
                let decoded = Arc::new(Outputs {
                    albedo: filled(&mut uploads, rgba16, &halves([0x3800, 0x3800, 0x3800, 0x3C00])),
                    normal_roughness: filled(&mut uploads, rgba16, &halves([0, 0, 0xBC00, 0x3800])),
                    specular: filled(&mut uploads, rgba16, &halves([0x2A66, 0x2A66, 0x2A66, 0x3C00])),
                    hit_distance: filled(&mut uploads, DXGI_FORMAT_R16_FLOAT, &0x4900u16.to_le_bytes()),
                });
                let out = texture(output, rgba16, D3D12_RESOURCE_STATE_UNORDERED_ACCESS);
                let flags = crate::dlss::create_flags(0x9, false);
                let feature = make(ngx, list.as_raw(), render, output, flags)
                    .unwrap_or_else(|r| panic!("NGX refused Ray Reconstruction from {render:?} to {output:?}: {r:#x}"));
                submit();
                let near = 0.1f32;
                let y = 1.0 / (0.5f32 * 0.8).tan();
                let camera = [
                    [[1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0], [0.0, 0.0, 0.0, 1.0]],
                    [
                        [y * output[1] as f32 / output[0] as f32, 0.0, 0.0, 0.0],
                        [0.0, y, 0.0, 0.0],
                        [0.0, 0.0, -near / (1000.0 - near), 1.0],
                        [0.0, 0.0, 1000.0 * near / (1000.0 - near), 0.0],
                    ],
                ];
                let guides = Guides { decoded, hit: true, camera };
                for n in 0..16 {
                    let frame = Frame {
                        color: color.as_raw(),
                        depth: depth.as_raw(),
                        vectors: vectors.as_raw(),
                        exposure: None,
                        out: out.as_raw(),
                        jitter: [0.0, 0.0],
                        scale: [1.0, 1.0],
                        render,
                        pre_exposure: 1.0,
                        frame_ms: 16.7,
                        reset: n == 0,
                    };
                    let result = evaluate(ngx, list.as_raw(), &feature, &frame, &guides);
                    assert!(succeeded(result), "the evaluation failed: {result:#x}");
                    submit();
                }
                let pitch = row(output[0], 8);
                let back = buffer(u64::from(pitch * output[1]), D3D12_HEAP_TYPE_READBACK, D3D12_RESOURCE_STATE_COPY_DEST);
                list.ResourceBarrier(&[crate::host::transition(&out, D3D12_RESOURCE_STATE_UNORDERED_ACCESS, D3D12_RESOURCE_STATE_COPY_SOURCE)]);
                list.CopyTextureRegion(&placed(&back, output, rgba16, 8), 0, 0, 0, &whole(&out), None);
                submit();
                let mut at = std::ptr::null_mut();
                back.Map(0, None, Some(&mut at)).expect("the read-back maps");
                let (mut least, mut most) = (u16::MAX, 0u16);
                for y in (16..output[1] - 16).step_by(13) {
                    for x in (16..output[0] - 16).step_by(17) {
                        // (Halves above 0 are in the order of their bits.)
                        let green = at.cast::<u8>().add((y * pitch + x * 8 + 2) as usize).cast::<u16>().read();
                        (least, most) = (least.min(green), most.max(green));
                    }
                }
                back.Unmap(0, None);
                eprintln!("Ray Reconstruction {render:?} to {output:?}: 0x34CD (0.3) came back as {least:#x} to {most:#x}");
                // 0.27 to 0.33.
                assert!(least >= 0x3452 && most <= 0x3548, "the still picture did not come back as it went in");
            }
        }
    }
}
