//! CGBJ C3BV: only what changed of a buffer object goes up at its unlock
//! (cut `diff`, `crate::sixty::CUT_DIFF`). After bandaid's
//! `LARP_BUFOBJ_DIFF` and `LARP_BUFOBJ_DIFF_WATCH` (github.com/dasidk/bandaid,
//! `crates/larp-gpu/src/shadow.rs` and `watch.rs`, GPL-3.0-or-later).
//! docs/topics/bv-ports.md.
//!
//! The title locks whole objects and changes little of them. At a close (and
//! at a submission that uses an object under an open lock,
//! [`super::object_written`]) the object's bytes are read as before, but
//! compared with those that last went up, and only the blocks of [`BLOCK`]
//! bytes that differ go up.
//!
//! **What is kept** is the bytes themselves ([`Last`]), not a hash of them:
//! two blocks that differ are never taken for the same, and what goes up is
//! taken from what is kept, so the two cannot part. It costs the objects'
//! bytes in the PC's memory, [`MOST`] at most for all of them; past that an
//! object goes up whole, as before. An object closed once keeps nothing.
//!
//! **When it stands** ([`Last::now`]): while each upload of the copy since was
//! made here. All of a copy's uploads after its first are made by
//! [`super::object_written`], under the lock of what is kept: one that goes the
//! way of before (the cut is off, or no way below fits) clears the mark, and the
//! next sends the object whole again and keeps it. So the cut may change at any
//! time. A copy that is made again is another [`Shadow`] and keeps nothing yet.
//! The card writes a copy only for a list that declared it (shader writes, a
//! copy's destination), and that takes the object out of the class before the
//! list can be sent; the class is looked at under the lock the uploads wait
//! behind, so an object still in it goes up ahead of any such list, and one out
//! of it goes up whole, as before. An upload once queued is always sent (a
//! submission that cannot be ends the run).
//!
//! **What the card reads** is as before: the uploads go the way they went, on
//! the copy queue in the order they were made, ahead of the next submission.
//! The bytes not sent are those the copy holds, so a list that runs meanwhile
//! reads the same from either. Bytes that change again while the upload that
//! brings them still waits are put into that upload ([`place`]), so no two
//! uploads of one copy that wait together write the same byte (each such pair
//! would cost a list of its own, `crate::host` `copy_runs`).
//!
//! **The write watch** ([`named`]): of a large object the kernel says which
//! pages were written, and only those are read, where that costs less than
//! reading ([`pays`]). It is trusted as it is for every other copy of title
//! memory, and what it need not see (a device's or the kernel's writes into the
//! object, a change of its mapping) makes the next close read everything
//! (`crate::bufobj::Object::told`). One close in [`PROBE`] reads the rest too: a
//! change there that the watch does not name either is a write it missed, which
//! ends its use for the run and is said.

use std::cell::RefCell;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed, Ordering::Release};
use std::sync::{Arc, Mutex, Once};
use std::time::Instant;

use super::{OWNED_SENDS, OWNED_WAITING, OwnedSend, Shadow, Upload, owned_upload};
use crate::bufobj::Object;
use crate::sixty::{CUT_DIFF, cut, cut_asked};
use crate::threadset::Held;

/// What is compared, and goes up, together.
const BLOCK: usize = 256;
/// The kernel's page: what is compared first.
const PAGE: usize = 4096;
/// Read at a time: it stays in the processor's own cache until compared.
const CHUNK: usize = 32 << 10;
/// Changed blocks with fewer bytes than this between them go up as one: a copy
/// more costs the submitting thread about as much as those bytes cost the bus.
const BRIDGE: usize = 8 << 10;
/// The copies a close makes at most: the last brings the rest.
const SPANS: usize = 16;
/// Closes in a row that find more than half changed before the object goes up
/// as before, and for how many closes it then does.
const MUCH: u32 = 4;
const REST: u32 = 32;
/// The bytes kept of all objects at most.
const MOST: u64 = 256 << 20;
/// The watch is asked for objects of more pages than this, one that did not
/// pay again only after so many closes.
const WATCH_LEAST: usize = 128;
const WATCH_REST: u32 = 64;
/// One close in this many that go by the watch reads the rest too.
const PROBE: u32 = 64;
/// [`Last::since`] of memory that has no write watch.
const NOT_WATCHED: u64 = u64::MAX;

/// Bytes kept now, and the objects they are of.
static KEPT: [AtomicU64; 2] = [const { AtomicU64::new(0) }; 2];
/// The watch missed a write ([`PROBE`]): not asked again in this run.
static BLIND: AtomicBool = AtomicBool::new(false);

/// What a buffer object's copy was last sent.
#[derive(Default)]
pub(super) struct Last {
    /// The object's bytes; empty until its second close.
    bytes: Vec<u8>,
    /// The copy holds `bytes` once the uploads queued so far have run.
    now: bool,
    /// It was closed before.
    closed: bool,
    /// Closes in a row that found more than half of it changed.
    much: u32,
    /// Closes it still goes up as before.
    rest: u32,
    /// The write watch's asking since which `bytes` is behind by what the
    /// watch names (`crate::watch::dirty_pages`); 0: not asked yet.
    since: u64,
    /// Closes it is not asked at.
    watch_rest: u32,
    /// Closes that went by it.
    narrowed: u32,
    /// `Object::told` as of the last reading.
    told: u64,
}

impl Last {
    /// Room for `len` bytes, if they are kept already or may be.
    fn room(&mut self, len: usize) -> bool {
        if self.bytes.len() == len {
            return true;
        }
        if KEPT[0].fetch_add(len as u64, Relaxed) + len as u64 > MOST {
            KEPT[0].fetch_sub(len as u64, Relaxed);
            return false;
        }
        KEPT[1].fetch_add(1, Relaxed);
        self.bytes = vec![0; len];
        true
    }
}

impl Drop for Last {
    fn drop(&mut self) {
        if !self.bytes.is_empty() {
            KEPT[0].fetch_sub(self.bytes.len() as u64, Relaxed);
            KEPT[1].fetch_sub(1, Relaxed);
        }
    }
}

/// What a new copy of a buffer object begins with: nothing in a run that asks
/// for the cut in no pass, for a copy the CPU writes in place (`direct`), and in
/// a diagnostics build, whose check hashes each object whole as it goes up.
pub(super) fn begun(direct: bool) -> Option<Mutex<Last>> {
    if direct || cfg!(feature = "diagnostics") || !cut_asked(CUT_DIFF) {
        return None;
    }
    static ONCE: Once = Once::new();
    ONCE.call_once(|| crate::threadset::each_step(line));
    Some(Mutex::default())
}

/// How a close's bytes went up.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(usize)]
enum Way {
    /// Nothing differed.
    Same,
    /// The blocks that differed.
    Part,
    /// Whole: more than half differed.
    Much,
    /// Whole, and kept from now on.
    Kept,
    /// Whole, as before: the cut is off;
    Off,
    /// the object is out of the class;
    Left,
    /// its first close;
    First,
    /// much of it changes each time;
    Rest,
    /// no room to keep it;
    Room,
    /// a page of it cannot be read, or there is no upload memory.
    Failed,
}
const WAYS: usize = 10;

/// What a close did.
struct Did {
    way: Way,
    /// Bytes read and compared, and bytes that went up; of those, bytes put
    /// into uploads that waited already.
    compared: usize,
    sent: usize,
    patched: usize,
    /// Copies queued.
    copies: usize,
    /// The write watch said what to read.
    narrowed: bool,
    /// Blocks it did not name.
    missed: usize,
}

impl Did {
    fn of(way: Way, compared: usize, sent: usize) -> Did {
        Did { way, compared, sent, patched: 0, copies: 0, narrowed: false, missed: 0 }
    }
}

/// A write lock on `object`, whose copy is `shadow`, closed, or a list that
/// uses it under an open one is being submitted: its bytes go up.
pub(super) fn written(shadow: &Arc<Shadow>, object: &Object) {
    let Some(last) = &shadow.last else {
        owned_upload(shadow, Upload::Written);
        return;
    };
    let began = Instant::now();
    // One reading and queuing of an object at a time: a later upload holds
    // later bytes. (Taken before `OWNED_SENDS`, never with it held.)
    let mut last = last.lock().unwrap_or_else(|e| e.into_inner());
    let did = close(shadow, object, &mut last);
    drop(last);
    count(&did, shadow.len, began.elapsed().as_micros() as u64);
}

/// [`written`] with what was last sent.
fn close(shadow: &Arc<Shadow>, object: &Object, last: &mut Last) -> Did {
    let (start, len) = (shadow.start as usize, shadow.len as usize);
    let as_before = |last: &mut Last, way: Way, compared: usize| {
        last.now = false;
        owned_upload(shadow, Upload::Written);
        Did::of(way, compared, len)
    };
    if !cut(CUT_DIFF) {
        return as_before(last, Way::Off, 0);
    }
    if !object.in_class() {
        return as_before(last, Way::Left, 0);
    }
    if !last.closed {
        last.closed = true;
        return as_before(last, Way::First, 0);
    }
    if last.rest > 0 {
        last.rest -= 1;
        return as_before(last, Way::Rest, 0);
    }
    // (Before the reading: what is told of from here on is read next time.)
    let told = object.told();
    if !last.now {
        if !last.room(len) {
            return as_before(last, Way::Room, 0);
        }
        last.told = told;
        if !crate::host::read_title(start as *const u8, &mut last.bytes) {
            return as_before(last, Way::Failed, len);
        }
        let Some((patched, copies)) = queue(shadow, object, &last.bytes, &[(0, len)]) else {
            return as_before(last, Way::Failed, len);
        };
        last.now = true;
        crate::bufobj::sent_part(len as u64);
        return Did { patched, copies, ..Did::of(Way::Kept, 0, len) };
    }
    // Until all is queued `bytes` is not what the copy will hold.
    last.now = false;
    let named = if told == last.told { named(start, last) } else { None };
    last.told = told;
    let read = |at: usize, into: &mut [u8]| crate::host::read_title((start + at) as *const u8, into);
    let all = [(0, len)];
    let mut spans = Vec::new();
    let Some(mut compared) = compare(&mut last.bytes, named.as_deref().unwrap_or(&all), read, &mut spans) else {
        return as_before(last, Way::Failed, len);
    };
    let mut missed = 0;
    if named.is_some() {
        last.narrowed = last.narrowed.wrapping_add(1);
        if last.narrowed.is_multiple_of(PROBE) && !object.lock_open() {
            let mut outside = Vec::new();
            let Some(more) = compare(&mut last.bytes, &all, read, &mut outside) else {
                return as_before(last, Way::Failed, len);
            };
            compared += more;
            if !outside.is_empty() {
                // (A device's or the kernel's write meanwhile is told of, not watched.)
                missed = if object.told() == told { not_named(start, last, &outside) } else { 0 };
                spans.append(&mut outside);
                spans = joined(spans);
            }
        }
    }
    let changed: usize = spans.iter().map(|s| s.1 - s.0).sum();
    let way = if changed == 0 {
        Way::Same
    } else if changed * 2 > len {
        Way::Much
    } else {
        Way::Part
    };
    if way == Way::Much {
        spans = all.to_vec();
        last.much += 1;
        if last.much >= MUCH {
            (last.much, last.rest) = (0, REST);
        }
    } else {
        last.much = 0;
    }
    let (patched, copies) = if spans.is_empty() {
        if !object.in_class() {
            // It left meanwhile: a list may have written the copy.
            return as_before(last, Way::Left, compared);
        }
        (0, 0)
    } else {
        match queue(shadow, object, &last.bytes, &spans) {
            Some(put) => put,
            None => return as_before(last, Way::Failed, len),
        }
    };
    last.now = true;
    let sent = spans.iter().map(|s| s.1 - s.0).sum::<usize>();
    crate::bufobj::sent_part(sent as u64);
    Did { patched, copies, narrowed: named.is_some(), missed, ..Did::of(way, compared, sent) }
}

/// Whether asking the watch costs less than reading: an asking that finds
/// pages written costs 30-70 microseconds (`crate::watch`), and the title's
/// next write of each page found a fault; reading and comparing a page takes
/// about 0.4.
fn pays(pages: usize, written: usize) -> bool {
    pages > WATCH_LEAST + 2 * written
}

/// Where the write watch says that the object at `start` was written since its
/// bytes were last read, in bytes from its start. `None`: read all of it (it is
/// not asked, has no answer for this memory, or begins now).
fn named(start: usize, last: &mut Last) -> Option<Vec<(usize, usize)>> {
    let pages = last.bytes.len() / PAGE;
    if !pays(pages, 0) || last.since == NOT_WATCHED || BLIND.load(Relaxed) {
        return None;
    }
    if last.watch_rest > 0 {
        last.watch_rest -= 1;
        return None;
    }
    let since = last.since;
    let Some((now, spans)) = crate::watch::dirty_pages(start, last.bytes.len(), since) else {
        last.since = NOT_WATCHED;
        return None;
    };
    // (Asked before the reading: a write that comes after is named next time.)
    last.since = now;
    if since == 0 {
        return None;
    }
    let written: usize = spans.iter().map(|s| (s.1 - s.0).div_ceil(PAGE)).sum();
    if !pays(pages, written) {
        last.watch_rest = WATCH_REST;
    }
    Some(spans)
}

/// Of the changes `outside` what the watch had named, those it does not name
/// now either: not written while this close read, so missed. The next asking
/// names all since `last.since` again.
fn not_named(start: usize, last: &Last, outside: &[(usize, usize)]) -> usize {
    let again = crate::watch::dirty_pages(start, last.bytes.len(), last.since).map_or_else(Vec::new, |a| a.1);
    let missed = outside.iter().filter(|o| !again.iter().any(|n| n.0 <= o.0 && o.0 < n.1)).count();
    if missed > 0 && !BLIND.swap(true, Relaxed) {
        tracing::warn!(
            start = format_args!("{start:#x}"),
            len = last.bytes.len(),
            at = format_args!("{:#x}", outside[0].0),
            missed,
            "buffer objects: bytes of an object changed that the write watch did not name; its objects are read whole \
             from now on (said once)"
        );
    }
    missed
}

/// Reads `ranges` of the object (in order, apart) and compares them with
/// `kept`: what differs is kept from now on, and named in `spans`. The bytes
/// read; `None` if a page could not be (`kept` is then of no use).
fn compare(
    kept: &mut [u8],
    ranges: &[(usize, usize)],
    read: impl Fn(usize, &mut [u8]) -> bool,
    spans: &mut Vec<(usize, usize)>,
) -> Option<usize> {
    thread_local! {
        static ROOM: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
    }
    ROOM.with_borrow_mut(|room| {
        room.resize(CHUNK, 0);
        let len = kept.len();
        let (mut bytes, mut done) = (0, 0);
        for &(from, to) in ranges {
            // Whole blocks, and none twice.
            let mut at = (from / BLOCK * BLOCK).max(done);
            let end = to.next_multiple_of(BLOCK).min(len);
            while at < end {
                let n = CHUNK.min(end - at);
                if !read(at, &mut room[..n]) {
                    return None;
                }
                for (i, (now, was)) in room[..n].chunks(PAGE).zip(kept[at..at + n].chunks_mut(PAGE)).enumerate() {
                    if *now == *was {
                        continue;
                    }
                    for (k, (now, was)) in now.chunks(BLOCK).zip(was.chunks_mut(BLOCK)).enumerate() {
                        if *now != *was {
                            was.copy_from_slice(now);
                            let from = at + i * PAGE + k * BLOCK;
                            add(spans, from, from + now.len());
                        }
                    }
                }
                bytes += n;
                at += n;
            }
            done = done.max(end);
        }
        Some(bytes)
    })
}

/// `[from, to)`, which begins after the last of `spans` does, goes with them:
/// into the last if that is near or they are [`SPANS`] already.
fn add(spans: &mut Vec<(usize, usize)>, from: usize, to: usize) {
    let full = spans.len() >= SPANS;
    match spans.last_mut() {
        Some(last) if full || from <= last.1 + BRIDGE => last.1 = last.1.max(to),
        _ => spans.push((from, to)),
    }
}

/// `spans` in order, as [`add`] puts them together.
fn joined(mut spans: Vec<(usize, usize)>) -> Vec<(usize, usize)> {
    spans.sort_unstable();
    let mut out = Vec::new();
    for (from, to) in spans {
        add(&mut out, from, to);
    }
    out
}

/// An upload of the copy that waits for a submission: the bytes `[at, end)` it
/// brings, and where the CPU maps them (0: they are not to be written).
struct Waits {
    at: usize,
    end: usize,
    map: usize,
}

/// Where `spans` go, given the uploads of the same copy that wait, in their
/// order: into those that bring the bytes already (its place among them, from,
/// to), the last first, as it is the one whose bytes stay; and what none
/// brings, which is queued behind them.
fn place(waits: &[Waits], spans: &[(usize, usize)]) -> (Vec<(usize, usize, usize)>, Vec<(usize, usize)>) {
    let (mut into, mut rest) = (Vec::new(), spans.to_vec());
    for (i, w) in waits.iter().enumerate().rev() {
        if w.map == 0 {
            // (What is before it is under it.)
            break;
        }
        let mut left = Vec::with_capacity(rest.len());
        for (from, to) in rest {
            let (a, b) = (from.max(w.at), to.min(w.end));
            if a >= b {
                left.push((from, to));
                continue;
            }
            into.push((i, a, b));
            if from < a {
                left.push((from, a));
            }
            if b < to {
                left.push((b, to));
            }
        }
        rest = left;
    }
    (into, rest)
}

/// Writes bytes `[from, to)` of `bytes` to `map`.
///
/// # Safety
/// `map` is the CPU's mapping of as many bytes of upload memory, ours to write.
unsafe fn put(bytes: &[u8], from: usize, to: usize, map: usize) {
    // SAFETY: the caller's; the source is a slice of as many bytes.
    unsafe { std::ptr::copy_nonoverlapping(bytes[from..to].as_ptr(), map as *mut u8, to - from) };
}

/// `spans` of `bytes`, what the object holds now, go up to `shadow` ahead of the
/// next submission: into the uploads of it that wait, else as uploads of their
/// own. The bytes put into those that waited, and the uploads added. An object
/// that has left the class goes whole. `None`: no upload memory could be made,
/// and nothing was done.
fn queue(shadow: &Arc<Shadow>, object: &Object, bytes: &[u8], spans: &[(usize, usize)]) -> Option<(usize, usize)> {
    let whole = [(0, bytes.len())];
    // (Dropped with the lock let go, `crate::staging`.)
    let mut made: Option<crate::staging::Made> = None;
    loop {
        let mut waiting = OWNED_SENDS.lock().unwrap_or_else(|e| e.into_inner());
        let sends = &mut *waiting;
        let spans: &[(usize, usize)] = if object.in_class() { spans } else { &whole };
        let waits: Vec<Waits> = sends
            .sends
            .iter()
            .filter(|s| Arc::ptr_eq(&s.copy, shadow))
            .map(|s| Waits { at: s.at as usize, end: (s.at + s.len) as usize, map: s.map })
            .collect();
        let (into, fresh) = place(&waits, spans);
        let room: usize = fresh.iter().map(|s| (s.1 - s.0).next_multiple_of(16)).sum();
        let piece = if room == 0 {
            None
        } else {
            match sends.staging.cut_from(room as u64, &mut made) {
                Ok(piece) => Some(piece),
                Err(want) => {
                    drop(waiting);
                    drop(made.take());
                    made = Some(want.make()?);
                    continue;
                }
            }
        };
        let mut patched = 0;
        for &(i, from, to) in &into {
            let w = &waits[i];
            // SAFETY: inside the piece that upload was cut, which the card
            // reads only once a submission has taken it, under this lock.
            unsafe { put(bytes, from, to, w.map + (from - w.at)) };
            patched += to - from;
        }
        if let Some(crate::staging::Piece { buffer, offset, data, arena }) = piece {
            let mut at = 0;
            for &(from, to) in &fresh {
                let map = data as usize + at;
                // SAFETY: inside the piece just cut, of `room` bytes.
                unsafe { put(bytes, from, to, map) };
                sends.sends.push(OwnedSend {
                    copy: shadow.clone(),
                    upload: buffer.clone(),
                    offset: offset + at as u64,
                    at: from as u64,
                    len: (to - from) as u64,
                    map,
                    arena,
                });
                at += (to - from).next_multiple_of(16);
            }
            OWNED_WAITING.store(true, Release);
        }
        return Some((patched, fresh.len()));
    }
}

/// Since the last line.
#[derive(Clone, Copy)]
struct Counts {
    /// By [`Way`]: closes, their objects' bytes.
    by: [[u64; 2]; WAYS],
    compared: u64,
    sent: u64,
    patched: u64,
    copies: u64,
    narrowed: u64,
    missed: u64,
    us: u64,
    most_us: u64,
}

const NONE: Counts = Counts {
    by: [[0; 2]; WAYS],
    compared: 0,
    sent: 0,
    patched: 0,
    copies: 0,
    narrowed: 0,
    missed: 0,
    us: 0,
    most_us: 0,
};
static COUNTS: Mutex<Counts> = Mutex::new(NONE);

/// A close of an object of `len` bytes is done (about a hundred a frame).
fn count(did: &Did, len: u64, us: u64) {
    let mut c = COUNTS.lock().unwrap_or_else(|e| e.into_inner());
    let by = &mut c.by[did.way as usize];
    by[0] += 1;
    by[1] += len;
    c.compared += did.compared as u64;
    c.sent += did.sent as u64;
    c.patched += did.patched as u64;
    c.copies += did.copies as u64;
    c.narrowed += u64::from(did.narrowed);
    c.missed += did.missed as u64;
    c.us += us;
    c.most_us = c.most_us.max(us);
}

fn line() {
    static HELD: Held = Held::new();
    static FRAMES: AtomicU64 = AtomicU64::new(0);
    let on = HELD.over(CUT_DIFF);
    let now = crate::queue::presented();
    let frames = now.saturating_sub(FRAMES.swap(now, Relaxed));
    let c = std::mem::replace(&mut *COUNTS.lock().unwrap_or_else(|e| e.into_inner()), NONE);
    let closes: u64 = c.by.iter().map(|w| w[0]).sum();
    let asked: u64 = c.by.iter().map(|w| w[1]).sum();
    let n = |way: Way| c.by[way as usize][0];
    // Whole is whole, and what is not costs less than half; with the cut off
    // every close goes the way of before.
    let whole = asked - c.by[Way::Same as usize][1] - c.by[Way::Part as usize][1];
    let ok = c.sent >= whole
        && c.sent - whole <= c.by[Way::Part as usize][1] / 2
        && c.missed == 0
        && (on != "0" || n(Way::Off) * 20 >= closes * 19);
    let mb = |b: u64| b as f64 / 1e6;
    tracing::info!(
        target: "larp_gpu::dropit",
        "c3bv diff: cut={on} frames={frames} closes={closes} asked={:.1}MB compared={:.1}MB sent={:.1}MB copies={} \
         patched={:.2}MB same={} part={} much={} kept={} whole(off={} left={} first={} rest={} room={} failed={}) \
         by_watch={} missed={} held={:.1}MB/{} ms={:.2} most_us={} check={}",
        mb(asked),
        mb(c.compared),
        mb(c.sent),
        c.copies,
        mb(c.patched),
        n(Way::Same),
        n(Way::Part),
        n(Way::Much),
        n(Way::Kept),
        n(Way::Off),
        n(Way::Left),
        n(Way::First),
        n(Way::Rest),
        n(Way::Room),
        n(Way::Failed),
        c.narrowed,
        c.missed,
        mb(KEPT[0].load(Relaxed)),
        KEPT[1].load(Relaxed),
        c.us as f64 / 1e3,
        c.most_us,
        if ok { "ok" } else { "off" },
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The same numbers over and over.
    fn random(state: &mut u64) -> usize {
        *state = state.wrapping_mul(0x5851_f42d_4c95_7f2d).wrapping_add(0x1405_7b7e_f767_814f);
        (*state >> 33) as usize
    }

    fn all_of(title: &[u8]) -> impl Fn(usize, &mut [u8]) -> bool + '_ {
        move |at, into| {
            into.copy_from_slice(&title[at..at + into.len()]);
            true
        }
    }

    #[test]
    fn a_change_is_named_by_its_block_and_kept() {
        let mut title = vec![0u8; 3 * CHUNK + 100];
        let mut kept = title.clone();
        let len = title.len();
        // The last byte of a block, the first of a chunk, the last of all.
        for at in [BLOCK - 1, 2 * CHUNK, len - 1] {
            title[at] ^= 1;
        }
        let mut spans = Vec::new();
        assert_eq!(compare(&mut kept, &[(0, len)], all_of(&title), &mut spans), Some(len));
        assert_eq!(spans, [(0, BLOCK), (2 * CHUNK, 2 * CHUNK + BLOCK), (3 * CHUNK, len)]);
        assert_eq!(kept, title);
        spans.clear();
        assert_eq!(compare(&mut kept, &[(0, len)], all_of(&title), &mut spans), Some(len));
        assert!(spans.is_empty(), "nothing differs now");
    }

    #[test]
    fn only_the_ranges_asked_are_read_and_no_block_twice() {
        let title = vec![7u8; 64 << 10];
        let mut kept = vec![0u8; title.len()];
        let mut spans = Vec::new();
        // Off their blocks, the second begins in the block the first ends in.
        let ranges = [(300, 1000), (1010, 1030), (40_000, 40_001)];
        assert_eq!(compare(&mut kept, &ranges, all_of(&title), &mut spans), Some(1024 - 256 + 256 + 256));
        assert_eq!(spans, [(256, 1280), (39_936, 40_192)]);
        let read = |at: usize| (256..1280).contains(&at) || (39_936..40_192).contains(&at);
        assert!(kept.iter().enumerate().all(|(at, &b)| b == if read(at) { 7 } else { 0 }));
    }

    #[test]
    fn a_page_that_cannot_be_read_ends_the_comparing() {
        let mut kept = vec![0u8; 2 * CHUNK];
        let mut spans = Vec::new();
        assert_eq!(compare(&mut kept, &[(0, 2 * CHUNK)], |at, _| at == 0, &mut spans), None);
    }

    #[test]
    fn near_changes_go_up_as_one_and_never_more_than_the_most_copies() {
        let mut spans = Vec::new();
        add(&mut spans, 0, 256);
        add(&mut spans, 256 + BRIDGE, 512 + BRIDGE);
        assert_eq!(spans, [(0, 512 + BRIDGE)]);
        add(&mut spans, 1024 + 2 * BRIDGE, 1280 + 2 * BRIDGE);
        assert_eq!(spans.len(), 2);
        for i in 2..100 {
            add(&mut spans, i << 20, (i << 20) + 256);
        }
        assert_eq!(spans.len(), SPANS);
        assert_eq!(spans.last().unwrap().1, (99 << 20) + 256, "the last brings the rest");
        assert_eq!(joined(vec![(1 << 20, 2 << 20), (0, 256), (1 << 19, 3 << 19)]), [(0, 256), (1 << 19, 2 << 20)]);
    }

    /// A copy on the card and its uploads that wait, each with its memory.
    struct Card {
        copy: Vec<u8>,
        waiting: Vec<(usize, Vec<u8>, bool)>,
    }

    impl Card {
        /// As [`queue`] does it.
        fn queue(&mut self, bytes: &[u8], spans: &[(usize, usize)]) {
            let waits: Vec<Waits> = self
                .waiting
                .iter_mut()
                .map(|(at, bytes, open)| Waits {
                    at: *at,
                    end: *at + bytes.len(),
                    map: if *open { bytes.as_mut_ptr() as usize } else { 0 },
                })
                .collect();
            let (into, fresh) = place(&waits, spans);
            for &(i, from, to) in &into {
                let w = &waits[i];
                assert!(w.at <= from && from < to && to <= w.end);
                // SAFETY: inside that upload's memory, as just checked.
                unsafe { put(bytes, from, to, w.map + (from - w.at)) };
            }
            for &(from, to) in &fresh {
                self.waiting.push((from, bytes[from..to].to_vec(), true));
            }
        }

        /// A submission takes them: they run in their order.
        fn submit(&mut self) {
            for (i, a) in self.waiting.iter().enumerate() {
                for b in &self.waiting[i + 1..] {
                    let apart = a.0 + a.1.len() <= b.0 || b.0 + b.1.len() <= a.0;
                    assert!(apart || !a.2, "two uploads that wait together write the same bytes");
                }
            }
            for (at, bytes, _) in self.waiting.drain(..) {
                self.copy[at..at + bytes.len()].copy_from_slice(&bytes);
            }
        }
    }

    /// Objects of many lengths written at random, closed, and submitted now and
    /// then: each submission finds in the copy what a whole upload at every
    /// close would have left there.
    #[test]
    fn the_copy_holds_at_each_submission_what_whole_uploads_leave() {
        let mut state = 3u64;
        for len in [1, 255, 256, 257, 4096, 5000, CHUNK, CHUNK + 1, 200_003, 1 << 20] {
            let mut title: Vec<u8> = (0..len).map(|_| random(&mut state) as u8).collect();
            // The card holds the copy's zeros; its first upload waits, as a
            // clearing of a standing piece does (not to be written).
            let mut card = Card { copy: vec![0xee; len], waiting: vec![(0, vec![0; len], false)] };
            let mut kept = title.clone();
            card.queue(&kept, &[(0, len)]);
            for _ in 0..200 {
                for _ in 0..random(&mut state) % 6 {
                    let at = random(&mut state) % len;
                    let n = (1 + random(&mut state) % 700).min(len - at);
                    let to = random(&mut state) as u8;
                    title[at..at + n].fill(to);
                }
                let mut spans = Vec::new();
                compare(&mut kept, &[(0, len)], all_of(&title), &mut spans).unwrap();
                assert!(spans.len() <= SPANS && spans.windows(2).all(|w| w[0].1 < w[1].0));
                assert!(spans.iter().all(|s| s.0 < s.1 && s.1 <= len));
                card.queue(&kept, &spans);
                assert_eq!(kept, title);
                if random(&mut state).is_multiple_of(3) {
                    card.submit();
                    assert_eq!(card.copy, title, "an object of {len} bytes");
                }
            }
        }
    }

    #[test]
    fn bytes_that_change_again_go_into_the_upload_that_waits() {
        let bytes = [0u8; 1];
        let map = bytes.as_ptr() as usize;
        // The first is not to be written (a clearing), the two after it are.
        let waits = [(0, 1000, 0), (100, 300, map), (500, 600, map)].map(|(at, end, map)| Waits { at, end, map });
        // Before, over and after the two.
        let (mut into, rest) = place(&waits, &[(0, 200), (250, 550), (900, 950)]);
        into.sort_unstable();
        assert_eq!(into, [(1, 100, 200), (1, 250, 300), (2, 500, 550)]);
        assert_eq!(rest, [(0, 100), (300, 500), (900, 950)]);
    }

    #[test]
    fn the_watch_is_asked_only_where_it_saves_reading() {
        assert!(!pays(WATCH_LEAST, 0), "half a megabyte is read sooner");
        assert!(pays(WATCH_LEAST + 1, 0));
        assert!(pays(1000, 400) && !pays(1000, 500), "not where much was written");
    }

    /// The write watch on memory of its own: what was written since an asking,
    /// though another copy of the same memory asked, and so cleared it, between.
    #[test]
    fn the_watch_names_every_page_written_since_the_asking() {
        use windows_sys::Win32::System::Memory::{
            MEM_COMMIT, MEM_RELEASE, MEM_RESERVE, PAGE_READWRITE, VirtualAlloc, VirtualFree,
        };
        const MEM_WRITE_WATCH: u32 = 0x20_0000;
        const LEN: usize = 1 << 20;
        let kind = MEM_RESERVE | MEM_COMMIT | MEM_WRITE_WATCH;
        // SAFETY: a new reservation.
        let base = unsafe { VirtualAlloc(std::ptr::null(), LEN, kind, PAGE_READWRITE) };
        assert!(!base.is_null());
        // SAFETY: inside it.
        let write = |at: usize| unsafe { base.cast::<u8>().add(at).write_volatile(1) };
        // The object begins and ends inside a page.
        let (start, len) = (base as usize + 256, LEN - 512);
        write(5000);
        let (first, spans) = crate::watch::dirty_pages(start, len, 0).expect("watched");
        assert!(first > 0 && spans.is_empty(), "the first asking begins");
        write(256);
        write(300_000);
        let (second, spans) = crate::watch::dirty_pages(start, len, first).expect("watched");
        let page = 300_000 / PAGE * PAGE - 256;
        assert_eq!((second > first, spans), (true, vec![(0, PAGE - 256), (page, page + PAGE)]));
        // Another's asking takes the kernel's marks; the journal has its pages.
        write(200_000);
        crate::watch::writes(base as usize, base as usize + LEN).expect("watched");
        write(700_000);
        let (third, spans) = crate::watch::dirty_pages(start, len, second).expect("watched");
        let theirs = 200_000 / crate::watch::PAGE * crate::watch::PAGE - 256;
        let ours = 700_000 / PAGE * PAGE - 256;
        assert_eq!(spans, [(theirs, theirs + crate::watch::PAGE), (ours, ours + PAGE)]);
        // An asking that was not acted on: the same pages again.
        let (_, spans) = crate::watch::dirty_pages(start, len, second).expect("watched");
        assert_eq!(spans.len(), 2);
        assert!(spans.iter().all(|s| s.1 - s.0 == crate::watch::PAGE), "by the journal's pages: {spans:?}");
        let (_, spans) = crate::watch::dirty_pages(start, len, third).expect("watched");
        assert!(spans.is_empty(), "{spans:?}");
        // SAFETY: the reservation above, named by nothing any more.
        unsafe { VirtualFree(base, 0, MEM_RELEASE) };
        // Memory of no such reservation has no answer.
        let plain = vec![0u8; 64 << 10];
        assert!(crate::watch::dirty_pages(plain.as_ptr() as usize, plain.len(), 1).is_none());
    }
}
