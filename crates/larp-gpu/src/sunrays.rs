//! C3LIGHT: what the replaced programs of the sun's ray-traced shadows are told beside the title's own words
//! (`docs/topics/lamp-shadows.md` "The sun by rays").
//!
//! The title traces one ray a pixel towards a point of the sun's disc, keeps the mean of a pixel's last four answers and
//! blurs them. Our programs (`shaders/replace/sun_*.hlsli`, from LMB-Smoove 1.0.0 by way of Fidelity, GPL-3.0-or-later)
//! trace up to three more, and while DLSS Ray Reconstruction takes the frame they leave out the mean and the blur, so that it
//! gets each frame's own answer. They read three user-data dwords that none of the title's twenty programs reads:
//!
//! | Dword | Value |
//! |---|---|
//! | 0 | [`SUN_RR_ON`] while Ray Reconstruction takes the frame, else 0 |
//! | 1 | the seed of the frame's noise: how many dispatches Ray Reconstruction has answered |
//! | 2 | the rays beside the title's one, 0 to 3 |
//!
//! `LARP_SUN_RAYS=1..4` (4 rays a pixel without it) and `LARP_SUN_RR=0` (the mean and the blur stay); a trial's `sunrays` and
//! `sunrr` win over both (`crate::trial`).

use std::sync::OnceLock;
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering::Relaxed};

use larp_shader::RootType;
use larp_shader::emit::{HostShader, SUN_RR_ON, USER_SUN_RAYS, USER_SUN_RR, USER_SUN_SEED, UserData};

use crate::trial::{self, Name};

/// The programs of the sun's shadow by rays (RTShadowTrace32HQ and RTShadowTrace32TemporalHQ in all their forms), and whether
/// each traces every pixel, itself or through its full-rate sibling's code: those take dwords 0 and 1.
const PROGRAMS: [(&str, bool); 20] = [
    ("1250dc0656b3c091", true),
    ("221925bf9ed4e06e", false),
    ("22f3f0f74693bff9", false),
    ("43ce3255529b200a", true),
    ("534b3645dd344ab2", true),
    ("693d1d787d4a22eb", false),
    ("7ec122fc9eedf367", false),
    ("813783478ebb80e6", true),
    ("881646f629ed5b13", true),
    ("9701445db7a7e2f9", false),
    ("9ad3577822ed8af2", false),
    ("a41f0b553a07e79d", true),
    ("a96bb7e19625fc8d", false),
    ("b1e1f8b58b12a8bb", true),
    ("c2d3fdeffa839418", false),
    ("d50c03da6d935d87", false),
    ("e9c39e7efe3c508d", true),
    ("f656e96a62bb116b", false),
    ("fb515ca95d694c18", true),
    ("ffd9788ba9fec033", true),
];

/// Declares the dwords in the interface of a replaced program of the sun's; any other stays as it is.
pub(crate) fn declare(hash: &str, host: &mut HostShader) -> Result<(), String> {
    let Some(&(_, every_pixel)) = PROGRAMS.iter().find(|p| p.0 == hash) else { return Ok(()) };
    if let Some(u) = host.user_data.iter().find(|u| u.index < 3) {
        return Err(format!("the title's program reads user data {}, which the replacement takes for its own", u.index));
    }
    for (index, kind, reads) in [(0, USER_SUN_RR, every_pixel), (1, USER_SUN_SEED, every_pixel), (2, USER_SUN_RAYS, true)] {
        if reads {
            host.user_data.push(UserData { index, slot: 0, root: RootType::Other(kind), dword: 0 });
        }
    }
    Ok(())
}

/// The dispatches Ray Reconstruction has answered, and the frame up to which the last one counts.
static ANSWERED: AtomicU32 = AtomicU32::new(0);
static UNTIL: AtomicU64 = AtomicU64::new(0);

/// Ray Reconstruction answered an upscaler's dispatch, or left it.
pub(crate) fn upscaled(by_reconstruction: bool) {
    if by_reconstruction {
        ANSWERED.fetch_add(1, Relaxed);
        UNTIL.store(crate::frame::current().saturating_add(2), Relaxed);
    } else {
        UNTIL.store(0, Relaxed);
    }
}

/// `LARP_SUN_RAYS` and `LARP_SUN_RR`.
fn own() -> (u32, bool) {
    static OWN: OnceLock<(u32, bool)> = OnceLock::new();
    *OWN.get_or_init(|| {
        let rays = rays(std::env::var("LARP_SUN_RAYS").ok().as_deref());
        let raw = !std::env::var("LARP_SUN_RR").is_ok_and(|v| matches!(v.trim(), "0" | "off"));
        tracing::info!(
            "the sun's shadow by rays: {rays} a pixel (LARP_SUN_RAYS), {} (LARP_SUN_RR)",
            if raw { "each frame's own answer to Ray Reconstruction" } else { "the title's mean and blur always" }
        );
        (rays, raw)
    })
}

fn rays(text: Option<&str>) -> u32 {
    match text.map(str::trim) {
        None | Some("") => MOST,
        Some(t) => t.parse().ok().filter(|n| (1..=MOST).contains(n)).unwrap_or_else(|| {
            tracing::warn!("LARP_SUN_RAYS={t}: 1 to {MOST}; it is {MOST}");
            MOST
        }),
    }
}
const MOST: u32 = 4;

/// The value of a dword of this module's; `None`: another's.
pub(crate) fn word(kind: u32) -> Option<u32> {
    match kind {
        USER_SUN_RR => {
            let takes = trial::on(Name::SunRr, own().1) && crate::frame::current() < UNTIL.load(Relaxed);
            Some(if takes { SUN_RR_ON } else { 0 })
        }
        USER_SUN_SEED => Some(ANSWERED.load(Relaxed)),
        USER_SUN_RAYS => Some(trial::value(Name::SunRays).map_or(own().0, |v| (v as u32).clamp(1, MOST)) - 1),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn four_rays_unless_asked() {
        assert_eq!([rays(None), rays(Some("")), rays(Some("9")), rays(Some("many"))], [4; 4]);
        assert_eq!([rays(Some("1")), rays(Some(" 3 "))], [1, 3]);
    }

    /// The word holds in the frame of Ray Reconstruction's answer and the next; the seed is another each answer.
    #[test]
    fn the_word_follows_the_upscaler() {
        upscaled(false);
        assert_eq!(word(USER_SUN_RR), Some(0));
        let seed = word(USER_SUN_SEED);
        upscaled(true);
        assert_eq!(word(USER_SUN_RR), Some(SUN_RR_ON));
        assert_ne!(word(USER_SUN_SEED), seed);
        upscaled(false);
        assert_eq!(word(USER_SUN_RR), Some(0));
        assert_eq!(word(USER_SUN_RAYS), Some(3));
        assert_eq!(word(larp_shader::emit::USER_GROUP_BASE), None);
    }

    #[test]
    fn each_has_its_program_in_the_set() {
        assert!(PROGRAMS.is_sorted_by(|a, b| a.0 < b.0));
        for (hash, every_pixel) in PROGRAMS {
            let file = format!("{}/../../shaders/replace/{hash}.compute.hlsl", env!("CARGO_MANIFEST_DIR"));
            let text = std::fs::read_to_string(&file).unwrap_or_else(|e| panic!("{file}: {e}"));
            assert!(text.contains("sun_ss_rays("), "{hash} takes the rays");
            assert_eq!(text.contains("#include \"sun_rr.hlsli\"") || text.contains("#define LARP_SUN_TWO_GROUPS"), every_pixel, "{hash}");
        }
    }
}
