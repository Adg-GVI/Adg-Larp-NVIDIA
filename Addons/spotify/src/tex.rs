//! Pictures of ours as the game's own textures: its loader takes an image file in memory, makes a
//! texture dictionary of it and says when it is ready (the calls Z-ROX uses, `Addons/zrox/game`
//! `zrox-rt` `engine.rs`). Everything here runs on a thread of the title's that calls natives.

use std::sync::LazyLock;

use crate::radio::clock;
use crate::title::{addr, peek};

/// The game's texture loader, its string and name hash functions, and its store of dictionaries.
const MANAGER: usize = 0x78D_5450;
const REQUEST: usize = 0x274_DD60;
const RELEASE: usize = 0x274_D7F0;
const STRING_ASSIGN: usize = 0x1B_D1F0;
const STRING_FREE: usize = 0x3C_9020;
const NAME64: usize = 0x4F6_6800;
const STORE: usize = 0xAB4_2E88;

const READY: u32 = 9;
const FAILED: [u32; 2] = [6, 7];

/// A texture of ours that the game has.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Texture {
    /// Its dictionary's key and its own name's hash.
    pub key: u64,
    pub hash: u32,
}

struct Asked {
    id: i32,
    key: u64,
    since: u64,
    /// Read by the loader until the request is let go.
    _file: Vec<u8>,
}

/// One picture that changes: the texture shown, the one being made, and those on their way out.
pub struct Picture {
    name: &'static str,
    /// How long a replaced texture stays: frames on their way, and the UI's images, still use it.
    linger: u64,
    number: u32,
    shown: Option<(Texture, Asked)>,
    made: Option<Asked>,
    old: Vec<Old>,
    pub failed: u32,
}

/// A texture on its way out: the game lets it go once both have passed.
struct Old {
    asked: Asked,
    until: u64,
    /// The game draws a frame's list while the scripts make the next one's, and a list holds the texture itself: one let
    /// go within a long frame would be gone under the drawing.
    frame: u32,
}

/// How many frames of the game's a replaced texture stays at the least.
const FRAMES: u32 = 4;

impl Old {
    fn new(asked: Asked, until: u64, frame: u32) -> Old {
        Old { asked, until, frame: frame.wrapping_add(FRAMES) }
    }

    fn is_due(&self, now: u64, frame: u32) -> bool {
        now >= self.until && frame.wrapping_sub(self.frame) as i32 >= 0
    }
}

impl Picture {
    pub const fn new(name: &'static str, linger: u64) -> Picture {
        Picture { name, linger, number: 0, shown: None, made: None, old: Vec::new(), failed: 0 }
    }

    pub fn texture(&self) -> Option<Texture> {
        self.shown.as_ref().map(|s| s.0)
    }

    /// Whether the next picture can be given now.
    pub fn takes(&self) -> bool {
        self.made.is_none() && self.old.len() < 4
    }

    /// Gives the game an image file (DDS) to make the next texture of.
    pub fn give(&mut self, file: Vec<u8>) -> bool {
        let Some(manager) = peek::<usize>(addr(MANAGER)).filter(|&m| m != 0) else { return false };
        self.number = self.number % 9999 + 1;
        let name = format!("{}{:04}\0", self.name, self.number);
        let len = name.len() - 1;
        let mut request = [0u64; 8];
        let mut id = -1i32;
        // SAFETY: the title's functions with its own signatures and a request of its 64 bytes laid
        // out as the title's callers do; `file` lives until the request is released.
        let taken = unsafe {
            let hash: extern "C" fn(u32, *const u8) -> u64 = std::mem::transmute(addr(NAME64));
            let assign: extern "C" fn(*mut u64, *const u8, u64) = std::mem::transmute(addr(STRING_ASSIGN));
            let free: extern "C" fn(*mut u64) = std::mem::transmute(addr(STRING_FREE));
            let ask: extern "C" fn(usize, *mut i32, *mut u64) -> u32 = std::mem::transmute(addr(REQUEST));
            request[0] = hash(2, name.as_ptr());
            let string = request.as_mut_ptr().add(1);
            assign(string, name.as_ptr(), len as u64);
            request[3] = file.as_ptr() as u64;
            request[4] = file.len() as u64 | 1 << 32; // the scale
            request[5] = 1;
            let r = ask(manager, &mut id, request.as_mut_ptr());
            free(string);
            r == 4 && id >= 0
        };
        if !taken {
            self.failed += 1;
            return false;
        }
        self.made = Some(Asked { id, key: request[0], since: clock(), _file: file });
        true
    }

    /// Looks after the textures, in the game's `frame`; whether a new one is shown from now on.
    pub fn step(&mut self, frame: u32) -> bool {
        let now = clock();
        while let Some(i) = self.old.iter().position(|o| o.is_due(now, frame)) {
            release(self.old.swap_remove(i).asked.id);
        }
        let Some(made) = &self.made else { return false };
        let state = record(made.id);
        let texture = match state {
            Some((READY, slot)) => first_texture(slot, made.key),
            _ => None,
        };
        if let Some(texture) = texture {
            if let Some(made) = self.made.take()
                && let Some((_, was)) = self.shown.replace((texture, made))
            {
                self.old.push(Old::new(was, now + self.linger, frame));
            }
            return true;
        }
        if matches!(state, Some((s, _)) if FAILED.contains(&s)) || now - made.since > 5000 {
            if self.failed < 5 {
                tracing::warn!("spotify: the game made no texture of {}{:04} (state {state:?})", self.name, self.number);
            }
            self.failed += 1;
            if let Some(made) = self.made.take() {
                self.old.push(Old::new(made, now + 2000, frame));
            }
        }
        false
    }

    /// Nothing is shown any more.
    pub fn close(&mut self, frame: u32) {
        let until = clock() + self.linger;
        self.old.extend(self.shown.take().map(|s| Old::new(s.1, until, frame)));
        self.old.extend(self.made.take().map(|m| Old::new(m, until, frame)));
    }
}

/// A request's state and its dictionary's slot.
fn record(id: i32) -> Option<(u32, u32)> {
    let manager = peek::<usize>(addr(MANAGER)).filter(|&m| m != 0)?;
    let count = peek::<u32>(manager + 15260)?;
    if id < 0 || id as u32 >= count {
        return None;
    }
    let at = peek::<usize>(manager + 15264)? + 264 * id as usize;
    Some((peek(at)?, peek(at + 144)?))
}

fn release(id: i32) {
    if let Some(manager) = peek::<usize>(addr(MANAGER)).filter(|&m| m != 0) {
        // SAFETY: the title's own release of a request it gave us, once.
        unsafe {
            let f: extern "C" fn(usize, i32) = std::mem::transmute(addr(RELEASE));
            f(manager, id);
        }
    }
}

/// The only texture of the dictionary in a slot of the store.
fn first_texture(slot: u32, key: u64) -> Option<Texture> {
    let store = addr(STORE);
    let slot = slot & 0x3F_FFFF;
    if slot >= peek::<u32>(store + 68)? {
        return None;
    }
    let dict = peek::<usize>(peek::<usize>(store + 56)? + peek::<u32>(store + 64)? as usize * slot as usize).filter(|&d| d != 0)?;
    if peek::<u16>(dict + 0x28)? == 0 || peek::<u16>(dict + 0x38)? == 0 {
        return None;
    }
    let hash = peek::<u32>(peek::<usize>(dict + 0x20)?)?;
    peek::<usize>(peek::<usize>(dict + 0x30)?).filter(|&t| t != 0)?;
    Some(Texture { key, hash })
}

/// `rgba` (`width * height`, 8 bits each) as a DDS file, for the game's UI: it works in the
/// picture's own values.
pub fn dds(width: u32, height: u32, rgba: &[u8]) -> Vec<u8> {
    // 32 bits a pixel, red in the lowest byte, with alpha.
    let mut out = header(width, height, 4, [0x41, 0, 32, 0xFF, 0xFF00, 0xFF_0000, 0xFF00_0000], rgba.len());
    out.extend_from_slice(rgba);
    out
}

/// The same for a screen in the world, whose light the game adds up: linear, in 16 bits a colour,
/// since the reader of these files knows no sRGB format and 8 bits lose the dark ones.
pub fn dds_linear(width: u32, height: u32, rgba: &[u8]) -> Vec<u8> {
    static LINEAR: LazyLock<[u16; 256]> = LazyLock::new(|| {
        std::array::from_fn(|i| {
            let v = i as f64 / 255.0;
            let l = if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) };
            (l * 65535.0).round() as u16
        })
    });
    let to = &*LINEAR;
    // The code of 16 bits each, red first.
    let mut out = header(width, height, 8, [4, 36, 0, 0, 0, 0, 0], rgba.len() * 2);
    for p in rgba.chunks_exact(4) {
        for c in [to[p[0] as usize], to[p[1] as usize], to[p[2] as usize], u16::from(p[3]) * 257] {
            out.extend(c.to_le_bytes());
        }
    }
    out
}

/// A DDS file's first 128 bytes: `format` is the pixel format's words after its size; `bytes` of
/// picture are to follow.
fn header(width: u32, height: u32, pixel: u32, format: [u32; 7], bytes: usize) -> Vec<u8> {
    let mut words = [0u32; 32];
    words[0] = u32::from_le_bytes(*b"DDS ");
    words[1] = 124;
    words[2] = 0x100F; // caps, height, width, pitch, pixel format
    (words[3], words[4], words[5]) = (height, width, width * pixel);
    words[7] = 1; // one mip
    words[19] = 32;
    words[20..27].copy_from_slice(&format);
    words[27] = 0x1000; // a texture
    let mut out = Vec::with_capacity(128 + bytes);
    out.extend(words.iter().flat_map(|w| w.to_le_bytes()));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_dds_header_is_where_readers_look() {
        let f = dds(2, 1, &[1, 2, 3, 4, 5, 6, 7, 8]);
        let at = |i: usize| u32::from_le_bytes(f[i..i + 4].try_into().unwrap());
        assert_eq!(f.len(), 136);
        assert_eq!((&f[..4], at(4), at(12), at(16), at(20), at(28)), (&b"DDS "[..], 124, 1, 2, 8, 1));
        // The pixel format begins at 76: its size, its flags, no code, the bits, the masks.
        assert_eq!((at(76), at(80), at(84), at(88), at(92), at(104)), (32, 0x41, 0, 32, 0xFF, 0xFF00_0000));
        assert_eq!(at(108), 0x1000);
    }

    #[test]
    fn a_replaced_texture_stays_for_its_time_and_some_frames() {
        let old = |until, frame| Old::new(Asked { id: 0, key: 0, since: 0, _file: Vec::new() }, until, frame);
        let o = old(1300, 10);
        assert!(!o.is_due(1299, 100), "its time");
        assert!(!o.is_due(5000, 10) && !o.is_due(5000, 13), "a long frame");
        assert!(o.is_due(1300, 14));
        let o = old(0, u32::MAX - 1);
        assert!(!o.is_due(1, u32::MAX) && !o.is_due(1, 1) && o.is_due(1, 2), "the count begins again");
    }

    #[test]
    fn a_screens_picture_is_linear_light() {
        let f = dds_linear(2, 1, &[0, 0x12, 255, 255, 188, 1, 128, 0]);
        let at = |i: usize| u16::from_le_bytes([f[i], f[i + 1]]);
        assert_eq!(f.len(), 144);
        assert_eq!((f[20], f[80], f[84], f[88]), (16, 4, 36, 0), "pitch, a code, which, no bit count");
        assert_eq!([at(128), at(130), at(132), at(134)], [0, 396, 65535, 65535]);
        assert_eq!([at(136), at(138), at(140), at(142)], [32957, 20, 14146, 0], "188 is half the light");
    }
}
