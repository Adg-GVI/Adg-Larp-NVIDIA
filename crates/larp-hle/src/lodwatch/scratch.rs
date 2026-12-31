//! C3HUNT: read-only survey at the title's first SIMD distance test. Compare the registered
//! siblings with the survivors, including a batch in which every one of them was rejected.

use super::{EXTENDED, L, STOCK, entity, target};
mod census;
mod rooms;
pub(super) fn ready() -> bool {
    rooms::ready()
}
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering::Relaxed};

static ORIGINAL: AtomicUsize = AtomicUsize::new(0);
use crate::windowlod::{columns::Pack, resident::{BASE, Materials, bytes, loaded, pointer, sky}};
#[cfg(test)]
use crate::windowlod::resident::materials;

/// FUN_140068c00 writes either 0x50-byte records or columns, sliced by FUN_144f45f20.
/// The compacted result of FUN_144f2ea90 always uses columns.
#[derive(Clone, Copy)]
struct Layout {
    class: usize,
    category: usize,
    radius: usize,
    owner: usize,
    stride: usize,
}

impl Layout {
    fn records(at: usize) -> Self {
        Self {
            class: at + 0x18,
            category: at + 0x1c,
            radius: at + 0x2c,
            owner: at,
            stride: 0x50,
        }
    }

    fn columns(owner: usize, class: usize, category: usize, radius: usize) -> Self {
        Self {
            owner,
            class,
            category,
            radius,
            stride: 4,
        }
    }

    // SAFETY: the caller holds the title's complete batch. These are the data columns read
    // in the SIMD filter and its two consumers, not pointers into an entity's private state.
    unsafe fn candidate(self, i: usize) -> Option<f32> {
        let word = |at: usize| {
            // SAFETY: caller supplies an in-range, initialized row.
            unsafe { ((at + i * self.stride) as *const u32).read_unaligned() }
        };
        let class = word(self.class);
        if class & 0x7f_ffff != (0x21_0000 | L as u32)
            || word(self.category) & 0x3800_0000 != 0x2800_0000
        {
            return None;
        }
        let radius = f32::from_bits(word(self.radius));
        (radius == STOCK || radius == EXTENDED).then_some(radius)
    }
}

type Profile = (u32, u8, u8, Option<Materials>);
type Member = ([f32; 3], i32, Profile, Option<Profile>);

fn profile(owner: usize) -> Option<Profile> {
    let arch = pointer(owner.checked_add(0x20)?)?;
    let ticket = u32::from_le_bytes(bytes(arch.checked_add(0x58)?)?);
    let kind = bytes::<1>(arch.checked_add(0x84)?)?[0];
    let index = bytes::<1>(arch.checked_add(0x82)?)?[0];
    Some((ticket, kind, index, loaded(ticket, kind, index)))
}

fn identify(owner: usize) -> Option<Member> {
    let child = entity(owner)?;
    let parent_at = pointer(owner.checked_add(0x80)?)?;
    let parent = entity(parent_at)?;
    if !target(&child, Some(&parent), STOCK) {
        return None;
    }
    let place = i32::from_le_bytes(bytes(owner.checked_add(0xbc)?)?);
    let parent_profile = if BASE.load(Relaxed) != 0 {
        profile(parent_at)
    } else {
        None
    };
    Some((child.at, place, profile(owner)?, parent_profile))
}

struct Sample {
    frame: u64,
    sky: Option<(u32, u32, f32)>,
    columns: bool,
    start: usize,
    count: usize,
    kept: usize,
    before: usize,
    after: usize,
    failed: usize,
    // Position, power place, child and parent archetype/material snapshots.
    members: [Option<Member>; 9],
}

// Six input batches per bank sample. Retain the day and night passes after a room visit.
static SAMPLES: [std::sync::OnceLock<Sample>; 4096] = [const { std::sync::OnceLock::new() }; 4096];
static NEXT: AtomicUsize = AtomicUsize::new(0);
static BAD: AtomicU64 = AtomicU64::new(0);
static BATCHES: AtomicU64 = AtomicU64::new(0);

unsafe extern "C" fn pack(job: usize, result: usize, source: usize, count: *mut i32) {
    // SAFETY: detour sets the original before installing this hook. The only caller
    // (FUN_144f2b980) supplies a live job, output header, input header and stack count.
    let original = unsafe { std::mem::transmute::<usize, Pack>(ORIGINAL.load(Relaxed)) };
    let frame = crate::frame::current();
    // SAFETY: the caller sets count to job+1e8 before the call. The original overwrites it.
    let n = unsafe { count.read_unaligned() } as usize;
    // SAFETY: same live batch. The optional trial calls the original only when it
    // has a complete alternative input; all other paths forward exactly once here.
    let changed = BASE.load(Relaxed) != 0 && unsafe {
        if census::trial::enabled() {
            census::trial::run(original, frame, job, result, source, count, n)
        } else {
            rooms::run(original, frame, job, result, source, count, n)
        }
    };
    if !changed {
        // SAFETY: all original arguments are unchanged.
        unsafe { original(job, result, source, count) };
    }
    if frame % 30 != 0 || n == 0 {
        return;
    }
    // SAFETY: the caller retains both complete batches through the following view tests.
    if !unsafe {
        survey(
            frame,
            job,
            source,
            result,
            n,
            count.read_unaligned() as usize,
        )
    } {
        BAD.fetch_add(1, Relaxed);
    }
}

unsafe fn survey(
    frame: u64,
    job: usize,
    source: usize,
    result: usize,
    n: usize,
    kept: usize,
) -> bool {
    if n > 4096 || kept > n {
        return false;
    }
    // SAFETY: job+1ec is the input row offset. The source and result columns are the
    // title's own, initialized for n and kept rows respectively. Never read padded rows.
    let (columns, start, layout, output) = unsafe {
        let start = ((job + 0x1ec) as *const u32).read_unaligned() as usize;
        let columns = ((source + 0x28) as *const u8).read() & 1 != 0;
        let pointer = |at: usize| (at as *const usize).read_unaligned();
        if start > 65535 || (columns && start % 4 != 0) {
            return false;
        }
        let input = if columns {
            Layout::columns(
                pointer(source + 0x50) + 8 * start,
                pointer(source + 0x70) + 4 * start,
                pointer(source + 0x78) + 4 * start,
                pointer(source + 0xd8) + 4 * start,
            )
        } else {
            Layout::records(pointer(source + 8) + 0x50 * start)
        };
        let output = Layout::columns(
            0,
            pointer(result + 0x20),
            pointer(result + 0x28),
            pointer(result + 0x88),
        );
        (columns, start, input, output)
    };
    if columns && BASE.load(Relaxed) != 0 {
        // SAFETY: the live column slices above cover the n rows surveyed below.
        unsafe { census::observe(frame, start, n, layout) };
    }
    BATCHES.fetch_add(1, Relaxed);
    let mut before = 0;
    let mut members = [None; 9];
    let mut failed = 0;
    for i in 0..n {
        // SAFETY: the row is in this job's input range.
        if unsafe { layout.candidate(i) }.is_none() {
            continue;
        }
        let owner = layout.owner + i * if columns { 8 } else { 0x50 };
        let member = pointer(owner).and_then(identify);
        if member.is_none() {
            failed += 1
        }
        if let Some(slot) = members.get_mut(before) {
            *slot = member
        }
        before += 1;
    }
    if before == 0 {
        return true;
    }
    let after = (0..kept)
        .filter(|&i| {
            // SAFETY: only the rows written by the title, as returned in count.
            unsafe { output.candidate(i) }.is_some()
        })
        .count();
    if let Some(slot) = SAMPLES.get(NEXT.fetch_add(1, Relaxed)) {
        let _ = slot.set(Sample {
            frame,
            sky: sky(),
            columns,
            start,
            count: n,
            kept,
            before,
            after,
            failed,
            members,
        });
    }
    true
}

fn line() {
    if BASE.load(Relaxed) != 0 {
        census::line();
        if census::trial::enabled() {
            census::trial::line()
        } else {
            rooms::line()
        }
    }
    static PRINTED: AtomicUsize = AtomicUsize::new(0);
    for (i, slot) in SAMPLES.iter().enumerate().skip(PRINTED.load(Relaxed)) {
        let Some(row) = slot.get() else { break };
        let Sample {
            frame,
            sky,
            columns,
            start,
            count,
            kept,
            before,
            after,
            failed,
            members,
        } = row;
        let valid = after <= before && *before == members.iter().flatten().count() && *failed == 0;
        tracing::info!(
            "C3HUNT LOD scratch frame={frame} columns={columns} start={start} count={count} kept={kept} before={before} after={after} failed={failed} valid={valid}"
        );
        if BASE.load(Relaxed) != 0 {
            let mut lost = 0usize;
            let mut present = 0;
            let mut unknown = 0;
            for (_, place, child, parent) in members.iter().flatten() {
                match (child.3, parent.and_then(|p| p.3)) {
                    (Some(a), Some(b)) if (a.room + a.plain) > 0 && (b.room + b.plain) > 0 => {
                        if a.room > 0 && b.room == 0 && *place >= 0 {
                            lost += 1
                        } else {
                            present += 1
                        }
                    }
                    _ => unknown += 1,
                }
            }
            let checked = lost + present + unknown + *failed == *before;
            tracing::info!(
                "C3HUNT LOD materials frame={frame} lost={lost} other={present} unknown={unknown} failed={failed} checked={checked} sky={sky:?}"
            );
        }
        if i < 12 || i % 30 == 0 {
            tracing::info!("C3HUNT LOD members frame={frame} {members:?}")
        }
        PRINTED.store(i + 1, Relaxed);
    }
    tracing::info!(
        "C3HUNT LOD survey batches={} bad={} overflow={}",
        BATCHES.load(Relaxed),
        BAD.load(Relaxed),
        NEXT.load(Relaxed).saturating_sub(SAMPLES.len())
    );
}

pub(super) unsafe fn install(base: usize) {
    if std::env::var("LARP_LOD_SCRATCH").as_deref() != Ok("1") {
        return;
    }
    if std::env::var("LARP_LOD_MATERIAL").as_deref() == Ok("1") {
        BASE.store(base, Relaxed);
    }
    let first = &[0x55, 0x41, 0x57, 0x41, 0x56];
    // SAFETY: checked title, push rbp/r15/r14, same signature, before any title code.
    match unsafe {
        larp_loader::detour(
            base + 0x04f2_ea90,
            first,
            &[],
            pack as Pack as usize,
            &ORIGINAL,
        )
    } {
        Ok(()) => larp_gpu::threadset::each_step(line),
        Err(e) => tracing::warn!("C3HUNT LOD scratch unavailable: {e}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lodwatch_matches_both_material_kinds_and_bounds_the_list() {
        let names = [0xbcf03fc1u32, 0x281e9287, 0x281e9287, 0x5e1dcc16];
        let mut effects = [[0u32; 0xd10 / 4 + 1]; 4];
        for (effect, hash) in effects.iter_mut().zip(names) {
            effect[0xd10 / 4] = hash;
        }
        let mats = effects.each_ref().map(|e| e.as_ptr() as usize);
        let list = mats.each_ref().map(|m| m as *const usize as usize);
        let mut group = [0usize, 0, list.as_ptr() as usize, 4];
        let drawable = [0usize, 0, group.as_ptr() as usize];
        let address = drawable.as_ptr() as usize;
        std::hint::black_box((&effects, &mats, &group, &list, &drawable));
        let found = materials(address).expect("small material list");
        assert_eq!(
            (found.count, found.first, found.room, found.plain),
            (4, names[0], 2, 1)
        );
        group[3] = 129;
        std::hint::black_box(&group);
        assert!(materials(address).is_none());
    }

    #[test]
    fn lodwatch_scratch_checks_packed_and_record_fields() {
        let flags = 0x21_0000 | L as u32;
        let classes = [flags, flags, flags | 0x10_0000, flags];
        let categories = [0x2800_0000u32, 0x2000_0000, 0x2800_0000, 0x2800_0000];
        let radii = [STOCK, STOCK, STOCK, EXTENDED];
        let columns = Layout::columns(
            0,
            classes.as_ptr() as usize,
            categories.as_ptr() as usize,
            radii.as_ptr() as usize,
        );
        let mut records = [0u32; 80];
        for i in 0..4 {
            records[i * 20 + 6] = classes[i];
            records[i * 20 + 7] = categories[i];
            records[i * 20 + 11] = radii[i].to_bits();
        }
        let rows = Layout::records(records.as_ptr() as usize);
        for (i, want) in [Some(STOCK), None, None, Some(EXTENDED)]
            .into_iter()
            .enumerate()
        {
            // SAFETY: four complete rows are in each local array.
            unsafe {
                assert_eq!(rows.candidate(i), want);
                assert_eq!(columns.candidate(i), want);
            }
        }
    }

    #[test]
    fn lodwatch_scratch_forwards_four_arguments_and_kept_count() {
        unsafe extern "C" fn fixture(a: usize, b: usize, c: usize, d: *mut i32) {
            // SAFETY: the test passes a writable count.
            unsafe { d.write((a + b + c) as i32) };
        }
        ORIGINAL.store(fixture as Pack as usize, Relaxed);
        let mut n = 0;
        // SAFETY: zero input count means the fixture needs only the one writable integer.
        unsafe { pack(1, 2, 4, &mut n) };
        assert_eq!(n, 7);
    }
}
