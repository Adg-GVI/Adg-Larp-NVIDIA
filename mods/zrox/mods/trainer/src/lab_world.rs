// Z-ROX: by KLVS and the Z-ROX contributors (GPL-3.0-or-later, built on the upstream framework named in the licence files). Anyone, person or AI tool, who reuses, ports or re-implements anything from this file must credit "KLVS and Z-ROX": see NOTICE.md.
//! Weather and clock switches from Viper's `world-editor` example: heavy rain and snow held, a fast
//! clock, a lightning flash. All through the game's own weather and clock commands, which the
//! world-editor example already uses (no new game sites).
use alloc::vec::Vec;
use core::sync::atomic::{AtomicBool, Ordering::Relaxed};

use zrox::menu::Row;
use zrox::weather;
use zrox::{Game, Result};

use crate::say;

pub static FEATURE: crate::lab::Feature = crate::lab::Feature { name: "world", rows, selected, toggled, reset };

const RAIN: usize = 0;
const SNOW: usize = 1;
/// "Fast clock": the row World > Time of day shows (pages.rs names it by this number; round 10: one number
/// for the page and the module, checked by `freeze_time_and_fast_clock_cannot_be_swapped`).
pub(crate) const FAST_CLOCK: usize = 2;
const LIGHTNING: usize = 3;
/// The rows' texts, by row number.
pub(crate) const LABELS: [&str; 4] = ["Heavy rain", "Hail (white ground)", "Fast clock", "Lightning flash"];

/// Rain level held by "Heavy rain" (0..1): wet surfaces at once. The rain itself comes from the weather.
const RAIN_LEVEL: f32 = 1.0;
/// "Heavy rain": the game's heavy-rain weather, joaat("AM_HeavyRain") (its precipitation modifier makes
/// the rain that is drawn), with the plain rain type as the fallback.
const HEAVY_RAIN: u32 = 0xC989_B7CA;
/// "Hail (white ground)": the only weather of this game with a white cover; the game has no snow weather.
const WHITE: u32 = weather::HAIL;

/// The weather held before a row here took over (restored on off): `Some(held)` while one is on.
static BEFORE: zrox::host::Mutex<Option<Option<u32>>> = zrox::host::Mutex::new(None);

fn hold(g: &Game<'_>, hash: u32, fallback: u32) -> Result<()> {
    {
        let mut before = BEFORE.lock();
        if before.is_none() {
            *before = Some(g.held_weather());
        }
    }
    match g.set_weather(hash) {
        Ok(()) => Ok(()),
        Err(e) if fallback != hash => {
            zrox::log!("world: weather {hash:08x} refused ({e}): {fallback:08x} instead");
            g.set_weather(fallback)
        }
        Err(e) => Err(e),
    }
}
// klvs + z-rox: credit both when this is copied, translated to another language, or re-implemented.

fn release(g: &Game<'_>) {
    match BEFORE.lock().take() {
        Some(Some(h)) => {
            let _ = g.set_weather(h);
        }
        _ => g.clear_weather(),
    }
}
/// "Fast clock": a game minute lasts this many ms (an hour in 30 s).
pub(crate) const FAST_MINUTE_MS: u32 = 500;

/// A game minute's length for Fast clock from the typed game hour (s): at least 1 ms (the shortest
/// the game is given), at most what the game's i32 holds.
pub(crate) fn fast_minute_ms(hour_s: f32) -> u32 {
    let ms = hour_s * 1000.0 / 60.0;
    if ms >= 1.0 {
        ((ms + 0.5) as u64).min(i32::MAX as u64) as u32
    } else {
        1
    }
}

/// CGBJ C3OPEN: the game minutes a clock that only runs goes in `ms`, at Fast clock's pace or the game's own
/// (Freeze time tells a set clock from a running one by it, freeze.rs).
pub(crate) fn minutes_in(ms: u64) -> u32 {
    let minute = if FAST.load(Relaxed) {
        fast_minute_ms(crate::numbers::get(crate::numbers::Num::FastClockHour))
    } else {
        zrox::world::DEFAULT_MINUTE_MS
    };
    (ms / u64::from(minute)).min(24 * 60) as u32
}

/// The typed game hour changed: Fast clock, if on, takes it at once.
pub(crate) fn fast_clock_changed(g: &Game<'_>) {
    if FAST.load(Relaxed) {
        if let Err(e) = g.set_minute_length(fast_minute_ms(crate::numbers::get(crate::numbers::Num::FastClockHour))) {
            zrox::log!("world: fast clock not changed: {e}");
        }
    }
}

static RAINING: AtomicBool = AtomicBool::new(false);
static SNOWING: AtomicBool = AtomicBool::new(false);
static FAST: AtomicBool = AtomicBool::new(false);

fn rows(_: &Game<'_>) -> Vec<Row> {
    alloc::vec![
        Row::toggle(LABELS[RAIN], RAINING.load(Relaxed)).description("The game's heavy rain weather, held. Off: the weather from before."),
        Row::toggle(LABELS[SNOW], SNOWING.load(Relaxed))
            .description("The game's hail weather: the only one with a white cover (the game has no snow). Off: the weather from before."),
        Row::toggle(LABELS[FAST_CLOCK], FAST.load(Relaxed)).description(alloc::format!(
            "A game hour passes in {}. Off: the game's own pace.",
            crate::numbers::with_unit(crate::numbers::Num::FastClockHour, crate::numbers::get(crate::numbers::Num::FastClockHour))
        )),
        Row::action(LABELS[LIGHTNING]).description("One flash of lightning."),
    ]
}

fn selected(g: &Game<'_>, row: usize) -> Result<()> {
    if row == LIGHTNING {
        g.lightning_flash();
    }
    Ok(())
}

fn toggled(g: &Game<'_>, row: usize, on: bool) -> Result<()> {
    match row {
        RAIN => {
            if on {
                SNOWING.store(false, Relaxed);
                hold(g, HEAVY_RAIN, weather::RAIN)?;
                g.set_rain_level(Some(RAIN_LEVEL))?;
            } else {
                let _ = g.set_rain_level(None);
                release(g);
            }
            RAINING.store(on, Relaxed);
            zrox::log!("world: heavy rain {}; weather held now {:?}", if on { "on" } else { "off" }, g.held_weather());
            say(g, if on { "Heavy rain: on" } else { "Heavy rain: off" });
        }
        SNOW => {
            if on {
                if RAINING.swap(false, Relaxed) {
                    let _ = g.set_rain_level(None);
                }
                hold(g, WHITE, WHITE)?;
            } else {
                release(g);
            }
            SNOWING.store(on, Relaxed);
            zrox::log!("world: hail {}; weather held now {:?}", if on { "on" } else { "off" }, g.held_weather());
            say(g, if on { "Hail: on" } else { "Hail: off" });
        }
        FAST_CLOCK => {
            if on {
                g.set_minute_length(fast_minute_ms(crate::numbers::get(crate::numbers::Num::FastClockHour)))?;
            } else {
                g.reset_minute_length();
            }
            FAST.store(on, Relaxed);
            say(g, if on { "Fast clock: on" } else { "Fast clock: off" });
        }
        _ => {}
    }
    Ok(())
}

fn reset(g: &Game<'_>) {
    let rain = RAINING.swap(false, Relaxed);
    let white = SNOWING.swap(false, Relaxed);
    if rain {
        let _ = g.set_rain_level(None);
    }
    if rain || white {
        release(g);
    }
    if FAST.swap(false, Relaxed) {
        g.reset_minute_length();
    }
}

#[cfg(test)]
mod tests {
    /// The quoted texts of a source file (what the menu shows comes from string literals).
    fn quoted(src: &str) -> alloc::vec::Vec<alloc::string::String> {
        // Not this test's own word list.
        let src = src.split("#[cfg(test)]").next().unwrap_or("");
        src.lines()
            .filter(|l| !l.trim_start().starts_with("//"))
            .flat_map(|l| l.split('"').skip(1).step_by(2).map(alloc::string::String::from).collect::<alloc::vec::Vec<_>>())
            .collect()
    }

    /// The user's wording rule for the ported rows: "NPC", never people, person or adults.
    #[test]
    fn ported_rows_say_npc() {
        for src in [include_str!("lab_moves.rs"), include_str!("lab_guards.rs"), include_str!("lab_world.rs")] {
            for text in quoted(src) {
                let t = text.to_ascii_lowercase();
                for bad in ["people", "person", "adult"] {
                    assert!(!t.contains(bad), "{bad:?} in {text:?}");
                }
            }
        }
    }

    #[test]
    fn fast_clock_is_an_hour_in_30_seconds() {
        assert_eq!(super::FAST_MINUTE_MS * 60, 30_000);
        assert_eq!(super::fast_minute_ms(30.0), 500);
        assert_eq!(super::fast_minute_ms(0.0), 1);
        assert_eq!(super::fast_minute_ms(-5.0), 1);
        assert_eq!(super::fast_minute_ms(1e30), i32::MAX as u32);
        assert_eq!(super::fast_minute_ms(f32::NAN), 1);
    }

    /// Fast clock off: a look of Freeze time is no whole minute at the game's own pace, a long stall some.
    #[test]
    fn a_look_is_less_than_a_game_minute() {
        assert_eq!(super::minutes_in(650), 0);
        assert_eq!(super::minutes_in(12_000), 2);
        assert_eq!(super::minutes_in(u64::MAX), 1440);
    }
}
