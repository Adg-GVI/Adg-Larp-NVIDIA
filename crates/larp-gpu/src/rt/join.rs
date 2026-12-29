// C4RTJOIN. SPDX-License-Identifier: GPL-3.0-or-later
//! The bottom levels of the title's build calls that follow one another built side by side (cut `rtjoin`,
//! `crate::sixty::CUT_RTJOIN`; docs/topics/core3-card.md "Ray-tracing builds joined").
//!
//! The title hands the frame's structures over sixteen at a time and waits behind the last batch alone (title
//! 0x140fe4e50: a barrier within only where its scratch memory is used again). The layer waited for all the card's work
//! ahead of each batch's builds and behind them, and what a batch costs is that, not its structures: an update alone takes
//! two thirds of the time of 48 at once. Now a call's own passes are recorded as before, its builds are held on the list
//! ([`crate::barriers::chain::List`]) for the next call's, and whatever else is recorded into the list, the title's
//! barrier behind its last batch first of all, has them recorded ahead of it, with one wait behind them.
//!
//! Each call's builds have the wait for their inputs ahead of them where they were (`super::record_jobs`), which later
//! calls' passes do not write. Builds that meet one held (one structure or one piece of scratch memory twice) are not
//! joined to it: what is held goes first.

use std::sync::atomic::{AtomicU64, Ordering::Relaxed};

use windows::Win32::Graphics::Direct3D12::*;

use crate::cardwaits::Site;
use crate::host::HostList;

/// Why builds held were recorded.
#[derive(Clone, Copy)]
pub(crate) enum By {
    /// A barrier of the title's.
    Barrier,
    /// A build call that is not held, or that meets them.
    Call,
    /// Anything else recorded into the list.
    Work,
}

/// Calls whose builds were held; those of them that joined others held; builds held; sets recorded, by [`By`]; sets
/// recorded because the next call met them; sets lost with their list (none can be).
const CALLS: usize = 0;
const JOINED: usize = 1;
const BUILDS: usize = 2;
const SETS: usize = 3;
const MET: usize = 6;
const LOST: usize = 7;
static COUNTS: [AtomicU64; 8] = [const { AtomicU64::new(0) }; 8];

fn count(which: usize, n: u64) {
    COUNTS[which].fetch_add(n, Relaxed);
}

/// One build of a call: its description, the geometry descriptions it points at, where its compacted size goes, and its
/// scratch memory (address, bytes).
pub(super) struct Build {
    pub(super) desc: D3D12_BUILD_RAYTRACING_ACCELERATION_STRUCTURE_DESC,
    /// (What `desc` points at.)
    #[expect(dead_code, reason = "held for the pointer in `desc`")]
    pub(super) geometries: Vec<D3D12_RAYTRACING_GEOMETRY_DESC>,
    pub(super) size: Option<D3D12_RAYTRACING_ACCELERATION_STRUCTURE_POSTBUILD_INFO_DESC>,
    pub(super) scratch: (u64, u64),
}

/// Builds held on a list, and what the wait behind them is for.
pub(crate) struct Held {
    builds: Vec<Build>,
    /// Positions were copied beside them ([`Site::AfterBuilds`]).
    positions: bool,
    /// The cut `rtwaits` was on at all of their calls.
    scoped: bool,
}

// SAFETY: the descriptions point at geometry descriptions held beside them, in vectors that no longer change.
unsafe impl Send for Held {}

impl Held {
    /// Whether one of `builds` writes a structure or scratch memory that one held writes.
    fn meets(&self, builds: &[Build]) -> bool {
        let apart = |a: (u64, u64), b: (u64, u64)| a.0 + a.1 <= b.0 || b.0 + b.1 <= a.0;
        builds.iter().any(|b| {
            self.builds.iter().any(|h| {
                h.desc.DestAccelerationStructureData == b.desc.DestAccelerationStructureData || !apart(h.scratch, b.scratch)
            })
        })
    }

    /// `call`'s builds beside these: none of them meets one held.
    pub(crate) fn add(&mut self, call: Held) {
        self.builds.extend(call.builds);
        self.positions |= call.positions;
        self.scoped &= call.scoped;
    }

    /// Records the builds into `l`, an open list, and the wait behind them.
    pub(crate) fn record(self, l: &ID3D12GraphicsCommandList7, by: By) {
        count(SETS + by as usize, 1);
        for b in &self.builds {
            // SAFETY: an open list; the structures, scratch and inputs live while the list holds them (`super::record_jobs`),
            // the geometry descriptions beside their build.
            unsafe { l.BuildRaytracingAccelerationStructure(&b.desc, b.size.as_ref().map(std::slice::from_ref)) };
        }
        if self.scoped {
            crate::barriers::raw(l, crate::cardwaits::barrier(Site::AfterBuilds(self.positions)));
        } else {
            crate::cardwaits::full();
            // SAFETY: an open list.
            unsafe { l.ResourceBarrier(&[super::uav_barrier()]) };
        }
    }

    /// The list they were held on was opened anew without them (it closes through its own `Deref`, which records them).
    pub(crate) fn lost(self) {
        count(LOST, 1);
        tracing::error!(builds = self.builds.len(), "host ray tracing: builds held on a list that was opened anew");
    }
}

/// Holds `builds`, a call's, with those `held`: what is held is recorded into `l` first where one of them meets it.
pub(super) fn join(l: &HostList, held: &mut Option<Held>, builds: Vec<Build>, positions: bool, scoped: bool) {
    if held.as_ref().is_some_and(|h| h.meets(&builds)) {
        count(MET, 1);
        send(l, held, By::Call);
    }
    count(CALLS, 1);
    count(BUILDS, builds.len() as u64);
    let call = Held { builds, positions, scoped };
    match held {
        Some(h) => {
            count(JOINED, 1);
            h.add(call);
        }
        None => *held = Some(call),
    }
}

/// Records what is `held`, if anything, into `l`.
pub(super) fn send(l: &HostList, held: &mut Option<Held>, by: By) {
    if let Some(held) = held.take() {
        crate::cardzones::own(l, "layer: ray-tracing structure builds");
        held.record(l.list.seven(), by);
    }
}

/// Records what `l` holds, ahead of a barrier of the title's.
#[inline]
pub(crate) fn before_barrier(l: &HostList) {
    if let mut held @ Some(_) = l.list.builds() {
        send(l, &mut held, By::Barrier);
    }
}

/// The part of the line `c3bv rtread:` about these, a frame.
pub(super) fn said(frames: f64) -> String {
    static LAST: std::sync::Mutex<[u64; 8]> = std::sync::Mutex::new([0; 8]);
    // (The ends before the beginnings, so that a list recorded meanwhile cannot show more ends.)
    let mut now = [0; 8];
    for k in (0..now.len()).rev() {
        now[k] = COUNTS[k].load(Relaxed);
    }
    let was = std::mem::replace(&mut *LAST.lock().unwrap_or_else(|e| e.into_inner()), now);
    let a = |k: usize| (now[k] - was[k]) as f64 / frames;
    let sets: u64 = now[SETS..SETS + 3].iter().sum();
    // (A few lists may hold a set as the line is written.)
    let whole = (now[CALLS] - now[JOINED]).checked_sub(sets).is_some_and(|open| open <= 16) && now[LOST] == 0;
    format!(
        "joined: rtjoin={} calls_held={:.2} calls_joined={:.2} builds_held={:.2} sent_by_barrier={:.2} sent_by_call={:.2} \
         sent_by_work={:.2} met={:.2} lost={} sets={}",
        u8::from(crate::sixty::cut(crate::sixty::CUT_RTJOIN)),
        a(CALLS),
        a(JOINED),
        a(BUILDS),
        a(SETS),
        a(SETS + 1),
        a(SETS + 2),
        a(MET),
        now[LOST],
        if whole { "ok" } else { "bad" },
    )
}

/// The builds of the title's calls by what they ask for: bottom levels built, bottom levels updated, top levels; each with
/// no preference, a fast trace, a fast build.
static ASKS: [[AtomicU64; 3]; 3] = [const { [const { AtomicU64::new(0) }; 3] }; 3];

pub(super) fn asked(top: bool, flags: u32) {
    let kind = if top { 2 } else { usize::from(flags & 0x20 != 0) };
    let how = if flags & 0x4 != 0 { 1 } else { usize::from(flags & 0x8 != 0) * 2 };
    ASKS[kind][how].fetch_add(1, Relaxed);
}

/// The part of the line about [`ASKS`], a frame.
pub(super) fn asks_said(frames: f64) -> String {
    let [built, updated, tops] = ASKS.each_ref().map(|k| {
        let [none, trace, build] = k.each_ref().map(|c| c.swap(0, Relaxed) as f64 / frames);
        format!("{none:.2}/{trace:.2}/{build:.2}")
    });
    format!("asks (none/fast trace/fast build): built={built} updated={updated} tops={tops}")
}

/// A test's call: its builds, each with where its compacted size goes; what they point at lives as long as the list.
#[cfg(test)]
pub(crate) fn of_test(
    builds: impl Iterator<
        Item = (
            D3D12_BUILD_RAYTRACING_ACCELERATION_STRUCTURE_DESC,
            Option<D3D12_RAYTRACING_ACCELERATION_STRUCTURE_POSTBUILD_INFO_DESC>,
        ),
    >,
) -> Held {
    let build = |(desc, size): (D3D12_BUILD_RAYTRACING_ACCELERATION_STRUCTURE_DESC, _)| Build {
        scratch: (desc.ScratchAccelerationStructureData, 1),
        desc,
        geometries: Vec::new(),
        size,
    };
    Held { builds: builds.map(build).collect(), positions: false, scoped: false }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn c4rtjoin_builds_meet_by_structure_or_scratch() {
        let build = |to: u64, scratch: (u64, u64)| Build {
            desc: D3D12_BUILD_RAYTRACING_ACCELERATION_STRUCTURE_DESC { DestAccelerationStructureData: to, ..Default::default() },
            geometries: Vec::new(),
            size: None,
            scratch,
        };
        let held = Held { builds: vec![build(0x1000, (0x100, 0x100)), build(0x2000, (0x200, 0x80))], positions: false, scoped: false };
        assert!(!held.meets(&[build(0x3000, (0x280, 0x100))]));
        assert!(!held.meets(&[build(0x3000, (0x0, 0x100))]));
        assert!(held.meets(&[build(0x3000, (0x27f, 0x100))]), "scratch a byte into another's");
        assert!(held.meets(&[build(0x3000, (0x400, 1)), build(0x2000, (0x500, 1))]), "one structure twice");
    }
}
