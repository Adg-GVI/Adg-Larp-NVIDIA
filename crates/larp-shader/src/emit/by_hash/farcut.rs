//! C3LIGHT: a net or a fence is cut far away by waves in place of dots under DLSS (docs/topics/grain.md "Far netting").
//!
//! Where the holes of a net are smaller than a pixel, the title keeps a pixel of the surface by lot: its cover
//! must be above `fract(52.98 * fract(0.0671 * (x + 5.588 * n) + 0.00584 * (y + 5.588 * n)))`, another number for each pixel, `n`
//! being the frame of 64. The console's own upscaling averages the dots into a veil. DLSS, and Ray Reconstruction more, takes what
//! differs from pixel to pixel for detail and keeps it.
//!
//! The same formula with four other factors is `fract((0.6 * x + y) / waves + 0.618 * n)`: neighbours get nearly the same number,
//! and over the frames each pixel gets all of them. The rows say where those factors stand in each program of the main view that
//! cuts so. Left as they are: plants, whose leaves the waves made flicker more (2.3 to 6.4 of 255 on the palms of Vice City's
//! shore; [`super::leafcut`] has them), people, cables, hair, glass, particles, mirrors and shadow maps. The lowering takes the title's factors if the host's
//! word ([`USER_FAR_CUT`]) is 0, else the word is `1 / waves` as an f32.

pub(in crate::emit) use super::super::shader::USER_FAR_CUT;

/// By a program's hash, for each cut: where the factors of x and y, the last factor, and the steps of x and y from frame to frame
/// are, in bytes.
const ROWS: &[(u64, &[[u16; 5]])] = include!("farcut_rows.rs");

/// The title's factors, as bits.
const TITLE: [u32; 4] = [0x3D89_7143, 0x3BBF_4590, 0x4253_EE82, 0x40B2_D2D8];

/// How much of a wave one pixel to the side is, by one down.
pub(in crate::emit) const SLANT: f32 = 0.6;
/// The part of a wave from frame to frame.
pub(in crate::emit) const STEP: f32 = 0.618_034;

/// A factor of the cut.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::emit) enum Factor {
    X,
    Y,
    Last,
    Step,
}

#[cfg(test)]
thread_local! {
    /// The factors a translation on this thread met.
    pub(in crate::emit) static MET: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    /// Translations on this thread leave the title's lot.
    static LEFT: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// The cuts of the program `hash`. `LARP_FAR_CUT=0`: none.
pub(in crate::emit) fn cuts(hash: u64) -> &'static [[u16; 5]] {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    if !*ON.get_or_init(|| !std::env::var("LARP_FAR_CUT").is_ok_and(|v| matches!(v.trim(), "0" | "off"))) {
        return &[];
    }
    #[cfg(test)]
    if LEFT.get() {
        return &[];
    }
    ROWS.binary_search_by_key(&hash, |r| r.0).map_or(&[], |i| ROWS[i].1)
}

/// The factor that the literal `x` of the instruction at `at` is.
pub(in crate::emit) fn factor(cuts: &[[u16; 5]], at: usize, x: u32) -> Option<Factor> {
    let k = cuts.iter().find_map(|c| c.iter().position(|&o| usize::from(o) == at))?;
    let (factor, title) = [
        (Factor::X, TITLE[0]),
        (Factor::Y, TITLE[1]),
        (Factor::Last, TITLE[2]),
        (Factor::Step, TITLE[3]),
        (Factor::Step, TITLE[3]),
    ][k];
    if x != title {
        return None;
    }
    #[cfg(test)]
    MET.set(MET.get() + 1);
    Some(factor)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn c3light_the_rows_of_the_far_cut_are_in_order() {
        assert_eq!(ROWS.len(), 422);
        assert!(ROWS.is_sorted_by(|a, b| a.0 < b.0));
        assert!(ROWS.iter().all(|r| !r.1.is_empty() && r.1.iter().all(|c| c.iter().all(|o| o % 4 == 0) && c[2] > c[0].max(c[1]))));
        // The netting of the tennis court.
        let net = cuts(0xcedd_7b38_d3be_97a1);
        assert_eq!(net, [[708, 700, 744, 692, 684]]);
        assert_eq!(factor(net, 744, TITLE[2]), Some(Factor::Last));
        assert_eq!(factor(net, 744, TITLE[3]), None);
        assert_eq!(factor(net, 748, TITLE[2]), None);
        assert!(cuts(1).is_empty());
    }

    /// With the factors the lowering makes, the title's formula is the wave: near alike beside each other, and over 64 frames spread
    /// over the whole of 0 to 1.
    #[test]
    fn c3light_the_far_cut_is_a_wave() {
        let waves = 1.0 / 96.0f32;
        let [a, b, step] = [SLANT * waves, waves, STEP / ((SLANT + 1.0) * waves)];
        let fract = |x: f32| x - x.floor();
        let at = |x: f32, y: f32, n: f32| fract(fract(a * (x + step * n) + b * (y + step * n)));
        for n in 0..64 {
            let (here, beside) = (at(1200.5, 640.5, n as f32), at(1201.5, 641.5, n as f32));
            let apart = (here - beside).abs();
            assert!(apart.min(1.0 - apart) < 0.02, "{n}: {here} {beside}");
        }
        let mut all: Vec<f32> = (0..64).map(|n| at(1200.5, 640.5, n as f32)).collect();
        all.sort_by(f32::total_cmp);
        assert!(all[0] < 0.03 && all[63] > 0.97 && all.windows(2).all(|w| w[1] - w[0] < 0.035), "{all:?}");
    }

    /// Each program of a cache's `pipelines` folder (`LARP_CENSUS_DIR`, only read) that has rows: every factor is met, and
    /// Microsoft's validator says of the program what it says of it with the title's lot alone.
    #[test]
    #[ignore = "reads the user's programs (LARP_CENSUS_DIR)"]
    fn c3light_every_factor_of_the_far_cut_is_met() {
        use crate::emit::validator::Validator;
        crate::emit::set_host_max_wave(32);
        let dir = std::path::PathBuf::from(std::env::var_os("LARP_CENSUS_DIR").expect("LARP_CENSUS_DIR"));
        let file = std::fs::read(dir.join("created-shaders.bin")).expect("the containers");
        let mut validator = Validator::load(Validator::default_path().as_deref()).expect("a validator");
        let (mut at, mut found, mut refused) = (8, std::collections::BTreeSet::new(), 0);
        while let Some(n) = file.get(at..at + 4) {
            let n = u32::from_le_bytes(n.try_into().unwrap()) as usize;
            let Some(container) = file.get(at + 4..at + 4 + n) else { break };
            at += 4 + n;
            let name = u64::from_be_bytes(blake3::hash(container).as_bytes()[..8].try_into().unwrap());
            if cuts(name).is_empty() || !found.insert(name) {
                continue;
            }
            MET.set(0);
            let shader = crate::emit::translate(container).unwrap_or_else(|e| panic!("{name:016x}: {e}"));
            assert!(MET.get() >= 5 * cuts(name).len(), "{name:016x}: {} factors", MET.get());
            assert!(shader.user_data.iter().any(|u| u.root == crate::RootType::Other(USER_FAR_CUT)), "{name:016x}");
            LEFT.set(true);
            let title = crate::emit::translate(container).unwrap_or_else(|e| panic!("{name:016x}: {e}"));
            LEFT.set(false);
            assert_ne!(title.dxil, shader.dxil);
            let [ours, title] = [shader, title].map(|s| validator.validate(&mut s.dxil.clone()));
            refused += usize::from(title.is_err());
            assert_eq!(ours, title, "{name:016x}");
        }
        println!("{} programs of {} rows, {refused} refused with the title's lot as well", found.len(), ROWS.len());
        assert!(found.len() > 50, "{}", found.len());
    }
}
