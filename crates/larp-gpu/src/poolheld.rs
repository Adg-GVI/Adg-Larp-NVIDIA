//! C3HUNT: who holds the memory of alias pools the title gave back (docs/topics/hle.md "What a frame
//! reset costs").
//!
//! A frame reset gives the pool back and takes a new one, and `crate::poolheap` makes heaps for the
//! new one. The old heaps go when the last host copy placed in them is destroyed (`poolheap::hold`),
//! so one copy that something still holds keeps all of a heap. Of the runs measured, the start's
//! heaps (1,317 MB) never went and later ones went late.
//!
//! This names the holders. Every heap of the pool's and every copy placed in one is noted as it is
//! made, and leaves as the host destroys it (private data, `crate::hostmem::when_gone`). While heaps
//! of pools given back live, [`report`] looks every 30 s, on a thread of its own, through every place
//! that may hold a host copy ([`look`]), and says per old heap how many copies live in it and by what
//! they are held. The line checks itself: the copies by holder add up to the copies alive, the old
//! heaps' bytes are the pool's account less the live layouts', and per copy the holds found stand
//! beside the counts the copy itself has (`arcs`, `refs`): a hold none of the places has shows there.
//!
//! In dev builds alone (feature `monitors`). Nothing is held by it, and no lock is waited for: a
//! place whose lock is not had within [`TRIES`] is left out and counted (`busy`).

use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::{Arc, Mutex, MutexGuard, RwLock, RwLockReadGuard, Weak};

use windows::Win32::Graphics::Direct3D12::{D3D12_RESOURCE_DIMENSION_BUFFER, ID3D12Heap, ID3D12Resource};
use windows::core::Interface;

use crate::resource::HostTexture;
use crate::shadow::Shadow;

pub(crate) mod textures;

/// What may hold a host copy.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
#[repr(usize)]
pub(crate) enum By {
    TitleTexture,
    TitleBuffer,
    SlotAlive,
    SlotGone,
    SlotMemory,
    SlotEmpty,
    DynamicSlot,
    StagedView,
    StagedEnded,
    ViewSet,
    ListNames,
    ListCard,
    IdleList,
    IdleListCard,
    DrawState,
    SmallListWaiting,
    SmallListDone,
    HeapPass,
    Directory,
    Retired,
    Other,
}
const KINDS: usize = By::Other as usize + 1;
/// As the line names them, with the key of the count.
const NAMES: [(&str, &str); KINDS] = [
    ("the title's texture object", "title_texture"),
    ("the title's buffer", "title_buffer"),
    ("a title view slot, its object alive", "slot_alive"),
    ("a title view slot, its object released", "slot_gone"),
    ("a title view slot of memory", "slot_memory"),
    ("a title view slot with no view in its record", "slot_empty"),
    ("a slot of a list's own", "slot_dynamic"),
    ("a staged view", "staged"),
    ("a staged view that ended and waits", "staged_ended"),
    ("a thread's set of views", "view_set"),
    ("a list that names it", "list"),
    ("a list's ranges written on the card", "list_card"),
    ("an idle list that names it", "idle_list"),
    ("an idle list's ranges written on the card", "idle_list_card"),
    ("a title list's draw state", "draw_state"),
    ("a small list on the card", "small_list"),
    ("a small list that has run", "small_list_done"),
    ("the heap pass", "heap_pass"),
    ("the memory directory", "directory"),
    ("retired, waiting for the card", "retired"),
    ("another place", "other"),
];

/// The host copy's owner of the layer's.
enum Owner {
    None,
    Texture(Weak<HostTexture>),
    Buffer(Weak<Shadow>),
}

struct Heap {
    placement: u64,
    range: (usize, usize),
    bytes: u64,
}

struct Copy {
    /// The host resource's address, and the heap's number.
    resource: usize,
    heap: u64,
    /// The title object's address in the pool.
    address: usize,
    owner: Owner,
    /// Its line was written.
    said: bool,
}

#[derive(Default)]
struct Held {
    given: u64,
    heaps: BTreeMap<u64, Heap>,
    /// The number of the heap at an address.
    heap_at: HashMap<usize, u64>,
    copies: BTreeMap<u64, Copy>,
    copy_at: HashMap<usize, u64>,
}

static HELD: Mutex<Option<Held>> = Mutex::new(None);

fn held<R>(f: impl FnOnce(&mut Held) -> R) -> R {
    f(HELD.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_with(Held::default))
}

// {5D7B0B8E-3C52-4C0E-8F0B-7E2C1A94D3F6}
const KEY: windows::core::GUID = windows::core::GUID::from_u128(0x5d7b0b8e_3c52_4c0e_8f0b_7e2c1a94d3f6);

/// `heap` of `bytes` was made for the reservation `range`, the pool's `placement`th.
pub(crate) fn heap(heap: &ID3D12Heap, placement: u64, range: (usize, usize), bytes: u64) {
    let at = heap.as_raw() as usize;
    let n = held(|h| {
        h.given += 1;
        h.heaps.insert(h.given, Heap { placement, range, bytes });
        h.heap_at.insert(at, h.given);
        h.given
    });
    crate::hostmem::when_gone(heap, &KEY, n, |n| {
        held(|h| {
            h.heaps.remove(&n);
            h.heap_at.retain(|_, m| *m != n);
        })
    });
}

/// `resource`, the host copy of the title object at `address`, is placed in `heap`.
pub(crate) fn placed(address: usize, resource: &ID3D12Resource, heap: &ID3D12Heap) {
    let at = resource.as_raw() as usize;
    let n = held(|h| {
        h.given += 1;
        let heap = h.heap_at.get(&(heap.as_raw() as usize)).copied().unwrap_or(0);
        h.copies.insert(h.given, Copy { resource: at, heap, address, owner: Owner::None, said: false });
        h.copy_at.insert(at, h.given);
        h.given
    });
    crate::hostmem::when_gone(resource, &KEY, n, |n| {
        held(|h| {
            if let Some(copy) = h.copies.remove(&n)
                && h.copy_at.get(&copy.resource) == Some(&n)
            {
                h.copy_at.remove(&copy.resource);
            }
        })
    });
}

fn owned(resource: &ID3D12Resource, owner: impl FnOnce() -> Owner) {
    held(|h| {
        if let Some(n) = h.copy_at.get(&(resource.as_raw() as usize))
            && let Some(copy) = h.copies.get_mut(n)
        {
            copy.owner = owner();
        }
    });
}

/// The texture's host copy, if it is a placed one, is `host`'s.
pub(crate) fn texture(host: &Arc<HostTexture>) {
    owned(&host.texture, || Owner::Texture(Arc::downgrade(host)));
}

/// As [`texture`], of a buffer's.
pub(crate) fn buffer(copy: &Arc<Shadow>) {
    owned(&copy.buffer, || Owner::Buffer(Arc::downgrade(copy)));
}

/// Tries for a lock, 50 microseconds apart.
const TRIES: u32 = 400;

fn tried<T>(mut lock: impl FnMut() -> Option<T>) -> Option<T> {
    for _ in 0..TRIES {
        if let Some(got) = lock() {
            return Some(got);
        }
        std::thread::sleep(std::time::Duration::from_micros(50));
    }
    None
}

/// The holds found of one copy.
#[derive(Default, Clone)]
struct Found {
    by: [u32; KINDS],
    /// Holds of its owner, and of the host resource itself.
    arcs: u32,
    raws: u32,
    /// The first holds, in words.
    notes: Vec<String>,
}

/// What looks for the holders of some host copies: each place is asked to show it all it holds.
pub(crate) struct Finder {
    at: HashMap<usize, usize>,
    found: Vec<Found>,
    once: HashSet<usize>,
    busy: Vec<&'static str>,
}

impl Finder {
    fn new(resources: impl Iterator<Item = usize>) -> Finder {
        let at: HashMap<usize, usize> = resources.enumerate().map(|(i, r)| (r, i)).collect();
        Finder { found: vec![Found::default(); at.len()], at, once: HashSet::new(), busy: Vec::new() }
    }

    /// `lock`'s, or none (counted for `place`) if it is not had in a while.
    pub(crate) fn lock<'a, T>(&mut self, place: &'static str, lock: &'a Mutex<T>) -> Option<MutexGuard<'a, T>> {
        let got = tried(|| match lock.try_lock() {
            Ok(g) => Some(g),
            Err(std::sync::TryLockError::Poisoned(e)) => Some(e.into_inner()),
            Err(std::sync::TryLockError::WouldBlock) => None,
        });
        if got.is_none() {
            self.busy.push(place);
        }
        got
    }

    /// As [`Finder::lock`], to read.
    pub(crate) fn read<'a, T>(&mut self, place: &'static str, lock: &'a RwLock<T>) -> Option<RwLockReadGuard<'a, T>> {
        let got = tried(|| match lock.try_read() {
            Ok(g) => Some(g),
            Err(std::sync::TryLockError::Poisoned(e)) => Some(e.into_inner()),
            Err(std::sync::TryLockError::WouldBlock) => None,
        });
        if got.is_none() {
            self.busy.push(place);
        }
        got
    }

    /// Whether what lies at `at` is shown for the first time (what several places share is
    /// looked through once).
    pub(crate) fn first<T>(&mut self, at: *const T) -> bool {
        self.once.insert(at as usize)
    }

    /// Whether the host resource at `resource` is looked for.
    pub(crate) fn wants(&self, resource: *mut std::ffi::c_void) -> bool {
        self.at.contains_key(&(resource as usize))
    }

    fn note(&mut self, by: By, resource: *mut std::ffi::c_void, arc: bool, note: impl FnOnce() -> String) {
        let Some(&i) = self.at.get(&(resource as usize)) else { return };
        let found = &mut self.found[i];
        found.by[by as usize] += 1;
        if arc {
            found.arcs += 1;
        } else {
            found.raws += 1;
        }
        if found.notes.len() < 6 {
            let note = note();
            found.notes.push(if note.is_empty() { NAMES[by as usize].0.to_owned() } else { format!("{} ({note})", NAMES[by as usize].0) });
        }
    }

    /// The place holds the host object at `resource` itself.
    pub(crate) fn resource(&mut self, by: By, resource: *mut std::ffi::c_void, note: impl FnOnce() -> String) {
        self.note(by, resource, false, note);
    }

    /// The place holds a texture's host copy.
    pub(crate) fn texture(&mut self, by: By, copy: &Arc<HostTexture>, note: impl FnOnce() -> String) {
        self.note(by, copy.texture.as_raw(), true, note);
    }

    /// The place holds a buffer's host copy.
    pub(crate) fn buffer(&mut self, by: By, copy: &Arc<Shadow>, note: impl FnOnce() -> String) {
        self.note(by, copy.buffer.as_raw(), true, note);
    }
}

/// Every place that may hold a host copy shows `finder` what it holds.
fn look(finder: &mut Finder) {
    let mut objects = HashSet::new();
    crate::resource::pool_holds(finder, &mut objects);
    crate::shadow::pool_holds(finder, &mut objects);
    crate::descriptor::pool_holds(finder, &objects);
    crate::descriptor::stage::pool_holds(finder);
    crate::list::pool_holds(finder);
    crate::host::pool_holds(finder);
    crate::draw::pool_holds(finder);
    crate::memory::pool_holds(finder);
    crate::copyback::buffers::pool_holds(finder);
    crate::bufahead::pool_holds(finder);
    crate::capture::pool_holds(finder);
}

/// A copy of an old heap, as it was found.
struct Seen {
    id: u64,
    heap: u64,
    address: usize,
    resource: usize,
    /// How often its owner is held, and the host resource.
    arcs: Option<usize>,
    refs: Option<u32>,
    what: String,
    texture: bool,
    said: bool,
}

/// Most copies told of in a report, each in a line of its own and once a run.
const TOLD: usize = 40;

/// Whether a report is being made.
static AT_WORK: AtomicBool = AtomicBool::new(false);

/// With the 30 s line: if heaps of pools given back live, their holders are looked for on a thread of
/// its own and said. `account`: the bytes of the pool's heaps by the memory account, less the live
/// layouts'.
pub(crate) fn report(account: u64) {
    let (live, placement) = (crate::regions::pool_ranges(), crate::regions::pool_placements());
    let old = move |range: (usize, usize), of: u64| of != placement || !live.contains(&range);
    if !held(|h| h.heaps.values().any(|x| old(x.range, x.placement))) || AT_WORK.swap(true, Relaxed) {
        return;
    }
    let made = std::thread::Builder::new().name("larp-pool-held".into()).spawn(move || {
        for line in lines(&old, account) {
            tracing::info!("{line}");
        }
        AT_WORK.store(false, Relaxed);
    });
    if let Err(e) = made {
        AT_WORK.store(false, Relaxed);
        tracing::warn!(error = %e, "alias pool: no thread to look for what holds old heaps");
    }
}

/// Whether the heaps of a reservation's (its range) placement are of a pool given back.
type Old<'a> = &'a dyn Fn((usize, usize), u64) -> bool;

/// The report's lines, of the heaps `old` says are of pools given back.
pub(crate) fn lines(old: Old, account: u64) -> Vec<String> {
    let began = std::time::Instant::now();
    let ids: Vec<(u64, usize)> = held(|h| {
        let heaps: HashSet<u64> = h.heaps.iter().filter(|(_, x)| old(x.range, x.placement)).map(|(n, _)| *n).collect();
        h.copies.iter().filter(|(_, c)| heaps.contains(&c.heap)).map(|(n, c)| (*n, c.resource)).collect()
    });
    let mut finder = Finder::new(ids.iter().map(|c| c.1));
    look(&mut finder);

    // The copies' own counts, each through its owner: nothing else may name a copy something else
    // may be letting go. Taken out first: the last hold of one may be ours by then, and its end
    // takes the table's lock.
    let owners: Vec<(u64, Owner)> = held(|h| {
        ids.iter()
            .filter_map(|(n, _)| {
                h.copies.get(n).map(|c| {
                    (
                        *n,
                        match &c.owner {
                            Owner::None => Owner::None,
                            Owner::Texture(w) => Owner::Texture(w.clone()),
                            Owner::Buffer(w) => Owner::Buffer(w.clone()),
                        },
                    )
                })
            })
            .collect()
    });
    let mut counts: HashMap<u64, (usize, u32, String, bool)> = HashMap::new();
    for (n, owner) in &owners {
        let (strong, resource) = match owner {
            Owner::None => continue,
            Owner::Texture(w) => {
                let Some(copy) = w.upgrade() else { continue };
                (Arc::strong_count(&copy) - 1, copy.texture.clone())
            }
            Owner::Buffer(w) => {
                let Some(copy) = w.upgrade() else { continue };
                (Arc::strong_count(&copy) - 1, copy.buffer.clone())
            }
        };
        // SAFETY: a plain query of a live resource.
        let d = unsafe { resource.GetDesc() };
        let buffer = d.Dimension == D3D12_RESOURCE_DIMENSION_BUFFER;
        let what = if buffer {
            format!("buffer of {} bytes", d.Width)
        } else {
            format!(
                "texture {}x{}x{} of {} mips, format {}, flags {:#x}",
                d.Width, d.Height, d.DepthOrArraySize, d.MipLevels, d.Format.0, d.Flags.0
            )
        };
        // (Less the clone here.)
        counts.insert(*n, (strong, crate::host::references(&resource).saturating_sub(1), what, !buffer));
    }

    // What lives still, by now.
    let index: HashMap<u64, usize> = ids.iter().enumerate().map(|(i, c)| (c.0, i)).collect();
    let (heaps, seen) = held(|h| {
        let heaps: Vec<(u64, u64, (usize, usize), u64)> =
            h.heaps.iter().filter(|(_, x)| old(x.range, x.placement)).map(|(n, x)| (*n, x.placement, x.range, x.bytes)).collect();
        let seen: Vec<Seen> = h
            .copies
            .iter_mut()
            .filter(|(n, _)| index.contains_key(*n))
            .map(|(n, c)| {
                let own = counts.remove(n);
                Seen {
                    id: *n,
                    heap: c.heap,
                    address: c.address,
                    resource: c.resource,
                    arcs: own.as_ref().map(|o| o.0),
                    refs: own.as_ref().map(|o| o.1),
                    texture: own.as_ref().is_some_and(|o| o.3),
                    what: own.map_or_else(|| "a copy whose owner is gone".to_owned(), |o| o.2),
                    said: c.said,
                }
            })
            .collect();
        (heaps, seen)
    });

    let mb = |b: u64| b >> 20;
    let total: u64 = heaps.iter().map(|h| h.3).sum();
    let mut lines = Vec::new();
    for &(n, placement, range, bytes) in &heaps {
        let there: Vec<&Seen> = seen.iter().filter(|s| s.heap == n).collect();
        // By the kinds that hold it, together: each copy is in one of these.
        let mut sets: BTreeMap<Vec<usize>, usize> = BTreeMap::new();
        let (mut by, mut only) = ([0usize; KINDS], [0usize; KINDS]);
        let mut unseen = 0;
        for s in &there {
            let found = &finder.found[index[&s.id]];
            let kinds: Vec<usize> = (0..KINDS).filter(|&k| found.by[k] > 0).collect();
            kinds.iter().for_each(|&k| by[k] += 1);
            if let [k] = kinds[..] {
                only[k] += 1;
            }
            unseen += usize::from(misses(found, s.arcs, s.refs));
            *sets.entry(kinds).or_default() += 1;
        }
        let nowhere = sets.get(&Vec::new()).copied().unwrap_or(0);
        let sum: usize = sets.values().sum();
        let mut sets: Vec<(Vec<usize>, usize)> = sets.into_iter().collect();
        sets.sort_by_key(|s| std::cmp::Reverse(s.1));
        let sets = sets
            .iter()
            .map(|(kinds, n)| {
                let kinds: Vec<&str> = kinds.iter().map(|&k| NAMES[k].0).collect();
                format!("{n} by {}", if kinds.is_empty() { "nothing found".to_owned() } else { kinds.join(" and ") })
            })
            .collect::<Vec<_>>()
            .join("; ");
        let keys: String = (0..KINDS)
            .filter(|&k| by[k] > 0)
            .map(|k| format!(" held_{}={} held_only_{}={}", NAMES[k].1, by[k], NAMES[k].1, only[k]))
            .collect();
        lines.push(format!(
            "alias pool given back, still on the card (C3HUNT): heap {n} of placement {placement} at {:#x}, {} MB, laid out \
             still: {}; {} host copies alive in it ({} textures): {} held_heap_mb={} held_copies={} held_sum={sum} \
             held_nowhere={nowhere} held_unseen={unseen}{keys}",
            range.0,
            mb(bytes),
            crate::poolheap::laid_out(range, placement),
            there.len(),
            there.iter().filter(|s| s.texture).count(),
            if sets.is_empty() { "none" } else { &sets },
            mb(bytes),
            there.len(),
        ));
    }
    finder.busy.sort_unstable();
    finder.busy.dedup();
    lines.push(format!(
        "alias pools given back, still on the card (C3HUNT): {} heaps of {} MB, {} MB by the memory account; {} copies \
         looked for in {} ms; places whose lock was not had: {} held_old_heaps={} held_old_mb={} held_account_mb={} \
         held_old_copies={} held_busy={}",
        heaps.len(),
        mb(total),
        mb(account),
        ids.len(),
        began.elapsed().as_millis(),
        if finder.busy.is_empty() { "none".to_owned() } else { finder.busy.join(", ") },
        heaps.len(),
        mb(total),
        mb(account),
        seen.len(),
        finder.busy.len(),
    ));
    // The fewer holds a copy has, the more it says.
    let mut told: Vec<&Seen> = seen.iter().filter(|s| !s.said).collect();
    told.sort_by_key(|s| {
        let found = &finder.found[index[&s.id]];
        (found.arcs + found.raws, s.id)
    });
    told.truncate(TOLD);
    for s in &told {
        let found = &finder.found[index[&s.id]];
        let own = |n: Option<u64>| n.map_or_else(|| "gone".to_owned(), |n| n.to_string());
        lines.push(format!(
            "alias pool given back, a copy in heap {} (C3HUNT): {} of the title object at {:#x}, host resource {:#x}: {} \
             held_arcs_found={} held_arcs={} held_refs_found={} held_refs={}",
            s.heap,
            s.what,
            s.address,
            s.resource,
            if found.notes.is_empty() { "nothing found holds it".to_owned() } else { found.notes.join("; ") },
            found.arcs,
            own(s.arcs.map(|n| n as u64)),
            found.raws,
            // (Its owner has one.)
            own(s.refs.map(|n| u64::from(n.saturating_sub(1)))),
        ));
    }
    held(|h| {
        for s in &told {
            if let Some(copy) = h.copies.get_mut(&s.id) {
                copy.said = true;
            }
        }
    });
    lines
}

/// Whether the copy has more holds than were found (its owner has one of `refs`).
fn misses(found: &Found, arcs: Option<usize>, refs: Option<u32>) -> bool {
    match (arcs, refs) {
        (Some(arcs), Some(refs)) => arcs > found.arcs as usize || refs.saturating_sub(1) > found.raws,
        _ => found.raws == 0,
    }
}
