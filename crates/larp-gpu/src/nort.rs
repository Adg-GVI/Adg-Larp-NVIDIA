//! CGBJ C3NORT: the title's ray tracing off, its trace programs run as replacement shaders that
//! trace no rays (`docs/topics/ray-tracing-off.md`).
//!
//! The setting (`ray_tracing`, `LARP_RAY_TRACING`, the F10 menu's Ray tracing; on by default) is
//! read once, before the title starts (`apps/larp` `run`), and holds for the run:
//!
//! - **off**: the layer makes no host ray tracing (`crate::rt` `make_ready` answers none, as on a
//!   card below tier 1.1): the title's structure builds make nothing, and a program that would
//!   bind a host structure has its dispatch dropped, unless the second replacement set
//!   (`shaders/replace-nort`, `crate::shader_replace` "the set without ray tracing") has a file
//!   for it, which binds no structure;
//! - **on**: as before this setting: host structures on the card's RT cores where the card has
//!   tier 1.1, and the second set is not used.

use std::sync::atomic::{AtomicU8, Ordering};

/// 0 not set (on), 1 on, 2 off.
static CHOICE: AtomicU8 = AtomicU8::new(0);

/// Sets the run's choice: `false` turns the title's ray tracing off. Called once, before the
/// title starts; a later call is not seen by what already read it.
pub fn set(on: bool) {
    CHOICE.store(if on { 1 } else { 2 }, Ordering::Relaxed);
    if !on {
        tracing::info!(
            "ray tracing: off by the setting (ray_tracing, LARP_RAY_TRACING): no host structures; the trace programs \
             run as the replacement set without ray tracing where it has them, and are dropped where it does not"
        );
    }
}

/// Off was asked and the set was not there: the run has ray tracing on ([`runs_on`]).
static KEPT_ON: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Whether the run has ray tracing on: as `asked`, but never off without a file in the set
/// (`files`) on a card that can trace. Without the set every trace program's dispatch is dropped,
/// and what reads their images gets whatever was in them: coloured noise over the whole picture
/// (the user's play of 2026-12-10).
pub fn runs_on(asked: bool, files: usize, card_lacks: bool) -> bool {
    asked || (files == 0 && !card_lacks)
}

/// [`runs_on`] for this run, told in the log and the menu where it is not what was asked.
pub fn choose(asked: bool) -> bool {
    let files = crate::shader_replace::nort_counts().1;
    let on = runs_on(asked, files, card_lacks());
    if on != asked {
        KEPT_ON.store(true, Ordering::Relaxed);
        tracing::error!(
            "ray tracing: off was asked, but its replacement shaders are not there (shader-replace-nort; \
             LARP_SHADER_REPLACE_NORT names the folder): on for this run, not a picture with the passes missing"
        );
    } else if !on && files == 0 {
        tracing::error!(
            "ray tracing: off on a card without it, and its replacement shaders are not there (shader-replace-nort; \
             LARP_SHADER_REPLACE_NORT names the folder): the passes that trace are missing from the picture"
        );
    }
    on
}

/// Whether the run has the title's ray tracing off.
pub fn off() -> bool {
    CHOICE.load(Ordering::Relaxed) == 2
}

/// The bench pass under way (0 before the first).
static BENCH_PASS: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

/// A bench segment of pass `pass` begins (`crate::benchrun`).
pub(crate) fn bench_pass(pass: u32) {
    BENCH_PASS.store(pass, Ordering::Relaxed);
}

/// The bench pass under way, 0 outside the benchmark (`crate::pipeline`'s skips).
pub(crate) fn bench_pass_now() -> u32 {
    BENCH_PASS.load(Ordering::Relaxed)
}

/// A program's dispatch dropped with the setting off: it binds a host structure and the set
/// without ray tracing has no file for it. Each program is named once (WARN: what it draws is
/// missing from the picture until it has one).
pub(crate) fn dropped(hash: &str) {
    static TOLD: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());
    let mut told = TOLD.lock().unwrap_or_else(|e| e.into_inner());
    if told.iter().any(|h| h == hash) {
        return;
    }
    told.push(hash.to_owned());
    tracing::warn!(
        hash,
        "ray tracing off: a program that traces rays has no replacement without ray tracing (shaders/replace-nort); \
         its dispatches are dropped"
    );
}

/// The menu's line.
pub fn status() -> String {
    let (replaced, files) = crate::shader_replace::nort_counts();
    if off() {
        let why = match card_tier().filter(|&t| t < NEEDED_TIER) {
            Some(t) => format!(" (the card's ray-tracing tier: {}, needs 1.1)", tier_name(t)),
            None => String::new(),
        };
        format!(
            "This run: off{why}; {replaced} trace programs ran from the replacement set without ray tracing ({files} \
             files in it)."
        )
    } else if KEPT_ON.load(Ordering::Relaxed) {
        "This run: on: the replacement shaders for off were not found (shader-replace-nort).".to_owned()
    } else {
        match crate::rt::tier() {
            0 => String::new(),
            t if t < 11 => format!("This run: the card's tier {}.{} has no inline ray queries: off.", t / 10, t % 10),
            _ => "This run: on, on the card's RT cores.".to_owned(),
        }
    }
}

/// CGBJ C3NORT (the user, 2026-12-10: "on launch it is detected if the card supports RT and if
/// NOT, then raytracing = off automatically in settings"): the card's DirectX ray-tracing tier as
/// the launch read it (`apps/larp` `rt-tier`, [`probe_tier`]), in tenths (11 = tier 1.1, 0 none);
/// `u32::MAX` not read.
static CARD: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(u32::MAX);

/// The tier ray tracing needs here: inline ray queries and the tier-1.1 vertex formats
/// (`crate::rt` `make_ready`).
pub const NEEDED_TIER: u32 = 11;

/// Keeps the card's tier the launch read (`None`: not read). Before the title starts.
pub fn set_card_tier(tier: Option<u32>) {
    CARD.store(tier.unwrap_or(u32::MAX), Ordering::Relaxed);
}

/// The card's tier the launch read, in tenths; `None` if it was not read.
pub fn card_tier() -> Option<u32> {
    Some(CARD.load(Ordering::Relaxed)).filter(|&t| t != u32::MAX)
}

/// Whether the launch found that the card cannot run the title's ray tracing (below tier 1.1:
/// no RT cores, or a driver without DXR 1.1).
pub fn card_lacks() -> bool {
    card_tier().is_some_and(|t| t < NEEDED_TIER)
}

/// A tier in tenths as its name (`1.1`, `none`).
pub fn tier_name(tier: u32) -> String {
    if tier == 0 { "none".to_owned() } else { format!("{}.{}", tier / 10, tier % 10) }
}

/// The default adapter's ray-tracing tier, in tenths, from a device of its own, the one the host
/// device is made on (`crate::host` `create`: `D3D12CreateDevice(None, ...)`). Run in a process of
/// its own (`larp rt-tier`): a device made in the run's process before the host's would come before
/// the NVIDIA profile, PIX, Aftermath, the debug layer and DRED, which must all precede the first.
pub fn probe_tier() -> windows::core::Result<u32> {
    use windows::Win32::Graphics::Direct3D::D3D_FEATURE_LEVEL_12_0;
    use windows::Win32::Graphics::Direct3D12::{
        D3D12_FEATURE_D3D12_OPTIONS5, D3D12_FEATURE_DATA_D3D12_OPTIONS5, D3D12CreateDevice, ID3D12Device,
    };
    let mut device: Option<ID3D12Device> = None;
    // SAFETY: plain device creation and a query into a struct of its size.
    unsafe {
        D3D12CreateDevice(None, D3D_FEATURE_LEVEL_12_0, &mut device)?;
        let device = device.ok_or_else(windows::core::Error::empty)?;
        let mut options = D3D12_FEATURE_DATA_D3D12_OPTIONS5::default();
        let asked = device.CheckFeatureSupport(
            D3D12_FEATURE_D3D12_OPTIONS5,
            (&raw mut options).cast(),
            size_of_val(&options) as u32,
        );
        Ok(if asked.is_ok() { options.RaytracingTier.0 as u32 } else { 0 })
    }
}

/// The F10 menu's warning when ray tracing is asked on for a card that cannot run it; `None` when
/// the card can, or its tier was not read.
pub fn card_warning() -> Option<String> {
    let tier = card_tier().filter(|&t| t < NEEDED_TIER)?;
    Some(format!(
        "Warning: this card has no DirectX ray tracing tier 1.1 (its tier: {}), no RT cores for it. Ray tracing \
         stays off: its light and reflections come from the replacement shaders.",
        tier_name(tier)
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The probe on this PC's card (the RTX 5090): tier 1.1 or above.
    #[test]
    fn the_card_probe_reads_this_cards_tier() {
        let tier = probe_tier().expect("a D3D12 device on the default adapter");
        assert!(tier >= NEEDED_TIER, "tier {}", tier_name(tier));
    }

    /// Off only with the set, or on a card that cannot trace.
    #[test]
    fn off_without_the_set_stays_on_where_the_card_can_trace() {
        assert!(!runs_on(false, 66, false), "off with the set");
        assert!(runs_on(false, 0, false), "no set: the passes would be dropped");
        assert!(!runs_on(false, 0, true), "the card cannot trace");
        assert!(runs_on(true, 0, false) && runs_on(true, 66, false) && runs_on(true, 66, true), "as asked");
    }

    #[test]
    fn tiers_are_named_in_tenths() {
        assert_eq!(tier_name(0), "none");
        assert_eq!(tier_name(10), "1.0");
        assert_eq!(tier_name(11), "1.1");
        assert_eq!(tier_name(12), "1.2");
    }
}
