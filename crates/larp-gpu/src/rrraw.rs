//! C3RAW (docs/topics/ray-reconstruction.md "Raw reflections"): the title's reflections go to
//! DLSS Ray Reconstruction as their rays found them, not through the title's own denoising.
//!
//! The title traces a ray a pixel (or a square of four), and makes a picture of them in three
//! steps: a spatial filter, a temporal resolve over the frames before, and a blur. Ray
//! Reconstruction is a denoiser of its own and sees best what no other has smeared. While it
//! answers and the setting asks for it ([`on`]):
//!
//! - the title is told each frame that its reflections' history is gone, not to trace less than
//!   it can and to leave its screen space rays and its filter out (`larp-hle`'s `rrtitle`), so
//!   its first-frame resolve runs each frame. C3LIGHT: where rough ground is to show the title's own resolve it keeps both
//!   ([`titles_filters`]);
//! - five of its programs run in a translation of their own with the ray's own direction and word
//!   kept where the title folds them into its filters (`larp_shader::emit` `RR_RAW`;
//!   [`in_place`]);
//! - after its programs' dispatches ([`after`]) passes of ours (`shaders`, `pass`) take what the
//!   rays were, how far they went and how far the title fades their surface's reflection out, and
//!   write the resolves' outputs again from the rays: the opaque ones weighted against their
//!   neighbours and dimmed by the fade, the glass' and the water's as they are ([`water_mode`]);
//! - the guides of Ray Reconstruction get the rays' own distances, the surface the rays left where a film of
//!   water or a lacquer covers the G-buffer's ([`Kind::Surface`]), and where water or glass
//!   stands before the scene their surface ([`guides`]).
//!
//! Lists are recorded ahead and by several threads, but all run on the one direct queue in the
//! title's order: what one pass leaves for another lies in resources of ours with stamps the card
//! keeps (`shaders` [`STAMPS`]), and nothing here follows a frame on the CPU.
//!
//! Beer's raw reflections of larp-more-better 0.8.1 (GPL-3.0-or-later;
//! docs/topics/upstream.md), whole-run mode, with their weighting, distance search and surface
//! guides; what is different here is in the topic.
//!
//! [`STAMPS`]: shaders::STAMPS

mod pass;
mod shaders;

use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering::Relaxed};
use std::sync::{Arc, Mutex, OnceLock};

use windows::Win32::Graphics::Direct3D12::ID3D12Resource;

use crate::descriptor::View;
use crate::host::HostList;
use crate::object::This;
use crate::pipeline::Shader;
use crate::pipeline::host::HostPipeline;
use crate::pipeline::make::Pending;
use crate::rrdecode::Outputs;

pub(crate) use pass::Gate;
use pass::{Call, Source};
use shaders::{Kind, Set};

/// A place in the title's root tables: the table, and the dwords into it.
pub(crate) type Slot = (usize, u64);

/// The constants of the title's reflections, of their scales, and the depth and exposure, in its
/// frame table.
const FRAME: Slot = (0, 1032);
/// (A structured buffer in the title's tables, not a constant buffer: `crate::draw`
/// `buffer_constants`.)
const SCALES: Slot = (0, 176);
const EXPOSURE: Slot = (0, 688);
const DEPTH: Slot = (0, 752);
const GLASS_LAYER: Slot = (0, 936);
/// The opaque rays' words, at the program that makes them and at their cull.
const PREPASS_RAYS: Slot = (1, 136);
const CULL_RAYS: Slot = (1, 72);
/// The surfaces' class numbers, at the program that sorts the pixels.
const NUMBERS: Slot = (1, 16);
/// C3LIGHT: there too, the normal and roughness of the layer each pixel's ray leaves: what the opaque rays' program and their
/// resolve read ([`RESOLVE_MATERIAL`]).
const LAYER: Slot = (1, 24);
/// The opaque resolve: the samples and the material; its colour as a colour, and as words.
const RESOLVE_SAMPLES: Slot = (1, 48);
const RESOLVE_MATERIAL: Slot = (1, 96);
const RESOLVE_PLAIN: Slot = (1, 120);
const RESOLVE_PACKED: Slot = (1, 136);
/// The water's program and the water's and the glass' resolves.
const WATER_DEPTH: Slot = (1, 24);
const WATER_SURFACE: Slot = (1, 72);
const LAYER_DISTANCE: Slot = (1, 16);
const LAYER_OWNERS: Slot = (1, 40);
const LAYER_SAMPLES: Slot = (1, 72);
const LAYER_PLAIN: Slot = (1, 80);
const LAYER_PACKED: Slot = (1, 88);
/// The rays' distance, their words and the view constants they were made with, where the opaque
/// reflections are brought to the render's size: by a dispatch, by a draw.
const TRACE: [Slot; 3] = [(1, 16), (1, 32), (1, 88)];
const DRAWN_TRACE: [Slot; 3] = [(1, 8), (1, 32), (1, 96)];

/// What a program of the title's is here.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Role {
    /// Makes the opaque rays; writes their words again; makes the water's; only a sibling.
    Prepass,
    Cull,
    WaterPrepass,
    Material,
    /// The resolves of a first frame.
    Resolve,
    WaterResolve,
    AlphaResolve,
    /// Read the opaque rays' distances ([`TRACE`], [`DRAWN_TRACE`]).
    Trace,
    DrawnTrace,
    /// The title's own denoising and its screen space rays: none is to run.
    Filter,
}

/// A program of the title's reflections: its role, and its place in [`ROLES`].
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Part {
    pub(crate) role: Role,
    place: usize,
}

/// Every program with a role. The first five are those with a sibling, in
/// `larp_shader::emit::RR_RAW`'s order.
const ROLES: [(u64, Role); 19] = [
    (0xfd83_93c7_f4e0_e3da, Role::Prepass),      // CS_RayPrePass_Opaque
    (0x0494_59e0_c78e_0d50, Role::WaterPrepass), // CS_RayPrePass_Water
    (0x1127_6d0c_8bbe_180a, Role::WaterPrepass), // CS_RayPrePass_Water_SSR
    (0x03e3_e267_83a5_799b, Role::Cull),         // CS_RayBudgeting_Cull_RayBinning
    (0xf0c9_1b4d_2578_f5bf, Role::Material),     // CS_GenerateMaterialMasks
    (0x4031_c6c0_5fa7_ec48, Role::Resolve),      // CS_TemporalResolveOpaque_FrameStatistics
    (0x441c_0b39_40dd_fa2d, Role::WaterResolve), // CS_TemporalResolveWater
    (0x1069_ceb5_74bc_92ca, Role::AlphaResolve), // CS_TemporalResolveAlpha
    (0x6338_1c32_50b2_87fa, Role::Trace),        // CS_SpatialFilter_Std
    (0xb0b1_3939_3368_8a5a, Role::DrawnTrace),   // PS_TiledUpscale_FrameStats_PBR_MATERIAL_COUNT
    (0x791a_92af_b55b_daf6, Role::DrawnTrace),   // PS_TiledUpscale_FrameStats_PBR_MATERIAL_STANDARD
    (0xff6f_df23_ce0b_9048, Role::Filter),       // CS_SpatialFilter
    (0x7188_3e40_620a_567a, Role::Filter),       // CS_TemporalResolve2_Opaque_FrameStatistics
    (0x6547_aeee_f562_cc81, Role::Filter),       // CS_TemporalResolve1_Opaque
    (0x3499_2f2b_65a7_89a5, Role::Filter),       // CS_TemporalResolve1_Alpha
    (0x6fad_2980_c277_4c90, Role::Filter),       // CS_UpdateHistory
    (0xac0a_990d_1e41_00f9, Role::Filter),       // CS_BilateralBlurTilingClear
    (0xdce0_85c0_7b94_14b6, Role::Filter),       // CS_BilateralBlur
    (0x7168_dd78_1ca7_efb9, Role::Filter),       // CS_RayPrePass_Opaque_SSR
];
const SIBLINGS: usize = larp_shader::emit::RR_RAW.len();
/// The place of the opaque resolve that brings half of the pixels to the render's size.
const FROM_HALF: usize = 12;

/// The part of a pipeline: of its compute program, or of the pixel program of one that draws.
pub(crate) fn part(stage: &str, hash: &str) -> Option<Part> {
    let hash = u64::from_str_radix(hash, 16).ok()?;
    let place = ROLES.iter().position(|(h, _)| *h == hash)?;
    let role = ROLES[place].1;
    (stage == if role == Role::DrawnTrace { "pixel" } else { "compute" }).then_some(Part { role, place })
}

impl Role {
    /// The constants a pass of the role reads: at `b1` and `b2`.
    pub(crate) fn constants(self) -> [Option<Slot>; 2] {
        match self {
            Role::WaterPrepass => [None, Some(FRAME)],
            Role::Resolve | Role::WaterResolve | Role::AlphaResolve => [Some(SCALES), Some(FRAME)],
            Role::Trace => [Some(TRACE[2]), None],
            Role::DrawnTrace => [Some(DRAWN_TRACE[2]), None],
            Role::Prepass | Role::Cull | Role::Material | Role::Filter => [None; 2],
        }
    }
}

/// Asked for by the settings ([`ask`]): 0 not said, 1 no, 2 yes.
static ASKED: AtomicU32 = AtomicU32::new(0);
/// The title's side is there, with how it sets its reflections' size ([`arm`]).
static TITLE: OnceLock<Result<fn(bool), String>> = OnceLock::new();
/// The title's frame under way is one with raw reflections ([`title_frame`]).
static ON: AtomicBool = AtomicBool::new(false);
/// The passes failed too often: not again in this run.
static BROKEN: AtomicBool = AtomicBool::new(false);
/// The last reason they are not on, for [`status`].
static WHY: Mutex<Option<&'static str>> = Mutex::new(None);

/// Asks for raw reflections under Ray Reconstruction; from any thread, taken at the title's frame
/// reset (`crate::dlss`).
pub fn ask(on: bool) {
    ASKED.store(if on { 2 } else { 1 }, Relaxed);
}

/// Whether they are asked for: the setting; on where nothing was said.
pub(crate) fn asked() -> bool {
    ASKED.load(Relaxed) != 1
}

/// The title's side: placed, with what sets its reflections to the render's own size (`true`) or
/// as the title has them (from the title's next frame reset on); or why not.
pub fn arm(title: Result<fn(bool), String>) {
    if let Err(why) = &title {
        tracing::warn!("raw reflections: not there in this run: {why}");
    }
    let _ = TITLE.set(title);
}

/// What the title takes at its frame reset, or before its first one: raw reflections, with a ray to each pixel, or not.
pub(crate) fn taken(raw: bool) {
    let Some(Ok(size)) = TITLE.get() else { return };
    size(raw);
    if crate::rrhit::FULL_RAW.swap(raw, Relaxed) != raw {
        tracing::info!(
            "raw reflections: the title's reflections are made at {} from this frame reset on",
            if raw { "the render's own size" } else { "the title's size" }
        );
    }
    if raw {
        prepare();
    }
}

/// Whether raw reflections can be in this run.
pub(crate) fn there() -> bool {
    matches!(TITLE.get(), Some(Ok(_))) && !crate::nort::off()
}

/// Frames since Ray Reconstruction last answered after which the title denoises for itself again.
const GONE: u64 = 4;
/// Dispatches in a row Ray Reconstruction answered before the reflections are raw: a load's first
/// frames come and go.
const SETTLED: u32 = 8;
static ANSWERED: AtomicU32 = AtomicU32::new(0);
static ANSWERED_AT: AtomicU64 = AtomicU64::new(0);

/// Ray Reconstruction answered a dispatch, or left it to Super Resolution.
pub(crate) fn answered(by_reconstruction: bool) {
    if by_reconstruction {
        ANSWERED.fetch_add(1, Relaxed);
        ANSWERED_AT.store(crate::frame::current(), Relaxed);
    } else {
        ANSWERED.store(0, Relaxed);
    }
}

/// Why the frame is not one with raw reflections; the first reason that holds.
fn why_not() -> Option<&'static str> {
    match TITLE.get() {
        None => return Some("the title's side is not placed"),
        Some(Err(_)) => return Some("this build of the title is not the one they are known for"),
        Some(Ok(_)) => {}
    }
    if !crate::dlss::raw_taken() {
        return Some("not asked for");
    }
    if crate::nort::off() {
        return Some("ray tracing is off");
    }
    if BROKEN.load(Relaxed) {
        return Some("their passes failed");
    }
    if !crate::rr::raw_turn() {
        return Some("not their turn, LARP_RR");
    }
    match pass::ready() {
        Ok(true) => {}
        Ok(false) => return Some("their passes are being made"),
        Err(_) => return Some("their passes could not be made"),
    }
    if !(0..SIBLINGS).all(|i| sibling(i).is_some()) {
        return Some("the title's programs are being made for them");
    }
    let since = crate::frame::current().saturating_sub(ANSWERED_AT.load(Relaxed));
    if ANSWERED.load(Relaxed) < SETTLED || since > GONE {
        return Some("Ray Reconstruction does not answer");
    }
    None
}

/// The title is about to make its next frame's reflections: whether raw.
pub fn title_frame() -> bool {
    let why = why_not();
    let now = why.is_none();
    count(if now { N::Frames } else { N::Others }, 1);
    let was = ON.swap(now, Relaxed);
    let said = std::mem::replace(&mut *WHY.lock().unwrap_or_else(|e| e.into_inner()), why);
    if was != now {
        count(N::Switches, 1);
        tracing::info!("raw reflections: {}", why.map_or("on".to_owned(), |why| format!("off ({why})")));
    } else if said != why
        && let Some(why) = why
    {
        tracing::debug!("raw reflections: still off ({why})");
    }
    now
}

/// Whether the title's frame under way is one with raw reflections.
#[inline]
pub(crate) fn on() -> bool {
    ON.load(Relaxed)
}

/// For the settings menu, while Ray Reconstruction answers.
pub(crate) fn status() -> String {
    if on() {
        return "Its reflections are raw.".to_owned();
    }
    let why = *WHY.lock().unwrap_or_else(|e| e.into_inner());
    format!("Its reflections are the title's filtered ones{}.", why.map(|why| format!(" ({why})")).unwrap_or_default())
}

/// For the option of its own in the settings menu.
pub fn option_status() -> String {
    if let Some(Err(why)) = TITLE.get() {
        return format!("Raw ones are not there: {why}.");
    }
    if !crate::dlss::reconstructs() {
        return "For DLSS RR, which does not answer now.".to_owned();
    }
    status()
}

/// The title's containers of the five programs with a sibling, and the siblings.
static SHADERS: [OnceLock<Arc<Shader>>; SIBLINGS] = [const { OnceLock::new() }; SIBLINGS];
static MADE: [OnceLock<Arc<Pending>>; SIBLINGS] = [const { OnceLock::new() }; SIBLINGS];
/// The siblings are to be made as their programs come.
static PREPARED: AtomicBool = AtomicBool::new(false);

/// Ray Reconstruction is taken with raw reflections: the passes and the siblings are made.
pub(crate) fn prepare() {
    if !there() {
        return;
    }
    PREPARED.store(true, Relaxed);
    pass::prepare();
    // C3LIGHT
    static LINE: std::sync::Once = std::sync::Once::new();
    LINE.call_once(|| {
        crate::threadset::each_step(water_line);
        crate::threadset::each_step(surface_line);
    });
    for (shader, made) in SHADERS.iter().zip(&MADE) {
        if let Some(shader) = shader.get() {
            made.get_or_init(|| crate::pipeline::make::raw_of(shader));
        }
    }
}

/// The title made a pipeline of `shaders`.
pub(crate) fn created(shaders: &[Arc<Shader>]) {
    let [shader] = shaders else { return };
    let Some(Part { place, .. }) = part(shader.stage, &shader.hash).filter(|p| p.place < SIBLINGS) else { return };
    let _ = SHADERS[place].set(shader.clone());
    if PREPARED.load(Relaxed) {
        MADE[place].get_or_init(|| crate::pipeline::make::raw_of(shader));
    }
}

fn sibling(place: usize) -> Option<&'static HostPipeline> {
    MADE[place].get()?.made()
}

/// The pipeline to dispatch in place of the title's `p`: its sibling, while the reflections are
/// raw.
#[inline]
pub(crate) fn in_place(p: &HostPipeline) -> &HostPipeline {
    match p.raw {
        Some(part) if on() => swapped(p, part),
        _ => p,
    }
}

fn swapped(p: &HostPipeline, part: Part) -> &HostPipeline {
    // C3LIGHT: with the title's own filters its fade stays its own too, rays left out by a dither that they even out: dimmed after the
    // resolve it would be in their history, and dim that again in every frame.
    if part.place >= SIBLINGS || (part.role == Role::Material && title_mask()) {
        return p;
    }
    match sibling(part.place) {
        Some(sibling) => {
            count(N::Siblings, 1);
            sibling
        }
        None => p,
    }
}

/// The grids things were last taken at: the opaque rays, their distances, the water's, the glass'.
static GRIDS: [AtomicU64; 4] = [const { AtomicU64::new(0) }; 4];
const RAYS: usize = 0;
const DISTANCES: usize = 1;
const WATER: usize = 2;
const GLASS: usize = 3;

fn grid_kept(of: usize, grid: [u32; 2]) {
    GRIDS[of].store(u64::from(grid[0]) | u64::from(grid[1]) << 32, Relaxed);
}

fn grid_of(of: usize) -> [u32; 2] {
    let packed = GRIDS[of].load(Relaxed);
    [packed as u32, (packed >> 32) as u32]
}

/// The pixels of a texture of `size` that hold a scene of `render` pixels: all of them, a ray to
/// each, or a quarter; `None` where it is of another view's.
fn grid(size: [u32; 2], render: [u32; 2], full: bool) -> Option<[u32; 2]> {
    let half = render.map(|n| n.div_ceil(2));
    if size == render || size == half {
        return Some(size);
    }
    // (A texture with room to spare holds the one the title's quality has.)
    let wanted = if full { render } else { half };
    (size[0] >= wanted[0] && size[1] >= wanted[1]).then_some(wanted)
}

const R32_UINT: u32 = 42;
const R16_UNORM: u32 = 56;
/// C3LIGHT: the formats of four bytes the layer may have: BGRA, which the title takes, and RGBA; each as a texture of ours without a
/// view's own word has it too (typeless).
const LAYER_FORMATS: [u32; 4] = [87, 90, 28, 27];
const R16G16_FLOAT: u32 = 34;
/// The float formats a resolve writes a plain colour in.
const PLAIN: [u32; 2] = [10, 26];

/// C3LIGHT: what Ray Reconstruction gets of the water (`LARP_RR_WATER`, a trial's `water`):
///
/// - 3 or `held`, ours: the rays, their light held down among their neighbours where lamps and dark lie side by side, by the title's own
///   rule ([`shaders`] `LAYER`), and all water told of (`WATER_GUIDE`). A lamp's thin picture on a wave is there in one frame and gone in
///   the next: at its full light that is what flickers;
/// - 2 or `ray`: the bare rays, all water told of;
/// - 1 or `title`: the title's own resolve in their place. It is made for reflections of half the size: at the render's own the two
///   bits by which it knows a pixel's ray are 0, so three pixels in four show a ray of up to two pixels away by a pattern that stands
///   still, and the mean of nine bent samples takes a quarter of the light. Kept to compare with;
/// - 0 or `old`: the bare rays, and only water with some roughness told of, as it was.
fn water_mode() -> u32 {
    static OWN: OnceLock<u32> = OnceLock::new();
    let own = *OWN.get_or_init(|| match std::env::var("LARP_RR_WATER").as_deref().map(str::trim) {
        Err(_) | Ok("" | "held" | "3") => WATER_HELD,
        Ok("ray" | "2") => WATER_TOLD,
        Ok("title" | "1") => WATER_TITLES,
        Ok("old" | "0") => 0,
        Ok(text) => {
            tracing::warn!("LARP_RR_WATER={text}: not held, ray, title or old; the water's rays are held");
            WATER_HELD
        }
    });
    crate::trial::value(crate::trial::Name::Water).map_or(own, |v| v.clamp(0.0, 3.0) as u32)
}

/// How many pixels round a ray of the water's hold its light down, and from which spread of light among them on.
fn water_among() -> (u32, f32) {
    if water_mode() == WATER_HELD { (3, 0.02) } else { (0, 0.0) }
}
const WATER_TITLES: u32 = 1;
const WATER_TOLD: u32 = 2;
const WATER_HELD: u32 = 3;

/// C3LIGHT: a number of a start's switch, from 0 to `most`; `own` where it says nothing.
fn number(switch: &str, own: f32, most: f32) -> f32 {
    let Ok(text) = std::env::var(switch) else { return own };
    let text = text.trim();
    if text.is_empty() {
        return own;
    }
    match text.parse::<f32>() {
        Ok(value) if (0.0..=most).contains(&value) => value,
        _ => {
            tracing::warn!("{switch}={text}: not a number from 0 to {most}; {own} it is");
            own
        }
    }
}

/// C3LIGHT: what Ray Reconstruction is told of a reflecting surface: 0 the G-buffer's material alone, 1 the layer its ray left
/// ([`shaders`] `SURFACE`), 2 that, widened by the spread of the normals around it (`LARP_RR_ROUGHGUIDE`, a trial's `roughguide`; 4 more
/// is [`hits_near`]).
fn surface_mode() -> u32 {
    static OWN: OnceLock<f32> = OnceLock::new();
    let own = *OWN.get_or_init(|| number("LARP_RR_ROUGHGUIDE", 1.0, 2.0));
    crate::trial::value(crate::trial::Name::RoughGuide).map_or(own, |v| v.max(0.0) % 4.0).clamp(0.0, 2.0) as u32
}

/// C3LIGHT: whether the rays' distances get short on rough ground ([`shaders`] `DISTANCE`; `LARP_RR_HITNEAR=1`, a trial's `roughguide`
/// with 4 added to it).
fn hits_near() -> bool {
    static OWN: OnceLock<f32> = OnceLock::new();
    let own = *OWN.get_or_init(|| number("LARP_RR_HITNEAR", 0.0, 1.0));
    crate::trial::value(crate::trial::Name::RoughGuide).map_or(own != 0.0, |v| v >= 4.0)
}

/// C3LIGHT: the soft ceiling of what the opaque rays show, in the frame's own light (1: white); 0 none (`LARP_RR_FIREFLY`, below
/// 100; a trial's `firefly`, whose hundreds are [`stray`]'s: 602 is a ceiling of 2 and a limit of 6).
fn ceiling() -> f32 {
    static OWN: OnceLock<f32> = OnceLock::new();
    let own = *OWN.get_or_init(|| number("LARP_RR_FIREFLY", 0.0, 99.0));
    crate::trial::value(crate::trial::Name::FireFly).map_or(own, |v| v.max(0.0) % 100.0)
}

/// C3LIGHT: how many times the mean of the pixels around it a lone opaque sample may have on rough or grained ground; 0 any
/// (`LARP_RR_STRAY`, a trial's `firefly` in hundreds).
fn stray() -> f32 {
    static OWN: OnceLock<f32> = OnceLock::new();
    let own = *OWN.get_or_init(|| number("LARP_RR_STRAY", 0.0, 100.0));
    crate::trial::value(crate::trial::Name::FireFly).map_or(own, |v| (v.max(0.0) / 100.0).floor())
}

/// C3LIGHT: the roughness from which the title's own resolve is taken in place of the bare opaque sample, wholly from twice that on;
/// 0 never (`LARP_RR_RAWROUGH`, a trial's `rawrough`). The title then keeps what makes that resolve worth taking
/// ([`titles_filters`]).
fn title_from() -> f32 {
    static OWN: OnceLock<f32> = OnceLock::new();
    let own = *OWN.get_or_init(|| number("LARP_RR_RAWROUGH", 0.0, 1.0));
    crate::trial::value(crate::trial::Name::RawRough).unwrap_or(own).max(0.0)
}

/// C3LIGHT: whether the title is to keep its reflections' history and its blur (`dce085c07b9414b6`, over what the resolve and we wrote),
/// though they are raw: rough ground shows its resolve ([`title_from`]). The samples that one reads (1, 48) are the bare rays all the
/// same: 0x1404d6570 binds the rays' own target there whatever the blur's number is; the blur reads and writes the resolve's outputs.
pub fn titles_filters() -> bool {
    #[cfg(feature = "monitors")]
    if let Some(bits) = raw_parts() {
        return bits & 2 != 0;
    }
    title_from() > 0.0
}

// C3HUNT: keep the material choice separate from the blur in the live comparison.
fn title_mask() -> bool {
    #[cfg(feature = "monitors")]
    if let Some(bits) = raw_parts() {
        return bits & 1 != 0;
    }
    title_from() > 0.0
}

/// C3HUNT: title material, blur and history in isolation, only during a live trial.
#[cfg(feature = "monitors")]
pub fn raw_parts() -> Option<u8> {
    crate::trial::value(crate::trial::Name::RawParts).map(|v| fade_trial(v).0)
}

/// C3HUNT: the title uses a byte. A larger trial number must never saturate that byte
/// to 255 and turn on all the other switches. The two coverage trials are exclusive.
#[cfg(feature = "monitors")]
fn fade_trial(value: f32) -> (u8, u32) {
    if value == 256.0 {
        (0, shaders::FLAG_COVER_RAMP)
    } else if value == 512.0 {
        (0, shaders::FLAG_COVER_NORMALIZE)
    } else if value == 1024.0 {
        (0, 1 << shaders::TERM_SHIFT)
    } else if value == 2048.0 {
        (0, 2 << shaders::TERM_SHIFT)
    } else if let Some(i) = [4096.0, 8192.0, 16384.0, 32768.0, 65536.0].iter().position(|&mode| value == mode) {
        (0, (i as u32 + 1) << shaders::VEHICLE_SHIFT)
    } else if value <= 255.0 {
        (value as u8, 0)
    } else {
        (0, 0)
    }
}

/// C3HUNT: only the dev raw material sibling asks for this word.
#[cfg(feature = "monitors")]
pub(crate) fn term_word() -> u32 {
    crate::trial::value(crate::trial::Name::RawParts).map_or(0, |v| (fade_trial(v).1 >> shaders::TERM_SHIFT) & 3)
}

/// The water's resolves since the last line ([`water_line`]): left as the bare rays, and as the title's.
static WATERS: [AtomicU64; 2] = [const { AtomicU64::new(0) }; 2];

/// The passes after one dispatch of the title's.
struct Passes<'a> {
    list: &'a HostList,
    render: [u32; 2],
    gate: Gate,
    constants: [Option<u64>; 2],
    view: &'a dyn Fn(Slot) -> Option<View>,
    /// Some were recorded: the list's compute state is not the title's.
    recorded: bool,
}

type Done = Result<(), &'static str>;

impl Passes<'_> {
    /// What a shader of the title's reads at `slot`.
    fn read(&self, slot: Slot) -> Result<View, &'static str> {
        let view = (self.view)(slot).ok_or("a view the title reads is not there")?;
        let view = crate::descriptor::host::placed_texture(&view).unwrap_or(view);
        matches!(view, View::Shader(..)).then_some(view).ok_or("a view the title reads is of no texture")
    }

    /// What it writes there.
    fn write(&self, slot: Slot) -> Result<View, &'static str> {
        let view = (self.view)(slot).ok_or("a view the title writes is not there")?;
        matches!(view, View::Unordered(..)).then_some(view).ok_or("a view the title writes is of no texture")
    }

    fn grid(&self, view: &View, format: u32) -> Result<[u32; 2], &'static str> {
        let (size, is) = facts(view).ok_or("a texture of the title's has no host copy")?;
        if is != format {
            return Err("a texture of the title's has another format");
        }
        grid(size, self.render, crate::rrhit::full()).ok_or(OTHER_SIZE)
    }

    fn set(&self, grid: [u32; 2], flags: u32) -> Set {
        let full = if grid == self.render { shaders::FLAG_FULL } else { 0 };
        Set { render: self.render, grid, flags: flags | full, ..Set::default() }
    }

    fn record(&mut self, mut call: Call, groups: [u32; 2]) -> Done {
        call.gate = self.gate;
        call.constants = self.constants;
        call.record(self.list, groups)?;
        self.recorded = true;
        Ok(())
    }

    fn eights(size: [u32; 2]) -> [u32; 2] {
        size.map(|n| n.div_ceil(8))
    }

    /// The opaque rays' words, as they were just written at `slot`.
    fn words(&mut self, slot: Slot, flags: u32) -> Done {
        let words = self.write(slot)?;
        let grid = self.grid(&words, R32_UINT)?;
        let mut call = Call::new(Kind::Words, self.set(grid, flags));
        call.uavs[0] = Source::Title(&words);
        self.record(call, Self::eights(grid))?;
        if flags == 0 {
            grid_kept(RAYS, grid);
        }
        Ok(())
    }

    /// The title's fade of the reflections, out of the class numbers its sibling just wrote.
    fn fade(&mut self) -> Done {
        let numbers = self.write(NUMBERS)?;
        let (size, format) = facts(&numbers).ok_or("a texture of the title's has no host copy")?;
        if format != R16_UNORM {
            return Err("a texture of the title's has another format");
        }
        // (Another view's numbers are put right too: only its fades are not the scene's.)
        let scene = grid(size, self.render, true) == Some(self.render);
        // C3LIGHT: which texture the layer is written to, for the line alone: it is taken where the resolve reads it.
        if scene {
            layer_seen(0, self.write(LAYER).ok().as_ref());
        }
        // C3HUNT. Withhold the weight alone. The class byte is still restored on every view.
        #[cfg(feature = "monitors")]
        let scene = scene && !raw_parts().is_some_and(|bits| bits & 8 != 0);
        let flags = if scene { shaders::FLAG_FULL } else { 0 };
        // C3HUNT: MATERIAL reads the stencil at frame table +1728 bytes
        // and writes its layer choice through local table +192 bytes.
        // Supply the exact views to the existing fade pass only on request.
        #[cfg(feature = "monitors")]
        if scene && crate::trial::value(crate::trial::Name::RawParts)
            .is_some_and(|v| ((fade_trial(v).1 >> shaders::VEHICLE_SHIFT) & 7) != 0)
        {
            let covers = |[w, h]: [u32; 2]| w >= self.render[0] && h >= self.render[1];
            let stencil = self.read((0, 432)).ok().filter(|v| {
                facts(v).is_some_and(|(dims, f)| covers(dims) && matches!(f, 22 | 47))
            });
            let layer = self.write((1, 48)).ok().filter(|v| {
                let Some((dims, f)) = facts(v) else { return false };
                if !covers(dims) || !matches!(f, 22 | 47) {
                    return covers(dims) && matches!(f, 42 | 57 | 62);
                }
                // C3HUNT: descriptor::host converts the title's stencil
                // UAV to R8_UINT only on its R8_TYPELESS colour twin.
                let View::Unordered(resource, _, _) = v else { return false };
                crate::resource::twin_resource(*resource as This).is_some_and(|twin| {
                    // SAFETY: the title's dispatch still owns the live texture.
                    let desc = unsafe { twin.GetDesc() };
                    desc.Format.0 == 60 && desc.Width >= u64::from(self.render[0]) && desc.Height >= self.render[1]
                })
            });
            if let Some(stencil) = stencil.as_ref() {
                let mut call = Call::new(Kind::Fade, Set {
                    render: self.render, grid: size, flags: flags | shaders::VEHICLE_STENCIL, ..Set::default()
                });
                call.uavs[0] = Source::Title(&numbers);
                call.srvs[0] = Source::Title(stencil);
                if let Some(mask) = layer.as_ref() {
                    call.set.flags |= shaders::VEHICLE_MASK;
                    call.uavs[1] = Source::Title(mask);
                }
                // A failed descriptor preparation precedes Dispatch. Restore
                // the class byte with the original pass even in that case.
                if self.record(call, Self::eights(size)).is_ok() { return Ok(()); }
            }
        }
        let mut call = Call::new(Kind::Fade, Set { render: self.render, grid: size, flags, ..Set::default() });
        call.uavs[0] = Source::Title(&numbers);
        self.record(call, Self::eights(size))
    }

    /// How far rays went, with their words.
    fn rays(&mut self, [distance, owners]: [Slot; 2], of: usize, plane: u32, stamp: u32, flags: u32) -> Done {
        let (distance, owners) = (self.read(distance)?, self.read(owners)?);
        let grid = self.grid(&owners, R32_UINT)?;
        if self.grid(&distance, R16G16_FLOAT)? != grid {
            return Err("the rays' distances and words are of two sizes");
        }
        let flags = flags | plane << shaders::PLANE_SHIFT | stamp << shaders::STAMP_SHIFT;
        let mut call = Call::new(Kind::Rays, self.set(grid, flags));
        call.srvs[0] = Source::Title(&distance);
        call.srvs[1] = Source::Title(&owners);
        self.record(call, Self::eights(grid))?;
        grid_kept(of, grid);
        Ok(())
    }

    fn water_surface(&mut self) -> Done {
        let (surface, depth) = (self.read(WATER_SURFACE)?, self.read(WATER_DEPTH)?);
        let mut call = Call::new(Kind::WaterSurface, self.set(self.render, 0));
        call.srvs[0] = Source::Title(&surface);
        call.srvs[1] = Source::Title(&depth);
        self.record(call, Self::eights(self.render))
    }

    fn glass(&mut self) -> Done {
        let (layer, distance) = (self.read(GLASS_LAYER)?, self.read(LAYER_DISTANCE)?);
        let owners = self.read(LAYER_OWNERS).ok();
        let grid = self.grid(&distance, R16G16_FLOAT)?;
        let owners = match owners {
            Some(owners) => {
                if self.grid(&owners, R32_UINT)? != grid {
                    return Err("the rays' distances and words are of two sizes");
                }
                Some(owners)
            }
            None => None,
        };
        let mut call = Call::new(Kind::Glass, self.set(grid, if owners.is_some() { shaders::FLAG_OWNERS } else { 0 }));
        call.srvs[0] = Source::Title(&layer);
        call.srvs[1] = Source::Title(&distance);
        if let Some(owners) = &owners {
            call.srvs[2] = Source::Title(owners);
        }
        self.record(call, Self::eights(self.render))?;
        grid_kept(GLASS, grid);
        Ok(())
    }

    /// The title's two outputs of a resolve's colour, as words and as a colour, where each is
    /// there in a format its program writes; and which are (the title's constants say on the card
    /// which one it writes).
    fn outputs(&self, packed: Slot, plain: Slot) -> ([Option<View>; 2], u32) {
        let packed = self.write(packed).ok().filter(|v| facts(v).is_some_and(|(_, f)| f == R32_UINT));
        let plain = self.write(plain).ok().filter(|v| facts(v).is_some_and(|(_, f)| PLAIN.contains(&f)));
        let flags = if packed.is_some() { shaders::FLAG_PACKED } else { 0 }
            | if plain.is_some() { shaders::FLAG_PLAIN } else { 0 };
        ([packed, plain], flags)
    }

    fn energy(&mut self) -> Done {
        let (samples, material, exposure) =
            (self.read(RESOLVE_SAMPLES)?, self.read(RESOLVE_MATERIAL)?, self.read(EXPOSURE)?);
        let (outputs, mut flags) = self.outputs(RESOLVE_PACKED, RESOLVE_PLAIN);
        // C3LIGHT: the layer the rays left. (Without it the samples are weighted all the same.)
        layer_seen(1, Some(&material));
        let kind = layer_kind(facts(&material), self.render);
        LAYERS[kind].fetch_add(1, Relaxed);
        if kind == TAKEN {
            flags |= shaders::FLAG_LAYER;
        }
        #[cfg(feature = "monitors")]
        if let Some(value) = crate::trial::value(crate::trial::Name::RawParts) {
            let (bits, trial) = fade_trial(value);
            flags |= shaders::FLAG_FADE_WATCH | trial;
            if bits & 16 != 0 { flags |= shaders::FLAG_FADE_EARLY; }
            if bits & 32 != 0 { flags |= shaders::FLAG_FADE_WEIGHTED; }
            if bits & 64 != 0 { flags |= shaders::FLAG_FADE_LOCAL; }
            if bits & 128 != 0 { flags |= shaders::FLAG_FADE_SMOOTH; }
        }
        #[cfg(feature = "monitors")]
        if let Some(roi) = crate::trial::value(crate::trial::Name::RrRoi) {
            if (1.0..=3.0).contains(&roi) && roi.fract() == 0.0 {
                flags |= (roi as u32) << shaders::ROI_SHIFT;
            }
        }
        let own = [ceiling().to_bits(), title_from().to_bits()]; // C3LIGHT
        let mut call = Call::new(Kind::Energy, Set { own, spare_too: stray(), ..self.set(grid_of(RAYS), flags) });
        call.srvs[0] = Source::Title(&samples);
        call.srvs[1] = Source::Title(&material);
        call.srvs[2] = Source::Title(&exposure);
        for (uav, output) in call.uavs.iter_mut().zip(&outputs) {
            *uav = output.as_ref().map_or(Source::None, Source::Title);
        }
        self.record(call, self.render.map(|n| n.div_ceil(16)))
    }

    /// `among`: how many pixels round a ray hold its light down (0: it stays as it is), and from which spread on ([`water_among`]).
    fn layer(&mut self, flags: u32, among: (u32, f32)) -> Done {
        let (samples, owners) = (self.read(LAYER_SAMPLES)?, self.read(LAYER_OWNERS)?);
        let (outputs, there) = self.outputs(LAYER_PACKED, LAYER_PLAIN);
        let exposure = if among.0 > 0 { Some(self.read(EXPOSURE)?) } else { None };
        let mut call = Call::new(Kind::Layer, Set { own: [among.0, among.1.to_bits()], ..self.set(self.render, flags | there) });
        call.srvs[0] = Source::Title(&samples);
        call.srvs[1] = Source::Title(&owners);
        if let Some(exposure) = &exposure {
            call.srvs[2] = Source::Title(exposure);
        }
        for (uav, output) in call.uavs.iter_mut().zip(&outputs) {
            *uav = output.as_ref().map_or(Source::None, Source::Title);
        }
        self.record(call, Self::eights(self.render))
    }
}

/// Why a texture is of another view of the title's: no fault.
const OTHER_SIZE: &str = "a texture of the title's has another view's size";

/// C3LIGHT: the opaque resolves since the last line ([`surface_line`]), by what came of the layer their material is: taken, of no host
/// copy, of another format, of another size.
static LAYERS: [AtomicU64; 4] = [const { AtomicU64::new(0) }; 4];
const TAKEN: usize = 0;

/// The place in [`LAYERS`] of a material of these `facts`.
fn layer_kind(facts: Option<([u32; 2], u32)>, render: [u32; 2]) -> usize {
    match facts {
        None => 1,
        Some((_, format)) if !LAYER_FORMATS.contains(&format) => 2,
        Some((size, _)) if grid(size, render, true) != Some(render) => 3,
        Some(_) => TAKEN,
    }
}

/// C3LIGHT: the texture of the layer as last met, where the title's material program writes it and where the resolve reads it: its
/// resource, size and format.
static LAYER_SEEN: Mutex<[Option<(usize, [u32; 2], u32)>; 2]> = Mutex::new([None; 2]);

fn layer_seen(at: usize, view: Option<&View>) {
    let seen = view.and_then(|view| match view {
        View::Shader(resource, _) | View::Unordered(resource, ..) => facts(view).map(|(size, format)| (*resource, size, format)),
        _ => None,
    });
    LAYER_SEEN.lock().unwrap_or_else(|e| e.into_inner())[at] = seen;
}

/// The size of the texture `view` names, and the DXGI format it is viewed in.
fn facts(view: &View) -> Option<([u32; 2], u32)> {
    let (resource, words) = match view {
        View::Shader(resource, words) | View::Unordered(resource, _, words) => (*resource, words),
        _ => return None,
    };
    let copy = crate::resource::host_copy(resource as This)?;
    // SAFETY: a live texture's description.
    let desc = unsafe { copy.texture.GetDesc() };
    let format = words.map(|w| w[0]).filter(|f| *f != 0).unwrap_or(desc.Format.0 as u32);
    Some(([desc.Width as u32, desc.Height], format))
}

/// The depth textures of the last evaluations: a trace against another is another view's.
static DEPTHS: Mutex<[usize; 4]> = Mutex::new([0; 4]);

/// Whether `depth` is one the title's scene was upscaled with (or none was yet).
fn scenes(depth: usize) -> bool {
    let depths = *DEPTHS.lock().unwrap_or_else(|e| e.into_inner());
    depths == [0; 4] || depths.iter().any(|&d| d == depth || (d != 0 && crate::resource::same_backing(d as This, depth as This)))
}

fn scene_with(depth: usize) {
    let mut depths = DEPTHS.lock().unwrap_or_else(|e| e.into_inner());
    if !depths.contains(&depth) {
        depths.rotate_right(1);
        depths[0] = depth;
    }
}

/// The part of `p`, the pipeline that just ran, for [`after`], while the reflections are raw. In
/// the frames without at the render's own size the opaque resolves are counted: the one for whole
/// pictures is to run, not the one that brings them up from half (`larp-hle`'s `rrtitle`).
#[inline]
pub(crate) fn ran(p: &HostPipeline) -> Option<Part> {
    let part = p.raw?;
    if part.role == Role::Material {
        // What its sibling left in the class numbers is taken out whatever the frame is by now.
        return sibling(part.place).is_some_and(|s| std::ptr::eq(s, p)).then_some(part);
    }
    if on() {
        return Some(part);
    }
    if crate::rrhit::FULL_RAW.load(Relaxed) {
        match part.role {
            Role::Resolve => _ = count(N::Whole, 1),
            _ if part.place == FROM_HALF => _ = count(N::FromHalf, 1),
            _ => {}
        }
    }
    None
}

/// A program of the title's reflections was dispatched or drawn on `list`, while they are raw:
/// `constants` are the host addresses of [`Role::constants`], `view` finds what its tables name,
/// `gate` where its groups came from. Whether something was recorded: the list has none of the
/// title's compute state then.
pub(crate) fn after(
    list: &HostList,
    part: Part,
    gate: Gate,
    constants: [Option<u64>; 2],
    view: &dyn Fn(Slot) -> Option<View>,
) -> bool {
    let render = crate::dlss::render_told();
    if render.contains(&0) {
        return false;
    }
    count(N::of(part.role), 1);
    if part.role == Role::Filter {
        FILTERS[part.place - FIRST_FILTER].fetch_add(1, Relaxed);
        return false;
    }
    let mut passes = Passes { list, render, gate, constants, view, recorded: false };
    let missing = part.role.constants().iter().zip(&constants).position(|(slot, at)| slot.is_some() && at.is_none());
    let done = match missing {
        Some(0) => Err("the first of the title's constants are not there"),
        Some(_) => Err("the second of the title's constants are not there"),
        None => recorded(&mut passes, part.role),
    };
    match done {
        Ok(()) => {
            if part.role == Role::Resolve {
                FAILED.store(0, Relaxed);
            }
        }
        Err(OTHER_SIZE) => {
            count(N::OtherSize, 1);
        }
        Err(why) => refused(part.role, why),
    }
    passes.recorded
}

fn recorded(passes: &mut Passes, role: Role) -> Done {
    match role {
        Role::Prepass => passes.words(PREPASS_RAYS, 0),
        Role::Cull => passes.words(CULL_RAYS, shaders::FLAG_CULL),
        Role::Material => passes.fade(),
        Role::WaterPrepass => passes.water_surface(),
        Role::Resolve => passes.energy(),
        Role::WaterResolve => {
            passes.rays([LAYER_DISTANCE, LAYER_OWNERS], WATER, shaders::PLANE_WATER_RAYS, shaders::STAMP_WATER_RAYS, 0)?;
            let title = water_mode() == WATER_TITLES;
            WATERS[usize::from(title)].fetch_add(1, Relaxed);
            if title { Ok(()) } else { passes.layer(shaders::FLAG_WATER, water_among()) }
        }
        Role::AlphaResolve => {
            passes.glass()?;
            passes.layer(0, (0, 0.0))
        }
        Role::Trace | Role::DrawnTrace => {
            if let View::Shader(depth, _) = passes.read(DEPTH)?
                && !scenes(depth)
            {
                count(N::OtherView, 1);
                return Ok(());
            }
            let [distance, owners, _] = if role == Role::Trace { TRACE } else { DRAWN_TRACE };
            passes.rays([distance, owners], DISTANCES, shaders::PLANE_TRACE, shaders::STAMP_TRACE, shaders::FLAG_CAMERA)
        }
        Role::Filter => Ok(()),
    }
}

/// Refusals in a row that end raw reflections for the run: two seconds of them.
const MOST_FAILED: u32 = 240;
static FAILED: AtomicU32 = AtomicU32::new(0);
/// The reasons seen, each with its count and the program's role.
static REFUSED: Mutex<Vec<(Role, &'static str, u64)>> = Mutex::new(Vec::new());

fn refused(role: Role, why: &'static str) {
    count(N::Refused, 1);
    let mut all = REFUSED.lock().unwrap_or_else(|e| e.into_inner());
    match all.iter_mut().find(|(r, w, _)| *r == role && *w == why) {
        Some(seen) => seen.2 += 1,
        None => {
            all.push((role, why, 1));
            tracing::warn!(program = ?role, "raw reflections: a pass was not recorded: {why} (said once; counted)");
        }
    }
    drop(all);
    // (Without the pass after it the class numbers stay wrong for the title: not once more.)
    let last = role == Role::Material || FAILED.fetch_add(1, Relaxed) + 1 >= MOST_FAILED;
    if last && !BROKEN.swap(true, Relaxed) {
        tracing::error!(program = ?role, why, "raw reflections: their passes fail; the title's own filters for the rest of the run");
    }
}

/// The evaluation the guides are made for.
pub(crate) struct Scene<'a> {
    pub(crate) render: [u32; 2],
    /// The title's depth texture, and its host texture, readable.
    pub(crate) title_depth: usize,
    pub(crate) depth: &'a ID3D12Resource,
    /// World space to the camera's and the camera's to clip space (`crate::rrdecode` `record`).
    pub(crate) camera: &'a [[[f32; 4]; 4]; 2],
    /// In pixels, as the title gives it.
    pub(crate) jitter: [f32; 2],
}

/// Evaluations between two counts of the pixels ([`Kind::Census`]) and copies of the ledger.
const CENSUS_EACH: u64 = 64;

/// Writes the rays' own distances over `out`'s, and the water's and the glass' surfaces over what
/// it says of the scene behind them; then the card's clock goes on. `out` is readable before and
/// after. Leaves the list's compute state changed. Whether the hit distance was written.
pub(crate) fn guides(list: &HostList, scene: &Scene, out: &Outputs) -> bool {
    match guided(list, scene, out) {
        Ok(()) => true,
        Err(why) => {
            count(N::NoGuides, 1);
            static SAID: AtomicBool = AtomicBool::new(false);
            if !SAID.swap(true, Relaxed) {
                tracing::warn!(why, "raw reflections: the guides have no distances of the rays' own (said once; counted)");
            }
            false
        }
    }
}

fn guided(list: &HostList, scene: &Scene, out: &Outputs) -> Done {
    use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT_R16_FLOAT, DXGI_FORMAT_R16G16B16A16_FLOAT};
    scene_with(scene.title_depth);
    let render = scene.render;
    if render != crate::dlss::render_told() {
        return Err("the scene is not of the size the title was told");
    }
    let of = |kind, grid: [u32; 2], flags| Call::new(kind, set_of(scene, grid, flags));
    let eights = render.map(|n| n.div_ceil(8));
    let texel = DXGI_FORMAT_R16G16B16A16_FLOAT;
    let hit = [&out.hit_distance];
    let surface = [&out.albedo, &out.normal_roughness, &out.specular];
    // SAFETY: a live texture's description.
    let format = crate::rrdecode::depth_view_format(unsafe { scene.depth.GetDesc() }.Format);
    let depth = Source::Ours(scene.depth, format.ok_or("the scene's depth is of no format a shader reads")?);

    // C3LIGHT: first the surface the rays left, by which the distances are matched too.
    let mode = surface_mode();
    pass::written(list, &[&out.specular], false);
    let mut call = of(Kind::Surface, grid_of(RAYS), 0);
    call.set.own = [mode, 0];
    call.srvs[0] = Source::Ours(&out.normal_roughness, texel);
    call.srvs[1] = depth;
    call.uavs[0] = Source::Ours(&out.specular, texel);
    let mut left = call.record(list, eights);
    pass::written(list, &[&out.specular], true);
    if mode != 0 && left.is_ok() {
        pass::written(list, &[&out.normal_roughness], false);
        let mut call = of(Kind::SurfaceGuide, grid_of(RAYS), 0);
        call.uavs[0] = Source::Ours(&out.normal_roughness, texel);
        left = call.record(list, eights);
        pass::written(list, &[&out.normal_roughness], true);
    }

    pass::written(list, &hit, false);
    let mut call = of(Kind::Distance, grid_of(DISTANCES), 0);
    call.set.own = [u32::from(hits_near()), 0];
    call.srvs[0] = Source::Ours(&out.normal_roughness, texel);
    call.srvs[1] = depth;
    call.uavs[0] = Source::Ours(&out.hit_distance, DXGI_FORMAT_R16_FLOAT);
    let distances = call.record(list, eights);

    pass::written(list, &surface, false);
    let mut call = of(Kind::WaterGuide, grid_of(WATER), 0);
    call.set.own = [u32::from(water_mode() != 0), 0];
    let uavs = [
        Source::Ours(&out.specular, texel),
        Source::Ours(&out.normal_roughness, texel),
        Source::Ours(&out.hit_distance, DXGI_FORMAT_R16_FLOAT),
        Source::Ours(&out.albedo, texel),
    ];
    call.srvs[0] = depth;
    call.uavs[..3].copy_from_slice(&uavs[..3]);
    let water = call.record(list, eights);
    let mut call = of(Kind::GlassGuide, grid_of(GLASS), shaders::FLAG_GUIDE_ALBEDO);
    call.srvs[0] = depth;
    call.uavs = uavs;
    let glass = call.record(list, eights);
    pass::written(list, &hit, true);
    pass::written(list, &surface, true);
    left.and(distances).and(water).and(glass)?;

    let n = count(N::Guides, 1);
    let census = n % CENSUS_EACH == 0;
    if census {
        let mut call = of(Kind::Census, grid_of(RAYS), 0);
        call.srvs[0] = Source::Ours(&out.hit_distance, DXGI_FORMAT_R16_FLOAT);
        call.record(list, eights)?;
    }
    of(Kind::Tick, [0; 2], 0).record(list, [1, 1])?;
    if census {
        pass::copy_back(list);
    }
    Ok(())
}

/// The programs' constants for the guides of `scene`.
fn set_of(scene: &Scene, grid: [u32; 2], flags: u32) -> Set {
    let [v, clip] = scene.camera;
    Set {
        render: scene.render,
        grid,
        flags: flags | if grid == scene.render { shaders::FLAG_FULL } else { 0 },
        right: [v[0][0], v[1][0], v[2][0]],
        up: [v[0][1], v[1][1], v[2][1]],
        // (The rows look along +z; the title's own camera looks along -z.)
        back: [-v[0][2], -v[1][2], -v[2][2]],
        scale_x: clip[0][0],
        scale_y: clip[1][1],
        jitter: scene.jitter,
        ..Set::default()
    }
}

/// The title makes its targets again: none of the old ones is known.
pub(crate) fn forget() {
    *DEPTHS.lock().unwrap_or_else(|e| e.into_inner()) = [0; 4];
}

/// The last context of Ray Reconstruction went.
pub(crate) fn clear() {
    ANSWERED.store(0, Relaxed);
    forget();
    pass::clear();
}

/// What is counted here since the last line ([`say`]).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum N {
    /// The title's frames with raw reflections, those without, and the changes between.
    Frames,
    Others,
    Switches,
    Siblings,
    Prepass,
    Cull,
    WaterPrepass,
    Material,
    Resolve,
    WaterResolve,
    AlphaResolve,
    Trace,
    DrawnTrace,
    Filter,
    OtherView,
    OtherSize,
    Refused,
    NoGuides,
    /// The opaque resolves of the frames without raw reflections at the render's own size
    /// ([`ran`]): for whole pictures, and from half (a fault).
    Whole,
    FromHalf,
    /// Since the start.
    Guides,
}
const NS: usize = N::Guides as usize + 1;
static COUNTS: [AtomicU64; NS] = [const { AtomicU64::new(0) }; NS];
const FIRST_FILTER: usize = 11;
static FILTERS: [AtomicU64; ROLES.len() - FIRST_FILTER] = [const { AtomicU64::new(0) }; ROLES.len() - FIRST_FILTER];

impl N {
    fn of(role: Role) -> N {
        match role {
            Role::Prepass => N::Prepass,
            Role::Cull => N::Cull,
            Role::WaterPrepass => N::WaterPrepass,
            Role::Material => N::Material,
            Role::Resolve => N::Resolve,
            Role::WaterResolve => N::WaterResolve,
            Role::AlphaResolve => N::AlphaResolve,
            Role::Trace => N::Trace,
            Role::DrawnTrace => N::DrawnTrace,
            Role::Filter => N::Filter,
        }
    }
}

/// Adds to a count: what it was.
fn count(n: N, by: u64) -> u64 {
    COUNTS[n as usize].fetch_add(by, Relaxed)
}

/// The card's counts at the last line, and the copy they are from.
static BEFORE: Mutex<(u64, [u32; shaders::COUNTS.len()])> = Mutex::new((0, [0; shaders::COUNTS.len()]));

/// The lines of the last `seconds` (with Ray Reconstruction's own, `crate::rr`); none without a
/// frame with raw reflections in them.
pub(crate) fn say(seconds: f64) {
    let n: [u64; NS] =
        std::array::from_fn(|i| if i == N::Guides as usize { 0 } else { COUNTS[i].swap(0, Relaxed) });
    let filters: Vec<String> = ROLES[FIRST_FILTER..]
        .iter()
        .zip(&FILTERS)
        .filter_map(|((hash, _), n)| Some((hash, n.swap(0, Relaxed))).filter(|(_, n)| *n > 0))
        .map(|(hash, n)| format!("{hash:016x} {n}"))
        .collect();
    let of = |i: N| n[i as usize];
    if of(N::Whole) + of(N::FromHalf) > 0 {
        tracing::info!(
            "raw reflections: off in {} title frames at the render's own size: the title's resolve for whole pictures {}, \
             the one from half {} (0 is right)",
            of(N::Others),
            of(N::Whole),
            of(N::FromHalf),
        );
    }
    if of(N::Frames) == 0 {
        return;
    }
    let swaps = of(N::Prepass) + of(N::Cull) + of(N::WaterPrepass) + of(N::Material);
    tracing::info!(
        "raw reflections: {} title frames in {seconds:.1} s ({} without, {} switches): siblings {} of {swaps}; opaque rays \
         {}, culls {}, resolves {}, water {} and {}, glass {}, traces {} dispatched and {} drawn; other views {}, other \
         sizes {}, refused {}, guides not made {}; the title's filters {}{}",
        of(N::Frames),
        of(N::Others),
        of(N::Switches),
        of(N::Siblings),
        of(N::Prepass),
        of(N::Cull),
        of(N::Resolve),
        of(N::WaterPrepass),
        of(N::WaterResolve),
        of(N::AlphaResolve),
        of(N::Trace),
        of(N::DrawnTrace),
        of(N::OtherView),
        of(N::OtherSize),
        of(N::Refused),
        of(N::NoGuides),
        of(N::Filter),
        if filters.is_empty() { String::new() } else { format!(" ({})", filters.join(", ")) },
    );
    let (copy, counts, told) = pass::landed();
    let mut before = BEFORE.lock().unwrap_or_else(|e| e.into_inner());
    if copy == before.0 {
        return;
    }
    let since: Vec<u32> = counts.iter().zip(&before.1).map(|(now, was)| now.wrapping_sub(*was)).collect();
    *before = (copy, counts);
    drop(before);
    let n = |name: &str| shaders::COUNTS.iter().position(|c| *c == name).map_or(0, |i| since[i]);
    let part = |name: &str, whole: &str| 100.0 * f64::from(n(name)) / f64::from(n(whole).max(1));
    tracing::info!(
        "raw reflections, the card's own count of {} evaluations: weighted {} ({} with no fresh rays), water {}, glass {}, \
         {} with no output; culls {} ({} of other rays), traces {}, water surfaces {}; distances matched {}, not: stale {}, \
         no camera {}, turned {}, jitter {}; water guides {} ({} stale, {} without rays), glass guides {} ({} stale); \
         scales {:.4} in, {:.4} out; fades taken {}, {} weightings with none; opaque light {:.2} of white, {:.0} % of it \
         kept by the weighting, {:.0} % by the title's fade too ({} pixels, {:.0} % of them fading, {:.0} % mirrors; strengths {:.3} and \
         {:.3}, exposure {:.5})",
        n("N_EVALUATED"),
        n("N_ENERGY"),
        n("N_ENERGY_STALE"),
        n("N_WATER"),
        n("N_ALPHA"),
        n("N_NO_OUTPUT"),
        n("N_CULL"),
        n("N_CULL_OTHER"),
        n("N_TRACE_TAKEN"),
        n("N_WATER_TAKEN"),
        n("N_TRACE"),
        n("N_TRACE_STALE"),
        n("N_TRACE_NO_CAMERA"),
        n("N_TRACE_TURNED"),
        n("N_TRACE_JITTER"),
        n("N_WATER_GUIDE"),
        n("N_WATER_STALE"),
        n("N_WATER_NO_RAYS"),
        n("N_GLASS_GUIDE"),
        n("N_GLASS_STALE"),
        told[0],
        told[1],
        n("N_FADE"),
        n("N_FADE_NONE"),
        f64::from(n("L_IN")) / f64::from(shaders::LIGHT) / f64::from(n("L_PIXELS").max(1)),
        part("L_OUT", "L_IN"),
        part("L_KEPT", "L_IN"),
        n("L_PIXELS"),
        part("L_FADING", "L_PIXELS"),
        part("L_ALONE", "L_PIXELS"),
        told[2],
        told[3],
        told[4],
    );
    if n("N_CENSUS") > 0 {
        let grid = grid_of(RAYS);
        tracing::info!(
            "raw reflections, pixels of {} evaluations: of a grid of {}x{}: rays {:.1} %, filled in {:.1} %, none {:.1} %, \
             distance their own {:.1} % (sky {:.1} %, near {:.1} %); of the scene: water {:.1} % (rays {:.1} %), glass \
             {:.1} % (rays {:.1} %); hit distance none {:.1} %, sky {:.1} %, near {:.1} %; {} descriptor heaps",
            n("N_CENSUS"),
            grid[0],
            grid[1],
            part("P_RAY", "P_GRID"),
            part("P_FILLED", "P_GRID"),
            part("P_NO_RAY", "P_GRID"),
            part("P_TRACED", "P_GRID"),
            part("P_TRACED_FAR", "P_GRID"),
            part("P_TRACED_NEAR", "P_GRID"),
            part("P_WATER", "P_ALL"),
            part("P_WATER_RAY", "P_GRID"),
            part("P_GLASS", "P_ALL"),
            part("P_GLASS_RAY", "P_GRID"),
            part("P_HIT_NONE", "P_ALL"),
            part("P_HIT_FAR", "P_ALL"),
            part("P_HIT_NEAR", "P_ALL"),
            pass::HEAPS.load(Relaxed),
        );
    }
}

/// C3LIGHT, every 5 s in play: what the water's reflections were for Ray Reconstruction, and from the card's own counts how much of
/// the water it was told of (all of it is right).
fn water_line() {
    static BEFORE: Mutex<(u64, [u32; shaders::COUNTS.len()])> = Mutex::new((0, [0; shaders::COUNTS.len()]));
    let [ray, title] = WATERS.each_ref().map(|n| n.swap(0, Relaxed));
    if ray + title == 0 {
        return;
    }
    let (copy, counts, _) = pass::landed();
    let mut before = BEFORE.lock().unwrap_or_else(|e| e.into_inner());
    let was = if copy == before.0 { counts } else { std::mem::replace(&mut *before, (copy, counts)).1 };
    drop(before);
    let n = |name: &str| shaders::COUNTS.iter().position(|c| *c == name).map_or(0, |i| counts[i].wrapping_sub(was[i]));
    let part = |name: &str| 100.0 * f64::from(n(name)) / f64::from(n("W_THERE").max(1));
    tracing::info!(
        "rr water: mode={} resolves: title={title} ray={ray}; water pixels={} (one in 64) told={:.1}% smooth={:.1}% with_distance={:.1}% held={:.1}%",
        water_mode(),
        n("W_THERE"),
        part("W_TOLD"),
        part("W_SMOOTH"),
        part("W_FAR"),
        part("W_HELD"),
    );
}

/// C3LIGHT, every 5 s in play, from the card's own counts: how far the surface Ray Reconstruction is told of is from the one the rays
/// left, and what the guards took ([`surface_mode`], [`ceiling`], [`stray`], [`title_from`], [`hits_near`]: as they are now).
fn surface_line() {
    static BEFORE: Mutex<(u64, [u32; shaders::COUNTS.len()])> = Mutex::new((0, [0; shaders::COUNTS.len()]));
    let (copy, counts, _) = pass::landed();
    let mut before = BEFORE.lock().unwrap_or_else(|e| e.into_inner());
    if copy == before.0 {
        return;
    }
    let was = std::mem::replace(&mut *before, (copy, counts)).1;
    drop(before);
    let n = |name: &str| shaders::COUNTS.iter().position(|c| *c == name).map_or(0, |i| counts[i].wrapping_sub(was[i]));
    let part = |name: &str, whole: &str| 100.0 * f64::from(n(name)) / f64::from(n(whole).max(1));
    let gap = |name: &str| f64::from(n(name)) / 255.0 / f64::from(n("S_PIXELS").max(1));
    #[cfg(feature = "monitors")]
    if n("F_RUN") != 0 {
        let [runs, asked_early, asked_weighted, fading, missing, lit, filled, other, owner, unowned, early_skip, weighted_skip] =
            ["F_RUN", "F_ASK_EARLY", "F_ASK_WEIGHTED", "F_TOTAL", "F_MISSING", "F_MISSING_LIT", "F_FILLED", "F_OTHER",
             "F_OWNER", "F_UNOWNED", "F_SKIP_EARLY", "F_SKIP_WEIGHTED"].map(n);
        let early = missing + filled + other;
        let weighted = owner + unowned;
        let matches = |asked: u32, skipped: u32, total: u32| {
            asked <= runs && skipped <= total && (asked != 0 || skipped == 0) && (asked != runs || skipped == total)
        };
        let checked = runs <= n("N_ENERGY") && fading == early + weighted && lit <= missing
            && matches(asked_early, early_skip, early) && matches(asked_weighted, weighted_skip, weighted);
        tracing::info!(
            "C3HUNT RR fade runs={runs} asked16={asked_early} asked32={asked_weighted} fading={fading} early={early} missing={missing} \
             missing_lit={lit} filled={filled} other={other} weighted={weighted} owner={owner} unowned={unowned} \
             bypass16={early_skip} bypass32={weighted_skip} checked={checked}"
        );
    }
    // C3HUNT: the live camera regions. Rows are the actual ray surface's
    // roughness [0,.125,.25,.5], columns are original fade bytes [0,1,64,128,192].
    #[cfg(feature = "monitors")]
    if n("D_COVER") != 0 {
        let runs = ["D_TRUCK", "D_FLOOR", "D_TILES"].map(n);
        let stable = runs.iter().filter(|&&v| v != 0).count() == 1;
        let at = shaders::COUNTS.iter().position(|&s| s == "D_JOINT0").expect("joint counts");
        let joint: [[u32; 5]; 4] = std::array::from_fn(|r| {
            std::array::from_fn(|c| n(shaders::COUNTS[at + r * 5 + c]))
        });
        let [covered, invalid, valid, faded, rough, fade, light, passed, changed, ripple, jump] =
            ["D_COVER", "D_INVALID", "D_VALID", "D_FADED", "D_ROUGH", "D_FADE",
             "D_LIGHT", "D_PASSED", "D_CHANGED", "D_RIPPLE", "D_JUMP"].map(n);
        let all: u64 = joint.iter().flatten().map(|&v| u64::from(v)).sum();
        let kept: u64 = joint.iter().map(|row| u64::from(row[0])).sum();
        let checked = runs.iter().sum::<u32>() <= n("N_ENERGY") && valid <= u32::MAX / 255
            && u64::from(covered) == u64::from(invalid) + all && all == u64::from(valid)
            && all == u64::from(faded) + kept && passed <= light && changed <= valid && jump <= valid
            && [rough, fade, light, ripple].iter().all(|&v| v <= valid * 255);
        let mean = |v| f64::from(v) / f64::from(valid.max(1));
        tracing::info!(
            "C3HUNT RR ROI truck/floor/tiles={runs:?} stable={stable} covered={covered} invalid={invalid} valid={valid} faded={faded} \
             original_rough8={:.3} original_fade8={:.3} abs_delta8={:.3} jump32={jump} changed={changed} \
             soft_light={light} passed={passed} joint={joint:?} checked={checked}",
            mean(rough), mean(fade), mean(ripple)
        );
        let [ramp, normalize, tried, border, surface, dense, sparse, support] =
            ["Q_RAMP", "Q_NORMALIZE", "Q_TRIED", "Q_BORDER", "Q_SURFACE", "Q_DENSE", "Q_SPARSE", "Q_SUPPORT"].map(n);
        let [rough_only, angle_only, reduced, same] =
            ["T_ROUGH", "T_ANGLE", "T_CHANGED", "T_SAME"].map(n);
        let trials = u64::from(rough_only) + u64::from(angle_only);
        let total = runs.iter().map(|&v| u64::from(v)).sum::<u64>();
        let modes = ["V_CONTROL", "V_QUARTER", "V_ZERO", "V_WET_Q", "V_WET_Z"].map(n);
        let vm = modes.iter().map(|&v| u64::from(v)).sum::<u64>();
        if vm != 0 {
            let [missing, rest, vehicles, unknown, alt, matched, acted, masked, outside, eligible, zeros] =
                ["V_MISSING", "V_REST", "V_VEHICLE", "V_UNKNOWN", "V_ALT", "V_MATCH", "V_CHANGED",
                 "V_MASK", "V_OUTSIDE", "V_FADED", "V_ZERO_STENCIL"].map(n);
            let layers = ["V_L0", "V_L1", "V_L2", "V_L3"].map(n);
            let pure = stable && vm == total && modes.iter().filter(|&&v| v != 0).count() == 1;
            let layered = modes[3] != 0 || modes[4] != 0;
            let counted = u64::from(missing) + u64::from(rest) + u64::from(vehicles);
            let known = layers.iter().map(|&v| u64::from(v)).sum::<u64>();
            let ok = checked && vm <= total && counted <= all && known + u64::from(unknown) == u64::from(vehicles)
                && u64::from(alt) <= known && masked <= vehicles + rest && zeros <= rest && outside == 0
                && acted <= eligible && eligible <= matched && matched <= vehicles
                && (!pure || (counted == all && missing == 0 && matched == if layered { layers[3] } else { vehicles }
                    && (!layered || (masked == valid && unknown == 0))
                    && acted == changed && acted == if modes[0] == 0 { eligible } else { 0 }));
            tracing::info!(
                "C3HUNT RR vehicle modes={modes:?} valid={valid} missing={missing} zero_stencil={zeros} other={rest} \
                 vehicles={vehicles} masked={masked} layers={layers:?} unknown={unknown} alternate={alt} matched={matched} \
                 eligible={eligible} changed={acted} outside={outside} pure={pure} checked={ok}"
            );
        }
        let pure = stable && trials == total && (rough_only == 0 || angle_only == 0);
        let balanced = checked && trials <= total && u64::from(reduced) + u64::from(same) == all;
        tracing::info!(
            "C3HUNT RR terms rough_only={rough_only} angle_only={angle_only} reduced={reduced} same={same} \
             valid={valid} pure={pure} checked={balanced}"
        );
        if ramp != 0 || normalize != 0 {
            let trials = u64::from(ramp) + u64::from(normalize);
            let total = runs.iter().map(|&v| u64::from(v)).sum::<u64>();
            let pure = stable && trials == total && (ramp == 0 || normalize == 0);
            let balanced = checked && trials <= total && tried <= faded
                && u64::from(tried) == [border, surface, dense, sparse].into_iter().map(u64::from).sum::<u64>()
                && (3 * u64::from(sparse)..=24 * u64::from(sparse)).contains(&u64::from(support))
                && (!pure || changed <= sparse);
            tracing::info!(
                "C3HUNT RR coverage ramp={ramp} normalize={normalize} tried={tried} border={border} surface={surface} \
                 dense={dense} sparse={sparse} support={support} changed={changed} pure={pure} checked={balanced}"
            );
        }
    }
    // Where the layer came from, or why it did not: this side's resolves by what their material was, the card's own count of the
    // resolves that ran, and the two textures (one, or the resolve reads another than the material program writes).
    let [taken, no_copy, format, size] = LAYERS.each_ref().map(|n| n.swap(0, Relaxed));
    let [written, read] = *LAYER_SEEN.lock().unwrap_or_else(|e| e.into_inner());
    let said = |seen: Option<(usize, [u32; 2], u32)>| seen.map_or("none".to_owned(), |(_, [w, h], f)| format!("{w}x{h}:f{f}"));
    let one = match (written, read) {
        (Some((a, ..)), Some((b, ..))) => u32::from(a == b || crate::resource::same_backing(a as This, b as This)),
        _ => 0,
    };
    tracing::info!(
        "rr layer: resolves taken={taken} no_copy={no_copy} other_format={format} other_size={size}; written={} read={} same={one}; \
         on the card: resolves={} with_no_rays={} guides_with_layer={} guides_without={}",
        said(written),
        said(read),
        n("N_ENERGY"),
        n("N_ENERGY_STALE"),
        n("N_SURFACE"),
        n("N_SURFACE_STALE"),
    );
    tracing::info!(
        "rr surface: mode={} evaluations={} without_layer={} pixels={} (one in 64, with a ray) other={:.2}% (smoother {:.2}, \
         rougher {:.2}, turned {:.2}) mixed={:.2}% widened={:.2}% gap_gbuffer={:.4} gap_told={:.4}; \
         ceiling={} held={:.3}% stray={} cut={:.3}% light_weighted={:.2}% light_left={:.2}%; title_from={} titles={:.2}%; near={} \
         shortened={}; endless={}",
        surface_mode(),
        n("N_SURFACE"),
        n("N_SURFACE_STALE"),
        n("S_PIXELS"),
        part("S_OTHER", "S_PIXELS"),
        part("S_SMOOTHER", "S_PIXELS"),
        part("S_ROUGHER", "S_PIXELS"),
        part("S_TURNED", "S_PIXELS"),
        part("S_MIXED", "S_PIXELS"),
        part("S_WIDER", "S_PIXELS"),
        gap("S_GAP"),
        gap("S_LEFT"),
        ceiling(),
        part("L_HELD", "L_PIXELS"),
        stray(),
        part("L_CUT", "L_PIXELS"),
        part("L_OUT", "L_IN"),
        part("L_LEFT", "L_IN"),
        title_from(),
        part("L_TITLES", "L_PIXELS"),
        hits_near(),
        n("H_NEAR"),
        n("L_ENDLESS"),
    );
}

#[cfg(test)]
mod tests;
