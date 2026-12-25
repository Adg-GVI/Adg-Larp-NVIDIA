//! What Spotify plays, from Soloist's events: the song, its place, the options, the queue.

use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::json::Json;

/// Between us and the music.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Link {
    /// Nothing started yet.
    #[default]
    Waiting,
    /// The user has no key yet, or said no to Spotify.
    NoKey,
    /// Soloist comes from Spotify: percent of it here.
    Fetching(u8),
    Starting,
    /// Soloist runs and nobody is signed in: the user picks the device in their Spotify app once.
    Unpaired,
    Ready,
    /// It does not work: why.
    Failed(String),
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Status {
    #[default]
    Idle,
    Playing,
    Paused,
    Buffering,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Repeat {
    #[default]
    Off,
    Context,
    Track,
}

/// A song or an episode.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Track {
    pub uri: String,
    pub title: String,
    pub artist: String,
    pub album: String,
    /// The cover's address on Spotify's image server, if it is one we fetch from.
    pub cover: Option<String>,
    /// The same, smaller: for a row of a list.
    pub small: Option<String>,
    pub duration_ms: i64,
}

/// What Spotify did not do, as the app says it, and when.
#[derive(Clone, Debug, PartialEq)]
pub struct Trouble {
    pub head: &'static str,
    pub what: String,
    pub at: f64,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Player {
    pub link: Link,
    pub device: String,
    /// Our device is the one that plays, not the user's phone or another speaker.
    pub active: bool,
    pub status: Status,
    pub track: Option<Track>,
    /// The playlist, album or station it comes from: its name, and its address.
    pub context: String,
    pub context_uri: String,
    pub place_ms: f64,
    /// When `place_ms` was right, and how fast it moves since.
    pub place_at: f64,
    pub speed: f64,
    pub volume: i32,
    pub shuffle: bool,
    pub repeat: Repeat,
    pub next: Vec<Track>,
    /// What Soloist said last that it could not do, and when.
    pub trouble: Option<Trouble>,
    /// Counts songs: another number is another song. 0 before the first.
    pub song: u32,
}

/// Songs of the queue kept.
pub const QUEUE: usize = 30;

pub fn unix_ms() -> f64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0.0, |d| d.as_secs_f64() * 1000.0)
}

impl Track {
    fn read(entity: &Json) -> Option<Track> {
        let about = entity.get("decorations");
        let title = about.at("identity.name").str();
        let uri = entity.get("uri").str();
        if title.is_empty() && uri.is_empty() {
            return None;
        }
        let names = |list: &Json| {
            let names: Vec<&str> = list
                .items()
                .iter()
                .map(|c| c.at("entity.decorations.identity.name").str())
                .filter(|n| !n.is_empty())
                .collect();
            names.join(", ")
        };
        let album = about.at("parent.entity.decorations.identity.name").str().to_owned();
        let mut artist = names(about.get("creators"));
        if artist.is_empty() {
            // An episode has a show, no artists.
            artist.clone_from(&album);
        }
        Some(Track {
            uri: uri.to_owned(),
            title: title.to_owned(),
            artist,
            album,
            cover: cover(about.at("visual_identity.cover"), &["large", "xlarge", "default"]),
            small: cover(about.at("visual_identity.cover"), &["default", "small", "large"]),
            duration_ms: about.at("playback.duration_ms").num().unwrap_or(0.0) as i64,
        })
    }
}

/// The size of a cover's list that is named first in `sizes`, else any, on Spotify's image servers.
pub fn cover(list: &Json, sizes: &[&str]) -> Option<String> {
    list.items()
        .iter()
        .filter(|c| is_cover(c.get("url").str()))
        .min_by_key(|c| sizes.iter().position(|s| *s == c.get("size").str()).unwrap_or(sizes.len()))
        .map(|c| c.get("url").str().to_owned())
}

/// An address on one of Spotify's image servers, plain to its end; nothing else is fetched as a picture.
pub fn is_cover(url: &str) -> bool {
    let Some((host, path)) = url.strip_prefix("https://").and_then(|r| r.split_once('/')) else { return false };
    let spotifys = host.ends_with(".scdn.co") || host.ends_with(".spotifycdn.com");
    spotifys
        && host.bytes().all(|b| b.is_ascii_alphanumeric() || b".-".contains(&b))
        && (8..=400).contains(&path.len())
        && !path.contains("..")
        && path.bytes().all(|b| b.is_ascii_alphanumeric() || b"/_-.=%~".contains(&b))
}

impl Player {
    /// Takes one event in. Whether the queue is to be asked for (another song).
    pub fn take(&mut self, e: &Json) -> bool {
        let song = self.song;
        match e.get("type").str() {
            "auth_state" => {
                self.active = e.get("is_active").bool().unwrap_or(self.active);
                if !e.get("device_name").str().is_empty() {
                    e.get("device_name").str().clone_into(&mut self.device);
                }
                match e.get("logged_in").bool() {
                    Some(true) => self.link = Link::Ready,
                    Some(false) => {
                        *self = Player { link: Link::Unpaired, device: std::mem::take(&mut self.device), song, ..Player::default() };
                    }
                    None => {}
                }
            }
            "playback_state" => {
                self.active = e.get("is_active").bool().unwrap_or(self.active);
                self.set_status(e);
                self.set_track(e.get("item"));
                self.set_context(e);
                self.set_place(e.get("position"));
                self.set_options(e.get("options"));
                if let Some(v) = e.get("volume").num() {
                    self.volume = v as i32;
                }
            }
            "track_changed" => {
                self.set_track(e.get("item"));
                self.place_ms = 0.0;
                self.place_at = unix_ms();
                self.set_place(e.get("position"));
            }
            "playback_changed" => {
                // The place stands still or moves on from here.
                let now = unix_ms();
                self.place_ms = self.place(now) as f64;
                self.place_at = now;
                self.set_status(e);
                self.speed = f64::from(u8::from(self.status == Status::Playing));
            }
            "position_sync" => self.set_place(e.get("position")),
            "volume_changed" => {
                if let Some(v) = e.get("volume").num() {
                    self.volume = v as i32;
                }
            }
            "device_changed" => self.active = e.get("is_active").bool().unwrap_or(self.active),
            "context_changed" => self.set_context(e),
            "options_changed" => self.set_options(e.get("options")),
            "queue_changed" => {
                self.next = e.get("upcoming").items().iter().filter_map(|q| Track::read(q.get("item"))).take(QUEUE).collect();
            }
            _ => {}
        }
        self.song != song
    }

    fn set_status(&mut self, e: &Json) {
        self.status = match e.get("status").str() {
            "playing" => Status::Playing,
            "paused" => Status::Paused,
            "buffering" => Status::Buffering,
            "idle" => Status::Idle,
            _ => self.status,
        };
    }

    fn set_track(&mut self, item: &Json) {
        let Some(mut is) = Track::read(item) else { return };
        if let Some(was) = &self.track {
            if was.uri == is.uri {
                // A later event may leave out what an earlier one said.
                if is.cover.is_none() {
                    (is.cover, is.small) = (was.cover.clone(), was.small.clone());
                }
                if is.artist.is_empty() {
                    is.artist.clone_from(&was.artist);
                }
                if is.title.is_empty() {
                    is.title.clone_from(&was.title);
                }
            }
            if *was == is {
                return;
            }
        }
        self.track = Some(is);
        self.song += 1;
    }

    fn set_context(&mut self, e: &Json) {
        let context = e.get("context");
        if context != &Json::Null {
            let (uri, name) = (context.get("uri").str(), context.at("decorations.identity.name").str());
            // A later event may leave the name out.
            if !name.is_empty() || uri != self.context_uri {
                name.clone_into(&mut self.context);
            }
            uri.clone_into(&mut self.context_uri);
        }
    }

    fn set_place(&mut self, p: &Json) {
        if let Some(ms) = p.get("position_ms").num() {
            self.place_ms = ms;
            self.place_at = p.get("timestamp_ms").num().unwrap_or_else(unix_ms);
            self.speed = p.get("speed").num().unwrap_or(f64::from(u8::from(self.status == Status::Playing)));
        }
    }

    fn set_options(&mut self, o: &Json) {
        self.shuffle = o.get("shuffle").bool().unwrap_or(self.shuffle);
        self.repeat = match o.get("repeat").str() {
            "off" => Repeat::Off,
            "context" => Repeat::Context,
            "track" => Repeat::Track,
            _ => self.repeat,
        };
    }

    /// Where the song is at `now` ([`unix_ms`]), in ms.
    pub fn place(&self, now: f64) -> i64 {
        let on = if self.status == Status::Playing { ((now - self.place_at) * self.speed).max(0.0) } else { 0.0 };
        let most = self.track.as_ref().map_or(0, |t| t.duration_ms);
        let at = (self.place_ms + on).max(0.0) as i64;
        if most > 0 { at.min(most) } else { at }
    }

    /// Music comes out of our device, or is about to.
    pub fn playing(&self) -> bool {
        self.link == Link::Ready && self.active && matches!(self.status, Status::Playing | Status::Buffering)
    }

    /// Moves the shown place at once, before Soloist says so.
    pub fn seek_to(&mut self, ms: i64) {
        self.place_ms = ms as f64;
        self.place_at = unix_ms();
    }
}

static NOW: Mutex<Option<Player>> = Mutex::new(None);

fn lock() -> MutexGuard<'static, Option<Player>> {
    NOW.lock().unwrap_or_else(PoisonError::into_inner)
}

/// What is played now.
pub fn now() -> Player {
    lock().clone().unwrap_or_default()
}

/// Changes it.
pub fn with<R>(f: impl FnOnce(&mut Player) -> R) -> R {
    f(lock().get_or_insert_default())
}

#[cfg(test)]
mod tests {
    use super::*;

    const STATE: &str = r#"{"type":"playback_state","status":"playing","item":{"uri":"spotify:track:1","entity_type":"track",
        "decorations":{"identity":{"name":"My Song"},"visual_identity":{"cover":[
            {"url":"https://i.scdn.co/image/ab67616d00001e02aa","size":"default"},
            {"url":"https://i.scdn.co/image/ab67616d0000b273aa","size":"large"},
            {"url":"https://example.com/image/ab67616d0000b273aa","size":"large"}]},
        "parent":{"entity":{"decorations":{"identity":{"name":"The Album"}}}},
        "creators":[{"entity":{"decorations":{"identity":{"name":"One"}}}},{"entity":{"decorations":{"identity":{"name":"Two"}}}}],
        "playback":{"duration_ms":210000}}},
        "context":{"uri":"spotify:playlist:x","decorations":{"identity":{"name":"Top Hits"}}},
        "position":{"position_ms":45000,"timestamp_ms":1000000,"speed":1.0},"volume":65,"is_active":true,
        "options":{"shuffle":true,"repeat":"context"}}"#;

    #[test]
    fn a_snapshot_says_everything() {
        let mut p = Player::default();
        p.take(&Json::parse(r#"{"type":"auth_state","logged_in":true,"is_active":true,"device_name":"GTA VI"}"#).unwrap());
        assert_eq!((p.link.clone(), p.device.as_str()), (Link::Ready, "GTA VI"));
        assert!(p.take(&Json::parse(STATE).unwrap()), "a new song: its queue is asked for");
        let t = p.track.clone().unwrap();
        assert_eq!((t.title.as_str(), t.artist.as_str(), t.album.as_str()), ("My Song", "One, Two", "The Album"));
        assert_eq!(t.cover.as_deref(), Some("https://i.scdn.co/image/ab67616d0000b273aa"));
        assert_eq!(t.small.as_deref(), Some("https://i.scdn.co/image/ab67616d00001e02aa"));
        assert_eq!((p.volume, p.shuffle, p.repeat, p.context.as_str()), (65, true, Repeat::Context, "Top Hits"));
        assert_eq!(p.place(1_002_000.0), 47_000);
        assert_eq!(p.place(9_000_000.0), 210_000, "never past the end");
        assert!(p.playing());
        assert!(!p.take(&Json::parse(STATE).unwrap()), "the same song");
        assert_eq!(p.song, 1);
    }

    #[test]
    fn a_pause_holds_the_place() {
        let mut p = Player::default();
        p.take(&Json::parse(STATE).unwrap());
        p.place_at = unix_ms() - 2000.0;
        p.take(&Json::parse(r#"{"type":"playback_changed","status":"paused"}"#).unwrap());
        let at = p.place(unix_ms() + 60_000.0);
        assert!((46_900..47_500).contains(&at), "{at}");
        assert!(!p.playing());
    }

    #[test]
    fn signing_out_empties_it_and_keeps_the_name() {
        let mut p = Player::default();
        p.take(&Json::parse(STATE).unwrap());
        p.device = "GTA VI".into();
        p.take(&Json::parse(r#"{"type":"auth_state","logged_in":false,"is_active":false}"#).unwrap());
        assert_eq!((p.link, p.track, p.device.as_str(), p.song), (Link::Unpaired, None, "GTA VI", 1));
    }

    #[test]
    fn the_queue_is_read() {
        let mut p = Player::default();
        p.take(
            &Json::parse(
                r#"{"type":"queue_changed","previous":[],"upcoming":[{"uid":"a","source":"context","item":
                {"uri":"spotify:track:2","decorations":{"identity":{"name":"Next"}}}},{"uid":"b","item":{}}]}"#,
            )
            .unwrap(),
        );
        assert_eq!(p.next.iter().map(|t| t.title.as_str()).collect::<Vec<_>>(), ["Next"]);
    }

    #[test]
    fn only_the_image_server_is_a_cover() {
        assert!(is_cover("https://i.scdn.co/image/ab67616d0000b273aa") && is_cover("https://image-cdn-ak.spotifycdn.com/image/ab67706c0000da84"));
        for bad in ["https://evil-scdn.co/image/ab67616d0000b273aa", "https://a@b.scdn.co/image/ab67616d", "http://i.scdn.co/image/ab67616d0000b273aa", "https://i.scdn.co/image/../x1234567", "https://i.scdn.co/image/a?b=cccccccc"] {
            assert!(!is_cover(bad), "{bad}");
        }
    }
}
