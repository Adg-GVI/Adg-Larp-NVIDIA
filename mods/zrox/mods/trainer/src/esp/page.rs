//! The ESP page and its per-frame task: the game side (everything that reads the game or calls into
//! the overlay movie). The maths and the drawing are in `draw.rs` / `scene.rs`.
//!
//! Every few frames the targets in range are listed (pools walked once, nearest first, capped) and
//! kept as script handles with their name, health and kind. Every frame each kept target is looked
//! up again, its position read, everything projected with the view the last frame was drawn from,
//! and the overlay movie redrawn. NPC skeletons (X-ray, and the box around the bones) are read every
//! `bones::BONE_FRAMES` frames per NPC, staggered, at most `bones::MAX_SKELETONS`; in between the last bones move
//! with the NPC. The X-ray's bones are found by id (`bones.rs`). Nothing in the world is changed.

use alloc::collections::BTreeMap;
use alloc::string::String;
use alloc::vec::Vec;
use core::sync::atomic::{AtomicBool, AtomicU32, AtomicU8, Ordering::Relaxed};

use zrox::__private::rt::engine::{self, rd, skeleton as sk};
use zrox::__private::rt::layout::game as lay;
use zrox::__private::rt::link::game_addr;
use zrox::menu::{Menu, Page, Row};
use zrox::{Entity, Error, Flow, Game, Movie, MovieArg, Result, ScriptHandle, TaskId, Vec3};

use super::draw::{nearest_first, View, DEFAULT_SIZE};
use super::options::Options;
use super::bones::{self, bones_due, chain_segments, place, MAX_SKELETONS};
use super::scene::{parent_segments, render, Kind, Target};
use crate::say;

/// Its own page id (70-73 are Spawn vehicle's classes and the Picture pages).
pub const PAGE: u32 = 80;
pub const TITLE: &str = "ESP & X-ray";
pub const DESCRIPTION: &str =
    "Marks NPCs, vehicles, props and pickups through walls: boxes, names, distance, health. X-ray draws NPC skeletons. Nothing in the world changes.";

/// The overlay movie (built by `esp_movie.py`, no Haxe needed): `root.zrox_draw(spec)`.
static ESP_MOVIE: &[u8] = include_bytes!("esp.gfx");

/// The store entry ([`Options::encode`]).
const STORE_KEY: &str = "esp.options";
/// Hook calls between two listings of the targets.
const REFRESH_FRAMES: u32 = 8;
/// Bones read per NPC at most when the ids aren't found (parent links).
const FALLBACK_BONES: usize = 24;

static OPTIONS: zrox::host::Mutex<Option<Options>> = zrox::host::Mutex::new(None);
static TASK: zrox::host::Mutex<Option<TaskId>> = zrox::host::Mutex::new(None);
static MOVIE: zrox::host::Mutex<Option<Movie>> = zrox::host::Mutex::new(None);
static CACHE: zrox::host::Mutex<Vec<Cached>> = zrox::host::Mutex::new(Vec::new());
/// Vehicle names by model hash (the game's names, read once).
static NAMES: zrox::host::Mutex<Option<BTreeMap<u64, String>>> = zrox::host::Mutex::new(None);
/// Bone pairs per skeleton data (address of the `crSkeletonData`).
static BONE_PAIRS: zrox::host::Mutex<BTreeMap<usize, Vec<(usize, usize)>>> = zrox::host::Mutex::new(BTreeMap::new());
static FRAME: AtomicU32 = AtomicU32::new(0);
static MOVIE_FAILED: AtomicBool = AtomicBool::new(false);
static LAST_SPEC_LEN: AtomicU32 = AtomicU32::new(u32::MAX);

/// A target as listed: looked up again by its handle every frame.
#[derive(Clone, Debug)]
struct Cached {
    handle: ScriptHandle,
    kind: Kind,
    name: String,
    health: Option<f32>,
    dead: bool,
    armed: bool,
    /// The NPC's bone segments in its own frame, as last read (`None`: not read yet).
    local_bones: Option<Vec<(Vec3, Vec3)>>,
}

fn options() -> Options {
    OPTIONS.lock().unwrap_or_default()
}

// --- Rows ----------------------------------------------------------------------------------------

const ROW_NPC: usize = 0;
const ROW_VEHICLE: usize = 1;
const ROW_PROP: usize = 2;
const ROW_PICKUP: usize = 3;
const ROW_POLICE: usize = 4;
const ROW_XRAY: usize = 5;
const ROW_RANGE: usize = 6;
const ROW_NAMES: usize = 7;
const ROW_DISTANCE: usize = 8;
const ROW_HEALTH: usize = 9;
const ROW_LINES: usize = 10;
const ROW_STYLE: usize = 11;
const ROW_CAP: usize = 12;
const ROW_BONES_LOG: usize = 13;

pub fn rows(_: &Game<'_>) -> Vec<Row> {
    let o = options();
    alloc::vec![
        Row::toggle("NPC ESP", o.npc).description("A box, name and distance on every NPC in range, through walls. Armed NPCs orange, dead ones grey."),
        Row::toggle("Vehicle ESP", o.vehicle).description("Vehicles in range with the name the game gives them."),
        Row::toggle("Prop ESP", o.prop).description("Props and other objects in range (a square each; their names aren't known, the label shows the model)."),
        Row::toggle("Pickup ESP", o.pickup).description("Things you can pick up, in their own colour."),
        Row::toggle("Police ESP", o.police)
            .description("Police vehicles (by their name) and the NPCs in them, in blue. Police on foot can't be told apart yet."),
        Row::toggle("X-ray (skeletons)", o.xray).description(
            "Lines along the bones of NPCs in range (head, spine, arms, legs), seen through walls.",
        ),
        Row::action("Range").detail(alloc::format!("{} m", o.range_m() as u32)).description("How far the ESP looks: select for 25, 50, 100 or 200 m. A range typed under Values (above 0) is used instead."),
        Row::toggle("Names", o.names).description("The name above each box."),
        Row::toggle("Distance", o.distance).description("The distance in metres above each box."),
        Row::toggle("Health", o.health).description("A health bar left of each NPC and vehicle box."),
        Row::toggle("Lines to targets", o.lines).description("A line from the bottom of the screen to each target."),
        Row::action("Box style").detail(if o.corners { "Corners" } else { "Full" }).description("Whole boxes or only their corners."),
        Row::action("Max markers").detail(alloc::format!("{}", o.max_markers())).description("At most this many targets, nearest first (fewer is faster). A count typed under Values (above 0) is used instead."),
        Row::action("Log bone names").description("Writes the bone ids and names of the nearest NPC to zrox.log (to check the X-ray's bones)."),
    ]
}

pub fn page(g: &Game<'_>) -> Page {
    Page::new(PAGE, TITLE, rows(g))
}

fn refresh(g: &Game<'_>, menu: &mut Menu) {
    if let Some(p) = menu.page_mut().filter(|p| p.id == PAGE) {
        p.set_rows(rows(g));
    }
}

fn change(g: &Game<'_>, f: impl FnOnce(&mut Options)) {
    let o = {
        let mut slot = OPTIONS.lock();
        let mut o = slot.unwrap_or_default();
        f(&mut o);
        *slot = Some(o);
        o
    };
    if !crate::RESTORING.load(Relaxed) {
        if let Err(e) = g.store().set(STORE_KEY, o.encode()) {
            zrox::log!("esp: options not stored: {e}");
        }
    }
    if o.any() {
        start(g);
    }
}

pub fn selected(g: &Game<'_>, menu: &mut Menu, row: usize) -> Result<()> {
    match row {
        ROW_RANGE => change(g, Options::next_range),
        ROW_STYLE => change(g, |o| o.corners = !o.corners),
        ROW_CAP => change(g, Options::next_cap),
        ROW_BONES_LOG => log_bone_names(g)?,
        _ => {}
    }
    refresh(g, menu);
    Ok(())
}

pub fn toggled(g: &Game<'_>, menu: &mut Menu, row: usize, on: bool) -> Result<()> {
    let name = match row {
        ROW_NPC => "NPC ESP",
        ROW_VEHICLE => "Vehicle ESP",
        ROW_PROP => "Prop ESP",
        ROW_PICKUP => "Pickup ESP",
        ROW_POLICE => "Police ESP",
        ROW_XRAY => "X-ray",
        _ => "",
    };
    change(g, |o| match row {
        ROW_NPC => o.npc = on,
        ROW_VEHICLE => o.vehicle = on,
        ROW_PROP => o.prop = on,
        ROW_PICKUP => o.pickup = on,
        ROW_POLICE => o.police = on,
        ROW_XRAY => o.xray = on,
        ROW_NAMES => o.names = on,
        ROW_DISTANCE => o.distance = on,
        ROW_HEALTH => o.health = on,
        ROW_LINES => o.lines = on,
        _ => {}
    });
    if !name.is_empty() {
        say(g, &alloc::format!("{name}: {}", if on { "on" } else { "off" }));
    }
    refresh(g, menu);
    Ok(())
}

/// At the start: the options from last time (and the ESP running again if something was on).
pub fn restore(g: &Game<'_>) {
    let o = g.store().get(STORE_KEY).map(|t| Options::decode(&t)).unwrap_or_default();
    *OPTIONS.lock() = Some(o);
    if o.any() {
        start(g);
    }
}

/// "Reset everything": all off (and stored so), the overlay cleared.
pub fn reset(g: &Game<'_>) {
    change(g, |o| *o = Options { range: o.range, cap: o.cap, ..Options::default() });
    stop(g);
}

/// Unloading: the overlay cleared (kept loaded, see `clear_overlay`); the options stay stored for
/// the next load.
pub fn unload(g: &Game<'_>) {
    stop(g);
}

fn start(g: &Game<'_>) {
    let mut task = TASK.lock();
    if task.is_some() {
        return;
    }
    MOVIE_FAILED.store(false, Relaxed);
    FRAME.store(0, Relaxed);
    *task = Some(g.every(1, |g| tick(g)));
}

fn stop(g: &Game<'_>) {
    let task = TASK.lock().take();
    if let Some(t) = task {
        g.cancel(t);
    }
    clear_overlay(g);
}

/// Off: the overlay draws an empty frame and leaves the game's draw list (`Movie::hide`, only the
/// game's own unregister; a later "on" shows it again). It is never unloaded: `Movie::release`
/// (scene view set to 0 under the UI lock, then the scene destroyed and the view and its GFx movie
/// deleted a second apart) hung the hook thread in the game right after "ESP off", twice. The hang
/// was in the release, not in the hide.
fn clear_overlay(g: &Game<'_>) {
    CACHE.lock().clear();
    let cleared = match MOVIE.lock().as_mut() {
        Some(m) => {
            let ok = m.call(g, "root.zrox_draw", &[MovieArg::Str("")]).is_ok();
            if m.is_shown() {
                m.hide(g);
                zrox::log!("esp: overlay off the game's draw list (kept loaded)");
            }
            ok
        }
        None => return,
    };
    if LAST_SPEC_LEN.swap(0, Relaxed) != 0 {
        zrox::log!("esp: overlay cleared (kept loaded){}", if cleared { "" } else { ": the movie didn't take the empty frame" });
    }
}

/// For the self-check: the overlay still in the game's draw list.
pub fn overlay_left() -> Option<String> {
    MOVIE.lock().as_ref().filter(|m| m.is_shown()).map(|_| String::from("the ESP overlay is still drawn"))
}

// --- The frame -----------------------------------------------------------------------------------

fn tick(g: &Game<'_>) -> Result<Flow> {
    let o = options();
    if !o.any() || MOVIE_FAILED.load(Relaxed) {
        // Off (or the movie can't be shown): clear and stop, from inside the task. The movie stays
        // loaded (see `clear_overlay`).
        let _ = TASK.lock().take();
        clear_overlay(g);
        return Ok(Flow::Stop);
    }
    {
        let mut slot = MOVIE.lock();
        if slot.is_none() {
            match g.load_movie(ESP_MOVIE) {
                Ok(m) => *slot = Some(m),
                Err(e) => {
                    zrox::log!("esp: the overlay movie can't be loaded: {e}");
                    MOVIE_FAILED.store(true, Relaxed);
                    return Ok(Flow::Continue);
                }
            }
        }
        let m = slot.as_mut().ok_or(Error::NotReady)?;
        if !m.is_shown() {
            match m.show(g) {
                Ok(()) => zrox::log!("esp: overlay on screen"),
                Err(Error::NotReady) => return Ok(Flow::Continue),
                Err(e) => {
                    zrox::log!("esp: the overlay can't be shown: {e}");
                    MOVIE_FAILED.store(true, Relaxed);
                    return Ok(Flow::Continue);
                }
            }
        }
    }
    let frame = FRAME.fetch_add(1, Relaxed);
    if frame % REFRESH_FRAMES == 0 {
        list_targets(g, &o);
    }
    let spec = match view(g) {
        Some(view) => {
            let targets = read_targets(g, &o, frame);
            render(&view, &o, &targets).spec().into()
        }
        None => String::new(),
    };
    // An empty frame twice in a row needs no call.
    if spec.is_empty() && LAST_SPEC_LEN.load(Relaxed) == 0 {
        return Ok(Flow::Continue);
    }
    LAST_SPEC_LEN.store(spec.len() as u32, Relaxed);
    if let Some(m) = MOVIE.lock().as_ref() {
        if let Err(e) = m.call(g, "root.zrox_draw", &[MovieArg::Str(&spec)]) {
            if frame % 300 == 0 {
                zrox::log!("esp: the overlay didn't take the frame: {e}");
            }
        }
    }
    Ok(Flow::Continue)
}

/// The view the last frame was drawn from, on the UI's pixels.
fn view(g: &Game<'_>) -> Option<View> {
    let cam = g.rendered_camera();
    let (w, h) = zrox::__private::rt::ui::ui_size().unwrap_or(DEFAULT_SIZE);
    View::new(cam.position, cam.rotation, cam.fov, w, h)
}

// --- Listing the targets (every few frames) ------------------------------------------------------

const POLICE_WORDS: [&str; 6] = ["police", "sheriff", "patrol", "trooper", "marshal", "cop"];

fn is_police_name(name: &str) -> bool {
    let n = name.to_ascii_lowercase();
    POLICE_WORDS.iter().any(|w| n.contains(w))
}

fn vehicle_name(g: &Game<'_>, model: u64) -> String {
    let mut names = NAMES.lock();
    let map = names.get_or_insert_with(|| g.vehicle_models().into_iter().map(|m| (m.model.hash(), m.label())).collect());
    map.get(&model).cloned().unwrap_or_else(|| String::from("Vehicle"))
}

fn health_of(e: &Entity<'_>) -> Option<f32> {
    e.health().ok().and_then(|(h, m)| super::draw::health_fraction(h, m))
}

fn list_targets(g: &Game<'_>, o: &Options) {
    let range = o.range_m();
    let Ok(me) = g.player() else {
        CACHE.lock().clear();
        return;
    };
    let Ok(here) = me.position() else { return };
    let mut found: Vec<(f32, Cached)> = Vec::new();
    let mut police_peds: Vec<usize> = Vec::new();

    if o.vehicle || o.police {
        for v in g.nearby_vehicles(range).unwrap_or_default() {
            let e = v.entity();
            let (Ok(h), Ok(p), Ok(model)) = (e.handle(), e.position(), e.model()) else { continue };
            let name = vehicle_name(g, model.hash());
            let police = is_police_name(&name);
            if police {
                for (_, ped) in v.occupants().unwrap_or_default() {
                    police_peds.push(ped.entity().address());
                }
            }
            if o.vehicle || police {
                let kind = if police && o.police { Kind::PoliceVehicle } else { Kind::Vehicle };
                found.push((here.distance(p), Cached { handle: h, kind, name, health: health_of(&e), dead: false, armed: false, local_bones: None }));
            }
        }
    }
    if o.npc || o.police || o.xray {
        for ped in g.nearby_peds(range).unwrap_or_default() {
            let e = ped.entity();
            let (Ok(h), Ok(p)) = (e.handle(), e.position()) else { continue };
            let police = police_peds.contains(&e.address());
            if !(o.npc || o.xray || (o.police && police)) {
                continue;
            }
            let dead = ped.death_state().map(|d| d.is_dead()).unwrap_or(false);
            let armed = !dead && ped.is_armed().unwrap_or(false);
            let (kind, name) = if police { (Kind::Police, "Police") } else { (Kind::Npc, if armed { "NPC (armed)" } else { "NPC" }) };
            found.push((here.distance(p), Cached { handle: h, kind, name: String::from(name), health: health_of(&e), dead, armed, local_bones: None }));
        }
    }
    if o.prop || o.pickup {
        for obj in g.nearby_objects(range).unwrap_or_default() {
            let pickup = obj.is_pickup().unwrap_or(false);
            let kind = if pickup && o.pickup { Kind::Pickup } else if o.prop { Kind::Prop } else { continue };
            let e = obj.entity();
            let (Ok(h), Ok(p)) = (e.handle(), e.position()) else { continue };
            let name = match (kind, e.model()) {
                (Kind::Pickup, _) => String::from("Pickup"),
                (_, Ok(m)) => alloc::format!("Prop {:08x}", m.hash() as u32),
                _ => String::from("Prop"),
            };
            found.push((here.distance(p), Cached { handle: h, kind, name, health: None, dead: false, armed: false, local_bones: None }));
        }
    }
    let list = nearest_first(found, range, o.max_markers());
    let mut cache = CACHE.lock();
    // NPCs still listed keep their last bones (no read of every skeleton at once after a listing).
    let new: Vec<Cached> = list
        .into_iter()
        .map(|(_, mut c)| {
            c.local_bones = cache.iter().find(|old| old.handle == c.handle).and_then(|old| old.local_bones.clone());
            c
        })
        .collect();
    *cache = new;
}

// --- Reading the targets (every frame) -----------------------------------------------------------

fn read_targets(g: &Game<'_>, o: &Options, frame: u32) -> Vec<Target> {
    let here = g.player().and_then(|me| me.position()).ok();
    let want_bones = (o.xray || o.npc || o.police) && skeleton_code_ok();
    let mut cache = CACHE.lock();
    let mut out = Vec::with_capacity(cache.len());
    let mut ped_slot = 0usize;
    for c in cache.iter_mut() {
        let Ok(e) = g.entity_from_handle(c.handle) else { continue };
        let Ok(pos) = e.position() else { continue };
        let basis = e.basis().ok();
        let is_ped = matches!(c.kind, Kind::Npc | Kind::Police);
        let mut bones = Vec::new();
        if is_ped && want_bones && !c.dead {
            if bones_due(frame, ped_slot, c.local_bones.is_some()) {
                c.local_bones = Some(local_bones_of(&e));
            }
            if ped_slot >= MAX_SKELETONS {
                c.local_bones = None;
            }
            ped_slot += 1;
            if let (Some(local), Some(basis)) = (c.local_bones.as_deref(), basis) {
                bones = place(local, pos, basis);
            }
        }
        out.push(Target {
            kind: c.kind,
            pos,
            basis,
            distance: here.map_or(0.0, |h| h.distance(pos)),
            name: c.name.clone(),
            health: c.health,
            dead: c.dead,
            armed: c.armed,
            bones,
        });
    }
    out
}

/// Whether the game function the skeleton reads call is this build's (`CPed::GetSkeleton`, checked
/// once by its first bytes).
fn skeleton_code_ok() -> bool {
    static OK: AtomicU8 = AtomicU8::new(0);
    site_ok(&OK, lay::CPED_GET_SKELETON, "no skeletons (boxes only)")
}

/// Whether the game's bone-id lookup (`SKEL_CONVERT_BONE_ID_TO_IDX`) is this build's.
fn lookup_code_ok() -> bool {
    static OK: AtomicU8 = AtomicU8::new(0);
    site_ok(&OK, lay::SKEL_CONVERT_BONE_ID_TO_IDX, "bone ids only from the skeleton's own id map")
}

/// A game function's first bytes as this build's layout has them, checked once (`ok` caches it).
fn site_ok(ok: &AtomicU8, s: zrox::__private::rt::layout::Site, without: &str) -> bool {
    match ok.load(Relaxed) {
        1 => true,
        2 => false,
        _ => {
            // SAFETY: inside the game image (the patcher checked its size); `bytes.len()` bytes.
            let same = s.is_known() && unsafe { core::slice::from_raw_parts(game_addr(s.rva) as *const u8, s.bytes.len()) } == s.bytes;
            if !same {
                zrox::log!("esp: the game's code at {} is not as expected: {without}", s.name);
            }
            ok.store(if same { 1 } else { 2 }, Relaxed);
            same
        }
    }
}

/// A string the game keeps (a bone name): at most 64 bytes, ASCII, NUL-terminated.
unsafe fn c_string(p: usize) -> Option<String> {
    if !(0x1_0000..0x7FFF_FFFF_0000).contains(&p) {
        return None;
    }
    let mut s = String::new();
    for i in 0..64 {
        let b = rd::<u8>(p + i);
        if b == 0 {
            return (!s.is_empty()).then_some(s);
        }
        if !(0x20..0x7F).contains(&b) {
            return None;
        }
        s.push(b as char);
    }
    None
}

// The skeleton data (`crSkeletonData`) as the game's own bone-id lookup reads it (SEEN in
// SKEL_CONVERT_BONE_ID_TO_IDX 0x000746E0 and its helper 0x00047DC0): an id map of (id, index) pairs,
// open addressing, and the bone count. The skeleton instance's first data is at `skeleton::DATA`.
/// `u32`: the id map's capacity (a power of two).
const DATA_MAP_CAP: usize = 0x18;
/// `u32`: entries in the id map (0: no map, a bone's id is its index).
const DATA_MAP_COUNT: usize = 0x1C;
/// `*const [(u32 id, u32 index)]`: the id map.
const DATA_MAP: usize = 0x20;
/// `u16`: the data's bone count.
const DATA_BONE_COUNT: usize = 0x6C;

/// What one skeleton data gives the X-ray (for the log).
#[derive(Clone, Copy, Debug, Default)]
struct Found {
    bones: usize,
    map_cap: usize,
    map_count: usize,
    by_map: usize,
    by_lookup: usize,
    records: usize,
}

/// The bone records of a skeleton's data: name (when readable), parent and record id of each bone,
/// up to the data's own bone count, stopping at the first record whose own index (+0x18) isn't its
/// place (the layout no longer as read). `None` when the data or its records aren't readable.
unsafe fn bone_records(skel: usize, c: &sk::Counts) -> Option<(usize, Vec<Option<String>>, Vec<usize>, Vec<u32>)> {
    let data = rd::<usize>(skel + lay::skeleton::DATA);
    if !engine::plausible(data) {
        return None;
    }
    let recs = rd::<usize>(data + lay::skeleton::DATA_BONES);
    let own = rd::<u16>(data + DATA_BONE_COUNT) as usize;
    let count = if own > 0 { own } else { c.primary }.min(c.total).min(2048);
    if !engine::plausible(recs) || count == 0 {
        return None;
    }
    let mut names = Vec::with_capacity(count);
    let mut parents = Vec::with_capacity(count);
    let mut ids = Vec::with_capacity(count);
    for i in 0..count {
        let rec = recs + i * lay::skeleton::BONE_RECORD;
        if rd::<u16>(rec + lay::skeleton::BONE_RECORD_INDEX) as usize != i {
            break;
        }
        names.push(c_string(rd::<usize>(rec)));
        let p = rd::<u16>(rec + 0x16) as usize;
        parents.push(if p == 0xFFFF || p >= count { usize::MAX } else { p });
        ids.push(rd::<u32>(rec + lay::skeleton::BONE_RECORD_ID));
    }
    Some((data, names, parents, ids))
}

/// Where each X-ray bone is in this skeleton: the data's id map first (memory reads), then the
/// game's own lookup for the rest.
///
/// # Safety
/// `skel` a live skeleton with counts `c`; hook thread (the game lookup).
unsafe fn find_bones(skel: usize, c: &sk::Counts) -> ([Option<usize>; bones::BONES.len()], Found) {
    let mut found = [None; bones::BONES.len()];
    let mut f = Found::default();
    let data = rd::<usize>(skel + lay::skeleton::DATA);
    if engine::plausible(data) {
        f.bones = rd::<u16>(data + DATA_BONE_COUNT) as usize;
        f.map_cap = rd::<u32>(data + DATA_MAP_CAP) as usize;
        f.map_count = rd::<u32>(data + DATA_MAP_COUNT) as usize;
        let map = rd::<usize>(data + DATA_MAP);
        if f.map_count > 0 && f.map_cap <= 1 << 16 && engine::plausible(map) {
            for (k, b) in bones::BONES.iter().enumerate() {
                let at = |i: usize| Some((rd::<u32>(map + i * 8), rd::<u32>(map + i * 8 + 4)));
                found[k] = bones::map_lookup(f.map_cap, at, b.id).filter(|&i| i < c.total);
            }
        }
        f.by_map = found.iter().filter(|x| x.is_some()).count();
    }
    if f.by_map < bones::BONES.len() && lookup_code_ok() {
        for (k, b) in bones::BONES.iter().enumerate() {
            if found[k].is_none() {
                found[k] = sk::bone_index(skel, b.id).filter(|&i| i < c.total);
                f.by_lookup += usize::from(found[k].is_some());
            }
        }
    }
    (found, f)
}

/// Object-space translation of bone `b`.
unsafe fn bone_local(c: &sk::Counts, b: usize) -> Option<Vec3> {
    let at = sk::object_slot(c, b)? + lay::skeleton::T_TRANSLATION;
    let v = Vec3::new(rd::<f32>(at), rd::<f32>(at + 4), rd::<f32>(at + 8));
    (v.is_finite() && v.length() < 4.0).then_some(v)
}

/// The X-ray's bone pairs of a skeleton: by id (`bones.rs`: id map, game lookup, then the ids in the
/// records), else the longest parent links.
///
/// # Safety
/// `skel` a live skeleton with counts `c`; hook thread.
unsafe fn pairs_for(skel: usize, c: &sk::Counts) -> (Vec<(usize, usize)>, Found) {
    let (found, mut f) = find_bones(skel, c);
    let by_id = chain_segments(&found);
    let recs = bone_records(skel, c);
    f.records = recs.as_ref().map_or(0, |r| r.2.len());
    if !by_id.is_empty() {
        return (by_id, f);
    }
    if let Some((_, _, _, ids)) = &recs {
        let by_record = chain_segments(&bones::resolve(ids.len(), |i| ids.get(i).copied()));
        if !by_record.is_empty() {
            return (by_record, f);
        }
    }
    let pairs = match recs {
        Some((_, _, parents, _)) => {
            let local: Vec<Option<Vec3>> = (0..parents.len()).map(|b| bone_local(c, b)).collect();
            parent_segments(&parents, &local, 0.08, FALLBACK_BONES)
        }
        None => Vec::new(),
    };
    (pairs, f)
}

/// X-ray segments of a ped in its own frame (right, forward, up from its position; empty when its
/// skeleton can't be read).
fn local_bones_of(e: &Entity<'_>) -> Vec<(Vec3, Vec3)> {
    // SAFETY: a live ped (just looked up by its handle); hook thread; `CPed::GetSkeleton`'s bytes
    // were checked (`skeleton_code_ok`), the game lookup's too (`lookup_code_ok`); every pointer is
    // checked for plausibility before use.
    unsafe {
        let skel = sk::of_entity(e.address());
        if !engine::plausible(skel) {
            return Vec::new();
        }
        let Some(c) = sk::counts(skel) else { return Vec::new() };
        let data = rd::<usize>(skel + lay::skeleton::DATA);
        let known = BONE_PAIRS.lock().get(&data).cloned();
        let pairs = match known {
            Some(p) => p,
            None => {
                let (pairs, f) = pairs_for(skel, &c);
                zrox::log!(
                    "esp: skeleton data {data:#x}: {} bone pairs for the X-ray (bones by map {}, by game lookup {} of {}; {} bones, map cap {} count {}; records {}; skeleton {} primary of {})",
                    pairs.len(),
                    f.by_map,
                    f.by_lookup,
                    bones::BONES.len(),
                    f.bones,
                    f.map_cap,
                    f.map_count,
                    f.records,
                    c.primary,
                    c.total
                );
                BONE_PAIRS.lock().insert(data, pairs.clone());
                pairs
            }
        };
        pairs.iter().filter_map(|&(a, b)| Some((bone_local(&c, a)?, bone_local(&c, b)?))).collect()
    }
}

/// The first bytes of a bone record as hex (for the log).
unsafe fn record_hex(rec: usize) -> String {
    let mut s = String::new();
    for i in 0..lay::skeleton::BONE_RECORD {
        s.push_str(&alloc::format!("{:02x}{}", rd::<u8>(rec + i), if i % 16 == 15 { "|" } else { " " }));
    }
    s
}

/// "Log bone names": the nearest NPC's bones (index, record id, name, parent, object-space
/// position), where the X-ray's bones were found, and the first two raw records.
fn log_bone_names(g: &Game<'_>) -> Result<()> {
    let ped = g.closest_ped(30.0)?;
    let e = ped.entity();
    if !skeleton_code_ok() {
        say(g, "Not available in this game version (see zrox.log)");
        return Ok(());
    }
    // SAFETY: as in `local_bones_of`.
    unsafe {
        let skel = sk::of_entity(e.address());
        let c = if engine::plausible(skel) { sk::counts(skel) } else { None };
        let Some(c) = c else {
            say(g, "No skeleton found on the nearest NPC");
            return Ok(());
        };
        let (found, f) = find_bones(skel, &c);
        let data = rd::<usize>(skel + lay::skeleton::DATA);
        zrox::log!("esp: skeleton {skel:#x} counts {c:?} data {data:#x}: datas {} found {f:?}", rd::<i32>(skel + 0x14));
        for (b, x) in bones::BONES.iter().zip(found.iter()) {
            zrox::log!("esp: X-ray bone {} {:#010x}: expected at {}, found {x:?}", b.name, b.id, b.index);
        }
        let recs = if engine::plausible(data) { rd::<usize>(data + lay::skeleton::DATA_BONES) } else { 0 };
        if engine::plausible(recs) {
            for i in 0..2 {
                zrox::log!("esp: bone record {i} at {:#x}: {}", recs + i * lay::skeleton::BONE_RECORD, record_hex(recs + i * lay::skeleton::BONE_RECORD));
            }
        }
        let n = match bone_records(skel, &c) {
            Some((_, names, parents, ids)) => {
                for (i, nm) in names.iter().enumerate() {
                    let at = bone_local(&c, i);
                    zrox::log!("esp: bone {i} record id {:#010x} {:?} parent {} at {:?}", ids[i], nm.as_deref().unwrap_or("?"), parents[i] as i64, at);
                }
                names.len()
            }
            None => {
                zrox::log!("esp: skeleton {skel:#x}: bone records not readable");
                0
            }
        };
        let k = found.iter().filter(|x| x.is_some()).count();
        say(g, &alloc::format!("Bones logged ({n} records; X-ray bones found {k} of {}, {} pairs)", bones::BONES.len(), chain_segments(&found).len()));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn police_names() {
        assert!(is_police_name("Vapid Police Cruiser"));
        assert!(is_police_name("Sheriff SUV"));
        assert!(!is_police_name("Bravado Banshee"));
    }

    #[test]
    fn the_page_has_its_own_id_and_one_row_per_constant() {
        use crate::pages::*;
        let pages = [
            MAIN, SPAWN, PLAYER, VEHICLE, WEAPONS, WORLD, WEATHER, CHARACTER, RELATIONSHIP, CRIMINAL, CLOTHES, CLOTHES_PART, CAMERA, PROOFS, BODY, SAVED_PEOPLE, SAVED_PERSON,
            PERSONAL_CAR, WEAPON_MENU, MONEY, TELEPORT, TIME, MISSIONS, PROPS, AROUND, SCREEN, SPAWN_KIND, WEAPON_KIND, SKIP, LOOKS, CAR_CLASS, PICTURE, PICTURE_LOOKS,
            PICTURE_VALUE, crate::bank::PAGE, crate::lab_jiggle::TUNE_PAGE, crate::bindings::PROMPT, crate::bindings::CONFIRM, crate::bindings::MINE,
            crate::people::PEOPLE, crate::people::PERSON, crate::more::WANTED, crate::more::PLACES, crate::more::PLACE, crate::more::SETTINGS, crate::more::KEYS,
            crate::more::KEY, crate::more::CATCH, crate::bodyshape::PAGE, crate::bodyshape::PART_PAGE, crate::bodyshape::GROUP_PAGE, crate::bodyshape::LIST_PAGE,
            crate::bodyshape::SAVED_PAGE, crate::bodyshape::SHAPE_PAGE,
        ];
        for other in pages {
            assert_ne!(PAGE, other);
        }
        assert_eq!(ROW_BONES_LOG, 13);
    }

    /// The menu says "NPC", never people / person / adults.
    #[test]
    fn texts_say_npc() {
        for src in [include_str!("page.rs"), include_str!("scene.rs")] {
            let src = src.split("#[cfg(test)]").next().unwrap_or("");
            for line in src.lines().filter(|l| !l.trim_start().starts_with("//")) {
                for text in line.split('"').skip(1).step_by(2) {
                    let t = text.to_ascii_lowercase();
                    for bad in ["people", "person", "adult"] {
                        assert!(!t.contains(bad), "{bad:?} in {text:?}");
                    }
                }
            }
        }
    }

    #[test]
    fn the_movie_is_a_gfx_with_the_entry_point() {
        assert_eq!(&ESP_MOVIE[..3], b"GFX");
        assert!(ESP_MOVIE.windows(9).any(|w| w == b"zrox_draw"));
        assert!(ESP_MOVIE.windows(7).any(|w| w == b"ZroxEsp"));
    }
}
