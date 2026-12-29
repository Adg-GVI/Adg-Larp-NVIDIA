//! Reflex (NVIDIA's low latency mode): the driver holds the title's update
//! thread at the start of a game tick until the card can take the frame that
//! tick makes, so the frame's input is read as late as it can be and no
//! frame waits in the queue behind another.
//!
//! The driver needs two things from an application: a call in which it may
//! sleep, just before a frame's simulation reads its input, and markers that
//! say where a frame's simulation, its submission and its present begin and
//! end, each with the frame's number. The title has neither (a console has
//! no such driver), so the layer gives both from what it knows of the
//! title's frame:
//!
//! - The sleep and the simulation's markers stand around the title's
//!   in-game tick (`larp_game::hooks::Hooks::ingame_tick`), on its update
//!   thread: the tick runs the job graph that reads the pads, updates the
//!   game, then waits for the render thread and builds the frame's draws.
//! - The submission begins where the title's submit thread begins a frame
//!   (the origin event, [`crate::frame`]) and ends at its present; the
//!   present's markers stand around the layer's present of it. With frame
//!   generation that is where the frame is handed over: the driver puts the
//!   number on the swap chain's next present, whichever picture that shows.
//!
//! A frame's number is given at its tick and has to stand on its present,
//! which another thread makes a tick or two later. It goes there with the
//! frame, by the three places where the title hands a frame on:
//!
//! - The update thread flips the frame heaps once in the tick, when the
//!   render thread has finished the frame before and before it is let into
//!   this one ([`frame_built`]): the tick's number waits there for the
//!   render thread. A number still waiting from an earlier flip is of a
//!   frame the render thread never began.
//! - The render thread begins a frame by posting its token item to the
//!   submit thread ([`frame_posted`], `Hooks::post_frame_token`): the
//!   number joins a queue in the items' order, or with no number waiting
//!   (a frame no tick built: the loading screen) a new one does.
//! - The submit thread runs that item as the origin event and takes the
//!   queue's oldest number; the present that follows carries it.
//!
//! A tick that builds no frame (a change of the game's state) marks a
//! simulation whose number no present takes.
//!
//! The calls are NVAPI's (`nvapi64.dll`): the driver's own on Windows, and
//! under Proton dxvk-nvapi's, which hands them to vkd3d-proton's low latency
//! device (`VK_NV_low_latency2`). dxvk-nvapi numbers the frames anew in the
//! order it first sees each; vkd3d-proton takes the number 0 as none,
//! expects the presents' numbers to rise, and gives each submission the
//! lowest number of a simulation start above the last present's end. Numbers
//! from one counter, first marked at their ticks and presented in the ticks'
//! order, meet all of it; where frames of ticks and frames of none mix (into
//! and out of the loading screen) a present can come out of order, and
//! vkd3d-proton then leaves it without a number.
//!
//! The mode is asked for ([`set`]: off, on, or on with boost, which also
//! holds the card at its highest clock whatever the load) by the layer's
//! settings, at the start and from its menu while the title runs. What is
//! asked for is given to the driver by the title's thread that next comes
//! to a tick, an origin event or a present, so these calls are first made
//! where the host device is sure to be there. Under Proton NVAPI is not
//! loaded at all while the mode stays off; on Windows the driver profile
//! has loaded it before the device (`crate::nvprofile`).

use std::collections::VecDeque;
use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU64, Ordering::Relaxed};
use std::sync::{Mutex, OnceLock, PoisonError};
use std::time::Instant;

use windows::core::Interface;

/// NVAPI's functions, by their numbers for `nvapi_QueryInterface`.
const INITIALIZE: u32 = 0x0150_E828;
const SET_SLEEP_MODE: u32 = 0xAC1C_A9E0;
const SLEEP: u32 = 0x852C_D1D2;
const SET_LATENCY_MARKER: u32 = 0xD998_4C05;

/// `NV_SET_SLEEP_MODE_PARAMS_V1`.
#[repr(C)]
struct SleepMode {
    version: u32,
    low_latency: u8,
    boost: u8,
    /// The shortest frame the driver's sleep allows, 0 for no limit.
    minimum_interval_us: u32,
    use_markers: u8,
    use_min_queue_time: u8,
    reserved: [u8; 30],
}

/// `NV_LATENCY_MARKER_PARAMS_V1`.
#[repr(C)]
struct Marker {
    version: u32,
    frame: u64,
    kind: u32,
    reserved0: u64,
    reserved: [u8; 56],
}

const _: () = assert!(size_of::<SleepMode>() == 44 && size_of::<Marker>() == 88);

/// A structure's version word: its size, and version 1 above it.
pub(crate) const fn version<T>() -> u32 {
    size_of::<T>() as u32 | 1 << 16
}

/// `NV_LATENCY_MARKER_TYPE`.
#[derive(Clone, Copy)]
#[repr(u32)]
enum Kind {
    SimulationStart = 0,
    SimulationEnd = 1,
    SubmitStart = 2,
    SubmitEnd = 3,
    PresentStart = 4,
    PresentEnd = 5,
}

struct Api {
    /// The host device (it lives as long as the process), as NVAPI takes it.
    device: usize,
    set_sleep_mode: unsafe extern "C" fn(*mut c_void, *mut SleepMode) -> i32,
    sleep: unsafe extern "C" fn(*mut c_void) -> i32,
    marker: unsafe extern "C" fn(*mut c_void, *mut Marker) -> i32,
}

/// What the driver's low latency mode is asked to be.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(u8)]
pub enum Mode {
    Off = 0,
    On = 1,
    /// On, and the card held at its highest clock.
    Boost = 2,
}

/// NVAPI's calls, or why there are none; looked for when the mode is first
/// asked to be on.
static API: OnceLock<Result<Api, String>> = OnceLock::new();
/// The mode asked for, the one last given to the driver (`NONE` before the
/// first), and whether the driver has the mode on.
static WANTED: AtomicU8 = AtomicU8::new(Mode::On as u8);
static GIVEN: AtomicU8 = AtomicU8::new(NONE);
static ACTIVE: AtomicBool = AtomicBool::new(false);
const NONE: u8 = u8::MAX;

/// Asks for `mode`, from any thread at any time.
pub fn set(mode: Mode) {
    WANTED.store(mode as u8, Relaxed);
}

/// For the settings menu: how the mode stands now.
pub fn status() -> String {
    if crate::xess::live() {
        return "Intel's XeLL does its work while XeSS generates frames.".to_owned(); // C3XEFG
    }
    let wanted = WANTED.load(Relaxed);
    if GIVEN.load(Relaxed) != wanted {
        return "Given to the driver at the title's next frame.".to_owned();
    }
    match API.get() {
        Some(Err(why)) if wanted != Mode::Off as u8 => format!("Not there: {why}."),
        _ if wanted != Mode::Off as u8 && !ACTIVE.load(Relaxed) => "The driver refused the mode.".to_owned(),
        _ => String::new(),
    }
}

/// Where the calls go: Streamline's where it is set up
/// (`crate::streamline`: DLSS frame generation needs Reflex to go through
/// it), else NVAPI's.
#[derive(Clone, Copy)]
enum Backend {
    Nvapi(&'static Api),
    Streamline,
    /// C3XEFG: Intel's XeLL, while XeSS frame generation has the swap
    /// chain (`crate::xess`: it runs with no other latency system).
    Xell,
}

/// The calls while the mode is on. A change of what is asked for is given
/// to the driver first.
fn api() -> Option<Backend> {
    if crate::xess::live() {
        return Some(Backend::Xell);
    }
    let wanted = WANTED.load(Relaxed);
    if GIVEN.load(Relaxed) != wanted {
        give(wanted);
    }
    if !ACTIVE.load(Relaxed) {
        return None;
    }
    if crate::streamline::active() {
        return Some(Backend::Streamline);
    }
    API.get()?.as_ref().ok().map(Backend::Nvapi)
}

/// The frame the present being made carries (0: none), for its constants
/// (`crate::dlssfg`, with Streamline).
static PRESENTING: AtomicU64 = AtomicU64::new(0);

pub(crate) fn presenting_frame() -> u64 {
    PRESENTING.load(Relaxed)
}

/// Gives the mode asked for to the driver: one thread at a time.
#[cold]
fn give(wanted: u8) {
    static GIVING: Mutex<()> = Mutex::new(());
    let _one = GIVING.lock().unwrap_or_else(PoisonError::into_inner);
    // C3XEFG: a thread that asked right before XeLL took over.
    if GIVEN.load(Relaxed) == wanted || (crate::xess::live() && wanted != Mode::Off as u8) {
        return;
    }
    let on = wanted != Mode::Off as u8;
    if crate::streamline::active() {
        // Through Streamline, whose markers DLSS-G needs whatever the mode:
        // they are given with the mode off too.
        let given = crate::streamline::reflex_mode(u32::from(wanted));
        if given {
            tracing::info!(
                mode = ?[Mode::Off, Mode::On, Mode::Boost][usize::from(wanted.min(2))],
                "Reflex: through Streamline; the update thread sleeps before each game tick as it says"
            );
        } else {
            tracing::warn!("Reflex: Streamline refused the mode; no sleep and no markers");
        }
        ACTIVE.store(given, Relaxed);
        GIVEN.store(wanted, Relaxed);
        return;
    }
    // Off with NVAPI never loaded: nothing to tell the driver.
    let api = if on { Some(API.get_or_init(load)) } else { API.get() };
    let active = match api {
        None => false,
        Some(Err(why)) => {
            if on {
                tracing::info!("Reflex: not available: {why}");
            }
            false
        }
        Some(Ok(api)) => {
            let boost = wanted == Mode::Boost as u8;
            let mut mode = SleepMode {
                version: version::<SleepMode>(),
                low_latency: u8::from(on),
                boost: u8::from(boost),
                minimum_interval_us: 0,
                use_markers: 1,
                use_min_queue_time: 0,
                reserved: [0; 30],
            };
            // SAFETY: the host device and a structure of the version it
            // names. The mode is the device's: a swap chain made later
            // takes it.
            let status = unsafe { (api.set_sleep_mode)(api.device as *mut c_void, &mut mode) };
            if status != 0 {
                tracing::warn!(status, "Reflex: NvAPI_D3D_SetSleepMode refused the low latency mode (status -3: the driver has none)");
                false
            } else if on {
                tracing::info!(
                    boost,
                    "Reflex: low latency mode on; the update thread sleeps before each game tick for as long as the driver says"
                );
                true
            } else {
                tracing::info!("Reflex: low latency mode off");
                false
            }
        }
    };
    ACTIVE.store(active, Relaxed);
    GIVEN.store(wanted, Relaxed);
}

/// C3XEFG: XeSS frame generation has the swap chain now
/// (`crate::xess::live`): Reflex goes off, whatever is asked for.
pub(crate) fn hand_over() {
    if GIVEN.load(Relaxed) != NONE {
        give(Mode::Off as u8);
    }
}

/// C3XEFG: XeSS frame generation let the swap chain go: the mode asked
/// for is given to the driver again at the title's next frame.
///
/// The swap chain changes inside a present, whose start was marked with XeLL:
/// Streamline is told of it too, as DLSS-G finds a present's frame, and so its
/// tags, by that marker (c3xefg1, c3xefg2: the first present after XeSS said
/// "Invalid backbuffer resource extent" though its extent was tagged).
pub(crate) fn take_back() {
    GIVEN.store(NONE, Relaxed);
    let frame = presenting_frame();
    if frame != 0 && crate::streamline::active() {
        mark(Backend::Streamline, frame, Kind::PresentStart);
    }
}

/// NVAPI's one export, which takes a function's number and returns the
/// function or null.
pub(crate) type Query = unsafe extern "C" fn(u32) -> *mut c_void;

/// NVAPI (`nvapi64.dll`), loaded and initialised: its export, for this
/// module's calls and the driver profile's (`crate::nvprofile`). `Err`
/// where the library or its driver is not there.
pub(crate) fn interface() -> Result<Query, String> {
    static QUERY: OnceLock<Result<Query, String>> = OnceLock::new();
    QUERY
        .get_or_init(|| {
            use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
            let name: Vec<u16> = "nvapi64.dll\0".encode_utf16().collect();
            // SAFETY: a terminated name.
            let module = unsafe { LoadLibraryW(name.as_ptr()) };
            if module.is_null() {
                return Err("no nvapi64.dll: the card's driver is not NVIDIA's".into());
            }
            // SAFETY: a loaded module and a terminated name.
            let query = unsafe { GetProcAddress(module, c"nvapi_QueryInterface".as_ptr().cast()) }
                .ok_or("nvapi64.dll has no nvapi_QueryInterface")?;
            // SAFETY: the export is of that signature.
            let query: Query = unsafe { std::mem::transmute(query) };
            // SAFETY: as above.
            let initialize = unsafe { query(INITIALIZE) };
            if initialize.is_null() {
                return Err("NVAPI has no NvAPI_Initialize".into());
            }
            // SAFETY: NVAPI's initialisation, which takes nothing.
            let status = unsafe { std::mem::transmute::<*mut c_void, unsafe extern "C" fn() -> i32>(initialize)() };
            if status != 0 {
                return Err(format!("NvAPI_Initialize: status {status}"));
            }
            Ok(query)
        })
        .clone()
}

fn load() -> Result<Api, String> {
    let host = crate::host::host().ok_or("no host device")?;
    let query = interface()?;
    let find = |id: u32, name: &str| {
        // SAFETY: NVAPI's export ([`Query`]).
        let f = unsafe { query(id) };
        if f.is_null() { Err(format!("NVAPI has no {name}")) } else { Ok(f) }
    };
    // SAFETY: each is NVAPI's function of that number, with its signature
    // from NVAPI's header.
    let (set_sleep_mode, sleep, marker) = unsafe {
        (
            std::mem::transmute::<*mut c_void, unsafe extern "C" fn(*mut c_void, *mut SleepMode) -> i32>(find(
                SET_SLEEP_MODE,
                "NvAPI_D3D_SetSleepMode",
            )?),
            std::mem::transmute::<*mut c_void, unsafe extern "C" fn(*mut c_void) -> i32>(find(SLEEP, "NvAPI_D3D_Sleep")?),
            std::mem::transmute::<*mut c_void, unsafe extern "C" fn(*mut c_void, *mut Marker) -> i32>(find(
                SET_LATENCY_MARKER,
                "NvAPI_D3D_SetLatencyMarker",
            )?),
        )
    };
    Ok(Api { device: host.device.as_raw() as usize, set_sleep_mode, sleep, marker })
}

/// The counter the frames' numbers come from (the first is 1).
static LAST: AtomicU64 = AtomicU64::new(0);

fn number() -> u64 {
    LAST.fetch_add(1, Relaxed) + 1
}

/// The frame of the tick being run (only the update thread ticks), and the
/// last one whose heaps flipped.
static TICK: AtomicU64 = AtomicU64::new(0);
static FLIPPED: AtomicU64 = AtomicU64::new(0);

/// The frame the update thread has built and the render thread has not
/// begun, 0 for none.
static BUILT: AtomicU64 = AtomicU64::new(0);

/// A frame's number, and whether a tick gave it.
type Frame = (u64, bool);

/// Frames whose token item the render thread has posted and the submit
/// thread has not run, oldest first, and the frame the submit thread is in.
#[derive(Default)]
struct Submitting {
    posted: VecDeque<Frame>,
    current: Option<Frame>,
}

/// The render thread ends a frame only when the submit thread has made the
/// present before last (one present is in flight), so more posted frames
/// than this are of items that did not come to the origin event.
const POSTED: usize = 4;

fn submitting() -> std::sync::MutexGuard<'static, Submitting> {
    static SUBMITTING: OnceLock<Mutex<Submitting>> = OnceLock::new();
    SUBMITTING.get_or_init(Mutex::default).lock().unwrap_or_else(PoisonError::into_inner)
}

/// Since the last line: sleeps, their microseconds and the longest; presents
/// that carried a tick's number and those that carried their own; built
/// frames the render thread did not begin and posted ones the submit thread
/// did not; calls NVAPI refused.
static SLEEPS: AtomicU64 = AtomicU64::new(0);
static SLEPT_US: AtomicU64 = AtomicU64::new(0);
static LONGEST_US: AtomicU64 = AtomicU64::new(0);
static OF_A_TICK: AtomicU64 = AtomicU64::new(0);
static OF_THEIR_OWN: AtomicU64 = AtomicU64::new(0);
static NOT_BEGUN: AtomicU64 = AtomicU64::new(0);
static NOT_RUN: AtomicU64 = AtomicU64::new(0);
static REFUSED: AtomicU64 = AtomicU64::new(0);

fn mark(api: Backend, frame: u64, kind: Kind) {
    let given = match api {
        Backend::Streamline => crate::streamline::marker(kind as u32, frame),
        Backend::Xell => crate::xess::marker(kind as u32, frame),
        Backend::Nvapi(api) => {
            let mut marker = Marker { version: version::<Marker>(), frame, kind: kind as u32, reserved0: 0, reserved: [0; 56] };
            // SAFETY: the host device and a structure of the version it names.
            unsafe { (api.marker)(api.device as *mut c_void, &mut marker) == 0 }
        }
    };
    if !given {
        REFUSED.fetch_add(1, Relaxed);
    }
}

/// The title's update thread is about to run a game tick: the driver's
/// sleep, then the simulation of a new frame begins.
pub fn tick_begin() {
    crate::sixty::tick_begin(); // C3SIXTY
    let Some(api) = api() else { return };
    // Numbered first: Streamline's sleep is for the frame about to begin.
    let frame = number();
    {
        let _zone = larp_tracy::zone!("Reflex: the driver's sleep before the game tick");
        let before = Instant::now();
        let slept_ok = match api {
            Backend::Streamline => crate::streamline::reflex_sleep(frame),
            Backend::Xell => crate::xess::sleep(frame),
            // SAFETY: the host device.
            Backend::Nvapi(api) => unsafe { (api.sleep)(api.device as *mut c_void) == 0 },
        };
        if !slept_ok {
            REFUSED.fetch_add(1, Relaxed);
        }
        let slept = before.elapsed().as_micros() as u64;
        crate::sixty::reflex_slept(slept); // C3SIXTY
        SLEEPS.fetch_add(1, Relaxed);
        SLEPT_US.fetch_add(slept, Relaxed);
        LONGEST_US.fetch_max(slept, Relaxed);
    }
    TICK.store(frame, Relaxed);
    mark(api, frame, Kind::SimulationStart);
}

/// The game tick [`tick_begin`] opened has returned.
pub fn tick_end() {
    crate::sixty::tick_end(); // C3SIXTY
    let frame = TICK.swap(0, Relaxed);
    if frame != 0
        && let Some(api) = api()
    {
        mark(api, frame, Kind::SimulationEnd);
    }
}

/// The update thread flips the frame heaps: the tick it is in has a frame
/// for the render thread. Outside a tick (the title's start and end) and at
/// a tick's second flip, nothing.
pub fn frame_built() {
    let frame = TICK.load(Relaxed);
    if frame != 0 && FLIPPED.swap(frame, Relaxed) != frame && BUILT.swap(frame, Relaxed) != 0 {
        NOT_BEGUN.fetch_add(1, Relaxed);
    }
}

/// The render thread posts a frame's token item, with the token the frame's
/// record has: 0 for a new frame, whose item the submit thread runs as the
/// origin event. A record that has its token is shown again with no origin
/// event; its present takes a number of its own.
pub fn frame_posted(token: u64) {
    let built = BUILT.swap(0, Relaxed);
    if token != 0 {
        NOT_BEGUN.fetch_add(u64::from(built != 0), Relaxed);
        return;
    }
    if !ACTIVE.load(Relaxed) && !crate::xess::live() {
        return;
    }
    let frame = if built != 0 { (built, true) } else { (number(), false) };
    let mut submitting = submitting();
    submitting.posted.push_back(frame);
    while submitting.posted.len() > POSTED {
        submitting.posted.pop_front();
        NOT_RUN.fetch_add(1, Relaxed);
    }
}

/// The title's submit thread begins a frame at the origin event: the oldest
/// posted one, or with none posted one of its own.
pub(crate) fn submit_begin() {
    let Some(api) = api() else { return };
    let frame = {
        let mut submitting = submitting();
        let frame = submitting.posted.pop_front().unwrap_or_else(|| (number(), false));
        submitting.current = Some(frame);
        frame.0
    };
    mark(api, frame, Kind::SubmitStart);
}

/// The title presents: the frame its submission ends and its present
/// begins with, for [`present_end`]; 0 without the mode.
pub(crate) fn present_begin() -> u64 {
    let Some(api) = api() else { return 0 };
    let (submitted, ticked) = submitting().current.take().unwrap_or_else(|| (number(), false));
    if ticked { &OF_A_TICK } else { &OF_THEIR_OWN }.fetch_add(1, Relaxed);
    mark(api, submitted, Kind::SubmitEnd);
    let frame = match api {
        // C3XELL: its numbers are its own (`crate::xess::id`), in the
        // ticks' order: one put in this frame's place would have none there.
        Backend::Xell => {
            PRESENTED.fetch_max(submitted, Relaxed);
            submitted
        }
        _ => after_the_last(submitted),
    };
    mark(api, frame, Kind::PresentStart);
    PRESENTING.store(frame, Relaxed);
    frame
}

/// C3ERRORS (docs/topics/core3-additions.md "Errors"): the last
/// present's frame number, and presents that came with a number not above
/// it.
static PRESENTED: AtomicU64 = AtomicU64::new(0);
static RENUMBERED: AtomicU64 = AtomicU64::new(0);

/// C3ERRORS: the Reflex numbers as they stand, for a DLSS-G skip's line
/// (`crate::dlssfg::recent_presents`).
pub(crate) fn numbers() -> String {
    format!(
        "Reflex: last number given {}, last present's {}, the tick's {}, presents renumbered {}",
        LAST.load(Relaxed),
        PRESENTED.load(Relaxed),
        TICK.load(Relaxed),
        RENUMBERED.load(Relaxed)
    )
}

/// The number a present carries: `frame`, or the one after the last
/// present's when `frame` is not above it ([`renumber`]). A record shown
/// again presents with a number of its own, taken then; a tick numbered
/// before it and posted after presents with the lower number. DLSS-G gives
/// each frame number its own fence values (`dlfgPresent.cpp` `presentFrame`,
/// sl.dlss_g 2.14.16 at 0x180048a9f: frame × 6 + 6 against the fence's last
/// value) and skips a present whose values have passed:
/// "Out of order frame - will skip the present" (c3bench5, twice at 74 s).
fn after_the_last(frame: u64) -> u64 {
    let (given, renumbered) = renumber(frame, &PRESENTED, &LAST);
    if renumbered {
        let n = RENUMBERED.fetch_add(1, Relaxed) + 1;
        if n <= 16 || n.is_multiple_of(100) {
            tracing::info!(
                "Reflex: a present came with frame number {frame}, not above the last present's {}; it carries \
                 {given}, the ticks from now numbered past the frames in flight (DLSS-G skips a present whose \
                 number is not new; {n} so far)",
                given - 1
            );
        }
    }
    given
}

/// Frames that can stand between a tick's number and its present: those
/// posted ([`POSTED`]), the one the submit thread is in, and the tick being
/// run.
const IN_FLIGHT: u64 = POSTED as u64 + 2;

/// C3NORT fg (docs/topics/core3-additions.md "Errors (C3ERRORS)"):
/// `frame`, or where it is not above the last present's (`presented`) the
/// number after that one, with the counter put past the frames in flight
/// ([`IN_FLIGHT`]), so that every tick begun from then on is numbered above
/// what those frames present with, and renumbering ends with them. Taking
/// the counter's next number instead (to d79bd5e) put each renumbered
/// present above the ticks in flight, whose presents then all came below it:
/// c3nort65play renumbered every present from 52 s to its end (34,400), the
/// ticks' numbers 2 apart. True: renumbered.
fn renumber(frame: u64, presented: &AtomicU64, counter: &AtomicU64) -> (u64, bool) {
    let last = presented.load(Relaxed);
    let (given, renumbered) = if frame > last { (frame, false) } else { (last + 1, true) };
    if renumbered {
        counter.fetch_max(given + IN_FLIGHT, Relaxed);
    }
    presented.store(given, Relaxed);
    (given, renumbered)
}

/// The present [`present_begin`] opened has been made.
pub(crate) fn present_end(frame: u64) {
    PRESENTING.store(0, Relaxed);
    if frame != 0
        && let Some(api) = api()
    {
        mark(api, frame, Kind::PresentEnd);
    }
}

/// The log's line of what was counted since the last, while the mode is on.
pub(crate) fn line() {
    let xell = crate::xess::live(); // C3XEFG
    if !ACTIVE.load(Relaxed) && !xell {
        return;
    }
    let sleeps = SLEEPS.swap(0, Relaxed);
    let slept = SLEPT_US.swap(0, Relaxed);
    tracing::debug!(
        "{} since the last line: {} sleeps before a game tick, {:.1} ms on average, the longest {:.1} ms; presents with a tick's frame number {} and with one of their own {}; built frames the render thread did not begin {} and posted ones the submit thread did not {}; calls refused {}",
        if xell { "XeLL" } else { "Reflex" },
        sleeps,
        slept as f64 / 1e3 / sleeps.max(1) as f64,
        LONGEST_US.swap(0, Relaxed) as f64 / 1e3,
        OF_A_TICK.swap(0, Relaxed),
        OF_THEIR_OWN.swap(0, Relaxed),
        NOT_BEGUN.swap(0, Relaxed),
        NOT_RUN.swap(0, Relaxed),
        REFUSED.swap(0, Relaxed),
    );
}

/// Tests that take numbers, one at a time: the counters are the process's.
#[cfg(test)]
pub(crate) static NUMBERING: Mutex<()> = Mutex::new(());

/// C3MENU3: for the F3 stats: which latency mode is in force and whether it is on ("Reflex on"); `None` where the
/// card has none.
pub(crate) fn in_force() -> Option<(&'static str, bool)> {
    if crate::xess::live() {
        return Some(("XeLL on", true));
    }
    interface().ok()?;
    Some(match (ACTIVE.load(Relaxed), WANTED.load(Relaxed)) {
        (true, w) if w == Mode::Boost as u8 => ("Reflex + boost", true),
        (true, w) if w == Mode::On as u8 => ("Reflex on", true),
        _ => ("Reflex off", false),
    })
}

/// `NvAPI_D3D_GetLatency`.
const GET_LATENCY: u32 = 0x1A58_7F9C;

/// A frame of `NV_LATENCY_RESULT_PARAMS_V1`: when each of its stages began and ended, microseconds.
#[repr(C)]
#[derive(Clone, Copy)]
struct FrameReport {
    frame: u64,
    input_sample: u64,
    simulation: [u64; 2],
    submit: [u64; 2],
    present: [u64; 2],
    driver: [u64; 2],
    queue: [u64; 2],
    card: [u64; 2],
    card_active_us: u32,
    card_frame_us: u32,
    camera_constructed: u64,
    cross_adapter_copy_us: u32,
    generated_us: u32,
    reserved: [u8; 104],
}

/// `NV_LATENCY_RESULT_PARAMS_V1`: the last 64 frames, the newest last; zeroes where the driver has no whole 64.
#[repr(C)]
struct LatencyResult {
    version: u32,
    frames: [FrameReport; 64],
    reserved: [u8; 32],
}

const _: () = assert!(size_of::<FrameReport>() == 240 && size_of::<LatencyResult>() == 15_400);

/// The stages of [`latency`], as the F3 stats name them.
pub(crate) const STAGES: [&str; 6] = ["Sim", "Submit", "Present", "Driver", "Queue", "GPU"];

/// C3MENU3: from the start of a frame's simulation to the card's end of it, as the driver measured the last frames
/// by the markers given it: the milliseconds each of [`STAGES`] adds, on average. The stages overlap (the driver works
/// while the title still submits), so each is counted from the latest end before it: they add up to the whole. `None`
/// on another maker's card, while XeLL has the frames, and while the driver has no whole report.
pub(crate) fn latency() -> Option<[f64; 6]> {
    if crate::xess::live() {
        return None;
    }
    let (status, result) = report(crate::host::host()?.device.as_raw())?;
    if status == 0 { mean_stages(&result.frames) } else { None }
}

/// The driver's report for `device`, and its status (0: it is one).
fn report(device: *mut c_void) -> Option<(i32, Box<LatencyResult>)> {
    type Get = unsafe extern "C" fn(*mut c_void, *mut LatencyResult) -> i32;
    static GET: OnceLock<Option<Get>> = OnceLock::new();
    let get = (*GET.get_or_init(|| {
        let query = interface().ok()?;
        // SAFETY: NVAPI's export ([`Query`]); the function of that number has that signature.
        unsafe { std::mem::transmute::<*mut c_void, Option<Get>>(query(GET_LATENCY)) }
    }))?;
    // SAFETY: plain numbers.
    let mut result: Box<LatencyResult> = unsafe { Box::new(std::mem::zeroed()) };
    result.version = version::<LatencyResult>();
    // SAFETY: a live device of the caller's and a structure of the version it names.
    let status = unsafe { get(device, &mut *result) };
    Some((status, result))
}

/// The mean of the stages over the newest quarter of the reports that are whole.
fn mean_stages(frames: &[FrameReport]) -> Option<[f64; 6]> {
    let mut sum = [0.0; 6];
    let mut n = 0u32;
    for f in frames.iter().rev().take(16) {
        let begun = f.simulation[0];
        let ends = [f.simulation[1], f.submit[1], f.present[1], f.driver[1], f.queue[1], f.card[1]];
        // (A report a second long is of a loading screen or a stopped window.)
        if f.frame == 0 || begun == 0 || f.card[1] <= begun || f.card[1] - begun > 1_000_000 {
            continue;
        }
        let mut at = begun;
        for (sum, end) in sum.iter_mut().zip(ends) {
            let to = end.clamp(at, f.card[1]);
            *sum += (to - at) as f64 / 1e3;
            at = to;
        }
        n += 1;
    }
    (n > 0).then(|| sum.map(|s| s / f64::from(n)))
}

#[cfg(test)]
mod tests {
    /// C3MENU3: the driver takes the latency report's structure for one of its own; for a device that was given no
    /// markers it has no frame to tell of.
    #[test]
    fn the_driver_knows_the_latency_report() {
        use windows::core::Interface;
        /// `NVAPI_INCOMPATIBLE_STRUCT_VERSION`.
        const WRONG: i32 = -9;
        let card = crate::ported::testcard::Card::new();
        let Some((status, report)) = super::report(card.device.as_raw()) else { return };
        println!("status {status}");
        assert_ne!(status, WRONG);
        assert_eq!(super::mean_stages(&report.frames), None);
    }

    /// C3MENU3: the stages add up to the frame's whole latency, though they overlap; a report without a frame is
    /// left out.
    #[test]
    fn the_latencys_stages_make_up_the_whole() {
        // SAFETY: plain numbers.
        let empty: super::FrameReport = unsafe { std::mem::zeroed() };
        assert_eq!(super::mean_stages(&[empty; 64]), None);
        let mut f = empty;
        f.frame = 7;
        f.simulation = [1_000_000, 1_014_000];
        f.submit = [1_010_000, 1_035_000];
        f.present = [1_035_000, 1_035_400];
        f.driver = [1_012_000, 1_034_000]; // done before the present: adds nothing
        f.queue = [1_030_000, 1_080_000];
        f.card = [1_080_000, 1_105_000];
        let mut all = [empty; 64];
        all[62] = f;
        all[63] = f;
        let stages = super::mean_stages(&all).unwrap();
        assert_eq!(stages, [14.0, 21.0, 0.4, 0.0, 44.6, 25.0]);
        assert!((stages.iter().sum::<f64>() - 105.0).abs() < 1e-9);
    }

    /// C3ERRORS: a present's number never goes back: a lower or equal
    /// one is given a new number above the last (DLSS-G skips the present
    /// otherwise: "Out of order frame").
    #[test]
    fn a_present_number_never_goes_back() {
        let _one = super::NUMBERING.lock().unwrap_or_else(super::PoisonError::into_inner);
        let first = super::after_the_last(super::number() + 10);
        let renumbered = super::RENUMBERED.load(super::Relaxed);
        let lower = super::after_the_last(first - 3);
        assert!(lower > first, "{lower} after {first}");
        let same = super::after_the_last(lower);
        assert!(same > lower, "{same} after {lower}");
        assert_eq!(super::RENUMBERED.load(super::Relaxed), renumbered + 2);
        let next = super::number() + 1;
        assert_eq!(super::after_the_last(next), next);
    }

    /// C3NORT fg: after one present out of order, renumbering ends once
    /// the frames in flight are presented (to d79bd5e every present after it
    /// was renumbered: 349 of the next 350 in this loop).
    #[test]
    fn renumbering_ends_with_the_frames_in_flight() {
        use std::sync::atomic::AtomicU64;
        let (counter, presented) = (AtomicU64::new(0), AtomicU64::new(0));
        let number = || counter.fetch_add(1, super::Relaxed) + 1;
        let mut in_flight = std::collections::VecDeque::new();
        let mut renumbered = Vec::new();
        for step in 0..400u64 {
            in_flight.push_back(number()); // a tick, 3 frames ahead of its present
            let frame = match step {
                50 => number(), // a present of its own (the loading screen, a record shown again)
                _ if in_flight.len() > 3 => in_flight.pop_front().unwrap(),
                _ => continue,
            };
            let before = presented.load(super::Relaxed);
            let (given, again) = super::renumber(frame, &presented, &counter);
            assert!(given > before, "{given} after {before}");
            if again {
                renumbered.push(step);
            }
        }
        assert!(
            !renumbered.is_empty() && renumbered.iter().all(|&s| s <= 50 + super::IN_FLIGHT),
            "{renumbered:?}"
        );
    }
}