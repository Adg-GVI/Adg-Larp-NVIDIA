//! C3PT (docs/topics/path-tracing.md): path tracing for the bounced light, an option of ours, off without a choice.
//!
//! The title gathers its bounced light from probes that stand several pixels apart, one set a frame, and a temporal resolve
//! keeps it over the frames. What is closer to a surface than the probes are to each other, neither darkens nor lights it.
//! At the level `contact` a pass of ours ([`pass`]) stands right before that resolve and changes the frame's own light in
//! place: two rays a pixel, up to 8 m, through the title's near structure.
//! At the level `full` six passes ([`full`]) stand there and put a light of their own in its place: two rays for each 2 x 2
//! pixels, up to 10 km, through both structures, with the colour of what they strike, the sun and the lamps on it, and the
//! best strikes kept over the frames and shared between neighbours.
//!
//! - Nothing of the title's is patched or replaced. The pass is recorded into the title's list when the resolve's pipeline is
//!   about to be dispatched ([`RESOLVES`]), with a root signature of its own, and reads what the resolve's own tables name:
//!   its picture's camera, depth, normals and classes, the exposure, and the irradiance cache, which stands in the same table.
//! - The structure is in no table of the resolve's: it is the one a tracing program last bound as its near one ([`NEAR_AT`]),
//!   in this frame or the one before. The count of either is in the line, since the rays are relative to the camera.
//! - `contact` keeps no history: the resolve after it does, as for the light it had. `full` keeps its strikes ([`full`]).
//! - What `full` reads of the materials stands in the tables of the title's hit programs, which are noted as they are
//!   dispatched ([`struck`]): where a class keeps its base colour is in `classes.txt` ([`classes`]).
//! - Where something is missing the light stays the title's, and the line in the log says how often and why.
//!
//! From Tequila (GPL-3.0-or-later), its path tracing by thefrizzynero and recompdev, after larp-more-better 0.9.0
//! (GPL-3.0-or-later): the rays, their weights and limits. Where the pass stands, what it reads and all of this file are ours.
//!
//! The option `path_tracing` (`LARP_PATH_TRACING=off|contact|full`); a trial's `pathtrace=0|1|2` wins over it, `pathsun=0`
//! leaves the sun out of what the rays bring; `pathcolour`, `pathlamps`, `pathtime`, `pathspace` and `pathcache` at 0 each leave
//! out a part of `full`.

mod classes;
mod full;
mod kit;
mod pass;
#[cfg(test)]
mod tests;

use std::sync::atomic::{AtomicU32, AtomicU64, Ordering::Relaxed};
use std::sync::{Arc, Mutex, OnceLock};

use windows::Win32::Graphics::Direct3D12::ID3D12DescriptorHeap;

use crate::descriptor::View;
use crate::host::HostList;
use crate::object::This;
use crate::trial::{self, Name};
use classes::Class;
use kit::Source;
use pass::{BUFFERS, COUNTS, Call, FLAG_CACHE, FLAG_PLAIN, FLAG_SUN, Scene, Set, TEXTURES};

/// A place in the title's root tables: the table, and the dwords into it.
pub(crate) type Slot = (usize, u64);

/// What the resolves' tables hold, at the same places in all six (their containers' tables of what they use).
pub(crate) const LIGHT: Slot = (1, 120);
pub(crate) const CONSTANTS: Slot = (1, 224);
/// The camera; the exposure; the irradiance cache's constants, table and light. (The table and the light the resolves do not
/// read: they stand in the frame's table for the passes that do. The places are those CS_ScreenProbes_ResolveGBuffer,
/// 75aa1158d1443760, looks the cache up at. The final gather's (0, 368), (0, 264) and (0, 416) are of the same kinds and hold
/// the screen's own probes.)
pub(crate) const BUFFERS_AT: [Slot; BUFFERS] = [(1, 0), (0, 184), (0, 224), (0, 240), (0, 88)];
/// The depth, the normals, the classes; the irradiance cache's depths.
pub(crate) const TEXTURES_AT: [Slot; TEXTURES] = [(0, 688), (1, 16), (0, 464), (0, 696)];
const EXPOSURE: usize = 1;
const CACHE_TABLE: usize = 3;
const CACHE_LIGHT: usize = 4;
const CACHE_DEPTHS: usize = 3;
/// The bytes the pass reads of the camera, the exposure and the cache's constants.
const LEAST_BYTES: [u64; 3] = [52, 12, 1844];
/// A probe's light in the cache.
const PROBE_BYTES: u64 = 56;

/// What `full` reads of the resolve's tables besides: the last frame's view; the hit records, the instances' rows and the rows
/// behind them (which stand in the frame's table for the passes that trace); and the motion.
pub(crate) const MORE_AT: [Slot; 4] = [(1, 216), (0, 152), (0, 8), (0, 392)];
pub(crate) const MOTION_AT: Slot = (0, 520);
/// Of the hit programs' tables: the materials' data, the palettes' rows, the texture matrices, the view, the frame's constants
/// (which name the set a hit record has to be of), the instances' short rows. In those programs alone that light with them: the
/// lamps of the grid and its cells; and of the lamps about the camera the cells, the lamps and their colours.
const MATERIALS_AT: [Slot; MATERIALS] = [(0, 648), (0, 544), (0, 376), (1, 192), (0, 416), (0, 136)];
const MATERIALS: usize = 6;
const LAMPS_AT: [Slot; LAMPS] = [(0, 64), (0, 296), (0, 584), (0, 456), (0, 488)];
const LAMPS: usize = 5;
/// The word of a hit program's user data that is its material bin.
pub(crate) const BIN: u32 = 6;
/// The bytes `full` reads of the camera, the cache's constants, the last frame's view, a hit record, the view, the frame's
/// constants, a lamp; one of the lamps about the camera, and a colour of theirs.
const FULL_CAMERA: u64 = 84;
const FULL_CACHE: u64 = 1996;
const VIEW_BEFORE: u64 = 480;
const RECORD: u64 = 116;
const VIEW_NOW: u64 = 204;
const RECORD_SET: u64 = 1812;
const LAMP: u64 = 92;
const NEAR_LAMP: u64 = 512;
const LAMP_COLOUR: u64 = 16;

/// What a temporal resolve of the bounced light resolves.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Resolve {
    /// Every pixel, each frame.
    Whole,
    /// Every other pixel, by turns: the rest of its texture is older light, which must not be changed twice.
    Half,
}

/// The title's temporal resolves of the bounced light, by its compiler's hash.
const RESOLVES: [(&str, Resolve); 6] = [
    ("2bed88a03a2f5558", Resolve::Whole),
    ("2fc5d11ece80c884", Resolve::Whole),
    ("34fb51b8a0312e82", Resolve::Whole),
    ("3b4f6eb5edb79848", Resolve::Half),
    ("5053352ac4370ca1", Resolve::Whole),
    ("cf76630573822d04", Resolve::Half),
];

pub(crate) fn resolve(stage: &str, hash: &str) -> Option<Resolve> {
    (stage == "compute").then(|| RESOLVES.iter().find(|r| r.0 == hash).map(|r| r.1))?
}

/// What a program of the title's is to the path tracing.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Part {
    /// The passes stand before it.
    Resolve(Resolve),
    /// A material class's hit program: its tables hold what a strike is read with.
    Strikes(Class),
}

pub(crate) fn part(stage: &str, hash: &str) -> Option<Part> {
    if stage != "compute" {
        return None;
    }
    resolve(stage, hash).map(Part::Resolve).or_else(|| classes::of(hash).map(Part::Strikes))
}

/// The programs that trace the near structure, and which of their structure views it is (their `.views` files).
const NEAR_AT: [(&str, u32); 9] = [
    ("0f9382de73901605", 0),
    ("1250dc0656b3c091", 0),
    ("306e8053bb5c7b83", 1),
    ("3592426e3e9142d8", 0),
    ("b58eb3ca6ee46427", 0),
    ("ca91c1392fd098a4", 1),
    ("d5f6125b52723fc9", 1),
    ("f22a76fcb967ee59", 1),
    ("f607780aa8e502d0", 0),
];

/// The programs that trace the far structure likewise.
const FAR_AT: [(&str, u32); 6] = [
    ("306e8053bb5c7b83", 0),
    ("3592426e3e9142d8", 1),
    ("b58eb3ca6ee46427", 1),
    ("ca91c1392fd098a4", 0),
    ("d5f6125b52723fc9", 0),
    ("f22a76fcb967ee59", 0),
];

/// The level the option asks for: 0 off, 1 contact, 2 full.
static ASKED: AtomicU32 = AtomicU32::new(0);
const CONTACT: u32 = 1;
const FULL: u32 = 2;
const MOST: u32 = FULL;

/// Asks for a level, from any thread; it holds from the next resolve on.
pub fn ask(level: u32) {
    ASKED.store(level.min(MOST), Relaxed);
}

#[inline]
fn level() -> u32 {
    trial::value(Name::PathTrace).map_or_else(|| ASKED.load(Relaxed), |v| v.clamp(0.0, MOST as f32) as u32)
}

/// Whether the level is `full`: what it reads besides is wanted.
#[inline]
pub(crate) fn full() -> bool {
    level() == FULL
}

/// The sun as the title lights with it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sun {
    /// Towards it, of length 1.
    pub to: [f32; 3],
    /// Its light on a surface that faces it.
    pub light: [f32; 3],
}
static SUN: OnceLock<fn() -> Option<Sun>> = OnceLock::new();

/// What reads the title's sun (`larp-hle` `keylight`); without it the rays bring the cache's light alone.
pub fn arm_sun(read: fn() -> Option<Sun>) {
    let _ = SUN.set(read);
}

fn sun() -> Option<Sun> {
    if !trial::on(Name::PathSun, true) {
        return None;
    }
    SUN.get()?()
}

/// The near and the far structure: the title's address, and the frame a program last traced it in.
static SEEN: Mutex<[Option<(u64, u64)>; 2]> = Mutex::new([None; 2]);

/// A program is bound with a structure of the title's.
#[inline]
pub(crate) fn structure_seen(hash: &str, k: u32, title: Option<u64>) {
    if level() == 0 && !trial::there() {
        return;
    }
    let Some(title) = title else { return };
    let which = if NEAR_AT.contains(&(hash, k)) {
        0
    } else if FAR_AT.contains(&(hash, k)) {
        1
    } else {
        return;
    };
    SEEN.lock().unwrap_or_else(|e| e.into_inner())[which] = Some((title, crate::frame::current()));
}

/// What the hit programs' tables held ([`MATERIALS_AT`], [`LAMPS_AT`]), and the frames they were noted in.
struct Noted {
    materials: ([Option<View>; MATERIALS], u64),
    lamps: ([Option<View>; LAMPS], u64),
}
const NEVER: u64 = u64::MAX;
static NOTED: Mutex<Noted> =
    Mutex::new(Noted { materials: ([const { None }; MATERIALS], NEVER), lamps: ([const { None }; LAMPS], NEVER) });

/// A hit program of `class` is about to be dispatched for the material bin `bin`, with the views `view` names set. The views
/// are the same for all of a frame's: those of the first are noted.
pub(crate) fn struck(class: Class, bin: Option<u32>, view: impl Fn(Slot) -> Option<View>) {
    if let Some(bin) = bin {
        classes::learn(bin, class);
    }
    let now = crate::frame::current();
    let mut noted = NOTED.lock().unwrap_or_else(|e| e.into_inner());
    if noted.materials.1 != now {
        noted.materials = (MATERIALS_AT.map(&view), now);
    }
    if class.lamps && noted.lamps.1 != now {
        noted.lamps = (LAMPS_AT.map(&view), now);
    }
}

/// The materials' and the lamps' views, where they are of this frame or the last.
pub(crate) fn noted() -> ([Option<View>; MATERIALS], [Option<View>; LAMPS]) {
    let noted = NOTED.lock().unwrap_or_else(|e| e.into_inner());
    let now = crate::frame::current();
    let young = |at: u64| at != NEVER && now.saturating_sub(at) <= OLDEST;
    let tally = &TALLIES[1];
    let mut got = ([const { None }; MATERIALS], [const { None }; LAMPS]);
    if young(noted.materials.1) {
        tally.materials[usize::from(noted.materials.1 != now)].fetch_add(1, Relaxed);
        got.0.clone_from(&noted.materials.0);
    }
    if young(noted.lamps.1) {
        got.1.clone_from(&noted.lamps.0);
    }
    got
}

/// The age a structure may have, in frames.
const OLDEST: u64 = 1;

/// The near structure to trace at `frame`, and its age; the far one likewise.
fn near(seen: Option<(u64, u64)>, frame: u64) -> Result<(u64, u64), &'static str> {
    let (title, at) = seen.ok_or("no program has traced the near structure yet")?;
    let age = frame.saturating_sub(at);
    if age > OLDEST { Err("the near structure is of an older frame") } else { Ok((title, age)) }
}

/// The lights changed last: the texture, the frame and the list. One is not changed twice.
static LAST: Mutex<[(usize, u64, u64); 4]> = Mutex::new([(0, 0, 0); 4]);

/// Whether `light` was not changed yet, in this `frame` or in `list`; noted.
fn first(last: &mut [(usize, u64, u64); 4], light: usize, frame: u64, list: u64) -> bool {
    let there = last.iter().position(|l| l.0 == light);
    if there.is_some_and(|i| last[i].1 == frame || last[i].2 == list) {
        return false;
    }
    let i = there.unwrap_or(last.len() - 1);
    last[i] = (light, frame, list);
    last[..=i].rotate_right(1);
    true
}

/// Whether a pass is to be recorded ahead of the resolve about to be dispatched.
pub(crate) fn turn(kind: Resolve) -> bool {
    let level = level();
    if trial::there() {
        // (A trial's first `pathtrace=1` or `2` finds it made, and goes on with the memory it had.)
        if !crate::nort::off() {
            pass::prepare();
            full::prepare();
        }
    } else if level != FULL {
        full::forget();
    }
    if level == 0 {
        return false;
    }
    static LINE: std::sync::Once = std::sync::Once::new();
    LINE.call_once(|| crate::threadset::each_step(line));
    tally().resolved.fetch_add(1, Relaxed);
    let why = if crate::nort::off() {
        "ray tracing is off"
    } else if kind == Resolve::Half {
        "a resolve of half the pixels"
    } else {
        let ready = if level == FULL { full::ready() } else { pass::ready() };
        match ready {
            Ok(true) => return true,
            Ok(false) => {
                if level == FULL { full::prepare() } else { pass::prepare() }
                "its program is being made"
            }
            Err(()) => "its program could not be made",
        }
    };
    left(why);
    false
}

/// Whether the light `view` names has not been changed in this frame or list yet.
pub(crate) fn fresh(list: &HostList, view: &View) -> bool {
    let View::Shader(resource, _) = view else {
        left("the light is of no texture");
        return false;
    };
    let mut last = LAST.lock().unwrap_or_else(|e| e.into_inner());
    let first = first(&mut last, *resource, crate::frame::current(), list.id());
    if !first {
        tally().again.fetch_add(1, Relaxed);
    }
    first
}

/// What the resolve's tables hold, readable for a compute program in the list.
pub(crate) struct Tables {
    pub(crate) light: View,
    /// The resolve's constants: a card address.
    pub(crate) constants: Option<u64>,
    /// [`BUFFERS_AT`]: card addresses, and bytes from there.
    pub(crate) buffers: [Option<(u64, u64)>; BUFFERS],
    /// [`TEXTURES_AT`].
    pub(crate) textures: [Option<View>; TEXTURES],
    /// At the level `full`.
    pub(crate) more: Option<More>,
}

/// What `full` reads besides.
pub(crate) struct More {
    /// [`MORE_AT`]; as [`Tables::buffers`].
    pub(crate) own: [Option<(u64, u64)>; 4],
    /// [`noted`].
    pub(crate) materials: [Option<(u64, u64)>; MATERIALS],
    pub(crate) lamps: [Option<(u64, u64)>; LAMPS],
    pub(crate) motion: Option<View>,
    /// The title's descriptor heaps, with every buffer view in them ready, and the table of raw views' shifts.
    pub(crate) heaps: Option<(Vec<Option<ID3D12DescriptorHeap>>, u64)>,
}

/// Records the pass on `list`, right before the resolve. Whether something was recorded: the list has none of the title's
/// compute state then.
pub(crate) fn before(list: &HostList, tables: &Tables) -> bool {
    match recorded(list, tables) {
        Ok(()) => true,
        Err(why) => {
            left(why);
            false
        }
    }
}

const R32_UINT: u32 = 42;
const R9G9B9E5: u32 = 67;
/// The float formats the light may be in.
const PLAIN: [u32; 2] = [10, 26];

/// The format the light is written in for the one it is read in, and whether that is the plain form.
fn written_as(read: u32) -> Option<(u32, bool)> {
    match read {
        R9G9B9E5 => Some((R32_UINT, false)),
        f if PLAIN.contains(&f) => Some((f, true)),
        _ => None,
    }
}

const NOT_THERE: &str = "something the resolve reads is not there";

/// The light as it is to be written, and the barriers' side of it.
struct Light {
    copy: Arc<crate::resource::HostTexture>,
    size: [u32; 2],
    layout: u32,
    view: View,
    plain: bool,
}

fn light(list: &HostList, view: &View) -> Result<Light, &'static str> {
    use crate::barriers as b;
    let &View::Shader(resource, words) = view else { return Err("the light is of no texture") };
    let copy = crate::resource::host_copy(resource as This).ok_or("the light has no host copy")?;
    // SAFETY: a live texture's description.
    let desc = unsafe { copy.texture.GetDesc() };
    let size = [desc.Width as u32, desc.Height];
    let render = crate::dlss::render_told();
    if size[0] < render[0] || size[1] < render[1] {
        return Err("the light is of another picture's size");
    }
    if desc.MipLevels != 1 || desc.DepthOrArraySize != 1 || copy.rest().is_some() {
        return Err("the light's texture has another shape");
    }
    let format = words.map(|w| w[0]).filter(|f| *f != 0).unwrap_or(desc.Format.0 as u32);
    let (written, plain) = written_as(format).ok_or("the light has another format")?;
    // As the list's last barrier on it says, else as the lists submitted left it.
    let layout = match list.stated_here(&copy) {
        Some(layout) => layout,
        None => match copy.layouts()[..] {
            [(b::WHOLE, layout)] => {
                tally().unstated.fetch_add(1, Relaxed);
                layout
            }
            _ => return Err("the light's layout is not known"),
        },
    };
    const NON_PIXEL_SHADER_RESOURCE: u32 = 0x40;
    if b::layout_holds(layout) & NON_PIXEL_SHADER_RESOURCE == 0 {
        return Err("the light is in a layout the resolve could not read");
    }
    let view = View::Unordered(resource, 0, Some([written, 4, 0, 0, 0, 0, 0, 0, 0, 0]));
    Ok(Light { copy, size, layout, view, plain })
}

fn recorded(list: &HostList, tables: &Tables) -> Result<(), &'static str> {
    use crate::barriers as b;
    let light = light(list, &tables.light)?;
    let resolve = tables.constants.ok_or(NOT_THERE)?;
    let [Some(_), Some(_), Some(_), _] = &tables.textures else { return Err(NOT_THERE) };

    let [seen, far] = *SEEN.lock().unwrap_or_else(|e| e.into_inner());
    let (title, age) = near(seen, crate::frame::current())?;
    if !crate::rt::has_top(title) {
        return Err("the near structure is not built on the host");
    }
    let (structure, instances) = crate::rt::structure(list, Some(title), pass::PROGRAM, 0).ok_or("the host's ray tracing is not ready")?;
    let pool = crate::rt::pool().ok_or("the host's ray tracing is not ready")?;
    let scene = Scene { structure, instances, pool };
    let around = b::around(&light.copy.texture, b::WHOLE, light.layout, b::ACCESS_UNORDERED_ACCESS);
    match &tables.more {
        None => contact_pass(list, tables, resolve, scene, &light, around)?,
        Some(more) => full_passes(list, tables, more, resolve, (scene, far), &light, around)?,
    }
    // For the order between the host's queues: the list writes it, and leaves it as it was.
    list.stated(&light.copy, b::WHOLE, light.layout, true);
    tally().ages[age as usize].fetch_add(1, Relaxed);
    Ok(())
}

/// The bytes of a buffer, as a program is told them.
fn told_bytes(buffer: Option<(u64, u64)>) -> u32 {
    buffer.map_or(0, |b| b.1.min(u64::from(u32::MAX)) as u32)
}

/// What of the irradiance cache is not there, of its table, light and depths.
fn cache_lacks(tables: &Tables) -> Option<&'static str> {
    if tables.buffers[CACHE_TABLE].is_none_or(|(_, bytes)| bytes < 4) {
        Some("the irradiance cache's table is not there")
    } else if tables.buffers[CACHE_LIGHT].is_none_or(|(_, bytes)| bytes < PROBE_BYTES) {
        Some("the irradiance cache's light is not there")
    } else if tables.textures[CACHE_DEPTHS].is_none() {
        Some("the irradiance cache's depths are not there")
    } else {
        None
    }
}

fn contact_pass(
    list: &HostList,
    tables: &Tables,
    resolve: u64,
    scene: Scene,
    light: &Light,
    around: [crate::barriers::Texture; 2],
) -> Result<(), &'static str> {
    let holds = |i: usize| tables.buffers[i].filter(|(_, bytes)| *bytes >= LEAST_BYTES[i]);
    let camera = holds(0).ok_or(NOT_THERE)?;
    let mut set = contact(light.size, light.plain);
    let cache = [EXPOSURE, 2].iter().all(|&i| holds(i).is_some()) && cache_lacks(tables).is_none();
    let sun = sun();
    if cache {
        set.flags |= FLAG_CACHE;
        set.cells = told_bytes(tables.buffers[CACHE_TABLE]) / 4;
        set.sh_bytes = told_bytes(tables.buffers[CACHE_LIGHT]);
        if let Some(sun) = sun {
            set.flags |= FLAG_SUN;
            (set.to_sun, set.sun) = (sun.to, sun.light);
        }
    }
    let call = Call {
        set,
        resolve,
        buffers: std::array::from_fn(|i| if i == 0 { camera.0 } else { tables.buffers[i].map_or(0, |b| b.0) }),
        textures: std::array::from_fn(|i| tables.textures[i].as_ref().map_or(Source::None, Source::Title)),
        scene,
        light: Source::Title(&light.view),
        around,
    };
    call.record(list)?;
    let tally = tally();
    tally.bare.fetch_add(u64::from(!cache), Relaxed);
    tally.suns.fetch_add(u64::from(set.flags & FLAG_SUN != 0), Relaxed);
    Ok(())
}

/// The parts of `full` a trial leaves out by their names.
const PARTS: [(Name, u32); 5] = [
    (Name::PathColour, full::F_COLOUR),
    (Name::PathLamps, full::F_LAMPS | full::F_NEAR_LAMPS),
    (Name::PathTime, full::F_TIME),
    (Name::PathSpace, full::F_SPACE),
    (Name::PathCache, full::F_CACHE),
];

fn full_passes(
    list: &HostList,
    tables: &Tables,
    more: &More,
    resolve: u64,
    (near_scene, far): (Scene, Option<(u64, u64)>),
    light: &Light,
    around: [crate::barriers::Texture; 2],
) -> Result<(), &'static str> {
    let at_least = |buffer: Option<(u64, u64)>, bytes: u64| buffer.filter(|b| b.1 >= bytes);
    let camera = at_least(tables.buffers[0], FULL_CAMERA).ok_or(NOT_THERE)?;
    let exposure = at_least(tables.buffers[EXPOSURE], LEAST_BYTES[EXPOSURE]).ok_or(NOT_THERE)?;
    // (Without the cache a strike has no light but the sun's and a lamp's, and the sky none.)
    let cache = at_least(tables.buffers[2], FULL_CACHE).ok_or("the irradiance cache's constants are not there")?;
    if let Some(lacks) = cache_lacks(tables) {
        return Err(lacks);
    }
    let now = crate::frame::current();
    let far = far
        .and_then(|far| near(Some(far), now).ok())
        .filter(|(title, _)| crate::rt::has_top(*title))
        .and_then(|(title, _)| crate::rt::structure(list, Some(title), pass::PROGRAM, 1));

    let [view_before, records, rows_68, rows_48] = more.own;
    let [materials, palettes, matrices, view_now, record_set, rows_32] = more.materials;
    let [lamps, cells, near_cells, near_lamps, lamp_colours] = more.lamps;
    let view_before = at_least(view_before, VIEW_BEFORE);
    let records = at_least(records, RECORD);
    let record_set = at_least(record_set, RECORD_SET);
    let materials = at_least(materials, 256).filter(|_| records.is_some() && record_set.is_some());
    let view_now = at_least(view_now, VIEW_NOW);
    let lit = at_least(lamps, LAMP).is_some() && cells.is_some() && view_now.is_some() && record_set.is_some();
    let near_lit = at_least(near_lamps, NEAR_LAMP).is_some()
        && at_least(lamp_colours, LAMP_COLOUR).is_some()
        && near_cells.is_some()
        && record_set.is_some();

    let mut set = full::Frame::new(light.size, light.plain);
    set.cells = told_bytes(tables.buffers[CACHE_TABLE]) / 4;
    set.sh_bytes = told_bytes(tables.buffers[CACHE_LIGHT]);
    for (name, flag) in PARTS {
        if trial::on(name, true) {
            set.flags |= flag;
        }
    }
    for (there, flags) in [(records.is_some(), full::F_SCENE), (view_now.is_some(), full::F_WORLD)] {
        if there {
            set.flags |= flags;
        }
    }
    let needs = [
        (materials.is_some(), full::F_COLOUR),
        (lit, full::F_LAMPS),
        (near_lit, full::F_NEAR_LAMPS),
        (view_now.is_some(), full::F_CACHE),
    ];
    for (there, flags) in needs {
        if !there {
            set.flags &= !flags;
        }
    }
    if let Some(sun) = sun() {
        set.flags |= full::F_SUN;
        (set.to_sun, set.sun) = (sun.to, sun.light);
    }
    set.known = classes::known();
    let flags = set.flags;

    let of = |buffer: Option<(u64, u64)>| buffer.unwrap_or((0, 0));
    let mut textures: [Source<'_>; full::TEXTURES] = Default::default();
    for (to, view) in textures.iter_mut().zip(tables.textures.iter().chain([&more.motion])) {
        *to = view.as_ref().map_or(Source::None, Source::Title);
    }
    let call = full::Call {
        set,
        now,
        resolve,
        // (In the order of `t0` to `t15` in path_tracing.hlsli.)
        buffers: [
            camera,
            exposure,
            cache,
            of(tables.buffers[CACHE_TABLE]),
            of(tables.buffers[CACHE_LIGHT]),
            of(view_before),
            of(records),
            of(materials),
            of(lamps),
            of(cells),
            of(rows_68),
            of(rows_48),
            of(palettes),
            of(matrices),
            of(view_now),
            of(record_set),
        ],
        // (Of `t1`, `t3`, `t4` and `t5` where the rays run.)
        rays: [near_cells, near_lamps, lamp_colours, rows_32].map(of),
        textures,
        before: view_before.is_some() && more.motion.is_some(),
        near: near_scene,
        far,
        title: more.heaps.as_ref().map(|(heaps, shifts)| (heaps.as_slice(), *shifts)),
        light: Source::Title(&light.view),
        around,
    };
    let done = call.record(list)?;
    let tally = tally();
    for (count, there) in [
        (&tally.suns, flags & full::F_SUN != 0),
        (&tally.fars, far.is_some()),
        (&tally.colours, flags & full::F_COLOUR != 0 && more.heaps.is_some()),
        (&tally.lamps, flags & full::F_LAMPS != 0),
        (&tally.near_lamps, flags & full::F_NEAR_LAMPS != 0),
        (&tally.histories, done.history),
    ] {
        count.fetch_add(u64::from(there), Relaxed);
    }
    Ok(())
}

/// Tequila's numbers for the level: the darkening its contact pass takes (0.42) by the share its near bounce leaves it (0.45).
fn contact(size: [u32; 2], plain: bool) -> Set {
    Set {
        size,
        frame: pass::passes() as u32,
        flags: if plain { FLAG_PLAIN } else { 0 },
        radius: 1.75,
        strength: 0.42 * 0.45,
        least: 0.68,
        bounce: 0.75,
        reach: 8.0,
        albedo: 0.3,
        fade: [60.0, 90.0],
        firefly: 5.0,
        ..Set::default()
    }
}

/// What a level did since its last line.
struct Tally {
    /// Resolves asked about; those whose light had been changed.
    resolved: AtomicU64,
    again: AtomicU64,
    /// Passes by the near structure's age; without the irradiance cache; with the sun; with a light no barrier of their list named.
    ages: [AtomicU64; OLDEST as usize + 1],
    bare: AtomicU64,
    suns: AtomicU64,
    unstated: AtomicU64,
    /// Of `full`: passes with the far structure, the materials, the lamps of the grid and those about the camera, the last
    /// frame's strikes; and the age of the materials.
    fars: AtomicU64,
    colours: AtomicU64,
    lamps: AtomicU64,
    near_lamps: AtomicU64,
    histories: AtomicU64,
    materials: [AtomicU64; OLDEST as usize + 1],
}

impl Tally {
    const fn new() -> Tally {
        Tally {
            resolved: AtomicU64::new(0),
            again: AtomicU64::new(0),
            ages: [const { AtomicU64::new(0) }; OLDEST as usize + 1],
            bare: AtomicU64::new(0),
            suns: AtomicU64::new(0),
            unstated: AtomicU64::new(0),
            fars: AtomicU64::new(0),
            colours: AtomicU64::new(0),
            lamps: AtomicU64::new(0),
            near_lamps: AtomicU64::new(0),
            histories: AtomicU64::new(0),
            materials: [const { AtomicU64::new(0) }; OLDEST as usize + 1],
        }
    }
}

/// `contact`'s and `full`'s.
static TALLIES: [Tally; 2] = [const { Tally::new() }; 2];

fn tally() -> &'static Tally {
    &TALLIES[usize::from(full())]
}

/// Why a level left resolves as the title has them: since the start, and up to the last line.
static LEFT: Mutex<Vec<(u32, &'static str, u64, u64)>> = Mutex::new(Vec::new());

fn left(why: &'static str) {
    let level = level();
    let mut all = LEFT.lock().unwrap_or_else(|e| e.into_inner());
    match all.iter_mut().find(|l| (l.0, l.1) == (level, why)) {
        Some(l) => l.2 += 1,
        None => all.push((level, why, 1, 0)),
    }
}

/// What the card counted up to the last line.
static COUNTED: Mutex<([u32; COUNTS.len()], [u32; full::COUNTED])> = Mutex::new(([0; COUNTS.len()], [0; full::COUNTED]));

/// What was counted since `before`, which becomes `now`.
fn since<const N: usize>(before: &mut [u32; N], now: [u32; N]) -> [u32; N] {
    let was = std::mem::replace(before, now);
    std::array::from_fn(|i| now[i].wrapping_sub(was[i]))
}

/// The counts of a window, for the line. Each counts one pixel in 256; the light is a mean over the pixels asked.
fn told(n: [u32; COUNTS.len()]) -> String {
    let [pixels, rays, hits, lit, outside, unlit, sun, clamped, no_normal, leaves, before, after] = n.map(f64::from);
    let of = |part: f64, all: f64| if all > 0.0 { 100.0 * part / all } else { 0.0 };
    let mean = |sum: f64| if pixels > 0.0 { sum / 256.0 / pixels } else { 0.0 };
    format!(
        "pixels={pixels} rays={rays} hits={:.1}% lit={:.1}% (outside={:.1}% unlit={:.1}%) sun={:.1}% clamped={:.1}% \
         no_normal={:.1}% leaves={leaves}; the light's mean {:.4} -> {:.4}",
        of(hits, rays),
        of(lit, lit + outside + unlit),
        of(outside, lit + outside + unlit),
        of(unlit, lit + outside + unlit),
        of(sun, lit),
        of(clamped, lit),
        of(no_normal, lit + outside + unlit),
        mean(before),
        mean(after),
    )
}

/// The line of every five seconds, for each level that ran in them.
fn line() {
    for (level, tally) in [CONTACT, FULL].into_iter().zip(&TALLIES) {
        let take = |n: &AtomicU64| n.swap(0, Relaxed);
        let resolved = take(&tally.resolved);
        if resolved == 0 {
            continue;
        }
        let mut why = String::new();
        for (_, text, all, said) in LEFT.lock().unwrap_or_else(|e| e.into_inner()).iter_mut().filter(|l| l.0 == level) {
            if all != said {
                why += &format!("; left {} times: {text}", *all - *said);
                *said = *all;
            }
        }
        let ages = tally.ages.each_ref().map(take);
        let (passes, again, suns, unstated) = (ages.iter().sum::<u64>(), take(&tally.again), take(&tally.suns), take(&tally.unstated));
        let mut counted = COUNTED.lock().unwrap_or_else(|e| e.into_inner());
        if level == CONTACT {
            tracing::info!(
                "path tracing: contact in {passes} of {resolved} resolves ({again} had it already), structure of this frame {} of the \
                 last {}, without the cache {}, with the sun {suns}, unnamed layout {unstated}; one pixel in 256: {}; history: the \
                 title's resolve{why}",
                ages[0],
                ages[1],
                take(&tally.bare),
                told(since(&mut counted.0, pass::landed())),
            );
        } else {
            let materials = tally.materials.each_ref().map(take);
            tracing::info!(
                "path tracing: full in {passes} of {resolved} resolves ({again} had it already), structure of this frame {} of the last \
                 {}, with the far one {}, the sun {suns}, the materials {} (of this frame {} of the last {}, {} bins known), the grid's \
                 lamps {}, the near ones {}, the last frame's strikes {}, unnamed layout {unstated}; one block in 256: {}{why}",
                ages[0],
                ages[1],
                take(&tally.fars),
                take(&tally.colours),
                materials[0],
                materials[1],
                classes::count(&classes::known()),
                take(&tally.lamps),
                take(&tally.near_lamps),
                take(&tally.histories),
                full::told(since(&mut counted.1, full::landed())),
            );
        }
    }
}

/// For the option in the settings menu.
pub fn status() -> String {
    if crate::nort::off() {
        return "Needs ray tracing, which is off.".to_owned();
    }
    let (ready, passes) = match level() {
        0 => return String::new(),
        CONTACT => (pass::ready(), pass::passes()),
        _ => (full::ready(), u64::from(full::passes())),
    };
    match ready {
        Ok(true) => format!("Passes so far: {passes}."),
        Ok(false) => "Its program is being made.".to_owned(),
        Err(()) => "Not there in this run: its program could not be made (the log says why).".to_owned(),
    }
}
