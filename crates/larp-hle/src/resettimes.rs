//! C3HUNT: the render thread between two frame-token posts, only for intervals containing
//! a frame reset. See docs/topics/hle.md "What a frame reset costs". No clocks on other
//! threads. Phase boundaries are offsets from the first post, not present numbers.
use std::cell::RefCell;
use std::sync::OnceLock;
use std::time::Instant;

thread_local! {
    static FRAME: RefCell<Option<(Instant, Frame)>> = const { RefCell::new(None) };
    static BEFORE: RefCell<Option<(Frame, u64)>> = const { RefCell::new(None) };
}

#[derive(Default)]
struct Frame {
    token: u64,
    tick: u64,
    sizes: Option<u64>,
    release: Option<u64>,
    released: u64,
    maps: u64,
    first: u64,
    last: u64,
    mapping: u64,
    views: Views,
    waits: u64,
    waiting: u64,
    before: u64,
    through: u64,
    peak: u64,
    peak_at: u64,
    handle: usize,
    caller: u32,
    end: u64,
    gaps: u64,
    overlap: bool,
}

#[derive(Clone, Copy)]
enum Call {
    Map(Mapping),
    Wait(usize),
    Release,
}

// C3HUNT: the clocks already cover every XMemMapPhysicalPages call.
// Match the two adjacent slow calls by the resulting view's address,
// section handle and starting slice, without recording any page contents.
#[derive(Clone, Copy)]
pub(crate) enum Mapping {
    Other,
    Shown,
    Ahead,
    First([usize; 3]),
    Growth([usize; 3]),
}

#[derive(Default)]
struct Views {
    counts: [u64; 5],
    us: [u64; 5],
    pending: Option<([usize; 3], u64)>,
    pairs: u64,
    first_us: u64,
    growth_us: u64,
}

impl Views {
    fn add(&mut self, kind: Mapping, us: u64) {
        let last = self.pending.take();
        let slot = match kind {
            Mapping::Other => 0,
            Mapping::Shown => 1,
            Mapping::Ahead => 2,
            Mapping::First(key) => {
                self.pending = Some((key, us));
                3
            }
            Mapping::Growth(key) => {
                if let Some((previous, first)) = last && key == previous {
                    self.pairs += 1;
                    self.first_us += first;
                    self.growth_us += us;
                }
                4
            }
        };
        self.counts[slot] += 1;
        self.us[slot] += us;
    }

    fn checked(&self, calls: u64, us: u64) -> bool {
        self.counts.iter().sum::<u64>() == calls && self.us.iter().sum::<u64>() == us
            && self.pairs <= self.counts[3].min(self.counts[4])
            && self.first_us <= self.us[3] && self.growth_us <= self.us[4]
    }
}

impl Frame {
    // All intervals are disjoint on the token thread. If a message pump re-enters a
    // hook, reject the split instead of charging the same time to both operations.
    fn add(&mut self, call: Call, start: u64, end: u64) {
        if start < self.end || end < start {
            self.overlap = true;
            return;
        }
        self.gaps += start - self.end;
        self.end = end;
        let us = end - start;
        match call {
            Call::Release => {
                self.release.get_or_insert(start);
                self.released += us;
            }
            Call::Map(kind) => {
                self.views.add(kind, us);
                if self.maps == 0 {
                    self.first = start;
                    self.before = self.waiting;
                }
                self.maps += 1;
                self.mapping += us;
                self.last = end;
                self.through = self.waiting;
            }
            Call::Wait(handle) => {
                self.waits += 1;
                self.waiting += us;
                if us > self.peak {
                    self.peak = us;
                    self.peak_at = start;
                    self.handle = handle;
                    if us >= 5_000 {
                        self.caller = larp_gpu::sixty::reset_wait_place();
                    }
                }
            }
        }
    }

    fn rest(&self, total: u64) -> Option<u64> {
        let other = self.gaps + total.checked_sub(self.end)?;
        (!self.overlap
            && self.maps > 0
            && self.mapping + self.released + self.waiting + other == total
            && self.mapping + (self.through - self.before) <= self.last - self.first
            && self.peak <= self.waiting)
            .then_some(other)
    }

    fn adjacent(&self, total: u64, which: &str) {
        let Some(tail) = total.checked_sub(self.end) else { return };
        let other = self.gaps + tail;
        if self.overlap || other + self.released + self.mapping + self.waiting != total || self.peak > self.waiting {
            tracing::warn!(token = self.token, "C3HUNT reset span: adjacent render split unavailable");
            return;
        }
        tracing::info!(
            token = self.token, tick = self.tick, which, total_us = total,
            release_us = self.released, map_us = self.mapping, wait_us = self.waiting, other_us = other,
            waits = self.waits, peak_us = self.peak, peak_at = self.peak_at,
            title_rva = format_args!("{:#x}", self.caller), "C3HUNT reset span: adjacent render check=ok"
        );
    }

    fn report(&self, total: u64) {
        if self.sizes.is_none() && self.release.is_none() {
            return;
        }
        let Some(other) = self.rest(total) else {
            tracing::warn!(
                tick = self.tick,
                maps = self.maps,
                overlap = self.overlap,
                "C3HUNT reset times: split unavailable"
            );
            return;
        };
        tracing::info!(
            token = self.token, tick = self.tick, next_tick = crate::frame::current(), total_us = total,
            release_us = self.released, map_us = self.mapping, wait_us = self.waiting, other_us = other,
            release_at = ?self.release, sizes_at = ?self.sizes, maps = self.maps,
            first_map_at = self.first, last_map_end = self.last, after_map_us = total - self.last,
            waits = self.waits, wait_before_us = self.before, wait_inside_us = self.through - self.before,
            wait_after_us = self.waiting - self.through, peak_us = self.peak, peak_at = self.peak_at,
            peak_first_handle = format_args!("{:#x}", self.handle), title_rva = format_args!("{:#x}", self.caller),
            "C3HUNT reset times: render token interval (us), check=ok"
        );
        let v = &self.views;
        if v.checked(self.maps, self.mapping) {
            tracing::info!(tick = self.tick, calls = self.maps, total_us = self.mapping,
                counts = ?v.counts, us = ?v.us, pairs = v.pairs, first_us = v.first_us,
                growth_us = v.growth_us,
                "C3HUNT reset views: check=ok [other,shown,ahead,first_after_full,grown_to_two]");
        } else {
            tracing::warn!(tick = self.tick, "C3HUNT reset views: split unavailable");
        }
    }
}

/// At the start of frame_post_frame_token on the render thread.
pub fn token(token: u64) {
    crate::aliaspages::report();
    static ON: OnceLock<bool> = OnceLock::new();
    static SPAN: OnceLock<bool> = OnceLock::new();
    let span = *SPAN.get_or_init(|| std::env::var("LARP_RESET_SPAN").is_ok_and(|s| s == "1"));
    if !*ON.get_or_init(|| crate::psobytes::enabled() || span) {
        return;
    }
    let now = Instant::now();
    let adjacent = span && larp_gpu::resetspan::token(now);
    let next = Frame {
        token,
        tick: crate::frame::current(),
        ..Frame::default()
    };
    if let Some((at, prior)) = FRAME.replace(Some((now, next))) {
        crate::psobytes::report(prior.token, prior.sizes.is_some() || prior.release.is_some());
        let total = now.duration_since(at).as_micros() as u64;
        prior.report(total);
        if adjacent {
            prior.adjacent(total, "following");
        }
        if span {
            let reset = prior.sizes.is_some();
            if let Some((before, us)) = BEFORE.replace(Some((prior, total))) {
                if reset { before.adjacent(us, "preceding"); }
            }
        }
    }
}

/// Entry to the title's output-size callback.
pub fn sizes() {
    FRAME.with_borrow_mut(|f| {
        if let Some((at, frame)) = f {
            frame.sizes = Some(at.elapsed().as_micros() as u64);
            larp_gpu::resetspan::sizes(frame.token, *at);
        }
    });
}

pub(crate) struct Clock(Instant, Call);

impl Clock {
    pub(crate) fn mapped(&mut self, kind: Mapping) {
        self.1 = Call::Map(kind);
    }
}

impl Drop for Clock {
    fn drop(&mut self) {
        FRAME.with_borrow_mut(|f| {
            if let Some((at, frame)) = f {
                frame.add(
                    self.1,
                    self.0.duration_since(*at).as_micros() as u64,
                    at.elapsed().as_micros() as u64,
                );
            }
        });
    }
}

pub(crate) fn released(start: Instant) {
    drop(Clock(start, Call::Release));
}

pub(crate) fn mapping() -> Option<Clock> {
    FRAME.with_borrow(|f| f.as_ref().map(|_| Clock(Instant::now(), Call::Map(Mapping::Other))))
}

pub(crate) fn wait(handle: usize) -> Option<Clock> {
    FRAME.with_borrow(|f| {
        f.as_ref()
            .map(|_| Clock(Instant::now(), Call::Wait(handle)))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resettimes_pairs_only_successive_calls_on_the_same_pool_view() {
        use Mapping::*;
        let mut v = Views::default();
        let k = [123, 1234, 7];
        for (kind, us) in [
            (First(k), 3), (Growth(k), 5), (First(k), 7), (Ahead, 1),
            (Growth(k), 11), (First(k), 13), (Growth([123, 1234, 8]), 17),
        ] {
            v.add(kind, us);
        }
        assert_eq!((v.pairs, v.first_us, v.growth_us), (1, 3, 5));
        assert!(v.checked(7, 57));
        assert!(!v.checked(8, 57));
        assert!(!v.checked(7, 58));
        v.first_us = 24;
        assert!(!v.checked(7, 57));
    }

    #[test]
    fn splits_reset_and_rejects_reentry() {
        let mut f = Frame::default();
        assert_eq!(f.rest(1), None);
        f.add(Call::Release, 2, 6);
        f.add(Call::Wait(1), 8, 18);
        f.add(Call::Map(Mapping::Other), 19, 20);
        f.add(Call::Wait(2), 22, 38);
        f.add(Call::Map(Mapping::Other), 40, 43);
        f.add(Call::Wait(3), 45, 50);
        assert_eq!(
            (f.before, f.through - f.before, f.waiting - f.through),
            (10, 16, 5)
        );
        assert_eq!(
            (f.maps, f.mapping, f.released, f.peak, f.handle),
            (2, 4, 4, 16, 2)
        );
        assert_eq!(f.rest(60), Some(21));
        f.add(Call::Wait(4), 49, 51);
        assert_eq!(f.rest(60), None);
    }
}
