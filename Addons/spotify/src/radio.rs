//! The station as the game plays it: whether the player's own radio is on it and how loud (`crate::station`), and what that
//! asks of the music: play when it is tuned in, pause when it is left. The station in another car is not the player's: it is
//! silent there.

use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::time::{Duration, Instant};

use crate::player::{Link, Player};
use crate::soloist::Ask;
use crate::title;

/// The station is left when the player's radio was not on it for this long: a change of car takes a moment. The scripts'
/// frames, which look at it, can be this far apart too.
const LEFT_MS: u64 = 1000;
/// After the music was asked to stop with the station it is silent at once, however long the player takes: up to this.
const STOPS_MS: u64 = 1500;

/// Whether the player's radio was on the station when last looked at, how loud (the bits of an `f32`), and when it last was
/// on it, in ms of [`clock`]; 0: never.
static TUNED: AtomicBool = AtomicBool::new(false);
static LOUD: AtomicU32 = AtomicU32::new(0);
static TUNED_AT: AtomicU64 = AtomicU64::new(0);
/// When the music was asked to stop with the station.
static STOPPED_AT: AtomicU64 = AtomicU64::new(0);

/// Milliseconds since the first call, plus one second.
pub fn clock() -> u64 {
    static START: OnceLock<Instant> = OnceLock::new();
    START.get_or_init(Instant::now).elapsed().as_millis() as u64 + 1000
}

/// The player's radio is on the station, this loud (1: as it was recorded), or not; every frame of the scripts.
pub fn tuned(level: Option<f32>) {
    if let Some(l) = level {
        LOUD.store(l.to_bits(), Ordering::Relaxed);
        TUNED_AT.store(clock(), Ordering::Relaxed);
    }
    TUNED.store(level.is_some(), Ordering::Relaxed);
}

fn since(at: &AtomicU64) -> u64 {
    match at.load(Ordering::Relaxed) {
        0 => u64::MAX,
        at => clock().saturating_sub(at),
    }
}

/// The player listens to the station. Paused, the game looks no more, and its radios are silent.
pub fn is_heard() -> bool {
    since(&TUNED_AT) < LEFT_MS && !title::paused()
}

/// How loud the game plays the station now; 0 when it does not.
pub fn level() -> f32 {
    if TUNED.load(Ordering::Relaxed) { f32::from_bits(LOUD.load(Ordering::Relaxed)) } else { 0.0 }
}

/// The music is about to stop, for the station was left.
pub fn stops() -> bool {
    since(&STOPPED_AT) < STOPS_MS
}

/// What the station asks of the music.
#[derive(Debug, Default)]
pub struct Radio {
    tuned: bool,
    /// The music began with the station: it stops with it. Music started on the phone plays on.
    began: bool,
    asked: Option<Instant>,
    tries: u32,
    /// When it was asked to stop: until it has, "playing" is the old news.
    stopped: Option<Instant>,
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
            STOPPED_AT.store(0, Ordering::Relaxed);
            let stopping = |at| now.duration_since(at) < Duration::from_millis(STOPS_MS);
            self.began = !p.playing() || self.stopped.is_some_and(stopping);
            self.tries = 0;
            if self.began {
                self.asked = Some(now);
                tracing::info!("spotify: the station is tuned in: play");
                return Some(Ask::Play);
            }
        } else if !heard && self.tuned {
            let stop = self.began && p.playing();
            *self = Radio { stopped: stop.then_some(now), ..Radio::default() };
            tracing::info!("spotify: the station is left{}", if stop { ": pause" } else { "" });
            if stop {
                STOPPED_AT.store(clock(), Ordering::Relaxed);
            }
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
    fn it_is_heard_while_the_players_radio_is_on_it_and_a_moment_after() {
        assert!(!is_heard() && level() == 0.0);
        tuned(Some(0.4));
        assert!(is_heard() && level() == 0.4);
        tuned(Some(0.0));
        assert!(is_heard() && level() == 0.0, "turned down it is still on");
        tuned(Some(0.4));
        tuned(None);
        assert!(is_heard() && level() == 0.0, "silent at once, and left only if it stays so");
        TUNED_AT.store(1, Ordering::Relaxed);
        while clock() < LEFT_MS + 1 {
            std::thread::sleep(Duration::from_millis(20));
        }
        assert!(!is_heard());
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
    fn back_on_it_before_the_pause_is_told_it_plays() {
        let (mut r, t) = (Radio::default(), Instant::now());
        let later = |ms| t + Duration::from_millis(ms);
        assert_eq!(r.when(true, &player(false), t), Some(Ask::Play));
        assert_eq!(r.when(false, &player(true), later(1000)), Some(Ask::Pause));
        assert_eq!(r.when(true, &player(true), later(1050)), Some(Ask::Play), "the pause is on its way");
        assert_eq!(r.when(false, &player(true), later(3000)), Some(Ask::Pause));
        assert_eq!(r.when(true, &player(true), later(9000)), None, "this long after it is played from the phone");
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
