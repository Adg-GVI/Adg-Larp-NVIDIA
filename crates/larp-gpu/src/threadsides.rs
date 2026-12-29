// C4STEPS. SPDX-License-Identifier: GPL-3.0-or-later
//! The frame's threads by role on the two halves of a processor that has two third-level caches (docs/topics/core3-cpu.md
//! "Two halves"): the title's job side on the one, its recording side on the other.
//!
//! What a thread wrote last is far from a core of the other half. Two groups of threads share little of what larp keeps hot
//! (c4prof4: the lines the recording threads contend for do not show at the job workers), and each is about half of the
//! process's time: the job workers with the update and the title's other threads; the recording threads with the render and
//! submit threads, the sound's mix, their companions and the host D3D12's.
//!
//! Two cuts, for a run to compare:
//! - `sides` ([`CUT_SIDES`]): each thread has an ideal processor on its side, the recording threads one core each. Windows takes
//!   it where it can, and another where that one is taken: a side that is full spills to the other.
//! - `halves` ([`CUT_HALVES`]): each thread runs on its side alone.
//!
//! With neither, every thread has back what it had. On a processor with one such cache nothing is told ([`told`]) and nothing
//! done; `larp-hle`'s placement finds the halves or takes them from `LARP_HALVES`.

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::sync::{Mutex, OnceLock};

use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};
use windows_sys::Win32::System::Kernel::PROCESSOR_NUMBER;
use windows_sys::Win32::System::Threading::{
    GetThreadIdealProcessorEx, SetThreadAffinityMask, SetThreadIdealProcessorEx, THREAD_SET_INFORMATION,
};

use crate::sixty::{self, CUT_HALVES, CUT_SIDES, Role, cut, cut_asked};
use crate::threadset::{Held, open_ours};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Side {
    Jobs = 0,
    Record = 1,
}

/// The processors of each side, by [`Side`].
static HALVES: OnceLock<[u64; 2]> = OnceLock::new();

/// The processors of the job side and of the recording side, in the process's first group, before the title runs.
pub fn told(jobs: u64, record: u64) {
    if jobs == 0 || record == 0 || jobs & record != 0 || HALVES.set([jobs, record]).is_err() {
        return;
    }
    if cut_asked(CUT_SIDES | CUT_HALVES) {
        crate::threadset::each_step(line);
    }
}

/// The title's thread that mixes its sound (`FUN_145c60800`): it works for no job.
const SOUND: usize = 0x5c6_0800;

/// The side of a thread by its role and title function, and its rank there: the lower are given their processors first.
/// None: it stays where it is (pipeline compiles, storage, the layer's other threads run where there is room).
fn side_of(role: Role, entry: usize, companion: bool) -> Option<(Side, u8)> {
    if companion {
        return Some((Side::Record, 2));
    }
    Some(match role {
        Role::Recording => (Side::Record, 0),
        Role::Render => (Side::Record, 1),
        Role::Submit | Role::Relay | Role::Land => (Side::Record, 3),
        Role::TitleOther if entry == SOUND => (Side::Record, 3),
        Role::D3dBg => (Side::Record, 4),
        Role::Update => (Side::Jobs, 0),
        Role::Jobs => (Side::Jobs, 1),
        Role::TitleOther => (Side::Jobs, 2),
        _ => return None,
    })
}

/// The processors of `mask` in the order threads are given them: a core's first ones, then its second. (Windows numbers a
/// core's two next to each other.)
fn order(mask: u64) -> Vec<u8> {
    let all = |odd: u8| (0..64u8).filter(move |p| mask >> p & 1 != 0 && p % 2 == odd);
    all(0).chain(all(1)).collect()
}

/// A thread placed: our handle to it (while it is open its id is no other thread's), its side and processor there, and what it
/// had: its mask (0: left alone), its ideal processor.
struct Placed {
    handle: usize,
    side: Side,
    processor: u8,
    mask: usize,
    ideal: PROCESSOR_NUMBER,
}

#[derive(Default)]
struct State {
    threads: BTreeMap<u32, Placed>,
    /// Threads given a processor so far, by side.
    given: [usize; 2],
}

static STATE: Mutex<Option<State>> = Mutex::new(None);
static REFUSED: AtomicU64 = AtomicU64::new(0);

fn number(processor: u8) -> PROCESSOR_NUMBER {
    PROCESSOR_NUMBER { Group: 0, Number: processor, Reserved: 0 }
}

/// What the cuts say now, for the threads there are now ([`crate::threadset::switched`]: every 5 s and at each change).
pub(crate) fn as_asked() {
    let Some(halves) = HALVES.get() else { return };
    let mut state = STATE.lock().unwrap_or_else(|e| e.into_inner());
    let state = state.get_or_insert_default();
    // (Read under the lock: whoever changes the cuts comes here after it.)
    let (near, bound) = (cut(CUT_SIDES | CUT_HALVES), cut(CUT_HALVES));
    if !near {
        for p in std::mem::take(state).threads.into_values() {
            give_back(&p);
            // SAFETY: our own handle.
            unsafe { CloseHandle(p.handle as HANDLE) };
        }
        return;
    }
    let companions: Vec<u32> = crate::defer::companions().iter().filter(|c| c.0 != 0 && c.2 > 0).map(|c| c.0).collect();
    let mut new: Vec<(Side, u8, u32, HANDLE)> = Vec::new();
    for tid in sixty::snapshot() {
        if state.threads.contains_key(&tid) {
            continue;
        }
        let Some(handle) = open_ours(tid, THREAD_SET_INFORMATION) else { continue };
        let (role, entry) = sixty::role_of(tid).unwrap_or_else(|| (sixty::by_name(&sixty::description(handle)), 0));
        match side_of(role, entry, companions.contains(&tid)) {
            Some((side, rank)) => new.push((side, rank, tid, handle)),
            // SAFETY: our own handle.
            None => unsafe {
                CloseHandle(handle);
            },
        }
    }
    new.sort_by_key(|n| (n.1, n.2));
    for (side, _, tid, handle) in new {
        let order = order(halves[side as usize]);
        let processor = order[state.given[side as usize] % order.len()];
        state.given[side as usize] += 1;
        let mut ideal = number(0);
        // SAFETY: our own handle with set and query rights, a processor of the host's.
        if unsafe { SetThreadIdealProcessorEx(handle, &number(processor), &mut ideal) } == 0 {
            REFUSED.fetch_add(1, Relaxed);
        }
        state.threads.insert(tid, Placed { handle: handle as usize, side, processor, mask: 0, ideal });
    }
    for p in state.threads.values_mut() {
        if bound && p.mask == 0 {
            // SAFETY: our own handle with set and query rights.
            p.mask = unsafe { SetThreadAffinityMask(p.handle as HANDLE, halves[p.side as usize] as usize) };
            if p.mask == 0 {
                REFUSED.fetch_add(1, Relaxed);
            }
            // (A narrower mask takes the ideal processor along: it is said again.)
            ideal(p, p.processor);
        } else if !bound && p.mask != 0 {
            // SAFETY: as above.
            unsafe { SetThreadAffinityMask(p.handle as HANDLE, p.mask) };
            p.mask = 0;
            ideal(p, p.processor);
        }
    }
}

fn ideal(p: &Placed, processor: u8) {
    // SAFETY: our own handle with set and query rights; the answer is not asked for.
    if unsafe { SetThreadIdealProcessorEx(p.handle as HANDLE, &number(processor), std::ptr::null_mut()) } == 0 {
        REFUSED.fetch_add(1, Relaxed);
    }
}

fn give_back(p: &Placed) {
    if p.mask != 0 {
        // SAFETY: our own handle with set and query rights.
        unsafe { SetThreadAffinityMask(p.handle as HANDLE, p.mask) };
    }
    ideal(p, p.ideal.Number);
}

/// `mask`'s processors as runs: `0-15`.
fn listed(mask: u64) -> String {
    let mut runs = Vec::new();
    let mut p = 0;
    while p < 64 {
        if mask >> p & 1 == 0 {
            p += 1;
            continue;
        }
        let first = p;
        while p < 64 && mask >> p & 1 != 0 {
            p += 1;
        }
        runs.push(if p - first == 1 { first.to_string() } else { format!("{first}-{}", p - 1) });
    }
    runs.join("+")
}

/// The line every 5 s: the threads of each side, and whether each still has the processor it was given (`held`).
fn line() {
    static NEAR: Held = Held::new();
    static BOUND: Held = Held::new();
    let (near, bound) = (NEAR.over(CUT_SIDES), BOUND.over(CUT_HALVES));
    let Some(halves) = HALVES.get() else { return };
    let state = STATE.lock().unwrap_or_else(|e| e.into_inner());
    let (mut threads, mut held) = ([0; 2], 0);
    for p in state.iter().flat_map(|s| s.threads.values()) {
        threads[p.side as usize] += 1;
        let mut now = number(u8::MAX);
        // SAFETY: our own handle with query rights.
        let asked = unsafe { GetThreadIdealProcessorEx(p.handle as HANDLE, &mut now) } != 0;
        held += u32::from(asked && now.Number == p.processor);
    }
    tracing::info!(
        target: "larp_gpu::dropit",
        "c4steps halves: sides={near} halves={bound} jobs={}@{} record={}@{} held={held} refused={}",
        threads[0],
        listed(halves[0]),
        threads[1],
        listed(halves[1]),
        REFUSED.swap(0, Relaxed)
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn c4steps_halves_a_core_goes_to_one_thread_before_its_second_does() {
        assert_eq!(order(0xff), [0, 2, 4, 6, 1, 3, 5, 7]);
        assert_eq!(order(0xff00), [8, 10, 12, 14, 9, 11, 13, 15]);
        assert_eq!((listed(0xffff), listed(0xff01_0000)), ("0-15".to_owned(), "16+24-31".to_owned()));
    }

    #[test]
    fn c4steps_halves_each_role_has_its_side() {
        let side = |role, entry, companion| side_of(role, entry, companion).map(|s| s.0);
        for role in [Role::Recording, Role::Render, Role::Submit, Role::D3dBg] {
            assert_eq!(side(role, 0, false), Some(Side::Record));
        }
        assert_eq!(side(Role::LarpOther, 0, true), Some(Side::Record));
        for role in [Role::Jobs, Role::Update, Role::TitleOther] {
            assert_eq!(side(role, 0, false), Some(Side::Jobs));
        }
        assert_eq!(side(Role::TitleOther, SOUND, false), Some(Side::Record));
        for role in [Role::Pipelines, Role::LarpOther, Role::Host, Role::Unknown] {
            assert_eq!(side(role, 0, false), None);
        }
        // The recording threads are first at their side's cores.
        assert!(side_of(Role::Recording, 0, false).unwrap().1 < side_of(Role::Render, 0, false).unwrap().1);
    }

    /// A thread of ours is bound and let go again, with the mask and the ideal processor it had.
    #[test]
    fn c4steps_halves_a_thread_gets_back_what_it_had() {
        use windows_sys::Win32::System::Threading::{GetCurrentThread, GetCurrentThreadId};
        std::thread::spawn(|| {
            // SAFETY: the calling thread, whose handle is open for this test.
            unsafe {
                let handle = open_ours(GetCurrentThreadId(), THREAD_SET_INFORMATION).unwrap();
                let asked = || {
                    let mut now = number(0);
                    assert_ne!(GetThreadIdealProcessorEx(handle, &mut now), 0);
                    now.Number
                };
                let was = asked();
                let mut ideal = number(0);
                let to = u8::from(was == 0);
                assert_ne!(SetThreadIdealProcessorEx(handle, &number(to), &mut ideal), 0);
                assert_eq!((ideal.Number, asked()), (was, to));
                let mask = SetThreadAffinityMask(handle, 0b11);
                assert_ne!(mask, 0);
                give_back(&Placed { handle: handle as usize, side: Side::Jobs, processor: to, mask, ideal });
                assert_eq!(asked(), was);
                assert_eq!(SetThreadAffinityMask(GetCurrentThread(), mask), mask);
                CloseHandle(handle);
            }
        })
        .join()
        .unwrap();
    }
}
