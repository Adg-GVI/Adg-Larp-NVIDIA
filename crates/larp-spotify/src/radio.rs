//! The station as the game plays it: whether the player's own radio is on it, whether it is heard
//! and how loud (`crate::title`), and what that asks of the music: play when it is tuned in, pause
//! when it is left. The station in another car is not the player's: the game's own sound plays there.

use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::time::{Duration, Instant};

use crate::player::{Link, Player};
use crate::soloist::Ask;

/// The station is left when its sound has made nothing for this long (its blocks are 5.3 ms).
const LEFT_MS: u64 = 600;
/// The scripts' frames, which look at the player's radio, can be this far apart.
const LOOK_MS: u64 = 1000;
/// The station's own sound stays out this long after the radio left it: its last blocks and fade.
const AFTER_MS: u64 = 1500;
/// A gap in its loudness shorter than this is the mixer's rhythm, not silence.
const GAP_MS: u64 = 120;

/// When the last block came and the last loudness was seen, in ms of [`clock`]; 0: never.
static HEARD: AtomicU64 = AtomicU64::new(0);
static SEEN: AtomicU64 = AtomicU64::new(0);
/// The loudest of the station's voices since the last look (the bits of an `f32`, never below 0:
/// these order as the numbers do).
static LOUD: AtomicU32 = AtomicU32::new(0);
/// The loudness last looked at.
static LAST: AtomicU32 = AtomicU32::new(0);

/// Whether the player's radio was on the station when last looked at, and when it last was.
static TUNED: AtomicBool = AtomicBool::new(false);
static TUNED_AT: AtomicU64 = AtomicU64::new(0);

/// Milliseconds since the first call, plus one second.
pub fn clock() -> u64 {
    static START: OnceLock<Instant> = OnceLock::new();
    START.get_or_init(Instant::now).elapsed().as_millis() as u64 + 1000
}

/// The player's radio is on the station, or not; every frame of the scripts.
pub fn set_tuned(on: bool) {
    if on {
        TUNED_AT.store(clock(), Ordering::Relaxed);
    }
    TUNED.store(on, Ordering::Relaxed);
}

/// Whether the station's sound is the player's radio, so that the music stands in for it. Paused,
/// the game looks no more: what it was last holds.
pub fn is_players() -> bool {
    TUNED.load(Ordering::Relaxed) || since(&TUNED_AT) < AFTER_MS
}

fn since(at: &AtomicU64) -> u64 {
    match at.load(Ordering::Relaxed) {
        0 => u64::MAX,
        at => clock().saturating_sub(at),
    }
}

/// The station's player made a block of sound.
pub fn heard() {
    HEARD.store(clock(), Ordering::Relaxed);
}

/// One of the station's voices is mixed this loud (1: as it was recorded).
pub fn loudness(level: f32) {
    if level.is_finite() && level >= 0.0 {
        LOUD.fetch_max(level.min(4.0).to_bits(), Ordering::Relaxed);
        SEEN.store(clock(), Ordering::Relaxed);
    }
}

pub fn is_heard() -> bool {
    since(&HEARD) < LEFT_MS && since(&TUNED_AT) < LOOK_MS
}

/// How loud the game plays the station now; 0 when it does not.
pub fn level() -> f32 {
    let new = LOUD.swap(0, Ordering::Relaxed);
    if new != 0 {
        LAST.store(new, Ordering::Relaxed);
    } else if clock() - SEEN.load(Ordering::Relaxed) > GAP_MS {
        LAST.store(0, Ordering::Relaxed);
    }
    f32::from_bits(LAST.load(Ordering::Relaxed))
}

/// What the station asks of the music.
#[derive(Debug, Default)]
pub struct Radio {
    tuned: bool,
    /// The music began with the station: it stops with it. Music started on the phone plays on.
    began: bool,
    asked: Option<Instant>,
    tries: u32,
}

impl Radio {
    pub fn step(&mut self, p: &Player, now: Instant) -> Option<Ask> {
        self.when(is_heard(), p, now)
    }

    fn when(&mut self, heard: bool, p: &Player, now: Instant) -> Option<Ask> {
        if p.link != Link::Ready {
            *self = Radio::default();
            return None;
        }
        if heard && !self.tuned {
            self.tuned = true;
            self.began = !p.playing();
            self.tries = 0;
            if self.began {
                self.asked = Some(now);
                tracing::info!("spotify: the station is tuned in: play");
                return Some(Ask::Play);
            }
        } else if !heard && self.tuned {
            let stop = self.began && p.playing();
            *self = Radio::default();
            tracing::info!("spotify: the station is left{}", if stop { ": pause" } else { "" });
            return stop.then_some(Ask::Pause);
        }
        if p.playing() {
            // From here a pause is the user's own.
            self.asked = None;
        } else if let Some(at) = self.asked
            && now.duration_since(at) > Duration::from_secs(3)
        {
            // Taking over from another device can lose the first one.
            self.tries += 1;
            self.asked = (self.tries < 3).then_some(now);
            return Some(Ask::Play);
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::player::Status;

    fn player(playing: bool) -> Player {
        Player {
            link: Link::Ready,
            active: playing,
            status: if playing { Status::Playing } else { Status::Paused },
            ..Player::default()
        }
    }

    #[test]
    fn the_station_in_another_car_is_not_the_players() {
        heard();
        assert!(!is_heard() && !is_players(), "its sound alone is not enough");
        set_tuned(true);
        heard();
        assert!(is_heard() && is_players());
        set_tuned(false);
        assert!(is_players(), "its last blocks are kept out");
        TUNED_AT.store(1, Ordering::Relaxed);
        while clock() < AFTER_MS + 1 {
            std::thread::sleep(Duration::from_millis(20));
        }
        assert!(!is_heard() && !is_players());
    }

    #[test]
    fn plays_when_tuned_in_and_pauses_when_left() {
        let (mut r, t) = (Radio::default(), Instant::now());
        assert_eq!(r.when(false, &player(false), t), None);
        assert_eq!(r.when(true, &player(false), t), Some(Ask::Play));
        assert_eq!(r.when(true, &player(true), t), None);
        assert_eq!(r.when(false, &player(true), t), Some(Ask::Pause));
        assert_eq!(r.when(false, &player(false), t), None);
    }

    #[test]
    fn music_from_the_phone_plays_on_after_the_station() {
        let (mut r, t) = (Radio::default(), Instant::now());
        assert_eq!(r.when(true, &player(true), t), None);
        assert_eq!(r.when(false, &player(true), t), None);
    }

    #[test]
    fn a_pause_on_the_phone_stays_and_a_lost_play_is_asked_again() {
        let (mut r, t) = (Radio::default(), Instant::now());
        let later = |s| t + Duration::from_secs(s);
        assert_eq!(r.when(true, &player(false), t), Some(Ask::Play));
        assert_eq!(r.when(true, &player(false), later(1)), None);
        assert_eq!(r.when(true, &player(false), later(4)), Some(Ask::Play));
        assert_eq!(r.when(true, &player(true), later(5)), None);
        assert_eq!(r.when(true, &player(false), later(60)), None, "the user paused it");
    }

    #[test]
    fn nothing_is_asked_before_the_user_is_signed_in() {
        let mut r = Radio::default();
        assert_eq!(r.when(true, &Player::default(), Instant::now()), None);
        assert_eq!(r.when(true, &player(false), Instant::now()), Some(Ask::Play), "it then starts by itself");
    }
}
