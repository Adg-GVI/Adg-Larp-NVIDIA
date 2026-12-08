//! Mip level sets that come back (C3WALLGUNS, `docs/topics/card-memory.md`
//! "Level sets that come back").
//!
//! The title's texture streamer changes the level set of a streamed texture
//! (`crate::mips` [`hand_out`](crate::mips::hand_out) for a whole range,
//! [`set_levels`](crate::mips::set_levels) in place). In a still view the
//! set should settle; the play run of 2026-12-08 answered about 300 changes
//! a second from kept textures while the user stood in a gun store, so the
//! title kept going back to level sets it had shown moments before, and the
//! user saw the guns on the wall "glitch periodically over a few seconds".
//! This module names those textures.
//!
//! Each change of a texture that has a content name (`crate::mips::Content`:
//! its mip file's path hash, its index in the file and the title's 64-bit
//! key of the texture) is noted with its first level and the time. A change
//! back to the first level the texture held before its last change, within
//! [`RETURN_S`] seconds of leaving it, is a **return** (A > B > A); the time
//! from leaving A to coming back is its period. A change to the level set
//! the texture holds already (a whole range loaded again at its level) is
//! **again**. Every [`WINDOW_S`] seconds, when anything changed, one INFO line
//! gives the changes, returns, agains, the periods, and the textures with
//! the most returns: key, path, index, size, levels, kind, the last first
//! levels in order, how many of their changes the store answered. The line
//! checks itself: returns by kind and by texture add up to the returns.
//!
//! Cost: one map update under its own lock per level-set change (taken
//! inside the handles' lock, never the other way round), the line every 5 s.
//! `LARP_MIP_RETURNS=0` switches it off.

use std::collections::HashMap;
use std::fmt::Write as _;
use std::sync::{Mutex, OnceLock};
use std::time::Instant;

use crate::mips::{Content, Kind};

/// A return counts when the level set comes back within this many seconds
/// of being left.
pub(crate) const RETURN_S: f64 = 30.0;
/// The line's window.
pub(crate) const WINDOW_S: f64 = 5.0;
/// A texture with no change for this long is forgotten.
const FORGET_S: f64 = 120.0;
/// Textures named in the line.
const TOP: usize = 8;
/// First levels kept per texture for the line.
const SEQ: usize = 8;

/// One texture's level sets.
#[derive(Debug, Clone)]
struct Track {
    content: Content,
    kind: Kind,
    /// Level 0's width, height and the description's levels (0 unknown).
    size: (u32, u32, u32),
    /// The first level held now and since when.
    now: (u32, f64),
    /// The first level held before `now`, and when it was left.
    before: Option<(u32, f64)>,
    /// The last first levels, oldest first.
    seq: Vec<u32>,
    /// In the window: changes, returns, agains, answered from the store.
    changes: u32,
    returns: u32,
    again: u32,
    found: u32,
    /// The window's periods of this texture's returns, seconds.
    periods: Vec<f32>,
    last: f64,
}

#[derive(Default)]
pub(crate) struct Returns {
    tracks: HashMap<(u32, u32), Track>,
    window_from: Option<f64>,
    changes: u64,
    /// Returns by kind: whole, in place.
    returns: [u64; 2],
    again: u64,
    found: u64,
    unnamed: u64,
    periods: Vec<f32>,
}

fn kind_index(kind: Kind) -> usize {
    match kind {
        Kind::Whole => 0,
        Kind::InPlace => 1,
    }
}

fn median(v: &mut [f32]) -> f32 {
    if v.is_empty() {
        return 0.0;
    }
    v.sort_by(f32::total_cmp);
    v[v.len() / 2]
}

fn pct(v: &[f32], p: f32) -> f32 {
    // `v` sorted.
    if v.is_empty() {
        return 0.0;
    }
    v[((v.len() - 1) as f32 * p).round() as usize]
}

impl Returns {
    /// A change of a texture's level set to the levels from `first` on, at
    /// `now` seconds; `found`: the store answered it. `size` is asked only
    /// for a texture not tracked yet.
    pub(crate) fn note(
        &mut self,
        content: Option<Content>,
        kind: Kind,
        first: u32,
        found: bool,
        now: f64,
        size: impl FnOnce() -> (u32, u32, u32),
    ) {
        self.window_from.get_or_insert(now);
        self.changes += 1;
        self.found += u64::from(found);
        let Some(content) = content else {
            self.unnamed += 1;
            return;
        };
        let fresh = !self.tracks.contains_key(&(content.path, content.index));
        let t = self.tracks.entry((content.path, content.index)).or_insert_with(|| Track {
            content,
            kind,
            size: size(),
            now: (first, now),
            before: None,
            seq: Vec::new(),
            changes: 0,
            returns: 0,
            again: 0,
            found: 0,
            periods: Vec::new(),
            last: now,
        });
        t.changes += 1;
        t.found += u32::from(found);
        t.kind = kind;
        t.last = now;
        if t.seq.len() == SEQ {
            t.seq.remove(0);
        }
        t.seq.push(first);
        if fresh {
            // First sight: nothing to compare with.
            return;
        }
        if t.now.0 == first {
            t.again += 1;
            self.again += 1;
            return;
        }
        if let Some((b, left)) = t.before {
            if b == first && now - left <= RETURN_S {
                let period = (now - left) as f32;
                t.returns += 1;
                t.periods.push(period);
                self.returns[kind_index(kind)] += 1;
                self.periods.push(period);
            }
        }
        t.before = Some((t.now.0, now));
        t.now = (first, now);
    }

    /// The line, once [`WINDOW_S`] has passed since the window's first
    /// change: `None` before that or with nothing changed. Starts the next
    /// window.
    pub(crate) fn report(&mut self, now: f64) -> Option<String> {
        let from = self.window_from?;
        if now - from < WINDOW_S {
            return None;
        }
        let seconds = now - from;
        let returns: u64 = self.returns.iter().sum();
        let by_texture: u64 = self.tracks.values().map(|t| u64::from(t.returns)).sum();
        let changed = self.tracks.values().filter(|t| t.changes > 0).count();
        let returning = self.tracks.values().filter(|t| t.returns > 0).count();
        let mut periods = std::mem::take(&mut self.periods);
        let med = median(&mut periods);
        let adds_up = by_texture == returns && returns + self.again <= self.changes;
        let mut top: Vec<&mut Track> = self.tracks.values_mut().filter(|t| t.returns > 0).collect();
        top.sort_by(|a, b| b.returns.cmp(&a.returns).then(b.changes.cmp(&a.changes)));
        let mut named = String::new();
        for t in top.iter_mut().take(TOP) {
            let p = median(&mut t.periods);
            let seq: Vec<String> = t.seq.iter().map(u32::to_string).collect();
            let _ = write!(
                named,
                " | key={:#018x} path={:#010x} index={} {}x{} levels={} {} firsts={} returns={} again={} changes={} \
                 from_store={} period_s={:.2}",
                t.content.key,
                t.content.path,
                t.content.index,
                t.size.0,
                t.size.1,
                t.size.2,
                if t.kind == Kind::Whole { "whole" } else { "in_place" },
                seq.join(">"),
                t.returns,
                t.again,
                t.changes,
                t.found,
                p,
            );
        }
        let line = format!(
            "mip level returns (C3WALLGUNS): in {seconds:.1} s, level-set changes {} ({} of textures without a name), \
             of textures {changed}; returns (back to the level set held before, within {RETURN_S:.0} s) {returns} \
             (whole {}, in place {}) by {returning} textures; again at the level held {}; answered from the store {}; \
             seconds from leaving a level set to coming back median {med:.2} [p10 {:.2}, p90 {:.2}]; adds_up={adds_up}; \
             most returns:{} mipret_changes={} mipret_returns={returns} mipret_textures={returning} mipret_period_s={med:.2}",
            self.changes,
            self.unnamed,
            self.returns[0],
            self.returns[1],
            self.again,
            self.found,
            pct(&periods, 0.1),
            pct(&periods, 0.9),
            if named.is_empty() { " none".to_owned() } else { named },
            self.changes,
        );
        // The next window.
        self.window_from = None;
        self.changes = 0;
        self.returns = [0; 2];
        self.again = 0;
        self.found = 0;
        self.unnamed = 0;
        self.tracks.retain(|_, t| now - t.last <= FORGET_S);
        for t in self.tracks.values_mut() {
            t.changes = 0;
            t.returns = 0;
            t.again = 0;
            t.found = 0;
            t.periods.clear();
        }
        Some(line)
    }
}

static RETURNS: Mutex<Option<Returns>> = Mutex::new(None);
static START: OnceLock<Instant> = OnceLock::new();

/// On unless `LARP_MIP_RETURNS=0`.
fn on() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var("LARP_MIP_RETURNS").map_or(true, |v| v.trim() != "0"))
}

fn now_s() -> f64 {
    START.get_or_init(Instant::now).elapsed().as_secs_f64()
}

/// [`Returns::note`] on the run's record.
pub(crate) fn note(content: Option<Content>, kind: Kind, first: u32, found: bool, size: impl FnOnce() -> (u32, u32, u32)) {
    if !on() {
        return;
    }
    let now = now_s();
    let mut g = RETURNS.lock().unwrap_or_else(|e| e.into_inner());
    g.get_or_insert_with(Returns::default).note(content, kind, first, found, now, size);
}

/// The line when its window is over (called with the host's periodic lines).
pub(crate) fn line() {
    if !on() {
        return;
    }
    let now = now_s();
    let text = RETURNS.lock().unwrap_or_else(|e| e.into_inner()).as_mut().and_then(|r| r.report(now));
    if let Some(text) = text {
        tracing::info!("{text}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn content(index: u32) -> Option<Content> {
        Some(Content { path: 0xabc, index, key: 0x1234_0000_0000_0000 | u64::from(index) })
    }

    /// A texture going 2 > 0 > 2 > 0 every 1.5 s returns twice, with periods
    /// of 1.5 s; a steady one and an unnamed one return never; the line adds
    /// up and names the returning texture first, then starts a new window.
    #[test]
    fn a_texture_going_back_and_forth_is_named_with_its_period() {
        let mut r = Returns::default();
        let size = || (2048, 1024, 12);
        // The flickering texture: first sight at level 2, then 0, 2, 0.
        r.note(content(7), Kind::InPlace, 2, false, 0.0, size);
        r.note(content(7), Kind::InPlace, 0, false, 1.5, size);
        r.note(content(7), Kind::InPlace, 2, true, 3.0, size);
        r.note(content(7), Kind::InPlace, 0, true, 4.5, size);
        // A steady texture: sharper once, no return.
        r.note(content(8), Kind::Whole, 3, false, 0.5, size);
        r.note(content(8), Kind::Whole, 1, false, 2.0, size);
        // A whole range loaded again at its level.
        r.note(content(8), Kind::Whole, 1, false, 2.5, size);
        // No name: counted, not tracked.
        r.note(None, Kind::Whole, 0, false, 1.0, size);
        assert!(r.report(4.9).is_none(), "the window is not over");
        let line = r.report(5.0).expect("a line");
        assert!(line.contains("level-set changes 8 (1 of textures without a name)"), "{line}");
        assert!(line.contains("returns (back to the level set held before, within 30 s) 2 (whole 0, in place 2) by 1 textures"), "{line}");
        assert!(line.contains("again at the level held 1"), "{line}");
        assert!(line.contains("answered from the store 2"), "{line}");
        assert!(line.contains("median 1.50"), "{line}");
        assert!(line.contains("adds_up=true"), "{line}");
        assert!(line.contains("key=0x1234000000000007 path=0x00000abc index=7 2048x1024 levels=12 in_place firsts=2>0>2>0 returns=2"), "{line}");
        assert!(!line.contains("index=8 "), "the steady texture is not named: {line}");
        // The next window: nothing changed, no line; then one more return.
        assert!(r.report(11.0).is_none());
        r.note(content(7), Kind::InPlace, 2, true, 12.0, size);
        let line = r.report(17.5).expect("a line");
        assert!(line.contains("mipret_returns=1 "), "{line}");
        assert!(line.contains("firsts=2>0>2>0>2 returns=1"), "{line}");
        assert!(line.contains("median 7.50"), "{line}");
    }

    /// A level set left longer ago than the bound is no return; textures
    /// with no change for two minutes are forgotten.
    #[test]
    fn a_slow_change_back_is_no_return_and_old_textures_go() {
        let mut r = Returns::default();
        let size = || (512, 512, 10);
        r.note(content(1), Kind::Whole, 1, false, 0.0, size);
        r.note(content(1), Kind::Whole, 0, false, 1.0, size);
        r.note(content(1), Kind::Whole, 1, false, 40.0, size);
        let line = r.report(45.0).expect("a line");
        assert!(line.contains("mipret_returns=0 "), "{line}");
        assert!(line.contains("most returns: none"), "{line}");
        assert_eq!(r.tracks.len(), 1);
        r.note(content(2), Kind::Whole, 1, false, 200.0, size);
        let _ = r.report(205.0);
        assert_eq!(r.tracks.len(), 1, "texture 1 forgotten, 2 kept");
    }
}
