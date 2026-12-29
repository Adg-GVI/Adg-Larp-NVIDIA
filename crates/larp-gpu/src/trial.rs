//! C3LIGHT: a change switched on and off while the game runs, for whoever plays it by `probes\live.py`
//! (docs/topics/live.md "A change beside the picture without it").
//!
//! `LARP_TRIAL=<file>`: its first line says what is in force, read twenty times a second: `none`, or values joined by `+`
//! (`rtangle=1.5+water=0`). What it does not name is as the run has it without a trial. A line in the log at each change says
//! what is in force from then on, and in how many frames each name has had a value.

use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering::Relaxed};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

/// What a trial can change.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(usize)]
pub enum Name {
    /// The player's headlights take a sharp shadow map: 0 the title's rule, 1 ours.
    Headlights,
    /// The angle, in degrees, below which a static object leaves the ray-tracing scene.
    RtAngle,
    /// Which types of static things that angle is for, a bit each in the order of larp-hle's `rtscene::OURS`.
    RtTypes,
    /// Up to how many metres trees bend in the scene of the sun's rays, the title's 128 at the most.
    SunBend,
    /// How many levels finer than the picture's own lines ask for the textures are read.
    MipFiner,
    /// The water's reflections with Ray Reconstruction: 0 the bare ray, 1 the title's resolve, 2 the bare ray and all water told of, 3 held down.
    Water,
    /// Which set of `LARP_SET_TURNS` holds: 1 the first, 0 none.
    Set,
    /// The programs of `LARP_SKIP_PIPELINES=trial:...` run: 1.
    Skipped,
    /// The rays a pixel of the sun's shadow, 1 to 4.
    SunRays,
    /// While Ray Reconstruction takes the frame, the sun's shadow without the title's mean and blur: 1.
    SunRr,
    /// Ray Reconstruction's roughness widened by what one pixel averages: 0 the material's own, 1 ours.
    RoughGuide,
    /// The ceiling of one bare reflection sample, in the frame's own light; 0 none.
    FireFly,
    /// The roughness from which the title's own filtered reflection is taken in place of the bare one; 0 never.
    RawRough,
    /// The exposure eases as the phone comes and goes: 0 the title's jump, 1 ours.
    PhoneEye,
    /// As its reflections go back to half the size the title has two lists of tiles a layer again: 0 the one it is left with, 1 ours.
    Lists,
    /// The order of the jitter's phases under Ray Reconstruction (`jitter.rs`): 0 the title's, 1 `pairs`, 2 `fours`.
    Jitter,
    /// Leaves tell the upscaler their movement with the last frame's wind: 0 the title's, which leaves the wind out, 1 ours.
    LeafSway,
    /// Nets and fences are cut far away by waves of so many pixels under DLSS: 0 by the title's lot.
    FarCut,
    /// How many times steeper the leaves of plants fade by lot: 0 as the title has it.
    LeafCut,
    /// C3PT: the path tracing's level: 0 off, 1 contact, 2 full.
    PathTrace,
    /// C3PT: the sun in the light its rays bring: 0 without.
    PathSun,
    /// C3PT: the parts of its level `full`, 0 without: the struck material's own colour (else a grey),
    PathColour,
    /// the lamps at the strike,
    PathLamps,
    /// the strikes kept from frame to frame,
    PathTime,
    /// those shared between neighbours,
    PathSpace,
    /// and the means of the light on what is struck.
    PathCache,
    /// Ray Reconstruction's model: 0 NVIDIA's pick, 4 D, 5 E, 6 F (`rr.rs`).
    RrModel,
    /// Super Resolution's model: 1 A, 11 K, 12 L, 13 M (`dlss.rs`); 0 each mode's own.
    SrModel,
}
use Name::*;
const NAMES: [(&str, Name); 28] = [
    ("headlights", Headlights),
    ("rtangle", RtAngle),
    ("rttypes", RtTypes),
    ("sunbend", SunBend),
    ("mipfiner", MipFiner),
    ("water", Water),
    ("set", Set),
    ("skipped", Skipped),
    ("sunrays", SunRays),
    ("sunrr", SunRr),
    ("roughguide", RoughGuide),
    ("firefly", FireFly),
    ("rawrough", RawRough),
    ("phoneeye", PhoneEye),
    ("lists", Lists),
    ("jitter", Jitter),
    ("leafsway", LeafSway),
    ("farcut", FarCut),
    ("leafcut", LeafCut),
    ("pathtrace", PathTrace),
    ("pathsun", PathSun),
    ("pathcolour", PathColour),
    ("pathlamps", PathLamps),
    ("pathtime", PathTime),
    ("pathspace", PathSpace),
    ("pathcache", PathCache),
    ("rrmodel", RrModel),
    ("srmodel", SrModel),
];

/// No value: a number that is none, which no state can name.
const NONE: u32 = u32::MAX;
static VALUES: [AtomicU32; NAMES.len()] = [const { AtomicU32::new(NONE) }; NAMES.len()];
/// How many frames each name had a value in.
static FRAMES: [AtomicU64; NAMES.len()] = [const { AtomicU64::new(0) }; NAMES.len()];

/// What the trial has in force for `name` now; `None`: nothing, so the asker's own.
#[inline]
pub fn value(name: Name) -> Option<f32> {
    let bits = VALUES[name as usize].load(Relaxed);
    (bits != NONE).then(|| f32::from_bits(bits))
}

/// [`value`] as a switch.
#[inline]
pub fn on(name: Name, own: bool) -> bool {
    value(name).map_or(own, |v| v != 0.0)
}

type State = Vec<(Name, f32)>;

fn state(text: &str) -> Option<State> {
    let text = text.trim();
    if text.is_empty() || text == "none" {
        return Some(State::new());
    }
    text.split('+')
        .map(|kv| {
            let (k, v) = kv.split_once('=')?;
            let name = NAMES.iter().find(|n| n.0 == k.trim())?.1;
            Some((name, v.trim().parse::<f32>().ok().filter(|v| v.is_finite())?))
        })
        .collect()
}

fn file() -> Option<&'static PathBuf> {
    static FILE: OnceLock<Option<PathBuf>> = OnceLock::new();
    FILE.get_or_init(|| std::env::var_os("LARP_TRIAL").filter(|f| !f.is_empty()).map(PathBuf::from)).as_ref()
}

/// Whether this run has a trial.
pub fn there() -> bool {
    file().is_some()
}

/// Every frame, ahead of what asks for a [`value`].
pub fn frame() {
    let Some(file) = file() else { return };
    static NOW: Mutex<Option<(Instant, String)>> = Mutex::new(None);
    let mut now = NOW.lock().unwrap_or_else(|e| e.into_inner());
    let time = Instant::now();
    let (looked, said) = now.get_or_insert_with(|| (time - Duration::from_secs(1), String::new()));
    if time - *looked >= Duration::from_millis(50) {
        *looked = time;
        // (A line without its end is still being written.)
        let text = std::fs::read_to_string(file).unwrap_or_default();
        if let Some((line, _)) = text.split_once('\n')
            && line.trim() != said
        {
            line.trim().clone_into(said);
            match state(line) {
                Some(values) => take(&values),
                None => tracing::warn!("trial: `{said}` is not none or <name>=<number>+..., with the names {}; nothing changed", names()),
            }
        }
    }
    drop(now);
    for (bits, frames) in VALUES.iter().zip(&FRAMES) {
        if bits.load(Relaxed) != NONE {
            frames.fetch_add(1, Relaxed);
        }
    }
}

fn take(values: &State) {
    for (i, bits) in VALUES.iter().enumerate() {
        bits.store(values.iter().find(|v| v.0 as usize == i).map_or(NONE, |v| v.1.to_bits()), Relaxed);
    }
    let frames = NAMES.iter().zip(&FRAMES).map(|(n, f)| format!("{}={}", n.0, f.load(Relaxed))).collect::<Vec<_>>();
    tracing::info!("trial: {}; frames with a value: {}", said(values), frames.join(" "));
}

fn names() -> String {
    NAMES.map(|n| n.0).join(", ")
}

fn said(values: &State) -> String {
    if values.is_empty() {
        return "none".to_owned();
    }
    values.iter().map(|(n, v)| format!("{}={v}", NAMES[*n as usize].0)).collect::<Vec<_>>().join("+")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_names_stand_at_their_own_places() {
        for (i, (text, name)) in NAMES.iter().enumerate() {
            assert_eq!(*name as usize, i, "{text}");
        }
    }

    #[test]
    fn a_state_s_words() {
        assert_eq!(state(" none "), Some(vec![]));
        assert_eq!(state("rtangle=0.5+ water=1"), Some(vec![(RtAngle, 0.5), (Water, 1.0)]));
        assert_eq!(said(&state("mipfiner=0.95+water=0").unwrap()), "mipfiner=0.95+water=0");
        for wrong in ["sun=1", "water", "water=x", "water=nan", "water=1+"] {
            assert_eq!(state(wrong), None, "{wrong}");
        }
    }

    #[test]
    fn no_trial_leaves_everything_to_its_own() {
        assert_eq!(value(Water), None);
        assert!(on(Headlights, true) && !on(Headlights, false));
    }
}
