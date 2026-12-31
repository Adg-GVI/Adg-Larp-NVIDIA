//! C3LMB: the cut `lmb`: parts after larp-more-better's processor work
//! (<https://git.gtahub.st/larp-more-better/larp-more-better>,
//! GPL-3.0-or-later) and the picture's detail.
//! `docs/topics/lmb-ports.md` "The cut `lmb`".
//!
//! `LARP_LMB` names the parts the cut turns on, joined by `+` (`all` for
//! all, as without it, `none` for none):
//!
//! - `keep`: blocks a zlib request made are kept and copied when asked for
//!   again (`modules::dstorage::again`);
//! - `mips`: the samplers take the title's second level bias;
//! - `aniso`: surfaces seen at a slant are read sixteen times along it, not as few as the console's card could spare
//!   ([`larp_gpu::slants`]);
//! - `point`: a sampler the title means as a point is one ([`larp_gpu::sampler_points`]);
//! - `occl`: the occluders' depth picture ([`crate::occlusion`]);
//! - `fed`, `look`, `meter`: a draw's look at its tables
//!   ([`larp_gpu::lmbparts`]);
//! - `hold`: textures keep the levels they have while there is room ([`crate::texkeep`]);
//! - `wide`: the title's streaming limits by this PC's memory, not the console's ([`larp_gpu::poolroom`], [`crate::texkeep`]);
//! - `awake`: the threads that read the world in run at normal priority ([`crate::loads`]);
//! - `group`: of the recording items that wait for one counter the heaviest goes first ([`larp_gpu::itemorder`]);
//! - `direct`: what a call for ray-tracing structures names is read in place (larp-gpu's `safecopy::named`);
//! - `table`: the table of the bottom levels alive is made again only where one changed (larp-gpu's `rt::live`).
//!
//! Every five seconds a line says what each did.

use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicUsize, Ordering::Relaxed};

use larp_gpu::sixty::{CUT_LMB, cut, cut_asked};
use larp_gpu::threadset::{Held, each_step};

/// The build whose places these are (its BLAKE3).
const BUILD: &str = "b99f876b74d4a77f03af5f878223b27bd647b5c35a79d5decd9f716504239e93";
/// The world's `lod_scale`: written by the settings' apply too, then by a
/// session's start with 1 (`FUN_141df5040`) and by its end with 0
/// (`FUN_145c7c840`), so the option is lost once the world loads.
const LOD_SCALE: usize = 0x0A15_E200;
/// The guards of the darker edges while aiming and at speed
/// (`SPOTMETER_aiming`, `SPOTMETER_fast` in `FUN_140496970`), each ending in
/// the short `jne` that passes over its block.
const EDGES: [(usize, &[u8]); 2] = [
    (0x0049_6AAF, &[0x80, 0x3D, 0xF6, 0x0F, 0x70, 0x07, 0x01, 0x75, 0x27]),
    (0x0049_6B47, &[0xA8, 0x40, 0x0F, 0x94, 0xC1, 0x08, 0xD9, 0xF6, 0xC1, 0x01, 0x75, 0x43]),
];

/// The title's own row for the picture's darker edges (`postfx_vignette_intensity`)
/// in its table of picture parameters: the name's hash and the value where no
/// weather or modifier sets one (1). The table is constant data; its rows are
/// 24 bytes, the parameter's number last.
const VIGNETTE: (usize, u32, f32) = (0x065D_DF9C, 0xC51C_8494, 1.0);
/// `settings.ini`'s key: `vignette = off` takes the darker edges out.
pub(crate) const VIGNETTE_KEY: &str = "vignette";
/// What the file says: 0 nothing, 1 on, 2 off.
static VIGNETTE_FILE: AtomicU32 = AtomicU32::new(0);

/// `on` or `off`, or 1 and 0.
fn switch(text: &str) -> Option<bool> {
    match text.trim().to_ascii_lowercase().as_str() {
        "on" | "1" => Some(true),
        "off" | "0" => Some(false),
        _ => None,
    }
}

/// The file's line; false for a value it does not take.
pub(crate) fn vignette_from_file(text: &str) -> bool {
    let Some(on) = switch(text) else { return false };
    VIGNETTE_FILE.store(if on { 1 } else { 2 }, Relaxed);
    true
}

/// The row as the title is to read it, eight bytes: another name, so that no
/// weather, place or modifier finds it, and no darker edges where none sets it.
fn no_vignette() -> ([u8; 8], [u8; 8]) {
    let row = |hash: u32, value: f32| {
        let mut b = [0; 8];
        b[..4].copy_from_slice(&hash.to_le_bytes());
        b[4..].copy_from_slice(&value.to_le_bytes());
        b
    };
    (row(VIGNETTE.1, VIGNETTE.2), row(VIGNETTE.1 ^ 1, 0.0))
}

/// The parts, in `LARP_LMB`'s words.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(u32)]
pub(crate) enum Part {
    Keep = 2,
    Mips = 32,
    Aniso = 524288,
    Point = 1048576,
    Occl = 64,
    /// (In larp-gpu: `larp_gpu::lmbparts`.)
    Fed = larp_gpu::lmbparts::FED,
    Look = larp_gpu::lmbparts::LOOK,
    Meter = larp_gpu::lmbparts::METER,
    Hold = 2048,
    Wide = 32768,
    Awake = 65536,
    Group = larp_gpu::lmbparts::GROUP,
    Direct = larp_gpu::lmbparts::DIRECT,
    Table = larp_gpu::lmbparts::TABLE,
}
const WORDS: [(&str, Part); 14] = [
    ("keep", Part::Keep),
    ("mips", Part::Mips),
    ("aniso", Part::Aniso),
    ("point", Part::Point),
    ("occl", Part::Occl),
    ("fed", Part::Fed),
    ("look", Part::Look),
    ("meter", Part::Meter),
    ("hold", Part::Hold),
    ("wide", Part::Wide),
    ("awake", Part::Awake),
    ("group", Part::Group),
    ("direct", Part::Direct),
    ("table", Part::Table),
];
const ALL: u32 = 1702882;
/// The title's own making again of its samplers, 128 at most, when their level bias changes (`FUN_142475f80`), and that
/// bias (`FUN_1413f4500` writes it, for its upscaler: log2(render / output) - 1).
const SAMPLERS_AGAIN: usize = 0x0247_5F80;
const MIP_BIAS: usize = 0x075B_3120;

/// `LARP_LMB`: the parts it names; all without it or by the word `all`,
/// `None` for what is not its words.
fn parse(text: Option<&str>) -> Option<u32> {
    match text.map(str::trim) {
        None | Some("" | "all") => Some(ALL),
        Some("none") => Some(0),
        Some(t) => t.split('+').try_fold(0, |all, w| Some(all | WORDS.iter().find(|p| p.0 == w.trim())?.1 as u32)),
    }
}

fn parts() -> u32 {
    static PARTS: OnceLock<u32> = OnceLock::new();
    *PARTS.get_or_init(|| {
        let text = std::env::var("LARP_LMB").ok();
        parse(text.as_deref()).unwrap_or_else(|| {
            tracing::warn!("LARP_LMB={}: parts are keep, mips, aniso, point, occl, fed, look, meter, hold, wide, awake, group, direct, table joined by '+', or all, or none; all are on", text.unwrap_or_default());
            ALL
        })
    })
}

/// `LARP_LMB_HELD`, in the same words: parts on whatever the cut and the turns say, so that a comparison of others runs beside them;
/// `all` for one of settings (`LARP_SET_TURNS` goes by the cut's turns: without it one arm has the settings and the parts, the other neither).
fn held() -> u32 {
    static HELD: OnceLock<u32> = OnceLock::new();
    *HELD.get_or_init(|| {
        let Some(text) = std::env::var("LARP_LMB_HELD").ok() else { return 0 };
        parse(Some(&text)).unwrap_or_else(|| {
            tracing::warn!("LARP_LMB_HELD={text}: the words of LARP_LMB joined by '+', or all; none is held");
            0
        })
    })
}

/// The parts on now.
fn now() -> u32 {
    held() | if turn() { parts() } else { 0 }
}

/// Whether the cut `lmb` is on and, with `LARP_LMB_EVERY`, it is its turn.
pub(crate) fn turn() -> bool {
    TURN.load(Relaxed) && cut(CUT_LMB)
}

/// Whether `part` is on now.
#[inline]
pub(crate) fn on(part: Part) -> bool {
    now() & part as u32 != 0
}

/// `LARP_LMB_EVERY`: the parts take turns of so many seconds, off and on, for a comparison in a fixed view, where the
/// cuts' own turns (a benchmark's) do not run.
static TURN: AtomicBool = AtomicBool::new(true);
fn turns() {
    if let Some((s, from)) = every() {
        TURN.store((from.elapsed().as_secs_f64() / s) as u64 % 2 == 1, Relaxed);
    }
}

/// The seconds of `LARP_LMB_EVERY`, and since when they count.
fn every() -> Option<(f64, std::time::Instant)> {
    static EVERY: OnceLock<Option<(f64, std::time::Instant)>> = OnceLock::new();
    *EVERY.get_or_init(|| {
        let s = std::env::var("LARP_LMB_EVERY").ok()?.trim().parse::<f64>().ok()?;
        (s >= 1.0).then(|| (s, std::time::Instant::now()))
    })
}

/// C3LIGHT: whether this run's parts turn by time (`LARP_LMB_EVERY`).
pub(crate) fn by_time() -> bool {
    every().is_some()
}

/// The PC's memory in bytes, 0 if Windows does not say.
pub fn ram() -> u64 {
    larp_gpu::ram_total().unwrap_or(0)
}

/// The image's base; 0 while its places are not known.
static BASE: AtomicUsize = AtomicUsize::new(0);
/// The object distance the option asks for: a float's bits, 0 for none.
static LOD: AtomicU32 = AtomicU32::new(0);
/// How often the title had put another object distance in.
static LOD_AGAIN: AtomicU64 = AtomicU64::new(0);

/// The title's settings are applied: our `lod_scale` where there is one.
pub(crate) fn applied(lod: Option<f64>) {
    let bits = |v: Option<f64>| v.filter(|v| v.is_finite() && *v > 0.0).map_or(0, |v| (v as f32).to_bits());
    LOD.store(bits(lod), Relaxed);
}

/// Every frame, from the condition of the title's settings manager's update.
pub(crate) fn frame() {
    turns();
    // C3LIGHT: a trial's states, and what follows them.
    larp_gpu::trial::frame();
    larp_gpu::sway::frame();
    larp_gpu::farcut::frame();
    larp_gpu::lamphistory::frame(); // C3HUNT
    crate::headlights::frame();
    larp_gpu::lmbparts::set(now());
    larp_gpu::poolroom::frame(on(Part::Wide), crate::texkeep::levels());
    crate::loads::frame(on(Part::Awake));
    let base = BASE.load(Relaxed);
    if base == 0 {
        return;
    }
    crate::steps::frame(base);
    let hold = |at: usize, want: f32| {
        let at = (base + at) as *mut f32;
        // SAFETY: a float in the title's data, aligned, written by the title
        // itself with plain stores.
        unsafe {
            let was = at.read_volatile();
            if was.to_bits() != want.to_bits() {
                at.write_volatile(want);
            }
            was.to_bits() != want.to_bits()
        }
    };
    // The samplers' secondary level bias, how often they read along a slant, and points: when one of these changes the
    // title makes its samplers again, as it does when its upscaler's bias changes.
    // (Those made before the first frame took them all.)
    static SAMPLERS: AtomicU32 = AtomicU32::new(7);
    let (mips, slants, points) = (on(Part::Mips), on(Part::Aniso), on(Part::Point));
    let now = [mips, slants, points].into_iter().zip(0..).fold(0, |all, (on, i)| all | u32::from(on) << i);
    let finer = larp_gpu::sampler_finer(); // C3LIGHT
    if SAMPLERS.swap(now, Relaxed) != now || finer {
        larp_gpu::sampler_second_bias(mips);
        larp_gpu::slants(slants);
        larp_gpu::sampler_points(points);
        // SAFETY: the title's own function of the build checked in [`install`], without arguments or result, on the
        // thread of its settings; it writes sampler descriptors only.
        unsafe { std::mem::transmute::<usize, unsafe extern "C" fn()>(base + SAMPLERS_AGAIN)() };
    }
    match LOD.load(Relaxed) {
        0 => {}
        want => {
            if hold(LOD_SCALE, f32::from_bits(want)) {
                LOD_AGAIN.fetch_add(1, Relaxed);
            }
        }
    }
}

fn line() {
    static HELD: Held = Held::new();
    let over = HELD.over(CUT_LMB);
    let take = |a: &AtomicU64| a.swap(0, Relaxed);
    let base = BASE.load(Relaxed);
    // SAFETY: floats in the title's data.
    let read = |at: usize| if base == 0 { 0.0 } else { unsafe { ((base + at) as *const f32).read_volatile() } };
    let kept = crate::modules::dstorage::kept();
    let [used, budget] = larp_gpu::pager_pool().unwrap_or_default();
    // The processor's ticks a second, by the time since the last line.
    static SINCE: std::sync::Mutex<Option<(std::time::Instant, u64)>> = std::sync::Mutex::new(None);
    let now = (std::time::Instant::now(), larp_gpu::itemorder::tsc());
    let rate = SINCE.lock().map_or(None, |mut was| was.replace(now)).map_or(0.0, |(at, ticks)| {
        now.1.wrapping_sub(ticks) as f64 / (now.0 - at).as_secs_f64().max(1e-3)
    });
    let occl = crate::occlusion::said(rate) + &crate::texkeep::said() + &larp_gpu::poolroom::said() + &crate::loads::said();
    let (biased, unbiased, bias) = larp_gpu::sampler_second_biases();
    let slants = larp_gpu::slants_asked();
    let ([tables, read_again, bottoms], whole) = larp_gpu::tables_made();
    let (grouped, [named, not_named]) = (larp_gpu::itemorder::grouped(), larp_gpu::named_counts());
    tracing::info!(
        target: "larp_hle::dropit",
        "c3lmb: on={over} parts={} held={} kept_asked={} kept_hits={} kept_hit_mb={:.1} kept_mb={:.1} \
         kept_blocks={} kept_out={} \
         lod_scale={:.3} lod_again={} \
         mip_bias={:.3} mip_given={bias:.3} mips_taken={biased} mips_left={unbiased} slants_1_2_4_8_16={}/{}/{}/{}/{} slants_16={} points={} pool_mb={:.0} pool_of_mb={:.0} turn={} grouped={grouped} named={named} not_named={not_named} tables={tables} parts_read={read_again} bottoms={bottoms} check={}{occl}",
        parts(),
        held(),
        kept.asked,
        kept.hits,
        kept.hit_bytes as f64 / 1e6,
        kept.bytes as f64 / 1e6,
        kept.blocks,
        kept.out,
        read(LOD_SCALE),
        take(&LOD_AGAIN),
        read(MIP_BIAS),
        slants[0],
        slants[1],
        slants[2],
        slants[3],
        slants[4],
        slants[5],
        slants[6],
        used as f64 / 1e6,
        budget as f64 / 1e6,
        u32::from(TURN.load(Relaxed)),
        if whole && kept.hits <= kept.asked && kept.bytes <= kept.budget { "ok" } else { "off" },
    );
}

/// Before the title runs: finds the places, starts the lines, and takes the
/// darker edges while aiming and at speed out (`LARP_AIM_VIGNETTE=1` keeps
/// them; larp-more-better's `aim_vignette`).
///
/// # Safety
/// `base` is the mapped title image, and no title code runs yet.
pub unsafe fn install(blake3_hex: &str, base: usize) {
    if !blake3_hex.eq_ignore_ascii_case(BUILD) {
        tracing::warn!("the cut `lmb`: this is not the build whose places are known; its texture and descriptor parts are off");
        return;
    }
    BASE.store(base, Relaxed);
    // SAFETY: the caller's, of the build just compared.
    unsafe { crate::occlusion::install(base) };
    // SAFETY: as above.
    unsafe { crate::texkeep::install(base) };
    // SAFETY: as above.
    unsafe { crate::loads::install(base) };
    #[cfg(feature = "monitors")] // C3HUNT
    // SAFETY: as above.
    unsafe { crate::roomlights::install(base) };
    if cut_asked(CUT_LMB) {
        each_step(line);
    }
    let vignette = std::env::var("LARP_VIGNETTE").ok().and_then(|v| switch(&v)).unwrap_or(VIGNETTE_FILE.load(Relaxed) != 2);
    if !vignette {
        let (was, new) = no_vignette();
        // SAFETY: eight bytes of the title's constant data, compared first; no title code runs yet.
        match unsafe { larp_loader::patch(base + VIGNETTE.0, &was, &new) } {
            Ok(()) => tracing::info!("the picture's darker edges are out (vignette = off, LARP_VIGNETTE)"),
            Err(e) => tracing::warn!("the picture's darker edges stay: {e}"),
        }
    }
    if std::env::var("LARP_AIM_VIGNETTE").is_ok_and(|v| v.trim() == "1") {
        return;
    }
    // Both as they should be, or neither is changed.
    // SAFETY: the caller's mapped image; the places are inside its code.
    let known = EDGES.iter().all(|(at, was)| unsafe { std::slice::from_raw_parts((base + at) as *const u8, was.len()) } == *was);
    let placed = known
        && EDGES.iter().all(|&(at, was)| {
            let jump = at + was.len() - 2;
            // SAFETY: a whole short jump, compared above, before the title runs.
            unsafe { larp_loader::patch(base + jump, &was[was.len() - 2..], &[0xEB, was[was.len() - 1]]) }.is_ok()
        });
    if placed {
        tracing::info!("the darker edges while aiming and at speed are out (LARP_AIM_VIGNETTE=1 keeps them)");
    } else {
        tracing::warn!("the darker edges while aiming and at speed: the title's code is not as known; they stay");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parts_are_read_by_word() {
        assert_eq!(parse(None), Some(ALL));
        // C3HUNT: for both variables, in one word.
        assert_eq!(parse(Some(" all ")), Some(ALL));
        assert_eq!(parse(Some(&WORDS.map(|w| w.0).join("+"))), Some(ALL));
        assert_eq!(parse(Some("all+mips")), None);
        assert_eq!(parse(Some("none")), Some(0));
        assert_eq!(parse(Some("keep+mips")), Some(34));
        assert_eq!(parse(Some("few+mips")), None);
        assert_eq!(WORDS.iter().fold(0, |a, w| a | w.1 as u32), ALL);
    }

    #[test]
    fn the_vignettes_row_keeps_its_size_and_loses_its_name() {
        let (was, new) = no_vignette();
        assert_eq!(was, [0x94, 0x84, 0x1C, 0xC5, 0, 0, 0x80, 0x3F]);
        assert_eq!(new, [0x95, 0x84, 0x1C, 0xC5, 0, 0, 0, 0]);
        assert_eq!((switch(" Off"), switch("on"), switch("maybe")), (Some(false), Some(true), None));
    }

    #[test]
    fn each_guard_ends_in_a_short_jne() {
        for (_, was) in EDGES {
            assert_eq!(was[was.len() - 2], 0x75);
        }
    }
}
