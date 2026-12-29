//! C3LIGHT: a plant's leaves fade by lot over an eighth of their fade in place of all of it (docs/topics/grain.md "Leaves that fade").
//!
//! Each program of the title's plants keeps a pixel if its cover times its fade is above a number drawn by lot, another for each
//! pixel and each of 64 frames. The fade is not only for the moment a plant comes or goes: at 30 m most leaves of most trees stand
//! half way in it, for as long as one stays there, so their pixels come and go in every frame. The console's own upscaling
//! averages some of that; DLSS, with Ray Reconstruction or without, shows it as flicker.
//!
//! Ours takes the lot only in the middle eighth of the fade. Above it a leaf is there where its cover is a half or more, below it
//! is not. It is one instruction in each program, the product the lot is held against: the rows say where it stands. The two that
//! follow it, the compare and what it feeds, stay the title's. Mirrors are left out. The host's word ([`USER_LEAF_CUT`]) is 0 for
//! the title's fade, else how many times steeper ours is, as an f32.

pub(in crate::emit) use super::super::shader::USER_LEAF_CUT;

/// By a program's hash: where the product of the cover (its first factor) and the fade (its second) is, in bytes.
const ROWS: &[(u64, u16)] = include!("leafcut_rows.rs");

#[cfg(test)]
thread_local! {
    /// The products a translation on this thread met.
    pub(in crate::emit) static MET: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    /// Translations on this thread leave the title's fade.
    static LEFT: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Where the program `hash` holds its fade against the lot. `LARP_LEAF_CUT=0`: nowhere.
pub(in crate::emit) fn product(hash: u64) -> Option<u16> {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    if !*ON.get_or_init(|| !std::env::var("LARP_LEAF_CUT").is_ok_and(|v| matches!(v.trim(), "0" | "off"))) {
        return None;
    }
    #[cfg(test)]
    if LEFT.get() {
        return None;
    }
    ROWS.binary_search_by_key(&hash, |r| r.0).ok().map(|i| ROWS[i].1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn c3light_the_rows_of_the_leaves_are_in_order() {
        assert_eq!(ROWS.len(), 63);
        assert!(ROWS.is_sorted_by(|a, b| a.0 < b.0));
        assert!(ROWS.iter().all(|r| r.1 % 4 == 0));
        // The palms of the shore, and one that writes the depth alone.
        assert!(product(0x64ea_0f34_28db_6a24).is_some());
        assert_eq!(product(0x000c_f645_78e8_5220), Some(0x5E8));
        assert_eq!(product(1), None);
        // No program has both rules.
        assert!(ROWS.iter().all(|r| super::super::farcut::cuts(r.0).is_empty()));
    }

    /// What the lowering makes of the product, held against a lot of 0 to 1.
    #[test]
    fn c3light_the_fade_of_leaves_is_narrow() {
        let product = |cover: f32, fade: f32, steep: f32| {
            let f = ((fade - 0.5) * steep + 0.5).clamp(0.0, 1.0);
            if f >= 1.0 { if cover >= 0.5 { 1.0 } else { -1.0 } } else { cover * f }
        };
        let kept = |cover, fade, lot: f32| !(lot > product(cover, fade, 8.0));
        for lot in [0.001, 0.3, 0.7, 0.999] {
            assert!(kept(1.0, 0.6, lot) && kept(0.5, 1.0, lot) && !kept(0.49, 1.0, lot) && !kept(1.0, 0.4, lot));
        }
        assert!(kept(1.0, 0.5, 0.4) && !kept(1.0, 0.5, 0.6));
    }

    /// Each program of a cache's `pipelines` folder (`LARP_CENSUS_DIR`, only read) that has a row: the product is met, and
    /// Microsoft's validator says of the program what it says of it with the title's fade.
    #[test]
    #[ignore = "reads the user's programs (LARP_CENSUS_DIR)"]
    fn c3light_every_fade_of_leaves_is_met() {
        use crate::emit::validator::Validator;
        crate::emit::set_host_max_wave(32);
        let dir = std::path::PathBuf::from(std::env::var_os("LARP_CENSUS_DIR").expect("LARP_CENSUS_DIR"));
        let file = std::fs::read(dir.join("created-shaders.bin")).expect("the containers");
        let mut validator = Validator::load(Validator::default_path().as_deref()).expect("a validator");
        let (mut at, mut found) = (8, std::collections::BTreeSet::new());
        while let Some(n) = file.get(at..at + 4) {
            let n = u32::from_le_bytes(n.try_into().unwrap()) as usize;
            let Some(container) = file.get(at + 4..at + 4 + n) else { break };
            at += 4 + n;
            let name = u64::from_be_bytes(blake3::hash(container).as_bytes()[..8].try_into().unwrap());
            if product(name).is_none() || !found.insert(name) {
                continue;
            }
            MET.set(0);
            let shader = crate::emit::translate(container).unwrap_or_else(|e| panic!("{name:016x}: {e}"));
            assert!(MET.get() > 0, "{name:016x}");
            assert!(shader.user_data.iter().any(|u| u.root == crate::RootType::Other(USER_LEAF_CUT)), "{name:016x}");
            LEFT.set(true);
            let title = crate::emit::translate(container).unwrap_or_else(|e| panic!("{name:016x}: {e}"));
            LEFT.set(false);
            assert_ne!(title.dxil, shader.dxil);
            let [ours, title] = [shader, title].map(|s| validator.validate(&mut s.dxil.clone()));
            assert_eq!(ours, title, "{name:016x}");
        }
        println!("{} programs of {} rows", found.len(), ROWS.len());
        assert!(found.len() > 10, "{}", found.len());
    }
}
