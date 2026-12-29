//! C3PT: the title's sun (or moon), read for the light our own rays bring (`docs/topics/path-tracing.md` "The sun").
//!
//! The title keeps its directional light in four globals: the way to it ([`TO_KEY`]), its strength ([`STRENGTH`]) and its
//! colour ([`TINT`]), written by `FUN_140ffef30` and taken together by `FUN_145339110` where it makes the light it shades
//! with; and the way to the sun in the sky ([`TO_SUN`]). At night the first is the moon's or a mix of both: the light is
//! given only while the two agree and stand above the horizon, so a wrong one is never traced to.
//!
//! Nothing is patched: the three getters whose code names the places are compared byte for byte before a place is read.

use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};

use larp_gpu::pt::Sun;

/// The build whose places these are (its BLAKE3).
const BUILD: &str = "b99f876b74d4a77f03af5f878223b27bd647b5c35a79d5decd9f716504239e93";

/// A getter's place, its first bytes, and the place its 32-bit displacement (at byte 4 of 8) names.
type Getter = (usize, &'static [u8], usize);
const GETTERS: [Getter; 3] = [
    // vmovaps xmm0, [TO_KEY]; vmovaps [rcx], xmm0; ret
    (0x0533_9370, &[0xC5, 0xF8, 0x28, 0x05, 0x18, 0xEC, 0x2D, 0x03, 0xC5, 0xF8, 0x29, 0x01, 0xC3], TO_KEY),
    // vmovss xmm0, [STRENGTH]; ret
    (0x0533_9350, &[0xC5, 0xFA, 0x10, 0x05, 0x48, 0xEC, 0x2D, 0x03, 0xC3], STRENGTH),
    // vmovaps xmm0, [TINT]; vmovaps [rcx], xmm0; ret
    (0x00A9_56E0, &[0xC5, 0xF8, 0x28, 0x05, 0xC8, 0x28, 0xB8, 0x07, 0xC5, 0xF8, 0x29, 0x01, 0xC3], TINT),
];
/// Towards the light the title shades with (four floats, z up).
const TO_KEY: usize = 0x0861_7F90;
const STRENGTH: usize = 0x0861_7FA0;
const TINT: usize = 0x0861_7FB0;
/// Towards the sun in the sky.
const TO_SUN: usize = 0x0861_7E50;

static BASE: AtomicUsize = AtomicUsize::new(0);

/// # Safety
/// `base` is the mapped title image.
pub unsafe fn install(hash: &str, base: usize) {
    if !hash.eq_ignore_ascii_case(BUILD) {
        return;
    }
    for (at, code, _) in GETTERS {
        // SAFETY: the title's own code, of this build, inside its image.
        let there = unsafe { std::slice::from_raw_parts((base + at) as *const u8, code.len()) };
        if there != code {
            tracing::warn!("path tracing: title+{at:#x} is not the code known there: its rays bring no sun");
            return;
        }
    }
    BASE.store(base, Relaxed);
    larp_gpu::pt::arm_sun(read);
}

fn read() -> Option<Sun> {
    let base = BASE.load(Relaxed);
    if base == 0 {
        return None;
    }
    // SAFETY: globals of the title's in its image, which are never unmapped. (It may be writing them: a mix of two frames'
    // values is as good as either, and what is none at all is refused by [`sun`].)
    let float = |at: usize| unsafe { ((base + at) as *const f32).read_volatile() };
    let three = |at: usize| [float(at), float(at + 4), float(at + 8)];
    sun(three(TO_KEY), three(TO_SUN), float(STRENGTH), three(TINT))
}

/// The light of the sun, where the light shaded with is the sun's.
fn sun(to_key: [f32; 3], to_sun: [f32; 3], strength: f32, tint: [f32; 3]) -> Option<Sun> {
    let dot = |a: [f32; 3], b: [f32; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
    let long = dot(to_key, to_key).sqrt();
    let light = tint.map(|c| c * strength);
    // (Written so that no number at all fails each.)
    let good = (0.98..=1.02).contains(&long)
        && to_key[2] > 0.0
        && dot(to_key, to_sun) > 0.999 * long * dot(to_sun, to_sun).sqrt()
        && light.iter().all(|c| c.is_finite() && *c >= 0.0)
        && light.iter().any(|c| *c > 0.0);
    good.then(|| Sun { to: to_key.map(|c| c / long), light })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_getters_name_the_places() {
        for (at, code, place) in GETTERS {
            let to = i32::from_le_bytes(code[4..8].try_into().unwrap());
            assert_eq!(at + 8 + to as usize, place, "{at:#x}");
            assert_eq!(*code.last().unwrap(), 0xC3);
        }
    }

    #[test]
    fn only_the_sun_above_the_horizon() {
        let up = [0.6, 0.0, 0.8];
        let got = sun(up, up, 2.0, [1.0, 0.5, 0.25]).expect("the sun");
        assert_eq!(got.light, [2.0, 1.0, 0.5]);
        assert!((got.to[0] - 0.6).abs() < 1e-6 && (got.to[2] - 0.8).abs() < 1e-6);
        assert_eq!(sun(up, [-0.6, 0.0, 0.8], 2.0, [1.0; 3]), None, "the moon's");
        assert_eq!(sun([0.6, 0.0, -0.8], [0.6, 0.0, -0.8], 2.0, [1.0; 3]), None, "below the horizon");
        assert_eq!(sun([0.0; 3], [0.0; 3], 2.0, [1.0; 3]), None);
        assert_eq!(sun(up, up, 0.0, [1.0; 3]), None, "no light");
        assert_eq!(sun(up, up, f32::NAN, [1.0; 3]), None);
        assert_eq!(sun([f32::NAN; 3], up, 1.0, [1.0; 3]), None);
        assert_eq!(sun(up, up, 1.0, [1.0, -1.0, 1.0]), None);
    }
}
