//! C3LIGHT: the picture's quality levels, all together: the presets the title ships for each console, as the F10 menu
//! offers them (`larp_hle::settings`; docs/topics/presets.md).
//!
//! The levels are the title's own, read from its `data.rpf/data/settings/presets.zmt`: its presets `Xbox Series S`,
//! `Xbox Series X` and `PlayStation5 Pro`, and `SafeMode`, the lowest it has, offered as Potato. Each names only what
//! is an option here ([`crate::settings::SETTINGS`]); what is the player's taste or the display's (size, upscaler,
//! frame rate, motion blur) is in none. What else the title's name and ours do not: docs/topics/presets.md.

/// A preset: the name the menu shows, and what it is.
pub struct Preset {
    pub name: &'static str,
    pub about: &'static str,
}

/// The presets, from the least to the most: the columns of [`LEVELS`].
pub const PRESETS: [Preset; 4] = [
    Preset { name: "Potato", about: "the lowest the game has, for a card that struggles" },
    Preset { name: "Series S", about: "as on the smaller Xbox" },
    Preset { name: "Series X", about: "as on the bigger Xbox" },
    Preset { name: "PS5 Pro", about: "Series X, with sun and lamp shadows ray-traced" },
];

/// The place of the PlayStation 5 Pro's in [`PRESETS`]: the one whose shadows are ray-traced.
pub const PRO: usize = 3;

/// The option's default: the title's own, or ours where we have one of our own.
pub const DEFAULT: &str = "=";

/// Each option's value in each preset, as its choice's text, or [`DEFAULT`].
///
/// The PS5 Pro's own object distance (1) is below our default (2): the highest preset takes nothing away, so it stays at
/// ours there. Potato's bounced light (low) is ours: `SafeMode` names none.
pub const LEVELS: &[(&str, [&str; 4])] = &[
    ("bvh_quality", ["low", "low", "high", "ultra"]),
    ("decal_quality", ["low", DEFAULT, DEFAULT, DEFAULT]),
    ("decoration_resolution_shift", ["1", "1", "0", "0"]),
    ("deepsurface_quality", ["low", "high", "high", "high"]),
    ("directional_shadow_quality", ["low", "medium", "high", "low"]),
    ("global_illumination_quality", ["low", "medium", "medium", "high"]),
    ("grass_lod", ["0.5", "0.8", "1", "1"]),
    ("hair_gpu_memory_budget", ["low", "low", "high", "high"]),
    ("hair_simulation_quality", ["low", "low", "high", "high"]),
    ("imposter_quality", ["low", "low", "medium", "medium"]),
    ("lighting_quality", ["low", "medium", "medium", "medium"]),
    ("local_shadow_quality", ["low", "low", "high", "low"]),
    ("lod_scale", ["0.75", "1", "1", DEFAULT]),
    ("mirror_quality", ["low", "high", "high", "high"]),
    ("particle_quality", ["low", "medium", "medium", "medium"]),
    ("pom_quality", ["low", "medium", "medium", "medium"]),
    ("reflection_quality", ["low", "low", "low", "low"]),
    ("rt_directional_shadows", ["low", "low", "low", "high"]),
    ("rt_local_shadows", ["low", "low", "low", "high"]),
    ("rt_lod_light_shadows", ["off", "off", "off", "on"]),
    ("shadow_alpha_shadow_quality", ["low", "low", "medium", "high"]),
    ("shadow_alpha_tinted_shadows", ["off", "off", "on", "on"]),
    ("shadow_grass_shadows", ["low", "low", "medium", "medium"]),
    ("shadow_particle_shadows", ["off", "on", "on", "on"]),
    ("shadow_soft_shadows", ["low", "high", "high", "high"]),
    ("subsurface_scatter_quality", [DEFAULT, "medium", "medium", "medium"]),
    ("tessellation", ["low", "low", "high", "high"]),
    ("texture_quality", ["low", "medium", "high", "high"]),
    ("texture_streaming_quality", ["low", "low", "medium", "medium"]),
    ("timecycle_quality", ["low", "low", "medium", "medium"]),
    ("tree_quality", ["low", "low", "medium", "medium"]),
    ("vehicle_hd_count", ["0", "0", "2", "2"]),
    ("vehicle_max_texture_quality", ["medium", "medium", "ultra", "ultra"]),
    ("volumetrics_lighting_quality", ["low", "low", "medium", "medium"]),
    ("water_lighting_quality", ["low", "high", "high", "high"]),
    ("water_reflection_ssr", ["off", "on", "on", "on"]),
    ("water_simulation_quality", ["low", "medium", "high", "high"]),
    ("water_surface_wave_sim_quality", ["medium", "medium", "high", "high"]),
    ("water_tessellation_quality", ["low", "low", DEFAULT, DEFAULT]),
    ("weapon_max_texture_quality", ["low", "low", "medium", "medium"]),
];

/// The value of the option of `row` in `preset`. Without ray tracing the PS5 Pro uses the Series X's shadows and BVH pool.
/// C3HUNT: the extra 200 MiB buys no traced detail with rays off. Replacing that pool on the way back to Default
/// can exhaust the title's heap (docs/topics/visual-debugging.md "Native presets with ray tracing off").
pub fn level(row: &(&'static str, [&'static str; 4]), preset: usize, ray_tracing: bool) -> &'static str {
    let by_rays = matches!(
        row.0,
        "bvh_quality" | "directional_shadow_quality" | "local_shadow_quality" | "rt_directional_shadows" | "rt_local_shadows" | "rt_lod_light_shadows"
    );
    row.1[if preset == PRO && by_rays && !ray_tracing { PRO - 1 } else { preset }]
}

/// The preset called `name`, in any case.
pub fn named(name: &str) -> Option<usize> {
    PRESETS.iter().position(|p| p.name.eq_ignore_ascii_case(name.trim()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::SETTINGS;

    /// Every row is an option of ours, once, and each of its values is one the option takes.
    #[test]
    fn every_level_is_one_its_option_takes() {
        for (at, (key, levels)) in LEVELS.iter().enumerate() {
            let s = SETTINGS.iter().find(|s| s.key == *key).unwrap_or_else(|| panic!("{key} is no option"));
            assert!(LEVELS[..at].iter().all(|r| r.0 != *key), "{key} stands twice");
            for text in levels {
                assert!(*text == DEFAULT || s.choices.iter().any(|c| c.text == *text), "{key}: {text}");
            }
        }
    }

    /// The PS5 Pro differs from the Series X only in what its preset names and our default; with no rays its
    /// shadows are the Series X's.
    #[test]
    fn the_pro_is_a_series_x_with_ray_traced_shadows() {
        let differs: Vec<&str> = LEVELS.iter().filter(|r| r.1[2] != r.1[3]).map(|r| r.0).collect();
        assert_eq!(
            differs,
            [
                "bvh_quality", "directional_shadow_quality", "global_illumination_quality", "local_shadow_quality", "lod_scale",
                "rt_directional_shadows", "rt_local_shadows", "rt_lod_light_shadows", "shadow_alpha_shadow_quality",
            ]
        );
        let of = |key: &str, rays| level(LEVELS.iter().find(|r| r.0 == key).unwrap(), PRO, rays);
        assert_eq!((of("bvh_quality", true), of("bvh_quality", false)), ("ultra", "high"));
        assert_eq!((of("directional_shadow_quality", true), of("directional_shadow_quality", false)), ("low", "high"));
        assert_eq!((of("local_shadow_quality", true), of("local_shadow_quality", false)), ("low", "high"));
        assert_eq!((of("rt_directional_shadows", true), of("rt_directional_shadows", false)), ("high", "low"));
        assert_eq!((of("rt_local_shadows", true), of("rt_local_shadows", false)), ("high", "low"));
        assert_eq!((of("rt_lod_light_shadows", true), of("rt_lod_light_shadows", false)), ("on", "off"));
        assert_eq!(named("ps5 pro"), Some(PRO));
    }
}
