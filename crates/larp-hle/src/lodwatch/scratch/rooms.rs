//! C3HUNT: compare a complete, explicitly requested SLOD dictionary at night. No stored
//! addresses, no writes into title inputs. Only the local columns for this job can change.

use super::{Pack, bytes, entity, loaded, pointer, sky};
pub(super) use crate::windowlod::{columns::{Aligned, BATCH}, resident::powered};
use crate::windowlod::resident::word;
#[cfg(test)]
use crate::windowlod::columns::rebase;
use larp_gpu::trial::{self, Name};
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::sync::{Mutex, OnceLock};

const LIMIT: usize = 32;
static READY: OnceLock<Plan> = OnceLock::new();
static COLLECT: Mutex<Option<Plan>> = Mutex::new(None);
static SEEN: AtomicU64 = AtomicU64::new(0);
static ACCEPTED: AtomicU64 = AtomicU64::new(0);
static MODIFIED: AtomicU64 = AtomicU64::new(0);
static JOBS: AtomicU64 = AtomicU64::new(0);
static INVALID: AtomicU64 = AtomicU64::new(0);
static DAY: AtomicU64 = AtomicU64::new(0);
static BLOCKED: AtomicU64 = AtomicU64::new(0);
static FRAMES: AtomicU64 = AtomicU64::new(0);
static VALIDATE_US: AtomicU64 = AtomicU64::new(0);
static DECISION: Mutex<Option<(u64, bool)>> = Mutex::new(None);

pub(super) fn ready() -> bool {
    READY.get().is_some()
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Key {
    ticket: u32,
    kind: u8,
    index: u8,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Row {
    child: Key,
    parent: Key,
    pool: u16,
    place: i32,
    slot: usize,
    lit: bool,
}

struct Plan {
    frame: u64,
    count: usize,
    rows: [Option<Row>; LIMIT],
}

impl Plan {
    fn complete(&self) -> bool {
        let rows = &self.rows[..self.count];
        let Some(Some(first)) = rows.first() else {
            return false;
        };
        rows.iter().enumerate().all(|(i, r)| {
            r.is_some_and(|r| {
                r.child.ticket == first.child.ticket
                    && r.parent == first.parent
                    && r.pool == first.pool
                    && r.child.index as usize == i
                    && !rows[..i].iter().flatten().any(|other| other.slot == r.slot)
            })
        }) && rows.iter().flatten().any(|row| row.lit)
    }
}

fn key(owner: usize) -> Option<Key> {
    let arch = pointer(owner.checked_add(0x20)?)?;
    let kind = bytes::<1>(arch.checked_add(0x84)?)?[0];
    if kind & 15 != 11 {
        return None;
    }
    Some(Key {
        ticket: word(arch.checked_add(0x58)?)?,
        kind,
        index: bytes::<1>(arch.checked_add(0x82)?)?[0],
    })
}

fn member(owners: usize, slot: usize, ticket: u32) -> Option<Row> {
    let owner = pointer(owners.checked_add(slot * 8)?)?;
    let child = key(owner)?;
    if child.ticket != ticket {
        return None;
    }
    let e = entity(owner)?;
    let parent = pointer(owner.checked_add(0x80)?)?;
    let p = entity(parent)?;
    if e.kind != 1 || e.group != 0x52 || p.kind != 1 || p.group != 0x53 {
        return None;
    }
    let pool = (word(owner.checked_add(0xa4)?)? & 0x7fff) as u16;
    let place = word(owner.checked_add(0xbc)?)? as i32;
    Some(Row {
        child,
        parent: key(parent)?,
        pool,
        place,
        slot,
        lit: false,
    })
}

fn collect(mut row: Row, frame: u64) -> Option<()> {
    // Both drawables have to be resident. Verify their runtime material names, and
    // require the parent to have ordinary walls and no room shader at all.
    let Key {
        ticket,
        kind,
        index,
    } = row.child;
    let child = loaded(ticket, kind, index)?;
    let parent = loaded(row.parent.ticket, row.parent.kind, row.parent.index)?;
    if parent.room != 0 || parent.plain == 0 || child.plain + child.room == 0 {
        return None;
    }
    row.lit = child.room > 0 && powered(row.place) == Some(true);
    let count = usize::from(child.dictionary);
    if count == 0 || count > LIMIT || usize::from(index) >= count {
        return None;
    }
    ACCEPTED.fetch_add(1, Relaxed);
    let mut slot = COLLECT.lock().ok()?;
    let plan = slot.get_or_insert_with(|| Plan {
        frame,
        count,
        rows: [None; LIMIT],
    });
    if plan.frame != frame || plan.count != count {
        *plan = Plan {
            frame,
            count,
            rows: [None; LIMIT],
        };
    }
    plan.rows[usize::from(index)] = Some(row);
    if plan.complete() {
        if let Some(done) = slot.take() {
            let _ = READY.set(done);
        }
    }
    Some(())
}

pub(super) fn selected() -> u32 {
    let v = trial::value(Name::LodRooms).unwrap_or_default();
    if v >= 1.0 && v < 16777216.0 && v.fract() == 0.0 {
        v as u32
    } else {
        0
    }
}

// Nine siblings may be divided across several jobs. Check the entire observed
// set once before the first eligible job of a frame, including the rows outside
// this particular job. All such reads use OS-checked copies. No address is cached.
fn approved(plan: &Plan, owners: usize, ticket: u32, frame: u64) -> bool {
    let Ok(mut decision) = DECISION.lock() else {
        return false;
    };
    if let Some((at, enabled)) = *decision {
        if at == frame {
            return enabled;
        }
        if at > frame {
            return false;
        }
    }
    let rows = plan.rows[..plan.count].iter().flatten();
    let enabled = if !sky().is_some_and(|(_, _, z)| z < 0.0) {
        DAY.fetch_add(1, Relaxed);
        false
    } else if !rows
        .clone()
        .all(|r| member(owners, r.slot, ticket) == Some(Row { lit: false, ..*r }))
    {
        INVALID.fetch_add(1, Relaxed);
        false
    } else if !rows
        .clone()
        .any(|r| r.lit && powered(r.place) == Some(true))
    {
        BLOCKED.fetch_add(1, Relaxed);
        false
    } else {
        FRAMES.fetch_add(1, Relaxed);
        true
    };
    *decision = Some((frame, enabled));
    enabled
}

// Return true only if we made the original call ourselves.
pub(super) unsafe fn run(
    original: Pack,
    frame: u64,
    job: usize,
    result: usize,
    source: usize,
    count: *mut i32,
    n: usize,
) -> bool {
    let ticket = selected();
    if ticket == 0 || n == 0 || n > BATCH || super::super::TRIAL.load(Relaxed) {
        return false;
    }
    // SAFETY: this is the live job and input header passed to FUN_144f2ea90.
    let (start, columns) = unsafe {
        (
            ((job + 0x1ec) as *const u32).read_unaligned() as usize,
            ((source + 0x28) as *const u8).read() & 1 != 0,
        )
    };
    if !columns || start > 65535 || start % 4 != 0 {
        return false;
    }
    // SAFETY: these four columns of this job are read by the title's SIMD filter.
    let column = |at: usize| unsafe { ((source + at) as *const usize).read_unaligned() };
    let owners = column(0x50);
    let class = column(0x70);
    let category = column(0x78);
    let qualifies = |i: usize| {
        // SAFETY: only called on a slot in [start,start+n).
        unsafe {
            ((class + i * 4) as *const u32).read_unaligned() & 0x7f_0000 == 0x21_0000
                && ((category + i * 4) as *const u32).read_unaligned() & 0x3800_0000 == 0x2800_0000
        }
    };
    let Some(plan) = READY.get() else {
        if frame % 15 == 0 {
            for i in start..start + n {
                if qualifies(i) {
                    if let Some(row) = member(owners, i, ticket) {
                        SEEN.fetch_add(1, Relaxed);
                        let _ = collect(row, frame);
                    }
                }
            }
        }
        return false;
    };
    if plan.frame >= frame || plan.rows[0].is_none_or(|r| r.child.ticket != ticket) {
        return false;
    }
    let in_job = |r: &&Row| (start..start + n).contains(&r.slot);
    let here = plan.rows[..plan.count].iter().flatten().filter(in_job);
    let Some(first) = here.clone().next() else {
        return false;
    };
    let since = std::time::Instant::now();
    // The same numeric row can exist in unrelated input tables.
    if !qualifies(first.slot)
        || member(owners, first.slot, ticket)
            != Some(Row {
                lit: false,
                ..*first
            })
        || !approved(plan, owners, ticket, frame)
    {
        return false;
    }
    let mut edits = 0;
    let mut radii = Aligned([0f32; BATCH]);
    let real = column(0xd8);
    // SAFETY: only initialized rows in this live job; any padded SIMD lanes stay private.
    unsafe {
        std::ptr::copy_nonoverlapping((real + 4 * start) as *const f32, radii.0.as_mut_ptr(), n)
    };
    for row in here {
        let i = row.slot;
        if !qualifies(i)
            || member(owners, i, ticket).is_none_or(|r| r != Row { lit: false, ..*row })
        {
            INVALID.fetch_add(1, Relaxed);
            return false;
        }
        // SAFETY: same packed kind/class/distance word checked above.
        let l = (unsafe { ((class + 4 * i) as *const u32).read_unaligned() } & 0xffff) as f32;
        let r = &mut radii.0[i - start];
        if !r.is_finite() || *r <= 0.0 || *r >= l {
            return false;
        }
        *r += (l - *r) / 6.0;
        edits += 1;
    }
    // SAFETY: the live job and the private column checked above.
    let Some(us) = (unsafe { issue(original, job, result, source, count, start, &radii, since) }) else { return false };
    VALIDATE_US.fetch_add(us, Relaxed);
    MODIFIED.fetch_add(edits, Relaxed);
    JOBS.fetch_add(1, Relaxed);
    true
}

/// SAFETY: a live column job with batch-local radii; no pointer escapes the original call.
pub(super) unsafe fn issue(
    original: Pack, job: usize, result: usize, source: usize, count: *mut i32, start: usize,
    radii: &Aligned<[f32; BATCH]>, since: std::time::Instant,
) -> Option<u64> {
    // SAFETY: the live column job, as above.
    unsafe { crate::windowlod::columns::issue(original, job, result, source, count, start, radii, Some(since)) }
}

pub(super) fn line() {
    let take = |a: &AtomicU64| a.swap(0, Relaxed);
    let ready = READY.get().map_or(0, |p| p.count);
    let frames = take(&FRAMES);
    let changed = take(&MODIFIED);
    let expected = frames * ready as u64;
    let complete = expected == changed;
    tracing::info!(
        "C3HUNT LOD trial requested={} ready={} seen={} accepted={} changed={changed} frames={frames} expected={expected} complete={complete} jobs={} invalid={} day={} blocked={} validate_us={}",
        selected(),
        ready,
        take(&SEEN),
        take(&ACCEPTED),
        take(&JOBS),
        take(&INVALID),
        take(&DAY),
        take(&BLOCKED),
        take(&VALIDATE_US)
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn lodwatch_whole_resident_dictionary_only() {
        let mut p = Plan {
            frame: 5,
            count: 2,
            rows: [None; LIMIT],
        };
        let a = Row {
            child: Key {
                ticket: 341,
                kind: 43,
                index: 0,
            },
            parent: Key {
                ticket: 88,
                kind: 43,
                index: 2,
            },
            slot: 3,
            lit: true,
            pool: 9,
            place: 5,
        };
        let mut b = Row {
            child: Key {
                index: 1,
                ..a.child
            },
            slot: 661,
            lit: false,
            ..a
        };
        p.rows[0] = Some(a);
        assert!(!p.complete());
        p.rows[1] = Some(b);
        assert!(p.complete());
        p.rows[0] = Some(Row { lit: false, ..a });
        assert!(!p.complete());
        p.rows[0] = Some(a);
        p.rows[1] = Some(Row { slot: a.slot, ..b });
        assert!(!p.complete());
        b.parent.index += 1;
        p.rows[1] = Some(b);
        assert!(!p.complete());
    }
    #[test]
    fn lodwatch_rebases_only_private_columns() {
        let mut original = [0u8; 0xe0];
        for at in (0x50..0xe0).step_by(8) {
            if at != 0x58 {
                original[at..at + 8].copy_from_slice(&0x2000usize.to_le_bytes())
            }
        }
        let mut local = original;
        rebase(&mut local, 320, 0x5000).expect("valid columns");
        let ptr = |h: &[u8], i: usize| usize::from_le_bytes(h[i..i + 8].try_into().unwrap());
        assert_eq!(ptr(&local, 0x50), 0x2000 + 320 * 8);
        assert_eq!(ptr(&local, 0x58), 0);
        assert_eq!(ptr(&local, 0x70), 0x2000 + 320 * 4);
        assert_eq!(ptr(&local, 0xd8), 0x5000);
        assert_eq!(ptr(&original, 0xd8), 0x2000);
        local[0x50..0x58].copy_from_slice(&usize::MAX.to_le_bytes());
        assert!(rebase(&mut local, 320, 0x5000).is_none());
    }
}
