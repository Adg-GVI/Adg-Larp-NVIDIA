//! C3LIVE: every present and every picture of the feed as they come (docs/topics/live.md "What is measured"): the time
//! between presents, where everything stood, and in each picture its light, its dark, white and broken pixels, its change
//! and its flicker. The pictures of the last seconds are kept, so what led to a fault can be looked at after it.

use std::collections::VecDeque;
use std::fmt::Write;
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use larp_gpu::livefeed::{Frame, Shown, Sink};

use crate::page::{FIELDS, Kind, Page, WORDS};

/// Bytes of pictures kept (some 290 of 640x360), and presents kept (ten minutes at 60 a second).
const KEPT_BYTES: usize = 256 << 20;
const KEPT_ROWS: usize = 36_000;
/// The parts of the picture the flicker is said by: columns, rows.
pub const TILES: [usize; 2] = [16, 9];

/// What was measured in one picture. Shares are of 100, differences of 255.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Measure {
    pub light: f32,
    pub dark: f32,
    pub white: f32,
    /// Pixels that were no number (the feed gives them out magenta).
    pub broken: u32,
    /// The mean change since the picture before.
    pub change: f32,
    /// The mean of |this - 2 x the one before + the one before that|: a light that goes and comes back counts, an even
    /// change does not. The largest of the tiles' means, and which tile.
    pub flicker: f32,
    pub flicker_most: f32,
    pub flicker_at: u32,
}

/// A present.
#[derive(Clone, Copy, Debug)]
pub struct Row {
    pub shown: Shown,
    /// Milliseconds since the present before.
    pub ms: f32,
    pub state: Option<[u32; WORDS]>,
    pub measure: Option<Measure>,
    /// What the monitors of a dev build measured in its picture.
    pub values: Option<crate::monitors::Values>,
}

#[derive(Default)]
struct Kept {
    rows: VecDeque<Row>,
    frames: VecDeque<Arc<Frame>>,
    bytes: usize,
    stills: Vec<Arc<Frame>>,
    /// The trainer's last step, and when it was new.
    step: (u32, u64),
}

/// The two pictures before, by their light, and the flicker summed up for each pixel since it was last reset.
#[derive(Default)]
pub(crate) struct Light {
    size: [u32; 2],
    before: [Vec<u8>; 2],
    /// How many of `before` are there.
    have: usize,
    sum: Vec<f32>,
    summed: u32,
}

pub struct Watch {
    page: &'static Page,
    kept: Mutex<Kept>,
    news: Condvar,
    light: Mutex<Light>,
    monitors: Mutex<crate::monitors::Monitors>,
}

impl Watch {
    pub fn new(page: &'static Page) -> Watch {
        Watch {
            page,
            kept: Mutex::default(),
            news: Condvar::new(),
            light: Mutex::default(),
            monitors: Mutex::default(),
        }
    }

    fn kept(&self) -> MutexGuard<'_, Kept> {
        self.kept.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn light(&self) -> MutexGuard<'_, Light> {
        self.light.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The monitors, with nothing else held: a picture is measured under this lock.
    pub fn monitors(&self) -> MutexGuard<'_, crate::monitors::Monitors> {
        self.monitors.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Waits until `find` has something in what is kept, looked at after each present and picture, `ms` at most.
    fn wait<T>(&self, ms: u64, mut find: impl FnMut(&mut Kept) -> Option<T>) -> Option<T> {
        let until = std::time::Instant::now() + Duration::from_millis(ms);
        let mut kept = self.kept();
        loop {
            if let Some(found) = find(&mut kept) {
                return Some(found);
            }
            let left = until.checked_duration_since(std::time::Instant::now())?;
            kept = self.news.wait_timeout(kept, left).unwrap_or_else(PoisonError::into_inner).0;
        }
    }

    /// The last present.
    pub fn last(&self) -> Option<Row> {
        self.kept().rows.back().copied()
    }

    /// The first present after number `after`.
    pub fn next(&self, after: u64, ms: u64) -> Option<Row> {
        self.wait(ms, |k| k.rows.back().filter(|r| r.shown.number > after).copied())
    }

    /// The newest picture after present `after`, with its present.
    pub fn next_frame(&self, after: u64, ms: u64) -> Option<(Arc<Frame>, Option<Row>)> {
        self.wait(ms, |k| {
            let frame = k.frames.back().filter(|f| f.number > after)?.clone();
            let row = row_of(&k.rows, frame.number);
            Some((frame, row))
        })
    }

    /// Still `id`, once it is there.
    pub fn still(&self, id: u64, ms: u64) -> Option<Arc<Frame>> {
        self.wait(ms, |k| {
            let i = k.stills.iter().position(|f| f.still == id)?;
            Some(k.stills.swap_remove(i))
        })
    }

    /// The kept pictures from `from_us` to `to_us`, at most `most` of them, evenly spread, the last one among them.
    pub fn frames(&self, from_us: u64, to_us: u64, most: usize) -> Vec<(Arc<Frame>, Option<Row>)> {
        let kept = self.kept();
        let within: Vec<&Arc<Frame>> = kept.frames.iter().filter(|f| (from_us..=to_us).contains(&f.at_us)).collect();
        spread(within.len(), most).into_iter().map(|i| (within[i].clone(), row_of(&kept.rows, within[i].number))).collect()
    }

    /// Pictures with their presents, as far as those are kept.
    pub fn with_rows(&self, frames: Vec<Arc<Frame>>) -> Vec<(Arc<Frame>, Option<Row>)> {
        let kept = self.kept();
        frames.into_iter().map(|f| { let row = row_of(&kept.rows, f.number); (f, row) }).collect()
    }

    /// The presents after number `after`, oldest first.
    pub fn rows(&self, after: u64) -> Vec<Row> {
        self.kept().rows.iter().filter(|r| r.shown.number > after).copied().collect()
    }

    /// Milliseconds since the trainer's last step (it writes the state at each); `None`: it has made none.
    pub fn state_age(&self) -> Option<u64> {
        let (step, at) = self.kept().step;
        (step > 0).then(|| larp_gpu::livefeed::now_us().saturating_sub(at) / 1000)
    }

    /// The presents a second over the last second or so.
    pub fn rate(&self) -> f32 {
        let kept = self.kept();
        let Some(last) = kept.rows.back() else { return 0.0 };
        let since = kept.rows.iter().rev().take_while(|r| last.shown.at_us - r.shown.at_us <= 1_000_000).last().unwrap_or(last);
        let us = last.shown.at_us - since.shown.at_us;
        if us == 0 { 0.0 } else { (last.shown.number - since.shown.number) as f32 * 1e6 / us as f32 }
    }

    pub fn reset_flicker(&self) {
        let mut light = self.light();
        light.sum.iter_mut().for_each(|v| *v = 0.0);
        light.summed = 0;
    }

    /// Each pixel's mean flicker since the last reset, the picture's size and how many pictures it is of.
    pub fn flicker(&self) -> ([u32; 2], u32, Vec<f32>) {
        let light = self.light();
        let n = light.summed.max(1) as f32;
        (light.size, light.summed, light.sum.iter().map(|v| v / n).collect())
    }
}

/// `n` things thinned to `most`: their places, evenly spread, the last one always there.
fn spread(n: usize, most: usize) -> Vec<usize> {
    if n <= most {
        return (0..n).collect();
    }
    match most {
        0 => Vec::new(),
        1 => vec![n - 1],
        _ => (0..most).map(|i| (i * (n - 1) + (most - 1) / 2) / (most - 1)).collect(),
    }
}

fn row_of(rows: &VecDeque<Row>, number: u64) -> Option<Row> {
    rows.iter().rev().find(|r| r.shown.number <= number).filter(|r| r.shown.number == number).copied()
}

impl Sink for Watch {
    fn presented(&self, shown: &Shown) {
        let state = self.page.state();
        let mut kept = self.kept();
        if let Some(step) = state.map(|s| s[0]).filter(|s| *s != kept.step.0) {
            kept.step = (step, shown.at_us);
        }
        let ms = kept.rows.back().map_or(0.0, |r| (shown.at_us - r.shown.at_us) as f32 / 1000.0);
        if kept.rows.len() >= KEPT_ROWS {
            kept.rows.pop_front();
        }
        let row = Row {
            shown: *shown,
            ms,
            state,
            measure: None,
            values: None,
        };
        kept.rows.push_back(row);
        drop(kept);
        self.monitors().present(&row);
        self.news.notify_all();
    }

    fn frame(&self, frame: Frame) {
        let measure = (frame.still == 0).then(|| self.light().measure(&frame));
        let frame = Arc::new(frame);
        let values = measure.as_ref().and_then(|measure| {
            let row = row_of(&self.kept().rows, frame.number)?;
            // (The pictures before it: this one is not among them yet.)
            let before = |n: usize| -> Vec<Arc<Frame>> { self.kept().frames.iter().rev().take(n).rev().cloned().collect() };
            Some(self.monitors().picture(&frame, measure, &row, before))
        });
        let mut kept = self.kept();
        if let Some(measure) = measure {
            if let Some(row) = kept.rows.iter_mut().rev().find(|r| r.shown.number <= frame.number).filter(|r| r.shown.number == frame.number) {
                row.measure = Some(measure);
                row.values = values;
            }
            kept.bytes += frame.pixels.len();
            kept.frames.push_back(frame);
            while kept.bytes > KEPT_BYTES {
                let Some(old) = kept.frames.pop_front() else { break };
                kept.bytes -= old.pixels.len();
            }
        } else {
            // (One nobody came for goes.)
            if kept.stills.len() >= 8 {
                kept.stills.remove(0);
            }
            kept.stills.push(frame);
        }
        drop(kept);
        self.news.notify_all();
    }
}

impl Light {
    pub(crate) fn measure(&mut self, frame: &Frame) -> Measure {
        let [w, h] = frame.size.map(|v| v as usize);
        let n = (w * h).max(1);
        if self.size != frame.size {
            *self = Light { size: frame.size, sum: vec![0.0; w * h], ..Light::default() };
        }
        let mut broken = 0u32;
        let now: Vec<u8> = frame
            .pixels
            .chunks_exact(4)
            .map(|p| {
                broken += u32::from(p[..3] == [255, 0, 255]);
                ((54 * u32::from(p[0]) + 183 * u32::from(p[1]) + 19 * u32::from(p[2])) >> 8) as u8
            })
            .collect();
        let share = |f: fn(u8) -> bool| now.iter().filter(|v| f(**v)).count() as f32 * 100.0 / n as f32;
        let mut m = Measure {
            light: now.iter().map(|v| u64::from(*v)).sum::<u64>() as f32 / n as f32,
            dark: share(|v| v < 5),
            white: share(|v| v > 250),
            broken,
            ..Measure::default()
        };
        if self.have >= 1 {
            let change: u64 = now.iter().zip(&self.before[0]).map(|(a, b)| u64::from(a.abs_diff(*b))).sum();
            m.change = change as f32 / n as f32;
        }
        if self.have >= 2 {
            let mut tiles = [(0u64, 0u32); TILES[0] * TILES[1]];
            for y in 0..h {
                let at = y * w..(y + 1) * w;
                let (row, sums) = (&now[at.clone()], &mut self.sum[at.clone()]);
                let (one, two) = (&self.before[0][at.clone()], &self.before[1][at]);
                let ty = y * TILES[1] / h;
                for x in 0..w {
                    let d = (i32::from(row[x]) - 2 * i32::from(one[x]) + i32::from(two[x])).unsigned_abs();
                    sums[x] += d as f32;
                    let tile = &mut tiles[ty * TILES[0] + x * TILES[0] / w];
                    tile.0 += u64::from(d);
                    tile.1 += 1;
                }
            }
            self.summed += 1;
            m.flicker = tiles.iter().map(|t| t.0).sum::<u64>() as f32 / n as f32;
            for (i, (sum, count)) in tiles.iter().enumerate().filter(|(_, t)| t.1 > 0) {
                let mean = *sum as f32 / *count as f32;
                if mean > m.flicker_most {
                    (m.flicker_most, m.flicker_at) = (mean, i as u32);
                }
            }
        }
        let last = std::mem::replace(&mut self.before[0], now);
        self.before[1] = last;
        self.have = (self.have + 1).min(2);
        m
    }
}

/// The columns of [`cells`], in their order.
pub fn columns() -> String {
    let mut out = String::from("number at_us ms making drawn light dark white broken change flicker flicker_most flicker_at");
    for name in crate::monitors::NAMES {
        let _ = write!(out, " {name}");
    }
    for (name, _) in FIELDS {
        let _ = write!(out, " {name}");
    }
    out
}

/// A present in one line; `-`: not there.
pub fn cells(row: &Row) -> String {
    let s = &row.shown;
    let mut out = format!("{} {} {:.3} {} {}", s.number, s.at_us, row.ms, s.making, s.drawn);
    match &row.measure {
        Some(m) => {
            let _ = write!(
                out,
                " {:.2} {:.2} {:.2} {} {:.3} {:.3} {:.3} {}",
                m.light, m.dark, m.white, m.broken, m.change, m.flicker, m.flicker_most, m.flicker_at
            );
        }
        None => out.push_str(&" -".repeat(8)),
    }
    for value in row.values.unwrap_or([f32::NAN; crate::monitors::COUNT]) {
        let _ = if value.is_nan() { write!(out, " -") } else { write!(out, " {value:.3}") };
    }
    match &row.state {
        Some(words) => {
            for (word, (_, kind)) in words.iter().zip(FIELDS) {
                let _ = match kind {
                    Kind::Int => write!(out, " {word}"),
                    Kind::Float => write!(out, " {:.4}", f32::from_bits(*word)),
                    Kind::Hex => write!(out, " {word:#x}"),
                };
            }
        }
        None => out.push_str(&" -".repeat(WORDS)),
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(number: u64, of: impl Fn(usize, usize) -> [u8; 3]) -> Frame {
        let [w, h] = [160usize, 90];
        let pixels = (0..w * h).flat_map(|i| { let [r, g, b] = of(i % w, i / w); [r, g, b, 255] }).collect();
        Frame { number, at_us: number * 16_000, read_us: 0, still: 0, size: [160, 90], picture: [160, 90], part: [0, 0, 160, 90], pixels }
    }

    fn page() -> &'static Page {
        // SAFETY: all zero is a page before it is said to be one.
        Box::leak(unsafe { Box::<Page>::new_zeroed().assume_init() })
    }

    #[test]
    fn a_light_that_comes_and_goes_is_flicker_and_an_even_change_is_not() {
        let mut light = Light::default();
        // One tile (3, 2) lit in every second picture.
        let blink = |n: u64| frame(n, move |x, y| if n % 2 == 1 && x / 10 == 3 && y / 10 == 2 { [200; 3] } else { [40; 3] });
        light.measure(&blink(1));
        light.measure(&blink(2));
        let m = light.measure(&blink(3));
        assert_eq!(m.flicker_at, 2 * 16 + 3);
        // (The light of 200 and of 40 are 200 and 40: 200 - 2 x 40 + 200.)
        assert!((m.flicker_most - 320.0).abs() < 4.0, "{m:?}");
        assert!((m.flicker - m.flicker_most / 144.0).abs() < 0.1, "{m:?}");
        let mut light = Light::default();
        for n in 1..=3u64 {
            let m = light.measure(&frame(n, |_, _| [(n * 20) as u8; 3]));
            assert!(m.flicker < 1.1, "{m:?}");
            assert_eq!(m.change > 15.0, n > 1);
        }
    }

    #[test]
    fn dark_white_and_broken_pixels_are_counted() {
        let m = Light::default().measure(&frame(1, |x, y| match x {
            0..=39 => [0; 3],
            40..=79 => [255; 3],
            _ if y == 0 && x < 84 => [255, 0, 255],
            _ => [100; 3],
        }));
        assert_eq!((m.dark, m.white, m.broken), (25.0, 25.0, 4));
    }

    #[test]
    fn pictures_go_with_their_presents_and_the_last_ones_are_kept() {
        let watch = Watch::new(page());
        for number in 1..=20u64 {
            watch.presented(&Shown { number, at_us: number * 10_000, picture: [160, 90], making: 0, drawn: number * 5 });
            if number % 2 == 0 {
                watch.frame(frame(number, |_, _| [number as u8; 3]));
            }
        }
        let (newest, row) = watch.next_frame(0, 10).unwrap();
        assert_eq!((newest.number, row.unwrap().ms), (20, 10.0));
        assert!(row.unwrap().measure.is_some() && watch.next_frame(20, 10).is_none());
        assert_eq!(watch.rows(17).iter().map(|r| r.measure.is_some()).collect::<Vec<_>>(), [true, false, true]);
        let some = watch.frames(0, u64::MAX, 4);
        assert_eq!(some.iter().map(|f| f.0.number).collect::<Vec<_>>(), [2, 8, 14, 20]);
        assert!((watch.rate() - 100.0).abs() < 0.1);
        assert_eq!(columns().split(' ').count(), cells(&watch.last().unwrap()).split(' ').count());
        assert!(watch.still(1, 5).is_none());
        watch.frame(Frame { still: 7, ..frame(20, |_, _| [9; 3]) });
        assert_eq!(watch.still(7, 5).unwrap().number, 20);
    }

    #[test]
    fn thinned_evenly_with_the_last_one() {
        assert_eq!(spread(3, 5), [0, 1, 2]);
        assert_eq!(spread(100, 3), [0, 50, 99]);
        assert_eq!((spread(9, 1), spread(9, 0)), (vec![8], vec![]));
    }

    #[test]
    fn a_page_gives_back_what_was_put_there() {
        let page = page();
        // SAFETY: the page above.
        assert!(unsafe { Page::at(std::ptr::from_ref(page) as usize) }.is_none());
        page.made();
        // SAFETY: as above.
        assert!(unsafe { Page::at(std::ptr::from_ref(page) as usize) }.is_some());
        assert_eq!((page.state(), page.asked(), page.answered()), (None, 0, 0));
        let mut words = [0; WORDS];
        words[3] = 7;
        page.write_state(&words);
        assert_eq!(page.state(), Some(words));
        let (n, mut to) = (page.ask("tp 1 2"), [0u8; 64]);
        assert_eq!((n, page.asked(), page.taken()), (1, 1, 0));
        assert_eq!((page.take(&mut to), page.taken()), ((1, 6), 1));
        assert_eq!(&to[..6], b"tp 1 2");
        page.answer(n, "there");
        assert_eq!((page.answered(), page.answer_text(&mut to)), (1, 5));
    }
}
