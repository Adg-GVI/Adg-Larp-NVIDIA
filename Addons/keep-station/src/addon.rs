//! The switch, the one hook, and the thread that writes the choice down (docs/topics/keep-station.md).

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::PathBuf;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::thread::Thread;
use std::time::{Duration, Instant};

use larp_addon::{Addon, BUILD_1_0_2_1, Icon, Info, Title, Tone};
use larp_loader::chain;

use crate::file;
use crate::keep::{Choice, keep};
use crate::title::{self, Game};

static INFO: Info = Info {
    id: "keep-station",
    name: "Keep the radio station",
    line: "The station you picked plays in the next car too",
    about: "Every vehicle in the game has a radio of its own, on a station of chance. With this on, the station you picked last \
            plays in the next vehicle you drive too, also after a walk and when you play again another day. If you switched the \
            radio off, it stays off. A station that a mission has set stays.",
    icon: Icon::Music,
    on: true,
    env: Some("LARP_KEEP_STATION"),
    live: true,
    builds: &[BUILD_1_0_2_1],
};

/// For a test run, `1`: every second vehicle that would get the station is left as the game has it.
const ALTERNATE: &str = "LARP_KEEP_STATION_ALTERNATE";
/// How long a choice stands before it is written: the stations passed on the way to it are not.
const STANDS: Duration = Duration::from_secs(1);

/// The title's update of its radio manager, or the hook that stands in front of it.
static NEXT: AtomicUsize = AtomicUsize::new(0);
static GAME: OnceLock<Game> = OnceLock::new();
static ON: AtomicBool = AtomicBool::new(false);
/// The title has updated its radios: a switch thrown from now on is thrown while it runs.
static RAN: AtomicBool = AtomicBool::new(false);
static BROKE: AtomicBool = AtomicBool::new(false);
static WRITER: OnceLock<Thread> = OnceLock::new();

/// In place of the radio manager's update, on the thread that updates the title's audio, once a frame.
extern "system" fn update(manager: usize) {
    // SAFETY: stored by `attach` before the title could reach us: a function of this signature.
    let next: extern "system" fn(usize) = unsafe { std::mem::transmute(NEXT.load(Ordering::Acquire)) };
    next(manager);
    RAN.store(true, Ordering::Relaxed);
    if !ON.load(Ordering::Acquire) {
        return;
    }
    if catch_unwind(AssertUnwindSafe(|| look(manager))).is_err() {
        ON.store(false, Ordering::Release);
        BROKE.store(true, Ordering::Relaxed);
        tracing::error!("keep-station: stopped, its look at the radio failed: every vehicle has its own station again");
    }
}

fn look(manager: usize) {
    let Some(game) = GAME.get() else { return };
    let mut keep = keep();
    // (Looked at again with the lock held: whoever switched it off meanwhile had the lock before.)
    if ON.load(Ordering::Acquire) && keep.step(game, manager, Instant::now()) && let Some(writer) = WRITER.get() {
        writer.unpark();
    }
}

/// The thread's: writes the choice to `file` whenever it became another than `there`.
fn write_changes(file: PathBuf, mut there: Choice) {
    loop {
        std::thread::park();
        std::thread::sleep(STANDS);
        let choice = keep().choice().clone();
        if choice.same(&there) {
            continue;
        }
        match file::write(&file, &choice) {
            Ok(()) => {
                tracing::info!("keep-station: {} written down for the next session", choice.said());
                there = choice;
            }
            Err(e) => tracing::warn!("keep-station: {} not written down, the next session starts without it: {e}", choice.said()),
        }
    }
}

/// Every 5 s, while the title updates its radios and the switch is on.
fn line() {
    let line = if ON.load(Ordering::Acquire) { keep().line() } else { None };
    if let Some(line) = line {
        tracing::info!("{line}");
    }
}

pub struct KeepStation;

impl Addon for KeepStation {
    fn info(&self) -> &'static Info {
        &INFO
    }

    unsafe fn install(&self, title: &Title<'_>) -> Result<(), String> {
        for (what, (at, code)) in title::PLACES {
            // SAFETY: the title is mapped, by contract, and every place lies in its code.
            if !unsafe { chain::fits(title.base + at, code) } {
                return Err(format!("{what} (title+{at:#x}) is not the code this was made for"));
            }
        }
        let file = title.title_data.join(file::FILE);
        let choice = file::read(&std::fs::read_to_string(&file).unwrap_or_default());
        keep().load(choice.clone(), std::env::var(ALTERNATE).is_ok_and(|v| v.trim() == "1"));
        // SAFETY: mapped there, and the places have the code they are for.
        let _ = GAME.set(unsafe { Game::at(title.base) });
        let writer = std::thread::Builder::new().name(INFO.id.into()).spawn(move || write_changes(file, choice));
        let _ = WRITER.set(writer.map_err(|e| format!("no thread to write the choice down: {e}"))?.thread().clone());
        larp_gpu::threadset::each_step(line);
        let ours = update as *const () as usize;
        // SAFETY: the title is mapped and not running; `update` has the function's signature.
        unsafe { chain::attach(title.base + title::UPDATE.0, title::UPDATE.1, &[], ours, &NEXT, INFO.id) }.map_err(|e| e.to_string())
    }

    fn parts(&self) -> Option<String> {
        let keep = keep();
        Some(if keep.choice().made() { format!("picked last: {}", keep.choice().said()) } else { "no station picked yet".into() })
    }

    /// At once: off, the title is asked for nothing more, and the vehicle the player sits in stays as it is; on, that one is
    /// left as it is too, and the next one gets the station.
    fn set(&self, on: bool) {
        BROKE.store(false, Ordering::Relaxed);
        if ON.load(Ordering::Acquire) == on {
            return;
        }
        let ran = RAN.load(Ordering::Relaxed);
        {
            let mut keep = keep();
            if !on {
                keep.out();
            } else if ran {
                keep.adopt();
            }
            ON.store(on, Ordering::Release);
        }
        if ran {
            let what = if on { "on: the next vehicle gets the station" } else { "off: every vehicle has its own station again" };
            tracing::info!("keep-station: switched {what}");
        }
    }

    fn status(&self) -> Option<(String, Tone)> {
        if BROKE.load(Ordering::Relaxed) {
            return Some(("Stopped: it failed, the log says how".into(), Tone::Bad));
        }
        ON.load(Ordering::Acquire).then(|| keep().status())
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;
    use crate::made_up::{Block, World};

    #[test]
    fn it_is_on_until_the_player_says_otherwise() {
        let on = |settings: &str| larp_addon::look(&KeepStation, settings, Path::new(".")).0.on;
        assert_eq!((INFO.key().as_str(), INFO.live, INFO.on), ("addon_keep_station", true, true));
        assert!(on("") && !on("[addons]\naddon_keep_station = off\n") && on("[addons]\naddon_keep_station = default\n"));
    }

    extern "system" fn the_titles_own(_: usize) {}

    /// The switch as the menu throws it, on the hook itself. (The one test that uses the add-on's statics.)
    #[test]
    fn switched_off_it_stops_at_once() {
        let mut world = World::made();
        let frames = |world: &World| {
            for _ in 0..2 {
                world.next_frame();
                update(world.manager.at());
                world.radios_update();
            }
        };
        let says = || KeepStation.status().map(|s| s.0);
        NEXT.store(the_titles_own as *const () as usize, Ordering::Release);
        assert!(GAME.set(world.game).is_ok());

        // Off at the start, as `install` leaves it for a run with the switch off.
        let car = world.vehicle(0xA, 0);
        world.drive(Some(car));
        frames(&world);
        assert_eq!((says(), keep().line()), (None, None));
        KeepStation.set(true);
        assert_eq!(says().as_deref(), Some("No station picked yet"));
        world.pick(car, 1);
        frames(&world);
        frames(&world);
        assert_eq!(says().as_deref(), Some("Next car: Made-up one"));

        let next = |world: &mut World, id: u32| -> Block {
            let car = world.vehicle(id, 3);
            world.drive(Some(car));
            frames(world);
            car
        };
        let kept = next(&mut world, 0xB);
        assert_eq!(World::asked(World::radio(kept)), 1);
        // Off with the look back still to come: nothing is done or said from here on.
        KeepStation.set(false);
        let line = keep().line().unwrap();
        assert!(line.contains("unchecked 1,") && line.ends_with("check ok"), "{line}");
        let own = next(&mut world, 0xC);
        world.pick(own, 2);
        frames(&world);
        assert_eq!((says(), World::asked(World::radio(own)), keep().line()), (None, 0, None));
        // On again in that car: it stays, what was picked in it counts, and the next one gets it.
        KeepStation.set(true);
        frames(&world);
        assert_eq!((says().as_deref(), World::asked(World::radio(own))), (Some("Next car: Made-up two"), 0));
        let kept = next(&mut world, 0xD);
        assert_eq!((World::asked(World::radio(kept)), world.plays(World::radio(kept)).0), (1, crate::made_up::named(2)));
    }

    /// Another build, or code that something else changed: nothing is hooked, and the place is named.
    #[test]
    fn other_code_is_refused_by_name() {
        let far = title::PLACES.iter().map(|(_, (at, code))| at + code.len()).max().unwrap();
        let mut image = vec![0u8; far];
        for (_, (at, code)) in title::PLACES {
            image[at..at + code.len()].copy_from_slice(code);
        }
        for (what, (at, code)) in title::PLACES {
            image[at + code.len() - 1] ^= 1;
            let here = Path::new(".");
            let title = Title { hash: "", base: image.as_ptr() as usize, len: far, folder: here, data: here, title_data: here, cache: here };
            // SAFETY: every place lies in the made-up image, and one of them is refused before anything is hooked.
            let refused = unsafe { KeepStation.install(&title) }.unwrap_err();
            assert!(refused.starts_with(what), "{refused}");
            image[at + code.len() - 1] ^= 1;
        }
    }
}
