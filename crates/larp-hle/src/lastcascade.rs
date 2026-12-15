//! CGBJ C3NORT shadow77: with the title's ray tracing off, its last sun cascade reaches further, by the
//! title's own extension (docs/topics/ray-tracing-off.md "Distant sun shadow from the cascades").
//!
//! Past cascade 2 the screen's sun shadow is the distant answer (`shaders/replace-nort/lightshadows.hlsli`
//! `NORT_DISTANT_CASCADE`): cascade 3 where it holds the point, past it only a march through the screen's depth.
//! c3nort76play at 08:00 (954-1106 s, a1b20's block 0x1080): cascade 3 shadowed 0.50-0.71 of its rays, past it
//! 0.05-0.12 (1782's, 0x10c0: 0.21-0.62 against 0.01-0.20): the line where the morning's long shadows end.
//!
//! The title sizes its four cascades once a frame (image 0x14146da20): image 0x140cc1410 sets the five split
//! distances (image 0x1484ddb40, f32: the near end, then each cascade's far end; the last 176.55 before the scale),
//! all are scaled by a factor of the camera's height and the settings, image 0x140cc1690 blends them between even
//! and logarithmic steps, and then, where its entity tracker set the byte at image 0x1484ddd90 this frame (image
//! 0x1402eec40: one path of its tracking, not established which), the last cascade's far end only is multiplied by
//! `cascadeshadow.entitytracker.extendedlastcascadescale` (1.75 in visualsettings.dat; image 0x1484ddd94, read by
//! image 0x1415e8e63). Cascades 0-2 keep their ends: the screen's own cascade shadow (191ecaed66eea3b1 and its
//! siblings take cascades 0-2) is as it was; cascade 3 (drawn every frame, with the large casters) covers more.
//!
//! Here, with ray tracing off and unless `LARP_LAST_CASCADE=off`, the branch on the tracker's byte (`jnz` at image
//! 0x14146e07e) is taken out and the multiply (`vmulss xmm0, xmm0, [rip+disp]` at image 0x14146e08a) reads our
//! scale: 1.75 (the title's), `LARP_LAST_CASCADE=<x>` (1 to 4), or `alternate:<s>`: 1.75 in even windows of s
//! seconds from the title's start, 1 (as without the tracker) in odd ones, for an A/B in one run. Each site is
//! compared byte for byte first. A line every 5 s, `sun cascades:`, gives the five split distances the title
//! uses (read twice 1 ms apart until two agree and they rise), the scale and whether the tracker asked for it.
//!
//! CGBJ C3NORT cascade2 (round 78): the morning's shadow line lies at cascade 2's far end (40-53 m), where the
//! screen's own cascades (191e and its siblings: cascades 0-2, every caster kind) hand over to our distant stand-in.
//! With `LARP_CASCADE2=<k>` (1 to 4; `on` 2.5) or `alternate:<s>:<k>` (k in even windows of s seconds from the
//! title's start, the title's in odd ones, a line at each switch), split 3 (image 0x1484ddb4c, cascade 2's far end)
//! is multiplied by k once a frame right after 0x140cc1690's blend and before the tracker's loop: the call at image
//! 0x14146e065 (`E8` to 0x140cc1690) returns into ours first (`larp_loader::call_after`). Split 4 is raised to 1.5
//! times the new split 3 where it was less (then the tracker's loop multiplies it as before). Default off.
//! The line's last cascade's far end says "as the title sizes it" only in frames where split 4 was left alone;
//! where cascade 2 raised it, "raised by cascade 2" with the title's own beside it. The alternation counts from
//! the patch's install (the title's start), not from the world's first frame as `LARP_NORT_FLAGS` does (larp-gpu
//! shader_replace.rs keeps that moment to itself): read each window's state from its own lines.

use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicUsize, Ordering};
use std::time::{Duration, Instant};

/// `jnz +0x24` after `cmp byte [image+0x84ddd90], 1`: skips the last cascade's extension.
const BRANCH: usize = 0x146_e07e;
const BRANCH_OLD: [u8; 2] = [0x75, 0x24];
const BRANCH_NEW: [u8; 2] = [0x90, 0x90];
/// `vmulss xmm0, xmm0, [rip+disp]` of the extension's scale (8 bytes).
const SCALE_LOAD: usize = 0x146_e08a;
const VMULSS: [u8; 4] = [0xc5, 0xfa, 0x59, 0x05];
/// The title's scale (`extendedlastcascadescale`).
const TITLE_SCALE_AT: usize = 0x84d_dd94;
/// The tracker's byte: it asked for the extension this frame.
const TRACKER: usize = 0x84d_dd90;
/// The five split distances.
const SPLITS: usize = 0x84d_db40;
/// The title's own scale, as visualsettings.dat has it.
pub const TITLE_SCALE: f32 = 1.75;

/// Our scale (an f32), 0 when nothing was patched.
static SLOT: AtomicUsize = AtomicUsize::new(0);

/// `call 0x140cc1690` (the splits' blend) in 0x14146da20, right before the tracker's loop (`movsxd rax, [count]`
/// at 0x14146e06a): cascade 2's patch runs when it returns.
const BLEND_CALL: usize = 0x146_e065;
const BLEND_CALL_OLD: [u8; 5] = [0xe8, 0x26, 0x36, 0x85, 0xff];
/// 0x140cc1690, the function the call names (the site's test checks the bytes name it).
#[cfg(test)]
const BLEND: usize = 0x0cc_1690;
/// The cascades' count (i32, 4): split `count` is the last cascade's far end, split 3 cascade 2's.
const COUNT: usize = 0x84d_dbe0;
/// Split 3, cascade 2's far end, and split 4, the last cascade's.
const SPLIT3: usize = SPLITS + 12;
const SPLIT4: usize = SPLITS + 16;
/// Split 4 stays at least this many times split 3.
pub const SPLIT4_OVER_SPLIT3: f32 = 1.5;
/// `LARP_CASCADE2=on` or a k that does not read.
pub const CASCADE2_DEFAULT: f32 = 2.5;

/// Cascade 2's asked k (f32 bits; 0: not installed), the alternation's seconds (0: none), the k of the frame
/// (f32 bits), the alternation's window, the frames scaled, the frames split 4 was raised, the frames skipped
/// because the count was not 4.
static C2_K: AtomicU32 = AtomicU32::new(0);
static C2_ALT: AtomicU64 = AtomicU64::new(0);
static C2_NOW: AtomicU32 = AtomicU32::new(0x3f80_0000);
static C2_WINDOW: AtomicU64 = AtomicU64::new(u64::MAX);
static C2_SCALED: AtomicU64 = AtomicU64::new(0);
static C2_RAISED: AtomicU64 = AtomicU64::new(0);
static C2_SKIPPED: AtomicU64 = AtomicU64::new(0);
static C2_START: OnceLock<Instant> = OnceLock::new();
/// The last frame's: whether cascade 2 raised split 4, and split 4 as the title's blend made it (f32 bits, before
/// our raise and before the tracker's loop), for the line's "as the title sizes it".
static C2_LAST_RAISED: AtomicBool = AtomicBool::new(false);
static C2_TITLE4: AtomicU32 = AtomicU32::new(0);

/// What `LARP_CASCADE2` asks: k and the windows of an alternation (seconds); `None`: off (the title's split 3).
pub(crate) fn parse_cascade2(value: Option<&str>) -> Option<(f32, Option<u64>)> {
    let v = value.map(str::trim).unwrap_or("");
    if v.is_empty() || v.eq_ignore_ascii_case("off") || v == "0" {
        return None;
    }
    if v.eq_ignore_ascii_case("on") {
        return Some((CASCADE2_DEFAULT, None));
    }
    let k = |text: Option<&str>| -> Option<f32> {
        match text.map(str::trim).filter(|t| !t.is_empty()) {
            None => Some(CASCADE2_DEFAULT),
            Some(t) => match t.parse::<f32>() {
                Ok(x) if x.is_finite() && x <= 1.0 => None,
                Ok(x) if x.is_finite() => Some(x.min(4.0)),
                _ => Some(CASCADE2_DEFAULT),
            },
        }
    };
    if let Some(rest) = v.strip_prefix("alternate:") {
        let mut parts = rest.splitn(2, ':');
        let secs = parts.next().and_then(|s| s.trim().parse::<u64>().ok()).filter(|s| (5..=3600).contains(s)).unwrap_or(60);
        return k(parts.next()).map(|k| (k, Some(secs)));
    }
    match v.parse::<f32>() {
        Ok(_) => k(Some(v)).map(|k| (k, None)),
        Err(_) => None,
    }
}

/// Split 3 times `k`, and split 4 at least [`SPLIT4_OVER_SPLIT3`] times the new split 3: the new pair, and
/// whether split 4 was raised.
pub(crate) fn cascade2_splits(split3: f32, split4: f32, k: f32) -> (f32, f32, bool) {
    let new3 = split3 * k;
    let floor = new3 * SPLIT4_OVER_SPLIT3;
    if split4 < floor { (new3, floor, true) } else { (new3, split4, false) }
}

fn write<T: Copy>(at: usize, value: T) {
    // SAFETY: inside the mapped image's data (offsets checked against its size in `install`); the title's
    // thread that sizes the cascades is the one running this.
    unsafe { (at as *mut T).write_volatile(value) }
}

/// After 0x140cc1690 returned in 0x14146da20 (the title's thread, once a frame): split 3 times the window's k.
fn cascade2_after(_rcx: usize, base: usize) {
    let k = f32::from_bits(C2_K.load(Ordering::Relaxed));
    let alternate = Some(C2_ALT.load(Ordering::Relaxed)).filter(|s| *s != 0);
    let elapsed = C2_START.get().map_or(Duration::ZERO, Instant::elapsed);
    let now = scale_at(k, alternate, elapsed);
    if let Some(s) = alternate {
        let window = elapsed.as_secs() / s.max(1);
        if C2_WINDOW.swap(window, Ordering::Relaxed) != window {
            tracing::info!(
                window,
                k = now,
                elapsed_s = elapsed.as_secs_f64(),
                "sun cascades: cascade 2's far end times {now:.2} (window {window} of {s} s, LARP_CASCADE2=alternate)"
            );
        }
    }
    C2_NOW.store(now.to_bits(), Ordering::Relaxed);
    if now == 1.0 {
        C2_LAST_RAISED.store(false, Ordering::Relaxed);
        return;
    }
    if read::<i32>(base + COUNT) != 4 {
        C2_LAST_RAISED.store(false, Ordering::Relaxed);
        C2_SKIPPED.fetch_add(1, Ordering::Relaxed);
        return;
    }
    let title4: f32 = read(base + SPLIT4);
    let (new3, new4, raised) = cascade2_splits(read(base + SPLIT3), title4, now);
    write(base + SPLIT3, new3);
    write(base + SPLIT4, new4);
    C2_TITLE4.store(title4.to_bits(), Ordering::Relaxed);
    C2_LAST_RAISED.store(raised, Ordering::Relaxed);
    C2_SCALED.fetch_add(1, Ordering::Relaxed);
    if raised {
        C2_RAISED.fetch_add(1, Ordering::Relaxed);
    }
}

/// Cascade 2's patch, when `LARP_CASCADE2` asks for it.
fn install_cascade2(base: usize) {
    let Some((k, alternate)) = parse_cascade2(std::env::var("LARP_CASCADE2").ok().as_deref()) else {
        tracing::info!("sun cascades: cascade 2's far end as the title sizes it (LARP_CASCADE2 off)");
        return;
    };
    C2_K.store(k.to_bits(), Ordering::Relaxed);
    C2_ALT.store(alternate.unwrap_or(0), Ordering::Relaxed);
    C2_START.get_or_init(Instant::now);
    // SAFETY: the title's call at 0x14146e065 (its bytes compared first), to 0x140cc1690, which returns to its
    // caller; the title does not run yet.
    match unsafe { larp_loader::call_after(base + BLEND_CALL, &BLEND_CALL_OLD, cascade2_after, base) } {
        Ok(()) => tracing::info!(
            k,
            alternate_s = alternate.unwrap_or(0),
            "sun cascades: ray tracing off: cascade 2's far end (split 3) times k every frame after the title's blend \
             (image 0x14146e065), split 4 at least {SPLIT4_OVER_SPLIT3} times it (LARP_CASCADE2)"
        ),
        Err(e) => {
            C2_K.store(0, Ordering::Relaxed);
            tracing::warn!(error = %e, "sun cascades: the blend's call is not the retail build's; cascade 2 as the title sizes it");
        }
    }
}

/// Cascade 2's part of the `sun cascades:` line (empty when it is off).
fn cascade2_said() -> String {
    if C2_K.load(Ordering::Relaxed) == 0 {
        return String::new();
    }
    format!(
        "; cascade 2's far end times {:.2} (LARP_CASCADE2{}), frames scaled {}, split 4 raised to {SPLIT4_OVER_SPLIT3}x \
         split 3 in {}, skipped (count not 4) {}",
        f32::from_bits(C2_NOW.load(Ordering::Relaxed)),
        if C2_ALT.load(Ordering::Relaxed) != 0 { ", alternating" } else { "" },
        C2_SCALED.load(Ordering::Relaxed),
        C2_RAISED.load(Ordering::Relaxed),
        C2_SKIPPED.load(Ordering::Relaxed),
    )
}

/// The line's last cascade's far end before the tracker's loop (`far` = split 4 / the scale applied): as the title
/// sizes it, or, in a frame where cascade 2 raised split 4 ([`cascade2_splits`]), raised by cascade 2, with the
/// title's own (`title4`, the blend's split 4 that frame) beside it. `raised` and `title4` are the last frame's at
/// the reading, which may be one frame from the splits read just before (the raise changes only near its floor).
pub(crate) fn far_end_said(far: f32, raised: bool, title4: f32) -> String {
    if raised {
        format!("the last cascade's far end {far:.1} raised by cascade 2 (the title's {title4:.1})")
    } else {
        format!("the last cascade's far end {far:.1} as the title sizes it")
    }
}

/// What `LARP_LAST_CASCADE` asks: the scale, and the windows of an alternation (seconds); `None`: the title's
/// own sizing (off).
pub(crate) fn parse(value: Option<&str>) -> Option<(f32, Option<u64>)> {
    let v = value.map(str::trim).unwrap_or("");
    if v.is_empty() || v.eq_ignore_ascii_case("on") {
        return Some((TITLE_SCALE, None));
    }
    if v.eq_ignore_ascii_case("off") || v == "0" {
        return None;
    }
    if let Some(s) = v.strip_prefix("alternate:") {
        let secs = s.trim().parse::<u64>().ok().filter(|s| (5..=3600).contains(s)).unwrap_or(60);
        return Some((TITLE_SCALE, Some(secs)));
    }
    match v.parse::<f32>() {
        Ok(x) if x.is_finite() && x <= 1.0 => None,
        Ok(x) if x.is_finite() => Some((x.min(4.0), None)),
        _ => Some((TITLE_SCALE, None)),
    }
}

/// The scale of the window `elapsed` falls in: `scale` in even windows, 1 in odd ones.
pub(crate) fn scale_at(scale: f32, alternate: Option<u64>, elapsed: Duration) -> f32 {
    match alternate {
        Some(s) if (elapsed.as_secs() / s.max(1)) % 2 == 1 => 1.0,
        _ => scale,
    }
}

/// Whether five split distances are a reading to report: finite, above 0, rising.
pub(crate) fn rising(s: &[f32; 5]) -> bool {
    s.iter().all(|v| v.is_finite() && *v > 0.0) && s.windows(2).all(|w| w[0] < w[1])
}

fn read<T: Copy>(at: usize) -> T {
    // SAFETY: inside the mapped image (offsets checked against its size in `install`).
    unsafe { (at as *const T).read_volatile() }
}

/// Patches the two sites and starts the line, with ray tracing off. Before the title runs.
pub fn install(base: usize) {
    if !larp_gpu::nort::off() {
        return;
    }
    let size = crate::gametime::image_size(base);
    if size < SPLITS + 0x300 || size < SCALE_LOAD + 8 {
        tracing::info!("sun cascades: not the retail build's image; the last cascade as the title sizes it");
        return;
    }
    install_cascade2(base);
    let mut asked = parse(std::env::var("LARP_LAST_CASCADE").ok().as_deref());
    if let Some((scale, alternate)) = asked {
        match patch(base, scale) {
            Ok(()) => tracing::info!(
                scale,
                alternate_s = alternate.unwrap_or(0),
                "sun cascades: ray tracing off: the last cascade's far end times our scale every frame, the title's own \
                 extension (image 0x14146e07e, 0x14146e08a; LARP_LAST_CASCADE=off: as the title sizes it)"
            ),
            Err(why) => {
                tracing::warn!(
                    why,
                    "sun cascades: the extension's sites are not the retail build's; the last cascade as the title sizes it"
                );
                if C2_K.load(Ordering::Relaxed) == 0 {
                    return;
                }
                asked = None;
            }
        }
    } else {
        tracing::info!("sun cascades: the last cascade as the title sizes it (LARP_LAST_CASCADE=off)");
    }
    let alternate = asked.and_then(|a| a.1);
    let scale = asked.map_or(1.0, |a| a.0);
    if let Err(e) = std::thread::Builder::new().name("larp sun cascades".into()).spawn(move || meter(base, scale, alternate)) {
        tracing::warn!(error = %e, "sun cascades: no thread for the line");
    }
}

fn patch(base: usize, scale: f32) -> Result<(), &'static str> {
    let slot = larp_loader::near_data(base + SCALE_LOAD, 16).map_err(|_| "no memory within 2 GB")?;
    // SAFETY: our own block, zeroed and writable.
    unsafe { (slot as *mut f32).write_volatile(scale) };
    let old = crate::gametime::aimed(base + SCALE_LOAD, VMULSS, base + TITLE_SCALE_AT).ok_or("the title's scale is out of reach")?;
    let new = crate::gametime::aimed(base + SCALE_LOAD, VMULSS, slot).ok_or("our slot is beyond 2 GB")?;
    // SAFETY: the title's code, not running yet; its bytes are compared first.
    unsafe { larp_loader::patch(base + SCALE_LOAD, &old, &new) }.map_err(|_| "the scale's load is not the retail build's")?;
    // SAFETY: as above.
    if unsafe { larp_loader::patch(base + BRANCH, &BRANCH_OLD, &BRANCH_NEW) }.is_err() {
        // SAFETY: our own bytes of a moment ago, put back.
        let _ = unsafe { larp_loader::patch(base + SCALE_LOAD, &new, &old) };
        return Err("the tracker's branch is not the retail build's");
    }
    SLOT.store(slot, Ordering::Relaxed);
    Ok(())
}

/// Two readings 1 ms apart that agree and rise (the title rewrites the five each frame: a reading can land
/// between its steps), up to 20 tries.
fn splits(base: usize) -> Option<[f32; 5]> {
    for _ in 0..20 {
        let a: [f32; 5] = read(base + SPLITS);
        std::thread::sleep(Duration::from_millis(1));
        let b: [f32; 5] = read(base + SPLITS);
        if a == b && rising(&a) {
            return Some(a);
        }
    }
    None
}

/// A line every 5 s; with `alternate`, our scale for the window it is in.
fn meter(base: usize, scale: f32, alternate: Option<u64>) {
    let start = Instant::now();
    let mut now_scale = scale;
    loop {
        std::thread::sleep(Duration::from_secs(5));
        let slot = SLOT.load(Ordering::Relaxed);
        if slot != 0 {
            let want = scale_at(scale, alternate, start.elapsed());
            if want != now_scale {
                // SAFETY: our own block; the title reads the f32 once a frame.
                unsafe { (slot as *mut f32).write_volatile(want) };
                now_scale = want;
                // shadow-check77: a few frames on the new scale before the reading, so the line's far end
                // "as the title sizes it" is not the old scale's divided by the new one.
                std::thread::sleep(Duration::from_millis(250));
            }
        }
        let applied = if slot != 0 { now_scale } else { 1.0 };
        let tracker = read::<u8>(base + TRACKER) == 1;
        match splits(base) {
            Some(s) => tracing::info!(
                "sun cascades: split distances {:.2} {:.1} {:.1} {:.1} {:.1}, {}, times {applied:.2} (ours{}), the \
                 tracker's own extension {}{}; checks passed",
                s[0],
                s[1],
                s[2],
                s[3],
                s[4],
                far_end_said(
                    s[4] / applied.max(1.0e-3),
                    C2_K.load(Ordering::Relaxed) != 0 && C2_LAST_RAISED.load(Ordering::Relaxed),
                    f32::from_bits(C2_TITLE4.load(Ordering::Relaxed)),
                ),
                if alternate.is_some() { ", alternating" } else { "" },
                if tracker { "asked" } else { "not asked" },
                cascade2_said(),
            ),
            None => tracing::info!("sun cascades: no two readings agreed this time (the title rewrites them each frame)"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_last_cascade_s_switch_reads() {
        assert_eq!(parse(None), Some((TITLE_SCALE, None)));
        assert_eq!(parse(Some(" on ")), Some((TITLE_SCALE, None)));
        assert_eq!(parse(Some("off")), None);
        assert_eq!(parse(Some("0")), None);
        assert_eq!(parse(Some("1")), None);
        assert_eq!(parse(Some("2.5")), Some((2.5, None)));
        assert_eq!(parse(Some("9")), Some((4.0, None)));
        assert_eq!(parse(Some("alternate:30")), Some((TITLE_SCALE, Some(30))));
        assert_eq!(parse(Some("alternate:x")), Some((TITLE_SCALE, Some(60))));
        let s = |secs| scale_at(TITLE_SCALE, Some(30), Duration::from_secs(secs));
        assert_eq!((s(0), s(29), s(30), s(59), s(60)), (TITLE_SCALE, TITLE_SCALE, 1.0, 1.0, TITLE_SCALE));
        assert_eq!(scale_at(2.0, None, Duration::from_secs(45)), 2.0);
        assert!(rising(&[0.5, 4.0, 15.0, 60.0, 300.0]));
        assert!(!rising(&[0.5, 4.0, 15.0, 60.0, 0.0]));
        assert!(!rising(&[0.5, 4.0, 4.0, 60.0, 300.0]));
        assert!(!rising(&[0.5, f32::NAN, 15.0, 60.0, 300.0]));
    }

    /// The patches' bytes: the branch is two bytes of `jnz rel8` made two `nop`s; the load keeps its four head
    /// bytes and only its displacement moves.
    #[test]
    fn the_extension_s_sites_are_whole_instructions() {
        assert_eq!((BRANCH_OLD.len(), BRANCH_NEW), (2, [0x90, 0x90]));
        assert_eq!(BRANCH + 2 + 0x24, 0x146_e0a4); // the jump's target: past the loop
        let at = 0x1_4000_0000usize + SCALE_LOAD;
        let bytes = crate::gametime::aimed(at, VMULSS, 0x1_4000_0000 + TITLE_SCALE_AT).expect("in reach");
        // image 0x14146e08a: c5 fa 59 05 02 fd 06 07 (vmulss xmm0, xmm0, [rip+0x706fd02] = image 0x1484ddd94)
        assert_eq!(bytes, [0xc5, 0xfa, 0x59, 0x05, 0x02, 0xfd, 0x06, 0x07]);
    }

    #[test]
    fn cascade_2_s_switch_reads() {
        assert_eq!(parse_cascade2(None), None);
        assert_eq!(parse_cascade2(Some(" ")), None);
        assert_eq!(parse_cascade2(Some("off")), None);
        assert_eq!(parse_cascade2(Some("0")), None);
        assert_eq!(parse_cascade2(Some("1")), None);
        assert_eq!(parse_cascade2(Some("0.5")), None);
        assert_eq!(parse_cascade2(Some("x")), None);
        assert_eq!(parse_cascade2(Some("on")), Some((CASCADE2_DEFAULT, None)));
        assert_eq!(parse_cascade2(Some("2.5")), Some((2.5, None)));
        assert_eq!(parse_cascade2(Some("9")), Some((4.0, None)));
        assert_eq!(parse_cascade2(Some("alternate:10:2.5")), Some((2.5, Some(10))));
        assert_eq!(parse_cascade2(Some("alternate:10:3")), Some((3.0, Some(10))));
        assert_eq!(parse_cascade2(Some("alternate:10")), Some((CASCADE2_DEFAULT, Some(10))));
        assert_eq!(parse_cascade2(Some("alternate:x:2")), Some((2.0, Some(60))));
        assert_eq!(parse_cascade2(Some("alternate:10:1")), None);
        // k in even windows, the title's (1) in odd ones, as LARP_LAST_CASCADE's alternation.
        let k = |secs| scale_at(2.5, Some(10), Duration::from_secs(secs));
        assert_eq!((k(0), k(9), k(10), k(19), k(20)), (2.5, 2.5, 1.0, 1.0, 2.5));
    }

    /// c3nort78play's splits at 1117 s (0.05 7.2 18.9 52.9 321.0: split 4 after the tracker's 1.75, so 183.4
    /// before it) and at 1132 s (40.0, 278.1 / 1.75 = 158.9).
    #[test]
    fn cascade_2_s_far_end_moves_and_split_4_stays_past_it() {
        let (s3, s4, raised) = cascade2_splits(52.9, 183.4, 2.5);
        assert!((s3 - 132.25).abs() < 1e-3);
        assert!((s4 - 198.375).abs() < 1e-3 && raised);
        let (s3, s4, raised) = cascade2_splits(40.0, 158.9, 2.5);
        assert_eq!((s3, s4, raised), (100.0, 158.9, false));
        let (s3, s4, _) = cascade2_splits(52.9, 183.4, 4.0);
        assert!(s4 >= SPLIT4_OVER_SPLIT3 * s3 && rising(&[0.05, 7.2, 18.9, s3, s4]));
    }

    /// The line's far end: the title's sizing only where cascade 2 left split 4 alone. c3nort78play at 1117 s
    /// (split 4 183.4 before the tracker's 1.75): k 2.5 raises it to 198.375, so the line says so and gives 183.4.
    #[test]
    fn the_far_end_is_the_title_s_only_where_cascade_2_left_it() {
        let (_, s4, raised) = cascade2_splits(52.9, 183.4, 2.5);
        assert!(raised);
        let said = far_end_said(s4, raised, 183.4);
        assert_eq!(said, "the last cascade's far end 198.4 raised by cascade 2 (the title's 183.4)");
        assert!(!said.contains("as the title sizes it"));
        let (_, s4, raised) = cascade2_splits(40.0, 158.9, 2.5);
        assert!(!raised);
        assert_eq!(far_end_said(s4, raised, 158.9), "the last cascade's far end 158.9 as the title sizes it");
    }

    /// The patched call: `E8 rel32` at image 0x14146e065 names 0x140cc1690 (the blend), returns to 0x14146e06a,
    /// the tracker's loop's `movsxd rax, [count]` (48 63 05 6f fb 06 07: 0x1484ddbe0), before its branch.
    #[test]
    fn cascade_2_s_site_is_the_blend_s_call() {
        let image = 0x1_4000_0000usize;
        let rel = i32::from_le_bytes([BLEND_CALL_OLD[1], BLEND_CALL_OLD[2], BLEND_CALL_OLD[3], BLEND_CALL_OLD[4]]);
        assert_eq!(BLEND_CALL_OLD[0], 0xe8);
        assert_eq!((image + BLEND_CALL + 5).wrapping_add_signed(rel as isize), image + BLEND);
        let back = BLEND_CALL + 5;
        assert_eq!(back, 0x146_e06a);
        assert!(back < BRANCH && BRANCH < SCALE_LOAD);
        let count_load = [0x48u8, 0x63, 0x05, 0x6f, 0xfb, 0x06, 0x07];
        let disp = i32::from_le_bytes([count_load[3], count_load[4], count_load[5], count_load[6]]);
        assert_eq!((back + 7).wrapping_add_signed(disp as isize), COUNT);
        assert_eq!((SPLIT3, SPLIT4), (0x84d_db4c, 0x84d_db50));
    }
}
