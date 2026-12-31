//! C3HUNT: correlate rejected guide layouts with the release and the G-buffer
//! protected at that instant. Only numeric identities survive each callback.
//! These are observations, never grounds to use an undefined texture.
use crate::barriers::LAYOUT_UNDEFINED as UNDEFINED;
use crate::gbuffer::Guides;
use crate::host::HostList;
use crate::resource::HostTexture;
use std::collections::VecDeque;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::sync::{Arc, Mutex, OnceLock};
use windows::core::Interface;

pub(crate) fn enabled() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var("LARP_RR_LAYOUT").as_deref() == Ok("1"))
}

type Bind = (u64, [u32; 2], [usize; 3], usize, usize);
type Key = (usize, usize);
fn key(copy: &Arc<HostTexture>) -> Key {
    (Arc::as_ptr(copy) as usize, copy.texture.as_raw() as usize)
}

#[derive(Clone, Copy, Debug, Default)]
struct Release {
    frame: u64,
    list: usize,
    title: usize,
    copy: Key,
    layout: [u32; 2],
    sub: [u32; 6],
    discard: bool,
    protected: [usize; 3],
    bind: Option<Bind>,
}

#[derive(Clone, Copy, Default)]
struct Counts {
    source: [u64; 2],
    slot: [u64; 3],
    identity: [u64; 5],
    reason: [u64; 6],
    unprotected_before_pick: u64,
    releases: u64,
    submissions: u64,
    kept: u64,
}

// A submitted list need not be the last one recorded. Stop at the last
// submission of the copy before looking for a release in its list.
#[derive(Clone, Copy, Debug)]
enum Event {
    Recorded(Release),
    Submitted(usize, Key, [u32; 6]),
}
const KEPT: usize = 8192;
#[derive(Default)]
struct Log {
    events: VecDeque<Event>,
    owner: Option<Bind>,
    counts: Counts,
}
static LOG: OnceLock<Mutex<Log>> = OnceLock::new();
static DROPPED: AtomicU64 = AtomicU64::new(0);
static FAILURES: AtomicU64 = AtomicU64::new(0);

fn log() -> &'static Mutex<Log> {
    LOG.get_or_init(|| {
        Mutex::new(Log {
            events: VecDeque::with_capacity(KEPT),
            ..Log::default()
        })
    })
}

fn note(write: impl FnOnce(&mut Log)) {
    if let Ok(mut log) = log().try_lock() {
        write(&mut log);
    } else {
        DROPPED.fetch_add(1, Relaxed);
    }
}

pub(crate) fn bound(
    frame: u64,
    size: [u32; 2],
    slots: [usize; 3],
    vectors: usize,
    depth: usize,
    smaller: bool,
) {
    if enabled() && !smaller {
        note(|log| log.owner = Some((frame, size, slots, vectors, depth)));
    }
}

pub(crate) fn release(
    list: usize,
    title: usize,
    copy: &Arc<HostTexture>,
    layout: [u32; 2],
    sub: [u32; 6],
    discard: bool,
) {
    let protected = crate::gbuffer::protected();
    let frame = crate::frame::current();
    let copy = key(copy);
    note(|log| {
        let bind = log.owner.filter(|b| b.2 == protected);
        log.counts.releases += 1;
        log.counts.kept += u64::from(layout[1] != UNDEFINED);
        log.push(Event::Recorded(Release {
            frame,
            list,
            title,
            copy,
            layout,
            sub,
            discard,
            protected,
            bind,
        }));
    });
}

pub(crate) fn submitted(list: &HostList, copy: &Arc<HostTexture>, sub: [u32; 6]) {
    if enabled() {
        note(|log| {
            log.counts.submissions += 1;
            log.push(Event::Submitted(
                std::ptr::from_ref(list) as usize,
                key(copy),
                sub,
            ));
        });
    }
}

impl Log {
    fn push(&mut self, event: Event) {
        if self.events.len() == KEPT {
            self.events.pop_front();
        }
        self.events.push_back(event);
    }

    fn trace(
        &self,
        list: usize,
        copy: Key,
        title: usize,
        submitted: bool,
    ) -> (Option<Release>, Option<Release>) {
        let mut recent = self.events.iter().rev();
        let wanted = if submitted {
            recent.find_map(|e| match *e {
                Event::Submitted(at, k, sub) if copy == k => Some((at, Some(sub))),
                _ => None,
            })
        } else {
            Some((list, None))
        };
        let matching = wanted.and_then(|(at, sub)| {
            recent.find_map(|e| match *e {
                Event::Recorded(r)
                    if r.list == at && r.copy == copy && sub.is_none_or(|s| s == r.sub) =>
                {
                    Some(r)
                }
                _ => None,
            })
        });
        // Also show the nearest related observation even if that wasn't
        // the list or host copy whose final layout RR saw.
        let related = self.events.iter().rev().find_map(|e| match *e {
            Event::Recorded(r) if r.title == title || r.copy.1 == copy.1 => Some(r),
            _ => None,
        });
        (matching, related)
    }
}

fn classify(
    title: usize,
    copy: Key,
    (matched, nearby): (Option<Release>, Option<Release>),
) -> (usize, usize) {
    let identity = match (matched, nearby) {
        (Some(r), _) if r.title == title => 0,
        (Some(_), _) => 1,
        (_, Some(r)) if r.copy == copy => 2,
        (_, Some(_)) => 3,
        _ => 4,
    };
    let reason = match matched {
        None => 0,
        Some(r) if r.layout[1] != UNDEFINED => 1,
        Some(r) if r.discard => 2,
        Some(r) if r.layout[0] == UNDEFINED => 3,
        Some(r) if !r.protected.contains(&r.title) => 4,
        _ => 5,
    };
    (identity, reason)
}

pub(super) fn miss(
    list: &HostList,
    found: &Guides,
    copies: &[Arc<HostTexture>; 3],
    slot: usize,
    submitted: Option<[u32; 6]>,
) {
    if !enabled() {
        return;
    }
    let list = std::ptr::from_ref(list) as usize;
    let frame = crate::frame::current();
    let keys = copies.each_ref().map(key);
    let targets = found.targets.map(|t| t as usize);
    let title = targets[slot];
    let mut log = log().lock().unwrap_or_else(|e| e.into_inner());
    let events = log.trace(list, keys[slot], title, submitted.is_some());
    let age = events.0.map(|r| frame.saturating_sub(r.frame));
    let bound_elsewhere = events
        .0
        .and_then(|r| r.bind)
        .is_some_and(|b| b.2 != targets);
    let (identity, reason) = classify(title, keys[slot], events);
    let counts = &mut log.counts;
    counts.source[usize::from(submitted.is_some())] += 1;
    counts.slot[slot] += 1;
    counts.identity[identity] += 1;
    counts.reason[reason] += 1;
    counts.unprotected_before_pick += u64::from(!found.before_pick.contains(&title));
    let samples = counts.source.iter().sum::<u64>();
    drop(log);
    let failures = FAILURES.fetch_add(1, Relaxed);
    if failures < 2 || samples == 1 || samples % 128 == 0 {
        tracing::info!(frame, list, slot, ?submitted, ?targets, ?keys, bound = ?found.bound, before_pick = ?found.before_pick, own = found.own,
            identity, reason, ?age, bound_elsewhere, matched = ?events.0, nearby = ?events.1, "C3HUNT RR layout miss");
    }
}

pub(super) fn ready(list: &HostList, found: &Guides, copies: &[Arc<HostTexture>; 3]) {
    if !enabled() {
        return;
    }
    static READY: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    let failures = FAILURES.swap(0, Relaxed);
    if failures == 0 && READY.swap(true, Relaxed) {
        return;
    }
    let list = std::ptr::from_ref(list) as usize;
    let targets = found.targets.map(|t| t as usize);
    let keys = copies.each_ref().map(key);
    let latest = {
        let log = log().lock().unwrap_or_else(|e| e.into_inner());
        [0, 1, 2].map(|i| log.trace(list, keys[i], targets[i], false).1)
    };
    tracing::info!(frame = crate::frame::current(), failures, list, ?targets, ?keys, bound = ?found.bound, before_pick = ?found.before_pick, ?latest,
        "C3HUNT RR layouts ready");
}

pub(super) fn say(missed: u64) {
    if !enabled() {
        return;
    }
    let c = std::mem::take(&mut log().lock().unwrap_or_else(|e| e.into_inner()).counts);
    let dropped = DROPPED.swap(0, Relaxed);
    let checked = [c.source.as_slice(), &c.slot, &c.identity, &c.reason]
        .iter()
        .all(|part| part.iter().sum::<u64>() == missed)
        && c.unprotected_before_pick <= missed
        && c.kept <= c.releases;
    let retained = crate::gbuffer::OWN_RETAINED.swap(0, Relaxed);
    tracing::info!(missed, checked, dropped, retained, local_submitted = ?c.source, slot = ?c.slot, identity = ?c.identity, reason = ?c.reason,
        unprotected_before_pick = c.unprotected_before_pick, releases = c.releases, kept = c.kept, submissions = c.submissions,
        "C3HUNT RR layouts: identity [same,otherTitle,otherListOrOrder,otherCopy,unknown] reason [unknown,kept,discard,alreadyUndefined,unprotected,unexpected]");
}

#[cfg(test)]
mod tests {
    use super::*;
    const KEY: Key = (2, 20);

    #[test]
    fn layoutwatch_matches_submitted_order_and_copy() {
        let mut log = Log::default();
        let base = Release {
            title: 23,
            copy: KEY,
            list: 8,
            layout: [3, UNDEFINED],
            ..Release::default()
        };
        log.push(Event::Recorded(base));
        log.push(Event::Recorded(Release {
            list: 9,
            title: 33,
            discard: true,
            ..base
        }));
        log.push(Event::Submitted(8, KEY, base.sub));
        log.push(Event::Recorded(Release {
            copy: (3, 20),
            ..base
        }));
        let here = log.trace(9, KEY, 23, false);
        assert_eq!(classify(23, KEY, here), (1, 2));
        let there = log.trace(9, KEY, 23, true);
        assert_eq!(classify(23, KEY, there), (0, 4));
        assert_eq!(classify(23, KEY, log.trace(10, KEY, 23, false)), (3, 0));
        assert_eq!(
            classify(23, (3, 20), log.trace(8, (3, 20), 23, true)),
            (2, 0)
        );
    }

    #[test]
    fn layoutwatch_records_the_protected_release_and_expires_old_evidence() {
        let mut log = Log::default();
        let base = Release {
            title: 11,
            copy: KEY,
            list: 8,
            layout: [3, 1],
            protected: [11, 12, 13],
            ..Release::default()
        };
        log.push(Event::Recorded(base));
        assert_eq!(classify(11, KEY, log.trace(8, KEY, 11, false)), (0, 1));
        log.push(Event::Recorded(Release {
            layout: [UNDEFINED; 2],
            ..base
        }));
        assert_eq!(classify(11, KEY, log.trace(8, KEY, 11, false)), (0, 3));
        for _ in 0..KEPT {
            log.push(Event::Submitted(9, (9, 90), [0; 6]));
        }
        assert_eq!(log.events.len(), KEPT);
        assert_eq!(classify(11, KEY, log.trace(8, KEY, 11, false)), (4, 0));
    }
}
