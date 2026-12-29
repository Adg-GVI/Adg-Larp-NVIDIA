//! The song's cover: fetched from Spotify's image server when the song changes, decoded by Windows,
//! and the colour the app's background takes from it.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Condvar, Mutex, PoisonError};
use std::time::{Duration, Instant};

use anyhow::{Context, Result, bail};
use windows::Win32::Graphics::Imaging::{
    CLSID_WICImagingFactory, GUID_WICPixelFormat32bppBGRA, GUID_WICPixelFormat32bppRGBA, IWICImagingFactory,
    WICBitmapInterpolationModeFant, WICConvertBitmapSource, WICDecodeMetadataCacheOnDemand,
};
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx};

use crate::paint::Color;
use crate::player::{self, is_cover};
use crate::{http, library};

/// A cover's side, in pixels.
pub const SIDE: usize = 560;
/// What a cover without one has.
pub const PLAIN: Color = [83; 3];
const MOST: u64 = 8 << 20;

pub struct Cover {
    pub url: String,
    /// `SIDE` x `SIDE`, RGBA.
    pub px: Vec<u8>,
    pub tint: Color,
}

static NOW: Mutex<Option<Arc<Cover>>> = Mutex::new(None);

/// The cover of the song at `url`, once it is here.
pub fn of(url: Option<&str>) -> Option<Arc<Cover>> {
    let now = NOW.lock().unwrap_or_else(PoisonError::into_inner);
    now.as_ref().filter(|c| Some(c.url.as_str()) == url).cloned()
}

pub fn start() {
    let _ = std::thread::Builder::new().name("spotify cover".into()).spawn(|| {
        // SAFETY: COM on this thread of ours, for its whole life.
        let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        let mut have = String::new();
        // After a failure: which one, how often, and when again.
        let (mut failed, mut tries, mut again) = (String::new(), 0, Instant::now());
        loop {
            std::thread::sleep(Duration::from_millis(100));
            let Some(url) = player::now().track.and_then(|t| t.cover) else { continue };
            if url == have || (url == failed && Instant::now() < again) {
                continue;
            }
            match load(&url) {
                Ok(cover) => {
                    *NOW.lock().unwrap_or_else(PoisonError::into_inner) = Some(Arc::new(cover));
                    have = url;
                }
                Err(e) => {
                    tries = if url == failed { tries + 1 } else { 1 };
                    failed = url;
                    again = Instant::now() + if tries < 3 { Duration::from_secs(5) } else { LATER };
                    if tries <= 3 {
                        tracing::info!("spotify: no cover: {e:#}");
                    }
                }
            }
        }
    });
}

/// A small cover's side, in a row of a list.
pub const SMALL: usize = 88;
/// Small covers kept.
const KEPT: usize = 240;

/// One that could not be had is tried again after this long, while it is asked for.
const LATER: Duration = Duration::from_secs(60);

#[derive(Default)]
struct Small {
    /// Its pixels; `None`: on its way, or it could not be had.
    px: Option<Arc<Vec<u8>>>,
    used: u64,
    /// It could not be had: when to try again.
    again: Option<Instant>,
}

/// The small covers, and those still to fetch, the last asked for first.
#[derive(Default)]
struct Shelf {
    have: HashMap<String, Small>,
    todo: Vec<String>,
    clock: u64,
    begun: bool,
}

impl Shelf {
    /// The cover if it is here, and whether it is to be fetched now.
    fn ask(&mut self, url: &str, now: Instant) -> (Option<Arc<Vec<u8>>>, bool) {
        self.clock += 1;
        if let Some(have) = self.have.get_mut(url) {
            have.used = self.clock;
            let fetch = have.again.take_if(|t| now >= *t).is_some();
            if fetch {
                self.todo.push(url.to_owned());
            }
            return (have.px.clone(), fetch);
        }
        if self.have.len() >= KEPT {
            let old = self.have.iter().min_by_key(|h| h.1.used).map(|h| h.0.clone());
            old.map(|o| self.have.remove(&o));
        }
        self.have.insert(url.to_owned(), Small { used: self.clock, ..Small::default() });
        self.todo.push(url.to_owned());
        (None, true)
    }

    fn came(&mut self, url: &str, px: Option<Vec<u8>>, now: Instant) {
        if let Some(have) = self.have.get_mut(url) {
            have.again = px.is_none().then_some(now + LATER);
            have.px = px.map(Arc::new);
        }
    }
}

static SHELF: Mutex<Option<Shelf>> = Mutex::new(None);
static MORE: Condvar = Condvar::new();
static COME: AtomicU32 = AtomicU32::new(0);

/// Counts the small covers that came: another number is another picture to paint.
pub fn come() -> u32 {
    COME.load(Ordering::Relaxed)
}

/// The cover at `url`, `SMALL` x `SMALL` in RGBA, once it is here; the first ask fetches it.
pub fn small(url: &str) -> Option<Arc<Vec<u8>>> {
    if !is_cover(url) {
        return None;
    }
    let mut shelf = SHELF.lock().unwrap_or_else(PoisonError::into_inner);
    let s = shelf.get_or_insert_default();
    let (px, fetch) = s.ask(url, Instant::now());
    if !fetch {
        return px;
    }
    if !std::mem::replace(&mut s.begun, true) {
        for _ in 0..3 {
            let _ = std::thread::Builder::new().name("spotify covers".into()).spawn(fetch_small);
        }
    }
    MORE.notify_one();
    None
}

fn fetch_small() {
    // SAFETY: COM on this thread of ours, for its whole life.
    let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
    loop {
        let url = {
            let mut shelf = SHELF.lock().unwrap_or_else(PoisonError::into_inner);
            loop {
                if let Some(url) = shelf.as_mut().and_then(|s| s.todo.pop()) {
                    break url;
                }
                shelf = MORE.wait(shelf).unwrap_or_else(PoisonError::into_inner);
            }
        };
        let got = pixels(&url, SMALL);
        // Without a network it is still there; only the server's word says that it is not.
        let gone = got.as_ref().is_err_and(|e| e.downcast_ref::<http::Refused>().is_some());
        let come = got.is_ok();
        if let Some(s) = &mut *SHELF.lock().unwrap_or_else(PoisonError::into_inner) {
            s.came(&url, got.ok(), Instant::now());
        }
        if come {
            COME.fetch_add(1, Ordering::Relaxed);
        }
        if gone {
            library::cover_gone(&url);
        }
    }
}

fn pixels(url: &str, side: usize) -> Result<Vec<u8>> {
    if !is_cover(url) {
        bail!("not on Spotify's image servers");
    }
    let mut file = Vec::new();
    http::get(url, MOST, &mut file, &mut |_, _| {})?;
    decode(&file, side as u32).context("decoding it")
}

fn load(url: &str) -> Result<Cover> {
    let px = pixels(url, SIDE)?;
    let tint = tint(&px);
    Ok(Cover { url: url.to_owned(), px, tint })
}

/// An image file as `side` x `side` RGBA.
fn decode(file: &[u8], side: u32) -> windows::core::Result<Vec<u8>> {
    // SAFETY: COM calls on interfaces just made; `file` and the pixels outlive every use.
    unsafe {
        let factory: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
        let stream = factory.CreateStream()?;
        stream.InitializeFromMemory(file)?;
        let decoder = factory.CreateDecoderFromStream(&stream, std::ptr::null(), WICDecodeMetadataCacheOnDemand)?;
        let picture = WICConvertBitmapSource(&GUID_WICPixelFormat32bppBGRA, &decoder.GetFrame(0)?)?;
        let scaler = factory.CreateBitmapScaler()?;
        scaler.Initialize(&picture, side, side, WICBitmapInterpolationModeFant)?;
        // Last: the scaler gives blue first, whatever it was given.
        let scaled = WICConvertBitmapSource(&GUID_WICPixelFormat32bppRGBA, &scaler)?;
        let mut px = vec![0; (side * side * 4) as usize];
        scaled.CopyPixels(std::ptr::null(), side * 4, &mut px)?;
        Ok(px)
    }
}

/// The colour a cover is remembered by: one of many of its pixels, a vivid one before a grey one,
/// as dark as white text needs.
fn tint(px: &[u8]) -> Color {
    // Eight steps of each colour: how many pixels, and their sums.
    let mut bins = vec![[0u32; 4]; 512];
    for p in px.chunks_exact(4).step_by(5) {
        let bin = &mut bins[usize::from(p[0] >> 5) << 6 | usize::from(p[1] >> 5) << 3 | usize::from(p[2] >> 5)];
        bin[0] += 1;
        (0..3).for_each(|i| bin[i + 1] += u32::from(p[i]));
    }
    let of = |b: &[u32; 4]| [1, 2, 3].map(|i| b[i] as f32 / b[0] as f32);
    let worth = |b: &[u32; 4]| {
        let c = of(b);
        let (high, low) = (c.iter().copied().fold(0.0, f32::max), c.iter().copied().fold(255.0, f32::min));
        let vivid = if high < 48.0 { 0.02 } else { 0.1 + (high - low) / 255.0 };
        (b[0] as f32).sqrt() * vivid
    };
    let Some(best) = bins.iter().filter(|b| b[0] > 0).max_by(|a, b| worth(a).total_cmp(&worth(b))) else { return PLAIN };
    let c = of(best);
    let light = 0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2];
    let k = (90.0 / light.max(1.0)).clamp(0.3, 1.5);
    c.map(|v| (v * k).min(230.0) as u8)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_small_cover_that_did_not_come_is_tried_again_later() {
        let (mut s, t) = (Shelf::default(), Instant::now());
        assert_eq!(s.ask("a", t), (None, true));
        assert_eq!(s.ask("a", t), (None, false), "on its way");
        s.came("a", None, t);
        assert_eq!(s.ask("a", t + LATER / 2), (None, false));
        assert_eq!(s.ask("a", t + LATER), (None, true));
        assert_eq!(s.ask("a", t + LATER * 3), (None, false), "on its way again");
        assert_eq!(s.todo, ["a", "a"]);
        s.came("a", Some(vec![7]), t);
        assert_eq!(s.ask("a", t + LATER * 9), (Some(Arc::new(vec![7])), false));
        // The one not asked for the longest makes room.
        for i in 0..KEPT {
            s.ask(&i.to_string(), t);
        }
        assert!(s.have.len() == KEPT && !s.have.contains_key("a"));
    }

    #[test]
    fn windows_decodes_an_image() {
        // SAFETY: this test's own thread.
        let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        // A bitmap of 2 x 2: blue and green below, red and white above (rows from the bottom).
        let mut file = b"BM".to_vec();
        for v in [54u32 + 16, 0, 54, 40, 2, 2, 1 | 24 << 16, 0, 16, 0, 0, 0, 0] {
            file.extend(v.to_le_bytes());
        }
        file.extend([255, 0, 0, 0, 255, 0, 0, 0, 0, 0, 255, 255, 255, 255, 0, 0]);
        let px = decode(&file, 2).unwrap();
        assert_eq!(px, [255, 0, 0, 255, 255, 255, 255, 255, 0, 0, 255, 255, 0, 255, 0, 255]);
        assert!(decode(b"no picture", 2).is_err());
    }

    #[test]
    fn the_tint_is_the_vivid_colour_and_never_too_light() {
        let mut px = Vec::new();
        for i in 0..10_000 {
            px.extend(if i % 7 < 4 { [240, 240, 240, 255] } else { [200, 30, 40, 255] });
        }
        let t = tint(&px);
        assert!(t[0] > 120 && t[1] < 60 && t[2] < 70, "{t:?}");
        let t = tint(&[250; 4000]);
        assert!(t.iter().all(|&v| v < 100), "{t:?}");
    }
}
