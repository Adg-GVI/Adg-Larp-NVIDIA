// C3BV. SPDX-License-Identifier: GPL-3.0-or-later
//! The buffers of a build call that one list uses once: the decoded inputs, the
//! host's instance descriptions and the layer's scratch (cut `rtpool`,
//! `crate::sixty::CUT_RTPOOL`; docs/topics/bv-ports.md "Ray-tracing builds").
//! After bandaid's `PooledUav` (`LARP_RT_TRANSIENT_POOL`), GPL-3.0-or-later.
//!
//! Each was placed for the call and destroyed behind the list. Now the list
//! holds it as lent, and what the list held goes back here as it is reset: after
//! the card has run it, the moment the buffer was destroyed before. The next call
//! that asks for its class takes it.
//!
//! What is in it does not count: a new piece of a heap holds what lay there
//! before, and every one of these is written before it is read. Its state does
//! not either: a buffer is in the common state at the start of every execution
//! and goes to unordered access by its first use, whatever it was made in.
//!
//! C3EHOOK (cut `rttops`, `crate::sixty::CUT_RTTOPS`): the top levels of one call
//! have their instance descriptions in one of these, each at a place of its own.
//! One list's buffer is no other list's before the card has run the first: what
//! lends it ([`Lent`]) is among what the list holds, and that goes in
//! `HostList::clear` or with the list itself, only after the list's last
//! submission finished. So the frame the card reads and the one being recorded
//! never share a buffer, nor a part of one.

use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};

use windows::Win32::Graphics::Direct3D12::{D3D12_RESOURCE_STATE_UNORDERED_ACCESS, ID3D12Resource};

use crate::host::HostList;

/// Classes are powers of two from the smallest piece of a heap to 32 MiB; what
/// is larger is made for its call, as before.
const LEAST: u64 = 64 << 10;
const MOST: u64 = 32 << 20;
/// The bytes kept idle at most.
const KEPT: u64 = 64 << 20;

/// C3EHOOK: [`KEPT`], twice that with the cut `rttops`. The bound was met in most windows by day and by night, with
/// 7 to 28 buffers a frame made beside it (c3fpsnewday2, c3fpsnewnight). What a frame used comes back at once: by the
/// vertices decoded and the instances of those runs some 45 MB of classes at 17 calls, twice that where the calls are
/// 42 (`buf_asked_mb` measures it). The largest finds no room first, and the one buffer of a call's top levels is that.
fn most(aged: bool) -> u64 {
    if aged { 2 * KEPT } else { KEPT }
}

/// C3EHOOK: whether the cut `rttops` is on: what is idle longest goes first then ([`Spares`]).
fn aged() -> bool {
    crate::sixty::cut(crate::sixty::CUT_RTTOPS)
}

fn class(size: u64) -> Option<u64> {
    (size <= MOST).then(|| size.max(LEAST).next_power_of_two())
}

/// Idle buffers with their classes, and their bytes (`B`: the host's buffer; the rules ask nothing of it).
///
/// C3EHOOK (`aged`, the cut `rttops`): the one let go last is taken first, so what no frame asks for any more grows
/// old, and at the bound the oldest go for the one that comes back. Without it a pool filled once with classes nobody
/// asks for refuses every buffer after.
struct Spares<B = ID3D12Resource> {
    idle: Vec<(u64, B)>,
    bytes: u64,
}

impl<B> Spares<B> {
    /// An idle one of `class`.
    fn take(&mut self, class: u64, aged: bool) -> Option<B> {
        let of_it = |b: &(u64, B)| b.0 == class;
        let at = if aged { self.idle.iter().rposition(of_it) } else { self.idle.iter().position(of_it) };
        let at = at?;
        self.bytes -= class;
        Some(if aged { self.idle.remove(at).1 } else { self.idle.swap_remove(at).1 })
    }

    /// `buffer` of `class` is idle, with `most` bytes of them at most: itself where there is no room, and the older
    /// ones that go for it. Without the cut none goes but for what it left over the bound.
    fn back(&mut self, class: u64, buffer: B, most: u64, aged: bool) -> (Option<B>, Vec<B>) {
        let mut older = Vec::new();
        while (self.bytes > most || aged && self.bytes + class > most) && !self.idle.is_empty() {
            let (its, old) = self.idle.remove(0);
            self.bytes -= its;
            older.push(old);
        }
        if self.bytes + class > most {
            return (Some(buffer), older);
        }
        self.bytes += class;
        self.idle.push((class, buffer));
        (None, older)
    }
}

static SPARES: Mutex<Spares> = Mutex::new(Spares { idle: Vec::new(), bytes: 0 });

fn spares() -> std::sync::MutexGuard<'static, Spares> {
    SPARES.lock().unwrap_or_else(|e| e.into_inner())
}

/// Buffers asked for since the last line: taken again, made for the pool, made
/// for their call alone.
static COUNTS: [AtomicU64; 3] = [const { AtomicU64::new(0) }; 3];
/// C3EHOOK, since the last line: the bytes of the classes asked for, and the top levels whose instance descriptions
/// lay in their call's one buffer ([`together`]).
static ASKED: AtomicU64 = AtomicU64::new(0);
static TOPS: AtomicU64 = AtomicU64::new(0);

/// C3EHOOK: `n` top levels of a call have their instance descriptions in one buffer.
pub(super) fn together(n: usize) {
    TOPS.fetch_add(n as u64, Relaxed);
}

/// A buffer the list that holds this uses; idle again when it is dropped.
struct Lent(u64, Option<ID3D12Resource>);

impl Drop for Lent {
    fn drop(&mut self) {
        let Some(buffer) = self.1.take() else { return };
        let aged = aged();
        let gone = spares().back(self.0, buffer, most(aged), aged);
        // (Destroyed with the lock let go.)
        drop(gone);
    }
}

/// A buffer of at least `size` bytes that shaders may write, for `list` alone
/// until it is reset; `what` as `super::buffer` has it.
#[track_caller]
pub(super) fn buffer(list: &HostList, size: u64, what: &'static str) -> Option<ID3D12Resource> {
    let class = if crate::sixty::cut(crate::sixty::CUT_RTPOOL) { class(size) } else { None };
    let Some(class) = class else {
        COUNTS[2].fetch_add(1, Relaxed);
        return super::buffer(size, D3D12_RESOURCE_STATE_UNORDERED_ACCESS, what);
    };
    let idle = spares().take(class, aged());
    COUNTS[usize::from(idle.is_none())].fetch_add(1, Relaxed);
    ASKED.fetch_add(class, Relaxed);
    let buffer = match idle {
        Some(buffer) => buffer,
        None => super::buffer(class, D3D12_RESOURCE_STATE_UNORDERED_ACCESS, what)?,
    };
    list.hold(Box::new(Lent(class, Some(buffer.clone()))));
    Some(buffer)
}

/// The part of the line `c3bv rtread:` about these, a frame.
pub(super) fn said(frames: f64) -> String {
    let [again, made, own] = COUNTS.each_ref().map(|c| c.swap(0, Relaxed) as f64 / frames);
    let kept = spares().bytes as f64 / 1e6;
    let on = u8::from(crate::sixty::cut(crate::sixty::CUT_RTPOOL));
    let (asked, tops) = (ASKED.swap(0, Relaxed) as f64 / 1e6 / frames, TOPS.swap(0, Relaxed) as f64 / frames); // C3EHOOK
    format!(
        "buffers: rtpool={on} buf_again={again:.2} buf_made={made:.2} buf_own={own:.2} buf_kept_mb={kept:.1} \
         buf_asked_mb={asked:.1} rttops={} tops_together={tops:.2}",
        u8::from(aged())
    )
}

#[cfg(test)]
mod tests {
    use super::super::kept::bench::{Bench, Shared, random};
    use super::super::{INSTANCES, INSTANCES_ROOT, Pass, instances_len, pass};
    use super::*;
    use crate::host::transition;
    use windows::Win32::Graphics::Direct3D12::*;
    use windows::core::Interface;

    #[test]
    fn classes_hold_their_sizes() {
        assert_eq!(class(1), Some(LEAST));
        assert_eq!(class(LEAST), Some(LEAST));
        assert_eq!(class(LEAST + 1), Some(2 * LEAST));
        assert_eq!(class(MOST), Some(MOST));
        assert_eq!(class(MOST + 1), None);
    }

    /// What a list held comes back when it lets go, is given to the next ask of
    /// its class alone, and never more is kept than the bound.
    #[test]
    fn a_buffer_is_used_again_after_its_list_only() {
        let make = |size: u64| super::super::buffer(size, D3D12_RESOURCE_STATE_UNORDERED_ACCESS, "a test's").expect("a buffer");
        let take = |class: u64| spares().take(class, aged());
        // (A class no build of another test asks for.)
        const CLASS: u64 = MOST;
        let first = make(CLASS);
        let lent = Lent(CLASS, Some(first.clone()));
        assert!(take(CLASS).is_none(), "given while its list holds it");
        drop(lent);
        let again = take(CLASS).expect("idle once the list let go");
        assert_eq!(again.as_raw(), first.as_raw());
        for _ in 0..4 {
            drop(Lent(CLASS, Some(again.clone())));
        }
        assert!(spares().bytes <= most(aged()));
        while take(CLASS).is_some() {}
    }

    /// C3EHOOK: at the bound the oldest make room for what comes back, and the newest is taken first; without the cut
    /// what comes back at the bound goes.
    #[test]
    fn at_the_bound_the_idle_longest_goes() {
        let mut s = Spares { idle: Vec::new(), bytes: 0 };
        for (n, class) in [4u64, 4, 1, 1, 2].into_iter().enumerate() {
            assert_eq!(s.back(class, n, 12, true), (None, vec![]));
        }
        assert_eq!(s.bytes, 12);
        assert_eq!(s.take(1, true), Some(3));
        // 3 more than there is room for: the oldest alone goes.
        assert_eq!(s.back(4, 5, 12, true), (None, vec![0]));
        assert_eq!(s.idle, [(4, 1), (1, 2), (2, 4), (4, 5)]);
        assert_eq!((s.take(4, true), s.take(8, true)), (Some(5), None));
        assert_eq!(s.bytes, 7);
        // More than the bound is not kept.
        assert_eq!(s.back(16, 6, 12, true), (Some(6), vec![1, 2, 4]));
        assert_eq!(s.bytes, 0);
        for n in 0..3 {
            assert_eq!(s.back(4, n, 12, false), (None, vec![]));
        }
        assert_eq!(s.back(4, 3, 12, false), (Some(3), vec![]));
        assert_eq!(s.take(4, false), Some(0));
        assert_eq!(s.back(4, 4, 8, false), (Some(4), vec![]));
        assert_eq!(s.bytes, 8);
        // The cut goes off with more there than the bound without it: the oldest go until the rest is within.
        assert_eq!(s.idle, [(4, 2), (4, 1)]);
        assert_eq!(s.back(4, 5, 6, false), (Some(5), vec![2]));
        assert_eq!((s.bytes, s.back(2, 6, 6, false)), (4, (None, vec![])));
    }

    /// Top levels for the instance pass: random instances that name bottom levels of a table, none, or one that is
    /// not there.
    struct Tops {
        pass: Pass,
        words: Vec<Vec<[u32; 16]>>,
        table: Vec<u64>,
        source: Shared,
        /// Where each top level's instances begin in `source`.
        starts: Vec<u64>,
        pairs: Shared,
        offsets: Shared,
        misses: Shared,
        array: Shared,
    }

    impl Tops {
        fn new(bench: &Bench, tops: usize, seed: u64) -> Tops {
            let mut next = random(seed);
            // Pairs of a title address and the host's, in the order of the first.
            let table: Vec<u64> =
                (0..200u64).flat_map(|n| [0x2_0000_0000 + ((n * n) << 8), 0x9_0000_0000 + (n << 16)]).collect();
            let mut words: Vec<Vec<[u32; 16]>> = Vec::new();
            for _ in 0..tops {
                let mut top = Vec::new();
                for _ in 0..1 + next() % 300 {
                    let mut w: [u32; 16] = std::array::from_fn(|_| next());
                    let named: u64 = match next() % 8 {
                        0 => 0,
                        1 => 0x2_0000_0080,
                        _ => table[2 * (next() as usize % (table.len() / 2))],
                    };
                    (w[14], w[15]) = (named as u32, (named >> 32) as u32);
                    top.push(w);
                }
                words.push(top);
            }
            let (mut all, mut starts) = (Vec::<u32>::new(), Vec::new());
            for (k, top) in words.iter().enumerate() {
                // (Off 16 bytes, as the title's ring may give them.)
                let start = all.len().next_multiple_of(4) + k % 4;
                all.resize(start, 0);
                starts.push(4 * start as u64);
                all.extend(top.iter().flatten());
            }
            let pairs: Vec<u32> = table.iter().flat_map(|&v| [v as u32, (v >> 32) as u32]).collect();
            let offsets: Vec<u32> = (0..table.len() as u32 / 2).collect();
            Tops {
                pass: pass(bench.device(), "instances with their copies", INSTANCES, &INSTANCES_ROOT).expect("the pass"),
                source: bench.shared(&all),
                starts,
                pairs: bench.shared(&pairs),
                offsets: bench.shared(&offsets),
                misses: bench.shared(&[0; 64]),
                array: bench.shared(&[0; 300]),
                words,
                table,
            }
        }

        fn count(&self, k: usize) -> u32 {
            self.words[k].len() as u32
        }

        /// The bytes of all in one buffer, and where in it each one's are, as `super::super::record_call` puts them.
        fn places(&self) -> (u64, Vec<u64>) {
            let (mut all, mut places) = (0, Vec::new());
            for k in 0..self.words.len() {
                places.push(all);
                all += instances_len(self.count(k));
            }
            (all, places)
        }

        /// The pass of each, into the address `to` says.
        fn record(&self, l: &HostList, to: impl Fn(usize) -> u64) {
            self.pass.bind(l);
            for k in 0..self.words.len() {
                let source = self.source.gpu + self.starts[k];
                let constants = [self.count(k), self.table.len() as u32 / 2, (source & 15) as u32, 0];
                // SAFETY: an open list, live buffers.
                unsafe {
                    l.list.SetComputeRoot32BitConstants(0, 4, constants.as_ptr().cast(), 0);
                    l.list.SetComputeRootShaderResourceView(1, source & !15);
                    l.list.SetComputeRootShaderResourceView(2, self.pairs.gpu);
                    l.list.SetComputeRootShaderResourceView(3, self.offsets.gpu);
                    l.list.SetComputeRootUnorderedAccessView(4, to(k));
                    l.list.SetComputeRootUnorderedAccessView(5, self.misses.gpu);
                    l.list.SetComputeRootUnorderedAccessView(6, self.array.gpu);
                    l.list.Dispatch(self.count(k).div_ceil(64), 1, 1);
                }
            }
        }

        /// What the pass is to make of top level `k`'s instances.
        fn expected(&self, k: usize) -> Vec<u32> {
            let made = |w: &[u32; 16]| {
                let mut w = *w;
                w[13] &= 0x0FFF_FFFF;
                let named = u64::from(w[14]) | (u64::from(w[15]) << 32);
                match self.table.chunks_exact(2).find(|p| p[0] == named) {
                    Some(p) => (w[14], w[15]) = (p[1] as u32, (p[1] >> 32) as u32),
                    None if named == 0 => {}
                    None => (w[12], w[14], w[15]) = (w[12] & 0x00FF_FFFF, 0, 0),
                }
                w
            };
            self.words[k].iter().flat_map(made).collect()
        }
    }

    fn gpu(buffer: &ID3D12Resource) -> u64 {
        // SAFETY: a live buffer.
        unsafe { buffer.GetGPUVirtualAddress() }
    }

    /// C3EHOOK `rttops`: 37 top levels in one buffer: each one's bytes are those the pass writes into a buffer of its
    /// own, and no two places meet.
    #[test]
    fn top_levels_in_one_buffer_are_those_in_their_own() {
        let bench = Bench::new();
        let tops = Tops::new(&bench, 37, 0x5EED_0E01);
        let (all, places) = tops.places();
        let l = bench.list();
        let of = |size: u64| buffer(&l, size, "a test's instances").expect("a buffer");
        let one = of(all);
        let own: Vec<ID3D12Resource> = (0..37).map(|k| of(u64::from(tops.count(k)) * 64)).collect();
        tops.record(&l, |k| gpu(&one) + places[k]);
        tops.record(&l, |k| gpu(&own[k]));
        bench.run(&l);
        // (`l` stands, so the buffers are still its own.)
        let (from_one, from_own) = (bench.room(all), bench.room(all));
        let back = bench.list();
        // SAFETY: an open list; live buffers in the common state that hold the bytes named.
        unsafe {
            back.list.CopyBufferRegion(&from_one.buffer, 0, &one, 0, all);
            for (k, own) in own.iter().enumerate() {
                back.list.CopyBufferRegion(&from_own.buffer, places[k], own, 0, u64::from(tops.count(k)) * 64);
            }
        }
        bench.run(&back);
        for (k, &place) in places.iter().enumerate() {
            let expected = tops.expected(k);
            let end = place + 4 * expected.len() as u64;
            assert!(place.is_multiple_of(256) && end <= places.get(k + 1).copied().unwrap_or(all), "top level {k}'s place");
            let words = place as usize / 4..end as usize / 4;
            assert!(from_one.words()[words.clone()] == expected[..], "top level {k} in the one buffer");
            assert!(from_own.words()[words] == expected[..], "top level {k} in its own");
        }
    }

    /// C3EHOOK `rttops`: frames' top levels are recorded and sent while the card has not begun those before (its queue
    /// stands at a fence): no two frames share a part of a buffer, and each reads what was written for it.
    #[test]
    fn a_frame_is_written_beside_the_one_the_card_reads() {
        let bench = Bench::new();
        let frames = [0x5EED_0E02, 0x5EED_0E03, 0x5EED_0E04].map(|seed| Tops::new(&bench, 9, seed));
        bench.shut();
        let mut sent = Vec::new();
        for tops in &frames {
            let (all, places) = tops.places();
            let l = bench.list();
            let out = buffer(&l, all, "a test's instances").expect("a buffer");
            tops.record(&l, |k| gpu(&out) + places[k]);
            let back = bench.room(all);
            let (from, to) = (D3D12_RESOURCE_STATE_UNORDERED_ACCESS, D3D12_RESOURCE_STATE_COPY_SOURCE);
            // SAFETY: an open list, live buffers in the states named.
            unsafe {
                l.list.ResourceBarrier(&[transition(&out, from, to)]);
                l.list.CopyBufferRegion(&back.buffer, 0, &out, 0, all);
            }
            bench.send(&l);
            sent.push((l, out, back, all, places));
        }
        bench.open();
        bench.wait();
        for (n, a) in sent.iter().enumerate() {
            for b in &sent[..n] {
                assert!(gpu(&a.1) >= gpu(&b.1) + b.3 || gpu(&b.1) >= gpu(&a.1) + a.3, "two frames' buffers meet");
            }
        }
        for (n, (tops, (_, _, back, _, places))) in frames.iter().zip(&sent).enumerate() {
            for (k, &place) in places.iter().enumerate() {
                let expected = tops.expected(k);
                assert!(back.words()[place as usize / 4..][..expected.len()] == expected[..], "frame {n}, top level {k}");
            }
        }
    }
}
