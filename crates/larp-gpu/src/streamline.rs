//! NVIDIA Streamline (`sl.interposer.dll` and its plugins): DLSS frame
//! generation, generated, presented and paced by Streamline itself, with
//! Reflex through Streamline as DLSS-G requires. It is how the layer does
//! DLSS frame generation ([`crate::dlssfg`]); pacing generated frames is
//! what Streamline is for, and the layer has no pacing of its own for them.
//!
//! Set up at the start of every run whose folder has the files, on a card
//! and driver that support DLSS frame generation: Streamline has to be
//! there before the swap chain is made, which is then made through
//! Streamline's factory and is Streamline's proxy (Present, GetBuffer,
//! ResizeBuffers and GetCurrentBackBufferIndex go through it), with frame
//! generation on or off. The integration is Streamline's "manual hooking":
//! the device and queues stay the system's; only the factory, and through
//! it the swap chain, are Streamline's. Where it is not set up (no files,
//! another card, an old driver) the swap chain is the system's, Reflex is
//! the driver's own ([`crate::reflex`]) and DLSS frame generation is not
//! offered.
//!
//! The files are looked for in `LARP_STREAMLINE_DIR`, else in the folder
//! `streamline` beside the program: `sl.interposer.dll` (its signature is
//! checked before it is loaded; it checks its plugins' itself), `sl.common`,
//! `sl.dlss_g`, `sl.reflex`, `sl.pcl` and the model `nvngx_dlssg.dll`.
//! Streamline sets NVIDIA's NGX up in the process with its plugin folders as
//! NGX's model folders, and the layer's own NGX set-up for DLSS upscaling
//! ([`crate::dlss`]) then finds its model only there: with Streamline up and
//! `nvngx_dlss.dll` in `LARP_DLSS_PATH` alone, NGX answers "feature not
//! found" (0xBAD00004). So `LARP_DLSS_PATH` is Streamline's second plugin
//! folder, after its own, and DLSS 5's runtime folder (`LARP_DLSS5_PATH`,
//! [`crate::dlss5`]) its third: until 2026-12-10 it was not, and DLSS 5 was
//! "not available" in every run with Streamline up.
//!
//! Per frame of the title, at its present (`crate::dlssfg`): its camera as
//! Streamline's constants, its depth and motion vectors (the layer's copies
//! of them) and, where the title lays its interface over its picture as
//! planes of their own, its picture without them as the HUD-less colour,
//! tagged on a list of ours that runs before the present; then the present,
//! which Streamline turns into the title's frame and the generated ones,
//! each shown at its time. The frame's number is the one Reflex's markers
//! carry ([`crate::reflex`]), so the constants and the present match.

use std::ffi::{CStr, c_char, c_void};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering::Relaxed};

use windows::Win32::Graphics::Direct3D12::{ID3D12Device, ID3D12GraphicsCommandList, ID3D12Resource};
use windows::Win32::Graphics::Dxgi::IDXGIFactory2;
use windows::core::Interface;

/// Streamline 2.14.16, the SDK these structures are from.
const SDK_VERSION: u64 = (2 << 48) | (14 << 32) | (16 << 16) | 0xfedc;

const FEATURE_REFLEX: u32 = 3;
const FEATURE_PCL: u32 = 4;
const FEATURE_DLSS_G: u32 = 1000;

/// `PreferenceFlags`.
const DISABLE_CL_STATE_TRACKING: u64 = 1 << 0;
const USE_MANUAL_HOOKING: u64 = 1 << 2;
/// Needed for slSetTagForFrame (tags by frame token); without it every tag is refused.
const USE_FRAME_BASED_RESOURCE_TAGGING: u64 = 1 << 7;

const BUFFER_DEPTH: u32 = 0;
const BUFFER_MOTION_VECTORS: u32 = 1;
const BUFFER_HUDLESS: u32 = 2;
/// `kBufferTypeBackbuffer` (`sl_core_types.h`): tagged with no resource,
/// only the back buffer's extent ([`tag_backbuffer`]).
const BUFFER_BACKBUFFER: u32 = 53;

/// `ResourceLifecycle::eOnlyValidNow`: Streamline copies the resource on
/// the list it is tagged with.
const ONLY_VALID_NOW: u32 = 0;

/// `DLSSGFlags::eRetainResourcesWhenOff`.
const RETAIN_RESOURCES_WHEN_OFF: u32 = 1 << 3;
/// `DLSSGFlags::eShowOnlyInterpolatedFrame` (`crate::dlssfg::only_generated`).
const SHOW_ONLY_GENERATED: u32 = 1 << 0;

const INVALID_FLOAT: f32 = f32::MAX;

#[repr(C)]
#[derive(Clone, Copy)]
struct Guid(u32, u16, u16, [u8; 8]);

/// `sl::BaseStructure`.
#[repr(C)]
struct Base {
    next: *mut c_void,
    kind: Guid,
    version: usize,
}

impl Base {
    const fn new(kind: Guid, version: usize) -> Self {
        Base { next: std::ptr::null_mut(), kind, version }
    }
}

#[repr(C)]
struct Preferences {
    base: Base,
    show_console: bool,
    log_level: u32,
    paths_to_plugins: *const *const u16,
    num_paths_to_plugins: u32,
    path_to_logs_and_data: *const u16,
    allocate_callback: *const c_void,
    release_callback: *const c_void,
    log_message_callback: Option<unsafe extern "C" fn(u32, *const c_char)>,
    flags: u64,
    features_to_load: *const u32,
    num_features_to_load: u32,
    application_id: u32,
    engine: u32,
    engine_version: *const c_char,
    project_id: *const c_char,
    render_api: u32,
}

/// `sl::AdapterInfo`.
#[repr(C)]
struct AdapterInfo {
    base: Base,
    device_luid: *mut u8,
    device_luid_size_in_bytes: u32,
    vk_physical_device: *mut c_void,
}

#[repr(C)]
struct Viewport {
    base: Base,
    value: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub(crate) struct Extent {
    pub top: u32,
    pub left: u32,
    pub width: u32,
    pub height: u32,
}

#[repr(C)]
struct Resource {
    base: Base,
    kind: u8,
    native: *mut c_void,
    memory: *mut c_void,
    view: *mut c_void,
    state: u32,
    width: u32,
    height: u32,
    native_format: u32,
    mip_levels: u32,
    array_layers: u32,
    gpu_virtual_address: u64,
    flags: u32,
    usage: u32,
    internal_flags: u16,
    reserved: u16,
}

#[repr(C)]
struct ResourceTag {
    base: Base,
    resource: *mut Resource,
    kind: u32,
    lifecycle: u32,
    extent: Extent,
}

/// `sl::Constants` (version 2). Matrices are row-major, without jitter.
#[repr(C)]
pub(crate) struct Constants {
    base: Base,
    pub view_to_clip: [[f32; 4]; 4],
    pub clip_to_view: [[f32; 4]; 4],
    pub clip_to_lens_clip: [[f32; 4]; 4],
    pub clip_to_prev_clip: [[f32; 4]; 4],
    pub prev_clip_to_clip: [[f32; 4]; 4],
    /// In render pixels.
    pub jitter: [f32; 2],
    pub mvec_scale: [f32; 2],
    pub pinhole_offset: [f32; 2],
    pub position: [f32; 3],
    pub up: [f32; 3],
    pub right: [f32; 3],
    pub forward: [f32; 3],
    pub near: f32,
    pub far: f32,
    /// Vertical, radians.
    pub fov: f32,
    pub aspect: f32,
    motion_vectors_invalid_value: f32,
    pub depth_inverted: u8,
    pub camera_motion_included: u8,
    pub motion_vectors_3d: u8,
    pub reset: u8,
    pub orthographic: u8,
    pub motion_vectors_dilated: u8,
    pub motion_vectors_jittered: u8,
    pub min_relative_linear_depth_object_separation: f32,
}

impl Default for Constants {
    fn default() -> Self {
        let identity = [[1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0], [0.0, 0.0, 0.0, 1.0]];
        Constants {
            base: Base::new(Guid(0xdcd35ad7, 0x4e4a, 0x4bad, [0xa9, 0x0c, 0xe0, 0xc4, 0x9e, 0xb2, 0x3a, 0xfe]), 2),
            view_to_clip: identity,
            clip_to_view: identity,
            clip_to_lens_clip: identity,
            clip_to_prev_clip: identity,
            prev_clip_to_clip: identity,
            jitter: [0.0; 2],
            mvec_scale: [1.0; 2],
            pinhole_offset: [0.0; 2],
            position: [0.0; 3],
            up: [0.0, 1.0, 0.0],
            right: [1.0, 0.0, 0.0],
            forward: [0.0, 0.0, 1.0],
            near: INVALID_FLOAT,
            far: INVALID_FLOAT,
            fov: INVALID_FLOAT,
            aspect: INVALID_FLOAT,
            motion_vectors_invalid_value: INVALID_FLOAT,
            depth_inverted: 0,
            camera_motion_included: 1,
            motion_vectors_3d: 0,
            reset: 0,
            orthographic: 0,
            motion_vectors_dilated: 0,
            motion_vectors_jittered: 0,
            min_relative_linear_depth_object_separation: 40.0,
        }
    }
}

/// `sl::DLSSGOptions` (version 5).
#[repr(C)]
struct DlssgOptions {
    base: Base,
    mode: u32,
    num_frames_to_generate: u32,
    flags: u32,
    dynamic_res_width: u32,
    dynamic_res_height: u32,
    num_back_buffers: u32,
    mvec_depth_width: u32,
    mvec_depth_height: u32,
    color_width: u32,
    color_height: u32,
    color_buffer_format: u32,
    mvec_buffer_format: u32,
    depth_buffer_format: u32,
    hudless_buffer_format: u32,
    ui_buffer_format: u32,
    on_error_callback: *const c_void,
    reserved15: u8,
    queue_parallelism_mode: u32,
    enable_user_interface_recomposition: u8,
    dynamic_target_frame_rate: f32,
}

/// `sl::DLSSGState` (version 4).
#[repr(C)]
struct DlssgState {
    base: Base,
    estimated_vram_usage_in_bytes: u64,
    status: u32,
    min_width_or_height: u32,
    num_frames_actually_presented: u32,
    num_frames_to_generate_max: u32,
    reserved4: u8,
    is_vsync_support_available: u8,
    inputs_processing_completion_fence: *mut c_void,
    last_present_inputs_processing_completion_fence_value: u64,
    is_dynamic_mfg_supported: u8,
}

/// `sl::ReflexOptions`.
#[repr(C)]
struct ReflexOptions {
    base: Base,
    mode: u32,
    frame_limit_us: u32,
    use_markers_to_optimize: bool,
    virtual_key: u16,
    id_thread: u32,
}

const _: () = {
    assert!(size_of::<Base>() == 32);
    assert!(size_of::<Preferences>() == 144);
    assert!(size_of::<Viewport>() == 40);
    assert!(size_of::<AdapterInfo>() == 56);
    assert!(size_of::<Resource>() == 112);
    assert!(size_of::<ResourceTag>() == 64);
    assert!(size_of::<Constants>() == 456);
    assert!(size_of::<DlssgOptions>() == 120);
    assert!(size_of::<DlssgState>() == 88);
    assert!(size_of::<ReflexOptions>() == 48);
};

type Token = *const c_void;

struct Api {
    upgrade_interface: unsafe extern "C" fn(*mut *mut c_void) -> i32,
    new_frame_token: unsafe extern "C" fn(*mut Token, *const u32) -> i32,
    set_constants: unsafe extern "C" fn(*const Constants, Token, *const Viewport) -> i32,
    set_tag_for_frame: unsafe extern "C" fn(Token, *const Viewport, *const ResourceTag, u32, *mut c_void) -> i32,
    dlssg_set_options: unsafe extern "C" fn(*const Viewport, *const DlssgOptions) -> i32,
    dlssg_get_state: unsafe extern "C" fn(*const Viewport, *mut DlssgState, *const DlssgOptions) -> i32,
    reflex_set_options: unsafe extern "C" fn(*const ReflexOptions) -> i32,
    reflex_sleep: unsafe extern "C" fn(Token) -> i32,
    pcl_set_marker: unsafe extern "C" fn(u32, Token) -> i32,
}

// SAFETY: function pointers into a library loaded for the whole run.
unsafe impl Send for Api {}
unsafe impl Sync for Api {}

static API: OnceLock<Result<Api, String>> = OnceLock::new();

/// Whether Streamline is set up: the swap chain is its proxy, Reflex goes
/// through it and DLSS frame generation is there.
pub fn active() -> bool {
    matches!(API.get(), Some(Ok(_)))
}

fn api() -> Option<&'static Api> {
    API.get()?.as_ref().ok()
}

/// For the settings menu and the log: why Streamline is not set up, if it
/// is not.
pub fn status() -> Option<String> {
    match API.get() {
        Some(Err(why)) => Some(why.clone()),
        _ => None,
    }
}

/// Sets Streamline up for `device`: right after the host device is made,
/// before any swap chain.
pub(crate) fn init(device: &ID3D12Device) {
    let found = API.get_or_init(|| load(device));
    match found {
        Ok(_) => tracing::info!(
            "Streamline: on; DLSS frame generation and Reflex go through it, the swap chain is its proxy"
        ),
        Err(why) => tracing::info!(
            "Streamline: not set up ({why}); no DLSS frame generation, Reflex is the driver's own, the swap chain \
             the system's"
        ),
    }
}

/// The folder of Streamline's files.
fn folder() -> Option<std::path::PathBuf> {
    if let Some(dir) = std::env::var_os("LARP_STREAMLINE_DIR").filter(|d| !d.is_empty()) {
        return Some(dir.into());
    }
    Some(std::env::current_exe().ok()?.parent()?.join("streamline"))
}

fn wide(s: &std::ffi::OsStr) -> Vec<u16> {
    use std::os::windows::ffi::OsStrExt;
    s.encode_wide().chain(Some(0)).collect()
}

unsafe extern "C" fn log_message(kind: u32, message: *const c_char) {
    if message.is_null() {
        return;
    }
    // SAFETY: Streamline's terminated message, for the call.
    let text = unsafe { CStr::from_ptr(message) }.to_string_lossy();
    let text = text.trim_end();
    match kind {
        2 => tracing::error!("Streamline: {text}"),
        // C3ERRORS (docs/topics/core3-additions.md "Errors"): Streamline's
        // clone check (`sl.chi` d3d12.cpp, `cloneResource`) warns for any
        // source whose `GetDesc` alignment is not 0, and D3D12 reports the
        // placement alignment of every resource it made, 64 KiB for a
        // texture created with alignment 0 (`tests::a_made_texture_reports_its_alignment`):
        // a clone of any texture of any program. Streamline then asks for 0, as
        // the source was made; said as information.
        1 if alignment_note(text) => tracing::info!("Streamline (its clone check, any texture): {text}"),
        1 => {
            let pacing = pacing_note(text);
            // C3NORT errors77: the driver's NO_IFLIP while a window is shown over
            // ours ([`composed_over_ours`]) is the desktop composing it, said as such; else a WARN.
            let composed = matches!(pacing, Some(PacingKind::FlipFeedback))
                .then(crate::windowwatch::foreign_over_ours)
                .flatten();
            match &composed {
                Some(window) => tracing::info!("Streamline: {text}; {}", composed_over_ours(window)),
                None => tracing::warn!("Streamline: {text}"),
            }
            // C3NORT errors77: what a present over 100 ms and a skipped sync present came with.
            if matches!(pacing, Some(PacingKind::TimerReset)) || text.contains("Couldn't lock the mutex") {
                tracing::info!(
                    "Streamline's {}: {}; {}; the picture's window: {}",
                    if text.contains("Couldn't lock") { "skipped sync present" } else { "frame timer reset" },
                    focus_words(),
                    crate::dlssfg::recent_presents(),
                    crate::windowwatch::over_ours()
                );
            }
            // C3NORT fg73: "FC feedback: 1" is the driver's NO_IFLIP: what composes the window.
            if matches!(pacing, Some(PacingKind::FlipFeedback)) && composed.is_none() {
                tracing::info!(
                    "Streamline's flip feedback: the presents are not in independent flip (c3nort72play: each first \
                     stretch of one frame a present came with it); the picture's window: {}",
                    crate::windowwatch::over_ours()
                );
            }
            // C3ERRORS: what our presents gave DLSS-G before its skip.
            if text.contains("Out of order frame") {
                tracing::info!("Streamline skipped a present as out of order; {}", crate::dlssfg::recent_presents());
            }
        }
        // C3NORT fg73: sl.dlss_g's information "Achieved 'good' FC feedback state" (30 good
        // answers of the driver since the last bad one): the end of a spell out of independent flip.
        0 if matches!(pacing_kind(text), Some(PacingKind::FlipGood)) => {
            let spell = no_iflip_for();
            pacing_note(text);
            tracing::info!(
                "Streamline: {text}; the presents are in independent flip again{}; the picture's window: {}",
                spell.map_or(String::new(), |d| format!(" after {:.0} ms out of it", d.as_secs_f64() * 1e3)),
                crate::windowwatch::over_ours()
            );
        }
        // C3NORT errors77: DLSS-G's focus rule and its interpolation's state changes, every one
        // (c3nort76play: the first 32 of each line were told, the last at 194 s of 1128).
        0 if focus_note(text) => tracing::info!("Streamline: {text} (DLSS-G's focus: {})", focus_words()),
        // C3NORT errors76: DLSS-G's presenting and pacing information, the first of each line.
        0 if pacer_source(text).is_some() => match pacer_told(text) {
            Some(n) if n == PACER_INFO_MOST => {
                tracing::info!("Streamline: {text} (the {n}th of this line; later ones are not told)")
            }
            Some(_) => tracing::info!("Streamline: {text}"),
            None => tracing::debug!("Streamline: {text}"),
        },
        _ => tracing::debug!("Streamline: {text}"),
    }
}

/// C3NORT errors76: how many of each of DLSS-G's presenting and pacing information lines are told.
const PACER_INFO_MOST: u32 = 32;

/// C3NORT errors76: the source line ("rsync.cpp:250[notifyFrameFlipped]") of a Streamline message
/// of sl.dlss_g's presenting and pacing: `rsync.cpp` (the flip queue and its warm-up, VSync and RSync's
/// state, flushes), `dlfgPresent.cpp`, `flipMetering.cpp`. c3nort74play: its 3 ERRORs "RSYNC: Flip queue is
/// empty!!!" (sl.dlss_g 2.14.16 `FUN_180063c00`, `notifyFrameFlipped`: a flip the driver reported with no
/// present of DLSS-G's queued for it) came 18 ms before the driver's NO_IFLIP (claude.exe in front), and
/// what RSYNC said before them went to the debug level, which the log leaves out. sl.dlss_g 2.14.16
/// logs "RSYNC: Flush." at level 1 (`SL_LOG_INFO`, FUN_1800652f0, read with rea), which our `log_level`
/// 1 lets through; `SL_LOG_VERBOSE` lines (level 2) still do not come.
fn pacer_source(text: &str) -> Option<&str> {
    let at = ["rsync.cpp:", "dlfgPresent.cpp:", "flipMetering.cpp:"].iter().find_map(|f| text.find(f))?;
    let end = text[at..].find(']').map_or(text.len(), |e| at + e + 1);
    Some(&text[at..end])
}

/// The how-manyeth of its source line `text` is, while at most [`PACER_INFO_MOST`].
fn pacer_told(text: &str) -> Option<u32> {
    static TOLD: std::sync::Mutex<Vec<(String, u32)>> = std::sync::Mutex::new(Vec::new());
    let source = pacer_source(text)?;
    let mut told = TOLD.lock().unwrap_or_else(|e| e.into_inner());
    let n = match told.iter_mut().find(|(s, _)| s == source) {
        Some((_, n)) => {
            *n = n.saturating_add(1);
            *n
        }
        None => {
            told.push((source.to_owned(), 1));
            1
        }
    };
    (n <= PACER_INFO_MOST).then_some(n)
}

/// C3NORT errors77: what an "FC feedback: 1" with a window shown over ours says.
/// c3nort76play (measured): all 45 had one: 33 ShareX's region capture (its 3440x2520 overlay over
/// both monitors, each to the second of a "Hotkey triggered" in ShareX's log), 1 ShareX's notice
/// (430x197 at 3019,1204 over ours, 312 s), 11 the Start menu (SearchHost.exe's CoreWindow at 0,502
/// 858x890, in front). Windows composes a window shown over a flip-model picture on the desktop:
/// independent flip comes back when it goes (each "Achieved 'good'" 1.0-14 s later).
fn composed_over_ours(window: &str) -> String {
    format!(
        "a window is shown over ours, so the desktop composes the picture (no independent flip \
         until it goes); the picture's window: {window}"
    )
}

/// C3NORT errors77: when DLSS-G last said the window is not focused, and last changed its
/// interpolation's state (ms on [`pacing_clock`], 0: not yet), and that change's direction.
static FOCUS_LOST_MS: AtomicU64 = AtomicU64::new(0);
static INTERPOLATION_MS: AtomicU64 = AtomicU64::new(0);
static INTERPOLATING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);

/// Notes sl.dlss_g's "DLSS-G disabled: window not focused" (`shouldInterpolate`, once a loss of the
/// focus) and "DLSS-G interpolation state changed from ... to ..." (`presentCommon`); whether `text`
/// is one of them.
fn focus_note(text: &str) -> bool {
    let ms = pacing_clock().elapsed().as_millis() as u64;
    if text.contains("[shouldInterpolate] DLSS-G disabled: window not focused") {
        FOCUS_LOST_MS.store(ms.max(1), Relaxed);
        true
    } else if text.contains("DLSS-G interpolation state changed from") {
        INTERPOLATION_MS.store(ms.max(1), Relaxed);
        INTERPOLATING.store(text.contains("to enabled"), Relaxed);
        true
    } else {
        false
    }
}

/// Whether our window has the focus now ([`crate::windowwatch::focused`]), and how long ago DLSS-G
/// last said it had not and last changed its interpolation's state.
fn focus_words() -> String {
    let now = pacing_clock().elapsed().as_millis() as u64;
    let ago = |at: u64| if at == 0 { "never".to_owned() } else { format!("{} ms ago", now.saturating_sub(at)) };
    format!(
        "focused now {}, DLSS-G's \"window not focused\" {}, its interpolation {} {}",
        crate::windowwatch::focused(),
        ago(FOCUS_LOST_MS.load(Relaxed)),
        if INTERPOLATING.load(Relaxed) { "enabled" } else { "disabled" },
        ago(INTERPOLATION_MS.load(Relaxed))
    )
}

/// C3NORT errors71: Streamline's pacing warnings since the start, by
/// kind ([`PacingKind`]): how many, and when the last came (ms from
/// [`pacing_clock`]'s start, 0: none yet).
static PACING: [[AtomicU64; 2]; 4] = [const { [const { AtomicU64::new(0) }; 2] }; 4];

/// Kinds of [`PACING`]: sl.dlss_g's `flipMetering.cpp` `setFlipConfig`
/// "FC feedback: n" (the driver's flip metering left its good state, after
/// 30 good answers in a row: sl.dlss_g 2.14.16 `FUN_1800695c0`), its
/// `dlfgPresent.cpp` "Frame rate over 100.00ms, reseting frame timer" and
/// "Out of order frame - will skip the present".
///
/// C3NORT fg73: n is `NV_FLIP_CONFIG::flipConfigFeedbackMask` of
/// `NvAPI_D3D12_SetFlipConfig` (Streamline's `external\nvapi\nvapi.h`): 1 is
/// `NVAPI_FLIP_CONFIG_FEEDBACK_NO_IFLIP`, the presents composed by the
/// desktop, 2 `MIRRORING_DETECTED`. `setFlipConfig` warns at the first bad
/// answer after 30 good ones and says "Achieved 'good' FC feedback state"
/// (an information, [`PacingKind::FlipGood`]) at the 30th good one after
/// it: the two alternate.
#[derive(Clone, Copy)]
pub(crate) enum PacingKind {
    FlipFeedback = 0,
    TimerReset = 1,
    OutOfOrder = 2,
    FlipGood = 3,
}

fn pacing_clock() -> std::time::Instant {
    static START: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
    *START.get_or_init(std::time::Instant::now)
}

/// The kind of Streamline's warning `text`, if a pacing one.
fn pacing_kind(text: &str) -> Option<PacingKind> {
    if text.contains("[setFlipConfig] FC feedback") {
        Some(PacingKind::FlipFeedback)
    } else if text.contains("[setFlipConfig] Achieved 'good' FC feedback state") {
        Some(PacingKind::FlipGood)
    } else if text.contains("reseting frame timer") {
        Some(PacingKind::TimerReset)
    } else if text.contains("Out of order frame") {
        Some(PacingKind::OutOfOrder)
    } else {
        None
    }
}

fn pacing_note(text: &str) -> Option<PacingKind> {
    let kind = pacing_kind(text)?;
    let ms = pacing_clock().elapsed().as_millis() as u64;
    PACING[kind as usize][0].fetch_add(1, Relaxed);
    PACING[kind as usize][1].store(ms.max(1), Relaxed);
    Some(kind)
}

/// C3NORT fg73: how long the driver's flip feedback has said the
/// presents are not in independent flip (the last "FC feedback" after the
/// last "Achieved 'good'"), none while it says they are.
pub(crate) fn no_iflip_for() -> Option<std::time::Duration> {
    no_iflip_since(
        PACING[PacingKind::FlipFeedback as usize][1].load(Relaxed),
        PACING[PacingKind::FlipGood as usize][1].load(Relaxed),
        pacing_clock().elapsed(),
    )
}

/// [`no_iflip_for`] from the last bad and good answers' times (ms on
/// [`pacing_clock`], 0: none yet) at `now`.
fn no_iflip_since(bad_ms: u64, good_ms: u64, now: std::time::Duration) -> Option<std::time::Duration> {
    (bad_ms != 0 && bad_ms > good_ms).then(|| now.saturating_sub(std::time::Duration::from_millis(bad_ms)))
}

/// C3NORT errors71: Streamline's pacing warnings of `kind` since the
/// start, and how long ago the last came (none: none yet).
pub(crate) fn pacing(kind: PacingKind) -> (u64, Option<std::time::Duration>) {
    let [count, at] = &PACING[kind as usize];
    let at = at.load(Relaxed);
    let ago = (at != 0).then(|| pacing_clock().elapsed().saturating_sub(std::time::Duration::from_millis(at)));
    (count.load(Relaxed), ago)
}

/// C3ERRORS: Streamline's note that a clone's source has an alignment
/// (`log_message`).
fn alignment_note(text: &str) -> bool {
    text.contains("[cloneResource]") && text.contains("use an unsupported alignment that is being overridden to 0")
}

/// C3ERRORS (docs/topics/core3-additions.md "Errors"): a folder holding
/// Streamline's files from `dir` without the plugins not asked for, to be
/// Streamline's first plugin folder. Streamline loads every `sl.*.dll` of the
/// first plugin folder that has one (`pluginManager.cpp` `findPlugins`) and
/// unloads each not asked for with a warning ("Ignoring plugin ... since it
/// was not requested"); NVIDIA's folder has nine. Every other file (NGX's
/// models, licences) is there too: NGX finds DLSS-G's model in the plugin
/// folder alone, and keeps its data there (`commonEntry.cpp`), so it is
/// ours to write. Hard links (the signed bytes unchanged), copies where the
/// folder is on another drive. In `LARP_CACHE_DIR`, else the system's
/// temporary folder. `None` where it cannot be made: Streamline's folder is
/// used as it is.
fn plugin_folder(dir: &std::path::Path) -> Option<std::path::PathBuf> {
    let base = std::env::var_os("LARP_CACHE_DIR")
        .filter(|d| !d.is_empty())
        .map(std::path::PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    plugin_folder_in(dir, &base)
}

/// [`plugin_folder`] under `base`.
fn plugin_folder_in(dir: &std::path::Path, base: &std::path::Path) -> Option<std::path::PathBuf> {
    /// The plugins of [`FEATURE_DLSS_G`], [`FEATURE_REFLEX`] and
    /// [`FEATURE_PCL`], and the common one they need.
    const ASKED: [&str; 4] = ["sl.common.dll", "sl.dlss_g.dll", "sl.reflex.dll", "sl.pcl.dll"];
    let wanted = |name: &str| {
        let name = name.to_ascii_lowercase();
        !name.starts_with("sl.") || ASKED.contains(&name.as_str())
    };
    let ours = base.join("streamline-plugins");
    std::fs::create_dir_all(&ours).ok()?;
    // A plugin no longer asked for, from an earlier run.
    for entry in std::fs::read_dir(&ours).ok()?.flatten() {
        if !wanted(&entry.file_name().to_string_lossy()) {
            let _ = std::fs::remove_file(entry.path());
        }
    }
    let same = |a: &std::path::Path, b: &std::path::Path| match (std::fs::metadata(a), std::fs::metadata(b)) {
        (Ok(a), Ok(b)) => a.len() == b.len() && a.modified().ok() == b.modified().ok(),
        _ => false,
    };
    for entry in std::fs::read_dir(dir).ok()?.flatten() {
        let name = entry.file_name();
        if !entry.file_type().is_ok_and(|t| t.is_file()) || !wanted(&name.to_string_lossy()) {
            continue;
        }
        let (from, to) = (entry.path(), ours.join(&name));
        if same(&from, &to) {
            continue;
        }
        let _ = std::fs::remove_file(&to);
        if std::fs::hard_link(&from, &to).is_err() {
            std::fs::copy(&from, &to).ok()?;
        }
    }
    let complete = ASKED.iter().chain(&["nvngx_dlssg.dll"]).all(|f| ours.join(f).is_file());
    if !complete {
        tracing::info!(folder = %ours.display(), "Streamline: its plugins could not all be put in a folder of their own; its folder is used");
        return None;
    }
    tracing::debug!(folder = %ours.display(), "Streamline: the plugins asked for, in a folder of their own");
    Some(ours)
}

/// The folders NGX looks for its models in for the whole process, as
/// Streamline hands them on (the module's comment): the plugins' own first,
/// then DLSS's, then DLSS 5's, each once.
fn ngx_folders(plugins: &std::path::Path, dlss: Option<std::ffi::OsString>, dlss5: Option<String>) -> Vec<std::ffi::OsString> {
    let mut folders = vec![plugins.as_os_str().to_owned()];
    for folder in dlss.into_iter().chain(dlss5.map(Into::into)) {
        if !folder.is_empty() && !folders.contains(&folder) {
            folders.push(folder);
        }
    }
    folders
}

fn load(device: &ID3D12Device) -> Result<Api, String> {
    use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
    let dir = folder().ok_or("no folder for its files")?;
    let interposer = dir.join("sl.interposer.dll");
    if !interposer.is_file() {
        return Err(format!("no {}", interposer.display()));
    }
    verify_signature(&interposer)?;
    let path = wide(interposer.as_os_str());
    // SAFETY: a terminated full path to a signed library.
    let module = unsafe { LoadLibraryW(path.as_ptr()) };
    if module.is_null() {
        return Err(format!("{} would not load", interposer.display()));
    }
    let export = |name: &CStr| {
        // SAFETY: a loaded module and a terminated name.
        unsafe { GetProcAddress(module, name.as_ptr().cast()) }
            .map(|f| f as *mut c_void)
            .ok_or_else(|| format!("sl.interposer.dll has no {}", name.to_string_lossy()))
    };
    type Init = unsafe extern "C" fn(*const Preferences, u64) -> i32;
    type SetDevice = unsafe extern "C" fn(*mut c_void) -> i32;
    type FeatureFunction = unsafe extern "C" fn(u32, *const c_char, *mut *mut c_void) -> i32;
    type FeatureSupported = unsafe extern "C" fn(u32, *const AdapterInfo) -> i32;
    type Shutdown = unsafe extern "C" fn() -> i32;
    // SAFETY: each export is Streamline's function of that name, with its
    // signature from the SDK's `sl_core_api.h`.
    let (sl_init, shutdown, supported, set_device, feature_function, upgrade_interface, new_frame_token, set_constants, set_tag_for_frame) = unsafe {
        (
            std::mem::transmute::<*mut c_void, Init>(export(c"slInit")?),
            std::mem::transmute::<*mut c_void, Shutdown>(export(c"slShutdown")?),
            std::mem::transmute::<*mut c_void, FeatureSupported>(export(c"slIsFeatureSupported")?),
            std::mem::transmute::<*mut c_void, SetDevice>(export(c"slSetD3DDevice")?),
            std::mem::transmute::<*mut c_void, FeatureFunction>(export(c"slGetFeatureFunction")?),
            std::mem::transmute::<*mut c_void, unsafe extern "C" fn(*mut *mut c_void) -> i32>(export(c"slUpgradeInterface")?),
            std::mem::transmute::<*mut c_void, unsafe extern "C" fn(*mut Token, *const u32) -> i32>(export(c"slGetNewFrameToken")?),
            std::mem::transmute::<*mut c_void, unsafe extern "C" fn(*const Constants, Token, *const Viewport) -> i32>(export(
                c"slSetConstants",
            )?),
            std::mem::transmute::<*mut c_void, unsafe extern "C" fn(Token, *const Viewport, *const ResourceTag, u32, *mut c_void) -> i32>(
                export(c"slSetTagForFrame")?,
            ),
        )
    };
    // Kept for the run: Streamline may read the preferences' strings later.
    // Its own folder first, then DLSS's (the module's comment).
    // C3ERRORS: its own folder as one holding only the plugins asked for
    // ([`plugin_folder`]), where that can be made.
    let plugins = plugin_folder(&dir).unwrap_or_else(|| dir.clone());
    let paths: &'static [*const u16] = Box::leak(
        ngx_folders(&plugins, std::env::var_os("LARP_DLSS_PATH"), crate::dlss5::runtime_folder())
            .iter()
            .map(|p| Box::leak(wide(p).into_boxed_slice()).as_ptr())
            .collect::<Vec<_>>()
            .into_boxed_slice(),
    );
    let features: &'static [u32; 3] = &[FEATURE_DLSS_G, FEATURE_REFLEX, FEATURE_PCL];
    let preferences = Preferences {
        base: Base::new(Guid(0x1ca10965, 0xbf8e, 0x432b, [0x8d, 0xa1, 0x67, 0x16, 0xd8, 0x79, 0xfb, 0x14]), 1),
        show_console: false,
        log_level: 1,
        paths_to_plugins: paths.as_ptr(),
        num_paths_to_plugins: paths.len() as u32,
        path_to_logs_and_data: std::ptr::null(),
        allocate_callback: std::ptr::null(),
        release_callback: std::ptr::null(),
        log_message_callback: Some(log_message),
        // No over-the-air updates: only the signed files in the folder.
        flags: USE_MANUAL_HOOKING | DISABLE_CL_STATE_TRACKING | USE_FRAME_BASED_RESOURCE_TAGGING,
        features_to_load: features.as_ptr(),
        num_features_to_load: features.len() as u32,
        application_id: 0,
        engine: 0,
        engine_version: c"1.0".as_ptr(),
        project_id: c"6f1a7c9e-2b54-4d3f-9a1e-7c2d5b8e4f31".as_ptr(),
        render_api: 1,
    };
    // SAFETY: preferences of the SDK's layout, alive for the call (its
    // pointers for the run).
    let result = unsafe { sl_init(&preferences, SDK_VERSION) };
    if result != 0 {
        return Err(format!("slInit: result {result} (sl_result.h)"));
    }
    // From here Streamline is initialised: all of it is there, or it is
    // shut down again and the run goes on without it.
    let set_up = || -> Result<Api, String> {
        // Frame generation on this card, system and driver, before anything
        // is made for it: the card the host device is on.
        // SAFETY: the host device.
        let mut luid = unsafe { device.GetAdapterLuid() };
        let adapter = AdapterInfo {
            base: Base::new(Guid(0x0677315f, 0xa746, 0x4492, [0x9f, 0x42, 0xcb, 0x61, 0x42, 0xc9, 0xc3, 0xd4]), 1),
            device_luid: std::ptr::from_mut(&mut luid).cast(),
            device_luid_size_in_bytes: size_of_val(&luid) as u32,
            vk_physical_device: std::ptr::null_mut(),
        };
        // SAFETY: an adapter description of the SDK's layout, alive for the call.
        let result = unsafe { supported(FEATURE_DLSS_G, &adapter) };
        if result != 0 {
            return Err(format!(
                "DLSS frame generation is not supported here: slIsFeatureSupported result {result} (sl_result.h: 2 the \
                 driver is too old, 3 the system is, 4 hardware-accelerated GPU scheduling is off, 6 or 7 not on this \
                 card)"
            ));
        }
        // SAFETY: the host device, which lives as long as the process.
        let result = unsafe { set_device(device.as_raw()) };
        if result != 0 {
            return Err(format!("slSetD3DDevice: result {result}"));
        }
        let function = |feature: u32, name: &CStr| {
            let mut f = std::ptr::null_mut();
            // SAFETY: a feature number, a terminated name and the out pointer.
            let result = unsafe { feature_function(feature, name.as_ptr(), &mut f) };
            if result != 0 || f.is_null() {
                Err(format!("{}: result {result} (is its plugin in the folder?)", name.to_string_lossy()))
            } else {
                Ok(f)
            }
        };
        // SAFETY: each is the feature's function of that name, with its
        // signature from the SDK's `sl_dlss_g.h`, `sl_reflex.h` and `sl_pcl.h`.
        let api = unsafe {
            Api {
                upgrade_interface,
                new_frame_token,
                set_constants,
                set_tag_for_frame,
                dlssg_set_options: std::mem::transmute::<*mut c_void, unsafe extern "C" fn(*const Viewport, *const DlssgOptions) -> i32>(
                    function(FEATURE_DLSS_G, c"slDLSSGSetOptions")?,
                ),
                dlssg_get_state: std::mem::transmute::<
                    *mut c_void,
                    unsafe extern "C" fn(*const Viewport, *mut DlssgState, *const DlssgOptions) -> i32,
                >(function(FEATURE_DLSS_G, c"slDLSSGGetState")?),
                reflex_set_options: std::mem::transmute::<*mut c_void, unsafe extern "C" fn(*const ReflexOptions) -> i32>(function(
                    FEATURE_REFLEX,
                    c"slReflexSetOptions",
                )?),
                reflex_sleep: std::mem::transmute::<*mut c_void, unsafe extern "C" fn(Token) -> i32>(function(
                    FEATURE_REFLEX,
                    c"slReflexSleep",
                )?),
                pcl_set_marker: std::mem::transmute::<*mut c_void, unsafe extern "C" fn(u32, Token) -> i32>(function(
                    FEATURE_PCL,
                    c"slPCLSetMarker",
                )?),
            }
        };
        Ok(api)
    };
    let api = set_up();
    if api.is_err() {
        // SAFETY: Streamline's own shutdown, after its init; nothing of ours holds anything of it.
        unsafe { shutdown() };
    }
    api
}

/// Checks the Authenticode signature of `path` (`WinVerifyTrust`, no
/// prompt, no revocation lookup).
fn verify_signature(path: &std::path::Path) -> Result<(), String> {
    #[repr(C)]
    struct FileInfo {
        size: u32,
        path: *const u16,
        file: *mut c_void,
        subject: *const Guid,
    }
    #[repr(C)]
    struct TrustData {
        size: u32,
        policy_callback_data: *mut c_void,
        sip_client_data: *mut c_void,
        ui_choice: u32,
        revocation_checks: u32,
        union_choice: u32,
        file: *mut FileInfo,
        state_action: u32,
        state_data: *mut c_void,
        url_reference: *const u16,
        provider_flags: u32,
        ui_context: u32,
        signature_settings: *mut c_void,
    }
    #[link(name = "wintrust")]
    unsafe extern "system" {
        fn WinVerifyTrust(window: *mut c_void, action: *const Guid, data: *mut TrustData) -> i32;
    }
    const GENERIC_VERIFY_V2: Guid = Guid(0x00aac56b, 0xcd44, 0x11d0, [0x8c, 0xc2, 0x00, 0xc0, 0x4f, 0xc2, 0x95, 0xee]);
    let name = wide(path.as_os_str());
    let mut file = FileInfo { size: size_of::<FileInfo>() as u32, path: name.as_ptr(), file: std::ptr::null_mut(), subject: std::ptr::null() };
    let mut data = TrustData {
        size: size_of::<TrustData>() as u32,
        policy_callback_data: std::ptr::null_mut(),
        sip_client_data: std::ptr::null_mut(),
        ui_choice: 2,        // WTD_UI_NONE
        revocation_checks: 0, // WTD_REVOKE_NONE
        union_choice: 1,     // WTD_CHOICE_FILE
        file: &mut file,
        state_action: 1, // WTD_STATEACTION_VERIFY
        state_data: std::ptr::null_mut(),
        url_reference: std::ptr::null(),
        provider_flags: 0x10, // WTD_REVOCATION_CHECK_NONE
        ui_context: 0,
        signature_settings: std::ptr::null_mut(),
    };
    // SAFETY: structures of the layouts `wintrust.h` gives, alive for the
    // calls; the state is closed again.
    let status = unsafe {
        let status = WinVerifyTrust(std::ptr::null_mut(), &GENERIC_VERIFY_V2, &mut data);
        data.state_action = 2; // WTD_STATEACTION_CLOSE
        WinVerifyTrust(std::ptr::null_mut(), &GENERIC_VERIFY_V2, &mut data);
        status
    };
    if status != 0 {
        return Err(format!("{} is not validly signed (WinVerifyTrust {:#010x})", path.display(), status as u32));
    }
    Ok(())
}

/// `factory` as Streamline's proxy, through which the swap chain is made;
/// `None` without Streamline or if it refused.
pub(crate) fn upgrade_factory(factory: &IDXGIFactory2) -> Option<IDXGIFactory2> {
    let api = api()?;
    // The proxy takes over this reference.
    let mut raw = factory.clone().into_raw();
    // SAFETY: a DXGI factory's pointer with a reference of its own.
    let result = unsafe { (api.upgrade_interface)(&mut raw) };
    // SAFETY: on success the proxy, else the factory, each with that reference.
    let upgraded = unsafe { IDXGIFactory2::from_raw(raw) };
    if result != 0 {
        tracing::error!(result, "Streamline: slUpgradeInterface refused the factory; the swap chain is the system's and DLSS frame generation shows no frames of its own");
        return None;
    }
    Some(upgraded)
}

fn token(api: &Api, frame: u64) -> Option<Token> {
    let index = frame as u32;
    let mut token: Token = std::ptr::null();
    // SAFETY: the out pointer and the frame's number.
    let result = unsafe { (api.new_frame_token)(&mut token, &index) };
    (result == 0 && !token.is_null()).then_some(token)
}

fn viewport() -> Viewport {
    Viewport { base: Base::new(Guid(0x171b6435, 0x9b3c, 0x4fc8, [0x99, 0x94, 0xfb, 0xe5, 0x25, 0x69, 0xaa, 0xa4]), 1), value: 0 }
}

/// Results other than success, said once each per call.
fn said(call: &'static str, result: i32) {
    use std::sync::Mutex;
    static SAID: Mutex<Vec<(&str, i32)>> = Mutex::new(Vec::new());
    if result == 0 {
        return;
    }
    let mut seen = SAID.lock().unwrap_or_else(|e| e.into_inner());
    if !seen.contains(&(call, result)) {
        seen.push((call, result));
        tracing::warn!(result, "Streamline: {call} did not succeed (sl_result.h; said once per result)");
    }
}

/// Reflex's mode through Streamline: 0 off, 1 low latency, 2 with boost.
/// False if Streamline refused it.
pub(crate) fn reflex_mode(mode: u32) -> bool {
    let Some(api) = api() else { return false };
    let options = ReflexOptions {
        base: Base::new(Guid(0xf03af81a, 0x6d0b, 0x4902, [0xa6, 0x51, 0xc4, 0x96, 0x5e, 0x21, 0x54, 0x34]), 1),
        mode,
        frame_limit_us: 0,
        use_markers_to_optimize: true,
        virtual_key: 0,
        id_thread: 0,
    };
    // SAFETY: options of the SDK's layout, alive for the call.
    let result = unsafe { (api.reflex_set_options)(&options) };
    said("slReflexSetOptions", result);
    result == 0
}

/// Reflex's sleep before the simulation of frame `frame`.
pub(crate) fn reflex_sleep(frame: u64) -> bool {
    let Some(api) = api() else { return false };
    let Some(token) = token(api, frame) else { return false };
    // SAFETY: a token Streamline gave.
    let result = unsafe { (api.reflex_sleep)(token) };
    said("slReflexSleep", result);
    result == 0
}

/// A latency marker (`PCLMarker`: 0 simulation start .. 5 present end) for
/// frame `frame`.
pub(crate) fn marker(kind: u32, frame: u64) -> bool {
    let Some(api) = api() else { return false };
    let Some(token) = token(api, frame) else { return false };
    // SAFETY: a marker of the enum and a token Streamline gave.
    let result = unsafe { (api.pcl_set_marker)(kind, token) };
    said("slPCLSetMarker", result);
    result == 0
}

/// The camera of frame `frame`.
pub(crate) fn set_constants(frame: u64, constants: &Constants) -> bool {
    let Some(api) = api() else { return false };
    let Some(token) = token(api, frame) else { return false };
    let viewport = viewport();
    // SAFETY: constants of the SDK's layout and a token Streamline gave.
    let result = unsafe { (api.set_constants)(constants, token, &viewport) };
    said("slSetConstants", result);
    result == 0
}

/// One of frame `frame`'s inputs: a texture of ours in legacy state
/// `state`, and the part of it the frame uses.
pub(crate) struct Tag<'a> {
    pub texture: &'a ID3D12Resource,
    pub state: u32,
    pub extent: Extent,
}

/// Tags frame `frame`'s depth, motion vectors and (if there is one) its
/// HUD-less picture on `list`, which runs before its present: Streamline
/// copies each there.
pub(crate) fn tag(frame: u64, list: &ID3D12GraphicsCommandList, depth: Tag, vectors: Tag, hudless: Option<Tag>) -> bool {
    let Some(api) = api() else { return false };
    let Some(token) = token(api, frame) else { return false };
    let resource = |t: &Tag| {
        // SAFETY: a live texture of ours.
        let desc = unsafe { t.texture.GetDesc() };
        Resource {
            base: Base::new(Guid(0x3a9d70cf, 0x2418, 0x4b72, [0x83, 0x91, 0x13, 0xf8, 0x72, 0x1c, 0x72, 0x61]), 1),
            kind: 0,
            native: t.texture.as_raw(),
            memory: std::ptr::null_mut(),
            view: std::ptr::null_mut(),
            state: t.state,
            width: desc.Width as u32,
            height: desc.Height,
            native_format: desc.Format.0 as u32,
            mip_levels: u32::from(desc.MipLevels),
            array_layers: u32::from(desc.DepthOrArraySize),
            gpu_virtual_address: 0,
            flags: desc.Flags.0 as u32,
            usage: 0,
            internal_flags: 0,
            reserved: 0,
        }
    };
    let mut resources: Vec<(Resource, u32, Extent)> =
        vec![(resource(&depth), BUFFER_DEPTH, depth.extent), (resource(&vectors), BUFFER_MOTION_VECTORS, vectors.extent)];
    if let Some(h) = &hudless {
        resources.push((resource(h), BUFFER_HUDLESS, h.extent));
    }
    let tags: Vec<ResourceTag> = resources
        .iter_mut()
        .map(|(r, kind, extent)| ResourceTag {
            base: Base::new(Guid(0x4c6a5aad, 0xb445, 0x496c, [0x87, 0xff, 0x1a, 0xf3, 0x84, 0x5b, 0xe6, 0x53]), 1),
            resource: r,
            kind: *kind,
            lifecycle: ONLY_VALID_NOW,
            extent: *extent,
        })
        .collect();
    let viewport = viewport();
    // SAFETY: tags of the SDK's layout over resources alive for the call;
    // an open list of ours.
    let result = unsafe { (api.set_tag_for_frame)(token, &viewport, tags.as_ptr(), tags.len() as u32, list.as_raw()) };
    said("slSetTagForFrame", result);
    result == 0
}

/// C3ERRORS (docs/topics/core3-additions.md "Errors"): frame `frame`'s
/// back buffer extent, `width` by `height` from the top left: a tag with no
/// resource, which Streamline takes without a list (DLSS-G's guide, "final
/// color subrect"; `resourceTaggingForFrame.cpp` copies nothing for it).
/// Without it DLSS-G's present said "Invalid backbuffer resource extent
/// (extent not provided)".
pub(crate) fn tag_backbuffer(frame: u64, width: u32, height: u32) -> bool {
    let Some(api) = api() else { return false };
    let Some(token) = token(api, frame) else { return false };
    let tag = ResourceTag {
        base: Base::new(Guid(0x4c6a5aad, 0xb445, 0x496c, [0x87, 0xff, 0x1a, 0xf3, 0x84, 0x5b, 0xe6, 0x53]), 1),
        resource: std::ptr::null_mut(),
        kind: BUFFER_BACKBUFFER,
        lifecycle: ONLY_VALID_NOW,
        extent: Extent { top: 0, left: 0, width, height },
    };
    let viewport = viewport();
    // SAFETY: one tag of the SDK's layout, no resource, alive for the call.
    let result = unsafe { (api.set_tag_for_frame)(token, &viewport, &tag, 1, std::ptr::null_mut()) };
    said("slSetTagForFrame (the back buffer's extent)", result);
    result == 0
}

/// The DLSS-G options last given: 0 for none yet, else 1 + mode * 8 +
/// frames generated.
static GIVEN: AtomicU32 = AtomicU32::new(0);

/// C3ERRORS: whether DLSS-G was last told on ([`dlssg`]).
pub(crate) fn dlssg_on() -> bool {
    let key = GIVEN.load(Relaxed);
    key != 0 && (key - 1) / 8 == 1
}

/// DLSS-G on (`count` frames generated to each of the title's) or off,
/// for the presents after this; given only where it changes. Its resources
/// are kept while it is off, so it comes back without a stall.
pub(crate) fn dlssg(on: bool, count: u32) -> bool {
    let Some(api) = api() else { return false };
    let key = 1 + u32::from(on) * 8 + count;
    if GIVEN.load(Relaxed) == key {
        return true;
    }
    let options = DlssgOptions {
        base: Base::new(Guid(0xfac5f1cb, 0x2dfd, 0x4f36, [0xa1, 0xe6, 0x3a, 0x9e, 0x86, 0x52, 0x56, 0xc5]), 5),
        mode: u32::from(on),
        num_frames_to_generate: count.max(1),
        flags: RETAIN_RESOURCES_WHEN_OFF | if crate::dlssfg::only_generated() { SHOW_ONLY_GENERATED } else { 0 },
        dynamic_res_width: 0,
        dynamic_res_height: 0,
        num_back_buffers: 0,
        mvec_depth_width: 0,
        mvec_depth_height: 0,
        color_width: 0,
        color_height: 0,
        color_buffer_format: 0,
        mvec_buffer_format: 0,
        depth_buffer_format: 0,
        hudless_buffer_format: 0,
        ui_buffer_format: 0,
        on_error_callback: std::ptr::null(),
        reserved15: 2,
        queue_parallelism_mode: 0,
        enable_user_interface_recomposition: 0,
        dynamic_target_frame_rate: 0.0,
    };
    let viewport = viewport();
    // SAFETY: options of the SDK's layout, alive for the call.
    let result = unsafe { (api.dlssg_set_options)(&viewport, &options) };
    said("slDLSSGSetOptions", result);
    if result == 0 {
        GIVEN.store(key, Relaxed);
        tracing::debug!(on, count, "Streamline: DLSS-G options given");
    }
    result == 0
}

/// DLSS-G's state: its status bits (`DLSSGStatus`, 0 fine), the frames it
/// presented to each of the title's since the last ask, and the most it
/// can generate to one.
pub(crate) fn dlssg_state() -> Option<(u32, u32, u32)> {
    let api = api()?;
    let mut state = DlssgState {
        base: Base::new(Guid(0xcc8ac8e1, 0xa179, 0x44f5, [0x97, 0xfa, 0xe7, 0x41, 0x12, 0xf9, 0xbc, 0x61]), 4),
        estimated_vram_usage_in_bytes: 0,
        status: 0,
        min_width_or_height: 0,
        num_frames_actually_presented: 0,
        num_frames_to_generate_max: 0,
        reserved4: 0,
        is_vsync_support_available: 0,
        inputs_processing_completion_fence: std::ptr::null_mut(),
        last_present_inputs_processing_completion_fence_value: 0,
        is_dynamic_mfg_supported: 0,
    };
    let viewport = viewport();
    // SAFETY: a state of the SDK's layout for it to write; no options.
    let result = unsafe { (api.dlssg_get_state)(&viewport, &mut state, std::ptr::null()) };
    said("slDLSSGGetState", result);
    (result == 0).then_some((state.status, state.num_frames_actually_presented, state.num_frames_to_generate_max))
}

/// C3ERRORS.
#[cfg(test)]
mod tests {
    use super::*;

    /// Streamline's clone check reads `GetDesc().Alignment` (`log_message`):
    /// on the card, a texture made with alignment 0 reports its placement
    /// alignment, not 0.
    #[test]
    fn a_made_texture_reports_its_alignment() {
        use windows::Win32::Graphics::Direct3D12::*;
        use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT_R8G8B8A8_UNORM, DXGI_SAMPLE_DESC};
        let card = crate::ported::testcard::Card::new();
        let desc = D3D12_RESOURCE_DESC {
            Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE2D,
            Alignment: 0,
            Width: 1920,
            Height: 1080,
            DepthOrArraySize: 1,
            MipLevels: 1,
            Format: DXGI_FORMAT_R8G8B8A8_UNORM,
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            Layout: D3D12_TEXTURE_LAYOUT_UNKNOWN,
            Flags: D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET,
        };
        let mut texture: Option<ID3D12Resource> = None;
        // SAFETY: plain creation of a committed texture.
        unsafe {
            card.device.CreateCommittedResource(
                &D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_DEFAULT, ..Default::default() },
                D3D12_HEAP_FLAG_NONE,
                &desc,
                D3D12_RESOURCE_STATE_COMMON,
                None,
                &mut texture,
            )
        }
        .expect("a texture");
        // SAFETY: a live texture.
        let reported = unsafe { texture.expect("a texture").GetDesc() }.Alignment;
        println!("made with alignment 0, GetDesc says {reported}");
        assert_ne!(reported, 0, "D3D12 gives back the alignment asked for: Streamline's warning would be about larp's textures");
    }

    #[test]
    fn the_alignment_note_is_streamlines_clone_check_only() {
        let note = "[05-58-57][streamline][warn][tid:1][1s:0ms:0us]d3d12.cpp:2502[cloneResource] One or more tagged \
                    resources use an unsupported alignment that is being overridden to 0 (e.g. resource \
                    'nv.sl.dlss_g.clone.dlfg-output_0': alignment 65536). Further occurrences are not logged.";
        assert!(alignment_note(note));
        assert!(!alignment_note("[cloneResource] One or more tagged resources use unsupported clone flags"));
        assert!(!alignment_note("dlfgPresent.cpp:1323[presentCommon] Frame rate over 100.00ms, reseting frame timer"));
    }

    /// C3NORT errors71: c3nort70play's pacing warnings, each of its kind.
    #[test]
    fn pacing_warnings_are_told_apart() {
        let line = |s: &str| format!("[21-24-02][streamline][warn][tid:15240][577s:712ms:773us]{s}");
        let kind = |s: &str| pacing_kind(&line(s)).map(|k| k as usize);
        assert_eq!(kind("flipMetering.cpp:182[setFlipConfig] FC feedback: 1"), Some(PacingKind::FlipFeedback as usize));
        assert_eq!(
            kind("dlfgPresent.cpp:1323[presentCommon] Frame rate over 100.00ms, reseting frame timer"),
            Some(PacingKind::TimerReset as usize)
        );
        assert_eq!(
            kind("dlfgPresent.cpp:1563[presentFrame] Out of order frame - will skip the present."),
            Some(PacingKind::OutOfOrder as usize)
        );
        assert_eq!(kind("d3d12.cpp:2502[cloneResource] One or more tagged resources use unsupported clone flags"), None);
        // C3NORT fg73: sl.dlss_g 2.14.16's information at line 173 (0xad) of `setFlipConfig`.
        assert_eq!(
            kind("flipMetering.cpp:173[setFlipConfig] Achieved 'good' FC feedback state"),
            Some(PacingKind::FlipGood as usize)
        );
        // Counted with the time of the last.
        let (before, _) = pacing(PacingKind::OutOfOrder);
        pacing_note(&line("dlfgPresent.cpp:1563[presentFrame] Out of order frame - will skip the present."));
        let (after, ago) = pacing(PacingKind::OutOfOrder);
        assert_eq!(after, before + 1);
        assert!(ago.is_some_and(|d| d.as_secs() < 5), "{ago:?}");
    }

    /// C3NORT fg73: out of independent flip from the last bad flip
    /// feedback until the next "Achieved 'good'"; never before a bad one.
    #[test]
    fn independent_flip_is_lost_from_a_bad_answer_to_the_next_good_state() {
        use std::time::Duration;
        let at = Duration::from_millis;
        // The good state at the start (30 good answers), nothing bad yet.
        assert_eq!(no_iflip_since(0, 0, at(5_000)), None);
        assert_eq!(no_iflip_since(0, 1_200, at(5_000)), None);
        // "FC feedback: 1" at 138.4 s: lost since.
        assert_eq!(no_iflip_since(138_400, 1_200, at(140_000)), Some(at(1_600)));
        // "Achieved 'good'" at 141 s: in independent flip again.
        assert_eq!(no_iflip_since(138_400, 141_000, at(142_000)), None);
    }

    /// C3NORT errors76: DLSS-G's presenting and pacing information is told, the first
    /// [`PACER_INFO_MOST`] of each source line; others stay at the debug level.
    #[test]
    fn dlss_g_s_pacing_information_is_told_by_its_line() {
        let line = |s: &str| format!("[01-10-04][streamline][info][tid:32580][691s:382ms:786us]{s}");
        let flush = line("rsync.cpp:410[flush] RSYNC: Flush.");
        assert_eq!(pacer_source(&flush), Some("rsync.cpp:410[flush]"));
        assert_eq!(pacer_source(&line("dlfgPresent.cpp:99[presentCommon] x")), Some("dlfgPresent.cpp:99[presentCommon]"));
        assert_eq!(pacer_source(&line("d3d12.cpp:2502[cloneResource] x")), None);
        // Each source line counts apart, up to the most.
        let toggled = line("rsync.cpp:777[toggle] RSYNC: Status toggled to 1.");
        for n in 1..=PACER_INFO_MOST {
            assert_eq!(pacer_told(&flush), Some(n));
        }
        assert_eq!(pacer_told(&flush), None);
        assert_eq!(pacer_told(&toggled), Some(1));
    }

    /// C3NORT errors77: sl.dlss_g's focus rule and its interpolation's state changes are noted
    /// (each told, past the pacer's most); other lines are not. c3nort76play's own texts.
    #[test]
    fn dlss_g_s_focus_rule_and_interpolation_changes_are_noted() {
        let line = |s: &str| format!("[02-11-44][streamline][info][tid:37692][359s:570ms:438us]{s}");
        let lost = line("dlfgPresent.cpp:2549[shouldInterpolate] DLSS-G disabled: window not focused");
        let off = line(
            "dlfgPresent.cpp:1220[presentCommon] DLSS-G interpolation state changed from enabled to disabled \
             (mode=sl::DLSSGMode::eOn, numFramesToGenerate=1)",
        );
        let on = line("dlfgPresent.cpp:1220[presentCommon] DLSS-G interpolation state changed from disabled to enabled");
        assert!(!focus_note(&line("rsync.cpp:454[blockUntilWarmedUp] RSYNC: Blocked for warmup for 50 ms")));
        assert!(focus_note(&off));
        assert!(!INTERPOLATING.load(Relaxed) && INTERPOLATION_MS.load(Relaxed) > 0);
        assert!(focus_note(&on));
        assert!(INTERPOLATING.load(Relaxed));
        assert!(focus_note(&lost));
        assert!(FOCUS_LOST_MS.load(Relaxed) > 0);
        let words = focus_words();
        assert!(words.contains("DLSS-G's \"window not focused\" ") && words.contains("its interpolation enabled "), "{words}");
        // The FC feedback with a window over ours names it.
        let said = composed_over_ours("ours 0,0 3440x1440; over ours, top first: 1: ShareX.exe Avalonia-x topmost");
        assert!(said.contains("desktop composes the picture") && said.ends_with("ShareX.exe Avalonia-x topmost"), "{said}");
    }

    /// NGX's folders: DLSS's and DLSS 5's after the plugins', none twice,
    /// none empty.
    #[test]
    fn ngx_is_given_the_folders_of_dlss_and_dlss_5() {
        let plugins = std::path::Path::new(r"C:\sl");
        assert_eq!(
            ngx_folders(plugins, Some(r"C:\dlss".into()), Some(r"C:\dlss5".into())),
            [r"C:\sl", r"C:\dlss", r"C:\dlss5"]
        );
        assert_eq!(ngx_folders(plugins, Some(r"C:\sl".into()), Some(String::new())), [r"C:\sl"]);
        assert_eq!(ngx_folders(plugins, None, Some(r"C:\dlss5".into())), [r"C:\sl", r"C:\dlss5"]);
    }

    /// The folder holds the plugins asked for and every other file, and an
    /// unasked plugin left from before goes.
    #[test]
    fn the_plugin_folder_holds_only_the_plugins_asked_for() {
        let root = std::env::temp_dir().join(format!("larp-sl-plugins-test-{}", std::process::id()));
        let (source, base) = (root.join("source"), root.join("base"));
        std::fs::create_dir_all(&source).unwrap();
        for name in [
            "sl.interposer.dll",
            "sl.common.dll",
            "sl.dlss_g.dll",
            "sl.reflex.dll",
            "sl.pcl.dll",
            "sl.dlss.dll",
            "sl.nis.dll",
            "nvngx_dlssg.dll",
            "nvngx_dlss.dll",
        ] {
            std::fs::write(source.join(name), name.as_bytes()).unwrap();
        }
        std::fs::create_dir_all(base.join("streamline-plugins")).unwrap();
        std::fs::write(base.join("streamline-plugins").join("sl.deepdvc.dll"), b"old").unwrap();
        let ours = plugin_folder_in(&source, &base).expect("the folder");
        let mut names: Vec<String> =
            std::fs::read_dir(&ours).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
        names.sort();
        assert_eq!(
            names,
            ["nvngx_dlss.dll", "nvngx_dlssg.dll", "sl.common.dll", "sl.dlss_g.dll", "sl.pcl.dll", "sl.reflex.dll"]
        );
        assert_eq!(std::fs::read(ours.join("sl.dlss_g.dll")).unwrap(), b"sl.dlss_g.dll");
        // Again: nothing to do, the same answer.
        assert_eq!(plugin_folder_in(&source, &base), Some(ours));
        let _ = std::fs::remove_dir_all(&root);
    }
}
