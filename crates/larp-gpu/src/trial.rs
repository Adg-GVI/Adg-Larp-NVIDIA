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
    /// C3GLIDE: those waves stay while the picture moves by up to so many pixels a frame; more, and it is the title's lot.
    FarCutMoves,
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
    /// C3HUNT: how a pixel of the lamps' shadows finds what it had: 0 the title's one neighbour by lot, 1 all four, 2 those on its own surface, 3 that
    /// but on what can move by itself, 4 as 2 and no tile forgets because something moves (`lamphistory.rs`).
    LampHistory,
    /// C3HUNT: glints are held down in the bloom's first level by the rendered pixel's size (`shader_replace::BLOOM`): 0 by the
    /// picture's, as the title does.
    Glow,
    /// C3HUNT: how many times what the plain mean gives it a later frame weighs in a memory of the bounced light still growing (`lightlater.rs`):
    /// 1 as much.
    LightLater,
    /// C3HUNT: a dev build's sums of what the lamps' memory does (`lamphistory.rs`): 0 not taken.
    LampSums,
    /// C3HUNT: how many blocks of 5.3 ms the sound's ring may hold (`larp-hle` `ch3fix.rs`), 4 to 12.
    SoundRing,
    /// C3HUNT: the title's mixing thread does not sleep after a mix: 1.
    SoundFill,
    /// C3HUNT: the output ends that thread's sleep as it takes samples: 1.
    SoundWake,
    /// C3HUNT: while the stall watch takes every thread's stack, it and the thread it stops stand over all others (`stall.rs`):
    /// 0 each as it is.
    DumpRaised,
    /// C3HUNT: FSR's frame generation goes on until XeSS can take the swap chain (`dlssfg.rs`), and one taken back
    /// before that holds no present (`xess.rs` `cool`): 0 it goes off as XeSS is asked for, and a present waits for the compile's end.
    FsrGoesOn,
    /// C3HUNT: the heap pass is told of all that came since its last look, however much that is: 0 the lengths its logs had, past which it looks
    /// at every slot (`draw.rs` `heap_pass`).
    HeapLog,
    /// C3HUNT: a dev build marks a cut where the live line's `tp` or `put` makes the title's own camera jump (`larp-hle` `camcuts.rs`): 0 the
    /// title's marks alone.
    JumpCut,
    /// C3HUNT: the standing heaps the host copies of title buffers are cut from may take 1 GB of the card's memory (`copyslab.rs`): 0 the
    /// 512 MB they had, past which each copy is made as a buffer of its own.
    SlabRoom,
    /// C3HUNT: up to 4,096 streamed textures wait for the submission that fills them (`texearly.rs`): 0 the 256 it was, past which the submitting
    /// thread makes them.
    TexRoom,
    /// C3HUNT: slots of the title's persistent tables let go of what they show of a pool given back (`staleslots.rs`): 0 they keep it.
    StaleSlots,
    /// C3HUNT: the alias pool's host copies share memory (`poolheap.rs`), from the next frame reset on: 0 each has its own.
    PoolShare,
    /// C3HUNT: with [`Name::PoolOwnTo`]: the alias pool's members from this rank (by address) up to that one have memory of their own, from the
    /// next frame reset on, the others lie as they would (`poolheap.rs`): which of them must not share is found by halves.
    PoolOwn,
    PoolOwnTo,
    /// C3HUNT: dev probes for the screen gradient and the exposure targets on a frame reset.
    #[cfg(feature = "monitors")]
    Gradient,
    #[cfg(feature = "monitors")]
    ExposureTrace,
    /// C3HUNT: the first DXGI present after DLAA to the title's own upscaler, 0 show it, 1 hold the last.
    #[cfg(feature = "monitors")]
    ResetHold,
    /// C3HUNT: title mask (1), blur (2), history (4), omit the fade (8),
    /// omit it on early returns alone (16), on weighted samples alone (32),
    /// average neighboring fades (64) or omit it below roughness .25 (128).
    #[cfg(feature = "monitors")]
    RawParts,
    /// C3HUNT: actual fade and surface roughness at the tank (1), floor (2) or wall tiles (3).
    #[cfg(feature = "monitors")]
    RrRoi,
    /// C3HUNT: the resident drawable dictionary to check for a night window comparison.
    #[cfg(feature = "monitors")]
    LodRooms,
    /// C3HUNT: retain the dispatch's own G-buffer across other views.
    #[cfg(feature = "monitors")]
    RrOwn,
}
use Name::*;
const NAMES: [(&str, Name); 46 + 7 * cfg!(feature = "monitors") as usize] = [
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
    ("farcutmoves", FarCutMoves),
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
    ("lamphistory", LampHistory),
    ("glow", Glow),
    ("lightlater", LightLater),
    ("lampsums", LampSums),
    ("soundring", SoundRing),
    ("soundfill", SoundFill),
    ("soundwake", SoundWake),
    ("dumpraised", DumpRaised),
    ("fsrgoeson", FsrGoesOn),
    ("heaplog", HeapLog),
    ("jumpcut", JumpCut),
    ("slabroom", SlabRoom),
    ("texroom", TexRoom),
    ("staleslots", StaleSlots),
    ("poolshare", PoolShare),
    ("poolown", PoolOwn),
    ("poolownto", PoolOwnTo),
    #[cfg(feature = "monitors")]
    ("gradient", Gradient),
    #[cfg(feature = "monitors")]
    ("exposuretrace", ExposureTrace),
    #[cfg(feature = "monitors")]
    ("resethold", ResetHold),
    #[cfg(feature = "monitors")]
    ("rawparts", RawParts),
    #[cfg(feature = "monitors")]
    ("rrroi", RrRoi),
    #[cfg(feature = "monitors")]
    ("lodrooms", LodRooms),
    #[cfg(feature = "monitors")]
    ("rrown", RrOwn),
];

/// No value: a number that is none, which no state can name.
const NONE: u32 = u32::MAX;
static VALUES: [AtomicU32; NAMES.len()] = [const { AtomicU32::new(NONE) }; NAMES.len()];
/// How many frames each name had a value in.
static FRAMES: [AtomicU64; NAMES.len()] = [const { AtomicU64::new(0) }; NAMES.len()];

/// What the trial has in force for `name` now; `None`: nothing, so the asker's own.
#[inline]
pub fn value(name: Name) -> Option<f32> {
    #[cfg(test)]
    if let Some((_, v)) = tests::HERE.get().filter(|h| h.0 == name) {
        return Some(v);
    }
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
pub(crate) mod tests {
    use super::*;

    thread_local! {
        /// Tests: what is in force on this thread alone (the trial's own values are every test's).
        pub(crate) static HERE: std::cell::Cell<Option<(Name, f32)>> = const { std::cell::Cell::new(None) };
    }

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
