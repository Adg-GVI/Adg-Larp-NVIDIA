//! C3XEFG: Intel XeSS frame generation (XeSS-FG): the third of
//! [`crate::dlssfg`]'s generators, with Intel's low latency library (XeLL),
//! which it does not run without
//! (docs/topics/xess-frame-generation.md).
//!
//! Intel's two libraries (`libxess_fg.dll`, `libxell.dll`, from the folder
//! `LARP_XESS_PATH` names) are loaded and called by function pointer, as they
//! come: nothing of Intel's is part of this program. The calls and structures
//! are the public ones of the SDK's headers (3.0.2: `xefg_swapchain.h`,
//! `xefg_swapchain_d3d12.h`, `xefg_swapchain_debug.h`, `xell.h`), the order of
//! the calls that of its developer guide.
//!
//! XeSS-FG shows the frames itself: it owns the window's swap chain
//! ([`Chain`]) and gives the caller a proxy of it, whose Present becomes the
//! generated frame and the caller's own, each shown at its time. It shares the
//! window with no other frame generation, so the host makes its swap chain
//! again when this generator comes on and when it goes
//! (`crate::host::Host::present`), and Reflex is off while it is on
//! (`crate::reflex`: its sleep and its markers go to XeLL then).
//!
//! On a card that is not Intel's it generates one frame to each (2x): what the
//! library says ([`most`]) is what is offered.

use std::collections::VecDeque;
use std::ffi::{CStr, c_char, c_void};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering::Relaxed};
use std::sync::{Mutex, MutexGuard, OnceLock, PoisonError};
use std::time::Instant;

use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Direct3D12::{
    D3D12_RESOURCE_STATES, ID3D12CommandQueue, ID3D12Device, ID3D12GraphicsCommandList, ID3D12Resource,
};
use windows::Win32::Graphics::Dxgi::Common::{
    DXGI_FORMAT, DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_FORMAT_R8G8B8A8_UNORM, DXGI_FORMAT_R10G10B10A2_UNORM,
};
use windows::Win32::Graphics::Dxgi::{DXGI_SWAP_CHAIN_DESC1, IDXGIFactory2, IDXGISwapChain3};
use windows::core::{GUID, Interface};

type Handle = *mut c_void;

/// `xefg_swapchain_init_flags_t`.
const INVERTED_DEPTH: u32 = 1 << 0;
const HIGH_RES_VECTORS: u32 = 1 << 2;
const JITTERED_VECTORS: u32 = 1 << 4;

/// `xefg_swapchain_resource_type_t`.
const HUDLESS: u32 = 0;
const DEPTH: u32 = 1;
const VECTORS: u32 = 2;

/// `XEFG_SWAPCHAIN_RV_ONLY_NOW`: copied on the list the tag is given.
const ONLY_NOW: u32 = 1;

/// `xefg_swapchain_result_t`: compiling still.
const IN_PROGRESS: i32 = -9;

/// `XEFG_SWAPCHAIN_LOGGING_LEVEL_WARNING` (XeLL's has the same number).
const LOG_WARNINGS: u32 = 2;

/// `xefg_swapchain_frame_constant_data_t`.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Constants {
    /// Rows; a vector is a row to a matrix's left (translation in the fourth
    /// row), without jitter.
    pub view: [[f32; 4]; 4],
    pub projection: [[f32; 4]; 4],
    pub jitter: [f32; 2],
    /// From what the texture holds to pixels of it.
    pub vectors_scale: [f32; 2],
    pub reset: u32,
    pub frame_ms: f32,
}

/// `xefg_swapchain_properties_t`.
#[repr(C)]
#[derive(Default)]
struct Properties {
    descriptors: u32,
    buffer_heap: u64,
    texture_heap: u64,
    constants: u64,
    most_generated: u32,
}

/// `xefg_swapchain_present_status_t`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Status {
    /// Frames the last Present showed, the caller's own among them.
    pub presented: u32,
    /// `xefg_swapchain_result_t` of its generation.
    pub result: i32,
    pub enabled: u32,
}

/// `xefg_swapchain_d3d12_init_params_t`.
#[repr(C)]
struct InitParams {
    application_swap_chain: *mut c_void,
    flags: u32,
    most_generated: u32,
    creation_nodes: u32,
    visible_nodes: u32,
    buffer_heap: *mut c_void,
    buffer_heap_offset: u64,
    texture_heap: *mut c_void,
    texture_heap_offset: u64,
    pipeline_library: *mut c_void,
    ui_mode: u32,
}

/// `xefg_swapchain_d3d12_resource_data_t`.
#[repr(C)]
struct ResourceData {
    kind: u32,
    validity: u32,
    base: [u32; 2],
    size: [u32; 2],
    resource: *mut c_void,
    state: u32,
}

/// `xell_sleep_params_t`: the bits are low latency (1) and boost (2).
#[repr(C)]
struct SleepParams {
    minimum_interval_us: u32,
    bits: u32,
}

/// `xefg_swapchain_version_t` and `xell_version_t`.
#[repr(C)]
#[derive(Default)]
struct Version([u16; 4]);

// The headers' layouts on x64.
const _: () = {
    assert!(size_of::<Constants>() == 152);
    assert!(size_of::<Properties>() == 40);
    assert!(size_of::<Status>() == 12);
    assert!(size_of::<InitParams>() == 72);
    assert!(size_of::<ResourceData>() == 40);
    assert!(size_of::<SleepParams>() == 8);
};

type FgLog = unsafe extern "C" fn(*const c_char, u32, *mut c_void);
type LlLog = unsafe extern "C" fn(*const c_char, u32);

macro_rules! calls {
    ($($field:ident = $name:literal : fn($($arg:ty),*);)*) => {
        /// The two libraries' calls, by their exports' names.
        struct Api { $($field: unsafe extern "C" fn($($arg),*) -> i32,)* }

        impl Api {
            /// From the loaded libraries: each call from the one that has it.
            fn find(modules: [usize; 2]) -> Result<Api, String> {
                use windows_sys::Win32::System::LibraryLoader::GetProcAddress;
                let find = |name: &CStr| {
                    modules
                        .iter()
                        // SAFETY: a loaded module and a terminated name.
                        .find_map(|&m| unsafe { GetProcAddress(m as _, name.as_ptr().cast()) })
                        .map(|f| f as usize)
                        .ok_or_else(|| format!("Intel's libraries have no {}", name.to_string_lossy()))
                };
                // SAFETY: each is the export of that name, of the headers' signature.
                Ok(unsafe { Api { $($field: std::mem::transmute::<usize, unsafe extern "C" fn($($arg),*) -> i32>(find($name)?),)* } })
            }
        }
    };
}

calls! {
    fg_version = c"xefgSwapChainGetVersion": fn(*mut Version);
    fg_create = c"xefgSwapChainD3D12CreateContext": fn(*mut c_void, *mut Handle);
    fg_destroy = c"xefgSwapChainDestroy": fn(Handle);
    fg_log = c"xefgSwapChainSetLoggingCallback": fn(Handle, u32, FgLog, *mut c_void);
    fg_latency = c"xefgSwapChainSetLatencyReduction": fn(Handle, Handle);
    fg_properties = c"xefgSwapChainGetProperties": fn(Handle, *mut Properties);
    fg_build = c"xefgSwapChainD3D12BuildPipelines": fn(Handle, *mut c_void, u8, u32);
    fg_build_status = c"xefgSwapChainGetPipelineBuildStatus": fn(Handle);
    fg_init = c"xefgSwapChainD3D12InitFromSwapChainDesc": fn(Handle, *mut c_void, *const DXGI_SWAP_CHAIN_DESC1, *const c_void, *mut c_void, *mut c_void, *const InitParams);
    fg_swap_chain = c"xefgSwapChainD3D12GetSwapChainPtr": fn(Handle, *const GUID, *mut *mut c_void);
    fg_count = c"xefgSwapChainSetNumInterpolatedFrames": fn(Handle, u32);
    fg_enable = c"xefgSwapChainSetEnabled": fn(Handle, u32);
    fg_tag = c"xefgSwapChainD3D12TagFrameResource": fn(Handle, *mut c_void, u32, *const ResourceData);
    fg_constants = c"xefgSwapChainTagFrameConstants": fn(Handle, u32, *const Constants);
    fg_present_id = c"xefgSwapChainSetPresentId": fn(Handle, u32);
    fg_status = c"xefgSwapChainGetLastPresentStatus": fn(Handle, *mut Status);
    fg_debug = c"xefgSwapChainEnableDebugFeature": fn(Handle, u32, u32, *mut c_void);
    ll_version = c"xellGetVersion": fn(*mut Version);
    ll_create = c"xellD3D12CreateContext": fn(*mut c_void, *mut Handle);
    ll_log = c"xellSetLoggingCallback": fn(Handle, u32, LlLog);
    ll_mode = c"xellSetSleepMode": fn(Handle, *const SleepParams);
    ll_sleep = c"xellSleep": fn(Handle, u32);
    ll_marker = c"xellAddMarkerData": fn(Handle, u32, u32);
}

fn held<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// A result as the headers name it.
pub(crate) fn result_name(result: i32) -> &'static str {
    match result {
        0 => "success",
        2 => "warning: old driver",
        3 => "warning: too few frames",
        4 => "warning: frame ids do not match",
        5 => "warning: no present status",
        6 => "warning: resource sizes do not match",
        -1 => "device not supported",
        -2 => "driver not supported",
        -3 => "not initialised",
        -4 => "invalid argument",
        -5 => "out of card memory",
        -6 => "device error",
        -7 => "not implemented",
        -8 => "invalid context",
        -9 => "operation in progress",
        -10 => "not supported",
        -11 => "library not loaded",
        -12 => "input resources do not match",
        -13 => "incorrect output resources",
        -14 => "incorrect input resources",
        -15 => "latency reduction not supported",
        -16 => "a latency reduction function is missing",
        -17 => "a Windows call failed",
        -18 => "invalid DXGI call",
        -19 => "a pointer is still in use",
        -20 => "invalid descriptor heap",
        -21 => "wrong call order",
        _ => "unknown",
    }
}

/// `result` of `call`: an error's words for a negative one (a positive one is
/// a warning, the headers say: said once a call and result).
fn check(call: &'static str, result: i32) -> Result<(), String> {
    if result > 0 {
        static SAID: Mutex<Vec<(&'static str, i32)>> = Mutex::new(Vec::new());
        let mut said = held(&SAID);
        if !said.contains(&(call, result)) {
            said.push((call, result));
            tracing::warn!("XeSS frame generation: {call}: {} ({result}; said once)", result_name(result));
        }
    }
    if result >= 0 { Ok(()) } else { Err(format!("{call}: {} ({result})", result_name(result))) }
}

/// What the libraries say of themselves (warnings and errors), each text once.
fn log(library: &str, message: *const c_char, level: u32) {
    if message.is_null() {
        return;
    }
    // SAFETY: a terminated text of the library's, alive for the call.
    let text = unsafe { CStr::from_ptr(message) }.to_string_lossy().trim().to_owned();
    static SAID: Mutex<Vec<String>> = Mutex::new(Vec::new());
    {
        let mut said = held(&SAID);
        if said.len() >= 64 || said.contains(&text) {
            return;
        }
        said.push(text.clone());
    }
    if level > LOG_WARNINGS {
        tracing::error!("{library}: {text} (said once)");
    } else {
        tracing::warn!("{library}: {text} (said once)");
    }
}

unsafe extern "C" fn fg_logged(message: *const c_char, level: u32, _: *mut c_void) {
    log("XeSS frame generation", message, level);
}

unsafe extern "C" fn ll_logged(message: *const c_char, level: u32) {
    log("XeLL", message, level);
}

static API: OnceLock<Result<Api, String>> = OnceLock::new();

fn api() -> Result<&'static Api, String> {
    API.get_or_init(load).as_ref().map_err(Clone::clone)
}

fn load() -> Result<Api, String> {
    use windows_sys::Win32::System::LibraryLoader::{LOAD_WITH_ALTERED_SEARCH_PATH, LoadLibraryExW};
    let folder = std::env::var("LARP_XESS_PATH")
        .ok()
        .filter(|p| !p.trim().is_empty())
        .ok_or("LARP_XESS_PATH unset (the folder of libxess_fg.dll and libxell.dll)")?;
    let open = |name: &str| {
        let path = format!(r"{}\{name}", folder.trim_end_matches(['\\', '/']));
        let wide: Vec<u16> = path.encode_utf16().chain(Some(0)).collect();
        // SAFETY: a terminated path.
        let module = unsafe { LoadLibraryExW(wide.as_ptr(), std::ptr::null_mut(), LOAD_WITH_ALTERED_SEARCH_PATH) };
        if module.is_null() {
            Err(format!("{path} could not be loaded ({})", std::io::Error::last_os_error()))
        } else {
            Ok(module as usize)
        }
    };
    Api::find([open("libxess_fg.dll")?, open("libxell.dll")?])
}

/// XeLL's context: one for the process, never destroyed (XeSS-FG's contexts
/// must go before it, and other threads mark frames with it at any time).
static LATENCY: OnceLock<Result<usize, String>> = OnceLock::new();

fn latency(api: &Api, device: &ID3D12Device) -> Result<Handle, String> {
    LATENCY
        .get_or_init(|| {
            let mut context: Handle = std::ptr::null_mut();
            // SAFETY: the host device and where the context goes; then our callback.
            unsafe {
                check("xellD3D12CreateContext", (api.ll_create)(device.as_raw(), &mut context))?;
                if context.is_null() {
                    return Err("XeLL gave no context".to_owned());
                }
                let _ = check("xellSetLoggingCallback", (api.ll_log)(context, LOG_WARNINGS, ll_logged));
            }
            Ok(context as usize)
        })
        .clone()
        .map(|c| c as Handle)
}

/// XeSS-FG's context.
struct Context(Handle);

// SAFETY: the library's handle; its calls are thread-safe but for making,
// initialising and destroying (developer guide, "Multithreading"), which are
// made under [`WARMING`] and the host's presenter lock.
unsafe impl Send for Context {}

impl Context {
    fn new(api: &Api, device: &ID3D12Device) -> Result<Context, String> {
        let mut handle: Handle = std::ptr::null_mut();
        // SAFETY: the host device and where the context goes.
        check("xefgSwapChainD3D12CreateContext", unsafe { (api.fg_create)(device.as_raw(), &mut handle) })?;
        if handle.is_null() {
            return Err("XeSS-FG gave no context".to_owned());
        }
        let context = Context(handle);
        // SAFETY: the context just made and our callback.
        check("xefgSwapChainSetLoggingCallback", unsafe {
            (api.fg_log)(handle, LOG_WARNINGS, fg_logged, std::ptr::null_mut())
        })?;
        Ok(context)
    }
}

impl Drop for Context {
    fn drop(&mut self) {
        let Ok(api) = api() else { return };
        // SAFETY: a context the library made; its owner has let go of the
        // proxy swap chain and the card is done with it ([`Chain`]).
        if let Err(why) = check("xefgSwapChainDestroy", unsafe { (api.fg_destroy)(self.0) }) {
            tracing::error!("XeSS frame generation: {why}");
        }
    }
}

/// The most frames it generates to one of the title's on the host's card, or
/// why it is not there; with it, the versions to print.
pub(crate) fn most(device: &ID3D12Device) -> Result<(u32, String), String> {
    let api = api()?;
    let (mut fg, mut ll) = (Version::default(), Version::default());
    // SAFETY: plain queries.
    unsafe {
        check("xefgSwapChainGetVersion", (api.fg_version)(&mut fg))?;
        check("xellGetVersion", (api.ll_version)(&mut ll))?;
    }
    latency(api, device)?;
    let context = Context::new(api, device)?;
    let mut properties = Properties::default();
    // SAFETY: a context the library made; before a swap chain only the most
    // generated frames are said.
    check("xefgSwapChainGetProperties", unsafe { (api.fg_properties)(context.0, &mut properties) })?;
    let version = |v: Version| format!("{}.{}.{}", v.0[0], v.0[1], v.0[2]);
    match properties.most_generated {
        0 => Err("XeSS-FG generates no frame on this card".to_owned()),
        n => Ok((n, format!("XeSS-FG {}, XeLL {}", version(fg), version(ll)))),
    }
}

/// The swap chain formats it takes (8-bit, and HDR10's 10-bit; not half
/// floats: developer guide, "HDR Display Support").
pub(crate) fn takes(format: DXGI_FORMAT) -> bool {
    [DXGI_FORMAT_R8G8B8A8_UNORM, DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_FORMAT_R10G10B10A2_UNORM].contains(&format)
}

/// The initialisation flags for a frame's inputs; a swap chain is made again
/// when they change.
pub(crate) fn flags(depth_inverted: bool, vectors_jittered: bool, vectors_at_output: bool) -> u32 {
    [(depth_inverted, INVERTED_DEPTH), (vectors_jittered, JITTERED_VECTORS), (vectors_at_output, HIGH_RES_VECTORS)]
        .into_iter()
        .filter(|(on, _)| *on)
        .fold(0, |all, (_, flag)| all | flag)
}

/// A context whose pipelines are being compiled for flags, for the swap chain
/// to come: they are compiled on the library's threads while the frames go on
/// (developer guide, "Asynchronous Shader Compilation").
static WARMING: Mutex<Option<(Context, u32)>> = Mutex::new(None);
/// C3HUNT: since when nobody asks for it ([`cool`]).
static COOLING: Mutex<Option<Instant>> = Mutex::new(None);

/// Whether the pipelines for `flags` are compiled; begins it if need be.
pub(crate) fn warmed(device: &ID3D12Device, flags: u32) -> Result<bool, String> {
    let api = api()?;
    let mut warming = held(&WARMING);
    *held(&COOLING) = None;
    if warming.as_ref().is_none_or(|(_, of)| *of != flags) {
        *warming = None;
        let context = Context::new(api, device)?;
        // SAFETY: a new context; no pipeline library, not waited for.
        let begun = unsafe { (api.fg_build)(context.0, std::ptr::null_mut(), 0, flags) };
        if begun != IN_PROGRESS {
            check("xefgSwapChainD3D12BuildPipelines", begun)?;
        }
        *warming = Some((context, flags));
    }
    let Some((context, _)) = warming.as_ref() else { return Ok(false) };
    // SAFETY: a live context.
    match unsafe { (api.fg_build_status)(context.0) } {
        IN_PROGRESS => Ok(false),
        result => check("xefgSwapChainGetPipelineBuildStatus", result).map(|()| true),
    }
}

/// Lets a context made for a swap chain that is not wanted any more go, once
/// its pipelines are compiled.
///
/// C3HUNT: not before. The library waits for the end of the compile as the
/// context goes, and this is the title's present: 1.4 s of one in
/// `crate::dlssfg` `change_tests`, where the compile takes 1.7 (18 in the loaded game,
/// c3hunt14). Asked for again meanwhile, XeSS goes on with it. A trial's
/// `fsrgoeson=0`: at once, as before.
pub(crate) fn cool() {
    let Ok(mut warming) = WARMING.try_lock() else { return };
    let Some((context, _)) = warming.as_ref() else { return };
    let since = *held(&COOLING).get_or_insert_with(Instant::now);
    // SAFETY: a live context.
    let compiling = api().is_ok_and(|api| unsafe { (api.fg_build_status)(context.0) } == IN_PROGRESS);
    if compiling && crate::trial::on(crate::trial::Name::FsrGoesOn, true) {
        return;
    }
    let (went_on, began) = (since.elapsed(), Instant::now());
    *warming = None;
    *held(&COOLING) = None;
    tracing::info!(
        compiled_on_ms = went_on.as_millis() as u64,
        held_ms = format_args!("{:.1}", began.elapsed().as_secs_f64() * 1e3),
        "XeSS frame generation: taken back before it had the swap chain; how long its pipelines were compiled on beside the \
         frames, and how long letting them go held this present"
    );
}

/// The swap chain is XeSS-FG's now ([`Chain`]): latency calls go to XeLL.
static LIVE: AtomicBool = AtomicBool::new(false);
/// The live context, for the calls of the present thread.
static CONTEXT: Mutex<Option<Context>> = Mutex::new(None);
/// Whether frames are generated now, as last told ([`enable`]); and the count
/// last given.
static ENABLED: AtomicBool = AtomicBool::new(false);
static COUNT: AtomicU32 = AtomicU32::new(0);

static LIVE_FLAGS: AtomicU32 = AtomicU32::new(0);

pub(crate) fn live() -> bool {
    LIVE.load(Relaxed)
}

/// The flags its swap chain was made with, if it is there.
pub(crate) fn live_flags() -> Option<u32> {
    live().then(|| LIVE_FLAGS.load(Relaxed))
}

/// C3XELL (docs/topics/xess-frame-generation.md "Numbers"): the frames'
/// numbers for XeLL and XeSS-FG, which want each one above the last: XeLL
/// refuses a sleep with another ("Sleep() called for frame: 36821 but expected
/// frame: 36815"), and XeSS-FG generates nothing to its present. `crate::reflex`'s
/// numbers leave gaps: a present of no game tick takes one too (the render
/// thread's own drawing, as on the loading screens), and a
/// present out of order moves the counter on. So a tick's frame is given the
/// next number here, at XeLL's sleep before it.
struct Ids {
    last: u32,
    /// The latest frames slept for, oldest first, each with its number.
    slept: VecDeque<(u64, u32)>,
}
static IDS: Mutex<Ids> = Mutex::new(Ids { last: 0, slept: VecDeque::new() });

/// More than the frames between a tick's sleep and its present's end
/// (`crate::reflex` `IN_FLIGHT`).
const SLEPT_KEPT: usize = 16;

/// XeLL's number of `frame`, of a tick it slept before. None for one begun
/// with Reflex, and for a present of no tick: both libraries are told nothing
/// of those.
pub(crate) fn id(frame: u64) -> Option<u32> {
    held(&IDS).slept.iter().rev().find(|(of, _)| *of == frame).map(|&(_, id)| id)
}

/// Whether the frame presented with this number is the next after the last one
/// asked for. A tick that builds no frame leaves a gap, over which XeSS-FG
/// generates nothing ("too few frames") unless it is told to start anew.
pub(crate) fn follows(id: u32) -> bool {
    static LAST: AtomicU32 = AtomicU32::new(0);
    LAST.swap(id, Relaxed).wrapping_add(1) == id
}

/// XeSS-FG's swap chain of the host's window. The caller lets go of the proxy
/// and its buffers and has the card idle before this is dropped, which
/// destroys the window's own swap chain with the context.
pub(crate) struct Chain {
    pub(crate) flags: u32,
}

impl Chain {
    /// The swap chain of `desc` on `window`, presented from `queue` (its
    /// generation runs there too, behind what the queue was sent before each
    /// Present), and its proxy. No other swap chain may be on the window, and
    /// the card must be idle (XeLL's mode is set).
    pub(crate) fn make(
        device: &ID3D12Device,
        queue: &ID3D12CommandQueue,
        factory: &IDXGIFactory2,
        window: HWND,
        desc: &DXGI_SWAP_CHAIN_DESC1,
        flags: u32,
    ) -> Result<(Chain, IDXGISwapChain3), String> {
        let api = api()?;
        let latency = latency(api, device)?;
        let context = match held(&WARMING).take() {
            Some((context, of)) if of == flags => context,
            _ => Context::new(api, device)?,
        };
        let params = InitParams {
            application_swap_chain: std::ptr::null_mut(),
            flags,
            most_generated: u32::MAX, // XEFG_SWAPCHAIN_USE_MAX_SUPPORTED_INTERPOLATED_FRAMES
            creation_nodes: 0,
            visible_nodes: 0,
            buffer_heap: std::ptr::null_mut(),
            buffer_heap_offset: 0,
            texture_heap: std::ptr::null_mut(),
            texture_heap_offset: 0,
            pipeline_library: std::ptr::null_mut(),
            ui_mode: 0, // XEFG_SWAPCHAIN_UI_MODE_AUTO
        };
        let mut proxy: *mut c_void = std::ptr::null_mut();
        // SAFETY: a context of ours, live objects of the host's and
        // descriptions that live until the calls return.
        let proxy = unsafe {
            check(
                "xellSetSleepMode",
                (api.ll_mode)(latency, &SleepParams { minimum_interval_us: 0, bits: 1 }),
            )?;
            check("xefgSwapChainSetLatencyReduction", (api.fg_latency)(context.0, latency))?;
            check(
                "xefgSwapChainD3D12InitFromSwapChainDesc",
                (api.fg_init)(context.0, window.0, desc, std::ptr::null(), queue.as_raw(), factory.as_raw(), &params),
            )?;
            check(
                "xefgSwapChainD3D12GetSwapChainPtr",
                (api.fg_swap_chain)(context.0, &IDXGISwapChain3::IID, &mut proxy),
            )?;
            if proxy.is_null() {
                return Err("XeSS-FG gave no swap chain".to_owned());
            }
            IDXGISwapChain3::from_raw(proxy)
        };
        // Debugging: only the generated frames shown (1), or the generated
        // ones marked (2) (`xefg_swapchain_debug_feature_t`, 0 and 1).
        let asked = std::env::var("LARP_XESS_DEBUG").ok().and_then(|v| v.trim().parse::<u32>().ok());
        if let Some(feature) = asked.or(crate::dlssfg::only_generated().then_some(1))
            && (1..=2).contains(&feature)
        {
            debug(api, &context, feature - 1);
        }
        ENABLED.store(false, Relaxed);
        COUNT.store(0, Relaxed);
        *held(&CONTEXT) = Some(context);
        LIVE_FLAGS.store(flags, Relaxed);
        LIVE.store(true, Relaxed);
        crate::reflex::hand_over();
        Ok((Chain { flags }, proxy))
    }
}

fn debug(api: &Api, context: &Context, feature: u32) {
    // SAFETY: a live context; these features take no argument.
    let result = unsafe { (api.fg_debug)(context.0, feature, 1, std::ptr::null_mut()) };
    if let Err(why) = check("xefgSwapChainEnableDebugFeature", result) {
        tracing::warn!("XeSS frame generation: {why}");
    }
}

impl Drop for Chain {
    fn drop(&mut self) {
        enable(false);
        LIVE.store(false, Relaxed);
        // The window's swap chain goes with it.
        *held(&CONTEXT) = None;
        if let (Ok(api), Some(Ok(latency))) = (api(), LATENCY.get()) {
            // SAFETY: XeLL's context, which lives on.
            let off = unsafe { (api.ll_mode)(*latency as Handle, &SleepParams { minimum_interval_us: 0, bits: 0 }) };
            if let Err(why) = check("xellSetSleepMode", off) {
                tracing::warn!("XeLL: {why}");
            }
        }
        crate::reflex::take_back();
    }
}

/// Calls the live context; Err: what failed, or that there is none.
fn call(name: &'static str, f: impl FnOnce(&Api, Handle) -> i32) -> Result<(), String> {
    let api = api()?;
    let context = held(&CONTEXT);
    let context = context.as_ref().ok_or("no XeSS-FG swap chain")?;
    check(name, f(api, context.0))
}

/// Frames are generated from the next Present on, or not: told when it
/// changes. Off, the history is let go.
pub(crate) fn enable(on: bool) -> bool {
    if ENABLED.load(Relaxed) == on {
        return true;
    }
    // SAFETY: the live context.
    match call("xefgSwapChainSetEnabled", |api, c| unsafe { (api.fg_enable)(c, u32::from(on)) }) {
        Ok(()) => {
            ENABLED.store(on, Relaxed);
            true
        }
        Err(why) => {
            tracing::error!("XeSS frame generation: {why}");
            false
        }
    }
}

pub(crate) fn enabled() -> bool {
    ENABLED.load(Relaxed)
}

/// The frames generated to each from now on: told when it changes.
pub(crate) fn count(n: u32) -> Result<(), String> {
    if COUNT.load(Relaxed) != n {
        // SAFETY: the live context.
        call("xefgSwapChainSetNumInterpolatedFrames", |api, c| unsafe { (api.fg_count)(c, n) })?;
        COUNT.store(n, Relaxed);
    }
    Ok(())
}

/// One of a frame's textures: its state on the list (left so) and the part in
/// use, from its corner.
pub(crate) struct Tag<'a> {
    pub texture: &'a ID3D12Resource,
    pub state: D3D12_RESOURCE_STATES,
    pub size: [u32; 2],
}

/// Gives the frame's textures: copied on `list`, an open list that runs on the
/// queue before the frame's Present.
pub(crate) fn tag(
    id: u32,
    list: &ID3D12GraphicsCommandList,
    depth: Tag,
    vectors: Tag,
    hudless: Option<Tag>,
) -> Result<(), String> {
    for (kind, tag) in [(DEPTH, Some(depth)), (VECTORS, Some(vectors)), (HUDLESS, hudless)] {
        let Some(tag) = tag else { continue };
        let data = ResourceData {
            kind,
            validity: ONLY_NOW,
            base: [0; 2],
            size: tag.size,
            resource: tag.texture.as_raw(),
            state: tag.state.0 as u32,
        };
        // SAFETY: the live context, an open list and a live texture.
        call("xefgSwapChainD3D12TagFrameResource", |api, c| unsafe {
            (api.fg_tag)(c, list.as_raw(), id, &data)
        })?;
    }
    Ok(())
}

/// The frame's camera and scales.
pub(crate) fn constants(id: u32, constants: &Constants) -> Result<(), String> {
    // SAFETY: the live context and a structure alive for the call.
    call("xefgSwapChainTagFrameConstants", |api, c| unsafe { (api.fg_constants)(c, id, constants) })
}

/// The next Present is that of the frame with this number ([`id`]).
pub(crate) fn present_id(id: u32) -> Result<(), String> {
    // SAFETY: the live context.
    call("xefgSwapChainSetPresentId", |api, c| unsafe { (api.fg_present_id)(c, id) })
}

/// What the last Present did.
pub(crate) fn status() -> Option<Status> {
    let mut status = Status::default();
    let api = api().ok()?;
    let context = held(&CONTEXT);
    // (Its own result repeats the generation's warnings: only an error says
    // there is no status.)
    // SAFETY: the live context and where the status goes.
    let result = unsafe { (api.fg_status)(context.as_ref()?.0, &mut status) };
    (result >= 0).then_some(status)
}

/// XeLL's calls since the last line: sleeps before a game tick, and calls of
/// any kind it refused.
static SLEEPS: AtomicU64 = AtomicU64::new(0);
static REFUSED: AtomicU64 = AtomicU64::new(0);

pub(crate) fn take_counts() -> (u64, u64) {
    (SLEEPS.swap(0, Relaxed), REFUSED.swap(0, Relaxed))
}

/// XeLL's sleep before the simulation of `frame` (its first call for it),
/// which gives the frame its number ([`id`]). One thread sleeps, the title's
/// update thread.
pub(crate) fn sleep(frame: u64) -> bool {
    let (Ok(api), Some(Ok(latency))) = (api(), LATENCY.get()) else { return false };
    let id = {
        let mut ids = held(&IDS);
        ids.last += 1;
        ids.last
    };
    SLEEPS.fetch_add(1, Relaxed);
    // SAFETY: XeLL's context, which lives as long as the process.
    let slept = taken("xellSleep", unsafe { (api.ll_sleep)(*latency as Handle, id) });
    if slept {
        let mut ids = held(&IDS);
        if ids.slept.len() == SLEPT_KEPT {
            ids.slept.pop_front();
        }
        ids.slept.push_back((frame, id));
    }
    slept
}

/// A latency marker (`xell_latency_marker_type_t`: 0 simulation start .. 5
/// present end, Reflex's numbers) for `frame`. One XeLL did not sleep before
/// is left out ([`id`]).
pub(crate) fn marker(kind: u32, frame: u64) -> bool {
    let Some(id) = id(frame) else { return true };
    let (Ok(api), Some(Ok(latency))) = (api(), LATENCY.get()) else { return false };
    // SAFETY: as [`sleep`].
    taken("xellAddMarkerData", unsafe { (api.ll_marker)(*latency as Handle, id, kind) })
}

/// Whether XeLL took a call; each kind of refusal is said once (all are
/// counted: [`take_counts`]).
fn taken(call: &'static str, result: i32) -> bool {
    if result < 0 {
        REFUSED.fetch_add(1, Relaxed);
        static SAID: Mutex<Vec<(&'static str, i32)>> = Mutex::new(Vec::new());
        let mut said = held(&SAID);
        if !said.contains(&(call, result)) {
            said.push((call, result));
            tracing::warn!("XeLL: {call} refused ({result}; said once)");
        }
    }
    result >= 0
}

#[cfg(test)]
#[path = "xess_tests.rs"]
pub(crate) mod tests;
