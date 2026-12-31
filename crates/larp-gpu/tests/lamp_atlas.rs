//! The lamps' shadow atlas above Low (`docs/topics/lamp-shadows.md`): every replacement that writes or reads it does so
//! through `shaders/replace/lamp_atlas.hlsli`, and the four that hand out places in the denoiser's list count a lane's
//! place from the ballot the reservation was made by.

use std::path::{Path, PathBuf};

const TRACES: [&str; 5] = ["96ccb14ef981fd85", "0e64f14fae060d04", "002e93a6cc2aa355", "07c93bfb77fecebb", "dbdbf36298727135"];
const DENOISERS: [&str; 2] = ["b1eb5db361c10621", "c07823591d4c66c0"];

fn files() -> Vec<(PathBuf, String)> {
    let shaders = Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..").join("shaders");
    let here = TRACES.iter().chain(&DENOISERS).map(|h| shaders.join("replace").join(format!("{h}.compute.hlsl")));
    let nort = TRACES.iter().map(|h| shaders.join("replace-nort").join(format!("{h}.compute.hlsl")));
    here.chain(nort).map(|p| (p.clone(), std::fs::read_to_string(&p).unwrap_or_else(|e| panic!("{}: {e}", p.display())))).collect()
}

/// The title's layout (`history << 6 | round(63 sqrt(v))`) is left in none of the twelve: one file that still wrote or
/// read it would give the others' tiles back as other visibilities, frame after frame.
#[test]
fn every_writer_and_reader_takes_the_one_layout() {
    for (path, text) in files() {
        assert!(text.contains("lamp_atlas.hlsli\""), "{}", path.display());
        assert!(!text.contains(">> 6u) & 3u") && !text.contains("mad(63.0f"), "{}: the title's byte", path.display());
        let count = |what: &str| text.matches(what).count();
        assert_eq!(count("lamp_atlas_visibility("), count("lamp_atlas_history("), "{}", path.display());
        assert!(count("lamp_atlas_byte(") > 0 && count("lamp_atlas_visibility(") > 0, "{}", path.display());
    }
}

/// No `WaveActiveBallot` of a named condition is asked for twice: dxc moves the second into both arms of the branch between
/// them, where the reserving lane sees itself alone, and two tiles then take one entry of the denoiser's list.
#[test]
fn a_place_in_the_list_is_counted_from_the_reservations_ballot() {
    for (path, text) in files() {
        let mut asked: Vec<&str> = Vec::new();
        for line in text.lines().filter(|l| !l.trim_start().starts_with("//")) {
            let Some((_, rest)) = line.split_once("WaveActiveBallot(") else { continue };
            let condition = rest.split(')').next().unwrap_or_default();
            if condition == "true" {
                continue; // (whoever is there, in five places of 07c9)
            }
            assert!(!asked.contains(&condition), "{}: {line}", path.display());
            asked.push(condition);
        }
    }
}

/// The denoisers store the mean of a history-less pixel's nine, not their sum.
#[test]
fn the_denoisers_store_a_mean() {
    for (path, text) in files() {
        let denoiser = DENOISERS.iter().any(|h| path.to_string_lossy().contains(h));
        assert_eq!(text.contains("* (1.0f / 9.0f);"), denoiser, "{}", path.display());
    }
}

/// C3HUNT: every pixel of the five traces asks `lamp_history.hlsli` for what it had, ahead of the title's own code for it, in both sets
/// by the same lines.
#[test]
fn every_pixel_of_a_lamps_trace_asks_the_one_memory() {
    let texts = files();
    for (hash, pixels) in [("002e93a6cc2aa355", 2), ("96ccb14ef981fd85", 8), ("0e64f14fae060d04", 4), ("dbdbf36298727135", 2), ("07c93bfb77fecebb", 1)] {
        let sets: Vec<Vec<&str>> = texts
            .iter()
            .filter(|(path, _)| path.to_string_lossy().contains(hash))
            .map(|(_, text)| text.lines().map(str::trim).filter(|l| l.contains("lamp_history_") || l.contains("lamp_to") || l.contains("lamp_old")).collect())
            .collect();
        assert_eq!(sets.len(), 2, "{hash}");
        assert_eq!(sets[0], sets[1], "{hash}: the set without ray tracing has other lines");
        let count = |what: &str| sets[0].iter().filter(|l| l.contains(what)).count();
        assert_eq!([count("lamp_history_take("), count("if (lamp_history_mode != 0u)"), count("lamp_history_begin("), count("lamp_history_moves(")], [pixels, pixels, 1, 1], "{hash}");
    }
}
