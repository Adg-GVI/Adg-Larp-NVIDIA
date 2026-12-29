// C3DROPIT. SPDX-License-Identifier: GPL-3.0-or-later
//! What a list is not told twice (cut `bind`, `crate::sixty::CUT_BIND`;
//! docs/topics/dropit-ports.md "What is in" (`bind`)). After
//! DropItLikeItsHot's `bindfast.rs` (larp-dilih), its PR #272 and larpcity/larp
//! #1557 (a draw's state set once), gamingwithhomie #1065 (root constants by
//! their changed words).
//!
//! - [`Noted`]: at every change of pipeline the bind tells the list the
//!   pipeline's name (`HostList::used_pipeline`: a lock and a search by
//!   string) and has it keep the pipeline and its root signature
//!   (`HostList::keep`: a lock and a set insert each). All three change
//!   nothing the second time.
//! - [`Refreshes`]: the asks for a copy's refresh the list has already.
//! - [`Given`]: the topology, viewports, scissors, blend factor, stencil
//!   reference and depth bounds the host list has: the title sets the same
//!   again before most draws.
//! - [`changed`]: the words of a block of root constants that are others
//!   than the list has.
//!
//! **What the host list loses.** A host list starts with nothing set, and
//! work of the layer's in the middle of a title list leaves state of its own.
//! Every such place tells the title's list already, because the pipeline, the
//! root signatures and the heaps are lost with it: `State::set_again` (a
//! host list that continues a cut one, DLSS, FSR, the sharpening and the
//! overlay after `after_foreign`, the pass that fills a depth plane by
//! `HostList::pass_state_left`) and `State::clear` (a reset). Both forget
//! [`Given`] whole. The compute passes of the layer (`host_compute_lost`,
//! the indirect arguments' passes) set a compute root signature and a
//! pipeline and none of what [`Given`] holds. Our lists never call
//! `ClearState` nor run a bundle. [`Noted`] and [`Refreshes`] hold facts
//! about a list's number (`HostList::id`, `HostList::refresh_key`), which is
//! another from each reset on.
//!
//! **Switched while a list records.** With the cut off every setter sends
//! and marks its state not known, so a list on which the cut goes on begins
//! from "not known". [`Noted`] and [`Refreshes`] are neither asked nor told
//! with the cut off; what they hold stays true (a list's names and kept
//! objects only grow until its reset).
//!
//! One thread at a time touches a list's state: the title's recording thread
//! or the companion that records in its place (`crate::defer`), in the
//! title's order, under the state's lock.

use windows::Win32::Foundation::RECT;
use windows::Win32::Graphics::Direct3D12::D3D12_VIEWPORT;

use crate::askwhy::Ask;
use crate::bindcount::{self, Kind, N};
use crate::host::{FastMap, HostList};
use crate::shadow::Shadow;

/// Whether the cut is on now.
#[inline]
pub(crate) fn on() -> bool {
    crate::sixty::cut(crate::sixty::CUT_BIND)
}

/// The pipelines (with root signature and name) one host list was told of
/// since its reset.
#[derive(Default)]
pub(crate) struct Noted {
    list: u64,
    told: FastMap<(usize, usize), Box<str>>,
}

impl Noted {
    /// Whether list number `list` must be told of pipeline `pso` with root
    /// signature `root` named `name`: not if it was, under this number. (A
    /// pipeline and root signature the list keeps cannot be released before
    /// its reset, so their addresses name them while the number lasts; the
    /// name is compared whole.)
    pub(crate) fn first(&mut self, list: u64, pso: usize, root: usize, name: &str) -> bool {
        if self.list != list {
            self.told.clear();
            self.list = list;
        }
        match self.told.get(&(pso, root)) {
            Some(told) if **told == *name => false,
            _ => {
                self.told.insert((pso, root), name.into());
                true
            }
        }
    }
}

/// Slots of [`Refreshes`].
const REFRESH_SLOTS: usize = 64;

/// The refreshes of copies that are not only held a list's draws asked for
/// under the list's `HostList::refresh_key`, one per slot by a hash (a later
/// ask takes the slot). While the key stands, an ask in it is in the list's
/// `refreshed` already and `HostList::defer_refresh` would do nothing: such
/// an ask skips the list's lock and its set. (The list holds each copy it
/// was asked to refresh until its reset, so an address names one copy while
/// the key stands.)
pub(crate) struct Refreshes {
    key: (u64, u64),
    slots: [(usize, u64, u64); REFRESH_SLOTS],
}

impl Default for Refreshes {
    fn default() -> Self {
        Self { key: (u64::MAX, u64::MAX), slots: [(0, 0, 0); REFRESH_SLOTS] }
    }
}

impl Refreshes {
    fn slot(copy: usize, address: u64, tag: u64) -> usize {
        let h = (copy as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ address.rotate_left(17) ^ tag.rotate_left(37);
        ((h ^ (h >> 32)) as usize) & (REFRESH_SLOTS - 1)
    }

    /// Whether `(copy, address, tag)` was asked under `key` already; noted
    /// if not.
    fn asked(&mut self, key: (u64, u64), copy: usize, address: u64, tag: u64) -> bool {
        if self.key != key {
            self.key = key;
            self.slots.fill((0, 0, 0));
        }
        let entry = (copy, address, tag);
        let slot = &mut self.slots[Self::slot(copy, address, tag)];
        if *slot == entry {
            return true;
        }
        *slot = entry;
        false
    }

    /// Whether the ask for `len` bytes at `address` of `shadow` (`exact`:
    /// `Shadow::refresh_exact`, which the list keeps apart) is to be left
    /// out. Never with the cut off, nor of a copy that is only held: its ask
    /// is a hold, answered by the list's `held_lately`.
    fn skips(&mut self, list: &HostList, shadow: &std::sync::Arc<Shadow>, address: u64, len: u64, exact: bool) -> bool {
        if !on() || shadow.only_held() {
            return false;
        }
        let len = len.min(shadow.left(address));
        let tag = len | u64::from(exact) << 63;
        let skips = self.asked(list.refresh_key(), std::sync::Arc::as_ptr(shadow) as usize, address, tag);
        bindcount::add(N::Refreshes, 1);
        bindcount::add(if skips { N::RefreshesSkipped } else { N::RefreshesTold }, 1);
        skips
    }

    /// `Shadow::refresh`, left out when the list has it.
    pub(crate) fn refresh(&mut self, list: &HostList, shadow: &std::sync::Arc<Shadow>, address: u64, len: u64, ask: Ask) {
        if !self.skips(list, shadow, address, len, false) {
            shadow.refresh(list, address, len, ask);
        }
    }

    /// `Shadow::refresh_exact`, left out when the list has it.
    pub(crate) fn refresh_exact(&mut self, list: &HostList, shadow: &std::sync::Arc<Shadow>, address: u64, len: u64, ask: Ask) {
        if !self.skips(list, shadow, address, len, true) {
            shadow.refresh_exact(list, address, len, ask);
        }
    }
}

/// The words of a block of root constants to send where the list has `had`
/// and the block is now `values` (as many, and not all the same): the first
/// that differs and how many to the last that does.
pub(crate) fn changed(had: &[u32], values: &[u32]) -> (usize, usize) {
    let first = had.iter().zip(values).position(|(a, b)| a != b).unwrap_or(0);
    let last = had.iter().zip(values).rposition(|(a, b)| a != b).unwrap_or(first);
    (first, last + 1 - first)
}

/// The state of a host list its title list set last and nothing lost since,
/// by kind; a kind not known is sent whatever it is. Compared by its bits.
#[derive(Default)]
pub(crate) struct Given {
    /// A bit per [`Kind`].
    known: u8,
    topology: i32,
    viewports: Vec<D3D12_VIEWPORT>,
    scissors: Vec<RECT>,
    blend: [u32; 4],
    stencil: u32,
    bounds: [u32; 2],
    /// C4MESH: it has the groups' numbers of mesh dispatches drawn as vertices, and may have their topology in the
    /// title's place (`crate::draw::meshverts`).
    pub(crate) numbers: bool,
    pub(crate) lent: bool,
}

fn viewport_bits(v: &D3D12_VIEWPORT) -> [u32; 6] {
    [v.TopLeftX, v.TopLeftY, v.Width, v.Height, v.MinDepth, v.MaxDepth].map(f32::to_bits)
}

impl Given {
    /// The host list has none of it now.
    pub(crate) fn lost(&mut self) {
        self.known = 0;
        (self.numbers, self.lent) = (false, false);
    }

    /// Whether `kind` must be sent, `same` saying whether what is known is
    /// what the title sets now. `on`: the cut; off, all is sent and not
    /// known after.
    fn sends(&mut self, on: bool, kind: Kind, same: bool) -> bool {
        let bit = 1 << kind as u8;
        if !on {
            self.known &= !bit;
            return true;
        }
        let sends = self.known & bit == 0 || !same;
        self.known |= bit;
        bindcount::add(N::StatesAsked, 1);
        bindcount::state(kind, sends);
        sends
    }

    pub(crate) fn topology(&mut self, on: bool, host: i32) -> bool {
        let same = self.topology == host;
        let sends = self.sends(on, Kind::Topology, same);
        self.topology = host;
        sends
    }

    pub(crate) fn viewports(&mut self, on: bool, viewports: &[D3D12_VIEWPORT]) -> bool {
        let same = self.viewports.len() == viewports.len()
            && self.viewports.iter().zip(viewports).all(|(a, b)| viewport_bits(a) == viewport_bits(b));
        let sends = self.sends(on, Kind::Viewports, same);
        if on && !same {
            self.viewports.clear();
            self.viewports.extend_from_slice(viewports);
        }
        sends
    }

    pub(crate) fn scissors(&mut self, on: bool, rects: &[RECT]) -> bool {
        let same = self.scissors == rects;
        let sends = self.sends(on, Kind::Scissors, same);
        if on && !same {
            self.scissors.clear();
            self.scissors.extend_from_slice(rects);
        }
        sends
    }

    /// `None` is the host's default, all ones.
    pub(crate) fn blend(&mut self, on: bool, factor: Option<&[f32; 4]>) -> bool {
        let bits = factor.copied().unwrap_or([1.0; 4]).map(f32::to_bits);
        let same = self.blend == bits;
        let sends = self.sends(on, Kind::Blend, same);
        self.blend = bits;
        sends
    }

    pub(crate) fn stencil(&mut self, on: bool, reference: u32) -> bool {
        let same = self.stencil == reference;
        let sends = self.sends(on, Kind::Stencil, same);
        self.stencil = reference;
        sends
    }

    pub(crate) fn depth_bounds(&mut self, on: bool, min: f32, max: f32) -> bool {
        let bits = [min, max].map(f32::to_bits);
        let same = self.bounds == bits;
        let sends = self.sends(on, Kind::DepthBounds, same);
        self.bounds = bits;
        sends
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::{BTreeSet, HashSet};

    struct Rng(u64);
    impl Rng {
        fn below(&mut self, n: u64) -> u64 {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            self.0 % n
        }
    }

    #[test]
    fn bindfast_once_per_list_and_pipeline() {
        let mut n = Noted::default();
        assert!(n.first(7, 0x100, 0x200, "a"));
        assert!(!n.first(7, 0x100, 0x200, "a"));
        // Another pipeline, root signature or name misses.
        assert!(n.first(7, 0x101, 0x200, "a"));
        assert!(n.first(7, 0x100, 0x201, "a"));
        assert!(n.first(7, 0x100, 0x200, "b"));
        // A new list number (a reset) misses everything.
        assert!(n.first(8, 0x101, 0x200, "a"));
        assert!(n.first(8, 0x100, 0x201, "a"));
        assert!(!n.first(8, 0x101, 0x200, "a"));
        // And back: list 7's number is gone.
        assert!(n.first(7, 0x101, 0x200, "a"));
    }

    /// What a list ends up with (names, kept objects) is the same with and
    /// without the skip, also where the cut goes off and on between binds.
    #[test]
    fn bindfast_same_notes_as_every_change() {
        #[derive(Default)]
        struct List {
            names: BTreeSet<String>,
            kept: HashSet<usize>,
        }
        impl List {
            fn tell(&mut self, pso: usize, root: usize, name: &str) {
                self.names.insert(name.to_owned());
                self.kept.insert(pso);
                self.kept.insert(root);
            }
        }
        let mut rng = Rng(0x1357_9BDF);
        let mut noted = Noted::default();
        let (mut old, mut new) = (List::default(), List::default());
        let (mut fewer, mut list, mut host_pipeline, mut on) = (0, 1, 0, true);
        for _ in 0..20_000 {
            if rng.below(500) == 0 {
                // A reset: the list's notes go, with a new number.
                (old, new, list, host_pipeline) = (List::default(), List::default(), list + 1, 0);
            }
            if rng.below(200) == 0 {
                on = !on;
            }
            // A few pipelines, some sharing a pipeline object or root under another name.
            let k = rng.below(12) as usize;
            let (pso, root, name) = (0x1000 + (k % 9) * 64, 0x9000 + (k % 4) * 64, format!("pipeline {}", k % 10));
            if host_pipeline == pso {
                continue;
            }
            host_pipeline = pso;
            old.tell(pso, root, &name);
            if !on || noted.first(list, pso, root, &name) {
                new.tell(pso, root, &name);
            } else {
                fewer += 1;
            }
            assert_eq!((&old.names, &old.kept), (&new.names, &new.kept));
        }
        assert!(fewer > 1000, "the skip took {fewer}");
    }

    /// The steps a list ends up with are the same with and without the
    /// skips: the list's own set is emptied by a title copy (a new epoch)
    /// and a reset (a new number), and both are in the key.
    #[test]
    fn bindfast_refreshes_leave_out_only_what_the_list_has() {
        let mut rng = Rng(0x2468_ACE1);
        let mut asked = Refreshes::default();
        let (mut key, mut had) = ((1u64, 0u64), HashSet::new());
        let (mut old, mut new, mut skipped) = (Vec::new(), Vec::new(), 0);
        for _ in 0..50_000 {
            match rng.below(300) {
                0 => (key, had) = ((key.0 + 1, 0), HashSet::new()),
                1 | 2 => (key, had) = ((key.0, key.1 + 1), HashSet::new()),
                _ => {}
            }
            let exact = rng.below(2);
            let ask = (0x4000 + rng.below(6) as usize * 64, 0x9000 + rng.below(2) * 16, (16 + rng.below(2)) | exact << 63);
            if had.insert(ask) {
                old.push((key, ask));
            }
            if asked.asked(key, ask.0, ask.1, ask.2) {
                skipped += 1;
                assert!(had.contains(&ask));
            } else if new.last() != Some(&(key, ask)) && !new.iter().rev().take_while(|s: &&((u64, u64), _)| s.0 == key).any(|s| s.1 == ask) {
                new.push((key, ask));
            }
        }
        assert_eq!(old, new);
        assert!(skipped > 5_000, "the skips took {skipped}");
    }

    #[test]
    fn bindfast_changed_words_make_the_block() {
        let mut rng = Rng(0xDEAD_BEEF);
        let mut list = vec![0u32; 24];
        let mut words = 0;
        for _ in 0..2_000 {
            let mut now = list.clone();
            for _ in 0..=rng.below(3) {
                now[rng.below(24) as usize] = rng.below(5) as u32;
            }
            if now == list {
                continue;
            }
            let (first, count) = changed(&list, &now);
            assert!(count > 0 && first + count <= now.len());
            words += count;
            list[first..first + count].copy_from_slice(&now[first..first + count]);
            assert_eq!(list, now);
        }
        assert!(words < 2_000 * 24);
        assert_eq!(changed(&[1, 2, 3], &[9, 2, 3]), (0, 1));
        assert_eq!(changed(&[1, 2, 3], &[1, 2, 9]), (2, 1));
        assert_eq!(changed(&[1, 2, 3], &[9, 2, 9]), (0, 3));
    }

    /// A host list that keeps what it is sent: whatever the title sets, what
    /// takes the state away and wherever the cut goes off and on, each draw
    /// finds the list as if every state had been sent.
    #[test]
    fn bindfast_host_state_is_the_titles_at_every_draw() {
        const ALL: usize = 6;
        let viewport = |v: u64| D3D12_VIEWPORT { Width: v as f32, Height: 1.0, MaxDepth: 1.0, ..Default::default() };
        let rect = |v: u64| RECT { right: v as i32, ..Default::default() };
        let mut rng = Rng(0xC3D0_B17D);
        let mut given = Given::default();
        // What the title set, and what the host list has (none: lost).
        let (mut title, mut host) = ([None::<u64>; ALL], [None::<u64>; ALL]);
        let (mut on, mut sent, mut skipped) = (true, 0, 0);
        fn set(given: &mut Given, on: bool, k: usize, v: u64, vp: D3D12_VIEWPORT, rc: RECT) -> bool {
            let f = v as f32 / 8.0;
            match k {
                0 => given.topology(on, v as i32 + 1),
                1 => given.viewports(on, &[vp]),
                2 => given.scissors(on, &[rc]),
                3 => given.blend(on, Some(&[f; 4])),
                4 => given.stencil(on, v as u32),
                _ => given.depth_bounds(on, 0.0, f),
            }
        }
        for _ in 0..100_000 {
            match rng.below(400) {
                // The cut goes off or on between two calls.
                0 | 1 => on = !on,
                // A reset, or a new host list whose title state is sent again (`set_again`).
                2 => {
                    given.lost();
                    (title, host) = ([None; ALL], [None; ALL]);
                }
                3 | 4 => {
                    given.lost();
                    host = [None; ALL];
                    for k in 0..ALL {
                        if let Some(v) = title[k] {
                            assert!(set(&mut given, on, k, v, viewport(v), rect(v)), "not sent after a loss");
                            host[k] = Some(v);
                        }
                    }
                }
                _ => {}
            }
            let (k, v) = (rng.below(ALL as u64) as usize, rng.below(3));
            title[k] = Some(v);
            if set(&mut given, on, k, v, viewport(v), rect(v)) {
                host[k] = Some(v);
                sent += 1;
            } else {
                assert!(on, "left out with the cut off");
                skipped += 1;
            }
            assert_eq!(title, host);
        }
        assert!(skipped > 10_000 && sent > 10_000, "{sent} sent, {skipped} skipped");
    }

    /// On the card: a block of root constants sent by its changed words reads
    /// as one sent whole, over dispatches of one list.
    #[test]
    fn bindfast_constants_sent_in_part_read_whole_on_the_card() {
        use crate::ported::testcard::{Card, compute_program, word};
        use windows::Win32::Graphics::Direct3D12::*;
        const WORDS: usize = 8;
        const RUNS: usize = 200;
        let mut card = Card::new();
        let code = compute_program(
            "cbuffer B : register(b0) { uint4 a; uint4 b; };\n\
             cbuffer C : register(b1) { uint run; };\n\
             RWStructuredBuffer<uint> seen : register(u0);\n\
             [numthreads(1, 1, 1)] void main() {\n\
                 for (uint i = 0; i < 4; i++) { seen[run * 8 + i] = a[i]; seen[run * 8 + 4 + i] = b[i]; }\n\
             }",
        );
        let root = crate::host::root_signature_from_params(
            &card.device,
            &[
                crate::host::root_param_constants(0, WORDS as u32),
                crate::host::root_param_constants(1, 1),
                crate::host::root_param_descriptor(D3D12_ROOT_PARAMETER_TYPE_UAV, 0),
            ],
        )
        .expect("a root signature");
        // SAFETY: a description that lives through the call.
        let pso: ID3D12PipelineState = unsafe {
            card.device
                .CreateComputePipelineState(&D3D12_COMPUTE_PIPELINE_STATE_DESC {
                    pRootSignature: std::mem::transmute_copy(&root),
                    CS: D3D12_SHADER_BYTECODE { pShaderBytecode: code.as_ptr().cast(), BytecodeLength: code.len() },
                    ..Default::default()
                })
                .expect("a pipeline")
        };
        let (_seen, data, gpu) = card.shared((4 * WORDS * RUNS) as u64);
        let mut rng = Rng(0x0BAD_CAFE);
        let mut blocks: Vec<[u32; WORDS]> = Vec::new();
        let l = card.list.clone();
        // SAFETY: an open list; the test's own objects, alive until it ran;
        // the words lie in their block.
        unsafe {
            l.SetComputeRootSignature(&root);
            l.SetPipelineState(&pso);
            l.SetComputeRootUnorderedAccessView(2, gpu);
            for run in 0..RUNS {
                let mut now = blocks.last().copied().unwrap_or_default();
                for _ in 0..=rng.below(2) {
                    now[rng.below(WORDS as u64) as usize] = 1 + rng.below(1 << 30) as u32;
                }
                let (first, count) = blocks.last().map_or((0, WORDS), |had| changed(had, &now));
                l.SetComputeRoot32BitConstants(0, count as u32, now[first..first + count].as_ptr().cast(), first as u32);
                l.SetComputeRoot32BitConstant(1, run as u32, 0);
                l.Dispatch(1, 1, 1);
                blocks.push(now);
            }
        }
        card.run();
        for (i, want) in blocks.iter().flatten().enumerate() {
            assert_eq!(word(data, i), *want, "word {} of dispatch {}", i % WORDS, i / WORDS);
        }
    }

    /// No viewports and another count are states of their own; -0.0 is
    /// another value than 0.0; no blend factor is all ones.
    #[test]
    fn bindfast_compares_bits_and_counts() {
        let v = D3D12_VIEWPORT::default();
        let mut g = Given::default();
        assert!(g.viewports(true, &[]), "not known yet");
        assert!(!g.viewports(true, &[]));
        assert!(g.viewports(true, &[v]));
        assert!(g.viewports(true, &[v, v]));
        assert!(g.viewports(true, &[v, D3D12_VIEWPORT { TopLeftX: -0.0, ..v }]));
        assert!(g.depth_bounds(true, 0.0, 1.0));
        assert!(g.depth_bounds(true, -0.0, 1.0));
        assert!(g.blend(true, None));
        assert!(!g.blend(true, Some(&[1.0; 4])));
        assert!(g.stencil(true, 0), "zero is not known before it is sent");
        assert!(!g.stencil(true, 0));
        // One kind sent with the cut off is not known after, the others are.
        assert!(g.stencil(false, 0));
        assert!(g.stencil(true, 0));
        assert!(!g.blend(true, None));
    }
}
