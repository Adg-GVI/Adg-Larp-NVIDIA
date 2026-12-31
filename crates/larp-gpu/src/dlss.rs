//! NVIDIA DLSS or AMD FSR in place of the title's FidelityFX upscaler
//! (on by default; `LARP_UPSCALER=off` leaves the title as it is).
//!
//! The title calls FidelityFX through four imports of
//! `amd_fidelityfx_loader_xbox.dll`; `apps/larp` puts [`create_context`],
//! [`destroy_context`], [`query`] and [`dispatch`] in their slots, so the
//! console's FidelityFX code never runs. The descriptions are FidelityFX's
//! public API (`ffx_api.h`, `ffx_upscale.h`): a context is an object of
//! ours, made for DLSS or for FSR ([`crate::fsr`]) as the upscaler taken
//! when the title makes it. On a DLSS context the jitter queries are
//! answered as FSR answers them, and a dispatch is a DLSS evaluation
//! recorded into the title's host list where the dispatch stands; on an
//! FSR context both are AMD's runtime's. The title picks the FidelityFX path
//! only on a Series S; `apps/larp` detours its pick, after [`prepare`]
//! or [`crate::fsr::prepare`] said one of the two is ready.
//!
//! Which upscaler answers (the title's own, DLSS or FSR), and at what part
//! of the output size the title renders for DLSS or FSR, is asked for at any
//! time ([`ask_upscaler`], [`ask_scale`]: the layer's settings) and taken up
//! where the title takes up its own
//! settings: at its start and at its frame reset, which makes the
//! render-size targets, the upscaler and its context again from sizes it
//! asks for anew: every reset
//! destroys the title's FidelityFX context and makes it again (its callback
//! 18, "FidelityFX upscaler (FSR)"), so a change between DLSS and FSR is
//! a context of the other kind. The reset's
//! callback that sets those sizes is detoured ([`resetting`]) and what is
//! asked is taken there, so every size the reset reads is the new one and
//! none read before it is; outside a reset the title is answered as it was
//! at the last. A change asks the title for the reset by the request its
//! own settings raise, on the title's render thread as it begins a frame
//! ([`render_frame_begins`]). The thread matters: the render thread tests
//! the request twice at a frame's end, before and after it lets the update
//! thread go on. A reset found at the first test runs while the update
//! thread waits; one found only at the second runs while the update thread
//! builds the next frame, which is then recorded with pointers the reset
//! freed (the cascade shadows' shader instance, for one). Raised on the
//! render thread at its frame's begin, the request is there at the first test.
//!
//! NGX is called by function pointer from the driver's core library
//! (`_nvngx.dll`), not linked: nothing of NVIDIA's is part of this program.
//! Its parameter maps are a C++ interface, called through its table of
//! virtual functions, whose layout is checked at start ([`Layout`]).

use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicUsize, Ordering::Relaxed};
use std::sync::{Arc, Mutex, OnceLock};

use windows::Win32::Graphics::Direct3D12::ID3D12Resource;
use windows::core::Interface;

use crate::object::This;

/// The title's upscaler is answered by DLSS or FSR where the host has one
/// (checked when the title loads; with neither, the title keeps its own).
/// `LARP_UPSCALER=off` leaves the title's own, unhooked.
pub fn wanted() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var("LARP_UPSCALER").map_or(true, |v| !v.trim().eq_ignore_ascii_case("off")))
}

/// The upscalers: the title's own (TAA2), DLSS, FSR, and (C3RR) DLSS with Ray Reconstruction
/// ([`crate::rr`]), which is DLSS wherever Ray Reconstruction cannot run.
pub const OWN: u32 = 0;
pub const DLSS: u32 = 1;
pub const FSR: u32 = 2;
pub const DLSS_RR: u32 = 3;
/// Asked for: the default ([`ask_upscaler`]).
const DEFAULT: u32 = u32::MAX;

/// What is asked for: the upscaler, and the render size as a part of the
/// output size (an `f32`'s bits).
static ASKED_UPSCALER: AtomicU32 = AtomicU32::new(DEFAULT);
static ASKED_SCALE: AtomicU32 = AtomicU32::new(0);

/// C3LMB, C3BV: the render size where the settings name none, as a part of the output's: on a card with 20 GB or more
/// two thirds of each side under DLSS (its Quality) and all of it under FSR (not compared there), half of it on another card
/// (docs/topics/lmb-ports.md "The render's size").
pub fn default_scale() -> f64 {
    static CARD: OnceLock<u64> = OnceLock::new();
    scale_on(*CARD.get_or_init(card_memory), asked_upscaler())
}

fn scale_on(card: u64, upscaler: u32) -> f64 {
    const ROOM: u64 = 20 << 30;
    match upscaler {
        _ if card < ROOM => 0.5,
        DLSS | DLSS_RR => 2.0 / 3.0,
        _ => 1.0,
    }
}

/// The memory of the card the layer runs on (the first one Windows names, as its device takes it); 0 if none is named.
fn card_memory() -> u64 {
    use windows::Win32::Graphics::Dxgi::{CreateDXGIFactory2, DXGI_CREATE_FACTORY_FLAGS, IDXGIFactory4};
    // SAFETY: plain queries of a factory of our own.
    unsafe {
        CreateDXGIFactory2::<IDXGIFactory4>(DXGI_CREATE_FACTORY_FLAGS(0))
            .and_then(|factory| factory.EnumAdapters1(0))
            .and_then(|adapter| adapter.GetDesc1())
            .map_or(0, |desc| desc.DedicatedVideoMemory as u64)
    }
}

/// What the title is answered with: the scale's bits, the upscaler above
/// them ([`UPSCALER_SHIFT`]); nothing until the title first asks.
static TAKEN: AtomicU64 = AtomicU64::new(NOT_TAKEN);
const NOT_TAKEN: u64 = u64::MAX;
const UPSCALER_SHIFT: u32 = 32;
/// C3RAW: Ray Reconstruction with raw reflections (`crate::rrraw`): their size is the title's
/// targets', made at its frame reset.
const RAW: u64 = 1 << 40;

/// Why DLSS, FSR and Ray Reconstruction, by their number less one, cannot answer in this run.
static MISSING: [OnceLock<String>; 3] = [const { OnceLock::new() }; 3];

/// The title's request for its frame reset (`g_frame_reset_request`, a
/// byte), as an address; 0 where the reset is not hooked, and what is asked
/// later than the start is then for the next start.
static RESET_REQUEST: AtomicUsize = AtomicUsize::new(0);

/// C3LIGHT: a frame reset is asked for whatever the upscaler ([`ask_reset`]), until the title begins one.
static RESET_ASKED: AtomicBool = AtomicBool::new(false);

/// The title's render thread tells its frames' begins
/// ([`render_frame_begins`]); without them the request is not raised.
static RENDER_THREAD: AtomicBool = AtomicBool::new(false);

/// Why neither DLSS nor FSR answers in this run, where neither can.
static NOT_USED: OnceLock<String> = OnceLock::new();

/// Both sides of the title's render size are multiples of this: it makes
/// targets of a half, a quarter and a sixteenth of the size rounding down
/// and counts the 16-pixel tiles they hold rounding up.
const GRID: i32 = 16;
/// The most pixels of a side the title can render: its lists of 16-pixel
/// tiles hold a tile's column and row in 8 bits each, above them its flags
/// (`CS_ShadowRenderTiledCascades` and 14 more), so what lies past column
/// or row 255 is drawn elsewhere. Its consoles render at most 2560x1440.
const MOST_SIDE: i32 = 256 * GRID;
/// The most 16-pixel tiles the title rendered in this run
/// ([`render_size`]).
static MOST_TILES: AtomicU32 = AtomicU32::new(0);
/// What the title was last told to render and to put out, in `u16`s
/// (width, height, output width and height; 0 before).
static TOLD: AtomicU64 = AtomicU64::new(0);

/// The most 16-pixel tiles the title can have rendered in this run: those
/// it was told, or the most there can be while its own upscaler names the
/// size.
pub(crate) fn most_tiles() -> u64 {
    match MOST_TILES.load(Relaxed) {
        told if told > 0 && on() => u64::from(told),
        _ => (MOST_SIDE / GRID).pow(2) as u64,
    }
}

/// Whether `upscaler` can answer in this run.
fn ready(upscaler: u32) -> bool {
    match upscaler {
        DLSS => NGX.get().is_some(),
        FSR => crate::fsr::ready(),
        DLSS_RR => NGX.get().is_some_and(|ngx| ngx.rr),
        _ => true,
    }
}

fn name(upscaler: u32) -> &'static str {
    match upscaler {
        DLSS => "DLSS",
        FSR => "FSR",
        DLSS_RR => "DLSS Ray Reconstruction",
        _ => "the title's own",
    }
}

/// The upscaler of what is asked or taken.
fn upscaler_of(taken: u64) -> u32 {
    (taken >> UPSCALER_SHIFT) as u32 & 0xFF
}

/// The upscaler asked for, as it can answer: the default is DLSS where it
/// is ready, else FSR where it is, else the title's own; one asked that is
/// not ready leaves the title's own ([`status`] says why). C3NORT fg
/// (docs/topics/core3-additions.md "Frame generation waits for steady
/// frames"): while frame generation is asked for
/// (`crate::dlssfg::needs_upscaler`), the title's own is answered by the
/// default instead, as frame generation's inputs come from that answer
/// ([`upscaler_for`]); switched off, the settings' choice comes back, at the
/// title's frame reset as every change of the upscaler.
fn asked_upscaler() -> u32 {
    upscaler_for(ASKED_UPSCALER.load(Relaxed), ready, crate::dlssfg::needs_upscaler())
}

/// The upscaler the settings alone ask for, as it can answer (without
/// frame generation).
fn settings_upscaler() -> u32 {
    upscaler_for(ASKED_UPSCALER.load(Relaxed), ready, false)
}

/// [`asked_upscaler`] for `asked` (an upscaler or [`DEFAULT`]), with `ready`
/// saying which can answer and `generating` whether frame generation is
/// asked for. c3nort65play: `upscaler=off`, frame generation asked at 394 s,
/// no FidelityFX dispatch of the title's, so no inputs and never steady.
fn upscaler_for(asked: u32, ready: impl Fn(u32) -> bool, generating: bool) -> u32 {
    let default = || [DLSS, FSR].into_iter().find(|&u| ready(u)).unwrap_or(OWN);
    let chosen = match asked {
        DEFAULT => default(),
        u if ready(u) => u,
        // C3RR: DLSS alone is the nearest to it.
        DLSS_RR if ready(DLSS) => DLSS,
        _ => OWN,
    };
    if chosen == OWN && generating { default() } else { chosen }
}

fn asked_for() -> u64 {
    let scale = match ASKED_SCALE.load(Relaxed) {
        0 => (default_scale() as f32).to_bits(),
        asked => asked,
    };
    let upscaler = asked_upscaler();
    let raw = upscaler == DLSS_RR && crate::rrraw::asked() && crate::rrraw::there();
    packed(scale, upscaler) | if raw { RAW } else { 0 }
}

/// C3RAW: the title was last told of Ray Reconstruction with raw reflections.
pub(crate) fn raw_taken() -> bool {
    let taken = TAKEN.load(Relaxed);
    taken != NOT_TAKEN && taken & RAW != 0
}

/// C3RAW: the jitter is handed on negated (`LARP_DLSS_JITTER=negate`).
pub(crate) fn jitter_negated() -> bool {
    NGX.get().is_some_and(|ngx| ngx.negate_jitter)
}

/// What is asked or taken: the scale's bits, the upscaler above them.
fn packed(scale_bits: u32, upscaler: u32) -> u64 {
    u64::from(scale_bits) | u64::from(upscaler) << UPSCALER_SHIFT
}

/// The title's frame reset is to be asked for: it has been answered
/// (`taken`), and not with what is `asked` now.
fn reset_wanted(taken: u64, asked: u64) -> bool {
    taken != NOT_TAKEN && taken != asked
}

/// Asks for an upscaler: [`OWN`], [`DLSS`], [`FSR`] or [`DLSS_RR`]; `None` (or any other
/// number) for the default. From any thread, taken at the title's frame
/// reset (module comment).
pub fn ask_upscaler(which: Option<u32>) {
    let which = which.filter(|w| matches!(*w, OWN | DLSS | FSR | DLSS_RR)).unwrap_or(DEFAULT);
    ASKED_UPSCALER.store(which, Relaxed);
}

/// `upscaler` ([`DLSS`], [`FSR`] or [`DLSS_RR`]) cannot answer in this run: why, for
/// [`status`].
pub fn missing(upscaler: u32, why: &str) {
    if let Some(slot) = upscaler.checked_sub(1).and_then(|i| MISSING.get(i as usize)) {
        let _ = slot.set(why.to_owned());
    }
}

/// Asks for a render size of `scale` of the output size (to the title's
/// grid: [`render_size`]), `None` the [`default_scale`]; from any thread,
/// taken at the title's frame reset.
pub fn ask_scale(scale: Option<f64>) {
    ASKED_SCALE.store(scale.map_or(0, |scale| (scale as f32).to_bits()), Relaxed);
}

/// The title's frame reset is hooked ([`resetting`] is called from it) and
/// its request is the byte at `request`.
pub fn reset_hooked(request: usize) {
    RESET_REQUEST.store(request, Relaxed);
}

/// The begin of the render thread's frames is hooked
/// ([`render_frame_begins`] is called from it).
pub fn render_thread_hooked() {
    RENDER_THREAD.store(true, Relaxed);
}

/// Neither DLSS nor FSR can answer in this run: why, for [`status`].
pub fn not_used(why: &str) {
    let _ = NOT_USED.set(why.to_owned());
}

/// C3LIGHT: the layer can have the title reset its frame ([`ask_reset`]).
pub fn can_reset() -> bool {
    RESET_REQUEST.load(Relaxed) != 0 && RENDER_THREAD.load(Relaxed)
}

/// C3LIGHT: has the title reset its frame once, for an option it reads only then
/// (`larp_game::settings::READ_AT_RESET`); nothing where it cannot ([`can_reset`]). From any thread.
pub fn ask_reset() {
    RESET_ASKED.store(can_reset(), Relaxed);
}

/// What is asked for is taken while the title runs.
pub fn live() -> bool {
    NOT_USED.get().is_none() && RESET_REQUEST.load(Relaxed) != 0 && RENDER_THREAD.load(Relaxed)
}

/// For the settings menu: how the upscaler stands against what was asked
/// for: which answers (and FSR's version), why one asked is not there, or
/// when what is asked is taken; empty with nothing to say.
pub fn status() -> String {
    if let Some(why) = NOT_USED.get() {
        return format!("Not there: {why}.");
    }
    let mut said = Vec::new();
    let asked = ASKED_UPSCALER.load(Relaxed);
    if matches!(asked, DLSS | FSR | DLSS_RR) && !ready(asked) {
        // (Without DLSS nothing asked for Ray Reconstruction.)
        let why = MISSING[asked as usize - 1].get().or_else(|| MISSING[0].get().filter(|_| asked == DLSS_RR));
        let why = why.map_or("not readied", String::as_str);
        said.push(format!("{} not there: {why}.", name(asked)));
    }
    match TAKEN.load(Relaxed) {
        taken if taken != NOT_TAKEN && taken != asked_for() => {
            said.push(if live() { "Waits for the title's frame reset." } else { "Taken at the next start." }.to_owned());
        }
        taken => match upscaler_of(if taken == NOT_TAKEN { asked_for() } else { taken }) {
            DLSS => said.push("DLSS answers.".to_owned()),
            DLSS_RR => said.push(crate::rr::status()), // C3RR
            FSR => said.push(crate::fsr::version().map_or("FSR answers.".to_owned(), |v| format!("FSR {v} answers."))),
            _ => {}
        },
    }
    // C3NORT fg: answering where the settings have the title's own.
    if upscaler() != OWN && settings_upscaler() == OWN {
        said.push(
            "For frame generation while it is on: the title's own upscaler gives it no depth or motion vectors."
                .to_owned(),
        );
    }
    let [width, height, out_width, out_height] = told();
    let scale = f64::from(f32::from_bits(TAKEN.load(Relaxed) as u32));
    if out_width > 0 && on() && (width, height) != size_at(scale, out_width, out_height) {
        // C3DLAA: NVIDIA's DLAA is the output's own size.
        let not = if scale >= 1.0 && upscaler() != FSR && perf_quality(width as f32 / out_width as f32) != 5 {
            format!(" That is upscaled, not DLAA: for DLAA take a display resolution of at most {MOST_SIDE} pixels a side.")
        } else {
            String::new()
        };
        said.push(format!("The title renders at most {MOST_SIDE} pixels a side: {width}x{height}.{not}"));
    }
    said.join(" ")
}

/// What the title was last told ([`TOLD`]).
fn told() -> [i32; 4] {
    let packed = TOLD.load(Relaxed);
    [48, 32, 16, 0].map(|at| i32::from((packed >> at) as u16))
}

/// What the title is answered with: at its first question what is asked,
/// from then on what its last frame reset took ([`resetting`]).
fn taken() -> u64 {
    let asked = asked_for();
    match TAKEN.compare_exchange(NOT_TAKEN, asked, Relaxed, Relaxed) {
        Ok(_) => {
            crate::rrraw::taken(asked & RAW != 0); // C3RAW
            asked
        }
        Err(taken) => taken,
    }
}

/// The title's render thread begins a frame: while what is asked is not
/// what the title was answered with, its request for the frame reset is
/// raised, here and on this thread so that the frame's end finds it at its
/// first test (module comment), and at every frame until the reset has
/// taken it.
pub fn render_frame_begins() {
    let request = RESET_REQUEST.load(Relaxed);
    if request != 0 && (reset_wanted(TAKEN.load(Relaxed), asked_for()) || RESET_ASKED.load(Relaxed)) {
        // SAFETY: the title's global in its mapped image, a byte its own
        // code sets to 1 (`frame_reset_request`) and reads on its update
        // and render threads.
        unsafe { (request as *mut u8).write_volatile(1) };
    }
}

/// The upscaler that answers as the title was last told, or as asked
/// before it was told anything (for the settings menu): [`OWN`], [`DLSS`]
/// or [`FSR`].
pub(crate) fn upscaler() -> u32 {
    upscaler_of(match TAKEN.load(Relaxed) {
        NOT_TAKEN => asked_for(),
        taken => taken,
    })
}

/// DLSS or FSR answers as the title was last told, or as asked before it
/// was told anything (for the settings menu).
pub(crate) fn on() -> bool {
    upscaler() != OWN
}

/// C3RR: Ray Reconstruction is taken, or asked before the title was told anything: the
/// targets its guides are read from get memory of their own (`crate::poolheap`).
pub(crate) fn reconstructs() -> bool {
    upscaler() == DLSS_RR
}

/// C3LIGHT: DLSS answers, or Ray Reconstruction with its newest model: a net is cut by waves (`crate::farcut`). The models D and E show
/// the waves as dark bands that move (c3light37).
pub(crate) fn evens() -> bool {
    match upscaler() {
        DLSS => true,
        DLSS_RR => crate::rr::newest_model(),
        _ => false,
    }
}

/// C3RR: the render size the title was last told.
pub(crate) fn render_told() -> [u32; 2] {
    let [width, height, ..] = told();
    [width as u32, height as u32]
}

/// The title's frame reset is about to set its output and render size, the
/// first thing it makes again: what is asked is taken from here on.
pub fn resetting() {
    crate::slotfree::frame_reset();
    crate::windowwatch::frame_reset(); // C3OPEN
    if RESET_ASKED.swap(false, Relaxed) {
        tracing::info!("settings: the title resets its frame for an option it reads only then"); // C3LIGHT
    }
    let asked = asked_for();
    let was = TAKEN.swap(asked, Relaxed);
    // C3HUNT: the first native picture after DLAA is incomplete.
    crate::host::resethold::reset(was == packed(1.0f32.to_bits(), DLSS) && asked == packed(1.0f32.to_bits(), OWN));
    crate::rr::forget(); // C3RR
    crate::rrraw::taken(asked & RAW != 0); // C3RAW
    if was != asked {
        tracing::info!(
            upscaler = name(upscaler_of(asked)),
            scale = f32::from_bits(asked as u32),
            // C3NORT fg: the layer's upscaler where the settings have the title's own.
            for_frame_generation = upscaler_of(asked) != settings_upscaler(),
            raw_reflections = asked & RAW != 0,
            "upscaler: the settings' choice taken at the title's frame reset"
        );
    }
}

/// DLSS or FSR answers in place of the title's own upscaler (for the
/// detour of its pick): the layer answers the title's FidelityFX path.
pub fn answers() -> bool {
    upscaler_of(taken()) != OWN
}

/// (ours, C3BENCHEND) What the picture is made with now, for the benchmark's end screen: the upscaler
/// and its render size of the output's side (`DLSS 50%`).
pub(crate) fn in_use() -> String {
    match upscaler_of(taken()) {
        OWN => name(OWN).to_owned(),
        u => {
            let [render, _, output, _] = told();
            let scale = if output > 0 { f64::from(render) / f64::from(output) } else { f64::from(f32::from_bits(taken() as u32)) };
            format!("{} {:.0}%", name(u), scale * 100.0)
        }
    }
}

/// C3MENU3: [`in_use`] for the F3 stats: "DLSS Quality · from 2560 × 1440". It asks nothing of the title's answer.
pub(crate) fn for_stats() -> String {
    let u = upscaler();
    let [render, height, output, _] = told();
    if u == OWN || output == 0 {
        return if u == OWN { "the title's own upscaler".to_owned() } else { family(u).to_owned() };
    }
    let mode = match perf_quality(render as f32 / output as f32) {
        5 if u == FSR => "Native AA",
        quality => mode_name(quality),
    };
    stats_text(family(u), mode, [render, height, output])
}

/// C3DLAA: "DLAA" by itself; every other mode behind whose upscaler it is.
fn stats_text(family: &str, mode: &str, [render, height, output]: [i32; 3]) -> String {
    let from = if render == output { String::new() } else { format!(" · from {render} × {height}") };
    if mode == mode_name(5) { format!("{mode}{from}") } else { format!("{family} {mode}{from}") }
}

/// C3DLAA: what the settings menu calls a render at the output's own size: NVIDIA's DLAA, FSR's Native AA, or neither
/// with the title's own upscaler.
pub fn native_name() -> &'static str {
    native_name_of(asked_upscaler())
}

fn native_name_of(upscaler: u32) -> &'static str {
    match upscaler {
        DLSS | DLSS_RR => "native (DLAA)",
        FSR => "native (FSR Native AA)",
        _ => "native",
    }
}

/// Whose upscaler it is (Ray Reconstruction is DLSS's).
fn family(upscaler: u32) -> &'static str {
    if upscaler == FSR { "FSR" } else { "DLSS" }
}

/// C3NORT fg: [`in_use`] for a log line from any present, without
/// fixing what the title is answered with before its first question
/// ([`taken`] would): then the upscaler asked for, so marked.
pub(crate) fn in_use_said() -> String {
    match TAKEN.load(Relaxed) {
        NOT_TAKEN => format!("{} (not asked by the title yet)", name(upscaler_of(asked_for()))),
        _ => in_use(),
    }
}

/// The render size on the path DLSS or FSR answers for an output of `width` x
/// `height`: each side the scale taken of the output's, to the nearest
/// line of the title's grid ([`GRID`]) that is not past the output's; both
/// sides by less where the longer would pass [`MOST_SIDE`].
pub fn render_size(width: i32, height: i32) -> (i32, i32) {
    let scale = f64::from(f32::from_bits(taken() as u32));
    let size = size_for(scale, width, height);
    MOST_TILES.fetch_max((size.0 / GRID * (size.1 / GRID)) as u32, Relaxed);
    let packed = [size.0, size.1, width, height].iter().fold(0u64, |all, side| all << 16 | u64::from(*side as u16));
    if TOLD.swap(packed, Relaxed) != packed && size != size_at(scale, width, height) {
        tracing::info!(
            render = format_args!("{}x{}", size.0, size.1),
            output = format_args!("{width}x{height}"),
            scale,
            "upscaler: less than the scale asked for: the title's tile lists end at {MOST_SIDE} pixels a side"
        );
    }
    size
}

/// [`render_size`] at a scale.
fn size_for(scale: f64, width: i32, height: i32) -> (i32, i32) {
    size_at(scale.min(f64::from(MOST_SIDE) / f64::from(width.max(height).max(1))), width, height)
}

/// Each side of an output at a scale, on the title's grid.
fn size_at(scale: f64, width: i32, height: i32) -> (i32, i32) {
    let side = |output: i32| {
        let lines = (f64::from(output) * scale / f64::from(GRID) + 0.5).floor() as i32;
        lines.min(output / GRID).max(1) * GRID
    };
    (side(width), side(height))
}

// FidelityFX API constants (`ffx_api.h`, `ffx_upscale.h`).
const FFX_OK: u32 = 0;
const FFX_ERROR: u32 = 1;
const FFX_UNKNOWN_DESCTYPE: u32 = 2;
const FFX_PARAMETER: u32 = 6;
const CREATE_UPSCALE: u64 = 0x0001_0000;
const DISPATCH_UPSCALE: u64 = 0x0001_0001;
const QUERY_PHASE_COUNT: u64 = 0x0001_0004;
const QUERY_JITTER_OFFSET: u64 = 0x0001_0005;
const QUERY_GPU_MEMORY: u64 = 0x0001_0008;
/// `FFX_UPSCALE_ENABLE_*` create flags.
const FFX_HDR: u32 = 1 << 0;
const FFX_DISPLAY_RESOLUTION_MV: u32 = 1 << 1;
const FFX_MV_JITTERED: u32 = 1 << 2;
const FFX_DEPTH_INVERTED: u32 = 1 << 3;
const FFX_AUTO_EXPOSURE: u32 = 1 << 5;

// NGX constants (`nvsdk_ngx_defs.h`).
const NGX_VERSION_API: u32 = 0x15;
const NGX_ENGINE_CUSTOM: i32 = 0;
const NGX_FEATURE_SUPER_SAMPLING: i32 = 1;
const DLSS_IS_HDR: i32 = 1 << 0;
const DLSS_MV_LOW_RES: i32 = 1 << 1;
const DLSS_MV_JITTERED: i32 = 1 << 2;
const DLSS_DEPTH_INVERTED: i32 = 1 << 3;
const DLSS_AUTO_EXPOSURE: i32 = 1 << 6;
/// Each mode's model (`NVSDK_NGX_DLSS_Hint_Render_Preset_*`), named here so
/// that a driver's update does not change it: M, but L for Ultra
/// Performance. NVIDIA's default for DLAA, Quality and Balanced is K.
/// C3BV: K smears the road's grain into blotches while the camera moves, at
/// the output's own size too; M keeps it, and L does no better at the same
/// cost (runs c3dlss1 to c3dlss3;
/// docs/topics/lmb-ports.md "The model").
const PRESET_L: u32 = 12;
const PRESET_M: u32 = 13;
/// The modes' preset parameters, each with its model.
const PRESETS: [(&std::ffi::CStr, u32); 6] = [
    (c"DLSS.Hint.Render.Preset.DLAA", PRESET_M),
    (c"DLSS.Hint.Render.Preset.UltraQuality", PRESET_M),
    (c"DLSS.Hint.Render.Preset.Quality", PRESET_M),
    (c"DLSS.Hint.Render.Preset.Balanced", PRESET_M),
    (c"DLSS.Hint.Render.Preset.Performance", PRESET_M),
    (c"DLSS.Hint.Render.Preset.UltraPerformance", PRESET_L),
];

const NGX_SUCCESS: u32 = 1;

/// `NVSDK_NGX_SUCCEED`.
pub(crate) fn succeeded(result: u32) -> bool {
    result & 0xFFF0_0000 != 0xBAD0_0000
}

// The core's exports (`nvsdk_ngx.h`; `__cdecl`, the Win64 convention).
type InitProjectId = unsafe extern "C" fn(
    project: *const u8,
    engine: i32,
    engine_version: *const u8,
    data_path: *const u16,
    device: *mut c_void,
    version: u32,
    info: *const CommonInfo,
) -> u32;
pub(crate) type GetParams = unsafe extern "C" fn(out: *mut *mut Params) -> u32;
pub(crate) type DestroyParams = unsafe extern "C" fn(params: *mut Params) -> u32;
pub(crate) type CreateFeature =
    unsafe extern "C" fn(list: *mut c_void, feature: i32, params: *mut Params, handle: *mut *mut c_void) -> u32;
pub(crate) type EvaluateFeature =
    unsafe extern "C" fn(list: *mut c_void, handle: *const c_void, params: *const Params, progress: *const c_void) -> u32;
pub(crate) type ReleaseFeature = unsafe extern "C" fn(handle: *mut c_void) -> u32;
type LogCallback = unsafe extern "C" fn(message: *const u8, level: u32, feature: i32);

/// `NVSDK_NGX_FeatureCommonInfo`.
#[repr(C)]
struct CommonInfo {
    paths: *const *const u16,
    path_count: u32,
    internal: *mut c_void,
    log: Option<LogCallback>,
    log_level: u32,
    other_sinks_off: bool,
}

/// `NVSDK_NGX_Parameter`: a C++ object, its virtual function table first.
#[repr(C)]
pub(crate) struct Params {
    vtable: *const usize,
}

/// Where each `Set` and `Get` overload of `NVSDK_NGX_Parameter` is in its
/// table. Declared: `Set` for u64, f32, f64, u32, i32, D3D11, D3D12,
/// pointer, the same eight `Get`, then `Reset`. MSVC places the overloads
/// of one name in reverse order of declaration; which layout the core has
/// is found at start ([`probe`]).
#[derive(Clone, Copy, Debug)]
pub(crate) struct Layout {
    set_pointer: usize,
    set_u32: usize,
    set_i32: usize,
    set_f32: usize,
    set_d3d12: usize,
    get_u32: usize,
    get_i32: usize,
    get_f32: usize,
    name: &'static str,
}

const LAYOUTS: [Layout; 2] = [
    Layout {
        set_pointer: 0,
        set_u32: 4,
        set_i32: 3,
        set_f32: 6,
        set_d3d12: 1,
        get_u32: 12,
        get_i32: 11,
        get_f32: 14,
        name: "overloads in reverse order",
    },
    Layout {
        set_pointer: 7,
        set_u32: 3,
        set_i32: 4,
        set_f32: 1,
        set_d3d12: 6,
        get_u32: 11,
        get_i32: 12,
        get_f32: 9,
        name: "overloads in declared order",
    },
];

/// A parameter map of NGX's and the layout of its table.
#[derive(Clone, Copy)]
pub(crate) struct Map {
    pub(crate) params: *mut Params,
    pub(crate) layout: Layout,
}

impl Map {
    fn slot(&self, index: usize) -> usize {
        // SAFETY: a live map from the core; its table has 17 entries and
        // every index here is below that.
        unsafe { (*self.params).vtable.add(index).read() }
    }

    pub(crate) fn set_u32(&self, name: &std::ffi::CStr, value: u32) {
        // SAFETY: the table's entry for this overload ([`Layout`]).
        let f: unsafe extern "C" fn(*mut Params, *const u8, u32) =
            unsafe { std::mem::transmute(self.slot(self.layout.set_u32)) };
        // SAFETY: a live map and a terminated name.
        unsafe { f(self.params, name.as_ptr().cast(), value) };
    }

    pub(crate) fn set_i32(&self, name: &std::ffi::CStr, value: i32) {
        // SAFETY: as `set_u32`.
        let f: unsafe extern "C" fn(*mut Params, *const u8, i32) =
            unsafe { std::mem::transmute(self.slot(self.layout.set_i32)) };
        // SAFETY: as `set_u32`.
        unsafe { f(self.params, name.as_ptr().cast(), value) };
    }

    pub(crate) fn set_f32(&self, name: &std::ffi::CStr, value: f32) {
        // SAFETY: as `set_u32`.
        let f: unsafe extern "C" fn(*mut Params, *const u8, f32) =
            unsafe { std::mem::transmute(self.slot(self.layout.set_f32)) };
        // SAFETY: as `set_u32`.
        unsafe { f(self.params, name.as_ptr().cast(), value) };
    }

    pub(crate) fn set_resource(&self, name: &std::ffi::CStr, value: *mut c_void) {
        // SAFETY: as `set_u32`.
        let f: unsafe extern "C" fn(*mut Params, *const u8, *mut c_void) =
            unsafe { std::mem::transmute(self.slot(self.layout.set_d3d12)) };
        // SAFETY: as `set_u32`; NGX holds no reference to the resource.
        unsafe { f(self.params, name.as_ptr().cast(), value) };
    }

    /// C3RR: a pointer to values NGX reads as the feature is evaluated (it keeps the address
    /// alone: what is there must live as long as the map).
    pub(crate) fn set_pointer(&self, name: &std::ffi::CStr, value: *mut c_void) {
        // SAFETY: as `set_u32`.
        let f: unsafe extern "C" fn(*mut Params, *const u8, *mut c_void) =
            unsafe { std::mem::transmute(self.slot(self.layout.set_pointer)) };
        // SAFETY: as `set_u32`.
        unsafe { f(self.params, name.as_ptr().cast(), value) };
    }

    /// A `Get` overload into eight bytes (wider than any of the kinds read).
    fn get(&self, index: usize, name: &std::ffi::CStr) -> Option<u64> {
        let mut out = 0u64;
        // SAFETY: the table's entry; every overload takes a pointer to at
        // most eight bytes.
        let f: unsafe extern "C" fn(*const Params, *const u8, *mut u64) -> u32 =
            unsafe { std::mem::transmute(self.slot(index)) };
        // SAFETY: a live map, a terminated name and eight writable bytes.
        let result = unsafe { f(self.params, name.as_ptr().cast(), &mut out) };
        succeeded(result).then_some(out)
    }

    pub(crate) fn get_i32(&self, name: &std::ffi::CStr) -> Option<i32> {
        self.get(self.layout.get_i32, name).map(|v| v as u32 as i32)
    }

    pub(crate) fn get_u32(&self, name: &std::ffi::CStr) -> Option<u32> {
        self.get(self.layout.get_u32, name).map(|v| v as u32)
    }
}

/// The core's functions and what init gave.
pub(crate) struct Ngx {
    pub(crate) allocate: GetParams,
    pub(crate) destroy: DestroyParams,
    pub(crate) create: CreateFeature,
    pub(crate) evaluate: EvaluateFeature,
    pub(crate) release: ReleaseFeature,
    pub(crate) layout: Layout,
    /// One model for every mode (`LARP_DLSS_PRESET`); none: [`PRESETS`].
    preset: Option<u32>,
    negate_jitter: bool,
    /// C3RR: Ray Reconstruction is there.
    pub(crate) rr: bool,
}

// SAFETY: function pointers into the core, and plain values.
unsafe impl Send for Ngx {}
// SAFETY: as above; calls into NGX go under [`LOCK`].
unsafe impl Sync for Ngx {}

static NGX: OnceLock<Ngx> = OnceLock::new();

/// C3DLSS5: the core's functions, for DLSS 5 (`crate::dlss5`).
pub(crate) fn ngx() -> Option<&'static Ngx> {
    NGX.get()
}

/// NGX's calls are not thread-safe: every one goes under this.
static LOCK: Mutex<()> = Mutex::new(());

pub(crate) fn lock() -> std::sync::MutexGuard<'static, ()> {
    LOCK.lock().unwrap_or_else(|e| e.into_inner())
}

/// A UTF-16 string, terminated.
fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}

/// The folders the registry names for NGX's core, in the order NVIDIA's
/// own loader reads them (`nvsdk_ngx_loader.h`): the driver's keys (a
/// driver installed into the driver store), then the older location, which
/// is the one Wine and Proton set. The loader's first source, a query of
/// the adapter for the same path, is not made.
fn core_folders() -> Vec<String> {
    [
        (r"SYSTEM\CurrentControlSet\Services\nvlddmkm\Parameters\NGXCore", "NGXPath"),
        (r"SYSTEM\CurrentControlSet\Services\nvlddmkm\NGXCore", "NGXPath"),
        (r"SOFTWARE\NVIDIA Corporation\Global\NGXCore", "FullPath"),
    ]
    .into_iter()
    .filter_map(|(key, value)| registry_text(key, value))
    .collect()
}

/// A text value under `HKEY_LOCAL_MACHINE`.
pub(crate) fn registry_text(key: &str, value: &str) -> Option<String> {
    use windows_sys::Win32::System::Registry::{HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ, RegGetValueW};
    let key = wide(key);
    let value = wide(value);
    let mut buffer = vec![0u16; 1024];
    let mut bytes = (buffer.len() * 2) as u32;
    // SAFETY: terminated strings and a buffer of `bytes` bytes.
    let status = unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            key.as_ptr(),
            value.as_ptr(),
            RRF_RT_REG_SZ,
            std::ptr::null_mut(),
            buffer.as_mut_ptr().cast(),
            &mut bytes,
        )
    };
    if status != 0 {
        return None;
    }
    let len = buffer.iter().position(|&c| c == 0).unwrap_or(buffer.len());
    Some(String::from_utf16_lossy(&buffer[..len]))
}

/// Loads NGX's core: from the registry's folders, else by name.
fn load_core() -> Result<(usize, String), String> {
    use windows_sys::Win32::System::LibraryLoader::LoadLibraryW;
    let mut tried = Vec::new();
    let named = core_folders().into_iter().map(|folder| format!(r"{}\_nvngx.dll", folder.trim_end_matches('\\')));
    for path in named.chain(["_nvngx.dll".to_owned(), "nvngx.dll".to_owned()]) {
        let w = wide(&path);
        // SAFETY: a terminated path.
        let module = unsafe { LoadLibraryW(w.as_ptr()) };
        if !module.is_null() {
            return Ok((module as usize, path));
        }
        tried.push(path);
    }
    Err(format!("no NGX core ({})", tried.join(", ")))
}

fn export(module: usize, name: &std::ffi::CStr) -> Result<usize, String> {
    use windows_sys::Win32::System::LibraryLoader::GetProcAddress;
    // SAFETY: a loaded module and a terminated name.
    match unsafe { GetProcAddress(module as _, name.as_ptr().cast()) } {
        Some(f) => Ok(f as usize),
        None => Err(format!("the NGX core has no {}", name.to_string_lossy())),
    }
}

/// NGX's own log lines (`LARP_DLSS_LOG=1`).
unsafe extern "C" fn ngx_log(message: *const u8, _level: u32, _feature: i32) {
    if message.is_null() {
        return;
    }
    // SAFETY: NGX passes a terminated string, valid for the call.
    let text = unsafe { std::ffi::CStr::from_ptr(message.cast()) };
    tracing::debug!("NGX: the library says: {}", text.to_string_lossy().trim_end());
}

/// Which layout the core's parameter maps have: an integer and a float set
/// and read back on a map of its own. None if neither layout reads them.
fn probe(allocate: GetParams, destroy: DestroyParams) -> Option<Layout> {
    for layout in LAYOUTS {
        let mut params = std::ptr::null_mut();
        // SAFETY: the core's export; it writes the map's pointer.
        if !succeeded(unsafe { allocate(&mut params) }) || params.is_null() {
            return None;
        }
        let map = Map { params, layout };
        map.set_u32(c"larp.probe.u32", 0x1234_5678);
        map.set_f32(c"larp.probe.f32", 2.5);
        let whole = map.get_u32(c"larp.probe.u32") == Some(0x1234_5678)
            && map.get(layout.get_f32, c"larp.probe.f32").map(|v| v as u32) == Some(2.5f32.to_bits());
        // SAFETY: a map from `allocate`.
        unsafe { destroy(params) };
        if whole {
            return Some(layout);
        }
    }
    None
}

/// The preset asked for every mode (`LARP_DLSS_PRESET`: a letter or the
/// number); none: each mode's own ([`PRESETS`]).
fn preset() -> Option<u32> {
    let v = std::env::var("LARP_DLSS_PRESET").ok()?;
    let v = v.trim();
    v.parse::<u32>().ok().or_else(|| match v.to_ascii_uppercase().as_bytes() {
        [c @ b'A'..=b'O'] => Some(u32::from(c - b'A') + 1),
        _ => None,
    })
}

/// C3BV, for a run that compares: `LARP_DLSS_TURNS=<scale>:<model>,...`, a render size (a part of the output's)
/// and a model for each bench pass in turn (`docs/topics/lmb-ports.md` "The render's size").
fn turns_of(text: &str) -> Vec<(f64, u32)> {
    text.split([',', ';'])
        .filter_map(|turn| turn.trim().split_once(':'))
        .filter_map(|(scale, model)| {
            let scale = scale.trim().parse::<f64>().ok().filter(|s| (0.25..=1.0).contains(s))?;
            match model.trim().to_ascii_uppercase().as_bytes() {
                [c @ b'A'..=b'O'] => Some((scale, u32::from(c - b'A') + 1)),
                _ => None,
            }
        })
        .collect()
}

/// The model of the bench pass under way ([`turns_of`]); 0 with none.
static TURN_MODEL: AtomicU32 = AtomicU32::new(0);

/// A segment of bench pass `pass` (from 1) begins (`crate::benchrun`): the pass's size and model are asked for at its
/// first mark, its travel.
pub(crate) fn bench_pass(pass: u32) {
    crate::rr::bench_pass(pass); // C3RR
    static TURNS: OnceLock<Vec<(f64, u32)>> = OnceLock::new();
    static PASS: AtomicU32 = AtomicU32::new(0);
    let turns = TURNS.get_or_init(|| {
        let text = std::env::var("LARP_DLSS_TURNS").unwrap_or_default();
        let turns = turns_of(&text);
        let named = text.split([',', ';']).filter(|turn| !turn.trim().is_empty()).count();
        if turns.len() != named {
            tracing::warn!("DLSS: LARP_DLSS_TURNS={text}: {} of {named} turns read, the others left out", turns.len());
        }
        turns
    });
    if turns.is_empty() || PASS.swap(pass, Relaxed) == pass {
        return;
    }
    let (scale, model) = turns[(pass.max(1) as usize - 1) % turns.len()];
    TURN_MODEL.store(model, Relaxed);
    ask_scale(Some(scale));
    tracing::info!("DLSS: bench pass {pass}: scale {scale} model {}", preset_name(model));
}

/// The model asked for every mode now: the trial's (`srmodel`), the bench pass's, else [`preset`]'s.
fn asked_model(ngx: &Ngx) -> Option<u32> {
    let trial = crate::trial::value(crate::trial::Name::SrModel).map(|v| v as u32).filter(|model| (1..=15).contains(model));
    trial.or(Some(TURN_MODEL.load(Relaxed)).filter(|&model| model != 0)).or(ngx.preset)
}

/// The preset of a feature of perf-quality `quality` ([`perf_quality`]).
fn preset_of(quality: i32, asked: Option<u32>) -> u32 {
    asked.unwrap_or(match quality {
        3 => PRESET_L,
        _ => PRESET_M,
    })
}

fn preset_name(preset: u32) -> String {
    match preset {
        1..=15 => char::from(b'A' + (preset - 1) as u8).to_string(),
        n => n.to_string(),
    }
}

/// Makes NGX ready on the host device, before the title runs: loads the
/// core, initialises it with a project identifier, asks whether DLSS is
/// there and checks the parameter maps' layout. Ok: the line to print;
/// Err: why DLSS is not used.
pub fn prepare() -> Result<String, String> {
    let _zone = larp_tracy::zone!("upscaler: prepare");
    let host = crate::host::host().ok_or("no host D3D12 device")?;
    let (module, core) = load_core()?;
    let init = export(module, c"NVSDK_NGX_D3D12_Init_ProjectID")?;
    let get_capability = export(module, c"NVSDK_NGX_D3D12_GetCapabilityParameters")?;
    let allocate = export(module, c"NVSDK_NGX_D3D12_AllocateParameters")?;
    let destroy = export(module, c"NVSDK_NGX_D3D12_DestroyParameters")?;
    let create = export(module, c"NVSDK_NGX_D3D12_CreateFeature")?;
    let evaluate = export(module, c"NVSDK_NGX_D3D12_EvaluateFeature")?;
    let release = export(module, c"NVSDK_NGX_D3D12_ReleaseFeature")?;
    // SAFETY: the core's exports, of these signatures (`nvsdk_ngx.h`).
    let (init, get_capability, allocate, destroy, create, evaluate, release): (
        InitProjectId,
        GetParams,
        GetParams,
        DestroyParams,
        CreateFeature,
        EvaluateFeature,
        ReleaseFeature,
    ) = unsafe {
        (
            std::mem::transmute::<usize, InitProjectId>(init),
            std::mem::transmute::<usize, GetParams>(get_capability),
            std::mem::transmute::<usize, GetParams>(allocate),
            std::mem::transmute::<usize, DestroyParams>(destroy),
            std::mem::transmute::<usize, CreateFeature>(create),
            std::mem::transmute::<usize, EvaluateFeature>(evaluate),
            std::mem::transmute::<usize, ReleaseFeature>(release),
        )
    };
    // The model's folder, searched after the program's own.
    let model = std::env::var("LARP_DLSS_PATH").ok().filter(|p| !p.trim().is_empty());
    // Kept for the run: NGX may look in the folder after init returns.
    // C3DLSS5: and DLSS 5's runtime folder (`LARP_DLSS5_PATH`).
    let paths: &'static [*const u16] = Box::leak(
        model
            .iter()
            .cloned()
            .chain(crate::dlss5::runtime_folder())
            .map(|p| Box::leak(wide(&p).into_boxed_slice()).as_ptr())
            .collect(),
    );
    let log = std::env::var_os("LARP_DLSS_LOG").is_some_and(|v| v == "1");
    let info: &'static CommonInfo = Box::leak(Box::new(CommonInfo {
        paths: if paths.is_empty() { std::ptr::null() } else { paths.as_ptr() },
        path_count: paths.len() as u32,
        internal: std::ptr::null_mut(),
        log: log.then_some(ngx_log as LogCallback),
        log_level: u32::from(log),
        other_sinks_off: false,
    }));
    // NGX writes its own files (logs) under this folder.
    let data = wide(&std::env::temp_dir().to_string_lossy());
    // A project identifier of ours (GUID form), engine "custom".
    const PROJECT: &std::ffi::CStr = c"6e0c1f52-5b0a-4c1e-9d63-2f1a7c9b4d10";
    // SAFETY: the export, with terminated strings, the live host device and
    // an information block that outlives the call.
    let result = unsafe {
        init(
            PROJECT.as_ptr().cast(),
            NGX_ENGINE_CUSTOM,
            c"1.0".as_ptr().cast(),
            data.as_ptr(),
            host.device.as_raw(),
            NGX_VERSION_API,
            info,
        )
    };
    if !succeeded(result) {
        return Err(format!("NGX init refused ({result:#x}; core {core})"));
    }
    let layout = probe(allocate, destroy).ok_or("NGX's parameter maps have neither known layout")?;
    let mut caps = std::ptr::null_mut();
    // SAFETY: the export; it writes the map's pointer.
    let result = unsafe { get_capability(&mut caps) };
    if !succeeded(result) || caps.is_null() {
        return Err(format!("NGX gave no capability parameters ({result:#x})"));
    }
    let map = Map { params: caps, layout };
    let available = map.get_i32(c"SuperSampling.Available");
    let old_driver = map.get_i32(c"SuperSampling.NeedsUpdatedDriver");
    let init_result = map.get_i32(c"SuperSampling.FeatureInitResult");
    // C3DLSS5: what the same map says of DLSS 5.
    crate::dlss5::capabilities(&map, get_capability, destroy);
    // C3RR: and of Ray Reconstruction.
    let rr = crate::rr::capability(&map, model.as_deref());
    // SAFETY: a map from `get_capability`, which the caller destroys.
    unsafe { destroy(caps) };
    if old_driver.is_some_and(|v| v != 0) {
        return Err("DLSS needs a newer driver".to_owned());
    }
    if available != Some(1) {
        return Err(format!(
            "DLSS is not available (SuperSampling.Available {available:?}, FeatureInitResult {init_result:?}; \
             model folder {})",
            model.as_deref().unwrap_or("none: LARP_DLSS_PATH unset")
        ));
    }
    let preset = preset();
    let negate_jitter = std::env::var("LARP_DLSS_JITTER").as_deref() == Ok("negate");
    if let Err(why) = &rr {
        missing(DLSS_RR, why);
    }
    let _ = NGX.set(Ngx {
        allocate,
        destroy,
        create,
        evaluate,
        release,
        layout,
        preset,
        negate_jitter,
        rr: rr.is_ok(),
    });
    Ok(format!(
        "NGX core {core}, model folder {}, preset {}, parameter maps with {}{}; Ray Reconstruction {}",
        model.as_deref().unwrap_or("none (the program's own)"),
        preset.map_or("each mode's own".to_owned(), preset_name),
        layout.name,
        if negate_jitter { ", jitter negated (LARP_DLSS_JITTER=negate)" } else { "" },
        rr.map_or_else(|why| format!("not there: {why}"), |()| "there".to_owned())
    ))
}

/// The title's mode pick went through the detour: `picked` is what the
/// title's function gave, `answered` what the title is told.
pub fn mode_picked(picked: u32, answered: u32) {
    static SAID: AtomicBool = AtomicBool::new(false);
    if picked != answered && !SAID.swap(true, Relaxed) {
        tracing::debug!(picked, answered, "upscaler: the title's mode pick answered with FidelityFX in place of its own, run by DLSS or FSR");
    }
    FORCED.fetch_add(u64::from(picked != answered), Relaxed);
}

/// A DLSS feature and the parameter map it is evaluated with. Released
/// when the last share goes: the context's, and each host list's that
/// evaluated it ([`crate::host::HostList::hold`]), let go once it has run.
struct Feature {
    handle: usize,
    params: usize,
    /// Render and output size it was made for.
    render: [u32; 2],
    output: [u32; 2],
    /// Made to find the exposure itself (the context's flag, or a dispatch
    /// without an exposure texture).
    auto_exposure: bool,
    /// The model asked for as it was made ([`asked_model`]).
    asked_model: Option<u32>,
}

impl Drop for Feature {
    fn drop(&mut self) {
        let Some(ngx) = NGX.get() else { return };
        let _held = lock();
        // SAFETY: a handle and a map from the core, used by nothing that is
        // still to run (every list that evaluated it held a share).
        unsafe {
            let result = (ngx.release)(self.handle as *mut c_void);
            if !succeeded(result) {
                tracing::warn!(result = format_args!("{result:#x}"), "DLSS: a feature could not be released");
            }
            (ngx.destroy)(self.params as *mut Params);
        }
        RELEASED.fetch_add(1, Relaxed);
    }
}

/// A context the title made.
struct Context {
    flags: u32,
    max_render: [u32; 2],
    max_upscale: [u32; 2],
    feature: Mutex<Option<Arc<Feature>>>,
    /// What the last feature that could not be made was asked for (render
    /// and output size, auto exposure): not tried again as long as the
    /// title asks the same.
    refused: Mutex<Option<([u32; 2], [u32; 2], bool)>>,
    /// Made for FSR: the runtime's side ([`crate::fsr`]); none, for DLSS.
    fsr: Option<crate::fsr::Context>,
    /// C3RR: made for DLSS with Ray Reconstruction: its side ([`crate::rr`]). `feature` is then
    /// Super Resolution's, for the dispatches it leaves.
    rr: Option<crate::rr::Context>,
}

/// Since the start: features made and released, the detour's answers that
/// were not the title's.
static CREATED: AtomicU64 = AtomicU64::new(0);
static RELEASED: AtomicU64 = AtomicU64::new(0);
static FORCED: AtomicU64 = AtomicU64::new(0);
/// Since the last report: evaluations, failed evaluations or creations,
/// resets asked, dispatches with nothing recorded (no host list or
/// resource), dispatches without an exposure texture, queries by type
/// (phase count, jitter, memory, other), and descriptions not known.
static EVALUATED: AtomicU64 = AtomicU64::new(0);
static FAILED: AtomicU64 = AtomicU64::new(0);
static RESETS: AtomicU64 = AtomicU64::new(0);
static SKIPPED: AtomicU64 = AtomicU64::new(0);
static NO_EXPOSURE: AtomicU64 = AtomicU64::new(0);
static QUERIES: [AtomicU64; 4] = [const { AtomicU64::new(0) }; 4];
/// The last dispatch's render and output size.
static SIZES: [AtomicU32; 4] = [const { AtomicU32::new(0) }; 4];
/// The jitter passed since the last report: x and y, least and most.
static JITTER: Mutex<Option<[f32; 4]>> = Mutex::new(None);
/// Diagnostics: the pre-exposure passed since the last report, least and
/// most, and how many were not finite.
#[cfg(feature = "diagnostics")]
static PRE_EXPOSURE: Mutex<Option<([f32; 2], u64)>> = Mutex::new(None);

/// Diagnostics: what a dispatch asks, as far as it stays the same from
/// frame to frame: the five resources (colour, depth, motion vectors,
/// exposure, output), the render and output sizes, a reset, and whether
/// the pre-exposure and the frame's time are finite and above 0.
#[cfg(feature = "diagnostics")]
#[derive(Clone, Copy, PartialEq, Eq)]
struct Asked {
    resources: [usize; 5],
    sizes: [u32; 4],
    reset: bool,
    sound: [bool; 2],
}

/// Diagnostics: a line at each dispatch that asks something other than the
/// one before it ([`Asked`]), the first 200: the log then has the frame at
/// which the title changed a resource, asked a reset or passed a value no
/// evaluation can use (a picture that goes black and stays so after a
/// change of scene is one of these, or is not the upscaler's).
#[cfg(feature = "diagnostics")]
fn asked(now: Asked, pre_exposure: f32, frame_ms: f32) {
    static LAST: Mutex<Option<Asked>> = Mutex::new(None);
    static SAID: AtomicU64 = AtomicU64::new(0);
    {
        let mut p = PRE_EXPOSURE.lock().unwrap_or_else(|e| e.into_inner());
        let p = p.get_or_insert(([f32::MAX, f32::MIN], 0));
        if pre_exposure.is_finite() {
            p.0 = [p.0[0].min(pre_exposure), p.0[1].max(pre_exposure)];
        } else {
            p.1 += 1;
        }
    }
    let mut last = LAST.lock().unwrap_or_else(|e| e.into_inner());
    if *last == Some(now) {
        return;
    }
    let first = last.is_none();
    *last = Some(now);
    drop(last);
    if first || SAID.fetch_add(1, Relaxed) >= 200 {
        return;
    }
    let [colour, depth, vectors, exposure, output] = now.resources;
    tracing::debug!(
        frame = crate::frame::current(),
        colour = format_args!("{colour:#x}"),
        depth = format_args!("{depth:#x}"),
        motion_vectors = format_args!("{vectors:#x}"),
        exposure = format_args!("{exposure:#x}"),
        output = format_args!("{output:#x}"),
        render = format_args!("{}x{}", now.sizes[0], now.sizes[1]),
        upscale = format_args!("{}x{}", now.sizes[2], now.sizes[3]),
        reset = now.reset,
        pre_exposure,
        frame_ms,
        "upscaler: a dispatch asks other than the one before it"
    );
}

fn header_type(desc: *const u8) -> u64 {
    // SAFETY: the title passes a description, its type first.
    unsafe { desc.cast::<u64>().read_unaligned() }
}

fn read<T: Copy>(desc: *const u8, offset: usize) -> T {
    // SAFETY: a field of the description the title passed, by the layout
    // of `ffx_upscale.h`.
    unsafe { desc.add(offset).cast::<T>().read_unaligned() }
}

/// `ffxCreateContext(context, description, allocator)`: a context for the
/// upscaler taken ([`upscaler_of`]), fixed for its life; with the title's
/// own taken (the title took the FidelityFX path itself), for the default.
/// A context is written whatever the runtime answered: the title does not
/// test the result (`gctx_ffx_fsr_create_context_q`).
pub extern "system" fn create_context(context: *mut *mut c_void, desc: *const u8, _alloc: *const c_void) -> u32 {
    let _api = api!("dlss::create_context"); // C3MAP
    let _zone = larp_tracy::zone!("upscaler: create context");
    if context.is_null() || desc.is_null() {
        return FFX_PARAMETER;
    }
    if header_type(desc) != CREATE_UPSCALE {
        once_unknown("create", header_type(desc));
        return FFX_UNKNOWN_DESCTYPE;
    }
    let upscaler = match upscaler_of(taken()) {
        OWN => [DLSS, FSR].into_iter().find(|&u| ready(u)).unwrap_or(DLSS),
        u => u,
    };
    let (fsr, code) = match upscaler {
        FSR => {
            let (fsr, code) = crate::fsr::create(desc);
            (Some(fsr), code)
        }
        _ => (None, FFX_OK),
    };
    let ctx = Context {
        flags: read(desc, 0x10),
        max_render: [read(desc, 0x14), read(desc, 0x18)],
        max_upscale: [read(desc, 0x1C), read(desc, 0x20)],
        feature: Mutex::new(None),
        refused: Mutex::new(None),
        fsr,
        rr: (upscaler == DLSS_RR).then(crate::rr::Context::new),
    };
    tracing::info!(
        upscaler = name(upscaler),
        flags = format_args!("{:#x}", ctx.flags),
        hdr = ctx.flags & FFX_HDR != 0,
        depth_inverted = ctx.flags & FFX_DEPTH_INVERTED != 0,
        auto_exposure = ctx.flags & FFX_AUTO_EXPOSURE != 0,
        max_render = format_args!("{}x{}", ctx.max_render[0], ctx.max_render[1]),
        max_upscale = format_args!("{}x{}", ctx.max_upscale[0], ctx.max_upscale[1]),
        "upscaler: the title made its FidelityFX context"
    );
    // C3OPEN: XeSS frame generation's swap chain is made for these, behind the loading picture.
    crate::dlssfg::inputs_named(
        ctx.flags & FFX_DEPTH_INVERTED != 0,
        ctx.flags & FFX_MV_JITTERED != 0,
        ctx.flags & FFX_DISPLAY_RESOLUTION_MV != 0,
    );
    // SAFETY: the title's slot for the context.
    unsafe { context.write(Box::into_raw(Box::new(ctx)).cast()) };
    code
}

/// `ffxDestroyContext(context, allocator)`.
pub extern "system" fn destroy_context(context: *mut *mut c_void, _alloc: *const c_void) -> u32 {
    let _api = api!("dlss::destroy_context"); // C3MAP
    if context.is_null() {
        return FFX_PARAMETER;
    }
    // SAFETY: the title's slot, holding what `create_context` wrote.
    let ctx = unsafe { context.read() };
    if ctx.is_null() {
        return FFX_PARAMETER;
    }
    // SAFETY: made by `create_context`; the title destroys it once.
    drop(unsafe { Box::from_raw(ctx.cast::<Context>()) });
    // SAFETY: the title's slot.
    unsafe { context.write(std::ptr::null_mut()) };
    tracing::debug!("upscaler: the title destroyed its FidelityFX context");
    FFX_OK
}

/// FSR's Halton number (`ffx_fsr3upscaler.cpp` `halton`).
fn halton(index: i32, base: i32) -> f32 {
    let (mut f, mut result) = (1.0f32, 0.0f32);
    let mut current = index;
    while current > 0 {
        f /= base as f32;
        result += f * (current % base) as f32;
        current = (current as f32 / base as f32).floor() as i32;
    }
    result
}

/// `ffxQuery(context, description)`: on an FSR context the runtime's
/// answer ([`crate::fsr::query`]), else answered here.
pub extern "system" fn query(context: *mut *mut c_void, desc: *mut u8) -> u32 {
    let _api = api!("dlss::query"); // C3MAP
    if desc.is_null() {
        return FFX_PARAMETER;
    }
    // SAFETY: the title's slot, holding what `create_context` wrote.
    let ctx = if context.is_null() { std::ptr::null_mut() } else { unsafe { context.read() } };
    if !ctx.is_null() {
        // SAFETY: made by `create_context`, alive until the title destroys
        // it.
        let ctx = unsafe { &*ctx.cast::<Context>() };
        if let Some(fsr) = &ctx.fsr
            && let Some(code) = crate::fsr::query(fsr, desc)
        {
            let i = match header_type(desc) {
                QUERY_PHASE_COUNT => 0,
                QUERY_JITTER_OFFSET => 1,
                _ => 2,
            };
            QUERIES[i].fetch_add(1, Relaxed);
            return code;
        }
    }
    let desc = desc.cast_const();
    match header_type(desc) {
        QUERY_PHASE_COUNT => {
            QUERIES[0].fetch_add(1, Relaxed);
            let render: u32 = read(desc, 0x10);
            let display: u32 = read(desc, 0x14);
            let out: *mut i32 = read(desc, 0x18);
            if render == 0 || out.is_null() {
                return FFX_PARAMETER;
            }
            // As FSR: 8 times the ratio of pixel areas.
            let count = (8.0f32 * (display as f32 / render as f32).powf(2.0)) as i32;
            // C3RR: more under Ray Reconstruction.
            let count = if reconstructs() { count.max(crate::rr::LEAST_PHASES) } else { count };
            // SAFETY: the title's out pointer.
            unsafe { out.write(count) };
            FFX_OK
        }
        QUERY_JITTER_OFFSET => {
            QUERIES[1].fetch_add(1, Relaxed);
            let index: i32 = read(desc, 0x10);
            let count: i32 = read(desc, 0x14);
            let (x, y): (*mut f32, *mut f32) = (read(desc, 0x18), read(desc, 0x20));
            if count <= 0 || x.is_null() || y.is_null() {
                return FFX_PARAMETER;
            }
            let i = crate::jitter::taken(index, count) + 1; // C3LIGHT
            // SAFETY: the title's out pointers.
            unsafe {
                x.write(halton(i, 2) - 0.5);
                y.write(halton(i, 3) - 0.5);
            }
            FFX_OK
        }
        QUERY_GPU_MEMORY => {
            QUERIES[2].fetch_add(1, Relaxed);
            let out: *mut u64 = read(desc, 0x10);
            if out.is_null() {
                return FFX_PARAMETER;
            }
            // SAFETY: `FfxApiEffectMemoryUsage`: total, aliasable.
            unsafe {
                out.write_unaligned(0);
                out.add(1).write_unaligned(0);
            }
            FFX_OK
        }
        other => {
            QUERIES[3].fetch_add(1, Relaxed);
            once_unknown("query", other);
            FFX_UNKNOWN_DESCTYPE
        }
    }
}

fn once_unknown(call: &str, kind: u64) {
    static SAID: AtomicBool = AtomicBool::new(false);
    if !SAID.swap(true, Relaxed) {
        tracing::warn!(call, kind = format_args!("{kind:#x}"), "DLSS: a FidelityFX description of a kind not answered (said once)");
    }
}

fn once_failed(what: &str, result: u32) {
    FAILED.fetch_add(1, Relaxed);
    static SAID: AtomicBool = AtomicBool::new(false);
    if !SAID.swap(true, Relaxed) {
        tracing::error!(
            what,
            result = format_args!("{result:#x}"),
            "DLSS: a call failed; the title's upscaled picture is not written (said once; counted)"
        );
    }
}

/// The perf-quality value for a render-to-output ratio. A size on the
/// title's grid ([`GRID`]) lies a little to either side of its mode's
/// ratio.
pub(crate) fn perf_quality(ratio: f32) -> i32 {
    match ratio {
        r if r >= 0.98 => 5,  // DLAA
        r if r >= 0.65 => 2,  // MaxQuality (0.667)
        r if r >= 0.57 => 1,  // Balanced (0.58)
        r if r >= 0.49 => 0,  // MaxPerf (0.5)
        _ => 3,               // UltraPerformance (0.333)
    }
}

/// A perf-quality value's mode, for the log.
pub(crate) fn mode_name(quality: i32) -> &'static str {
    match quality {
        0 => "Performance",
        1 => "Balanced",
        2 => "Quality",
        3 => "Ultra Performance",
        5 => "DLAA",
        _ => "other",
    }
}

/// The create flags of a feature for a context made with FidelityFX's `flags`.
pub(crate) fn create_flags(ffx: u32, auto_exposure: bool) -> i32 {
    let mut flags = 0;
    if ffx & FFX_HDR != 0 {
        flags |= DLSS_IS_HDR;
    }
    if ffx & FFX_DISPLAY_RESOLUTION_MV == 0 {
        flags |= DLSS_MV_LOW_RES;
    }
    if ffx & FFX_MV_JITTERED != 0 {
        flags |= DLSS_MV_JITTERED;
    }
    if ffx & FFX_DEPTH_INVERTED != 0 {
        flags |= DLSS_DEPTH_INVERTED;
    }
    if auto_exposure {
        flags |= DLSS_AUTO_EXPOSURE;
    }
    flags
}

/// Makes a feature on `list` for a render size up to `render` and an output
/// of `output`.
fn make_feature(
    ngx: &Ngx,
    ctx: &Context,
    list: *mut c_void,
    render: [u32; 2],
    output: [u32; 2],
    auto_exposure: bool,
) -> Option<Feature> {
    let _zone = larp_tracy::zone!("upscaler: make the feature");
    let mut params = std::ptr::null_mut();
    // SAFETY: the export; it writes the map's pointer.
    let result = unsafe { (ngx.allocate)(&mut params) };
    if !succeeded(result) || params.is_null() {
        once_failed("allocating a parameter map", result);
        return None;
    }
    let map = Map { params, layout: ngx.layout };
    let quality = perf_quality(render[0] as f32 / output[0].max(1) as f32);
    let flags = create_flags(ctx.flags, auto_exposure);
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
    let model = asked_model(ngx);
    for (hint, preset) in PRESETS {
        map.set_u32(hint, model.unwrap_or(preset));
    }
    let mut handle = std::ptr::null_mut();
    // (What the feature takes of the card is in no pool of the account:
    // the system's figures around its making say it.)
    let memory = |when| {
        if let Some(host) = crate::host::host() {
            host.log_video_memory(when);
        }
    };
    memory("right before the DLSS feature is made");
    // SAFETY: an open host list, a map of the core's and its out pointer.
    let result = unsafe { (ngx.create)(list, NGX_FEATURE_SUPER_SAMPLING, params, &mut handle) };
    memory("right after the DLSS feature is made");
    if !succeeded(result) || handle.is_null() {
        // SAFETY: a map from `allocate`.
        unsafe { (ngx.destroy)(params) };
        once_failed("creating the feature", result);
        return None;
    }
    CREATED.fetch_add(1, Relaxed);
    tracing::info!(
        render = format_args!("{}x{}", render[0], render[1]),
        output = format_args!("{}x{}", output[0], output[1]),
        perf_quality = quality,
        mode = mode_name(quality),
        preset = preset_name(preset_of(quality, model)),
        flags = format_args!("{flags:#x}"),
        "DLSS: feature made"
    );
    Some(Feature { handle: handle as usize, params: params as usize, render, output, auto_exposure, asked_model: model })
}

/// What one evaluation takes: host resources and the dispatch's values.
pub(crate) struct Frame {
    pub(crate) color: *mut c_void,
    pub(crate) depth: *mut c_void,
    pub(crate) vectors: *mut c_void,
    pub(crate) exposure: Option<*mut c_void>,
    pub(crate) out: *mut c_void,
    pub(crate) jitter: [f32; 2],
    /// What turns the motion vectors into pixels of the render size.
    pub(crate) scale: [f32; 2],
    pub(crate) render: [u32; 2],
    pub(crate) pre_exposure: f32,
    pub(crate) frame_ms: f32,
    pub(crate) reset: bool,
}

/// Evaluates `feature` on `frame` into `list`. NGX's result.
///
/// # Safety
/// `list` is an open host list and the frame's resources are live host
/// textures, the output in the unordered access layout, the rest readable.
unsafe fn evaluate(ngx: &Ngx, list: *mut c_void, feature: &Feature, frame: &Frame) -> u32 {
    let map = Map { params: feature.params as *mut Params, layout: ngx.layout };
    let _held = lock();
    set_frame(&map, frame);
    // SAFETY: the caller's; a live feature and its map.
    unsafe { (ngx.evaluate)(list, feature.handle as *const c_void, map.params, std::ptr::null()) }
}

/// Names `frame` in a feature's parameter map (NGX's lock is held).
pub(crate) fn set_frame(map: &Map, frame: &Frame) {
    let or_one = |v: f32| if v == 0.0 { 1.0 } else { v };
    map.set_resource(c"Color", frame.color);
    map.set_resource(c"Output", frame.out);
    map.set_resource(c"Depth", frame.depth);
    map.set_resource(c"MotionVectors", frame.vectors);
    map.set_resource(c"ExposureTexture", frame.exposure.unwrap_or(std::ptr::null_mut()));
    map.set_f32(c"Jitter.Offset.X", frame.jitter[0]);
    map.set_f32(c"Jitter.Offset.Y", frame.jitter[1]);
    map.set_f32(c"MV.Scale.X", or_one(frame.scale[0]));
    map.set_f32(c"MV.Scale.Y", or_one(frame.scale[1]));
    map.set_i32(c"Reset", i32::from(frame.reset));
    map.set_f32(c"Sharpness", 0.0);
    map.set_u32(c"DLSS.Render.Subrect.Dimensions.Width", frame.render[0]);
    map.set_u32(c"DLSS.Render.Subrect.Dimensions.Height", frame.render[1]);
    map.set_f32(c"DLSS.Pre.Exposure", or_one(frame.pre_exposure));
    map.set_f32(c"DLSS.Exposure.Scale", 1.0);
    map.set_f32(c"FrameTimeDeltaInMsec", frame.frame_ms);
}

/// A title resource's host copy, made readable as a draw's shader view is
/// (`draw.rs` `readable`): the title hands its upscaler inputs in a layout
/// shaders read them in.
fn input(list: &crate::host::HostList, resource: This) -> Option<*mut c_void> {
    input_resource(list, resource).map(ID3D12Resource::as_raw)
}

/// As [`input`], the host copy itself (for [`crate::fsr`]).
pub(crate) fn input_resource<'a>(list: &crate::host::HostList, resource: This) -> Option<&'a ID3D12Resource> {
    const NON_PIXEL_SHADER_RESOURCE: u32 = 0x40;
    if resource.is_null() {
        return None;
    }
    let aliased = crate::resource::alias_of(resource).is_some_and(|source| crate::texture::alias(list, resource, source));
    #[cfg(feature = "diagnostics")]
    if !aliased
        && let Some(t) = crate::resource::host_resource(resource)
        && crate::texture::title_written(t)
    {
        crate::texture::used(resource);
    }
    #[cfg(not(feature = "diagnostics"))]
    let _ = aliased;
    crate::list::uses(list, resource, NON_PIXEL_SHADER_RESOURCE);
    crate::resource::host_resource(resource)
}

/// The output's host copy: the title hands its upscaler an output in the
/// unordered access layout.
fn output(list: &crate::host::HostList, resource: This) -> Option<*mut c_void> {
    output_resource(list, resource).map(ID3D12Resource::as_raw)
}

/// As [`output`], the host copy itself (for [`crate::fsr`]).
pub(crate) fn output_resource<'a>(list: &crate::host::HostList, resource: This) -> Option<&'a ID3D12Resource> {
    const UNORDERED_ACCESS: u32 = 0x8;
    if resource.is_null() {
        return None;
    }
    crate::list::uses(list, resource, UNORDERED_ACCESS);
    crate::resource::host_resource(resource)
}

/// DLSS Super Resolution of `frame` to `upscale`, evaluated on `list` with the context's feature.
/// NGX's result; none if there is no feature for it.
fn super_resolution(
    ngx: &Ngx,
    ctx: &Context,
    list: &crate::host::HostList,
    state: &mut crate::draw::State,
    frame: &Frame,
    upscale: [u32; 2],
) -> Option<u32> {
    let render = frame.render;
    let raw = list.list.as_raw();
    let wanted_render = [ctx.max_render[0].max(render[0]), ctx.max_render[1].max(render[1])];
    // The feature for these sizes, made on this list if it is not yet.
    // NGX's creation records into the list (`make_feature`), failed or
    // not: the list's state is NGX's from then on.
    let mut made_here = false;
    let (feature, old) = {
        let mut slot = ctx.feature.lock().unwrap_or_else(|e| e.into_inner());
        // With no exposure texture the feature finds the exposure.
        let auto_exposure = ctx.flags & FFX_AUTO_EXPOSURE != 0 || frame.exposure.is_none();
        let fits = slot.as_ref().is_some_and(|f| {
            f.output == upscale
                && render[0] <= f.render[0]
                && render[1] <= f.render[1]
                && (f.auto_exposure || !auto_exposure)
                && f.asked_model == asked_model(ngx)
        });
        let asked = (wanted_render, upscale, auto_exposure);
        let mut refused = ctx.refused.lock().unwrap_or_else(|e| e.into_inner());
        if fits {
            (slot.clone(), None)
        } else if *refused == Some(asked) {
            (None, slot.take())
        } else {
            made_here = true;
            let made = {
                let _held = lock();
                make_feature(ngx, ctx, raw, wanted_render, upscale, auto_exposure)
            };
            *refused = made.is_none().then_some(asked);
            let feature = made.map(Arc::new);
            let old = std::mem::replace(&mut *slot, feature.clone());
            (feature, old)
        }
    };
    // The context's share of a feature replaced goes outside the lock.
    drop(old);
    let Some(feature) = feature else {
        if made_here {
            // A failed creation may have set heaps, a root signature or
            // a pipeline of NGX's: the title's next draw sets its own.
            state.after_foreign(list);
        }
        return None;
    };
    crate::cardzones::own(list, "layer: DLSS Super Resolution");
    // SAFETY: an open host list, host resources alive with the title's.
    let result = unsafe { evaluate(ngx, raw, &feature, frame) };
    // NGX left the list in a state of its own.
    state.after_foreign(list);
    // The list's run needs the feature: released only after it.
    list.hold(Box::new(feature));
    Some(result)
}

/// `ffxDispatch(context, description)`: on an FSR context the runtime's
/// dispatch ([`crate::fsr::dispatch`]), else DLSS evaluated where the
/// title's list stands.
pub extern "system" fn dispatch(context: *mut *mut c_void, desc: *const u8) -> u32 {
    let _api = api!("dlss::dispatch"); // C3MAP
    let _zone = larp_tracy::zone!("upscaler: evaluate");
    if context.is_null() || desc.is_null() {
        return FFX_PARAMETER;
    }
    if header_type(desc) != DISPATCH_UPSCALE {
        once_unknown("dispatch", header_type(desc));
        return FFX_UNKNOWN_DESCTYPE;
    }
    // SAFETY: the title's slot, holding what `create_context` wrote.
    let ctx = unsafe { context.read() };
    if ctx.is_null() {
        return FFX_PARAMETER;
    }
    // SAFETY: made by `create_context`, alive until the title destroys it.
    let ctx = unsafe { &*ctx.cast::<Context>() };
    let title_list = read::<usize>(desc, 0x10) as This;
    // `FfxApiResource`: the resource first, 0x30 bytes each.
    let resource = |offset: usize| read::<usize>(desc, offset) as This;
    let (color, depth, vectors, exposure, out) =
        (resource(0x18), resource(0x48), resource(0x78), resource(0xA8), resource(0x138));
    let mut jitter: [f32; 2] = [read(desc, 0x168), read(desc, 0x16C)];
    if ctx.fsr.is_none() && NGX.get().is_some_and(|ngx| ngx.negate_jitter) {
        jitter = [-jitter[0], -jitter[1]];
    }
    let scale: [f32; 2] = [read(desc, 0x170), read(desc, 0x174)];
    let render: [u32; 2] = [read(desc, 0x178), read(desc, 0x17C)];
    let upscale: [u32; 2] = [read(desc, 0x180), read(desc, 0x184)];
    let frame_ms: f32 = read(desc, 0x190);
    let pre_exposure: f32 = read(desc, 0x194);
    let reset = read::<u8>(desc, 0x198) != 0;
    let dispatch_flags: u32 = read(desc, 0x1AC);
    if dispatch_flags != 0 && ctx.fsr.is_none() {
        static SAID: AtomicBool = AtomicBool::new(false);
        if !SAID.swap(true, Relaxed) {
            tracing::warn!(flags = format_args!("{dispatch_flags:#x}"), "DLSS: a dispatch has FidelityFX flags DLSS has no input for (said once)");
        }
    }
    for (i, v) in render.iter().chain(&upscale).enumerate() {
        SIZES[i].store(*v, Relaxed);
    }
    {
        let mut j = JITTER.lock().unwrap_or_else(|e| e.into_inner());
        let j = j.get_or_insert([f32::MAX, f32::MIN, f32::MAX, f32::MIN]);
        *j = [j[0].min(jitter[0]), j[1].max(jitter[0]), j[2].min(jitter[1]), j[3].max(jitter[1])];
    }
    {
        static SAID: AtomicBool = AtomicBool::new(false);
        if !SAID.swap(true, Relaxed) {
            tracing::debug!(
                render = format_args!("{}x{}", render[0], render[1]),
                upscale = format_args!("{}x{}", upscale[0], upscale[1]),
                jitter = format_args!("{} {}", jitter[0], jitter[1]),
                motion_scale = format_args!("{} {}", scale[0], scale[1]),
                frame_ms,
                pre_exposure,
                reset,
                exposure_given = !exposure.is_null(),
                upscaler = if ctx.fsr.is_some() { "FSR" } else { "DLSS" },
                "upscaler: the title's first upscaler dispatch"
            );
        }
    }
    #[cfg(feature = "diagnostics")]
    asked(
        Asked {
            resources: [color, depth, vectors, exposure, out].map(|r| r as usize),
            sizes: [render[0], render[1], upscale[0], upscale[1]],
            reset,
            sound: [pre_exposure.is_finite() && pre_exposure > 0.0, frame_ms.is_finite() && frame_ms > 0.0],
        },
        pre_exposure,
        frame_ms,
    );
    if let Some(fsr) = &ctx.fsr {
        return crate::fsr::dispatch(fsr, ctx.flags, desc, title_list);
    }
    let Some(ngx) = NGX.get() else { return FFX_ERROR };
    let mut code = FFX_ERROR;
    let mut ran = false;
    let (title_depth, title_vectors) = (depth, vectors);
    crate::list::with_state(title_list, |list, state| {
        ran = true;
        let found = (input(list, color), input_resource(list, depth), input(list, vectors), output(list, out));
        let (Some(color), Some(depth_texture), Some(vectors), Some(out)) = found else {
            SKIPPED.fetch_add(1, Relaxed);
            static SAID: AtomicBool = AtomicBool::new(false);
            if !SAID.swap(true, Relaxed) {
                tracing::warn!(
                    colour = found.0.is_some(),
                    depth = found.1.is_some(),
                    motion_vectors = found.2.is_some(),
                    output = found.3.is_some(),
                    "DLSS: a dispatch recorded nothing; a resource the title named has no host copy (false), and the \
                     output keeps what it had (said once; counted)"
                );
            }
            return;
        };
        let exposure = input(list, exposure);
        if exposure.is_none() {
            NO_EXPOSURE.fetch_add(1, Relaxed);
        }
        let depth = depth_texture.as_raw();
        let mut frame = Frame { color, depth, vectors, exposure, out, jitter, scale, render, pre_exposure, frame_ms, reset };
        // C3RR: Ray Reconstruction's, or Super Resolution's where it does not run.
        let reconstructed = ctx.rr.as_ref().is_some_and(|rr| {
            let asked = crate::rr::Asked {
                frame: &frame,
                output: upscale,
                vectors: title_vectors as usize,
                depth: title_depth as usize,
                planes: [read(desc, 0x19C), read(desc, 0x1A0)],
                fov: read(desc, 0x1A4),
                depth_inverted: ctx.flags & FFX_DEPTH_INVERTED != 0,
                flags: create_flags(ctx.flags, false),
            };
            // SAFETY: an open host list, host resources alive with the title's.
            unsafe { crate::rr::run(ngx, rr, list, state, &asked, depth_texture) }
        });
        let result = if reconstructed {
            NGX_SUCCESS
        } else {
            frame.reset |= ctx.rr.as_ref().is_some_and(crate::rr::Context::taken_over);
            match super_resolution(ngx, ctx, list, state, &frame, upscale) {
                Some(result) => result,
                None => return,
            }
        };
        if succeeded(result) {
            EVALUATED.fetch_add(1, Relaxed);
            RESETS.fetch_add(u64::from(reset), Relaxed);
            #[cfg(feature = "monitors")] // C3GLIDE: beside `larp-hle` `camcuts.rs`, which says why.
            if reset {
                tracing::info!("upscaler: history {} restarted by the title, dispatch {}", RESETS.load(Relaxed), EVALUATED.load(Relaxed));
            }
            code = FFX_OK;
            // C3DLSS5: DLSS 5, behind the title's tone mapping, takes these.
            crate::dlss5::given(
                list,
                &crate::dlss5::Taken {
                    depth,
                    vectors,
                    inputs: if ctx.flags & FFX_DISPLAY_RESOLUTION_MV != 0 { upscale } else { render },
                    output: upscale,
                    vectors_scale: [
                        if scale[0] == 0.0 { 1.0 } else { scale[0] },
                        if scale[1] == 0.0 { 1.0 } else { scale[1] },
                    ],
                    reset,
                    depth_inverted: ctx.flags & FFX_DEPTH_INVERTED != 0,
                },
            );
            crate::sharpen::record(list, state, out, ctx.flags & FFX_HDR != 0);
            // The frame's depth, motion vectors and camera, for the frame
            // generated at its present.
            crate::dlssfg::dispatched(
                list,
                title_list,
                &crate::dlssfg::Dispatched {
                    depth: title_depth,
                    vectors: title_vectors,
                    render,
                    upscale,
                    vectors_scale: scale,
                    jitter,
                    reset,
                    planes: [read(desc, 0x19C), read(desc, 0x1A0)],
                    fov: read(desc, 0x1A4),
                    depth_inverted: ctx.flags & FFX_DEPTH_INVERTED != 0,
                    vectors_jittered: ctx.flags & FFX_MV_JITTERED != 0,
                    vectors_at_output: ctx.flags & FFX_DISPLAY_RESOLUTION_MV != 0,
                },
            );
        } else {
            once_failed("evaluating", result);
        }
    });
    if !ran {
        SKIPPED.fetch_add(1, Relaxed);
        static SAID: AtomicBool = AtomicBool::new(false);
        if !SAID.swap(true, Relaxed) {
            tracing::warn!(
                list = format_args!("{:#x}", title_list as usize),
                "DLSS: a dispatch recorded nothing; the list the title named has no host list, and the output keeps \
                 what it had (said once; counted)"
            );
        }
    }
    code
}

// SAFETY: two integers that name NGX objects; they are used under `LOCK`.
unsafe impl Send for Feature {}
// SAFETY: as above.
unsafe impl Sync for Feature {}

/// The report's line (diagnostics builds): what was counted since the last.
#[cfg(feature = "diagnostics")]
pub(crate) fn report(frames: f64) {
    if NGX.get().is_none() && !crate::fsr::ready() {
        return;
    }
    let per = |v: &AtomicU64| v.swap(0, Relaxed) as f64 / frames;
    let jitter = JITTER.lock().unwrap_or_else(|e| e.into_inner()).take();
    let jitter = jitter.map_or("none".to_owned(), |j| format!("x {:.3}..{:.3}, y {:.3}..{:.3}", j[0], j[1], j[2], j[3]));
    let s: Vec<u32> = SIZES.iter().map(|v| v.load(Relaxed)).collect();
    let pre = PRE_EXPOSURE.lock().unwrap_or_else(|e| e.into_inner()).take();
    let pre = pre.map_or("none".to_owned(), |(p, bad)| format!("{}..{}, {bad} not finite", p[0], p[1]));
    let fsr = crate::fsr::report(frames);
    tracing::debug!(
        "  upscaler (LARP_UPSCALER) per frame: DLSS {:.2} evaluated, {:.2} failed, {:.2} resets, {:.2} dispatches \
         with nothing recorded (no host list or resource), {:.2} without an exposure texture; {fsr}; queries {:.2} \
         phase counts, {:.2} jitters, {:.2} memory, {:.2} other; jitter passed {jitter}; pre-exposure passed {pre}; \
         last render {}x{}, output {}x{}; since the start {} DLSS features made, {} released, {} mode picks answered \
         with FidelityFX",
        per(&EVALUATED),
        per(&FAILED),
        per(&RESETS),
        per(&SKIPPED),
        per(&NO_EXPOSURE),
        per(&QUERIES[0]),
        per(&QUERIES[1]),
        per(&QUERIES[2]),
        per(&QUERIES[3]),
        s[0],
        s[1],
        s[2],
        s[3],
        CREATED.load(Relaxed),
        RELEASED.load(Relaxed),
        FORCED.load(Relaxed),
    );
}

#[cfg(test)]
mod tensorbench; // C3DLAA

#[cfg(test)]
mod tests {
    use super::*;

    /// C3DLAA: a render at the output's size is named after the upscaler that has it, and F3 says DLAA plainly.
    #[test]
    fn a_native_render_is_called_by_its_name() {
        assert_eq!([DLSS, DLSS_RR, FSR, OWN].map(native_name_of), ["native (DLAA)", "native (DLAA)", "native (FSR Native AA)", "native"]);
        let mode = |render: i32, output: i32| mode_name(perf_quality(render as f32 / output as f32));
        assert_eq!(stats_text("DLSS", mode(3440, 3440), [3440, 1440, 3440]), "DLAA");
        assert_eq!(stats_text("DLSS", mode(2288, 3440), [2288, 960, 3440]), "DLSS Quality · from 2288 × 960");
        // (4296x1800 is past the title's 4096 pixels a side: upscaled.)
        assert_eq!(stats_text("DLSS", mode(4096, 4296), [4096, 1712, 4296]), "DLSS Quality · from 4096 × 1712");
        assert_eq!(stats_text("FSR", "Native AA", [3440, 1440, 3440]), "FSR Native AA");
    }

    /// The render's size where none is asked for goes by the card's memory (this PC's card is asked for it too).
    #[test]
    fn the_render_is_larger_on_a_large_card() {
        assert_eq!([8u64, 12, 16, 20, 24, 32].map(|gb| scale_on(gb << 30, DLSS)), [0.5, 0.5, 0.5, 2.0 / 3.0, 2.0 / 3.0, 2.0 / 3.0]);
        assert_eq!([16u64, 24].map(|gb| scale_on(gb << 30, FSR)), [0.5, 1.0]);
        assert_eq!(scale_on(0, DLSS), 0.5);
        assert_eq!([12u64, 24].map(|gb| scale_on(gb << 30, DLSS_RR)), [0.5, 2.0 / 3.0]);
        let card = card_memory();
        println!("bytes: the card's memory {:.1} GB, the default render {}", card as f64 / (1u64 << 30) as f64, default_scale());
        assert!(card > 0);
        assert_eq!(default_scale(), scale_on(card, asked_upscaler()));
    }

    /// C3BV: what names no size or no model is left out.
    #[test]
    fn bench_passes_take_a_size_and_a_model_in_turn() {
        assert_eq!(turns_of("1:K, 0.667:l;0.5:M"), [(1.0, 11), (0.667, 12), (0.5, 13)]);
        assert_eq!(turns_of("quality:K,0.5,0.1:K,2:K,0.5:Z,0.5:13"), []);
        assert!(turns_of("").is_empty());
    }

    /// Each mode has its model; one asked for wins.
    #[test]
    fn each_mode_has_its_own_model() {
        for (ratio, mode, preset) in [
            (1.0, "DLAA", PRESET_M),
            (4288.0 / 4296.0, "DLAA", PRESET_M),
            (2576.0 / 3440.0, "Quality", PRESET_M),
            (2.0 / 3.0, "Quality", PRESET_M),
            (0.58, "Balanced", PRESET_M),
            (0.5, "Performance", PRESET_M),
            (1.0 / 3.0, "Ultra Performance", PRESET_L),
        ] {
            let quality = perf_quality(ratio);
            assert_eq!((mode_name(quality), preset_of(quality, None)), (mode, preset), "{ratio}");
            assert_eq!(preset_of(quality, Some(10)), 10);
            let hint = format!("DLSS.Hint.Render.Preset.{}", mode.replace("Ultra Performance", "UltraPerformance"));
            let set = PRESETS.iter().find(|(name, _)| name.to_str() == Ok(&hint)).expect("the mode's parameter");
            assert_eq!(set.1, preset, "{hint}");
        }
    }

    /// C3NORT fg: frame generation asked for with the title's own upscaler brings the layer's
    /// default (its inputs come from the layer's answer); an upscaler asked by name stays, and
    /// nothing changes without frame generation or with neither ready.
    #[test]
    fn frame_generation_brings_the_layers_upscaler() {
        let both = |_: u32| true;
        let fsr_only = |u: u32| u != DLSS;
        let neither = |u: u32| u == OWN;
        assert_eq!(upscaler_for(OWN, both, true), DLSS);
        assert_eq!(upscaler_for(OWN, both, false), OWN);
        assert_eq!(upscaler_for(OWN, fsr_only, true), FSR);
        assert_eq!(upscaler_for(OWN, neither, true), OWN);
        assert_eq!(upscaler_for(FSR, both, true), FSR);
        assert_eq!(upscaler_for(DLSS, fsr_only, true), FSR);
        assert_eq!(upscaler_for(DLSS, fsr_only, false), OWN);
        assert_eq!(upscaler_for(DEFAULT, both, false), DLSS);
        assert_eq!(upscaler_for(DEFAULT, neither, true), OWN);
    }

    /// C3RR: Ray Reconstruction is only what is asked by name; where it is not there, DLSS
    /// answers, and with neither the title's own (or, for frame generation, FSR).
    #[test]
    fn ray_reconstruction_falls_back_to_dlss() {
        let all = |_: u32| true;
        let no_rr = |u: u32| u != DLSS_RR;
        let amd = |u: u32| matches!(u, OWN | FSR);
        assert_eq!(upscaler_for(DEFAULT, all, true), DLSS);
        assert_eq!(upscaler_for(DLSS_RR, all, false), DLSS_RR);
        assert_eq!(upscaler_for(DLSS_RR, no_rr, false), DLSS);
        assert_eq!(upscaler_for(DLSS_RR, amd, false), OWN);
        assert_eq!(upscaler_for(DLSS_RR, amd, true), FSR);
    }

    /// C3NORT fg: with the settings at the title's own, frame generation switched on asks
    /// the title's frame reset, which takes DLSS at the scale asked; switched off it asks it
    /// again, which gives the title its own back (the settings' choice), at the same scale.
    /// Nothing is asked before the title's first question.
    #[test]
    fn frame_generation_off_gives_the_settings_choice_back() {
        let both = |_: u32| true;
        let scale = (2.0f32 / 3.0).to_bits();
        let asked = |generating: bool| packed(scale, upscaler_for(OWN, both, generating));
        assert!(!reset_wanted(NOT_TAKEN, asked(true)));
        let mut taken = asked(false);
        assert_eq!(upscaler_of(taken), OWN);
        assert!(!reset_wanted(taken, asked(false)));
        // On: the reset is asked for at every frame's begin until it takes DLSS.
        assert!(reset_wanted(taken, asked(true)));
        taken = asked(true);
        assert_eq!((upscaler_of(taken), taken as u32), (DLSS, scale));
        assert!(!reset_wanted(taken, asked(true)));
        // Off again: the title's own, by the same reset.
        assert!(reset_wanted(taken, asked(false)));
        taken = asked(false);
        assert_eq!((upscaler_of(taken), taken as u32), (OWN, scale));
        assert!(!reset_wanted(taken, asked(false)));
    }

    /// The title's size at every shape of output: the scale asked for on its grid, never past
    /// the output or the 256 tiles a side its lists can hold, and in the output's shape.
    #[test]
    fn the_render_size_fits_the_titles_tile_lists() {
        for (output, scale, want) in [
            ((1920, 1080), 1.0, (1920, 1072)),
            ((2560, 1440), 1.0, (2560, 1440)),
            ((3440, 1440), 1.0, (3440, 1440)),
            ((3440, 1440), 0.75, (2576, 1088)),
            ((3840, 2160), 1.0, (3840, 2160)),
            ((4296, 1800), 1.0, (4096, 1712)),
            ((4296, 1800), 0.75, (3216, 1344)),
            ((5120, 1440), 1.0, (4096, 1152)),
            ((5120, 2160), 1.0, (4096, 1728)),
            ((7680, 2160), 2.0 / 3.0, (4096, 1152)),
            ((7680, 4320), 1.0, (4096, 2304)),
            ((7680, 4320), 0.5, (3840, 2160)),
            ((1440, 5120), 1.0, (1152, 4096)),
        ] {
            let (width, height) = output;
            let got = size_for(scale, width, height);
            assert_eq!(got, want, "{output:?} at {scale}");
            assert!(got.0 % GRID == 0 && got.1 % GRID == 0 && got.0.max(got.1) <= MOST_SIDE);
            let (across, down) = (f64::from(got.0) / f64::from(width), f64::from(got.1) / f64::from(height));
            assert!((across / down - 1.0).abs() < 0.012, "{output:?} at {scale}: the shape");
        }
    }

    /// On the card: DLAA's feature is made and evaluated at the sizes the
    /// title renders natively for, those whose rows are no multiple of 16
    /// too (1920x1072 for 1080 rows), and a still picture comes back as it
    /// went in: neither shifted nor dimmed.
    #[test]
    #[ignore = "the card and NVIDIA's runtime: LARP_DLSS_PATH; LARP_STREAMLINE_DIR as in the game; --test-threads 1"]
    fn dlaa_keeps_a_still_picture_on_the_card() {
        use windows::Win32::Graphics::Direct3D12::*;
        use windows::Win32::Graphics::Dxgi::Common::*;
        fn half(v: f32) -> u16 {
            // (The test's values are normal halves above 0.)
            let bits = v.to_bits();
            ((((bits >> 23) as i32 - 112) << 10) as u32 | (bits >> 13 & 0x3FF)) as u16
        }
        fn float(h: u16) -> f32 {
            let (e, m) = (i32::from(h >> 10 & 31), f32::from(h & 0x3FF));
            let v = if e == 0 { m * 2f32.powi(-24) } else { (1.0 + m / 1024.0) * 2f32.powi(e - 15) };
            if h & 0x8000 != 0 { -v } else { v }
        }
        // Smooth bands: what a shift of a pixel or a change of scale moves.
        let colour = |u: f32, v: f32| [0.3 + 0.2 * (u * 60.0).sin(), 0.3 + 0.2 * (v * 40.0).sin(), 0.25 + 0.1 * ((u + v) * 25.0).cos()];
        let host = crate::host::host().expect("a host device");
        let device = &host.device;
        eprintln!("NGX: {:?}; Streamline up: {}", prepare(), crate::streamline::active());
        let ngx = ngx().expect("NGX ready (DLSS available: LARP_DLSS_PATH)");
        // SAFETY: plain object creation; the test's own queue, lists and
        // fence; each list is closed before it runs and waited for.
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
                let began = std::time::Instant::now();
                while fence.GetCompletedValue() < sent {
                    assert!(began.elapsed().as_secs() < 30, "the card did not finish in 30 s");
                    std::thread::sleep(std::time::Duration::from_millis(1));
                }
                device.GetDeviceRemovedReason().expect("the device is there");
                allocator.Reset().expect("the allocator resets");
                list.Reset(&allocator, None).expect("the list resets");
            };
            let texture = |size: [u32; 2], format, state| -> ID3D12Resource {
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
            let buffer = |bytes: u64, kind, state| -> ID3D12Resource {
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
                let heap = D3D12_HEAP_PROPERTIES { Type: kind, ..Default::default() };
                let mut made: Option<ID3D12Resource> = None;
                device.CreateCommittedResource(&heap, D3D12_HEAP_FLAG_NONE, &desc, state, None, &mut made).expect("a buffer");
                made.expect("a buffer")
            };
            let transition = |resource: &ID3D12Resource, before, after| {
                let mut barrier = D3D12_RESOURCE_BARRIER { Type: D3D12_RESOURCE_BARRIER_TYPE_TRANSITION, ..Default::default() };
                barrier.Anonymous.Transition = std::mem::ManuallyDrop::new(D3D12_RESOURCE_TRANSITION_BARRIER {
                    pResource: std::mem::transmute_copy(resource),
                    Subresource: D3D12_RESOURCE_BARRIER_ALL_SUBRESOURCES,
                    StateBefore: before,
                    StateAfter: after,
                });
                list.ResourceBarrier(&[barrier]);
            };
            let pitch = |w: u32| (w * 8).next_multiple_of(256);
            let placed = |buffer: &ID3D12Resource, size: [u32; 2]| D3D12_TEXTURE_COPY_LOCATION {
                pResource: std::mem::transmute_copy(buffer),
                Type: D3D12_TEXTURE_COPY_TYPE_PLACED_FOOTPRINT,
                Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 {
                    PlacedFootprint: D3D12_PLACED_SUBRESOURCE_FOOTPRINT {
                        Offset: 0,
                        Footprint: D3D12_SUBRESOURCE_FOOTPRINT {
                            Format: DXGI_FORMAT_R16G16B16A16_FLOAT,
                            Width: size[0],
                            Height: size[1],
                            Depth: 1,
                            RowPitch: pitch(size[0]),
                        },
                    },
                },
            };
            let whole = |texture: &ID3D12Resource| D3D12_TEXTURE_COPY_LOCATION {
                pResource: std::mem::transmute_copy(texture),
                Type: D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX,
                Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 { SubresourceIndex: 0 },
            };
            for (render, output) in [([3440, 1440], [3440, 1440]), ([1920, 1072], [1920, 1080]), ([4288, 1792], [4296, 1800]), ([4096, 1712], [4296, 1800])] {
                let color = texture(render, DXGI_FORMAT_R16G16B16A16_FLOAT, D3D12_RESOURCE_STATE_COPY_DEST);
                let depth = texture(render, DXGI_FORMAT_R32_FLOAT, D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE);
                let vectors = texture(render, DXGI_FORMAT_R16G16_FLOAT, D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE);
                let out = texture(output, DXGI_FORMAT_R16G16B16A16_FLOAT, D3D12_RESOURCE_STATE_UNORDERED_ACCESS);
                let up = buffer(u64::from(pitch(render[0]) * render[1]), D3D12_HEAP_TYPE_UPLOAD, D3D12_RESOURCE_STATE_GENERIC_READ);
                let mut at = std::ptr::null_mut();
                up.Map(0, None, Some(&mut at)).expect("the upload maps");
                for y in 0..render[1] {
                    let row = std::slice::from_raw_parts_mut(at.cast::<u8>().add((y * pitch(render[0])) as usize).cast::<u16>(), render[0] as usize * 4);
                    for (x, texel) in row.chunks_exact_mut(4).enumerate() {
                        let c = colour((x as f32 + 0.5) / render[0] as f32, (y as f32 + 0.5) / render[1] as f32);
                        texel.copy_from_slice(&[half(c[0]), half(c[1]), half(c[2]), half(1.0)]);
                    }
                }
                up.Unmap(0, None);
                list.CopyTextureRegion(&whole(&color), 0, 0, 0, &placed(&up, render), None);
                transition(&color, D3D12_RESOURCE_STATE_COPY_DEST, D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE);
                // As the title makes it: linear HDR, inverted depth, the
                // exposure the upscaler's to find (0x29).
                let ctx = Context {
                    flags: FFX_HDR | FFX_DEPTH_INVERTED | FFX_AUTO_EXPOSURE,
                    max_render: render,
                    max_upscale: output,
                    feature: Mutex::new(None),
                    refused: Mutex::new(None),
                    fsr: None,
                    rr: None,
                };
                let feature = {
                    let _held = lock();
                    make_feature(ngx, &ctx, list.as_raw(), render, output, true)
                }
                .unwrap_or_else(|| panic!("NGX refused DLAA from {render:?} to {output:?}"));
                submit();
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
                    let result = evaluate(ngx, list.as_raw(), &feature, &frame);
                    assert!(succeeded(result), "DLAA's evaluation failed: {result:#x}");
                    submit();
                }
                let back = buffer(u64::from(pitch(output[0]) * output[1]), D3D12_HEAP_TYPE_READBACK, D3D12_RESOURCE_STATE_COPY_DEST);
                transition(&out, D3D12_RESOURCE_STATE_UNORDERED_ACCESS, D3D12_RESOURCE_STATE_COPY_SOURCE);
                list.CopyTextureRegion(&placed(&back, output), 0, 0, 0, &whole(&out), None);
                submit();
                let mut at = std::ptr::null_mut();
                back.Map(0, None, Some(&mut at)).expect("the read-back maps");
                let (mut sum, mut n) = (0f64, 0u32);
                for y in (8..output[1] - 8).step_by(13) {
                    for x in (8..output[0] - 8).step_by(17) {
                        let texel = at.cast::<u8>().add((y * pitch(output[0]) + x * 8) as usize).cast::<u16>();
                        let want = colour((x as f32 + 0.5) / output[0] as f32, (y as f32 + 0.5) / output[1] as f32);
                        for (i, want) in want.into_iter().enumerate() {
                            let got = float(texel.add(i).read());
                            assert!(got.is_finite(), "a texel that is not finite at {x},{y}");
                            sum += f64::from((got - want).abs());
                        }
                        n += 3;
                    }
                }
                back.Unmap(0, None);
                let off = sum / f64::from(n);
                eprintln!("DLAA {render:?} to {output:?}, preset {}: mean difference {off:.5} of values near 0.3", preset_name(preset_of(5, ngx.preset)));
                assert!(off < 0.006, "the still picture did not come back as it went in: {off}");
            }
        }
    }
}
