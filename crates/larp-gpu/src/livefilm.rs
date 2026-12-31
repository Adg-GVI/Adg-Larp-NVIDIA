//! C3LIVE: a film of the title's pictures: every present, whole or a part of it pixel for pixel, written to a file one after
//! another (docs/topics/live.md "Films"). What the feed leaves out when the card or the reader is behind, the film waits for:
//! the present stands until a lane is free, so the game goes slower and no picture is missing. Dev builds alone.
//!
//! The file holds the pictures' bytes, RGB, 8 bits each, without anything between them; beside it an `.idx` file has a line
//! for each: the present's number, its time in microseconds, its width and its height. C3HUNT: a picture of another size (a frame
//! reset) goes in as what it is, and the film goes on.

use std::fs::File;
use std::io::{BufWriter, Write};
use std::path::PathBuf;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering::Acquire, Ordering::Relaxed};
use std::time::{Duration, Instant};

use super::{Frame, LANES, Lane, Made, Shown, Source, lane, out_size, part_of, take};

/// The film's largest picture, and how many of them are on the card at once.
const MOST: [u32; 2] = [2560, 1440];
const FILM_LANES: usize = 4;
/// The longest a present waits for a lane.
const PATIENCE: Duration = Duration::from_millis(2000);
/// [`Frame::still`] of a film's picture.
pub(super) const FILM: u64 = u64::MAX;

/// What is filmed: `width` 0: the part pixel for pixel.
#[derive(Clone, Debug)]
pub struct Asked {
    pub most: u64,
    pub part: [f32; 4],
    pub width: u32,
    pub interface: bool,
    pub file: PathBuf,
}

struct Film {
    asked: Asked,
    /// Gone once the film is over.
    to: Option<(BufWriter<File>, BufWriter<File>)>,
    /// Its first picture's.
    size: [u32; 2],
    frames: u64,
    missed: u64,
    waited: Duration,
    why: Option<String>,
}

static NOW: Mutex<Option<Film>> = Mutex::new(None);
/// Pictures sent to the card and not written yet.
static AIR: AtomicUsize = AtomicUsize::new(0);

fn now() -> std::sync::MutexGuard<'static, Option<Film>> {
    NOW.lock().unwrap_or_else(|e| e.into_inner())
}

/// Films from the next present on; the one before is over.
pub fn start(asked: Asked) -> Result<(), String> {
    stop();
    let open = |file: &std::path::Path| File::create(file).map_err(|e| format!("{}: {e}", file.display()));
    let to = (BufWriter::with_capacity(4 << 20, open(&asked.file)?), BufWriter::new(open(&asked.file.with_extension("idx"))?));
    *now() = Some(Film { asked, to: Some(to), size: [0; 2], frames: 0, missed: 0, waited: Duration::ZERO, why: None });
    Ok(())
}

/// How it stands: `on 1 frames n missed m w w h h waited_ms ms`, and ` error <words>` for one that ended by itself.
pub fn stands() -> String {
    match now().as_ref() {
        None => "on 0 frames 0 missed 0 w 0 h 0 waited_ms 0".into(),
        Some(f) => format!(
            "on {} frames {} missed {} w {} h {} waited_ms {}{}",
            u8::from(f.to.is_some()),
            f.frames,
            f.missed,
            f.size[0],
            f.size[1],
            f.waited.as_millis(),
            f.why.as_ref().map_or(String::new(), |why| format!(" error {why}"))
        ),
    }
}

/// The film is over: what is on its way is written, the files are closed. How it stood.
pub fn stop() -> String {
    if let Some(film) = now().as_mut() {
        film.asked.most = 0;
    }
    let began = Instant::now();
    while AIR.load(Acquire) > 0 && began.elapsed() < PATIENCE {
        std::thread::sleep(Duration::from_millis(1));
    }
    if let Some(film) = now().as_mut() {
        film.end(None);
    }
    stands()
}

impl Film {
    fn end(&mut self, why: Option<String>) {
        if let Some((mut pictures, mut index)) = self.to.take() {
            let failed = pictures.flush().and_then(|()| index.flush()).err();
            self.why = why.or(failed.map(|e| e.to_string()));
        }
    }

    fn write(&mut self, frame: &Frame) -> std::io::Result<()> {
        let Some((pictures, index)) = &mut self.to else { return Ok(()) };
        let bytes: Vec<u8> = frame.pixels.chunks_exact(4).flat_map(|p| [p[0], p[1], p[2]]).collect();
        pictures.write_all(&bytes)?;
        writeln!(index, "{} {} {} {}", frame.number, frame.at_us, frame.size[0], frame.size[1])?;
        self.frames += 1;
        Ok(())
    }
}

/// On the present: its picture into the film, if one is on.
pub(super) fn at_present(host: &crate::host::Host, made: &Made, shown: &crate::resource::HostTexture, over: Option<&crate::resource::HostTexture>, present: &Shown) {
    let (part, size, interface) = {
        let mut film = now();
        let Some(film) = film.as_mut().filter(|f| f.to.is_some() && f.frames + (AIR.load(Acquire) as u64) < f.asked.most) else { return };
        let part = part_of(present.picture, film.asked.part);
        let size = out_size([part[2], part[3]], [film.asked.width, 0], MOST);
        if film.size == [0; 2] {
            film.size = size;
        }
        (part, size, film.asked.interface)
    };
    let lanes = made.film.get_or_init(|| {
        let all: windows::core::Result<Vec<Lane>> = (0..FILM_LANES).map(|_| lane(&host.device, MOST)).collect();
        all.unwrap_or_else(|e| {
            tracing::error!(error = %e, "live: the film's objects were not made");
            Vec::new()
        })
    });
    let began = Instant::now();
    let free = loop {
        match lanes.iter().position(|l| !l.busy.load(Acquire)) {
            Some(free) => break Some(free),
            None if lanes.is_empty() || began.elapsed() > PATIENCE => break None,
            None => std::thread::sleep(Duration::from_micros(200)),
        }
    };
    if let Some(film) = now().as_mut() {
        film.waited += began.elapsed();
        film.missed += u64::from(free.is_none());
    }
    let Some(free) = free else { return };
    AIR.fetch_add(1, Relaxed);
    if !take(host, made, LANES + 1 + free, Source::Title(shown, over.filter(|_| interface)), present, part, size, FILM) {
        AIR.fetch_sub(1, Relaxed);
    }
}

/// On the reading thread: a picture came back.
pub(super) fn written(frame: &Frame) {
    if let Some(film) = now().as_mut()
        && let Err(e) = film.write(frame)
    {
        film.end(Some(e.to_string()));
    }
    AIR.fetch_sub(1, std::sync::atomic::Ordering::Release);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_film_is_its_pictures_one_after_another() {
        let folder = std::env::temp_dir().join(format!("larp-livefilm-{}", std::process::id()));
        std::fs::create_dir_all(&folder).expect("a folder");
        let file = folder.join("a.raw");
        let whole = Asked { most: 10, part: [0.0, 0.0, 1.0, 1.0], width: 0, interface: false, file: file.clone() };
        start(whole).expect("a film");
        assert!(stands().starts_with("on 1 frames 0"), "{}", stands());
        let frame = |number: u64| Frame {
            number,
            at_us: number * 1000,
            read_us: 0,
            still: FILM,
            size: [2, 1],
            picture: [2, 1],
            part: [0, 0, 2, 1],
            pixels: vec![number as u8, 2, 3, 255, 4, 5, 6, 255],
        };
        for number in 7..10 {
            AIR.fetch_add(1, Relaxed);
            // (C3HUNT: the one in the middle is of another size: a frame reset.)
            let another = Frame { size: [1, 1], pixels: vec![88, 89, 90, 255], ..frame(number) };
            written(&if number == 8 { another } else { frame(number) });
        }
        assert!(stop().starts_with("on 0 frames 3 missed 0"), "{}", stands());
        assert_eq!(std::fs::read(&file).expect("the film"), [7, 2, 3, 4, 5, 6, 88, 89, 90, 9, 2, 3, 4, 5, 6]);
        assert_eq!(std::fs::read_to_string(file.with_extension("idx")).expect("its index"), "7 7000 2 1\n8 8000 1 1\n9 9000 2 1\n");
        // (Late ones after the end are nobody's.)
        AIR.fetch_add(1, Relaxed);
        written(&frame(11));
        assert!(stands().starts_with("on 0 frames 3"), "{}", stands());
        let _ = std::fs::remove_dir_all(folder);
        assert!(start(Asked { most: 1, part: [0.0; 4], width: 0, interface: false, file: "?/none".into() }).is_err());
    }
}
