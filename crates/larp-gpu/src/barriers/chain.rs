//! C3DROPIT `waits` ([`crate::sixty::CUT_WAITS`]): the title's barriers inside a chain of
//! compute passes wait for compute work only (docs/topics/dropit-ports.md "Fourth: card time,
//! the same picture").
//!
//! From DropItLikeItsHot's `barriers/loom.rs`: the Atlas package's Loom (C27, C32, C33, C41,
//! C42), GPL-3.0-or-later. Its rules, with the holes named below closed, and hooked another way:
//! the reference calls its `work` by hand ahead of each title call that records something; here
//! the host list's own D3D12 interface is behind [`List`], whose `Deref` ends the chain and
//! records what is held back first. Whatever records into a title's host list, now or later
//! added (draws, copies, clears, resolves, queries, the twins' copies, legacy barriers, ray
//! tracing, NGX, FSR, the overlay, the list's close), reaches it through that `Deref`, on the
//! title's thread or on a companion (`crate::defer`). Only what orders no work goes by
//! [`List::quiet`]: root arguments, pipelines, heaps, fixed-function state, markers, timestamps.
//!
//! # The chain
//!
//! A global entry that orders all work (level 2) or all shading (level 1) before it for the same
//! after it starts a chain: of a pass W before it and a barrier B after it, W is ordered before
//! the compute scope of what follows the start, and B after that compute scope as soon as B's
//! SyncBefore names compute (D3D12's barriers chain where one's SyncAfter meets the next one's
//! SyncBefore). Since the start only compute ran, as anything else ends the chain. So B's
//! SyncBefore needs to name compute only. Level 1 holds for entries that name shading stages
//! alone. The start must also have made the writes before it available, which B's AccessBefore
//! no longer does for stages it stops naming: its AccessBefore names unordered access (the one
//! write of a shading stage) or any access, and at level 2 an entry with any access before is
//! narrowed only behind a start that had any access before.
//!
//! Kept wide, beyond the reference:
//! - an entry on a texture that an entry of the chain handed on to other stages without compute
//!   (pixels alone): the two changes of layout would not be ordered; and those stages in every
//!   global entry's SyncBefore that named them; in a level-1 chain, and behind an indirect
//!   dispatch, also the stages a global entry handed something on to without compute (a copy
//!   before the chain, which a start of shading does not order; the record's fetch);
//! - EXECUTE_INDIRECT in SyncBefore, where the entry named it and an indirect dispatch of the
//!   chain fetched its record.
//!
//! # Ahead of a dispatch
//!
//! A title call's barriers are held until the list's next command. If that is a dispatch, a
//! SyncAfter of shading stages alone becomes compute, and the wait of the graphics stages is owed
//! ([`State::owed`]): one global barrier from compute to all shading, recorded ahead of the
//! list's next work that is not a dispatch, ahead of a title entry that waits for a graphics
//! stage and not for compute (it would stand beside the narrowed barrier, not behind it), or not
//! at all where a title entry since says the same.
//!
//! All of it hangs on what the list holds, not on the cut: a cut that goes off in the middle of a
//! list leaves nothing held or owed behind.

use std::ops::Deref;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
use std::sync::{Mutex, MutexGuard};

use windows::Win32::Graphics::Direct3D12::{ID3D12GraphicsCommandList, ID3D12GraphicsCommandList7};
use windows::core::Interface;

use super::{
    ACCESS_COMMON, ACCESS_CONSTANT_BUFFER, ACCESS_COPY_SOURCE, ACCESS_SHADER_RESOURCE, ACCESS_UNORDERED_ACCESS, Global,
    LAYOUT_COMMON, LAYOUT_DIRECT_GENERIC_READ, LAYOUT_GENERIC_READ, LAYOUT_SHADER_RESOURCE, LAYOUT_UNORDERED_ACCESS,
    SYNC_ALL, SYNC_ALL_SHADING, SYNC_COMPUTE_SHADING, SYNC_COPY, SYNC_EXECUTE_INDIRECT, SYNC_IMAGE, SYNC_NONE, Texture,
};

use crate::rt::join::{By, Held}; // C4RTJOIN

/// The shading stages the title names: vertex, pixel, compute, all of them.
const SYNC_SHADING: u32 = 0x8 | 0x10 | SYNC_COMPUTE_SHADING | SYNC_ALL_SHADING;
/// What names compute: all work, all shading, compute.
const SYNC_HAS_COMPUTE: u32 = SYNC_ALL | SYNC_COMPUTE_SHADING | SYNC_ALL_SHADING;
/// All work or all shading.
const BROAD: u32 = SYNC_ALL | SYNC_ALL_SHADING;
/// The accesses a compute stage has.
const ACCESS_COMPUTE: u32 = ACCESS_CONSTANT_BUFFER | ACCESS_UNORDERED_ACCESS | ACCESS_SHADER_RESOURCE;

/// A title list's host list: its D3D12 interfaces, and what of the title's barriers waits to be
/// recorded into it (the module's notes).
pub(crate) struct List {
    raw: ID3D12GraphicsCommandList,
    /// The same list, for its `Barrier` (`crate::barriers`): cast once when the list is made.
    seven: ID3D12GraphicsCommandList7,
    /// Whether [`State`] holds anything: a chain, barriers, a wait owed; or [`List::builds`] some. (One thread at a time
    /// records a list, and hands it on through a lock: `crate::defer`.)
    live: AtomicBool,
    /// A dispatch of the title's ran since its last barrier for all memory ([`hands_over`]).
    unhanded: AtomicBool,
    state: Mutex<State>,
    /// C4RTJOIN: ray-tracing builds held for the next call's (`crate::rt::join`). While there are any,
    /// [`State`] holds nothing.
    builds: Mutex<Option<Held>>,
}

impl List {
    pub(crate) fn new(raw: ID3D12GraphicsCommandList) -> windows::core::Result<List> {
        Ok(List {
            seven: raw.cast()?,
            raw,
            live: AtomicBool::new(false),
            unhanded: AtomicBool::new(false),
            state: Mutex::default(),
            builds: Mutex::new(None),
        })
    }

    /// The list, for a call that is no work and orders none (state for later work, a marker, a
    /// timestamp), or for its identity: nothing held is recorded and the chain goes on.
    #[inline]
    pub(crate) fn quiet(&self) -> &ID3D12GraphicsCommandList {
        &self.raw
    }

    /// The list with `Barrier`, for a barrier of the layer's own or work behind one: as [`Deref`].
    #[inline]
    pub(crate) fn seven(&self) -> &ID3D12GraphicsCommandList7 {
        self.work();
        &self.seven
    }

    /// [`List::quiet`] with `Barrier`: for a wait between two dispatches of the layer's and the
    /// title's that stands behind everything held ([`List::dispatching`] before it).
    #[inline]
    pub(crate) fn quiet_seven(&self) -> &ID3D12GraphicsCommandList7 {
        &self.seven
    }

    /// The list for a dispatch recorded now (`indirect`: its record is fetched by the card):
    /// barriers held are recorded, narrowed for it, and the chain goes on.
    #[inline]
    pub(crate) fn dispatching(&self, indirect: bool) -> &ID3D12GraphicsCommandList {
        self.unhanded.store(true, Relaxed);
        if self.live.load(Relaxed) {
            self.dispatched(crate::sixty::cut(crate::sixty::CUT_WAITS), indirect);
        }
        &self.raw
    }

    /// A title call's entries, about to be recorded (the texture entries' textures held by the
    /// list): true when they are held for the list's next command, narrowed inside a chain.
    /// False, with the cut off: the caller records them ([`List::seven`]).
    #[inline]
    pub(crate) fn title(&self, globals: &[Global], textures: &[Texture]) -> bool {
        if !crate::sixty::cut(crate::sixty::CUT_WAITS) {
            return false;
        }
        self.held(globals, textures);
        true
    }

    /// The list is opened anew: nothing held. (Its close recorded what was: a list is closed
    /// through [`Deref`].)
    pub(crate) fn opened(&self) {
        self.unhanded.store(false, Relaxed);
        if self.live.swap(false, Relaxed) {
            if let Some(held) = self.held_builds().take() {
                held.lost();
            }
            let mut s = self.state();
            count(LOST, u64::from(s.pending()) + u64::from(s.owed.is_some()));
            *s = State::default();
        }
    }

    /// Whether a title call of these entries needs [`HANDOVER`] beside them ([`hands_over`]).
    pub(crate) fn hands_over(&self, globals: &[Global], textures: &[Texture]) -> bool {
        let (adds, unhanded) = hands_over(self.unhanded.load(Relaxed), globals, textures);
        self.unhanded.store(unhanded, Relaxed);
        adds
    }

    /// C4RTJOIN: the ray-tracing builds held, taken: the caller records them, or holds them again
    /// ([`List::hold_builds`]) behind passes that may run ahead of them.
    #[inline]
    pub(crate) fn builds(&self) -> Option<Held> {
        if self.live.load(Relaxed) { self.held_builds().take() } else { None }
    }

    /// C4RTJOIN: holds `held` until the next build call takes it or anything else is recorded.
    pub(crate) fn hold_builds(&self, held: Held) {
        self.work();
        *self.held_builds() = Some(held);
        self.live.store(true, Relaxed);
    }

    fn held_builds(&self) -> MutexGuard<'_, Option<Held>> {
        self.builds.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// The builds held are recorded, ahead of whatever is next.
    fn build(&self) {
        let held = self.held_builds().take();
        if let Some(held) = held {
            held.record(&self.seven, By::Work);
        }
    }

    #[inline]
    fn work(&self) {
        if self.live.load(Relaxed) {
            self.worked();
        }
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    #[cold]
    fn worked(&self) {
        self.build();
        let mut s = self.state();
        s.work(&mut |g, t| super::title_record(&self.seven, g, t));
        self.live.store(false, Relaxed);
    }

    #[cold]
    fn dispatched(&self, on: bool, indirect: bool) {
        self.build();
        let mut s = self.state();
        s.dispatch(on, indirect, &mut |g, t| super::title_record(&self.seven, g, t));
        self.live.store(s.live(), Relaxed);
    }

    fn held(&self, globals: &[Global], textures: &[Texture]) {
        self.build();
        let mut s = self.state();
        s.title(globals, textures, &mut |g, t| super::title_record(&self.seven, g, t));
        self.live.store(true, Relaxed);
    }
}

impl Deref for List {
    type Target = ID3D12GraphicsCommandList;

    /// The list for work that is not a dispatch: what is held is recorded, the chain ends.
    #[inline]
    fn deref(&self) -> &ID3D12GraphicsCommandList {
        self.work();
        &self.raw
    }
}

/// The buffers a compute pass wrote, for the draws behind it: their shaders and their indirect
/// arguments (docs/topics/dropit-ports.md "Compute handed to draws").
pub(crate) const HANDOVER: Global = Global {
    sync: [SYNC_COMPUTE_SHADING, SYNC_ALL_SHADING | SYNC_EXECUTE_INDIRECT],
    access: [ACCESS_UNORDERED_ACCESS, ACCESS_SHADER_RESOURCE | super::ACCESS_INDIRECT_ARGUMENT],
};

/// Whether a title call needs [`HANDOVER`] beside its entries, and whether dispatches are left
/// `unhanded` behind it. The console waits for whole stages of its pipeline whatever resource a
/// barrier names, so the title names only textures where a pass goes from compute to a target or
/// a depth buffer and relies on it for the buffers the compute wrote; the host orders what is
/// named alone.
fn hands_over(unhanded: bool, globals: &[Global], textures: &[Texture]) -> (bool, bool) {
    let written = |g: &Global| {
        g.sync[0] & SYNC_HAS_COMPUTE != 0 && (g.access[0] == ACCESS_COMMON || g.access[0] & ACCESS_UNORDERED_ACCESS != 0)
    };
    if !unhanded || globals.iter().any(written) {
        return (false, false);
    }
    let adds = textures
        .iter()
        .any(|t| t.sync[0] & SYNC_HAS_COMPUTE != 0 && t.sync[1] & (super::SYNC_DEPTH_STENCIL | super::SYNC_RENDER_TARGET) != 0);
    (adds, !adds)
}

/// Where barriers go: one `Barrier` call of these entries.
type Out<'a> = &'a mut dyn FnMut(&[Global], &[Texture]);

#[derive(Default)]
struct State {
    /// The chain: 0 none, 1 since an all-shading entry, 2 since an all-work one.
    level: u8,
    /// A level-2 chain's start had any access before.
    any: bool,
    /// A dispatch of the chain had its record fetched by the card.
    indirect: bool,
    /// The textures an entry of the chain handed on to stages without compute, and the stages
    /// something was handed on to so.
    apart: Vec<usize>,
    apart_sync: u32,
    /// One title call's entries, held.
    globals: Vec<Global>,
    textures: Vec<Texture>,
    /// The graphics stages' wait owed for entries narrowed to compute: their accesses after,
    /// [`ACCESS_COMMON`] for any.
    owed: Option<u32>,
}

// SAFETY: the textures held point at resources the host list holds until its reset
// (`crate::host::HostList::stated`), and they are recorded at its close at the latest.
unsafe impl Send for State {}

impl State {
    fn pending(&self) -> bool {
        !(self.globals.is_empty() && self.textures.is_empty())
    }

    fn live(&self) -> bool {
        self.level > 0 || self.owed.is_some() || self.pending()
    }

    /// A title call's entries: narrowed inside the chain, then held.
    fn title(&mut self, globals: &[Global], textures: &[Texture], out: Out) {
        count(CALLS, 1);
        count(ENTRIES, (globals.len() + textures.len()) as u64);
        if self.pending() {
            // Nothing between two title calls: the first as it is.
            count(AGAIN, 1);
            self.send(out);
        }
        // An entry that waits for a graphics stage and not for compute is not behind a barrier
        // narrowed to compute: the graphics stages' wait goes between the two.
        let apart = |sync: u32| sync & SYNC_HAS_COMPUTE == 0 && sync & SYNC_SHADING != 0;
        if self.owed.is_some() && (globals.iter().any(|g| apart(g.sync[0])) || textures.iter().any(|t| apart(t.sync[0]))) {
            self.settle(out);
        }
        self.globals.extend_from_slice(globals);
        self.textures.extend_from_slice(textures);

        // The start the call makes, from its own words, before any narrowing.
        let start = globals.iter().filter_map(start_of).max();
        // A texture left a layout compute does not use (a target, a copy's): the chain ends
        // there, unless the same call starts one.
        let ends = textures.iter().any(|t| !compute_layout(t.layout[0]));
        if self.level > 0 && ends {
            count(TEXTURE_ENDS, 1);
            self.level = 0;
        }
        if self.level > 0 {
            let chain = Chain { level: self.level, any: self.any, indirect: self.indirect, apart: self.apart_sync };
            for g in &mut self.globals {
                if let Some(sync) = chain.global(g) {
                    g.sync[0] = sync;
                    count(GLOBALS_BEFORE, 1);
                }
            }
            for t in &mut self.textures {
                if self.apart.contains(&(t.resource as usize)) {
                    continue;
                }
                if let Some((sync, access)) = chain.texture(t) {
                    count(if t.access[0] & ACCESS_COPY_SOURCE != 0 { READS_BEFORE } else { TEXTURES_BEFORE }, 1);
                    (t.sync[0], t.access[0]) = (sync, access);
                }
            }
        } else {
            self.apart.clear();
            self.apart_sync = 0;
            self.indirect = false;
        }
        // (A chain that stands keeps what it has: the new start stands behind it, and may have
        // been narrowed by it.)
        if let Some((level, any)) = start {
            if level > self.level {
                count(STARTS, u64::from(self.level == 0));
                (self.level, self.any) = (level, any);
            } else if level == self.level {
                self.any |= any;
            }
        }
        if self.level > 0 {
            // What a level-1 start does not order (a copy, a target's writes before the chain) may
            // be handed on to pixels alone by any entry; so may the fetch of an indirect record, and
            // what an entry before kept from compute.
            if self.level == 1 || self.indirect || self.apart_sync != 0 {
                for g in &self.globals {
                    if g.sync[1] & SYNC_HAS_COMPUTE == 0 {
                        self.apart_sync |= g.sync[1];
                    }
                }
            }
            // (By texture, until the chain ends: an entry may name some of its subresources.)
            for t in &self.textures {
                let at = t.resource as usize;
                if t.sync[1] & SYNC_HAS_COMPUTE == 0 {
                    self.apart_sync |= t.sync[1];
                    if !self.apart.contains(&at) {
                        self.apart.push(at);
                    }
                }
            }
        }
    }

    /// A dispatch is next: what is held is recorded, with `on` narrowed for it.
    fn dispatch(&mut self, on: bool, indirect: bool, out: Out) {
        self.indirect |= indirect && self.level > 0;
        if !self.pending() {
            return;
        }
        if on {
            let mut owes = None;
            for g in &mut self.globals {
                if let Some(sync) = after_for_dispatch(g.sync[1], g.access[1], false) {
                    g.sync[1] = sync;
                    owes = owed_with(owes, g.access[1]);
                    count(GLOBALS_AFTER, 1);
                }
            }
            for t in &mut self.textures {
                if compute_layout(t.layout[1])
                    && let Some(sync) = after_for_dispatch(t.sync[1], t.access[1], true)
                {
                    t.sync[1] = sync;
                    owes = owed_with(owes, t.access[1]);
                    count(TEXTURES_AFTER, 1);
                }
            }
            // (What was owed before this call may be said by one of its entries left wide.)
            self.send(out);
            if let Some(access) = owes {
                count(OWED, u64::from(self.owed.is_none()));
                self.owed = owed_with(self.owed, access);
            }
        } else {
            self.send(out);
        }
    }

    /// Work that is not a dispatch is next (or the close): everything held is recorded, the
    /// chain ends.
    fn work(&mut self, out: Out) {
        count(ENDS, u64::from(self.level > 0));
        self.level = 0;
        self.indirect = false;
        self.apart.clear();
        self.apart_sync = 0;
        if self.pending() {
            self.send(out);
        }
        self.settle(out);
    }

    /// The call held is recorded; a wait owed that one of its entries says is not owed on.
    fn send(&mut self, out: Out) {
        if let Some(owed) = self.owed
            && self.globals.iter().any(|g| says(g, owed))
        {
            self.owed = None;
            count(COVERED, 1);
        }
        out(&self.globals, &self.textures);
        self.globals.clear();
        self.textures.clear();
        count(SENT, 1);
    }

    /// The graphics stages' wait, if it is owed.
    fn settle(&mut self, out: Out) {
        let Some(owed) = self.owed.take() else { return };
        // (A global barrier with any access on one side has it on both: `Wait::global`.)
        let access = if owed == ACCESS_COMMON { [ACCESS_COMMON; 2] } else { [ACCESS_UNORDERED_ACCESS, owed] };
        out(&[Global { sync: [SYNC_COMPUTE_SHADING, SYNC_ALL_SHADING], access }], &[]);
        count(WAITS, 1);
    }
}

/// Two owed accesses as one: any access if either is any.
fn owed_with(owed: Option<u32>, access: u32) -> Option<u32> {
    // (The copies' read stays with the entry: its SyncAfter keeps COPY.)
    let access = access & ACCESS_COMPUTE;
    Some(match owed {
        None => access,
        Some(ACCESS_COMMON) => ACCESS_COMMON,
        Some(_) if access == ACCESS_COMMON => ACCESS_COMMON,
        Some(o) => o | access,
    })
}

/// Whether entry `g`, recorded, is the graphics stages' wait owed for `owed`: compute's writes
/// before, all shading after, with those accesses.
fn says(g: &Global, owed: u32) -> bool {
    g.sync[0] & SYNC_HAS_COMPUTE != 0
        && g.sync[1] & BROAD != 0
        && (g.access[0] == ACCESS_COMMON || g.access[0] & ACCESS_UNORDERED_ACCESS != 0)
        && (g.access[1] == ACCESS_COMMON || (owed != ACCESS_COMMON && g.access[1] & owed == owed))
}

/// The chain entry `g` starts: 2 all work before for all work after, 1 all shading (or all) on
/// both sides; and whether its access before is any. None for one that does not make a shader's
/// writes available.
fn start_of(g: &Global) -> Option<(u8, bool)> {
    let [before, after] = g.sync;
    let level = if before & SYNC_ALL != 0 && after & SYNC_ALL != 0 {
        2
    } else if before & BROAD != 0 && after & BROAD != 0 {
        1
    } else {
        return None;
    };
    let any = g.access[0] == ACCESS_COMMON;
    ((before | after) & !SYNC_IMAGE == 0 && (any || g.access[0] & ACCESS_UNORDERED_ACCESS != 0)).then_some((level, any))
}

/// Texture layouts a compute pass uses (never a target's, depth's, a copy's or a resolve's).
fn compute_layout(layout: u32) -> bool {
    matches!(
        layout,
        LAYOUT_COMMON | LAYOUT_GENERIC_READ | LAYOUT_UNORDERED_ACCESS | LAYOUT_SHADER_RESOURCE | LAYOUT_DIRECT_GENERIC_READ
    )
}

/// What an entry inside a chain may leave out.
#[derive(Clone, Copy)]
struct Chain {
    level: u8,
    any: bool,
    indirect: bool,
    apart: u32,
}

impl Chain {
    /// Whether SyncBefore `before` names compute and more, all of it stages the title names.
    fn wider(before: u32) -> bool {
        before & SYNC_HAS_COMPUTE != 0 && before != SYNC_COMPUTE_SHADING && before & !SYNC_IMAGE == 0
    }

    /// The stages of SyncBefore `before` that something of the chain is behind alone: a texture's
    /// change of layout, or work a level-1 start does not order, handed on to them without compute.
    fn kept(self, before: u32) -> u32 {
        self.apart
            & if before & SYNC_ALL != 0 {
                SYNC_IMAGE
            } else if before & SYNC_ALL_SHADING != 0 {
                before | SYNC_SHADING
            } else {
                before
            }
    }

    /// The SyncBefore entry `g` needs, if that is less than it names.
    fn global(self, g: &Global) -> Option<u32> {
        let [before, after] = g.sync;
        if !Self::wider(before) || after == SYNC_NONE || g.access[0] & !ACCESS_COMPUTE != 0 {
            return None;
        }
        let any = g.access[0] == ACCESS_COMMON;
        let covered = match self.level {
            2 => !any || self.any,
            1 => (before | after) & !SYNC_SHADING == 0,
            _ => false,
        };
        // (The fetch of an indirect dispatch's record, before something that writes it.)
        let fetch = self.indirect && before & (SYNC_ALL | SYNC_EXECUTE_INDIRECT) != 0;
        let sync = SYNC_COMPUTE_SHADING | self.kept(before) | if fetch { SYNC_EXECUTE_INDIRECT } else { 0 };
        (covered && sync != before).then_some(sync)
    }

    /// The SyncBefore and AccessBefore texture entry `t` needs, if that is less than it names.
    /// A layout the layer's copies read too (`super::side`) has COPY and COPY_SOURCE beside the
    /// title's own: behind a level-2 start no copy ran, behind a level-1 one both stay.
    fn texture(self, t: &Texture) -> Option<(u32, u32)> {
        let [before, after] = t.sync;
        let access = t.access[0];
        let copied = access & ACCESS_COPY_SOURCE != 0 && before & (SYNC_COPY | SYNC_ALL) != 0;
        let own = if copied { access & !ACCESS_COPY_SOURCE } else { access };
        if !Self::wider(before) || !compute_layout(t.layout[0]) || own & !ACCESS_COMPUTE != 0 || (copied && own == 0) {
            return None;
        }
        let (covered, sync, access) = match self.level {
            2 => (access != ACCESS_COMMON || self.any, SYNC_COMPUTE_SHADING, own),
            1 => {
                let copy = if copied { SYNC_COPY } else { 0 };
                let named = before & !(SYNC_SHADING | copy) == 0 && after & !(SYNC_SHADING | SYNC_COPY) == 0;
                (named, SYNC_COMPUTE_SHADING | copy | self.kept(before), access)
            }
            _ => return None,
        };
        (covered && sync != before).then_some((sync, access))
    }
}

/// The SyncAfter an entry of SyncAfter `after` and AccessAfter `access` needs ahead of a dispatch,
/// if it names shading stages alone, compute among them and more than compute, with accesses
/// compute has; `copies`: the layer's COPY beside them ([`super::side`]) stays.
fn after_for_dispatch(after: u32, access: u32, copies: bool) -> Option<u32> {
    let copy = if copies { after & SYNC_COPY } else { 0 };
    let shading = after & !copy;
    let own = if copy != 0 { access & !ACCESS_COPY_SOURCE } else { access };
    let narrows = shading & SYNC_HAS_COMPUTE != 0
        && shading & !SYNC_SHADING == 0
        && shading != SYNC_COMPUTE_SHADING
        && own & !ACCESS_COMPUTE == 0
        && !(copy != 0 && own == 0 && access != ACCESS_COMMON);
    narrows.then_some(SYNC_COMPUTE_SHADING | copy)
}

// ---- counts (`crate::cardwaits`) ----

pub(crate) const CALLS: usize = 0;
pub(crate) const ENTRIES: usize = 1;
pub(crate) const GLOBALS_BEFORE: usize = 2;
pub(crate) const TEXTURES_BEFORE: usize = 3;
pub(crate) const READS_BEFORE: usize = 4;
pub(crate) const GLOBALS_AFTER: usize = 5;
pub(crate) const TEXTURES_AFTER: usize = 6;
/// Times a graphics-side wait came to be owed; waits recorded for it; those an entry said.
pub(crate) const OWED: usize = 7;
pub(crate) const WAITS: usize = 8;
pub(crate) const COVERED: usize = 9;
/// Calls recorded ([`CALLS`] were held); those behind which another title call came at once.
pub(crate) const SENT: usize = 10;
pub(crate) const AGAIN: usize = 11;
pub(crate) const STARTS: usize = 12;
/// Chains ended by work that is no dispatch; by a texture that left a layout of no compute use.
pub(crate) const ENDS: usize = 13;
pub(crate) const TEXTURE_ENDS: usize = 14;
/// Barriers or waits still held when a list was opened anew: none can be.
pub(crate) const LOST: usize = 15;
pub(crate) const COUNTS: usize = 16;
static C: [AtomicU64; COUNTS] = [const { AtomicU64::new(0) }; COUNTS];

#[inline]
fn count(which: usize, n: u64) {
    if n != 0 {
        C[which].fetch_add(n, Relaxed);
    }
}

/// The counts since the start. What ends is read before what begins, so that a list recorded
/// meanwhile cannot show more ends than beginnings.
pub(crate) fn counts() -> [u64; COUNTS] {
    let mut all = [0; COUNTS];
    for which in (0..COUNTS).rev() {
        if !matches!(which, CALLS | OWED) {
            all[which] = C[which].load(std::sync::atomic::Ordering::Acquire);
        }
    }
    all[CALLS] = C[CALLS].load(Relaxed);
    all[OWED] = C[OWED].load(Relaxed);
    all
}

#[cfg(test)]
#[path = "chain_tests.rs"]
pub(crate) mod tests;
