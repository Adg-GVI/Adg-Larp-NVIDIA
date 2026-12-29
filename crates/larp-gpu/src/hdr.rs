//! C3HDR: HDR output (docs/topics/hdr.md).
//!
//! The title asks for HDR once, at its start: its display object
//! (image+0x5a38870, made by a static initialiser) calls
//! `XDisplayTryEnableHdrMode(PreferHdr, &info)` (image+0x5a38910). On
//! `Enabled` it marks the output as HDR capable (flag 4 at +0x268 of its
//! output entry), keeps the three luminances at +0x274, and lists each of
//! its five modes in R8G8B8A8, R10G10B10A2 and R16G16B16A16_FLOAT (one
//! format, R8G8B8A8, otherwise). Its question "is this output HDR"
//! (image+0x120140) then answers yes, and its frame end (image+0x24846d0)
//! posts every present with the game plane's colour space 12,
//! `DXGI_COLOR_SPACE_RGB_FULL_G2084_NONE_P2020` (HDR10: PQ, BT.2020), and the
//! interface plane first (0 otherwise: sRGB, BT.709).
//!
//! The layer's part:
//! - the answer ([`try_enable`]): `Enabled` only when the setting asks for
//!   it (`hdr`, `LARP_HDR`, off by default) and the display's output is in
//!   HDR (Windows' HDR on: the output's colour space is G2084), with the
//!   output's luminances; else `Disabled`, as before;
//! - the swap chain ([`swap_colour_space`], [`apply`]): the colour space the
//!   title gives the present's first plane, set with `SetColorSpace1` where
//!   the swap chain's format can carry it (PQ in 10 bits, linear in half
//!   floats); with the setting off the title gives 0 and nothing is set,
//!   which is DXGI's default.
//!
//! With the switch off nothing here runs past the setting's check.
//!
//! `LARP_HDR_FORCE=1` (C3HDR5, for tests, with the setting on): the title is told so whatever
//! Windows says of the display, which then shows the HDR10 picture as Windows maps it. What the
//! title renders and what is done to it can be read so on a display in SDR; how it looks cannot.

use std::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering};
use std::sync::{Mutex, OnceLock};

use windows::Win32::Graphics::Dxgi::Common::*;
use windows::Win32::Graphics::Dxgi::*;
use windows::core::Interface;

/// `XDisplayHdrModeResult`.
pub const ENABLED: u32 = 1;
pub const DISABLED: u32 = 2;

/// `XDisplayHdrModeInfo`, as the title receives it.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct ModeInfo {
    pub min_tone_map_luminance: f32,
    pub max_tone_map_luminance: f32,
    pub max_full_frame_tone_map_luminance: f32,
}

/// The display output HDR would show on: the primary monitor's.
#[derive(Debug, Clone, PartialEq)]
pub struct Display {
    pub name: String,
    pub colour_space: i32,
    pub bits: u32,
    pub min: f32,
    pub max: f32,
    pub full_frame: f32,
}

impl Display {
    /// Windows' HDR is on for this output: it composes in PQ, BT.2020.
    pub fn in_hdr(&self) -> bool {
        self.colour_space == DXGI_COLOR_SPACE_RGB_FULL_G2084_NONE_P2020.0
    }
}

/// The setting (`hdr`, `LARP_HDR`): what the next answer gives.
static WANTED: AtomicBool = AtomicBool::new(false);
/// The title was answered: the setting no longer changes this run.
static ANSWERED: AtomicBool = AtomicBool::new(false);
/// The answer was `Enabled`.
static ON: AtomicBool = AtomicBool::new(false);
/// Why it is off this run, for the menu's line.
static WHY: Mutex<String> = Mutex::new(String::new());
/// The swap chain's colour space as last set (`u32::MAX`: never).
static SET: AtomicU32 = AtomicU32::new(u32::MAX);

/// The settings' value, before the title asks (a change after it waits for
/// the next start).
pub fn ask(on: bool) {
    if !ANSWERED.load(Ordering::Acquire) {
        WANTED.store(on, Ordering::Release);
    }
}

/// The title was told HDR is on.
pub fn on() -> bool {
    ON.load(Ordering::Acquire)
}

/// The output's state, once: DXGI's description of the primary monitor's
/// output (the first output if none is marked primary).
pub fn display() -> Option<&'static Display> {
    static DISPLAY: OnceLock<Option<Display>> = OnceLock::new();
    DISPLAY
        .get_or_init(|| {
            let forced = std::env::var("LARP_HDR_FORCE").is_ok_and(|v| v.trim() == "1");
            if forced { Some(taken_for_hdr(probe())) } else { probe() }
        })
        .as_ref()
}

/// `LARP_HDR_FORCE`: the display as one in HDR with HDR10's common 1000 nits, and named so; as it
/// is where it is in HDR.
fn taken_for_hdr(found: Option<Display>) -> Display {
    match found {
        Some(d) if d.in_hdr() => d,
        d => Display {
            name: format!("{} (taken for a display in HDR: LARP_HDR_FORCE)", d.map(|d| d.name).unwrap_or_default()),
            colour_space: DXGI_COLOR_SPACE_RGB_FULL_G2084_NONE_P2020.0,
            bits: 10,
            min: 0.0,
            max: 1000.0,
            full_frame: 1000.0,
        },
    }
}

/// The title's HDR levels, in its nits: the unit of the light its composite pass makes (run c3hdr5b: 968 at most under a
/// peak of 1000), of which its last pass put 0.644 on the display there.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Levels {
    /// Its paper white, which it works out from its settings' `hdrIntensity` and
    /// `hdrPeakBrightness` (image+0x29128f0).
    pub white: f32,
    /// Its peak (`hdrPeakBrightness`).
    pub peak: f32,
}

/// Where the title keeps its two levels, each a `u32`; 0: not known for this build.
static LEVELS_AT: [AtomicUsize; 2] = [const { AtomicUsize::new(0) }; 2];

/// The addresses of the title's paper white and peak, once, before the title runs.
///
/// # Safety
/// Each is 0 or a `u32` of the title's image, mapped for the life of the process.
pub unsafe fn levels_at(white: usize, peak: usize) {
    LEVELS_AT[0].store(white, Ordering::Release);
    LEVELS_AT[1].store(peak, Ordering::Release);
}

/// The title's levels as they are now.
pub(crate) fn levels() -> Levels {
    let [white, peak] = [0, 1].map(|i| match LEVELS_AT[i].load(Ordering::Acquire) {
        0 => 0,
        // SAFETY: a `u32` of the title's image (`levels_at`); the title writes it whole.
        at => unsafe { (at as *const u32).read_volatile() },
    });
    levels_of(white, peak)
}

/// The levels the title's two words mean: what is outside its own ranges (70 to 1200 nits of paper
/// white, up to 10000 of peak) is taken as what it starts with, 300 and 1000.
fn levels_of(white: u32, peak: u32) -> Levels {
    let white = if (70..=1200).contains(&white) { white } else { 300 };
    let peak = if (1..=10000).contains(&peak) { peak } else { 1000 };
    Levels { white: white as f32, peak: peak.max(white) as f32 }
}

fn probe() -> Option<Display> {
    use windows::Win32::Foundation::POINT;
    use windows::Win32::Graphics::Gdi::{MONITOR_DEFAULTTOPRIMARY, MonitorFromPoint};
    // SAFETY: plain DXGI queries.
    unsafe {
        let primary = MonitorFromPoint(POINT { x: 0, y: 0 }, MONITOR_DEFAULTTOPRIMARY);
        let factory: IDXGIFactory1 = CreateDXGIFactory1().ok()?;
        let mut first = None;
        let mut a = 0;
        while let Ok(adapter) = factory.EnumAdapters1(a) {
            a += 1;
            let mut o = 0;
            while let Ok(output) = adapter.EnumOutputs(o) {
                o += 1;
                let Ok(output) = output.cast::<IDXGIOutput6>() else { continue };
                let Ok(d) = output.GetDesc1() else { continue };
                let len = d.DeviceName.iter().position(|&c| c == 0).unwrap_or(d.DeviceName.len());
                let display = Display {
                    name: String::from_utf16_lossy(&d.DeviceName[..len]),
                    colour_space: d.ColorSpace.0,
                    bits: d.BitsPerColor,
                    min: d.MinLuminance,
                    max: d.MaxLuminance,
                    full_frame: d.MaxFullFrameLuminance,
                };
                if d.Monitor == primary {
                    return Some(display);
                }
                first.get_or_insert(display);
            }
        }
        first
    }
}

/// What the title is told: the result and the luminances (pure, for the
/// tests).
pub fn answer(wanted: bool, display: Option<&Display>) -> Result<ModeInfo, String> {
    if !wanted {
        return Err("off (the setting)".to_owned());
    }
    let Some(d) = display else {
        return Err("asked for, but DXGI names no display output".to_owned());
    };
    if !d.in_hdr() {
        return Err(format!(
            "asked for, but {} is not in HDR (its colour space is {}; turn on Windows' HDR for it)",
            d.name, d.colour_space
        ));
    }
    // A display that reports no luminances: HDR10's common 1000 nits.
    let max = if d.max > 0.0 { d.max } else { 1000.0 };
    let full = if d.full_frame > 0.0 { d.full_frame.min(max) } else { max };
    Ok(ModeInfo {
        min_tone_map_luminance: d.min.max(0.0),
        max_tone_map_luminance: max,
        max_full_frame_tone_map_luminance: full,
    })
}

/// `XDisplayTryEnableHdrMode`: the result, the luminances written to `info`
/// when it is `Enabled` and given. Said once in the log.
pub fn try_enable(preference: u32, info: Option<&mut ModeInfo>) -> u32 {
    let wanted = WANTED.load(Ordering::Acquire);
    ANSWERED.store(true, Ordering::Release);
    let first = !ANSWERED_ONCE.swap(true, Ordering::AcqRel);
    match answer(wanted, if wanted { display() } else { None }) {
        Ok(mode) => {
            ON.store(true, Ordering::Release);
            if first {
                let d = display();
                tracing::info!(
                    preference,
                    display = d.map(|d| d.name.as_str()).unwrap_or_default(),
                    bits = d.map_or(0, |d| d.bits),
                    min_nits = mode.min_tone_map_luminance,
                    max_nits = mode.max_tone_map_luminance,
                    full_frame_nits = mode.max_full_frame_tone_map_luminance,
                    "HDR: on: the title is told its display is in HDR"
                );
            }
            if let Some(info) = info {
                *info = mode;
            }
            ENABLED
        }
        Err(why) => {
            if first {
                if wanted {
                    tracing::warn!(preference, "HDR: {why}; the title renders SDR");
                } else {
                    tracing::info!(preference, "HDR: {why}; the title renders SDR");
                }
            }
            *WHY.lock().unwrap_or_else(|e| e.into_inner()) = why;
            DISABLED
        }
    }
}
static ANSWERED_ONCE: AtomicBool = AtomicBool::new(false);

/// The colour space to set on a swap chain of `format` for a present whose
/// first plane the title gave `plane` (a `DXGI_COLOR_SPACE_TYPE`); `None`:
/// leave it (an SDR plane, or one the format cannot carry).
pub fn swap_colour_space(plane: u32, format: DXGI_FORMAT) -> Option<DXGI_COLOR_SPACE_TYPE> {
    let want = DXGI_COLOR_SPACE_TYPE(plane as i32);
    let fits = match want {
        DXGI_COLOR_SPACE_RGB_FULL_G22_NONE_P709 => true,
        DXGI_COLOR_SPACE_RGB_FULL_G2084_NONE_P2020 => format == DXGI_FORMAT_R10G10B10A2_UNORM,
        DXGI_COLOR_SPACE_RGB_FULL_G10_NONE_P709 => format == DXGI_FORMAT_R16G16B16A16_FLOAT,
        _ => false,
    };
    fits.then_some(want)
}

/// Sets `plane`'s colour space on `swap_chain` (of `format`) where it
/// changed: after a resize (`resized`) again. Said once for each colour
/// space and format; a plane that is not SDR and cannot be shown is said
/// as a warning once.
pub fn apply(swap_chain: &IDXGISwapChain3, plane: u32, format: DXGI_FORMAT, resized: bool) {
    let last = SET.load(Ordering::Relaxed);
    let sdr = DXGI_COLOR_SPACE_RGB_FULL_G22_NONE_P709.0 as u32;
    // An SDR plane on a swap chain never set otherwise: DXGI's default, as
    // before (nothing is called with HDR off).
    if plane == sdr && (last == u32::MAX || last == sdr) {
        SET.store(plane, Ordering::Relaxed);
        return;
    }
    if !resized && last == plane {
        return;
    }
    let Some(space) = swap_colour_space(plane, format) else {
        static SAID: AtomicBool = AtomicBool::new(false);
        if !SAID.swap(true, Ordering::Relaxed) {
            tracing::warn!(
                colour_space = plane,
                format = format.0,
                "swap chain: the title's colour space does not fit the swap chain's format; left as it is (said once)"
            );
        }
        SET.store(plane, Ordering::Relaxed);
        return;
    };
    // SAFETY: our swap chain; no back buffer is held across the call.
    let set = unsafe {
        let support = swap_chain.CheckColorSpaceSupport(space).unwrap_or(0);
        if support & DXGI_SWAP_CHAIN_COLOR_SPACE_SUPPORT_FLAG_PRESENT.0 as u32 == 0 {
            Err(format!("not supported for presentation (support flags {support:#x})"))
        } else {
            swap_chain.SetColorSpace1(space).map_err(|e| e.to_string())
        }
    };
    SET.store(plane, Ordering::Relaxed);
    match set {
        Ok(()) => tracing::info!(
            colour_space = space.0,
            name = colour_space_name(space),
            format = format.0,
            "swap chain: colour space set"
        ),
        Err(e) => tracing::warn!(colour_space = space.0, format = format.0, error = %e, "swap chain: colour space not set"),
    }
}

/// A colour space's name for the log.
pub fn colour_space_name(space: DXGI_COLOR_SPACE_TYPE) -> &'static str {
    match space {
        DXGI_COLOR_SPACE_RGB_FULL_G22_NONE_P709 => "sRGB (BT.709)",
        DXGI_COLOR_SPACE_RGB_FULL_G10_NONE_P709 => "scRGB (linear, BT.709)",
        DXGI_COLOR_SPACE_RGB_FULL_G2084_NONE_P2020 => "HDR10 (PQ, BT.2020)",
        _ => "other",
    }
}

/// Whether the picture presented is HDR10 (PQ): for frame generation's
/// transfer function.
pub fn presenting_pq() -> bool {
    SET.load(Ordering::Relaxed) == DXGI_COLOR_SPACE_RGB_FULL_G2084_NONE_P2020.0 as u32
}

/// The menu's line.
pub fn status() -> String {
    if on() {
        let d = display();
        format!(
            "This run: HDR10 on {} (up to {} nits).",
            d.map(|d| d.name.as_str()).unwrap_or("the display"),
            d.map_or(0.0, |d| d.max)
        )
    } else if ANSWERED.load(Ordering::Acquire) {
        format!("This run: SDR; HDR {}.", WHY.lock().unwrap_or_else(|e| e.into_inner()))
    } else {
        String::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn display(space: DXGI_COLOR_SPACE_TYPE, max: f32, full: f32) -> Display {
        Display { name: "\\\\.\\DISPLAY1".to_owned(), colour_space: space.0, bits: 10, min: 0.01, max, full_frame: full }
    }

    #[test]
    fn off_is_disabled_whatever_the_display() {
        let hdr = display(DXGI_COLOR_SPACE_RGB_FULL_G2084_NONE_P2020, 1000.0, 600.0);
        assert!(answer(false, Some(&hdr)).is_err());
        assert!(answer(false, None).is_err());
    }

    #[test]
    fn on_is_enabled_only_on_a_display_in_hdr_with_its_luminances() {
        let sdr = display(DXGI_COLOR_SPACE_RGB_FULL_G22_NONE_P709, 400.0, 400.0);
        assert!(answer(true, Some(&sdr)).is_err());
        assert!(answer(true, None).is_err());
        let hdr = display(DXGI_COLOR_SPACE_RGB_FULL_G2084_NONE_P2020, 1015.0, 650.0);
        let mode = answer(true, Some(&hdr)).expect("enabled");
        assert_eq!(
            mode,
            ModeInfo { min_tone_map_luminance: 0.01, max_tone_map_luminance: 1015.0, max_full_frame_tone_map_luminance: 650.0 }
        );
        // No luminances reported: HDR10's 1000 nits, the full frame no brighter than the peak.
        let bare = display(DXGI_COLOR_SPACE_RGB_FULL_G2084_NONE_P2020, 0.0, 0.0);
        assert_eq!(answer(true, Some(&bare)).unwrap().max_full_frame_tone_map_luminance, 1000.0);
    }

    /// `LARP_HDR_FORCE` makes an SDR display, or none, one the title is told is in HDR; one that is
    /// in HDR keeps its own luminances.
    #[test]
    fn a_display_taken_for_hdr_is_answered_as_one() {
        let sdr = display(DXGI_COLOR_SPACE_RGB_FULL_G22_NONE_P709, 400.0, 400.0);
        for found in [Some(sdr), None] {
            let mode = answer(true, Some(&taken_for_hdr(found))).expect("enabled");
            assert_eq!(mode.max_tone_map_luminance, 1000.0);
        }
        let hdr = display(DXGI_COLOR_SPACE_RGB_FULL_G2084_NONE_P2020, 1015.0, 650.0);
        assert_eq!(taken_for_hdr(Some(hdr.clone())), hdr);
    }

    /// The title's levels are its two words, or its own starting values where a word is none.
    #[test]
    fn the_titles_levels_are_read_within_its_ranges() {
        assert_eq!(levels_of(203, 600), Levels { white: 203.0, peak: 600.0 });
        assert_eq!(levels_of(0, 0), Levels { white: 300.0, peak: 1000.0 });
        assert_eq!(levels_of(u32::MAX, u32::MAX), Levels { white: 300.0, peak: 1000.0 });
        assert_eq!(levels_of(800, 400), Levels { white: 800.0, peak: 800.0 });
    }

    #[test]
    fn mode_info_has_the_gdk_layout() {
        assert_eq!(std::mem::size_of::<ModeInfo>(), 12);
    }

    #[test]
    fn the_titles_colour_space_is_set_only_where_the_format_carries_it() {
        let pq = DXGI_COLOR_SPACE_RGB_FULL_G2084_NONE_P2020.0 as u32;
        let linear = DXGI_COLOR_SPACE_RGB_FULL_G10_NONE_P709.0 as u32;
        assert_eq!(swap_colour_space(pq, DXGI_FORMAT_R10G10B10A2_UNORM), Some(DXGI_COLOR_SPACE_RGB_FULL_G2084_NONE_P2020));
        assert_eq!(swap_colour_space(pq, DXGI_FORMAT_R8G8B8A8_UNORM), None);
        assert_eq!(swap_colour_space(linear, DXGI_FORMAT_R16G16B16A16_FLOAT), Some(DXGI_COLOR_SPACE_RGB_FULL_G10_NONE_P709));
        assert_eq!(swap_colour_space(linear, DXGI_FORMAT_R10G10B10A2_UNORM), None);
        assert_eq!(swap_colour_space(0, DXGI_FORMAT_R8G8B8A8_UNORM), Some(DXGI_COLOR_SPACE_RGB_FULL_G22_NONE_P709));
    }

    /// On the card: a 10-bit flip swap chain (for composition, so no window
    /// shows) takes HDR10's colour space through [`apply`] and presents a
    /// PQ frame; DXGI reports the colour space presentable whether or not
    /// the display is in HDR (Windows maps it to the display).
    #[test]
    fn a_ten_bit_swap_chain_takes_hdr10_and_presents_on_the_card() {
        use windows::Win32::Graphics::Direct3D12::*;
        let card = crate::ported::testcard::Card::new();
        // SAFETY: plain creation and use of objects of ours.
        unsafe {
            let factory: IDXGIFactory2 = CreateDXGIFactory2(DXGI_CREATE_FACTORY_FLAGS(0)).expect("a factory");
            let desc = DXGI_SWAP_CHAIN_DESC1 {
                Width: 64,
                Height: 64,
                Format: DXGI_FORMAT_R10G10B10A2_UNORM,
                SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
                BufferCount: 2,
                Scaling: DXGI_SCALING_STRETCH,
                SwapEffect: DXGI_SWAP_EFFECT_FLIP_DISCARD,
                AlphaMode: DXGI_ALPHA_MODE_IGNORE,
                ..Default::default()
            };
            let swap_chain = factory
                .CreateSwapChainForComposition(&card.queue, &desc, None)
                .expect("a composition swap chain")
                .cast::<IDXGISwapChain3>()
                .expect("IDXGISwapChain3");
            let pq = DXGI_COLOR_SPACE_RGB_FULL_G2084_NONE_P2020;
            let support = swap_chain.CheckColorSpaceSupport(pq).expect("support asked");
            assert_ne!(support & DXGI_SWAP_CHAIN_COLOR_SPACE_SUPPORT_FLAG_PRESENT.0 as u32, 0, "HDR10 presentable");
            SET.store(u32::MAX, Ordering::Relaxed);
            apply(&swap_chain, pq.0 as u32, DXGI_FORMAT_R10G10B10A2_UNORM, false);
            assert!(presenting_pq());
            // A PQ frame: clear to 203 nits' code value (0.58) and present.
            let back: ID3D12Resource = swap_chain.GetBuffer(swap_chain.GetCurrentBackBufferIndex()).expect("a back buffer");
            let heap: ID3D12DescriptorHeap = card
                .device
                .CreateDescriptorHeap(&D3D12_DESCRIPTOR_HEAP_DESC {
                    Type: D3D12_DESCRIPTOR_HEAP_TYPE_RTV,
                    NumDescriptors: 1,
                    ..Default::default()
                })
                .expect("a heap");
            let rtv = heap.GetCPUDescriptorHandleForHeapStart();
            card.device.CreateRenderTargetView(&back, None, rtv);
            let barrier = |from, to| crate::host::transition(&back, from, to);
            card.list.ResourceBarrier(&[barrier(D3D12_RESOURCE_STATE_PRESENT, D3D12_RESOURCE_STATE_RENDER_TARGET)]);
            card.list.ClearRenderTargetView(rtv, &[0.58, 0.58, 0.58, 1.0], None);
            card.list.ResourceBarrier(&[barrier(D3D12_RESOURCE_STATE_RENDER_TARGET, D3D12_RESOURCE_STATE_PRESENT)]);
            let mut card = card;
            card.run();
            swap_chain.Present(0, DXGI_PRESENT(0)).ok().expect("presented");
            // Back to SDR: the colour space follows the plane's.
            apply(&swap_chain, 0, DXGI_FORMAT_R10G10B10A2_UNORM, false);
            assert!(!presenting_pq());
            drop(back);
        }
    }
}
