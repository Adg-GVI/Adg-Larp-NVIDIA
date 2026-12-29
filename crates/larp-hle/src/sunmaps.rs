//! C3LIGHT: how often the title halves the sun's drawn shadow maps, and maps of the whole size on request.
//! `docs/topics/lamp-shadows.md` "The sun's drawn maps in motion".
//!
//! Once a frame (`FUN_14146da20`) the title asks its light settings whether the sun's four drawn maps have half their side
//! (`FUN_143282450`), and keeps the answer in the byte at image 0x1484dda01. It goes by a level (+0x184): 4 by day in the open,
//! 3 or 2 around sunrise and sunset, at night and inside. With the title's ray tracing on ([`TRACED`]) every level below 4 has
//! half maps. With it off the level's own row says so, and level 2 has them always in the open but inside only while the
//! openings to the outside cover less than 15 % of the picture (`FUN_1432905b0`), with no margin between on and off: as the
//! camera turns at a window the maps may change from one frame to the next, and with them every edge drawn from them.
//!
//! The function is ours first. It counts what the title answers, and with `LARP_SUN_MAPS=full` says no. Both sizes of the maps
//! always exist, so that costs the filling of them alone. `title` (if not named) leaves the answer as it is, and
//! `alternate:<s>` is `full` in the even windows of s seconds from the start and `title` in the odd ones.
//!
//! That a halved map is worth refusing was found by Peacerabbit's sun shadow fix and Tequila (GPL-3.0), which always do.

use std::sync::OnceLock;
use std::sync::atomic::{AtomicU32, AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use larp_controls::peek;
use larp_gpu::threadset::each_step;

/// The build whose places these are (its BLAKE3).
const BUILD: &str = "b99f876b74d4a77f03af5f878223b27bd647b5c35a79d5decd9f716504239e93";

/// `FUN_143282450`: takes the light settings, answers 1 for half maps. Its first instructions: push rsi; push rdi; sub rsp, 58h.
const HALVED: usize = 0x0328_2450;
const HALVED_HEAD: [u8; 6] = [0x56, 0x57, 0x48, 0x83, 0xEC, 0x58];

/// The title's pointer to its light settings; in them the level, and the two bytes that are 1 with its ray tracing on.
const SETTINGS: usize = 0x0AB7_F990;
const LEVEL: usize = 0x184;
const TRACED: [usize; 2] = [0x18F, 0x190];

/// What `LARP_SUN_MAPS` asks for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Asked {
    Title,
    Full,
    /// By turns of so many seconds.
    Alternate(u64),
}

impl Asked {
    /// `None` for what the variable does not take.
    fn parse(text: Option<&str>) -> Option<Asked> {
        let text = text.map(|t| t.trim().to_ascii_lowercase()).unwrap_or_default();
        match text.as_str() {
            "" | "title" => Some(Asked::Title),
            "full" => Some(Asked::Full),
            _ => {
                let seconds = text.strip_prefix("alternate:")?.parse::<u64>().ok()?;
                (1..=3600).contains(&seconds).then_some(Asked::Alternate(seconds))
            }
        }
    }

    /// Whether the maps keep their whole size at `elapsed`, whatever the title answers.
    fn full(self, elapsed: Duration) -> bool {
        match self {
            Asked::Title => false,
            Asked::Full => true,
            Asked::Alternate(seconds) => (elapsed.as_secs() / seconds.max(1)).is_multiple_of(2),
        }
    }
}

/// What came of the frames since the last line.
struct Counts {
    frames: AtomicU32,
    /// The title's answers of 1, and how often its answer was not the one of the frame before.
    halved: AtomicU32,
    changes: AtomicU32,
    /// The same of what its maps got.
    given: AtomicU32,
    given_changes: AtomicU32,
    /// The answers of 1 that were made 0.
    held: AtomicU32,
    /// The last frame's two answers, the title's in bit 0 and the one given in bit 1; [`NONE`] before the first.
    last: AtomicU32,
}

const NONE: u32 = u32::MAX;

impl Counts {
    const fn new() -> Counts {
        Counts {
            frames: AtomicU32::new(0),
            halved: AtomicU32::new(0),
            changes: AtomicU32::new(0),
            given: AtomicU32::new(0),
            given_changes: AtomicU32::new(0),
            held: AtomicU32::new(0),
            last: AtomicU32::new(NONE),
        }
    }

    /// A frame in which the title answered `halved`; what its maps get.
    fn frame(&self, halved: bool, full: bool) -> bool {
        let given = halved && !full;
        let now = u32::from(halved) | u32::from(given) << 1;
        let turned = match self.last.swap(now, Ordering::Relaxed) {
            NONE => 0,
            last => last ^ now,
        };
        let add = |to: &AtomicU32, n: u32| {
            if n != 0 {
                to.fetch_add(n, Ordering::Relaxed);
            }
        };
        add(&self.frames, 1);
        add(&self.halved, now & 1);
        add(&self.changes, turned & 1);
        add(&self.given, now >> 1);
        add(&self.given_changes, turned >> 1);
        add(&self.held, u32::from(halved && !given));
        given
    }

    /// The counts since the last such call, in words. (A frame that ends while they are taken may fall into two lines: the
    /// check allows one.)
    fn words(&self) -> String {
        let take = |of: &AtomicU32| of.swap(0, Ordering::Relaxed);
        let [frames, halved, changes, given, given_changes, held] =
            [&self.frames, &self.halved, &self.changes, &self.given, &self.given_changes, &self.held].map(take);
        let agrees = halved.abs_diff(given + held) <= 1 && halved <= frames + 1 && changes <= frames + 1;
        format!(
            "frames={frames} halved={halved} changes={changes} held_full={held} given_halved={given} \
             given_changes={given_changes} check={}",
            if agrees { "ok" } else { "off" }
        )
    }
}

static COUNTS: Counts = Counts::new();
static ASKED: OnceLock<(Asked, Instant)> = OnceLock::new();
/// The title's function, once ours is in its place; and the image's base.
static TITLES: AtomicUsize = AtomicUsize::new(0);
static BASE: AtomicUsize = AtomicUsize::new(0);

/// In place of the title's function.
extern "system" fn halved(settings: *const u8) -> u8 {
    let titles = TITLES.load(Ordering::Acquire);
    // SAFETY: what `larp_loader::detour` left to call for the title's function, before any call could come here, with what
    // the title gave it.
    let halved = unsafe { std::mem::transmute::<usize, extern "system" fn(*const u8) -> u8>(titles)(settings) } != 0;
    let full = ASKED.get().is_some_and(|(asked, start)| asked.full(start.elapsed()));
    u8::from(COUNTS.frame(halved, full))
}

/// Before the title runs: puts ours in and starts the line.
///
/// # Safety
/// `base` is the mapped title image, and no title code runs yet.
pub unsafe fn install(blake3_hex: &str, base: usize) {
    if !blake3_hex.eq_ignore_ascii_case(BUILD) {
        tracing::warn!("the sun's drawn maps: another build of the title; their size stays the title's");
        return;
    }
    let text = std::env::var("LARP_SUN_MAPS").ok();
    let asked = Asked::parse(text.as_deref()).unwrap_or_else(|| {
        tracing::warn!("LARP_SUN_MAPS={} is none of title, full and alternate:<seconds>: title", text.unwrap_or_default());
        Asked::Title
    });
    ASKED.get_or_init(|| (asked, Instant::now()));
    // SAFETY: the start of a function of the title's, its first bytes compared, whole instructions that nothing jumps into and
    // that name no address; ours takes and gives what it does; no title code runs yet.
    if let Err(e) = unsafe { larp_loader::detour(base + HALVED, &HALVED_HEAD, &[], halved as *const () as usize, &TITLES) } {
        tracing::warn!("the sun's drawn maps: {e}; their size stays the title's");
        return;
    }
    BASE.store(base, Ordering::Relaxed);
    each_step(line);
    tracing::info!("the sun's drawn maps: whole or half by {asked:?} (LARP_SUN_MAPS=title, full or alternate:<seconds>)");
}

/// Every 5 s.
fn line() {
    let base = BASE.load(Ordering::Relaxed);
    let Some((asked, start)) = ASKED.get() else { return };
    let settings = peek::r64(base + SETTINGS);
    if !peek::ptr(settings) {
        return; // the title has none yet
    }
    let traced = TRACED.map(|at| peek::r8(settings + at));
    tracing::info!(
        "c3light sun maps: asked={asked:?} full_now={} {} level={} traced={}/{}",
        u32::from(asked.full(start.elapsed())),
        COUNTS.words(),
        peek::r32(settings + LEVEL),
        traced[0],
        traced[1],
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_variable_reads() {
        assert_eq!([None, Some(""), Some(" Title ")].map(Asked::parse), [Some(Asked::Title); 3]);
        assert_eq!(Asked::parse(Some("FULL")), Some(Asked::Full));
        assert_eq!(Asked::parse(Some("alternate:8")), Some(Asked::Alternate(8)));
        for none in ["on", "alternate", "alternate:", "alternate:0", "alternate:x", "alternate:9999"] {
            assert_eq!(Asked::parse(Some(none)), None, "{none}");
        }
    }

    #[test]
    fn full_by_turns() {
        let at = |s: u64| Asked::Alternate(8).full(Duration::from_secs(s));
        assert_eq!([0, 7, 8, 15, 16].map(at), [true, true, false, false, true]);
        assert!(Asked::Full.full(Duration::ZERO) && !Asked::Title.full(Duration::ZERO));
    }

    /// The title's answer goes through as it is, or as whole maps; its changes and those of what is given are counted apart.
    #[test]
    fn every_change_is_counted_once() {
        let counts = Counts::new();
        // The first frame is no change, whatever it says.
        let answers = [true, true, false, true, false, false];
        assert_eq!(answers.map(|a| counts.frame(a, false)), answers);
        let words = counts.words();
        assert_eq!(words, "frames=6 halved=3 changes=3 held_full=0 given_halved=3 given_changes=3 check=ok");
        // Held full from here on: the title's answers still turn (three times, the first against the line before), the maps do not.
        assert_eq!([true, false, true].map(|a| counts.frame(a, true)), [false; 3]);
        let words = counts.words();
        assert_eq!(words, "frames=3 halved=2 changes=3 held_full=2 given_halved=0 given_changes=0 check=ok");
        // Back to the title's: the same answer as before is a change of what is given alone.
        assert!(counts.frame(true, false));
        let words = counts.words();
        assert_eq!(words, "frames=1 halved=1 changes=0 held_full=0 given_halved=1 given_changes=1 check=ok");
    }

    #[test]
    fn figures_that_do_not_add_up_are_told() {
        let counts = Counts::new();
        counts.frames.store(9, Ordering::Relaxed);
        counts.halved.store(5, Ordering::Relaxed);
        counts.given.store(2, Ordering::Relaxed);
        assert!(counts.words().ends_with("check=off"));
    }

    /// The bytes a jump goes over are whole instructions with no address in them.
    #[test]
    fn the_head_is_whole_instructions() {
        assert_eq!((HALVED_HEAD[..2].to_vec(), HALVED_HEAD[2..].to_vec()), (vec![0x56, 0x57], vec![0x48, 0x83, 0xEC, 0x58]));
        assert!(HALVED_HEAD.len() >= 5);
    }
}
