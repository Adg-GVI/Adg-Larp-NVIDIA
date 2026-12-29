//! C3PORT (ours, not the author's): lessons of cores 1-2 ported onto larp, each behind a
//! switch and each with the counter a run reads to confirm it (`docs/topics/core3-lessons.md`,
//! the ranking and "Evidence and fix outlines for the missing"). Every 5 s ([`report`]) one
//! line per lesson that saw anything, at info, so a release build's log carries them.
//!
//! - **Mesh rows** (`LARP_MESH_ROWS`, default `0`, larp's own path): c3bench2 read 19.1 million
//!   mesh records through the clamp and none of the form `(X, 0, 0)`, while the clamp path cost
//!   the card ~80 ms a frame (card busy 108 ms against 27 ms with `0` in c3bench3). `count`
//!   and `1` stay for a run that suspects such records. The console runs an indirect mesh record
//!   as `ThreadGroupCountX` groups whatever its other words hold (`DispatchMesh`'s Y and Z
//!   "must be 1 on Xbox"; the title's signature is type 10, stride 12, made at
//!   title+0x2479466). Larp executed the title's records as made, so a record `(X, 0, 0)` (the
//!   title's terrain, core 1's black beach sand) ran no group. With the switch on, mesh
//!   records go through the argument clamp (`crate::indirect::bound_mesh`), which writes
//!   `(X, 1, 1)` and counts the records with `x > 0` and `y` or `z` 0, by program. `count`:
//!   through the clamp as given (counted, nothing changed); `0`: larp's own path, uncounted.
//! - **XOR textures** (`LARP_XOR_TEXTURES=1`, off by default): the 64 KiB XOR modes'
//!   addresses on Series X (`larp_formats::texture` `xor.rs`); counts of XOR textures the
//!   title's texture events met, by mode: addressed, left with known addresses (switch off),
//!   left with none known.
//! - **Tile mappings** (`crate::sparse`): maps, unmaps and chunks mapped by class every 5 s;
//!   a journal of the last sends for the device-removal report; and a floor
//!   (`LARP_TILE_FLOOR=1`, off by default): every tile of a reserved buffer mapped at its
//!   making to a zeroed floor heap, and let-go tiles mapped back to it, never to NULL, so the
//!   page tables are made once (core 2's floor, `docs/topics/core2-sync.md` "The floor").

use std::collections::VecDeque;
use std::fmt::Write as _;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::sync::{Mutex, OnceLock};

use windows::Win32::Graphics::Direct3D12::*;

/// A switch's value, trimmed (`None` unset).
fn env(name: &str) -> Option<String> {
    std::env::var(name)
        .ok()
        .map(|v| v.trim().to_ascii_lowercase())
}

/// The switches in effect, said once at info (the first report).
fn say_switches() {
    static SAID: std::sync::Once = std::sync::Once::new();
    SAID.call_once(|| {
        let mesh = [
            "off (as the title made them)",
            "through the clamp as given, counted",
            "run as (x, 1, 1), counted",
        ];
        tracing::info!(
            mesh_rows = mesh[usize::from(mesh_rows())],
            xor_textures = larp_formats::texture::xor_addressing(),
            tile_floor = tile_floor(),
            "ported lessons (C3PORT): LARP_MESH_ROWS, LARP_XOR_TEXTURES, LARP_TILE_FLOOR"
        );
    });
}

// ---------------------------------------------------------------- compute handed to draws

/// A title call that takes a pass from compute to draws and names no buffer
/// (`crate::barriers::chain`): counted, and whether it gets the buffers' barrier.
/// `LARP_HANDOVER`: on (the default), `off`, `alternate:<seconds>` (on, off, on, ...).
pub(crate) fn handover() -> bool {
    static MODE: OnceLock<Result<bool, u64>> = OnceLock::new();
    static START: OnceLock<std::time::Instant> = OnceLock::new();
    let mode = MODE.get_or_init(|| match env("LARP_HANDOVER").as_deref() {
        Some("off" | "0") => Ok(false),
        Some(v) => v.strip_prefix("alternate:").and_then(|s| s.parse().ok()).filter(|&s| s > 0).map_or(Ok(true), Err),
        None => Ok(true),
    });
    let on = match *mode {
        Ok(on) => on,
        Err(seconds) => START.get_or_init(std::time::Instant::now).elapsed().as_secs() / seconds % 2 == 0,
    };
    HANDED[usize::from(!on)].fetch_add(1, Relaxed);
    on
}

/// Calls given the barrier, and calls left without it (the switch), since the last report.
static HANDED: [AtomicU64; 2] = [const { AtomicU64::new(0) }; 2];

fn report_handover() {
    let [given, left] = [0, 1].map(|k| HANDED[k].swap(0, Relaxed));
    if given + left > 0 {
        tracing::info!("compute handed to draws: in 5 s {given} title barrier calls given the buffers' barrier, {left} left without (LARP_HANDOVER)");
    }
}

// ---------------------------------------------------------------- mesh rows

/// `LARP_MESH_ROWS`: 0 larp's own path (the default: no such record in c3bench2, and the clamp
/// path cost the card ~80 ms a frame), 1 `count`, 2 the fix (`1`/`on`).
pub(crate) fn mesh_rows() -> u8 {
    static MODE: OnceLock<u8> = OnceLock::new();
    *MODE.get_or_init(|| match env("LARP_MESH_ROWS").as_deref() {
        Some("count") => 1,
        Some("1" | "on" | "2") => 2,
        _ => 0,
    })
}

/// Whether indirect mesh records go through the clamp.
pub(crate) fn mesh_rows_clamped() -> bool {
    mesh_rows() != 0
}

/// Bits of the clamp's `has_count` word (`crate::indirect` `SOURCE`): bit 4 writes a mesh
/// record as `(x, 1, 1)`; bits 8-15 hold the program's slot + 1 (0: none).
pub(crate) const MESH_FIX: u32 = 16;
const MESH_SLOT_SHIFT: u32 = 8;
/// Programs counted one by one; the rest only in the total.
const MESH_SLOTS: usize = 40;
/// The budget buffer's words the clamp notes mesh records in: 10 records with `x > 0` and `y`
/// or `z` 0, 11 records past 65,535 groups in x (run empty with the fix), 12 every mesh record
/// the clamp read, 13 the groups of the first kind (what now runs), 16 + slot by program.
const W_FLAT: usize = 10;
const W_SLOT0: usize = 16;
/// Words of the budget buffer zeroed, copied back and read (`HostList::budget`).
pub(crate) const BUDGET_WORDS: usize = W_SLOT0 + MESH_SLOTS;

/// The programs' slots, by hash.
static SLOTS: Mutex<Vec<String>> = Mutex::new(Vec::new());
/// Since the last report: words 10-13 summed.
static MESH: [AtomicU64; 4] = [const { AtomicU64::new(0) }; 4];
static MESH_BY_SLOT: [AtomicU64; MESH_SLOTS] = [const { AtomicU64::new(0) }; MESH_SLOTS];

/// The clamp's `has_count` bits for a mesh record of program `hash`.
pub(crate) fn mesh_how(hash: &str) -> u32 {
    let fix = if mesh_rows() == 2 { MESH_FIX } else { 0 };
    let mut slots = SLOTS.lock().unwrap_or_else(|e| e.into_inner());
    let slot = match slots.iter().position(|h| h == hash) {
        Some(i) => i + 1,
        None if slots.len() < MESH_SLOTS => {
            slots.push(hash.to_owned());
            slots.len()
        }
        None => 0,
    };
    fix | (slot as u32) << MESH_SLOT_SHIFT
}

/// Takes a list's last run's mesh words (from `HostList::budget`'s read of its mapped words,
/// before it zeroes them).
///
/// # Safety
/// `words` points at [`BUDGET_WORDS`] readable words.
pub(crate) unsafe fn mesh_words(words: *const u32) {
    for (k, m) in MESH.iter().enumerate() {
        // SAFETY: inside the caller's words.
        m.fetch_add(
            u64::from(unsafe { words.add(W_FLAT + k).read_volatile() }),
            Relaxed,
        );
    }
    for (k, m) in MESH_BY_SLOT.iter().enumerate() {
        // SAFETY: as above.
        m.fetch_add(
            u64::from(unsafe { words.add(W_SLOT0 + k).read_volatile() }),
            Relaxed,
        );
    }
}

fn mesh_line() {
    let [flat, over, all, groups] = MESH.each_ref().map(|m| m.swap(0, Relaxed));
    let by: Vec<u64> = MESH_BY_SLOT.iter().map(|m| m.swap(0, Relaxed)).collect();
    if all == 0 && flat == 0 {
        return;
    }
    let slots = SLOTS.lock().unwrap_or_else(|e| e.into_inner()).clone();
    let mut named = 0;
    let mut list = String::new();
    let mut order: Vec<(u64, &str)> = by
        .iter()
        .zip(&slots)
        .filter(|(n, _)| **n > 0)
        .map(|(n, h)| (*n, h.as_str()))
        .collect();
    order.sort_by_key(|a| std::cmp::Reverse(a.0));
    for (n, h) in &order {
        named += n;
        let _ = write!(list, " {}={n}", h.get(..16).unwrap_or(h));
    }
    let ran = if mesh_rows() == 2 {
        "now run as (x, 1, 1)"
    } else {
        "run as given: no group"
    };
    tracing::info!(
        "indirect mesh records: in 5 s {all} read by the clamp, {flat} with x > 0 and y or z 0 ({ran}; {groups} groups), \
         {over} past 65535 groups in x; by program{list}; others {}",
        flat.saturating_sub(named)
    );
}

// ---------------------------------------------------------------- XOR textures

/// `LARP_XOR_TEXTURES=1`: the XOR modes are addressed (from `crate::console::set`).
pub(crate) fn xor_switch() {
    larp_formats::texture::set_xor_addressing(env("LARP_XOR_TEXTURES").as_deref() == Some("1"));
}

/// Where an XOR texture was met: 0 a placed texture's shape (once per description), 1 a fed
/// texture's event (`crate::texevents`).
pub(crate) const XOR_SHAPE: usize = 0;
pub(crate) const XOR_FED: usize = 1;
/// By site, then: addressed, left with known addresses (switch off), left with none; by mode.
static XOR: [[[AtomicU64; 32]; 3]; 2] =
    [const { [const { [const { AtomicU64::new(0) }; 32] }; 3] }; 2];

/// An XOR-mode texture met at `site`, counted by mode and by what came of it.
pub(crate) fn xor_met(layout: &larp_formats::texture::Layout, site: usize) {
    let mode = (layout.desc.swizzle.0 as usize).min(31);
    let how = if layout.addressable() {
        0
    } else if layout.xor_known() {
        1
    } else {
        2
    };
    XOR[site][how][mode].fetch_add(1, Relaxed);
    static SAID: Mutex<Vec<(usize, usize)>> = Mutex::new(Vec::new());
    let mut said = SAID.lock().unwrap_or_else(|e| e.into_inner());
    if !said.contains(&(mode, how)) {
        said.push((mode, how));
        let d = &layout.desc;
        tracing::info!(
            mode,
            width = d.width,
            height = d.height,
            slices = d.depth,
            mips = d.mips,
            element_bytes = d.element_bytes,
            samples = d.samples,
            "XOR textures: the first of this mode met ({}, said once per mode and outcome)",
            [
                "addressed",
                "left: addresses known, LARP_XOR_TEXTURES off",
                "left: no addresses known"
            ][how]
        );
    }
}

fn xor_line() {
    let mut text = String::new();
    // Placed shapes count once per description; fed textures once per texture addressed (its
    // layout is kept) and once per event left.
    for (site, name) in [(XOR_SHAPE, "placed shapes"), (XOR_FED, "fed textures")] {
        for (how, what) in ["addressed", "left (known, off)", "left (unknown)"]
            .iter()
            .enumerate()
        {
            for mode in 0..32 {
                let n = XOR[site][how][mode].swap(0, Relaxed);
                if n > 0 {
                    let _ = write!(text, " {name} mode {mode} {what} {n};");
                }
            }
        }
    }
    if !text.is_empty() {
        tracing::info!("XOR textures: in 5 s{text}");
    }
}

// ---------------------------------------------------------------- tile mappings

/// `LARP_TILE_FLOOR=1`: reserved buffers' tiles are mapped to a floor, never to NULL.
pub(crate) fn tile_floor() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| env("LARP_TILE_FLOOR").as_deref() == Some("1"))
}

/// Tiles of each floor heap: a buffer's range is mapped onto it in ranges of this many tiles
/// (one tile for all was slow in core 2).
pub(crate) const FLOOR_TILES: u32 = 512;

/// The floor heap for acceleration-structure buffers (`structures`) or for the others: a tile
/// may not be in an acceleration-structure buffer and another buffer at once (the DXR
/// specification), so each kind has its own. Zeroed at its making (a heap is, unless asked
/// not to be). `None` if it could not be made (said once).
pub(crate) fn floor_heap(device: &ID3D12Device, structures: bool) -> Option<&'static ID3D12Heap> {
    static HEAPS: [OnceLock<Option<SendHeap>>; 2] = [OnceLock::new(), OnceLock::new()];
    HEAPS[usize::from(structures)]
        .get_or_init(|| {
            let desc = D3D12_HEAP_DESC {
                SizeInBytes: u64::from(FLOOR_TILES)
                    * u64::from(D3D12_TILED_RESOURCE_TILE_SIZE_IN_BYTES),
                Properties: D3D12_HEAP_PROPERTIES {
                    Type: D3D12_HEAP_TYPE_DEFAULT,
                    ..Default::default()
                },
                Alignment: 0,
                Flags: D3D12_HEAP_FLAG_ALLOW_ONLY_BUFFERS,
            };
            let mut heap: Option<ID3D12Heap> = None;
            // SAFETY: plain creation.
            let made = unsafe { device.CreateHeap(&desc, &mut heap) };
            match made.ok().and(heap) {
                Some(h) => {
                    crate::host::name(&h, || {
                        format!(
                            "tile floor ({})",
                            if structures {
                                "structures"
                            } else {
                                "other buffers"
                            }
                        )
                    });
                    Some(SendHeap(h))
                }
                None => {
                    tracing::warn!(
                        structures,
                        "tile floor: no heap; let-go tiles go to NULL (said once)"
                    );
                    None
                }
            }
        })
        .as_ref()
        .map(|h| &h.0)
}

struct SendHeap(ID3D12Heap);
// SAFETY: D3D12 objects are free-threaded.
unsafe impl Send for SendHeap {}
// SAFETY: as above.
unsafe impl Sync for SendHeap {}

/// What a send of tile mappings did.
#[derive(Clone, Copy)]
pub(crate) enum Sent {
    /// Chunks mapped to heap memory.
    Maps = 0,
    /// Chunks let go: to NULL, or to the floor.
    Unmaps = 1,
    /// Whole new buffers mapped to the floor.
    Floor = 2,
}

/// Since the last report, by [`Sent`] then class (positions, structures, geometry): sends'
/// ranges and tiles.
static TILE_OPS: [[[AtomicU64; 3]; 3]; 2] =
    [const { [const { [const { AtomicU64::new(0) }; 3] }; 3] }; 2];

/// The last sends, newest last: (microseconds, kind, class, ranges, tiles).
static JOURNAL: Mutex<VecDeque<(u64, u8, u8, u32, u64)>> = Mutex::new(VecDeque::new());
const JOURNAL_LEN: usize = 64;

/// A send of `ranges` mappings of `tiles` tiles of `class`'s buffers (`crate::sparse::send`,
/// under the submission lock, as the send goes to the queue).
pub(crate) fn tiles_sent(what: Sent, class: usize, ranges: u32, tiles: u64) {
    if ranges == 0 {
        return;
    }
    let class = class.min(2);
    TILE_OPS[0][what as usize][class].fetch_add(u64::from(ranges), Relaxed);
    TILE_OPS[1][what as usize][class].fetch_add(tiles, Relaxed);
    let mut j = JOURNAL.lock().unwrap_or_else(|e| e.into_inner());
    if j.len() == JOURNAL_LEN {
        j.pop_front();
    }
    j.push_back((
        crate::host::now_us(),
        what as u8,
        class as u8,
        ranges,
        tiles,
    ));
}

const CLASSES: [&str; 3] = ["positions", "structures", "geometry"];
const SENT: [&str; 3] = ["maps", "let go", "floor at making"];

/// The journal for the device-removal report: the last sends of tile mappings, with how long
/// before now each went to the graphics queue.
pub(crate) fn tiles_journal_text() -> String {
    let j = JOURNAL.lock().unwrap_or_else(|e| e.into_inner());
    if j.is_empty() {
        return "; tile mappings: none sent".to_owned();
    }
    let now = crate::host::now_us();
    let mut text = format!(
        "; tile mappings: the last {} sends to the graphics queue (floor {}), newest last:",
        j.len(),
        if tile_floor() {
            "on"
        } else {
            "off: let-go tiles go to NULL"
        }
    );
    for &(at, what, class, ranges, tiles) in j.iter() {
        let _ = write!(
            text,
            " [{:.1} ms ago: {} {} ranges {ranges} tiles {tiles}]",
            now.saturating_sub(at) as f64 / 1000.0,
            SENT[usize::from(what)],
            CLASSES[usize::from(class)]
        );
    }
    text
}

fn tiles_line() {
    let take = |k: usize, s: Sent| {
        TILE_OPS[k][s as usize]
            .each_ref()
            .map(|a| a.swap(0, Relaxed))
    };
    let (maps, maps_t) = (take(0, Sent::Maps), take(1, Sent::Maps));
    let (lets, lets_t) = (take(0, Sent::Unmaps), take(1, Sent::Unmaps));
    let (floor, floor_t) = (take(0, Sent::Floor), take(1, Sent::Floor));
    let now = crate::sparse::chunks_now();
    if now.iter().all(|c| c.0 == 0) && maps.iter().chain(&lets).chain(&floor).all(|&n| n == 0) {
        return;
    }
    let mut text = String::new();
    for (i, name) in CLASSES.iter().enumerate() {
        let (buffers, mapped, held) = now[i];
        let _ = write!(
            text,
            " {name}: maps {} ({} tiles), let go {} ({} tiles), floor at making {} ({} tiles), buffers {buffers}, chunks mapped {mapped}, held {} MB;",
            maps[i],
            maps_t[i],
            lets[i],
            lets_t[i],
            floor[i],
            floor_t[i],
            held >> 20
        );
    }
    tracing::info!(
        "tile mappings: in 5 s, by class (ranges sent, let go to {}){text}",
        if tile_floor() { "the floor" } else { "NULL" }
    );
}

// ------------------------------------------------- root signatures (C3FPS)

/// C3FPS (`docs/topics/core3-lessons.md` "Frame time (C3FPS)"): core 2's shared root
/// signatures (run core2rec7, by turns: root signature sets at binds 1,958 -> 357 a frame, frame
/// 57.2 -> 51.8 ms). Larp makes a root signature per pipeline from its shaders' bindings
/// (`pipeline::host` `root_signature`), but the runtime already gives one object for identical
/// bytes (card test `pipeline::host::c3fps_tests`), and a bind sets a root signature only when
/// the object changes (`crate::draw` `State::bind`, `Sent`): layouts that serialize alike share
/// already. What core 2 added past that, layouts made alike (constants padded, static samplers
/// as heap samplers), changes every pipeline blob's name and so makes every pipeline again; this
/// line measures whether that is worth it: root signature sets against pipeline sets at binds,
/// and the layouts made.
static BIND_SETS: [AtomicU64; 2] = [const { AtomicU64::new(0) }; 2];
/// Since the start: root signatures made (one per host pipeline), and the distinct layouts
/// among them (by a hash of their bytes).
static ROOTS_MADE: AtomicU64 = AtomicU64::new(0);
static LAYOUTS: Mutex<Option<std::collections::HashSet<u64>>> = Mutex::new(None);

/// The host root signature of the serialized `bytes`, counted with its layout.
pub(crate) fn root_signature(device: &ID3D12Device, bytes: &[u8]) -> windows::core::Result<ID3D12RootSignature> {
    use std::hash::{BuildHasher as _, BuildHasherDefault, DefaultHasher};
    ROOTS_MADE.fetch_add(1, Relaxed);
    let hash = BuildHasherDefault::<DefaultHasher>::default().hash_one(bytes);
    LAYOUTS.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_with(Default::default).insert(hash);
    // SAFETY: a serialized root signature's bytes.
    unsafe { device.CreateRootSignature(0, bytes) }
}

/// A bind set a pipeline on its list (`root` false) or a root signature (`root` true). Tallied
/// per thread and added to [`BIND_SETS`] every [`BIND_STEP`]: the recording threads bind
/// thousands of times a frame, and one shared counter's line would pass between them.
pub(crate) fn bind_set(root: bool) {
    thread_local! {
        static TALLY: std::cell::Cell<[u32; 2]> = const { std::cell::Cell::new([0; 2]) };
    }
    TALLY.with(|t| {
        let mut counts = t.get();
        let i = usize::from(root);
        counts[i] += 1;
        if counts[i] == BIND_STEP {
            BIND_SETS[i].fetch_add(u64::from(BIND_STEP), Relaxed);
            counts[i] = 0;
        }
        t.set(counts);
    });
}

/// Binds a thread tallies before adding them to [`BIND_SETS`] (the line's figures lag by at
/// most this a thread).
const BIND_STEP: u32 = 64;

fn roots_line() {
    static FRAME: AtomicU64 = AtomicU64::new(0);
    let frame = crate::frame::current();
    let frames = frame.saturating_sub(FRAME.swap(frame, Relaxed)).max(1) as f64;
    let [pipelines, roots] = BIND_SETS.each_ref().map(|a| a.swap(0, Relaxed));
    if pipelines == 0 && roots == 0 {
        return;
    }
    let made = ROOTS_MADE.load(Relaxed);
    let layouts = LAYOUTS.lock().unwrap_or_else(|e| e.into_inner()).as_ref().map_or(0, |r| r.len());
    tracing::info!(
        "root signatures (C3FPS): in 5 s, a frame {:.1} pipeline sets and {:.1} root signature sets at binds \
         (roots/pipelines {:.3}); since the start {made} made for host pipelines, {layouts} layouts among them",
        pipelines as f64 / frames,
        roots as f64 / frames,
        roots as f64 / pipelines.max(1) as f64,
    );
}

// ---------------------------------------------------------------- report

/// Called with the frame line (`crate::host` `Meter::frame`, about once a second): the lines
/// above every 5 s.
pub(crate) fn report() {
    report_handover();
    static LAST: AtomicU64 = AtomicU64::new(0);
    let now = crate::host::now_us();
    let last = LAST.load(Relaxed);
    if last == 0 {
        LAST.store(now, Relaxed);
        say_switches();
        return;
    }
    if now.saturating_sub(last) < 5_000_000 {
        return;
    }
    LAST.store(now, Relaxed);
    mesh_line();
    crate::indirect::parts_line();
    xor_line();
    tiles_line();
    roots_line(); // C3FPS
    crate::cardwaits::line(); // C3DROPIT
}

/// C3PORT: a device on the card (the system's default adapter: no WARP) and the plumbing the
/// card tests of the ported lessons share. Larp has no test device of its own.
#[cfg(test)]
pub(crate) mod testcard {
    use windows::Win32::Graphics::Direct3D::D3D_FEATURE_LEVEL_12_0;
    use windows::Win32::Graphics::Direct3D12::*;
    use windows::Win32::Graphics::Dxgi::Common::DXGI_SAMPLE_DESC;

    pub(crate) struct Card {
        pub(crate) device: ID3D12Device,
        pub(crate) queue: ID3D12CommandQueue,
        allocator: ID3D12CommandAllocator,
        pub(crate) list: ID3D12GraphicsCommandList,
        fence: ID3D12Fence,
        value: u64,
    }

    impl Card {
        pub(crate) fn new() -> Card {
            let mut device: Option<ID3D12Device> = None;
            // SAFETY: plain creation on the default adapter.
            unsafe { D3D12CreateDevice(None, D3D_FEATURE_LEVEL_12_0, &mut device) }
                .expect("a device on the card");
            let device = device.expect("a device");
            // SAFETY: plain creations.
            unsafe {
                let queue: ID3D12CommandQueue = device
                    .CreateCommandQueue(&D3D12_COMMAND_QUEUE_DESC {
                        Type: D3D12_COMMAND_LIST_TYPE_DIRECT,
                        ..Default::default()
                    })
                    .expect("a queue");
                let allocator: ID3D12CommandAllocator = device
                    .CreateCommandAllocator(D3D12_COMMAND_LIST_TYPE_DIRECT)
                    .expect("an allocator");
                let list: ID3D12GraphicsCommandList = device
                    .CreateCommandList(0, D3D12_COMMAND_LIST_TYPE_DIRECT, &allocator, None)
                    .expect("a list");
                let fence: ID3D12Fence = device
                    .CreateFence(0, D3D12_FENCE_FLAG_NONE)
                    .expect("a fence");
                Card {
                    device,
                    queue,
                    allocator,
                    list,
                    fence,
                    value: 0,
                }
            }
        }

        /// A buffer in memory the CPU maps (write-back, system memory), with unordered access:
        /// the buffer, where it is mapped, its card address.
        pub(crate) fn shared(&self, size: u64) -> (ID3D12Resource, *mut u8, u64) {
            let heap = D3D12_HEAP_PROPERTIES {
                Type: D3D12_HEAP_TYPE_CUSTOM,
                CPUPageProperty: D3D12_CPU_PAGE_PROPERTY_WRITE_BACK,
                MemoryPoolPreference: D3D12_MEMORY_POOL_L0,
                ..Default::default()
            };
            let mut made: Option<ID3D12Resource> = None;
            // SAFETY: plain creation and a map of the whole buffer.
            unsafe {
                self.device
                    .CreateCommittedResource(
                        &heap,
                        D3D12_HEAP_FLAG_NONE,
                        &buffer_desc(size, D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS),
                        D3D12_RESOURCE_STATE_COMMON,
                        None,
                        &mut made,
                    )
                    .expect("a shared buffer");
                let buffer = made.expect("a buffer");
                let mut data = std::ptr::null_mut();
                buffer.Map(0, None, Some(&mut data)).expect("mapped");
                std::ptr::write_bytes(data.cast::<u8>(), 0, size as usize);
                let gpu = buffer.GetGPUVirtualAddress();
                (buffer, data.cast(), gpu)
            }
        }

        /// C4CARD: runs a closed list and waits for it; it can be run again.
        pub(crate) fn again(&mut self, list: Option<ID3D12CommandList>) {
            self.value += 1;
            // SAFETY: a closed list whose last run is over, our queue and fence.
            unsafe {
                self.queue.ExecuteCommandLists(&[list]);
                self.queue.Signal(&self.fence, self.value).expect("signalled");
                self.fence.SetEventOnCompletion(self.value, windows::Win32::Foundation::HANDLE::default()).expect("waited");
                if let Err(why) = self.device.GetDeviceRemovedReason() {
                    panic!("the device is removed: {why}");
                }
            }
        }

        /// C4CARD: opens the card's own list, closed and run, for new work.
        pub(crate) fn reopen(&mut self) {
            // SAFETY: nothing of the allocator runs any more.
            unsafe {
                self.allocator.Reset().expect("reset");
                self.list.Reset(&self.allocator, None).expect("reset");
            }
        }

        /// Closes the list, runs it, waits, and opens it again.
        pub(crate) fn run(&mut self) {
            self.value += 1;
            // SAFETY: our list, queue, fence; an event of our own waited on.
            unsafe {
                self.list.Close().expect("closed");
                self.queue
                    .ExecuteCommandLists(&[Some(self.list.cast().expect("a list"))]);
                self.queue
                    .Signal(&self.fence, self.value)
                    .expect("signalled");
                // No event: the call returns once the fence has the value.
                self.fence
                    .SetEventOnCompletion(self.value, windows::Win32::Foundation::HANDLE::default())
                    .expect("waited");
                if let Err(why) = self.device.GetDeviceRemovedReason() {
                    panic!("the device is removed: {why}");
                }
                self.allocator.Reset().expect("reset");
                self.list.Reset(&self.allocator, None).expect("reset");
            }
        }

        /// What a texture of two texels, 0 and 1, gives at `at` of its width (0 to 1) through two samplers of a
        /// shader-visible heap: its slots `slots`, below 256.
        pub(crate) fn sampled(&mut self, samplers: &ID3D12DescriptorHeap, slots: [u32; 2], at: f32) -> [f32; 2] {
            use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_R32_FLOAT;
            const VIEWS: D3D12_DESCRIPTOR_HEAP_TYPE = D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV;
            let device = self.device.clone();
            let range = |kind, count| D3D12_DESCRIPTOR_RANGE1 {
                RangeType: kind,
                NumDescriptors: count,
                Flags: D3D12_DESCRIPTOR_RANGE_FLAG_DESCRIPTORS_VOLATILE,
                OffsetInDescriptorsFromTableStart: D3D12_DESCRIPTOR_RANGE_OFFSET_APPEND,
                ..Default::default()
            };
            let ranges = [
                range(D3D12_DESCRIPTOR_RANGE_TYPE_UAV, 1),
                range(D3D12_DESCRIPTOR_RANGE_TYPE_SRV, 1),
                range(D3D12_DESCRIPTOR_RANGE_TYPE_SAMPLER, 256),
            ];
            let table = |ranges: &[D3D12_DESCRIPTOR_RANGE1]| D3D12_ROOT_PARAMETER1 {
                ParameterType: D3D12_ROOT_PARAMETER_TYPE_DESCRIPTOR_TABLE,
                Anonymous: D3D12_ROOT_PARAMETER1_0 {
                    DescriptorTable: D3D12_ROOT_DESCRIPTOR_TABLE1 {
                        NumDescriptorRanges: ranges.len() as u32,
                        pDescriptorRanges: ranges.as_ptr(),
                    },
                },
                ShaderVisibility: D3D12_SHADER_VISIBILITY_ALL,
            };
            let out = D3D12_ROOT_PARAMETER1 {
                ParameterType: D3D12_ROOT_PARAMETER_TYPE_UAV,
                Anonymous: D3D12_ROOT_PARAMETER1_0 {
                    Descriptor: D3D12_ROOT_DESCRIPTOR1 { ShaderRegister: 1, ..Default::default() },
                },
                ShaderVisibility: D3D12_SHADER_VISIBILITY_ALL,
            };
            let params = [table(&ranges[..2]), table(&ranges[2..]), out];
            let (root, _) = crate::pipeline::host::root_signature(&device, &params, &[], true).expect("a root signature");
            let program = |source: &str| -> ID3D12PipelineState {
                let code = compute_program(source);
                let desc = D3D12_COMPUTE_PIPELINE_STATE_DESC {
                    // SAFETY: borrowed for the call; the signature outlives it.
                    pRootSignature: unsafe { std::mem::transmute_copy(&root) },
                    CS: D3D12_SHADER_BYTECODE { pShaderBytecode: code.as_ptr().cast(), BytecodeLength: code.len() },
                    ..Default::default()
                };
                // SAFETY: a plain creation; the code lives through it.
                unsafe { device.CreateComputePipelineState(&desc) }.expect("a pipeline")
            };
            let fill = program(
                "RWTexture2D<float> made : register(u0);
                [numthreads(2, 1, 1)] void main(uint3 i : SV_DispatchThreadID) { made[i.xy] = i.x; }",
            );
            let read = program(&format!(
                "Texture2D<float> t : register(t0); SamplerState s[256] : register(s0); RWByteAddressBuffer o : register(u1);
                [numthreads(1, 1, 1)] void main() {{
                    float2 at = float2({at:?}, 0.5), n = 0.0001;
                    o.Store(0, asuint(t.SampleGrad(s[{}], at, n, n)));
                    o.Store(4, asuint(t.SampleGrad(s[{}], at, n, n)));
                }}",
                slots[0], slots[1]
            ));
            // SAFETY: plain creations of a texture, a heap and its descriptors on a live device, and a list of ours that
            // is run to its end before any of them goes.
            unsafe {
                let mut made: Option<ID3D12Resource> = None;
                device
                    .CreateCommittedResource(
                        &D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_DEFAULT, ..Default::default() },
                        D3D12_HEAP_FLAG_NONE,
                        &D3D12_RESOURCE_DESC {
                            Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE2D,
                            Width: 2,
                            Height: 1,
                            DepthOrArraySize: 1,
                            MipLevels: 1,
                            Format: DXGI_FORMAT_R32_FLOAT,
                            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                            // (Any state in each list without a barrier.)
                            Flags: D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS | D3D12_RESOURCE_FLAG_ALLOW_SIMULTANEOUS_ACCESS,
                            ..Default::default()
                        },
                        D3D12_RESOURCE_STATE_COMMON,
                        None,
                        &mut made,
                    )
                    .expect("a texture");
                let texture = made.expect("a texture");
                let views: ID3D12DescriptorHeap = device
                    .CreateDescriptorHeap(&D3D12_DESCRIPTOR_HEAP_DESC {
                        Type: VIEWS,
                        NumDescriptors: 2,
                        Flags: D3D12_DESCRIPTOR_HEAP_FLAG_SHADER_VISIBLE,
                        NodeMask: 0,
                    })
                    .expect("a heap");
                let start = views.GetCPUDescriptorHandleForHeapStart();
                device.CreateUnorderedAccessView(&texture, None::<&ID3D12Resource>, None, start);
                let second = start.ptr + device.GetDescriptorHandleIncrementSize(VIEWS) as usize;
                device.CreateShaderResourceView(&texture, None, D3D12_CPU_DESCRIPTOR_HANDLE { ptr: second });
                let (_buffer, data, address) = self.shared(256);
                for program in [&fill, &read] {
                    let list = &self.list;
                    list.SetDescriptorHeaps(&[Some(views.clone()), Some(samplers.clone())]);
                    list.SetComputeRootSignature(&root);
                    list.SetComputeRootDescriptorTable(0, views.GetGPUDescriptorHandleForHeapStart());
                    list.SetComputeRootDescriptorTable(1, samplers.GetGPUDescriptorHandleForHeapStart());
                    list.SetComputeRootUnorderedAccessView(2, address);
                    list.SetPipelineState(program);
                    list.Dispatch(1, 1, 1);
                    self.run();
                }
                [0, 1].map(|k| f32::from_bits(word(data, k)))
            }
        }
    }

    use windows::core::Interface;

    /// C3FPS: a compute program's code from HLSL source (FXC, `cs_5_1`, entry `main`).
    pub(crate) fn compute_program(source: &str) -> Vec<u8> {
        use windows::Win32::Graphics::Direct3D::Fxc::D3DCompile;
        use windows::Win32::Graphics::Direct3D::ID3DBlob;
        let mut code: Option<ID3DBlob> = None;
        let mut errors: Option<ID3DBlob> = None;
        // SAFETY: the source and names live through the call; out pointers ours.
        let compiled = unsafe {
            D3DCompile(
                source.as_ptr().cast(),
                source.len(),
                windows::core::s!("c3fps"),
                None,
                None,
                windows::core::s!("main"),
                windows::core::s!("cs_5_1"),
                0,
                0,
                &mut code,
                Some(&mut errors),
            )
        };
        if compiled.is_err() {
            let text = errors.map(|e| {
                // SAFETY: the blob's own bytes.
                String::from_utf8_lossy(unsafe {
                    std::slice::from_raw_parts(e.GetBufferPointer().cast::<u8>(), e.GetBufferSize())
                })
                .into_owned()
            });
            panic!("the test program did not compile: {text:?}");
        }
        let code = code.expect("code");
        // SAFETY: the blob's own bytes, copied.
        unsafe { std::slice::from_raw_parts(code.GetBufferPointer().cast::<u8>(), code.GetBufferSize()) }.to_vec()
    }

    pub(crate) fn buffer_desc(size: u64, flags: D3D12_RESOURCE_FLAGS) -> D3D12_RESOURCE_DESC {
        D3D12_RESOURCE_DESC {
            Dimension: D3D12_RESOURCE_DIMENSION_BUFFER,
            Width: size,
            Height: 1,
            DepthOrArraySize: 1,
            MipLevels: 1,
            SampleDesc: DXGI_SAMPLE_DESC {
                Count: 1,
                Quality: 0,
            },
            Layout: D3D12_TEXTURE_LAYOUT_ROW_MAJOR,
            Flags: flags,
            ..Default::default()
        }
    }

    /// Reads word `k` of a mapped buffer.
    pub(crate) fn word(data: *mut u8, k: usize) -> u32 {
        // SAFETY: the callers' mapped buffers hold the words they read.
        unsafe { data.cast::<u32>().add(k).read_volatile() }
    }
}
