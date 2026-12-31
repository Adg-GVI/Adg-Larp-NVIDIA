//! Frame generation between the title's presented frames, by one of three
//! generators: NVIDIA's DLSS frame generation, through NVIDIA Streamline
//! ([`crate::streamline`]), AMD's FSR frame generation ([`crate::fsrfg`]) or
//! Intel's XeSS frame generation ([`crate::xess`], C3XEFG: only where it
//! is named; like Streamline it shows and paces the frames itself, on a swap
//! chain of its own, which the host makes for it). How many frames are generated to each of
//! the title's (none, or one, two or three: 2x to 4x) and by which
//! generator are asked for at any time ([`ask`], [`ask_generator`], from the
//! layer's settings: at the start and from its menu), within what the
//! generator offers ([`offered`]: DLSS up to three, FSR one); off until
//! asked. Unless one is named, DLSS generates where Streamline is loaded
//! and offers it, else FSR where AMD's runtime does. Either generator works
//! with either of the layer's upscalers: both answer the title's upscaler
//! dispatch, which gives frame generation its inputs. Where the settings
//! have the title's own upscaler, which gives none, the layer's (DLSS, else
//! FSR) answers while frame generation is asked for ([`needs_upscaler`],
//! C3NORT fg).
//!
//! The two differ in who shows the frames. With DLSS, Streamline does: the
//! swap chain is its proxy, a frame's camera and inputs are given to it
//! ([`streamline_frame`]) and the title's present, made as it always is,
//! becomes the generated frames and the title's own, each shown at its time
//! by Streamline's pacing. With FSR the layer does: the context is made and
//! driven through AMD's runtime ([`crate::ffx`]), it writes into pictures of
//! ours, and a thread of ours shows them (below). Both need the same three
//! things of each of the title's frames:
//!
//! - its depth and motion vectors, which the title names in its upscaler
//!   dispatch and may write again before its present: [`dispatched`] copies
//!   them, in the title's list where the dispatch stands, into textures of
//!   ours;
//! - its camera, read from the title's viewport record at the same point
//!   (through what `apps/larp` set with [`set_camera_source`]);
//! - its final picture, which is what the title presents: [`present`].
//!
//! The title records a frame's dispatch, submits its lists and presents on
//! different threads, and it records the next frame while this one is still
//! to be presented; so what [`dispatched`] gathers waits by title list until
//! that list is submitted ([`submitted`], on the thread that also presents).
//!
//! With FSR, at a present the frames between the last picture and this one
//! are generated on a list of ours and the first is shown at once; the others
//! and the title's own picture, kept in a texture of ours, are shown at
//! even steps of the title's frame time by a thread of ours ([`pacer`]).
//! The title's present call never waits for any of it.
//!
//! Where the title presents more planes than its picture (`crate::planes`:
//! its interface, of another size), frames are generated from the picture
//! alone, at its own size. The other planes are copied into textures of
//! ours at the present, since the title draws into its own again before
//! the last of the frame's pictures is shown, and every picture shown is
//! drawn over the window with those copies blended over it: the generated
//! ones carry the interface of the frame they lead up to, and no interface
//! goes through the generation.
//!
//! A count asked for is taken at the title's next present ([`switch`]),
//! the one point where nothing of ours is between two of its frames but
//! what still waits to be shown of the last, which every present catches
//! up with:
//!
//! - FSR on: the presenting side ([`Presenting`]) is made there and the
//!   pacer started; inputs gathered before are let go, so the first frame
//!   generated to is one whose dispatch was copied after; the context is
//!   made at the first frame with inputs;
//! - FSR off: what waits of the last frame is caught up with, our lists are
//!   waited for, and the presenting side, the context, our pictures and
//!   input copies are released; the title's presents go the plain way, as
//!   in a run that never had frame generation;
//! - DLSS on, off, or from one count to another: Streamline is given the
//!   new options ([`crate::streamline::dlssg`]); it keeps its resources
//!   while off;
//! - from one generator to the other: the one before goes off first, then
//!   the other comes on as above; the generation starts anew. To XeSS it goes
//!   on until XeSS can take the swap chain ([`goes_on`]).
//!
//! FSR given up after failures ([`give_up`]) goes off at the next
//! present and stays off: a count asked of it later is not taken, and
//! [`offered`] says why. A context AMD's runtime refuses to make is not
//! asked of it again for the same picture, render size and flags; FSR
//! steps aside meanwhile, and DLSS does not take over.

use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering::Relaxed};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, Once, OnceLock};
use std::time::{Duration, Instant};

use windows::Win32::Graphics::Direct3D12::{
    D3D12_COMMAND_LIST_TYPE_DIRECT, D3D12_FENCE_FLAG_NONE, D3D12_HEAP_FLAG_NONE, D3D12_HEAP_PROPERTIES,
    D3D12_HEAP_TYPE_DEFAULT, D3D12_RESOURCE_DESC, D3D12_RESOURCE_DIMENSION_TEXTURE2D,
    D3D12_RESOURCE_FLAG_ALLOW_DEPTH_STENCIL, D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS, D3D12_RESOURCE_FLAG_NONE,
    D3D12_RESOURCE_STATE_COPY_DEST, D3D12_RESOURCE_STATE_COPY_SOURCE, D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE,
    D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE, D3D12_RESOURCE_STATE_PRESENT, D3D12_RESOURCE_STATE_RENDER_TARGET,
    D3D12_RESOURCE_STATE_UNORDERED_ACCESS, D3D12_RESOURCE_STATES, ID3D12CommandAllocator, ID3D12Device, ID3D12Fence,
    ID3D12GraphicsCommandList, ID3D12Resource,
};
use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT, DXGI_SAMPLE_DESC};
use windows::Win32::Graphics::Dxgi::IDXGISwapChain3;
use windows::core::Interface;

use crate::host::{Host, HostList, transition};
use crate::object::This;

/// The most frames generated to one of the title's (a 4x rate).
const MOST_GENERATED: u32 = 3;

/// The state our input copies are in between the lists that use them.
const INPUT_REST: D3D12_RESOURCE_STATES = D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE;

/// The state our pictures (the kept frame and the generated ones) are in
/// between the lists that use them: the two they are shown from, a copy
/// where a picture has the window's size and nothing lies over it, a draw
/// where not.
const PICTURE_REST: D3D12_RESOURCE_STATES =
    D3D12_RESOURCE_STATES(D3D12_RESOURCE_STATE_COPY_SOURCE.0 | D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE.0);

/// The state our copies of the planes over the picture are in between the
/// lists that use them: the one they are drawn from.
const OVER_REST: D3D12_RESOURCE_STATES = D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE;

/// Evaluations that fail in a row before a generator is given up for the
/// run.
const FAILURES_TO_GIVE_UP: u32 = 8;

/// The frames FSR generates to one of the title's: the one between two of
/// them (`frame-interpolation.md`).
const FSR_MOST: u32 = 1;

/// What generates the frames.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Generator {
    /// NVIDIA's, through Streamline ([`crate::streamline`]), which also
    /// shows the frames.
    Dlss,
    /// AMD's, through its FidelityFX runtime ([`crate::fsrfg`]).
    Fsr,
    /// Intel's XeSS-FG ([`crate::xess`]), which also shows the frames.
    Xess,
}

impl Generator {
    const ALL: [Generator; 3] = [Generator::Dlss, Generator::Fsr, Generator::Xess];

    fn index(self) -> usize {
        self as usize
    }

    pub fn name(self) -> &'static str {
        match self {
            Generator::Dlss => "DLSS",
            Generator::Fsr => "FSR",
            Generator::Xess => "XeSS",
        }
    }
}

/// The count last given to [`ask`].
static ASKED: AtomicU32 = AtomicU32::new(0);

/// The generator last given to [`ask_generator`]: 1 DLSS, 2 FSR, 3 XeSS, 0 the
/// default.
static ASKED_GENERATOR: AtomicU32 = AtomicU32::new(0);

/// [`prepare`]'s findings by generator: the most frames it generates to one
/// of the title's, or why it is not there.
static OFFERED: [OnceLock<Result<u32, String>>; 3] = [const { OnceLock::new() }; 3];

/// The versions of FSR frame generation AMD's runtime offers on the card,
/// newest first; and the one it runs for the last context made.
static FSR_VERSIONS: OnceLock<Vec<String>> = OnceLock::new();
static FSR_RUNS: Mutex<Option<String>> = Mutex::new(None);

/// Why a generator was given up for the run, once it was.
static GAVE_UP: [OnceLock<String>; 3] = [const { OnceLock::new() }; 3];

/// Frame generation does without [`prepare`] only where the layer does not
/// answer the title's upscaler.
const NO_UPSCALER: &str =
    "the layer does not answer the title's upscaler, and the frame's depth and motion vectors come from its dispatch";

const NO_CAMERA_HOOK: &str = "no hook for this build (the title's viewport records): no camera";

/// `generator` can generate in this run.
fn can(generator: Generator) -> bool {
    GAVE_UP[generator.index()].get().is_none() && matches!(OFFERED[generator.index()].get(), Some(Ok(_)))
}

/// The most frames `generator` can generate to one of the title's, or why
/// it cannot in this run.
fn offered_by(generator: Generator) -> Result<u32, String> {
    if let Some(why) = GAVE_UP[generator.index()].get() {
        return Err(format!("given up for the rest of the run: {why}"));
    }
    OFFERED[generator.index()]
        .get()
        .cloned()
        .unwrap_or_else(|| Err(NO_UPSCALER.to_owned()))
        .map(|most| most_now(generator, most))
}

/// The most frames DLSS generates to one of the title's as Streamline last
/// said with its frame generation on (0: not said yet). [`prepare`] asks
/// before the swap chain is made, when Streamline may not know.
static DLSS_MOST: AtomicU32 = AtomicU32::new(0);

/// `offered`, what [`prepare`] found for `generator`, or for DLSS what
/// Streamline has said since.
fn most_now(generator: Generator, offered: u32) -> u32 {
    match (generator, DLSS_MOST.load(Relaxed)) {
        (Generator::Dlss, said) if said != 0 => said.min(MOST_GENERATED),
        _ => offered,
    }
}

/// Debugging: `LARP_FRAME_GENERATOR_TURNS=<seconds>:<n>,<n>,..` takes the
/// generators of these numbers ([`ask_generator`]'s; 0: none, the title's
/// frames alone) in turn, each that long, from when the frames are first
/// steady: the change between them, and one against the other, in one run.
fn turn() -> Option<u32> {
    static TURNS: OnceLock<Option<(u64, Vec<u32>)>> = OnceLock::new();
    static BEGAN: OnceLock<Instant> = OnceLock::new();
    let (seconds, of) = TURNS.get_or_init(|| turns(&std::env::var("LARP_FRAME_GENERATOR_TURNS").ok()?)).as_ref()?;
    if BEGAN.get().is_none() && !crate::fgsettle::open() {
        return of.first().copied();
    }
    let gone = BEGAN.get_or_init(Instant::now).elapsed().as_secs();
    Some(of[(gone / seconds) as usize % of.len()])
}

fn turns(text: &str) -> Option<(u64, Vec<u32>)> {
    let (seconds, of) = text.trim().split_once(':')?;
    let of = of.split(',').map(|n| n.trim().parse().ok().filter(|n| (0..=3).contains(n))).collect::<Option<Vec<u32>>>()?;
    Some((seconds.trim().parse().ok().filter(|s| *s > 0)?, of))
}

/// Debugging: `LARP_ONLY_GENERATED=1` shows of every generator only the frames it generates, none of
/// the title's while it generates: what is on the screen is then its work alone (C3HDR5).
pub(crate) fn only_generated() -> bool {
    static ONLY: OnceLock<bool> = OnceLock::new();
    *ONLY.get_or_init(|| std::env::var("LARP_ONLY_GENERATED").is_ok_and(|v| v.trim() == "1"))
}

/// The generator [`ask_generator`] named; unless it named one, DLSS where it
/// can generate, else FSR where it can.
fn chosen() -> Generator {
    named(turn().unwrap_or_else(|| ASKED_GENERATOR.load(Relaxed)))
}

/// The generator of a number ([`ask_generator`]'s; 0: the default).
fn named(which: u32) -> Generator {
    match which {
        1 => Generator::Dlss,
        2 => Generator::Fsr,
        3 => Generator::Xess,
        _ if !can(Generator::Dlss) && can(Generator::Fsr) => Generator::Fsr,
        _ => Generator::Dlss,
    }
}

/// The generator that generates when frames are asked for, and the most
/// frames it can generate to one of the title's (DLSS 1 to 3, FSR 1); or
/// why there is no frame generation in this run (no upscaler of the
/// layer's, no camera hook, no Streamline, no AMD runtime, given up after
/// failures, ...).
pub fn offered() -> Result<(Generator, u32), String> {
    let generator = chosen();
    offered_by(generator).map(|most| (generator, most)).map_err(|why| {
        if ASKED_GENERATOR.load(Relaxed) == 0 {
            let fsr = offered_by(Generator::Fsr).err().unwrap_or_default();
            format!("DLSS: {why}; FSR: {fsr}")
        } else {
            format!("{}: {why}", generator.name())
        }
    })
}

/// C3XEFG: for the settings menu, which offers no more: the generator
/// `which` names (as [`ask_generator`] takes it) and the most frames it
/// generates to one of the title's here, the limit [`wanted`] keeps to.
/// `None` where it is not there or has not said yet.
pub fn most_of(which: Option<u32>) -> Option<(&'static str, u32)> {
    let generator = named(which.unwrap_or(0));
    offered_by(generator).ok().map(|most| (generator.name(), most))
}

/// Asks for `count` frames generated to each of the title's (0: off), from
/// any thread at any time; taken at the title's next present. What will be
/// generated: `count` within what [`offered`] says, 0 where it offers none.
pub fn ask(count: u32) -> u32 {
    ASKED.store(count.min(MOST_GENERATED), Relaxed);
    wanted().1
}

/// Asks for a generator (1 DLSS, 2 FSR, 3 XeSS; `None`: the default, DLSS where it
/// can generate, else FSR), from any thread at any time; taken at the
/// title's next present.
pub fn ask_generator(which: Option<u32>) {
    ASKED_GENERATOR.store(
        match which {
            Some(n @ (1..=3)) => n,
            _ => 0,
        },
        Relaxed,
    );
}

/// For the settings menu: how frame generation stands against what was
/// asked for, and which generator generates; empty while none is asked for.
pub fn status() -> String {
    let asked = asked();
    if asked == 0 {
        return String::new();
    }
    let (generator, most) = match offered() {
        Ok(found) => found,
        Err(why) => return format!("Not there: {why}."),
    };
    // The layer's upscaler, whose dispatch gives the inputs: as the title
    // was last told, without fixing what it is told first. C3NORT fg:
    // it comes on with frame generation (`crate::dlss` `upscaler_for`).
    if !crate::dlss::on() {
        return format!(
            "The layer's upscaler (DLSS, else FSR) comes on with it, as the title's own gives no depth or motion \
             vectors: taken {}.",
            if crate::dlss::live() { "at the title's frame reset" } else { "at the next start" }
        );
    }
    let count = asked.min(most);
    let mut said = if (running(), generated_each()) != (Some(generator), count) {
        format!("{}: taken at the title's next present.", generator.name())
    } else {
        match generator {
            Generator::Dlss => format!("DLSS generates {count} to each frame ({}x); Streamline shows and paces them.", count + 1),
            Generator::Fsr => format!("FSR generates {count} to each frame ({}x), by {}.", count + 1, fsr_version()),
            Generator::Xess => format!(
                "XeSS generates {count} to each frame ({}x), shows and paces them, by {}.",
                count + 1,
                XE_VERSIONS.get().map_or("?", String::as_str)
            ),
        }
    };
    if asked > most {
        said.push_str(&format!(" Its most is {}x.", most + 1));
    }
    // C3DLSS5: held off until the frames are steady.
    if let Some(why) = crate::fgsettle::held_because() {
        said.push_str(&format!(" Held off until the frames are steady (last: {why})."));
    }
    said
}

/// The version of FSR frame generation that runs: the one AMD's runtime
/// named for the last context made, else the newest it offers, which it
/// makes unless told otherwise.
fn fsr_version() -> String {
    held(&FSR_RUNS).clone().unwrap_or_else(|| {
        FSR_VERSIONS.get().and_then(|v| v.first()).map_or_else(|| "?".to_owned(), |v| format!("{v} (offered)"))
    })
}

/// What was asked for.
fn asked() -> u32 {
    ASKED.load(Relaxed)
}

/// C3NORT fg (docs/topics/core3-additions.md "Frame generation waits
/// for steady frames"): frame generation is asked for and its generator can
/// run. Its inputs come from the layer's answer to the title's upscaler
/// dispatch ([`dispatched`]), so the layer answers even where the settings
/// have the title's own (`crate::dlss` `upscaler_for`); the title's own
/// (TAA2) gives none (c3nort65play: `upscaler=off`, asked at 394 s, never
/// steady). Reads only what [`wanted`] does, none of `crate::dlss`.
pub(crate) fn needs_upscaler() -> bool {
    wanted().1 != 0
}

/// The generator asked for, and the count asked for within what it offers.
fn wanted() -> (Generator, u32) {
    let generator = chosen();
    match OFFERED[generator.index()].get() {
        Some(Ok(most)) if can(generator) && turn() != Some(0) => (generator, asked().min(most_now(generator, *most))),
        _ => (generator, 0),
    }
}

/// The frames generated to each of the title's as of its last present (0:
/// off), and the generator (its index and one; 0: off); changed only by
/// [`switch`], under the lock of [`PRESENTING`], which holds a presenting
/// side exactly while they are not 0.
static GENERATED_EACH: AtomicU32 = AtomicU32::new(0);
static RUNNING: AtomicU32 = AtomicU32::new(0);

/// The frames generated to each of the title's now (0: off).
pub fn generated_each() -> u32 {
    GENERATED_EACH.load(Relaxed)
}

/// The generator that generates now.
pub fn running() -> Option<Generator> {
    Generator::ALL.into_iter().find(|g| g.index() as u32 + 1 == RUNNING.load(Relaxed))
}

fn held<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|e| e.into_inner())
}

/// The title's camera for the frame it is drawing: its camera matrix (rows
/// right, up, back and position in the world; a point of the camera's
/// space times the matrix is the point in the world) and its projection's
/// near and far distance, vertical field of view in degrees and aspect.
#[derive(Clone, Copy, Debug)]
pub struct Camera {
    pub matrix: [[f32; 4]; 4],
    pub near: f32,
    pub far: f32,
    pub fov_degrees: f32,
    pub aspect: f32,
}

static CAMERA_SOURCE: OnceLock<fn() -> Option<Camera>> = OnceLock::new();

/// Sets what reads the title's camera on the thread that records its
/// upscaler dispatch. Without one no frame is generated.
pub fn set_camera_source(source: fn() -> Option<Camera>) {
    let _ = CAMERA_SOURCE.set(source);
}

/// The camera the title last drew a picture for (C3LIGHT: the log says each second where a play's
/// picture was taken, `larp-hle` `exposure.rs`).
static SEEN: Mutex<Option<Camera>> = Mutex::new(None);

/// Once each: with no picture since the last call there is none.
pub fn camera_seen() -> Option<Camera> {
    held(&SEEN).take()
}

/// Asks each generator whether it is there, and keeps the answers for
/// [`offered`]: Streamline, set up when the host device was made, and AMD's
/// runtime, once [`crate::ffx::prepare`] loaded it. The lines to print:
/// each generator's answer, and what frame generation starts with.
pub fn prepare() -> Vec<String> {
    let mut lines = Vec::new();
    for generator in Generator::ALL {
        let found = OFFERED[generator.index()]
            .get_or_init(|| match generator {
                Generator::Dlss => available_dlss(),
                Generator::Fsr => available_fsr(),
                Generator::Xess => available_xess(),
            })
            .clone();
        let name = generator.name();
        lines.push(match found {
            Ok(most) => format!(
                "frame generation by {name} available: at most {most} generated to each frame of the title ({}x){}",
                most + 1,
                match generator {
                    Generator::Dlss => String::new(),
                    Generator::Fsr => format!("; versions {}", FSR_VERSIONS.get().map_or(String::new(), |v| v.join(", "))),
                    Generator::Xess => format!("; {}", XE_VERSIONS.get().map_or("?", String::as_str)),
                }
            ),
            Err(why) => format!("frame generation by {name} not there: {why}"),
        });
    }
    let ((generator, start), asked) = (wanted(), asked());
    let name = generator.name();
    lines.push(format!(
        "frame generation {}; changed in the layer's menu, made at the first present it is on for",
        match start {
            0 => "off at the start".to_owned(),
            n if n < asked => format!("by {name} at the start, {n} generated to each frame ({}x; asked {}x)", n + 1, asked + 1),
            n => format!("by {name} at the start, {n} generated to each frame ({}x)", n + 1),
        },
    ));
    lines
}

/// The most frames DLSS generates to one of the title's, or why it is not
/// there: Streamline with its frame generation, which it loads only on a
/// card and driver that support it.
fn available_dlss() -> Result<u32, String> {
    if !crate::streamline::active() {
        return Err(crate::streamline::status().unwrap_or_else(|| "Streamline is not set up".to_owned()));
    }
    if CAMERA_SOURCE.get().is_none() {
        return Err(NO_CAMERA_HOOK.to_owned());
    }
    // C3ERRORS (docs/topics/core3-additions.md "Errors"): the most the
    // layer generates, until Streamline says its own ([`DLSS_MOST`]) on the
    // present thread ([`streamline_frame`]). Asked here, off that thread,
    // DLSS-G said "slDLSSGGetState must be synchronized with the present
    // thread" (sl.dlss_g's `slGetData` compares the caller with the thread
    // of its presents).
    Ok(MOST_GENERATED)
}

/// The most frames FSR generates to one of the title's, or why it is not
/// there: AMD's runtime, and a version of its frame generation for the card.
fn available_fsr() -> Result<u32, String> {
    crate::ffx::prepare().map_err(|why| format!("AMD's FidelityFX runtime is not there: {why}"))?;
    if CAMERA_SOURCE.get().is_none() {
        return Err(NO_CAMERA_HOOK.to_owned());
    }
    let versions: Vec<String> = crate::ffx::versions(crate::ffx::CREATE_FRAMEGENERATION).into_iter().map(|(_, name)| name).collect();
    if versions.is_empty() {
        return Err("AMD's FidelityFX runtime offers no frame generation on this card".to_owned());
    }
    let _ = FSR_VERSIONS.set(versions);
    Ok(FSR_MOST)
}

/// C3XEFG: the most frames XeSS generates to one of the title's (Intel's
/// library says: one on another maker's card), or why it is not there.
fn available_xess() -> Result<u32, String> {
    let host = crate::host::host().ok_or("no host D3D12 device")?;
    let (most, versions) = crate::xess::most(&host.device)?;
    let _ = XE_VERSIONS.set(versions);
    if CAMERA_SOURCE.get().is_none() {
        return Err(NO_CAMERA_HOOK.to_owned());
    }
    Ok(most.min(MOST_GENERATED))
}

/// What the layer's answer to the title's upscaler dispatch (DLSS's or
/// FSR's) knows of the frame.
pub(crate) struct Dispatched {
    /// The title's depth and motion vector textures.
    pub depth: This,
    pub vectors: This,
    pub render: [u32; 2],
    pub upscale: [u32; 2],
    pub vectors_scale: [f32; 2],
    /// As passed to the upscaler, in render pixels.
    pub jitter: [f32; 2],
    pub reset: bool,
    /// The two plane distances of the description (the title swaps them
    /// when its depth is inverted) and its vertical field of view, radians.
    pub planes: [f32; 2],
    pub fov: f32,
    pub depth_inverted: bool,
    pub vectors_jittered: bool,
    pub vectors_at_output: bool,
}

/// Our copies of a frame's depth and motion vectors. Whoever names them in
/// a list holds a share until the list has run.
pub(crate) struct InputCopies {
    pub(crate) depth: ID3D12Resource,
    pub(crate) vectors: ID3D12Resource,
    /// Width, height and format of the title's two textures.
    pub(crate) made_for: [(u64, u32, i32); 2],
}

/// A frame's inputs, from its dispatch to its present.
#[derive(Clone)]
struct Inputs {
    copies: Arc<InputCopies>,
    render: [u32; 2],
    /// The part of the motion vector texture the frame uses.
    vectors_size: [u32; 2],
    vectors_scale: [f32; 2],
    jitter: [f32; 2],
    reset: bool,
    planes: [f32; 2],
    fov: f32,
    depth_inverted: bool,
    vectors_jittered: bool,
    vectors_at_output: bool,
    camera: Option<Camera>,
}

static COPIES: Mutex<Option<Arc<InputCopies>>> = Mutex::new(None);

/// Inputs by the title list their dispatch was recorded into, until that
/// list is submitted; and whether there are any.
static PENDING: Mutex<Vec<(usize, Inputs)>> = Mutex::new(Vec::new());
static PENDING_ANY: AtomicBool = AtomicBool::new(false);

/// The inputs of the dispatch last submitted, until a present takes them.
static SUBMITTED: Mutex<Option<Inputs>> = Mutex::new(None);

/// C3ERRORS (docs/topics/core3-additions.md "Errors"): the inputs a
/// present last took, for a present with none while DLSS-G is on
/// ([`inputs_for_present`]); presents that used them so far (the report).
static LAST_FED: Mutex<Option<Inputs>> = Mutex::new(None);
static HELD_OVER: AtomicU64 = AtomicU64::new(0);

/// C3ERRORS: the present last told off right after one told on (its
/// frame number and why), until the next present reads DLSS-G's state; and
/// those at which DLSS-G still showed frames of its own.
static OFF_FROM_ON: Mutex<Option<(u64, &'static str)>> = Mutex::new(None);
static OFF_YET_GENERATED: AtomicU64 = AtomicU64::new(0);

/// C3ERRORS: the inputs this present gives DLSS-G, and whether they are
/// the last present's. A present with no upscaler dispatch submitted since
/// the last (the title shows a record again: no new depth, motion vectors or
/// camera) while DLSS-G is `on` gets the last inputs again, with a reset:
/// told off instead, it still reached DLSS-G in on mode, which presented the
/// last frame's number again and skipped both its presents, "Out of order
/// frame" (c3bench8 at 74 s: "4154 on, reset", "4155 off: no inputs"). Our
/// copies still hold that frame's depth and motion vectors (no dispatch has
/// copied since).
fn inputs_for_present(submitted: Option<Inputs>, on: bool) -> (Option<Inputs>, bool) {
    let mut last = held(&LAST_FED);
    match submitted {
        Some(inputs) => {
            *last = Some(inputs.clone());
            (Some(inputs), false)
        }
        None if on => (
            last.clone().map(|mut inputs| {
                inputs.reset = true;
                inputs
            }),
            true,
        ),
        None => (None, false),
    }
}

// Since the last report.
/// By generator ([`Generator::index`]).
static GENERATED: [AtomicU64; 3] = [const { AtomicU64::new(0) }; 3];
static PRESENTED: AtomicU64 = AtomicU64::new(0);
static TITLE_FRAMES: AtomicU64 = AtomicU64::new(0);
/// By generator.
static FAILED: [AtomicU64; 3] = [const { AtomicU64::new(0) }; 3];
static NO_INPUTS: AtomicU64 = AtomicU64::new(0);
static NO_CAMERA: AtomicU64 = AtomicU64::new(0);
static STEPPED_ASIDE: AtomicU64 = AtomicU64::new(0);
static RESETS: AtomicU64 = AtomicU64::new(0);
static LATE: AtomicU64 = AtomicU64::new(0);
static DROPPED: AtomicU64 = AtomicU64::new(0);
static COPIED: AtomicU64 = AtomicU64::new(0);
static UNSUBMITTED: AtomicU64 = AtomicU64::new(0);
/// Since the start; by generator.
static FEATURES: AtomicU64 = AtomicU64::new(0);
static COPIES_MADE: AtomicU64 = AtomicU64::new(0);

fn describe(texture: &ID3D12Resource) -> (D3D12_RESOURCE_DESC, (u64, u32, i32)) {
    // SAFETY: a live resource.
    let desc = unsafe { texture.GetDesc() };
    (desc, (desc.Width, desc.Height, desc.Format.0))
}

/// A texture of ours like `desc`, in `state`.
fn texture(desc: &D3D12_RESOURCE_DESC, state: D3D12_RESOURCE_STATES) -> Option<ID3D12Resource> {
    let host = crate::host::host()?;
    let heap = D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_DEFAULT, ..Default::default() };
    let mut made: Option<ID3D12Resource> = None;
    // SAFETY: plain creation of a texture.
    match unsafe { host.device.CreateCommittedResource(&heap, D3D12_HEAP_FLAG_NONE, desc, state, None, &mut made) } {
        Ok(()) => made.inspect(|t| crate::hostmem::committed(crate::hostmem::Pool::FrameGen, &heap, t)),
        Err(e) => {
            static SAID: AtomicBool = AtomicBool::new(false);
            if !SAID.swap(true, Relaxed) {
                tracing::warn!(
                    error = %e,
                    width = desc.Width,
                    height = desc.Height,
                    format = desc.Format.0,
                    "frame generation: a texture of ours could not be made (said once)"
                );
            }
            None
        }
    }
}

/// Our copies for a depth and a motion vector texture of the title: the
/// ones there are if they fit, else new ones.
fn input_copies(depth: &ID3D12Resource, vectors: &ID3D12Resource) -> Option<Arc<InputCopies>> {
    let (depth_desc, depth_key) = describe(depth);
    let (vectors_desc, vectors_key) = describe(vectors);
    let mut slot = held(&COPIES);
    if let Some(copies) = slot.as_ref().filter(|c| c.made_for == [depth_key, vectors_key]) {
        return Some(copies.clone());
    }
    // As the title's, less what only its own use needs: a copy is written
    // by copies and read by the feature.
    let like = |mut desc: D3D12_RESOURCE_DESC| {
        desc.Alignment = 0;
        desc.Flags &= D3D12_RESOURCE_FLAG_ALLOW_DEPTH_STENCIL;
        desc
    };
    let made = Arc::new(InputCopies {
        depth: texture(&like(depth_desc), INPUT_REST)?,
        vectors: texture(&like(vectors_desc), INPUT_REST)?,
        made_for: [depth_key, vectors_key],
    });
    COPIES_MADE.fetch_add(1, Relaxed);
    tracing::debug!(
        depth = format_args!("{}x{} format {}", depth_key.0, depth_key.1, depth_key.2),
        motion_vectors = format_args!("{}x{} format {}", vectors_key.0, vectors_key.1, vectors_key.2),
        "copies of the frame's depth and motion vectors made (frame generation, DLSS 5)"
    );
    *slot = Some(made.clone());
    Some(made)
}

/// The frame's depth and motion vectors (host textures, as the title hands
/// them to its upscaler) copied on `list`, which holds the copies until it
/// has run: for frame generation, and for DLSS 5 (`crate::dlss5`).
pub(crate) fn copy_inputs(list: &HostList, depth: &ID3D12Resource, vectors: &ID3D12Resource) -> Option<Arc<InputCopies>> {
    let copies = input_copies(depth, vectors)?;
    // SAFETY: an open host list; the title's two textures in the layouts
    // it hands them to its upscaler in, which shaders read and so a copy
    // may (`crate::barriers`); our two, which every list leaves in their
    // state of rest.
    unsafe {
        list.list.ResourceBarrier(&[
            transition(&copies.depth, INPUT_REST, D3D12_RESOURCE_STATE_COPY_DEST),
            transition(&copies.vectors, INPUT_REST, D3D12_RESOURCE_STATE_COPY_DEST),
        ]);
        list.list.CopyResource(&copies.depth, depth);
        list.list.CopyResource(&copies.vectors, vectors);
        list.list.ResourceBarrier(&[
            transition(&copies.depth, D3D12_RESOURCE_STATE_COPY_DEST, INPUT_REST),
            transition(&copies.vectors, D3D12_RESOURCE_STATE_COPY_DEST, INPUT_REST),
        ]);
    }
    list.hold(Box::new(copies.clone()));
    Some(copies)
}

/// The title's upscaler dispatch was answered on `list`, the host side of
/// `title_list`: the frame's depth and motion vectors are copied where the
/// dispatch stands, and its camera is read.
pub(crate) fn dispatched(list: &HostList, title_list: This, d: &Dispatched) {
    let camera = CAMERA_SOURCE.get().and_then(|read| read());
    if let Some(camera) = &camera {
        crate::farcut::camera(camera); // C3GLIDE
    }
    if camera.is_some() {
        *held(&SEEN) = camera;
    }
    // C3XEFG: also while it is asked for and not on yet: FSR and XeSS come
    // on once presents with inputs have been steady (`crate::fgsettle`), and
    // without copies before that no present ever had any.
    if generated_each() == 0 && wanted().1 == 0 {
        return;
    }
    let _zone = larp_tracy::zone!("frame generation: copy the frame's inputs");
    let (Some(depth), Some(vectors)) = (crate::resource::host_resource(d.depth), crate::resource::host_resource(d.vectors)) else {
        return;
    };
    const COPY_SOURCE: u32 = 0x800;
    crate::list::uses(list, d.depth, COPY_SOURCE);
    crate::list::uses(list, d.vectors, COPY_SOURCE);
    let Some(copies) = copy_inputs(list, depth, vectors) else { return };
    COPIED.fetch_add(1, Relaxed);
    let inputs = Inputs {
        copies,
        render: d.render,
        vectors_size: if d.vectors_at_output { d.upscale } else { d.render },
        vectors_scale: d.vectors_scale,
        jitter: d.jitter,
        reset: d.reset,
        planes: d.planes,
        fov: d.fov,
        depth_inverted: d.depth_inverted,
        vectors_jittered: d.vectors_jittered,
        vectors_at_output: d.vectors_at_output,
        camera,
    };
    let key = title_list as usize;
    let mut pending = held(&PENDING);
    // A list recorded again without having been submitted, and lists the
    // title threw away.
    pending.retain(|(k, _)| *k != key);
    if pending.len() >= 8 {
        pending.remove(0);
        UNSUBMITTED.fetch_add(1, Relaxed);
    }
    pending.push((key, inputs));
    PENDING_ANY.store(true, Relaxed);
}

/// The title submits `lists`, in this order, on the thread that presents:
/// on the card's queue now, or held by their queue and run by the next
/// present at the latest (`crate::queue::release_held`).
pub(crate) fn submitted(lists: &[This]) {
    if !PENDING_ANY.load(Relaxed) {
        return;
    }
    let mut pending = held(&PENDING);
    for &list in lists {
        if let Some(i) = pending.iter().position(|(k, _)| *k == list as usize) {
            let (_, mut inputs) = pending.remove(i);
            let mut submitted = held(&SUBMITTED);
            // A dispatch no present took: its reset still counts.
            inputs.reset |= submitted.as_ref().is_some_and(|earlier| earlier.reset);
            *submitted = Some(inputs);
        }
    }
    PENDING_ANY.store(!pending.is_empty(), Relaxed);
}

type M4 = [[f64; 4]; 4];

fn mul(a: &M4, b: &M4) -> M4 {
    let mut out = [[0.0; 4]; 4];
    for (i, row) in out.iter_mut().enumerate() {
        for (j, v) in row.iter_mut().enumerate() {
            *v = (0..4).map(|k| a[i][k] * b[k][j]).sum();
        }
    }
    out
}

fn single(m: &M4) -> [[f32; 4]; 4] {
    m.map(|row| row.map(|v| v as f32))
}

/// A camera as the feature wants it. Vectors are rows and a matrix stands
/// to their right, as in the title: translation in the fourth row.
#[derive(Clone, Copy)]
struct View {
    /// Camera space to the world, and back.
    to_world: M4,
    from_world: M4,
    /// Camera space to clip space without jitter, and back.
    to_clip: M4,
    from_clip: M4,
    near: f32,
    far: f32,
    /// Radians.
    fov: f32,
    aspect: f32,
}

impl View {
    /// From the title's camera, if it is one: finite, its axes of length
    /// one and at right angles, and its projection the one the dispatch
    /// names.
    fn of(camera: &Camera, inputs: &Inputs) -> Option<View> {
        View::of_parts(camera, inputs.planes, inputs.fov, inputs.depth_inverted)
    }

    /// [`View::of`] by what a dispatch names: its planes, field of view and depth's sense.
    fn of_parts(camera: &Camera, planes: [f32; 2], fov_named: f32, depth_inverted: bool) -> Option<View> {
        let m = camera.matrix;
        let axis = |i: usize| [f64::from(m[i][0]), f64::from(m[i][1]), f64::from(m[i][2])];
        let (right, up, back, at) = (axis(0), axis(1), axis(2), axis(3));
        let dot = |a: [f64; 3], b: [f64; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
        let all = [right, up, back, at];
        if !all.iter().flatten().all(|v| v.is_finite()) {
            return None;
        }
        let unit = |a: [f64; 3]| (dot(a, a) - 1.0).abs() < 0.02;
        let square = |a: [f64; 3], b: [f64; 3]| dot(a, b).abs() < 0.02;
        if !(unit(right) && unit(up) && unit(back) && square(right, up) && square(up, back) && square(back, right)) {
            return None;
        }
        // Whichever way round the record has them (the title swaps the
        // dispatch's two when its depth is inverted).
        let (near, far) = (f64::from(camera.near.min(camera.far)), f64::from(camera.near.max(camera.far)));
        let fov = f64::from(camera.fov_degrees).to_radians();
        let aspect = f64::from(camera.aspect);
        if !(near > 0.0 && far > near && far.is_finite() && fov > 0.01 && fov < 3.1 && aspect > 0.1 && aspect < 10.0) {
            return None;
        }
        // The dispatch's planes and field of view come from this record.
        let (least, most) = (f64::from(planes[0].min(planes[1])), f64::from(planes[0].max(planes[1])));
        let close = |a: f64, b: f64| (a - b).abs() <= 1e-3 * a.abs().max(b.abs());
        if !(close(near, least) && close(far, most) && close(fov, f64::from(fov_named))) {
            return None;
        }
        let to_world = [
            [right[0], right[1], right[2], 0.0],
            [up[0], up[1], up[2], 0.0],
            [back[0], back[1], back[2], 0.0],
            [at[0], at[1], at[2], 1.0],
        ];
        // The inverse of a rotation and a translation.
        let from_world = [
            [right[0], up[0], back[0], 0.0],
            [right[1], up[1], back[1], 0.0],
            [right[2], up[2], back[2], 0.0],
            [-dot(at, right), -dot(at, up), -dot(at, back), 1.0],
        ];
        // The camera looks down its negative third axis; depth runs from 0
        // at the near plane to 1 at the far one, or the other way round.
        let (sx, sy) = (1.0 / ((fov / 2.0).tan() * aspect), 1.0 / (fov / 2.0).tan());
        let (a, b) = if depth_inverted {
            (near / (far - near), near * far / (far - near))
        } else {
            (far / (near - far), near * far / (near - far))
        };
        let to_clip = [[sx, 0.0, 0.0, 0.0], [0.0, sy, 0.0, 0.0], [0.0, 0.0, a, -1.0], [0.0, 0.0, b, 0.0]];
        let from_clip = [[1.0 / sx, 0.0, 0.0, 0.0], [0.0, 1.0 / sy, 0.0, 0.0], [0.0, 0.0, 0.0, 1.0 / b], [0.0, 0.0, -1.0, a / b]];
        Some(View { to_world, from_world, to_clip, from_clip, near: near as f32, far: far as f32, fov: fov as f32, aspect: aspect as f32 })
    }

    /// This camera's clip space to `other`'s.
    fn clip_to_clip_of(&self, other: &View) -> M4 {
        mul(&mul(&mul(&self.from_clip, &self.to_world), &other.from_world), &other.to_clip)
    }

    /// C3RR: [`camera_matrices`] of this camera: its third axis turned round in both.
    fn ahead(&self) -> [[[f32; 4]; 4]; 2] {
        let (mut to_view, mut to_clip) = (single(&self.from_world), single(&self.to_clip));
        for row in &mut to_view {
            row[2] = -row[2];
        }
        to_clip[2] = to_clip[2].map(|v| -v);
        [to_view, to_clip]
    }

    /// The camera in the world: its right, up and forward axes and its
    /// position.
    fn axes(&self) -> [[f32; 3]; 4] {
        let row = |i: usize, sign: f64| [0, 1, 2].map(|j| (self.to_world[i][j] * sign) as f32);
        [row(0, 1.0), row(1, 1.0), row(2, -1.0), row(3, 1.0)]
    }
}

/// C3RR: the title's camera now, for the dispatch of these planes, field of view and depth's
/// sense: world space to the camera's and the camera's to clip space without jitter (rows, a
/// vector stands to their left), with the camera looking along its positive third axis. None
/// without a camera, or where the title's record is not the dispatch's.
pub(crate) fn camera_matrices(planes: [f32; 2], fov: f32, depth_inverted: bool) -> Option<[[[f32; 4]; 4]; 2]> {
    let camera = CAMERA_SOURCE.get().and_then(|read| read())?;
    View::of_parts(&camera, planes, fov, depth_inverted).map(|view| view.ahead())
}

/// A list of ours and its allocator, and our fence's value behind its
/// last run.
struct OwnList {
    allocator: ID3D12CommandAllocator,
    list: ID3D12GraphicsCommandList,
    sent: u64,
}

/// The pictures of ours a frame goes through: the title's own, kept until
/// it is shown, and the generated ones; and our copies of the planes the
/// title lays over its picture, each with the format it is read in.
struct Pictures {
    kept: ID3D12Resource,
    generated: Vec<ID3D12Resource>,
    over: Vec<(ID3D12Resource, DXGI_FORMAT)>,
    made_for: (u32, u32, i32),
    /// Width, height and format of each of the title's planes over it.
    over_for: Vec<(u64, u32, i32)>,
}

/// What FSR's context is made for: one is made again when any of it
/// changes.
#[derive(Clone, Copy, PartialEq, Debug)]
struct Made {
    /// The pictures' width, height and format.
    picture: (u32, u32, i32),
    render: [u32; 2],
    /// FSR's creation flags ([`crate::fsrfg::flags`]).
    flags: u32,
}

/// FSR's context, AMD's runtime's, and what it was made for.
struct Feature {
    context: crate::fsrfg::Context,
    made_for: Made,
}

/// One of our pictures to show.
#[derive(Clone, Copy, PartialEq)]
enum Shown {
    Generated(usize),
    Kept,
}

/// Everything the presenting side has, under one lock: the thread that
/// presents the title's frames and [`pacer`] take turns.
struct Presenting {
    swap_chain: IDXGISwapChain3,
    /// The size and format of the swap chain's buffers.
    window: ([u32; 2], DXGI_FORMAT),
    fence: ID3D12Fence,
    /// The value last signalled behind a list of ours.
    sent: u64,
    lists: Vec<OwnList>,
    pictures: Option<Arc<Pictures>>,
    feature: Option<Arc<Feature>>,
    /// What a feature that could not be made was asked for: not asked again.
    refused: Option<Made>,
    /// Things lists of ours name, each until our fence passes its value.
    retiring: Vec<(u64, Box<dyn std::any::Any + Send>)>,
    /// The pictures still to show of the title's last frame, with their times.
    waiting: VecDeque<(Instant, Shown)>,
    /// The title's last present, and the time between its presents.
    last: Option<Instant>,
    interval: Duration,
    /// The last frame's camera, if the frame before this one was generated to.
    earlier: Option<View>,
    /// The next evaluation starts anew: the frame before it was not given
    /// to the feature.
    anew: bool,
    /// The time between the title's last two presents.
    step: Duration,
    failures: u32,
}

// SAFETY: host objects that are free-threaded (a swap chain, a fence, lists
// used by whoever holds the lock) and plain values.
unsafe impl Send for Presenting {}

static PRESENTING: Mutex<Option<Presenting>> = Mutex::new(None);

/// Told when [`Presenting::waiting`] gains a picture.
static WAITING: Condvar = Condvar::new();

impl Presenting {
    fn new(host: &Host, swap_chain: &IDXGISwapChain3, window: ([u32; 2], DXGI_FORMAT)) -> Option<Presenting> {
        // SAFETY: plain object creation.
        let fence = unsafe { host.device.CreateFence::<ID3D12Fence>(0, D3D12_FENCE_FLAG_NONE) }.ok()?;
        Some(Presenting {
            swap_chain: swap_chain.clone(),
            window,
            fence,
            sent: 0,
            lists: Vec::new(),
            pictures: None,
            feature: None,
            refused: None,
            retiring: Vec::new(),
            waiting: VecDeque::new(),
            last: None,
            interval: Duration::from_micros(33_333),
            earlier: None,
            anew: true,
            step: Duration::from_micros(33_333),
            failures: 0,
        })
    }

    /// Records with `record` into a list of ours whose last run has
    /// finished (a new one if none has), runs it on the graphics queue and
    /// signals our fence behind it. False if there was no list or it did
    /// not run.
    fn run(&mut self, host: &Host, record: impl FnOnce(&ID3D12GraphicsCommandList)) -> bool {
        // SAFETY: our fence.
        let finished = unsafe { self.fence.GetCompletedValue() };
        self.retiring.retain(|(value, _)| *value > finished);
        let index = match self.lists.iter().position(|l| l.sent <= finished) {
            Some(i) => i,
            None => {
                // SAFETY: plain object creation.
                let made = unsafe {
                    (|| -> windows::core::Result<OwnList> {
                        let allocator: ID3D12CommandAllocator = host.device.CreateCommandAllocator(D3D12_COMMAND_LIST_TYPE_DIRECT)?;
                        let list: ID3D12GraphicsCommandList =
                            host.device.CreateCommandList(0, D3D12_COMMAND_LIST_TYPE_DIRECT, &allocator, None)?;
                        list.Close()?;
                        Ok(OwnList { allocator, list, sent: 0 })
                    })()
                };
                match made {
                    Ok(list) => {
                        self.lists.push(list);
                        self.lists.len() - 1
                    }
                    Err(e) => {
                        tracing::warn!(error = %e, "frame generation: no host list");
                        return false;
                    }
                }
            }
        };
        let own = &mut self.lists[index];
        // SAFETY: the list's last run has finished; `record` records into
        // an open list; the list is closed before it runs.
        let ran = unsafe {
            (|| -> windows::core::Result<()> {
                own.allocator.Reset()?;
                own.list.Reset(&own.allocator, None)?;
                record(&own.list);
                own.list.Close()?;
                host.run_own(&own.list, &self.fence, self.sent + 1)
            })()
        };
        match ran {
            Ok(()) => {
                self.sent += 1;
                own.sent = self.sent;
                true
            }
            Err(e) => {
                tracing::warn!(error = %e, "frame generation: a list of ours did not run");
                false
            }
        }
    }

    /// Keeps `thing` until the list of ours run last has finished.
    fn retire(&mut self, thing: Box<dyn std::any::Any + Send>) {
        self.retiring.push((self.sent, thing));
    }

    /// Shows one of our pictures: put into the swap chain's buffer on a
    /// list of ours, with the planes over it, then presented.
    fn show(&mut self, host: &Host, shown: Shown) {
        let Some(pictures) = self.pictures.clone() else { return };
        let source = match shown {
            Shown::Kept => &pictures.kept,
            Shown::Generated(i) => &pictures.generated[i],
        };
        // SAFETY: our swap chain.
        let back = unsafe {
            let index = self.swap_chain.GetCurrentBackBufferIndex();
            self.swap_chain.GetBuffer::<ID3D12Resource>(index)
        };
        let Ok(back) = back else { return };
        let (size, format) = self.window;
        // Copied where it has the window's size, drawn stretched where not.
        let whole = [pictures.made_for.0, pictures.made_for.1] == size;
        // What the layer draws over the picture, if anything shows: its buffers.
        let mut canvas = None; // C3FPV
        let mut interface = None; // C3MENU3
        // C3PICTURE (docs/topics/display.md "Even pacing"): the buffer's last present has
        // gone through the present queue before our list writes it.
        if let Some(pictures) = crate::picpace::host_pictures(&host.device) {
            pictures.before_write(host.graphics_queue());
        }
        let ran = self.run(host, |list| {
            let mut state = D3D12_RESOURCE_STATE_PRESENT;
            let to = |state: &mut D3D12_RESOURCE_STATES, next: D3D12_RESOURCE_STATES| {
                if *state != next {
                    // SAFETY: an open list of ours and the swap chain's
                    // current buffer, in the state the list left it in.
                    unsafe { list.ResourceBarrier(&[transition(&back, *state, next)]) };
                    *state = next;
                }
            };
            // SAFETY: an open list of ours, the swap chain's current buffer
            // and textures of ours in their states of rest.
            unsafe {
                if whole {
                    to(&mut state, D3D12_RESOURCE_STATE_COPY_DEST);
                    list.CopyResource(&back, source);
                }
                if !whole || !pictures.over.is_empty() {
                    to(&mut state, D3D12_RESOURCE_STATE_RENDER_TARGET);
                    if !whole {
                        crate::planes::record(host, list, &back, size, format, source, DXGI_FORMAT(pictures.made_for.2), false);
                    }
                    for (plane, viewed) in &pictures.over {
                        crate::planes::record(host, list, &back, size, format, plane, *viewed, true);
                    }
                }
                // C3FPV: the gauges, blended over it.
                canvas = crate::overlay::canvas::record(host, list, &back, size, format, || {
                    to(&mut state, D3D12_RESOURCE_STATE_RENDER_TARGET);
                });
                // C3MENU3: the stats, the panels and the menu.
                interface = crate::overlay::ui::record(host, list, &back, size, format, || {
                    to(&mut state, D3D12_RESOURCE_STATE_RENDER_TARGET);
                });
                to(&mut state, D3D12_RESOURCE_STATE_PRESENT);
            }
        });
        // Until that list has run (or at once, if it did not).
        if let Some(canvas) = canvas {
            self.retire(Box::new(canvas));
        }
        if let Some(interface) = interface {
            self.retire(Box::new(interface));
        }
        if ran {
            self.present(host);
        }
    }

    fn present(&self, host: &Host) {
        let _zone = larp_tracy::zone!("frame generation: swap chain Present");
        // SAFETY: our swap chain, whose current buffer a list on the graphics queue writes.
        let present = || unsafe { self.swap_chain.Present(0, crate::host::present_flags()) };
        let called = std::time::Instant::now();
        // C3PICTURE: on the present queue behind that list, never held (our own pacing).
        crate::host::presented(match crate::picpace::host_pictures(&host.device) {
            Some(pictures) => pictures.present(host.graphics_queue(), false, false, present),
            None => present(),
        });
        crate::windowwatch::present_took(called.elapsed()); // C3CPU
        PRESENTED.fetch_add(1, Relaxed);
    }

    /// The title's next frame is here: of what still waits, the generated
    /// pictures are let go and the title's own picture is shown now.
    fn catch_up(&mut self, host: &Host) {
        let waiting = std::mem::take(&mut self.waiting);
        for (_, shown) in waiting {
            match shown {
                Shown::Generated(_) => {
                    DROPPED.fetch_add(1, Relaxed);
                }
                Shown::Kept => {
                    LATE.fetch_add(1, Relaxed);
                    self.show(host, Shown::Kept);
                }
            }
        }
    }

    /// Waits until every list of ours has run (bounded: a removed device
    /// never signals).
    fn wait(&self) {
        let until = Instant::now() + Duration::from_secs(2);
        // SAFETY: our fence.
        while unsafe { self.fence.GetCompletedValue() } < self.sent && Instant::now() < until {
            std::thread::sleep(Duration::from_micros(200));
        }
    }

    /// Our pictures for a frame of this size and format, with `count`
    /// generated ones, and our copies for the planes `over` it.
    fn pictures_for(&mut self, size: [u32; 2], format: DXGI_FORMAT, count: usize, over: &[Over]) -> Option<Arc<Pictures>> {
        let key = (size[0], size[1], format.0);
        let (over_descs, over_for): (Vec<_>, Vec<_>) = over.iter().map(|plane| describe(&plane.0.texture)).unzip();
        if let Some(p) =
            self.pictures.as_ref().filter(|p| p.made_for == key && p.generated.len() == count && p.over_for == over_for)
        {
            return Some(p.clone());
        }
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
        let kept = texture(&desc, PICTURE_REST)?;
        let generated = (0..count).map(|_| texture(&desc, PICTURE_REST)).collect::<Option<Vec<_>>>()?;
        // As the title's, less what only its own use needs: a copy is
        // written by copies and read by the draw.
        let over = over_descs
            .into_iter()
            .zip(over)
            .map(|(mut desc, plane)| {
                desc.Alignment = 0;
                desc.Flags = D3D12_RESOURCE_FLAG_NONE;
                Some((texture(&desc, OVER_REST)?, plane.1))
            })
            .collect::<Option<Vec<_>>>()?;
        let made = Arc::new(Pictures { kept, generated, over, made_for: key, over_for });
        if let Some(old) = self.pictures.replace(made.clone()) {
            self.retire(Box::new(old));
        }
        Some(made)
    }
}

/// Makes FSR's context for `made`.
fn make_feature(made: Made) -> Option<Feature> {
    let _zone = larp_tracy::zone!("frame generation: make the feature");
    let (picture, render) = (made.picture, made.render);
    // (What the context takes of the card is in no pool of the account:
    // the system's figures around its making say it.)
    let memory = |when| {
        if let Some(host) = crate::host::host() {
            host.log_video_memory(when);
        }
    };
    memory("right before the frame generation feature is made");
    let context = crate::fsrfg::Context::make([picture.0, picture.1], DXGI_FORMAT(picture.2), render, made.flags);
    memory("right after the frame generation feature is made");
    let context = match context {
        Ok(context) => context,
        Err(why) => {
            tracing::error!(
                picture = format_args!("{}x{} format {}", picture.0, picture.1, picture.2),
                render = format_args!("{}x{}", render[0], render[1]),
                flags = format_args!("{:#x}", made.flags),
                "FSR frame generation: {why}; the title's frames are presented as they are"
            );
            return None;
        }
    };
    FEATURES.fetch_add(1, Relaxed);
    *held(&FSR_RUNS) = Some(context.provider.clone());
    tracing::info!(
        picture = format_args!("{}x{} format {}", picture.0, picture.1, picture.2),
        render = format_args!("{}x{}", render[0], render[1]),
        flags = format_args!("{:#x}", made.flags),
        version = %context.provider,
        card_memory_mb = context.memory / (1 << 20),
        "FSR frame generation: context made"
    );
    Some(Feature { context, made_for: made })
}

/// A plane the title lays over its picture (a title texture's host copy)
/// and the format it is read in.
pub(crate) type Over<'a> = (&'a crate::resource::HostTexture, DXGI_FORMAT);

/// `generator` goes off at the title's next present ([`switch`]) and stays
/// off: what failed would fail again.
fn give_up(generator: Generator, why: std::fmt::Arguments) {
    if GAVE_UP[generator.index()].set(why.to_string()).is_ok() {
        let after = if ASKED_GENERATOR.load(Relaxed) == 0 {
            "the other generator takes over where it can"
        } else {
            "the title's frames are presented as they are"
        };
        tracing::error!("{} frame generation is off for the rest of the run: {why}; {after}", generator.name());
    }
}

/// Inputs gathered so far are let go: no present takes them. The copies stay
/// while DLSS 5 takes them (C3D5): with the generation off this runs at
/// every present, and each frame made two textures anew.
fn forget_inputs() {
    held(&PENDING).clear();
    PENDING_ANY.store(false, Relaxed);
    *held(&SUBMITTED) = None;
    *held(&LAST_FED) = None;
    if !crate::dlss5::takes_inputs() {
        *held(&COPIES) = None;
    }
}

/// Takes up `wanted`, the generator and count asked for, at this present
/// of the title's where they are not the ones in use (the module's comment
/// says what each change does); the count in use after.
fn switch(
    presenting: &mut Option<Presenting>,
    host: &Host,
    swap_chain: &IDXGISwapChain3,
    window: ([u32; 2], DXGI_FORMAT),
    (generator, wanted): (Generator, u32),
) -> u32 {
    let current = generated_each();
    if wanted == current && (wanted == 0 || running() == Some(generator)) {
        return current;
    }
    if wanted == 0 {
        if let Some(mut p) = presenting.take() {
            // The last frame's own picture before the caller presents this
            // one; then nothing of ours runs when all of it is released.
            p.catch_up(host);
            p.wait();
        }
        forget_inputs();
        GENERATED_EACH.store(0, Relaxed);
        RUNNING.store(0, Relaxed);
        tracing::info!("frame generation: off; the title's frames are presented as they are");
        return 0;
    }
    match presenting {
        Some(p) => {
            p.anew = true;
            p.earlier = None;
            p.failures = 0;
        }
        None => {
            // Of frames before it was on, and maybe of one long before.
            forget_inputs();
            let Some(made) = Presenting::new(host, swap_chain, window) else {
                give_up(generator, format_args!("no fence"));
                return 0;
            };
            *presenting = Some(made);
            static PACER: Once = Once::new();
            PACER.call_once(|| {
                let _ = std::thread::Builder::new().name("larp-frame-pacer".into()).spawn(pacer);
            });
        }
    }
    GENERATED_EACH.store(wanted, Relaxed);
    RUNNING.store(generator.index() as u32 + 1, Relaxed);
    tracing::info!(
        generated_each = wanted,
        "{} frame generation: on, {wanted} generated to each frame of the title ({}x)",
        generator.name(),
        wanted + 1
    );
    wanted
}

/// While XeSS is asked for and cannot take the swap chain yet ([`xess_wanted`]):
/// the generator that is on goes on, with its count. XeSS's pipelines take ten
/// seconds and more to compile the first time in a loaded game (C3XEFG, c3xefg1:
/// 11 s with no frame generated after DLSS; C3HUNT, c3hunt14: 18 s after FSR,
/// which went off as XeSS was asked for).
fn goes_on() -> Option<(Generator, u32)> {
    let dlss = SL_EACH.load(Relaxed);
    if dlss != 0 && can(Generator::Dlss) {
        return Some((Generator::Dlss, dlss));
    }
    let fsr = generated_each();
    (fsr != 0
        && running() == Some(Generator::Fsr)
        && can(Generator::Fsr)
        && crate::trial::on(crate::trial::Name::FsrGoesOn, true))
    .then_some((Generator::Fsr, fsr))
}

/// C3HUNT (docs/topics/xess-frame-generation.md "Changing in play"): a change to
/// XeSS, from the first present it is asked for at to the first it showed a
/// generated frame at.
struct Taking {
    asked: Instant,
    /// The title's presents before XeSS's swap chain: those the generator before
    /// was still on for (the last of them when, and which), and those with none.
    went_on: u32,
    last_on: Option<(Instant, Generator)>,
    without: u32,
    /// When its swap chain was there, and the presents on it.
    chain: Option<Instant>,
    on_it: u32,
    said: bool,
}

static TAKING: Mutex<Option<Taking>> = Mutex::new(None);

/// A present of the title's: whether XeSS is asked for, and what goes on in its
/// place meanwhile.
fn xess_taking(asked: bool, on: Option<Generator>) {
    let mut taking = held(&TAKING);
    if !asked {
        *taking = None;
        return;
    }
    let now = Instant::now();
    let t = taking.get_or_insert(Taking {
        asked: now,
        went_on: 0,
        last_on: None,
        without: 0,
        chain: None,
        on_it: 0,
        said: false,
    });
    if t.said {
        return;
    }
    if crate::xess::live() {
        t.chain.get_or_insert(now);
        t.on_it += 1;
    } else if let Some(on) = on {
        t.last_on = Some((now, on));
        t.went_on += 1;
    } else {
        t.without += 1;
    }
}

/// XeSS showed a generated frame: said once a change, with how long none was
/// shown before it.
fn xess_taken() {
    let mut taking = held(&TAKING);
    let Some(t) = taking.as_mut().filter(|t| !t.said) else { return };
    t.said = true;
    let after = |then: Instant| then.duration_since(t.asked).as_secs_f64();
    let now = Instant::now();
    let none_since = t.last_on.map_or(t.asked, |(at, _)| at);
    tracing::info!(
        after_s = format_args!("{:.2}", after(now)),
        swap_chain_after_s = format_args!("{:.2}", after(t.chain.unwrap_or(now))),
        none_generated_s = format_args!("{:.2}", now.duration_since(none_since).as_secs_f64()),
        presents = t.went_on + t.without + t.on_it,
        went_on = t.went_on,
        by = t.last_on.map_or("none", |(_, generator)| generator.name()),
        without = t.without,
        on_its_swap_chain = t.on_it,
        "XeSS frame generation: took over; since it was asked for: when its first generated frame and its swap chain came, how \
         long before that no frame was generated, and the title's presents by what generated"
    );
}

/// The title presents `shown` (a title texture's host copy of `size`)
/// with the planes `over` it, in a window of `window`; `format` is the
/// swap chain's, which fits `shown`. True: its picture is shown by us,
/// after the frames generated before it. False: the caller presents it as
/// it always did (`plain`: it has to, the frame is read back at once), and
/// nothing of ours waits to be shown.
pub(crate) fn present(
    host: &Host,
    swap_chain: &IDXGISwapChain3,
    shown: &crate::resource::HostTexture,
    over: &[Over],
    size: [u32; 2],
    window: [u32; 2],
    format: DXGI_FORMAT,
    plain: bool,
) -> bool {
    let mut target = wanted();
    let to_xess = target.0 == Generator::Xess && target.1 != 0;
    let on = if to_xess && !crate::xess::live() { goes_on() } else { None };
    xess_taking(to_xess, on.map(|(generator, _)| generator));
    if let Some(on) = on {
        target = on;
    }
    // C3DLSS5: every present counts toward steady frames.
    crate::fgsettle::presented(!plain && held(&SUBMITTED).is_some());
    // C3ERRORS (docs/topics/core3-additions.md "Errors"): every present
    // DLSS-G sees has the back buffer's extent, on or off, whichever generator
    // is chosen: it sees them all but those on XeSS's own swap chain (c3hdr5f:
    // Streamline's warning while XeSS's was not made yet).
    let presenting = crate::reflex::presenting_frame();
    if presenting != 0 && !crate::xess::live() {
        crate::streamline::tag_backbuffer(presenting, window[0], window[1]);
    }
    // DLSS: Streamline generates, presents and paces.
    if target.0 == Generator::Dlss {
        {
            // The layer's own generation (FSR's) goes off first.
            let mut presenting = held(&PRESENTING);
            if presenting.is_some() {
                switch(&mut presenting, host, swap_chain, (window, format), (Generator::Fsr, 0));
            }
        }
        return streamline_frame(host, swap_chain, shown, over, size, window, format, plain, target.1);
    }
    // FSR, shown by the layer; Streamline's goes off first.
    if SL_EACH.load(Relaxed) != 0 {
        streamline_off();
    }
    // C3XEFG: XeSS generates, presents and paces.
    if target.0 == Generator::Xess && target.1 != 0 {
        {
            let mut presenting = held(&PRESENTING);
            if presenting.is_some() {
                switch(&mut presenting, host, swap_chain, (window, format), (Generator::Fsr, 0));
            }
        }
        xess_frame(host, swap_chain, shown, size, window, format, plain, target.1);
        return false;
    }
    if target.1 == 0 && generated_each() == 0 {
        // Off, and nothing of ours is left (C3XEFG: nor copies made
        // while it was asked for and not on yet).
        if held(&COPIES).is_some() {
            forget_inputs();
        }
        return false;
    }
    // C3DLSS5: FSR switches on only once the frames are steady.
    if generated_each() == 0 && !crate::fgsettle::open() {
        crate::fgsettle::HELD.fetch_add(1, Relaxed);
        crate::fgsettle::say_held("FSR"); // C3NORT fg
        return false;
    }
    let mut presenting = held(&PRESENTING);
    let _zone = larp_tracy::zone!("frame generation: present");
    let each = switch(&mut presenting, host, swap_chain, (window, format), target);
    if each == 0 {
        return false;
    }
    let generator = target.0;
    let Some(p) = presenting.as_mut() else { return false };
    if p.swap_chain != *swap_chain {
        p.swap_chain = swap_chain.clone();
    }
    // What still waits is shown in the window as it was when it was made.
    p.catch_up(host);
    p.window = (window, format);
    TITLE_FRAMES.fetch_add(1, Relaxed);
    let now = Instant::now();
    if let Some(last) = p.last.replace(now) {
        p.step = now.duration_since(last);
        // Half the last step and half the one before: one long frame does
        // not double the next frame's steps.
        let step = p.step.clamp(Duration::from_millis(4), Duration::from_millis(100));
        p.interval = (p.interval + step) / 2;
    }
    let inputs = held(&SUBMITTED).take();
    // Why this frame is presented as it is, if it is.
    let aside = |p: &mut Presenting, counter: &AtomicU64| {
        counter.fetch_add(1, Relaxed);
        p.anew = true;
        p.earlier = None;
        false
    };
    // C3HUNT (docs/topics/live.md "The dev build"): a still of the finished screen is of a frame the caller presents: here the
    // frame's own picture would be shown by us, behind a generated one. DLSS and XeSS leave every present to the caller.
    #[cfg(feature = "monitors")]
    let plain = plain || crate::livefeed::screen_wanted();
    if plain {
        return aside(p, &STEPPED_ASIDE);
    }
    let Some(inputs) = inputs else { return aside(p, &NO_INPUTS) };
    let Some(view) = inputs.camera.as_ref().and_then(|camera| View::of(camera, &inputs)) else {
        static SAID: AtomicBool = AtomicBool::new(false);
        if !SAID.swap(true, Relaxed) {
            tracing::warn!(
                camera = ?inputs.camera,
                planes = ?inputs.planes,
                fov = inputs.fov,
                "frame generation: the title's viewport record is not the camera of its upscaler dispatch (no \
                 record, axes not of length one and at right angles, or other planes or field of view); such frames \
                 are presented as they are (said once; counted)"
            );
        }
        return aside(p, &NO_CAMERA);
    };
    {
        static SAID: AtomicBool = AtomicBool::new(false);
        if !SAID.swap(true, Relaxed) {
            tracing::debug!(
                camera = ?inputs.camera,
                render = format_args!("{}x{}", inputs.render[0], inputs.render[1]),
                motion_vectors = format_args!("{}x{} scale {} {}", inputs.vectors_size[0], inputs.vectors_size[1], inputs.vectors_scale[0], inputs.vectors_scale[1]),
                jitter = format_args!("{} {}", inputs.jitter[0], inputs.jitter[1]),
                depth_inverted = inputs.depth_inverted,
                picture = format_args!("{}x{} format {}", size[0], size[1], format.0),
                window = format_args!("{}x{}", window[0], window[1]),
                planes_over = over.len(),
                "frame generation: the first frame with inputs"
            );
        }
    }
    let failed = &FAILED[generator.index()];
    let picture = (size[0], size[1], format.0);
    let wanted = Made {
        picture,
        render: inputs.render,
        flags: crate::fsrfg::flags(inputs.depth_inverted, inputs.vectors_jittered, inputs.vectors_at_output, format),
    };
    if p.refused == Some(wanted) {
        return aside(p, failed);
    }
    let Some(pictures) = p.pictures_for(size, format, each as usize, over) else {
        give_up(generator, format_args!("no textures for the generated frames"));
        return aside(p, failed);
    };
    let reset = p.anew || inputs.reset || p.earlier.is_none();
    let mut feature = p.feature.clone().filter(|f| f.made_for == wanted);
    let mut made = None;
    // Why the generation failed, if it did.
    let mut failure: Option<String> = None;
    let swap_chain = p.swap_chain.as_raw();
    let frame_ms = p.step.as_secs_f32() * 1000.0;
    let ran = p.run(host, |list| {
        if feature.is_none() {
            made = Some(make_feature(wanted).map(Arc::new));
            feature = made.clone().flatten();
        }
        // SAFETY: an open list of ours; the title's textures, read where
        // the layouts they have hold a copy's read or bracketed to where
        // one does (`crate::barriers::bracket`); our pictures and copies in
        // their states of rest, which they are left in.
        unsafe {
            let (mut read, mut unread) = crate::barriers::bracket(shown, crate::barriers::ACCESS_COPY_SOURCE);
            for plane in over {
                let (there, from) = crate::barriers::bracket(plane.0, crate::barriers::ACCESS_COPY_SOURCE);
                read.extend(there);
                unread.extend(from);
            }
            crate::barriers::record_textures(list, &read);
            list.ResourceBarrier(&[transition(&pictures.kept, PICTURE_REST, D3D12_RESOURCE_STATE_COPY_DEST)]);
            list.CopyResource(&pictures.kept, &shown.texture);
            for ((ours, _), plane) in pictures.over.iter().zip(over) {
                list.ResourceBarrier(&[transition(ours, OVER_REST, D3D12_RESOURCE_STATE_COPY_DEST)]);
                list.CopyResource(ours, &plane.0.texture);
                list.ResourceBarrier(&[transition(ours, D3D12_RESOURCE_STATE_COPY_DEST, OVER_REST)]);
            }
            crate::barriers::record_textures(list, &unread);
            list.ResourceBarrier(&[transition(
                &pictures.kept,
                D3D12_RESOURCE_STATE_COPY_DEST,
                D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE,
            )]);
            if let Some(feature) = &feature {
                let to_write: Vec<_> = pictures
                    .generated
                    .iter()
                    .map(|g| transition(g, PICTURE_REST, D3D12_RESOURCE_STATE_UNORDERED_ACCESS))
                    .collect();
                list.ResourceBarrier(&to_write);
                let [right, up, forward, position] = view.axes();
                let frame = crate::fsrfg::Frame {
                    swap_chain,
                    depth: &inputs.copies.depth,
                    vectors: &inputs.copies.vectors,
                    picture: &pictures.kept,
                    output: &pictures.generated[0],
                    size,
                    format,
                    render: inputs.render,
                    jitter: inputs.jitter,
                    vectors_scale: inputs.vectors_scale,
                    planes: inputs.planes,
                    fov: inputs.fov,
                    frame_ms,
                    reset,
                    position,
                    up,
                    right,
                    forward,
                };
                failure = feature.context.generate(list, &frame).err();
                let to_show: Vec<_> = pictures
                    .generated
                    .iter()
                    .map(|g| transition(g, D3D12_RESOURCE_STATE_UNORDERED_ACCESS, PICTURE_REST))
                    .collect();
                list.ResourceBarrier(&to_show);
            }
            list.ResourceBarrier(&[transition(&pictures.kept, D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE, PICTURE_REST)]);
        }
    });
    // What the list names, until it has run.
    p.retire(Box::new((pictures.clone(), inputs.copies.clone(), feature.clone())));
    match made {
        Some(Some(new)) => {
            if let Some(old) = p.feature.replace(new) {
                p.retire(Box::new(old));
            }
        }
        Some(None) => p.refused = Some(wanted),
        None => {}
    }
    if !ran {
        // Nothing of ours ran: the caller's copy shows the frame.
        give_up(generator, format_args!("a list of ours did not run"));
        return aside(p, failed);
    }
    if feature.is_none() || failure.is_some() {
        failed.fetch_add(1, Relaxed);
        if let Some(why) = failure {
            static SAID: [AtomicBool; 3] = [const { AtomicBool::new(false) }; 3];
            if !SAID[generator.index()].swap(true, Relaxed) {
                tracing::error!(
                    "{} frame generation: {why}; the frame is presented as it is (said once; counted)",
                    generator.name()
                );
            }
            p.failures += 1;
            if p.failures >= FAILURES_TO_GIVE_UP {
                give_up(generator, format_args!("{FAILURES_TO_GIVE_UP} generations failed in a row, the last: {why}"));
            }
        }
        // The title's picture is in ours: shown from there, once.
        p.anew = true;
        p.earlier = None;
        p.show(host, Shown::Kept);
        return true;
    }
    p.failures = 0;
    p.anew = false;
    p.earlier = Some(view);
    RESETS.fetch_add(u64::from(reset), Relaxed);
    GENERATED[generator.index()].fetch_add(u64::from(each), Relaxed);
    // The first generated frame now; the others and the title's own at
    // even steps of its frame time.
    p.show(host, Shown::Generated(0));
    let step = p.interval / (each + 1);
    for k in 1..each {
        p.waiting.push_back((now + step * k, Shown::Generated(k as usize)));
    }
    if !only_generated() {
        p.waiting.push_back((now + step * each, Shown::Kept));
    }
    drop(presenting);
    WAITING.notify_one();
    true
}

/// DLSS, through Streamline: the frames generated to each of the title's
/// as last given to it (0: off); the camera of the last frame given to
/// DLSS-G; our lists (and the HUD-less picture) for the tags, which are not
/// shown by us and start no pacer.
static SL_EACH: AtomicU32 = AtomicU32::new(0);
static SL_EARLIER: Mutex<Option<View>> = Mutex::new(None);

/// C3NORT errors71: the last present DLSS-G was told on for.
static LAST_ON: Mutex<Option<Instant>> = Mutex::new(None);

/// C3NORT errors71: the presents of a stretch in which DLSS-G, told on,
/// showed under two frames a present (the stuck count's), for its WARN.
/// c3nort70play: 18 such WARNs, each first one of an episode (7 of 8) within
/// about 3 s (its 90 presents) of Streamline's "FC feedback: 1"; every
/// switch-off was followed by a present over 100 ms (the held lines'
/// `over_100_ms=1`). Which comes first is what this says.
#[derive(Clone, Copy)]
struct Stretch {
    /// Presents with one frame shown, with none; they add up to the stretch.
    one: u32,
    zero: u32,
    /// Presents told reset, and carrying the last inputs (none of their own).
    resets: u32,
    held_over: u32,
    /// The gap from the present told on before the stretch to its first,
    /// and the longest between its presents.
    gap_before_ms: f64,
    longest_gap_ms: f64,
    /// Streamline's pacing warnings (`crate::streamline::pacing`) by kind at
    /// the stretch's first present: the count, and ms since the last (-1:
    /// none yet).
    at_start: [(u64, f64); 4],
    /// C3NORT fg73: when its first present was.
    began: Option<Instant>,
    /// C3NORT errors77: of its presents, those while our window had not the focus as DLSS-G
    /// judges it (`crate::windowwatch::focused`), and whether the last one had.
    unfocused: u32,
    focused_now: bool,
}

impl Stretch {
    const fn new() -> Stretch {
        Stretch {
            one: 0,
            zero: 0,
            resets: 0,
            held_over: 0,
            gap_before_ms: 0.0,
            longest_gap_ms: 0.0,
            at_start: [(0, -1.0); 4],
            began: None,
            unfocused: 0,
            focused_now: true,
        }
    }

    /// C3NORT errors77 (`docs/topics/core3-additions.md` "Frame generation waits for steady
    /// frames"): whether the stretch is DLSS-G's own focus rule: sl.dlss_g's `shouldInterpolate`
    /// shows no generated frame while the window has not the focus ("DLSS-G disabled: window not
    /// focused"). c3nort76play (measured): each of its 19 WARNs had another program's window in
    /// front (ShareX 6, claude.exe 12, SearchHost.exe 1), each stretch ended with ours in front
    /// (19 of 19), and its 16 "interpolation state changed" pairs followed the focus.
    /// errors77-check: only where every present of the stretch was without the focus: one that began
    /// with ours in front began for another cause, which a later loss of the focus must not hide
    /// (our focus is read after Streamline's present, so its own check came first).
    fn unfocused_rule(&self) -> bool {
        self.unfocused > 0 && self.unfocused == self.one + self.zero && !self.focused_now
    }

    const KINDS: [(crate::streamline::PacingKind, &'static str); 4] = [
        (crate::streamline::PacingKind::FlipFeedback, "flip feedback"),
        // C3NORT fg73: the driver's flip feedback good again (independent flip).
        (crate::streamline::PacingKind::FlipGood, "flip good"),
        (crate::streamline::PacingKind::TimerReset, "frame timer reset"),
        (crate::streamline::PacingKind::OutOfOrder, "out of order"),
    ];

    /// One more present of the stretch (`first`: it begins one) that showed
    /// `presented` frames, `gap` after the one before.
    fn present(
        &mut self,
        first: bool,
        gap: Option<Duration>,
        presented: u32,
        reset: bool,
        held_over: bool,
        focused: bool,
    ) -> Stretch {
        // (Whole microseconds over 1e3: exact for whole milliseconds.)
        let gap_ms = gap.map_or(0.0, |g| g.as_micros() as f64 / 1e3);
        if first {
            *self = Stretch::new();
            self.began = Some(Instant::now());
            self.gap_before_ms = gap_ms;
            self.at_start = Self::KINDS.map(|(kind, _)| {
                let (count, ago) = crate::streamline::pacing(kind);
                (count, ago.map_or(-1.0, |d| d.as_secs_f64() * 1e3))
            });
        } else {
            self.longest_gap_ms = self.longest_gap_ms.max(gap_ms);
        }
        if presented == 0 {
            self.zero += 1;
        } else {
            self.one += 1;
        }
        self.resets += u32::from(reset);
        self.held_over += u32::from(held_over);
        self.unfocused += u32::from(!focused);
        self.focused_now = focused;
        *self
    }

    /// C3NORT errors76: the title's presents a second over the stretch
    /// (its presents but the first, over the time since the first): beside
    /// the monitor's refresh (`over_ours`), whether a generated frame between
    /// two of them would come closer than the display can show.
    fn rate(&self, now: Instant) -> f64 {
        let n = (self.one + self.zero).saturating_sub(1);
        match self.began.map(|t| now.duration_since(t).as_secs_f64()) {
            Some(s) if s > 0.0 && n > 0 => f64::from(n) / s,
            _ => 0.0,
        }
    }

    /// Per kind: the last before the stretch (ms before its first present)
    /// and how many came in it.
    fn pacing_words(&self) -> String {
        Self::KINDS
            .iter()
            .zip(self.at_start)
            .map(|(&(kind, name), (count, ago))| {
                let (now, _) = crate::streamline::pacing(kind);
                let before = if ago < 0.0 { "none before".to_owned() } else { format!("last {ago:.0} ms before") };
                format!("{name}: {before}, {} in it", now.saturating_sub(count))
            })
            .collect::<Vec<_>>()
            .join("; ")
    }
}

static STRETCH: Mutex<Stretch> = Mutex::new(Stretch::new());

/// Presents of one frame each in a row after which the stretch is told (a
/// WARN); DLSS-G stays on.
const SL_STUCK_AFTER: u32 = 90;

/// C3NORT errors77: what the told stretch adds while our window has not the focus
/// ([`Stretch::unfocused_rule`]).
const UNFOCUSED: &str = " (our window has not the focus: DLSS-G's own rule, sl.dlss_g's shouldInterpolate \
                         shows no generated frame then, \"DLSS-G disabled: window not focused\"; it shows two again \
                         once ours is in front)";

/// C3NORT fg73: what a present of a one-frame stretch does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Stuck {
    /// Counted.
    Count,
    /// The [`SL_STUCK_AFTER`]-th: the stretch is told, once; DLSS-G stays on.
    Tell,
}

/// C3NORT errors76 (`docs/topics/core3-additions.md` "Frame generation
/// waits for steady frames"): the `stuck`-th present of a one-frame stretch.
/// Until errors76 (Darner's, fg73) a stretch of [`SL_STUCK_AFTER`] in
/// independent flip switched DLSS-G off, to be switched on again once the
/// frames were steady (2 s), at most three times. c3nort74play (measured):
/// each of the 11 first stretches began at a spell out of independent flip
/// (the driver's NO_IFLIP: 8 "in it", 3 within 1.3-5.0 s before), each spell
/// with another window in front (ShareX's region capture, SearchHost.exe,
/// claude.exe). Of the 23 switch-offs (2 s without frame generation each),
/// 19 were switched on again within the three tries: 12 of those showed one
/// frame again for 90 presents (the next WARN's `tries` one more), 7 showed
/// two frames at least once (the next WARN's `tries` back at 1); 21 of 28
/// showed one frame again in c3nort72play. Of the 7 stretches kept on
/// (fg73's rule, out of independent flip) 3 showed two frames again by
/// themselves after 3.7-4.2 s, 4 went on into independent flip and were
/// switched off at its 90th. Neither ends a stretch reliably; the switch-off
/// costs 2 s in which DLSS-G cannot recover. So DLSS-G now stays on: the
/// stretch is told at the 90th, and its end with its length (`ms`): the
/// next play measures how long kept-on stretches last.
fn stuck_step(stuck: u32) -> Stuck {
    if stuck == SL_STUCK_AFTER { Stuck::Tell } else { Stuck::Count }
}

/// C3ERRORS (docs/topics/core3-additions.md "Errors"): the last presents
/// Streamline saw, oldest first: the frame number each carried (its Reflex
/// markers, constants and tags), what we told DLSS-G for it, and when.
static RECENT: Mutex<VecDeque<(u64, &'static str, Instant)>> = Mutex::new(VecDeque::new());

fn note_present(frame: u64, what: &'static str) {
    let mut recent = held(&RECENT);
    if recent.len() == 16 {
        recent.pop_front();
    }
    recent.push_back((frame, what, Instant::now()));
}

/// C3ERRORS: [`RECENT`] and the Reflex numbers, for Streamline's
/// "Out of order frame" (`crate::streamline`): DLSS-G skips a present whose
/// frame's fence values (frame x 6 + 1..6) have passed, a frame number it
/// has presented already.
pub(crate) fn recent_presents() -> String {
    let now = Instant::now();
    let recent = held(&RECENT);
    let list: Vec<String> = recent
        .iter()
        .map(|(frame, what, at)| format!("{frame} {what} {:.0} ms ago", now.duration_since(*at).as_secs_f64() * 1e3))
        .collect();
    format!("our last presents, oldest first: [{}]; {}", list.join(", "), crate::reflex::numbers())
}
static SL_SIDE: Mutex<Option<Presenting>> = Mutex::new(None);

/// Streamline's frame generation off, its resources kept.
fn streamline_off() {
    crate::streamline::dlssg(false, 1);
    SL_EACH.store(0, Relaxed);
    GENERATED_EACH.store(0, Relaxed);
    RUNNING.store(0, Relaxed);
    forget_inputs();
    *held(&SL_EARLIER) = None;
    crate::fgsettle::off(); // C3DLSS5
    tracing::info!("DLSS frame generation: off; the title's frames are presented as they are");
}

/// The HUD-less picture for Streamline where the title's picture is
/// stretched to the window: a render target of the window's size and
/// format, in [`PICTURE_REST`] between uses, made again when either changes.
fn sl_stretched(side: &mut Presenting, window: [u32; 2], format: DXGI_FORMAT) -> Option<ID3D12Resource> {
    static MADE: Mutex<Option<(ID3D12Resource, [u32; 2], i32)>> = Mutex::new(None);
    let mut made = held(&MADE);
    if let Some((t, w, f)) = made.as_ref()
        && *w == window
        && *f == format.0
    {
        return Some(t.clone());
    }
    let desc = D3D12_RESOURCE_DESC {
        Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE2D,
        Width: u64::from(window[0]),
        Height: window[1],
        DepthOrArraySize: 1,
        MipLevels: 1,
        Format: format,
        SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
        Flags: windows::Win32::Graphics::Direct3D12::D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET,
        ..Default::default()
    };
    let t = texture(&desc, PICTURE_REST)?;
    // The one made before may still be read by lists in flight.
    if let Some((old, _, _)) = made.replace((t.clone(), window, format.0)) {
        side.retire(Box::new(old));
    }
    Some(t)
}

/// Records the HUD-less colour of a frame, the title's picture before its
/// interface planes and our panel go over it, into `kept`, a texture of the
/// window's size: a copy, or drawn stretched where the picture has not that
/// size (`stretch`).
fn record_hudless(
    host: &Host,
    list: &ID3D12GraphicsCommandList,
    shown: &crate::resource::HostTexture,
    kept: &ID3D12Resource,
    window: [u32; 2],
    format: DXGI_FORMAT,
    stretch: bool,
) {
    // SAFETY: an open list of ours; the title's picture read where its
    // layout holds a copy's read or bracketed to where one does; our
    // picture in its state of rest, left in it.
    unsafe {
        if stretch {
            let (read, unread) = crate::barriers::bracket(shown, crate::barriers::ACCESS_SHADER_RESOURCE);
            crate::barriers::record_textures(list, &read);
            list.ResourceBarrier(&[transition(kept, PICTURE_REST, D3D12_RESOURCE_STATE_RENDER_TARGET)]);
            crate::planes::record(host, list, kept, window, format, &shown.texture, format, false);
            list.ResourceBarrier(&[transition(kept, D3D12_RESOURCE_STATE_RENDER_TARGET, PICTURE_REST)]);
            crate::barriers::record_textures(list, &unread);
        } else {
            let (read, unread) = crate::barriers::bracket(shown, crate::barriers::ACCESS_COPY_SOURCE);
            crate::barriers::record_textures(list, &read);
            list.ResourceBarrier(&[transition(kept, PICTURE_REST, D3D12_RESOURCE_STATE_COPY_DEST)]);
            list.CopyResource(kept, &shown.texture);
            list.ResourceBarrier(&[transition(kept, D3D12_RESOURCE_STATE_COPY_DEST, PICTURE_REST)]);
            crate::barriers::record_textures(list, &unread);
        }
    }
}

/// The title presents a frame with DLSS chosen, `count` frames to be
/// generated to each (0: off): its camera and inputs are given to Streamline
/// for the present the caller then makes as it always does (false: the
/// caller presents), which Streamline turns into the generated frames and
/// this one, each shown at its time. A frame without inputs (a menu, the
/// loading screen, one read back at once) has DLSS-G off for its present.
#[allow(clippy::too_many_arguments)]
fn streamline_frame(
    host: &Host,
    swap_chain: &IDXGISwapChain3,
    shown: &crate::resource::HostTexture,
    _over: &[Over],
    size: [u32; 2],
    window: [u32; 2],
    format: DXGI_FORMAT,
    plain: bool,
    count: u32,
) -> bool {
    let _zone = larp_tracy::zone!("frame generation: Streamline's inputs");
    if count != SL_EACH.load(Relaxed) {
        if count == 0 {
            streamline_off();
            return false;
        }
        SL_EACH.store(count, Relaxed);
        GENERATED_EACH.store(count, Relaxed);
        RUNNING.store(Generator::Dlss.index() as u32 + 1, Relaxed);
        // C3DLSS5: "on" is said where Streamline is first told so
        // (`crate::fgsettle::on`), once the frames are steady.
        crate::fgsettle::off();
        tracing::info!(
            generated_each = count,
            "DLSS frame generation: asked for {count} generated to each frame of the title ({}x); Streamline \
             presents and paces, from the first steady frames",
            count + 1
        );
    }
    if count == 0 {
        return false;
    }
    TITLE_FRAMES.fetch_add(1, Relaxed);
    // C3NORT fg: why it is held, every 10 s while it is (before "off: no
    // inputs", which c3nort65play met at every present).
    if !crate::fgsettle::open() {
        crate::fgsettle::say_held("DLSS");
    }
    // C3ERRORS: a present with no inputs of its own while DLSS-G is on
    // carries the last ones, reset ([`inputs_for_present`]).
    let (inputs, held_over) = inputs_for_present(held(&SUBMITTED).take(), crate::streamline::dlssg_on());
    let frame = crate::reflex::presenting_frame();
    let mut earlier = held(&SL_EARLIER);
    // C3ERRORS: a present told off after one told on: did DLSS-G show
    // frames of its own at it (its state, as of the last present)?
    let told_off = held(&OFF_FROM_ON).take();
    if let Some((told, why)) = told_off
        && let Some((_, presented, _)) = crate::streamline::dlssg_state()
        && presented >= 2
    {
        let n = OFF_YET_GENERATED.fetch_add(1, Relaxed) + 1;
        if n <= 16 {
            tracing::info!(
                "DLSS frame generation: DLSS-G showed {presented} frames at the present of frame {told}, told off ({why}); \
                 {n} so far"
            );
        }
    }
    let off = |earlier: &mut Option<View>, counter: &AtomicU64, why: &'static str| {
        counter.fetch_add(1, Relaxed);
        note_present(frame, why);
        if crate::streamline::dlssg_on() {
            *held(&OFF_FROM_ON) = Some((frame, why));
        }
        *earlier = None;
        crate::streamline::dlssg(false, count);
        false
    };
    if plain {
        return off(&mut earlier, &STEPPED_ASIDE, "off: plain");
    }
    let Some(inputs) = inputs else { return off(&mut earlier, &NO_INPUTS, "off: no inputs") };
    let Some(view) = inputs.camera.as_ref().and_then(|camera| View::of(camera, &inputs)) else {
        return off(&mut earlier, &NO_CAMERA, "off: no camera");
    };
    if frame == 0 {
        // No Reflex marker carries this present: its constants would
        // match none.
        static SAID: AtomicBool = AtomicBool::new(false);
        if !SAID.swap(true, Relaxed) {
            tracing::warn!("DLSS frame generation: a present without a Reflex frame; such frames are not generated to (said once)");
        }
        return off(&mut earlier, &FAILED[Generator::Dlss.index()], "off: no Reflex frame");
    }
    // C3DLSS5: held off until the frames are steady.
    if !crate::fgsettle::open() {
        return off(&mut earlier, &crate::fgsettle::HELD, "off: held until steady");
    }
    let reset = inputs.reset || earlier.is_none();
    let before = earlier.unwrap_or(view);
    let [right, up, forward, position] = view.axes();
    let scale = |v: f32| if v == 0.0 { 1.0 } else { v };
    let mut constants = crate::streamline::Constants::default();
    constants.view_to_clip = single(&view.to_clip);
    constants.clip_to_view = single(&view.from_clip);
    constants.clip_to_prev_clip = single(&view.clip_to_clip_of(&before));
    constants.prev_clip_to_clip = single(&before.clip_to_clip_of(&view));
    constants.jitter = inputs.jitter;
    // Streamline wants the vectors normalised (a screen's width is 1): the
    // upscaler's scale (to pixels of the vectors' texture) over that size,
    // as Darner gives it.
    constants.mvec_scale = [
        scale(inputs.vectors_scale[0]) / inputs.vectors_size[0].max(1) as f32,
        scale(inputs.vectors_scale[1]) / inputs.vectors_size[1].max(1) as f32,
    ];
    constants.position = position;
    constants.up = up;
    constants.right = right;
    constants.forward = forward;
    constants.near = view.near;
    constants.far = view.far;
    constants.fov = view.fov;
    constants.aspect = view.aspect;
    constants.depth_inverted = u8::from(inputs.depth_inverted);
    constants.camera_motion_included = 1;
    constants.motion_vectors_3d = 0;
    constants.reset = u8::from(reset);
    constants.motion_vectors_jittered = u8::from(inputs.vectors_jittered);
    if !crate::streamline::set_constants(frame, &constants) {
        return off(&mut earlier, &FAILED[Generator::Dlss.index()], "off: constants refused");
    }
    let mut side = held(&SL_SIDE);
    if side.is_none() {
        *side = Presenting::new(host, swap_chain, (window, format));
    }
    let Some(p) = side.as_mut() else { return off(&mut earlier, &FAILED[Generator::Dlss.index()], "off: no presenting side") };
    // The HUD-less colour, at the back buffer's size: the title's picture
    // before its interface planes and our panel go over it (a copy where it
    // has the window's size, drawn stretched where not). With it DLSS-G
    // leaves the interface and the panel out of what it moves.
    let hudless: Option<ID3D12Resource> = if size == window {
        p.pictures_for(size, format, 0, &[]).map(|pictures| pictures.kept.clone())
    } else {
        sl_stretched(p, window, format)
    };
    let stretch = size != window;
    let mut tagged = false;
    let ran = p.run(host, |list| {
        if let Some(kept) = &hudless {
            record_hudless(host, list, shown, kept, window, format, stretch);
        }
        let extent = |w: u32, h: u32| crate::streamline::Extent { top: 0, left: 0, width: w, height: h };
        tagged = crate::streamline::tag(
            frame,
            list,
            crate::streamline::Tag {
                texture: &inputs.copies.depth,
                state: INPUT_REST.0 as u32,
                extent: extent(inputs.render[0], inputs.render[1]),
            },
            crate::streamline::Tag {
                texture: &inputs.copies.vectors,
                state: INPUT_REST.0 as u32,
                extent: extent(inputs.vectors_size[0], inputs.vectors_size[1]),
            },
            hudless.as_ref().map(|kept| crate::streamline::Tag {
                texture: kept,
                state: PICTURE_REST.0 as u32,
                extent: extent(window[0], window[1]),
            }),
        );
    });
    p.retire(Box::new((hudless.clone(), inputs.copies.clone())));
    if !ran || !tagged {
        return off(&mut earlier, &FAILED[Generator::Dlss.index()], "off: inputs not tagged");
    }
    // C3ERRORS: Streamline's most, asked on this thread (the present's,
    // after presents of its own) before DLSS-G is first on: the menu offered
    // the layer's most until now ([`available_dlss`]).
    if DLSS_MOST.load(Relaxed) == 0
        && let Some((_, _, most)) = crate::streamline::dlssg_state()
    {
        DLSS_MOST.store(most, Relaxed);
    }
    let count = match DLSS_MOST.load(Relaxed) {
        0 => count,
        most => count.min(most.max(1)),
    };
    crate::streamline::dlssg(true, count);
    crate::fgsettle::on("DLSS", count); // C3DLSS5
    HELD_OVER.fetch_add(u64::from(held_over), Relaxed);
    note_present(
        frame,
        match (held_over, reset) {
            (true, _) => "on, the last inputs again (none of its own), reset",
            (false, true) => "on, reset",
            (false, false) => "on",
        },
    );
    *earlier = Some(view);
    RESETS.fetch_add(u64::from(reset), Relaxed);
    GENERATED[Generator::Dlss.index()].fetch_add(u64::from(count), Relaxed);
    // How DLSS-G stands (as of the last present), each frame: a change of
    // status is said at once, the rest every ten seconds or so. On, asked
    // for 2 or more, yet showing one frame a present for SL_STUCK_AFTER
    // presents in a row: the stretch is told and DLSS-G stays on (C3NORT
    // errors76, [`stuck_step`]; Darner's switch-off and on again helped in
    // none of c3nort74play's 12 tries).
    if let Some((status, presented, most)) = crate::streamline::dlssg_state() {
        // The stats' shown rate (F3) counts the frames Streamline added to the last present.
        crate::overlay::stats::presented_more(u64::from(presented.saturating_sub(1)));
        // What the menu offers and a count asked for is held to.
        DLSS_MOST.store(most, Relaxed);
        static STATUS: AtomicU32 = AtomicU32::new(0);
        if STATUS.swap(status, Relaxed) != status {
            tracing::warn!(
                status = format_args!("{status:#x}"),
                "DLSS frame generation: DLSS-G status changed (0 fine; bits: 1 resolution too low, \
                 2 Reflex not seen, 4 HDR format, 8 constants invalid, 16 GetCurrentBackBufferIndex not called)"
            );
        }
        static STUCK: AtomicU32 = AtomicU32::new(0);
        // C3NORT fg73: of the stretch's presents, the last ones in a row with the driver's
        // flip feedback good; errors76: the stretch told.
        static IN_IFLIP: AtomicU32 = AtomicU32::new(0);
        static TOLD: AtomicBool = AtomicBool::new(false);
        // C3NORT errors71: the gap since the last present told on.
        let gap = {
            let mut last = held(&LAST_ON);
            let now = Instant::now();
            last.replace(now).map(|t| now.duration_since(t))
        };
        if presented >= 2 {
            // C3NORT fg73: a stretch told ends: how long it was, and whether the presents are in
            // independent flip now.
            STUCK.store(0, Relaxed);
            if TOLD.swap(false, Relaxed) {
                let s = *held(&STRETCH);
                tracing::info!(
                    presents = s.one + s.zero,
                    unfocused = s.unfocused,
                    focused_now = crate::windowwatch::focused(),
                    one_frame = s.one,
                    no_frame = s.zero,
                    ms = format_args!("{:.0}", s.began.map_or(0.0, |t| t.elapsed().as_secs_f64() * 1e3)),
                    title_fps = format_args!("{:.1}", s.rate(Instant::now())),
                    no_iflip_now = crate::streamline::no_iflip_for().is_some(),
                    pacing = %s.pacing_words(),
                    window = %crate::windowwatch::over_ours(),
                    "DLSS frame generation: DLSS-G shows {presented} frames a present again after a stretch of one"
                );
            }
            IN_IFLIP.store(0, Relaxed);
        } else {
            let stuck = STUCK.fetch_add(1, Relaxed).saturating_add(1);
            let focused = crate::windowwatch::focused();
            let stretch = held(&STRETCH).present(stuck == 1, gap, presented, reset, held_over, focused);
            if stuck == 1 {
                IN_IFLIP.store(0, Relaxed);
                TOLD.store(false, Relaxed);
            }
            let no_iflip = crate::streamline::no_iflip_for();
            let in_iflip = match no_iflip {
                Some(_) => {
                    IN_IFLIP.store(0, Relaxed);
                    0
                }
                None => IN_IFLIP.fetch_add(1, Relaxed) + 1,
            };
            if stuck_step(stuck) == Stuck::Tell && !TOLD.swap(true, Relaxed) {
                // C3NORT errors76: told once, DLSS-G kept on ([`stuck_step`]); its end is told
                // too. What the stretch's presents were (errors71), Streamline's pacing warnings before
                // and in it, the windows over ours and the monitor's refresh beside the title's rate.
                // errors77: while our window has not the focus it is DLSS-G's own rule (an INFO).
                let text = format!(
                    "DLSS frame generation: showed one frame a present for {SL_STUCK_AFTER} presents; kept on \
                     (c3nort74play: switched off and on again it showed one frame again in 12 of 19 tries), its \
                     end told{} presents={} unfocused={} in_iflip={in_iflip} no_iflip_ms={:.0} title_fps={:.1} \
                     status={status:#x} one_frame={} no_frame={} resets={} held_over={} gap_before_ms={:.1} \
                     longest_gap_ms={:.1} pacing={} window={}",
                    if stretch.unfocused_rule() { UNFOCUSED } else { "" },
                    stretch.one + stretch.zero,
                    stretch.unfocused,
                    no_iflip.map_or(0.0, |d| d.as_secs_f64() * 1e3),
                    stretch.rate(Instant::now()),
                    stretch.one,
                    stretch.zero,
                    stretch.resets,
                    stretch.held_over,
                    stretch.gap_before_ms,
                    stretch.longest_gap_ms,
                    stretch.pacing_words(),
                    crate::windowwatch::over_ours(),
                );
                if stretch.unfocused_rule() {
                    tracing::info!("{text}");
                } else {
                    tracing::warn!("{text}");
                }
            }
        }
        static LAST: Mutex<Option<Instant>> = Mutex::new(None);
        let mut last = held(&LAST);
        if last.is_none_or(|t| t.elapsed() >= Duration::from_secs(10)) {
            *last = Some(Instant::now());
            tracing::info!(
                status = format_args!("{status:#x}"),
                presented_each = presented,
                most_generated = most,
                hudless = hudless.is_some(),
                held_over = HELD_OVER.load(Relaxed),
                off_yet_generated = OFF_YET_GENERATED.load(Relaxed),
                "DLSS frame generation: running"
            );
        }
    }
    false
}

/// C3XEFG (docs/topics/xess-frame-generation.md): our
/// lists and HUD-less picture for XeSS-FG's tags, as [`SL_SIDE`]; the next
/// frame starts its history anew; what was told for the last present; and the
/// failures in a row.
static XE_SIDE: Mutex<Option<Presenting>> = Mutex::new(None);
static XE_ANEW: AtomicBool = AtomicBool::new(true);
static XE_TOLD: AtomicU32 = AtomicU32::new(XE_NONE);
static XE_FAILURES: AtomicU32 = AtomicU32::new(0);
/// C3XELL: its presents of no game tick since the last line (among those
/// it was off for).
static XE_NO_TICK: AtomicU64 = AtomicU64::new(0);
/// C3OPEN: its presents held until the frames are steady since the last
/// line (among those it was off for).
static XE_HELD: AtomicU64 = AtomicU64::new(0);
/// C3OPEN: the flags of its swap chain for the inputs to come
/// ([`inputs_named`]).
static XE_NAMED: AtomicU32 = AtomicU32::new(XE_UNNAMED);
/// [`XE_NAMED`] before the title's first FidelityFX context: no flags of
/// XeSS-FG's.
const XE_UNNAMED: u32 = u32::MAX;
/// The version line of Intel's libraries.
static XE_VERSIONS: OnceLock<String> = OnceLock::new();

/// [`XE_TOLD`]: no present of this swap chain yet; off for it; on with the
/// history started anew (no frame is generated then); on.
const XE_NONE: u32 = 0;
const XE_OFF: u32 = 1;
const XE_RESET: u32 = 2;
const XE_ON: u32 = 3;

/// XeSS-FG's presents since the last line: by what was told for each and what
/// the library says it showed. The kinds add up to the presents.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct XeSpan {
    presents: u64,
    off: u64,
    reset: u64,
    /// Told on, and frames generated to it.
    generated: u64,
    /// Told on, and none generated.
    missed: u64,
    /// Frames shown, the title's own among them.
    shown: u64,
}

impl XeSpan {
    fn present(&mut self, told: u32, shown: u32) {
        self.presents += 1;
        self.shown += u64::from(shown);
        *match (told, shown) {
            (XE_ON, 2..) => &mut self.generated,
            (XE_ON, _) => &mut self.missed,
            (XE_RESET, _) => &mut self.reset,
            _ => &mut self.off,
        } += 1;
    }
}

/// The last frames given or left out, oldest first, for the WARN of a frame
/// none was generated to: number, what was told, the last inputs again,
/// render size, vectors' size, HUD-less picture; and what was read of its
/// present before the next: frames shown, result.
type XeGiven = (u64, &'static str, bool, [u32; 2], [u32; 2], bool, Option<(u32, i32)>);
static XE_GIVEN: Mutex<VecDeque<XeGiven>> = Mutex::new(VecDeque::new());

fn xess_given(given: XeGiven) {
    let mut all = held(&XE_GIVEN);
    if all.len() == 5 {
        all.pop_front();
    }
    all.push_back(given);
}

static XE_SPAN: Mutex<(XeSpan, Option<Instant>)> = Mutex::new((
    XeSpan { presents: 0, off: 0, reset: 0, generated: 0, missed: 0, shown: 0 },
    None,
));

/// C3OPEN (docs/topics/xess-frame-generation.md "Switching on"): the title
/// made a FidelityFX context, whose frames have such inputs. XeSS-FG's swap
/// chain is made with these flags before any frame has had inputs, behind the
/// loading picture. Told at every context: the title makes one anew at each
/// change of its settings.
pub(crate) fn inputs_named(depth_inverted: bool, vectors_jittered: bool, vectors_at_output: bool) {
    XE_NAMED.store(crate::xess::flags(depth_inverted, vectors_jittered, vectors_at_output), Relaxed);
}

/// For the host, at each present, before its swap chain is used: XeSS-FG is to
/// have the window's swap chain, made with these flags; `None`: a plain one
/// (Streamline's proxy where that is set up).
pub(crate) fn xess_wanted(host: &Host, format: DXGI_FORMAT) -> Option<u32> {
    let (generator, count) = wanted();
    if generator != Generator::Xess || count == 0 {
        crate::xess::cool();
        return None;
    }
    if !crate::xess::takes(format) {
        static SAID: AtomicBool = AtomicBool::new(false);
        if !SAID.swap(true, Relaxed) {
            tracing::warn!(format = format.0, "XeSS frame generation: does not take pictures of this format; off (said once)");
        }
        return None;
    }
    xess_flags(&host.device).unwrap_or_else(|why| {
        give_up(generator, format_args!("{why}"));
        None
    })
}

/// The flags XeSS-FG's swap chain is to have: those of the frame about to be
/// presented, or while it has no inputs those the title's context names; none
/// before the title has made one, nor until its pipelines are compiled for them,
/// which goes on beside the frames.
///
/// C3OPEN: not held until the frames are steady, which only the generating
/// waits for ([`xess_frame`]): made then, the change of swap chain held the
/// picture 2 to 3.5 s into the shown world at every start (c3xell2, c3xell3,
/// c3playcheck2, c3front4), for some 0.3 to 0.45 s as the changes of c3hunt14
/// and c3xefg2 have it. (C3HUNT: the 674 to 773 ms said of those four frames
/// had the stall watch's own taking of every thread's stack in them.)
pub(crate) fn xess_flags(device: &ID3D12Device) -> Result<Option<u32>, String> {
    let named = Some(XE_NAMED.load(Relaxed)).filter(|&flags| flags != XE_UNNAMED);
    let flags = held(&SUBMITTED)
        .as_ref()
        .map(|i| crate::xess::flags(i.depth_inverted, i.vectors_jittered, i.vectors_at_output))
        .or(named);
    if let Some(now) = crate::xess::live_flags() {
        return Ok(Some(flags.unwrap_or(now)));
    }
    let Some(flags) = flags else { return Ok(None) };
    Ok(crate::xess::warmed(device, flags)?.then_some(flags))
}

/// Its swap chain could not be made.
pub(crate) fn xess_failed(why: &str) {
    give_up(Generator::Xess, format_args!("its swap chain could not be made: {why}"));
}

/// The host is about to let its swap chain go for another kind: nothing here
/// names it or its buffers after, and no list of ours runs.
///
/// C3HUNT: FSR may be on right up to it ([`goes_on`]): it goes as where it is
/// switched off, the title's own picture that still waits shown and not let go.
/// Its pacer has nothing to show from here on; a present of its own may still
/// stand on the present queue, which the caller waits for after this.
pub(crate) fn let_go_of_swap_chain(host: &Host) {
    if SL_EACH.load(Relaxed) != 0 {
        streamline_off();
    }
    if let Some(mut p) = held(&PRESENTING).take() {
        p.catch_up(host);
        p.wait();
    }
    for side in [&SL_SIDE, &XE_SIDE] {
        if let Some(p) = held(side).take() {
            p.wait();
        }
    }
    crate::xess::enable(false);
    forget_inputs();
    XE_ANEW.store(true, Relaxed);
    XE_TOLD.store(XE_NONE, Relaxed);
    held(&XE_GIVEN).clear();
    // What it did since its last line: the time without it is not its.
    {
        let mut span = held(&XE_SPAN);
        let (did, began) = (std::mem::take(&mut span.0), span.1.take());
        if let Some(began) = began.filter(|_| did.presents != 0) {
            xess_say(did, began.elapsed().as_secs_f64().max(0.001));
        }
    }
    GENERATED_EACH.store(0, Relaxed);
    RUNNING.store(0, Relaxed);
    crate::fgsettle::off();
}

/// What the last present did, as the library says: counted, a failure said
/// once for each result, the counts every ten seconds.
fn xess_last_present() {
    let told = XE_TOLD.load(Relaxed);
    if told == XE_NONE {
        return;
    }
    let Some(status) = crate::xess::status() else { return };
    if let Some(given) = held(&XE_GIVEN).back_mut() {
        given.6 = Some((status.presented, status.result));
    }
    let more = u64::from(status.presented.saturating_sub(1));
    PRESENTED.fetch_add(u64::from(status.presented), Relaxed);
    GENERATED[Generator::Xess.index()].fetch_add(more, Relaxed);
    // The stats' shown rate (F3).
    crate::overlay::stats::presented_more(more);
    if more != 0 {
        xess_taken(); // C3HUNT
    }
    if told == XE_ON && status.presented < 2 {
        static SAID: Mutex<Vec<i32>> = Mutex::new(Vec::new());
        let mut said = held(&SAID);
        if !said.contains(&status.result) {
            said.push(status.result);
            tracing::warn!(
                result = status.result,
                presented = status.presented,
                enabled = status.enabled,
                last_given = ?held(&XE_GIVEN),
                "XeSS frame generation: no frame generated to one it was told to: {} (said once for each result; counted)",
                crate::xess::result_name(status.result)
            );
        }
    }
    let mut span = held(&XE_SPAN);
    span.0.present(told, status.presented);
    let now = Instant::now();
    let since = *span.1.get_or_insert(now);
    let seconds = now.duration_since(since).as_secs_f64();
    if seconds >= 10.0 {
        xess_say(std::mem::take(&mut span.0), seconds);
        span.1 = Some(now);
    }
}

fn xess_say(s: XeSpan, seconds: f64) {
    let (sleeps, refused) = crate::xess::take_counts();
    tracing::info!(
        presents = s.presents,
        generated = s.generated,
        reset = s.reset,
        off = s.off,
        missed = s.missed,
        no_tick = XE_NO_TICK.swap(0, Relaxed),
        held = XE_HELD.swap(0, Relaxed),
        xell_sleeps = sleeps,
        xell_refused = refused,
        title_fps = format_args!("{:.1}", s.presents as f64 / seconds),
        shown_fps = format_args!("{:.1}", s.shown as f64 / seconds),
        "XeSS frame generation: running"
    );
}

/// The title presents a frame with XeSS chosen, `count` frames to be generated
/// to each: its camera and inputs are given to XeSS-FG for the present the
/// caller then makes on its proxy as it always does, which becomes the
/// generated frame and this one, each shown at its time. A frame without
/// inputs has it off, or while it is on the last ones with a reset
/// ([`inputs_for_present`]); so has every frame until they are steady
/// (`crate::fgsettle`), though the swap chain is there from the loading screens
/// on.
#[allow(clippy::too_many_arguments)]
fn xess_frame(
    host: &Host,
    swap_chain: &IDXGISwapChain3,
    shown: &crate::resource::HostTexture,
    size: [u32; 2],
    window: [u32; 2],
    format: DXGI_FORMAT,
    plain: bool,
    count: u32,
) {
    let _zone = larp_tracy::zone!("frame generation: XeSS's inputs");
    let submitted = held(&SUBMITTED).take();
    if !crate::xess::live() {
        // Still the plain swap chain ([`xess_wanted`]).
        if !crate::fgsettle::open() {
            crate::fgsettle::HELD.fetch_add(1, Relaxed);
            crate::fgsettle::say_held("XeSS");
        }
        return;
    }
    const XESS: usize = Generator::Xess as usize;
    if generated_each() != count || running() != Some(Generator::Xess) {
        if let Err(why) = crate::xess::count(count) {
            give_up(Generator::Xess, format_args!("{why}"));
            return;
        }
        GENERATED_EACH.store(count, Relaxed);
        RUNNING.store(XESS as u32 + 1, Relaxed);
        crate::fgsettle::off();
    }
    TITLE_FRAMES.fetch_add(1, Relaxed);
    xess_last_present();
    let off = |counter: &AtomicU64| {
        counter.fetch_add(1, Relaxed);
        crate::xess::enable(false);
        XE_ANEW.store(true, Relaxed);
        XE_TOLD.store(XE_OFF, Relaxed);
        xess_given((crate::reflex::presenting_frame(), "off", false, [0; 2], [0; 2], false, None));
    };
    // Every present of a game tick carries its number, generated to or not;
    // one of none has none, and it is off for it (C3XELL:
    // `crate::xess::id`).
    let frame = crate::reflex::presenting_frame();
    let id = crate::xess::id(frame);
    XE_NO_TICK.fetch_add(u64::from(id.is_none()), Relaxed);
    if let Some(id) = id
        && let Err(why) = crate::xess::present_id(id)
    {
        return xess_frame_failed(&why, off);
    }
    // C3OPEN: the generating alone waits for steady frames, no longer the
    // swap chain ([`xess_flags`]): switched on during the load, core 2 lost the
    // device (`crate::fgsettle`).
    if !crate::fgsettle::open() {
        crate::fgsettle::say_held("XeSS");
        XE_HELD.fetch_add(1, Relaxed);
        return off(&crate::fgsettle::HELD);
    }
    let Some(id) = id.filter(|_| !plain) else { return off(&STEPPED_ASIDE) };
    let follows = crate::xess::follows(id);
    let (inputs, held_over) = inputs_for_present(submitted, crate::xess::enabled());
    let Some(inputs) = inputs else { return off(&NO_INPUTS) };
    let Some(view) = inputs.camera.as_ref().and_then(|camera| View::of(camera, &inputs)) else { return off(&NO_CAMERA) };
    let reset = !follows || inputs.reset || XE_ANEW.load(Relaxed);
    let mut side = held(&XE_SIDE);
    if side.is_none() {
        *side = Presenting::new(host, swap_chain, (window, format));
    }
    let Some(p) = side.as_mut() else { return xess_frame_failed("no fence", off) };
    let step = p.last.replace(Instant::now()).map_or(0.0, |last| last.elapsed().as_secs_f32() * 1e3);
    let hudless: Option<ID3D12Resource> = if size == window {
        p.pictures_for(size, format, 0, &[]).map(|pictures| pictures.kept.clone())
    } else {
        sl_stretched(p, window, format)
    };
    // Before the tags, and the present's number again after: what it is given
    // while it is off is not taken (c3xefg3: the first frame's present had no
    // number, -14, and none was generated to the one after it).
    let was_on = crate::xess::enabled();
    if !crate::xess::enable(true) {
        drop(side);
        return xess_frame_failed("it could not be switched on", off);
    }
    if !was_on && let Err(why) = crate::xess::present_id(id) {
        drop(side);
        return xess_frame_failed(&why, off);
    }
    let mut tagged = Ok(());
    let ran = p.run(host, |list| {
        if let Some(kept) = &hudless {
            record_hudless(host, list, shown, kept, window, format, size != window);
        }
        // Copied by it on this list: ours may be written again at once.
        tagged = crate::xess::tag(
            id,
            list,
            crate::xess::Tag { texture: &inputs.copies.depth, state: INPUT_REST, size: inputs.render },
            crate::xess::Tag { texture: &inputs.copies.vectors, state: INPUT_REST, size: inputs.vectors_size },
            hudless.as_ref().map(|kept| crate::xess::Tag { texture: kept, state: PICTURE_REST, size: window }),
        );
    });
    p.retire(Box::new((hudless.clone(), inputs.copies.clone())));
    drop(side);
    let given = if !ran { Err("a list of ours did not run".to_owned()) } else { tagged }.and_then(|()| {
        crate::xess::constants(
            id,
            &crate::xess::Constants {
                view: single(&view.from_world),
                projection: single(&view.to_clip),
                jitter: inputs.jitter,
                vectors_scale: inputs.vectors_scale.map(|v| if v == 0.0 { 1.0 } else { v }),
                reset: u32::from(reset),
                frame_ms: step,
            },
        )
    });
    if let Err(why) = given {
        return xess_frame_failed(&why, off);
    }
    crate::fgsettle::on("XeSS", count);
    XE_FAILURES.store(0, Relaxed);
    XE_ANEW.store(false, Relaxed);
    XE_TOLD.store(if reset { XE_RESET } else { XE_ON }, Relaxed);
    let told = if reset { "reset" } else { "on" };
    xess_given((frame, told, held_over, inputs.render, inputs.vectors_size, hudless.is_some(), None));
    HELD_OVER.fetch_add(u64::from(held_over), Relaxed);
    RESETS.fetch_add(u64::from(reset), Relaxed);
}

/// A frame could not be given to XeSS-FG: presented as it is, and after
/// [`FAILURES_TO_GIVE_UP`] in a row the generator is given up.
fn xess_frame_failed(why: &str, off: impl FnOnce(&AtomicU64)) {
    off(&FAILED[Generator::Xess.index()]);
    static SAID: AtomicBool = AtomicBool::new(false);
    if !SAID.swap(true, Relaxed) {
        tracing::error!("XeSS frame generation: {why}; the frame is presented as it is (said once; counted)");
    }
    if XE_FAILURES.fetch_add(1, Relaxed) + 1 >= FAILURES_TO_GIVE_UP {
        give_up(Generator::Xess, format_args!("{FAILURES_TO_GIVE_UP} frames in a row failed, the last: {why}"));
    }
}

/// The swap chain's buffers are about to be made again: nothing of ours
/// waits to be shown, and no list of ours that names a buffer still runs.
pub(crate) fn before_resize() {
    if crate::streamline::active() && SL_EACH.load(Relaxed) != 0 {
        // Off for the resize (DLSS-G presents on a thread of its own while
        // on); the next frame with inputs turns it on again.
        crate::streamline::dlssg(false, SL_EACH.load(Relaxed));
        *held(&SL_EARLIER) = None;
        if let Some(p) = held(&SL_SIDE).as_ref() {
            p.wait();
        }
    }
    // C3XEFG: its copies' lists have run; it starts anew at the new size.
    if let Some(p) = held(&XE_SIDE).as_ref() {
        p.wait();
        XE_ANEW.store(true, Relaxed);
    }
    let mut presenting = held(&PRESENTING);
    let Some(p) = presenting.as_mut() else { return };
    DROPPED.fetch_add(p.waiting.len() as u64, Relaxed);
    p.waiting.clear();
    p.anew = true;
    p.earlier = None;
    p.wait();
}

/// The thread that shows the pictures that wait, each at its time.
fn pacer() {
    crate::host::frame_thread();
    let Some(host) = crate::host::host() else { return };
    let mut presenting = held(&PRESENTING);
    loop {
        let due = presenting.as_ref().and_then(|p| p.waiting.front().map(|(at, _)| *at));
        presenting = match due {
            None => WAITING.wait(presenting).unwrap_or_else(|e| e.into_inner()),
            Some(at) => {
                let now = Instant::now();
                if at > now {
                    WAITING.wait_timeout(presenting, at - now).unwrap_or_else(|e| e.into_inner()).0
                } else {
                    if let Some(p) = presenting.as_mut()
                        && let Some((_, shown)) = p.waiting.pop_front()
                    {
                        let _zone = larp_tracy::zone!("frame generation: show a waiting picture");
                        p.show(host, shown);
                    }
                    presenting
                }
            }
        };
    }
}

/// The report's line (diagnostics builds): what was counted since the last;
/// none for a stretch it was off all through.
#[cfg(feature = "diagnostics")]
pub(crate) fn report(frames: f64) {
    static LAST: Mutex<Option<Instant>> = Mutex::new(None);
    let seconds = held(&LAST).replace(Instant::now()).map_or(0.0, |last| last.elapsed().as_secs_f64());
    if generated_each() == 0 && TITLE_FRAMES.load(Relaxed) == 0 {
        return;
    }
    let take = |v: &AtomicU64| v.swap(0, Relaxed) as f64;
    let per_second = |v: f64| if seconds > 0.0 { v / seconds } else { 0.0 };
    let [dlss, fsr, xess] = Generator::ALL.map(|g| g.index());
    let (presented, title) = (take(&PRESENTED), take(&TITLE_FRAMES));
    tracing::debug!(
        "  frame generation {}: per second {:.1} frames generated by DLSS, {:.1} by FSR and {:.1} by XeSS, {:.1} presented by \
         it, {:.1} of the title's frames; per frame of the title {:.2} input copies, {:.2} presented as they are \
         for no submitted dispatch, {:.2} for no camera, {:.2} read back at once, {:.2} failed with DLSS, \
         {:.2} with FSR and {:.2} with XeSS (generation, feature or list), {:.2} resets, {:.2} of its own pictures shown late (the \
         next frame was there), {:.2} generated pictures let go; {} inputs of lists never submitted; since the \
         start {} FSR contexts made, {} input copy pairs",
        match (running(), generated_each()) {
            (Some(generator), n) if n != 0 => format!("{} {}x", generator.name(), n + 1),
            _ => "off".to_owned(),
        },
        per_second(take(&GENERATED[dlss])),
        per_second(take(&GENERATED[fsr])),
        per_second(take(&GENERATED[xess])),
        per_second(presented),
        per_second(title),
        take(&COPIED) / frames,
        take(&NO_INPUTS) / frames,
        take(&NO_CAMERA) / frames,
        take(&STEPPED_ASIDE) / frames,
        take(&FAILED[dlss]) / frames,
        take(&FAILED[fsr]) / frames,
        take(&FAILED[xess]) / frames,
        take(&RESETS) / frames,
        take(&LATE) / frames,
        take(&DROPPED) / frames,
        UNSUBMITTED.swap(0, Relaxed),
        FEATURES.load(Relaxed),
        COPIES_MADE.load(Relaxed),
    );
}

#[cfg(test)]
#[path = "dlssfg_change_tests.rs"]
mod change_tests; // C3HUNT

#[cfg(test)]
mod tests {
    #[test]
    fn the_camera_for_ray_reconstruction_looks_along_its_third_axis() {
        // C3RR. It looks along the world's x, z up: right is -y.
        use super::{Camera, View};
        let camera = Camera {
            matrix: [[0.0, -1.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0], [-1.0, 0.0, 0.0, 0.0], [10.0, 20.0, 30.0, 1.0]],
            near: 0.1,
            far: 1000.0,
            fov_degrees: 50.0,
            aspect: 16.0 / 9.0,
        };
        let [to_view, to_clip] =
            View::of_parts(&camera, [1000.0, 0.1], 50f32.to_radians(), true).expect("the dispatch's camera").ahead();
        let through = |v: [f32; 4], m: &[[f32; 4]; 4]| -> [f32; 4] { std::array::from_fn(|c| (0..4).map(|r| v[r] * m[r][c]).sum()) };
        let near = |a: [f32; 4], b: [f32; 4]| a.iter().zip(b).all(|(a, b)| (a - b).abs() < 1e-3);
        assert!(near(through([15.0, 20.0, 30.0, 1.0], &to_view), [0.0, 0.0, 5.0, 1.0]));
        assert!(near(through([10.0, 18.0, 31.0, 1.0], &to_view), [2.0, 1.0, 0.0, 1.0]));
        // Inverted depth: 1 at the near plane, 0 at the far one; w is the distance ahead.
        for (ahead, depth) in [(0.1f32, 1.0f32), (1000.0, 0.0)] {
            let clip = through([0.0, 0.0, ahead, 1.0], &to_clip);
            assert!((clip[3] - ahead).abs() < 1e-3 && (clip[2] / clip[3] - depth).abs() < 1e-3, "{clip:?}");
        }
        assert!(View::of_parts(&camera, [1000.0, 0.1], 60f32.to_radians(), true).is_none());
    }

    #[test]
    fn turns_are_read_whole_or_not_at_all() {
        use super::turns;
        assert_eq!(turns("20:1,3"), Some((20, vec![1, 3])));
        assert_eq!(turns("15:1,0,2"), Some((15, vec![1, 0, 2])));
        for bad in ["", "20", "0:1,3", "20:", "20:1,4", "x:1"] {
            assert_eq!(turns(bad), None, "{bad}");
        }
    }

    /// C3D5: with the generation off every present lets the inputs go:
    /// the copies DLSS 5 takes are the same pair the next frame, and gone
    /// once it is off.
    #[test]
    fn the_copies_stay_while_dlss_5_takes_them() {
        use super::*;
        use crate::dlss5::{Knob, set};
        let like = |format| D3D12_RESOURCE_DESC {
            Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE2D,
            Width: 64,
            Height: 32,
            DepthOrArraySize: 1,
            MipLevels: 1,
            Format: format,
            SampleDesc: windows::Win32::Graphics::Dxgi::Common::DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            ..Default::default()
        };
        let [depth, vectors] = [
            windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_R32_FLOAT,
            windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_R16G16_FLOAT,
        ]
        .map(|f| texture(&like(f), INPUT_REST).expect("a texture on the card"));
        set(Knob::On, Some(1.0));
        let first = input_copies(&depth, &vectors).expect("copies");
        forget_inputs();
        let next = input_copies(&depth, &vectors).expect("copies");
        assert!(Arc::ptr_eq(&first, &next), "made anew though DLSS 5 takes them");
        set(Knob::On, None);
        forget_inputs();
        assert!(held(&COPIES).is_none(), "kept though nothing takes them");
    }

    /// C3XEFG: XeSS's presents by kind add up, and only one told on that
    /// showed a second frame counts as generated to.
    #[test]
    fn xess_presents_add_up_by_kind() {
        use super::{XE_OFF, XE_ON, XE_RESET, XeSpan};
        let mut s = XeSpan::default();
        for (told, shown) in [(XE_OFF, 1), (XE_RESET, 1), (XE_ON, 2), (XE_ON, 2), (XE_ON, 4), (XE_ON, 1), (XE_ON, 0)] {
            s.present(told, shown);
        }
        assert_eq!(s, XeSpan { presents: 7, off: 1, reset: 1, generated: 3, missed: 2, shown: 11 });
        assert_eq!(s.off + s.reset + s.generated + s.missed, s.presents);
    }

    /// C3ERRORS: the line a DLSS-G skip gets names the last 16
    /// presents, oldest first, with what DLSS-G was told for each.
    #[test]
    fn a_skip_names_the_last_presents() {
        for frame in 1..=20 {
            super::note_present(frame, if frame == 19 { "off: no inputs" } else { "on" });
        }
        let line = super::recent_presents();
        assert!(line.contains("[5 on "), "{line}");
        assert!(!line.contains("[4 on "), "{line}");
        assert!(line.contains("19 off: no inputs"), "{line}");
        assert!(line.contains("Reflex: last number given"), "{line}");
    }

    /// C3NORT errors71: a one-frame stretch's presents add up by kind,
    /// its first present takes the gap before it and starts anew, and the
    /// words name each pacing kind.
    #[test]
    fn a_one_frame_stretch_adds_up() {
        use std::time::Duration;
        let mut s = super::Stretch::new();
        let ms = |n: u64| Some(Duration::from_millis(n));
        s.present(true, ms(140), 1, true, false, true);
        for n in 0..89u64 {
            s.present(false, ms(30 + n % 5), u32::from(n % 10 != 0), false, n == 3, true);
        }
        let last = s.present(false, ms(20), 1, false, false, true);
        assert_eq!(last.one + last.zero, 91);
        assert_eq!(last.zero, 9);
        assert_eq!((last.resets, last.held_over), (1, 1));
        assert_eq!(last.gap_before_ms, 140.0);
        assert_eq!(last.longest_gap_ms, 34.0);
        let words = last.pacing_words();
        for kind in ["flip feedback: ", "flip good: ", "frame timer reset: ", "out of order: "] {
            assert!(words.contains(kind), "{words}");
        }
        assert!(last.began.is_some());
        // A new stretch starts from nothing.
        let again = s.present(true, None, 1, false, false, true);
        assert_eq!((again.one, again.zero, again.gap_before_ms), (1, 0, 0.0));
    }

    /// C3NORT errors77: a stretch whose presents all came while our window had not the focus is
    /// DLSS-G's own focus rule (told at INFO); one begun with ours in front (errors77-check), in front
    /// again, or always in front, is not. Its unfocused presents never exceed its presents.
    #[test]
    fn a_one_frame_stretch_without_the_focus_is_dlss_g_s_own_rule() {
        let ms = Some(std::time::Duration::from_millis(30));
        let mut s = super::Stretch::new();
        s.present(true, ms, 1, false, false, true);
        for n in 0..89 {
            s.present(false, ms, 1, false, false, n < 10);
        }
        assert_eq!((s.one + s.zero, s.unfocused), (90, 79));
        // errors77-check: begun with ours in front, it began for another cause: not the rule.
        assert!(!s.unfocused_rule());
        let mut u = super::Stretch::new();
        for n in 0..90 {
            u.present(n == 0, ms, 1, false, false, false);
        }
        assert_eq!((u.one + u.zero, u.unfocused), (90, 90));
        assert!(u.unfocused_rule());
        let s = &mut u;
        // Ours in front again at the told present: not the rule.
        let back = s.present(false, ms, 1, false, false, true);
        assert!(!back.unfocused_rule());
        assert!(back.unfocused <= back.one + back.zero);
        // In front throughout: never the rule.
        let mut f = super::Stretch::new();
        for n in 0..90 {
            f.present(n == 0, ms, 1, false, false, true);
        }
        assert!(!f.unfocused_rule() && f.unfocused == 0);
        // A new stretch forgets the last one's focus.
        let fresh = s.present(true, ms, 1, false, false, true);
        assert_eq!((fresh.unfocused, fresh.focused_now), (0, true));
        assert!(super::UNFOCUSED.contains("window not focused"));
    }

    /// C3NORT errors76: a one-frame stretch is told once, at the
    /// [`super::SL_STUCK_AFTER`]-th present, in independent flip or out of it,
    /// however long it lasts, and DLSS-G is never switched off for it
    /// (c3nort74play: 12 of 19 off/on tries showed one frame again).
    #[test]
    fn a_one_frame_stretch_is_told_once_and_kept_on() {
        use super::{SL_STUCK_AFTER as N, Stuck, stuck_step};
        let steps: Vec<Stuck> = (1..=1000u32).map(stuck_step).collect();
        assert_eq!(steps.iter().filter(|s| **s == Stuck::Tell).count(), 1);
        assert_eq!(steps[N as usize - 1], Stuck::Tell);
        // The stretch's rate: its presents but the first over the time since the first.
        let mut s = super::Stretch::new();
        s.present(true, None, 1, false, false, true);
        let began = s.began.expect("begun");
        for _ in 0..90 {
            s.present(false, Some(std::time::Duration::from_millis(25)), 1, false, false, true);
        }
        let rate = s.rate(began + std::time::Duration::from_millis(2_250));
        assert!((rate - 40.0).abs() < 1e-9, "{rate}");
        assert_eq!(super::Stretch::new().rate(began), 0.0);
    }

    /// C3ERRORS (card): a present with no inputs of its own while DLSS-G
    /// is on carries the last present's, reset, on the same copies; while off
    /// it carries none (c3bench8's "4155 off: no inputs" before the skips).
    #[test]
    fn a_present_without_inputs_while_on_takes_the_last_reset() {
        use super::*;
        use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_R16G16_FLOAT;
        let desc = D3D12_RESOURCE_DESC {
            Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE2D,
            Width: 64,
            Height: 64,
            DepthOrArraySize: 1,
            MipLevels: 1,
            Format: DXGI_FORMAT_R16G16_FLOAT,
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            ..Default::default()
        };
        let made = || texture(&desc, INPUT_REST).expect("a texture on the card");
        let copies = Arc::new(InputCopies { depth: made(), vectors: made(), made_for: [(64, 64, 0); 2] });
        let inputs = Inputs {
            copies: copies.clone(),
            render: [64, 64],
            vectors_size: [64, 64],
            vectors_scale: [1.0, 1.0],
            jitter: [0.0; 2],
            reset: false,
            planes: [0.1, 100.0],
            fov: 1.0,
            depth_inverted: true,
            vectors_jittered: false,
            vectors_at_output: false,
            camera: None,
        };
        let (own, held_over) = inputs_for_present(Some(inputs), true);
        assert!(!held_over && own.is_some_and(|i| !i.reset));
        let (again, held_over) = inputs_for_present(None, true);
        let again = again.expect("the last inputs again");
        assert!(held_over && again.reset);
        assert!(Arc::ptr_eq(&again.copies, &copies));
        let (none, held_over) = inputs_for_present(None, false);
        assert!(none.is_none() && !held_over);
    }
}
