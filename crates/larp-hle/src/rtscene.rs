//! What the title's ray-tracing scene takes in: small static things farther out (C3LIGHT), or, with ray tracing off, nothing
//! at all (C3NORT, the last section).
//!
//! # Small things stay in the scene farther out (C3LIGHT)
//!
//! Every frame the title fills its ray-tracing scene from what a cull of its own kept (`FUN_1455ab4f0`): a thing leaves the
//! scene where it is seen under a smaller angle than its type's, `atan(radius / distance)` in degrees. For a prop that is
//! 1.5, so a barrier with a radius of 1.1 m is out from 42 m on, while the sun's rays go on past that: its shadow
//! ends in the middle of the road. The angles are settings of the scene's manager ([`MANAGER`]), an f32 for each type at
//! [`MASTER`] + type x 4:
//!
//! - one function writes them, the quality preset's (`FUN_145c137b0`, asked where the manager is made): 1.5 degrees, 1.25 for
//!   three types that are not ours;
//! - the render side has a copy at [`COPY`], and the sync of every frame copies the whole block over it without asking
//!   (`FUN_14325f6c0`, called at `0x14325ee88`), so the block at [`MASTER`] is the only one to write;
//! - the cull's limits are made from them each frame (`FUN_140a1ebd0`): `min(8, angle x multiplier)`, where the multiplier is
//!   the weather's and the place's ([`OURS`]). They go on working on top of ours. The render side asks the trees' and the
//!   instance lists' angle once more for each instance of a batch (`FUN_143261fd0`).
//!
//! So ours takes effect with the next frame's cull, and the title's shared constants stay as they are. It is for static things
//! alone ([`OURS`]); people and vehicles keep the title's.
//!
//! **The sun's rays see them.** The distant sun rays ask for the instances with a bit of the mask 0xA0. The fill gives a static
//! thing no mask of its own, and `FUN_143261fd0` then takes 0x60 for it: the bit 0x20 is in both. (Not so for things with
//! the flags 0x1000 or 0x2000 at entity +0x32, and for geometry that is drawn in the title's second pass only: mask 8 or 4.)
//! Their structures are made when a frame asks for one (`FUN_140291a00`), from the model that is loaded, so nothing else
//! of the ray tracing's keeps a thing out that is loaded and in the title's list, up to the types' own distances (600 m,
//! dummies 250 m) and the limits below.
//!
//! **What is full drops things without a word**, near ones too, since the list is not in order of distance:
//!
//! | What | Holds | Where it is asked |
//! |---|---|---|
//! | instances | 8192 (+0x104) | `FUN_14022c3e0` returns at once |
//! | the top structure's descriptors | 32768 | `FUN_144e93bd0` |
//! | geometry records of a frame | 16384 | `FUN_140291a00` answers with no structure |
//! | the structures' memory | 524 or 734 MB | the same, and counts it |
//!
//! So the angle goes down from the title's in steps, each no longer than what the fullest of the four has room for if all
//! that is in there grew with the area ([`Angle::step`]), and goes up again by itself where one is near its end
//! ([`LINES`]). When one was full, the title's angle is back in that frame.
//!
//! Not all types take it ([`TYPES`]): the far lists of plants cost more than the rest of the frame waits for (docs/topics/lamp-shadows.md
//! "Far shadows, and programs with far jumps"). A trial's `rttypes=` says which.
//!
//! `LARP_RT_ANGLE=<degrees>` (0.5 without it), `off` for the title's own. A trial's `rtangle=` wins over it
//! (`larp_gpu::trial`; 0 is the title's own). No angle is ever above the title's. The work is done after the title's fill
//! (the call at `0x140229a38`), where the counts are whole, but for the records': the render side counts them up as it builds,
//! later in the frame, so theirs is the last frame's, taken as the title sets it back to 0 (`FUN_1403071d0`, [`counted`]).
//!
//! With the console profile Series S the title's own angles stay: its limits there are a fifth and a half of these (6144
//! descriptors, 8192 records).
//!
//! # Not ready (C3NORT)
//!
//! With the title's ray tracing off (`larp_gpu::nort`) and `LARP_TITLE_NO_RT=1`, the
//! title is told that its ray-tracing scene is not ready, so it takes its own paths without ray
//! tracing where it has them (`docs/topics/ray-tracing-off.md` "The title's own paths without ray
//! tracing"). Not by default: in run c3nort3 those paths left everything out of the sun's light
//! nearly black (dark pixels 13.8 % against 0.9 % with the set's stand-ins).
//!
//! `rt_scene_ready(index) -> bool` (image 0x144fd8550) answers whether the title's ray-tracing
//! scene manager (0x148527dc8) has scene `index` and something to trace (+0x9c, +0xac, or
//! `*(+0xd8)+0x114`). The title asks it per dispatch, every frame: its indirect light (the
//! deferred gather's fallback pass, the probe and irradiance cache gathers' passes without
//! traces), its shadow mask clear and other ray-traced effects branch on it. Without host ray
//! tracing larp builds no structure, yet the title's manager still has its scene, so the title
//! keeps choosing the traced passes; this makes the answer false from the start.

use std::fmt::Write as _;
use std::sync::atomic::{AtomicU32, AtomicU64, AtomicUsize, Ordering::Relaxed};
use std::sync::{Mutex, MutexGuard, OnceLock};

use larp_gpu::threadset::each_step;
use larp_gpu::trial;

/// The function's offset in the image.
const READY_FN: usize = 0x4fd_8550;
/// Its first two instructions (`mov edx, ecx; mov rcx, [rip+0x354f86f]`), compared before the write.
const HEAD: [u8; 9] = [0x89, 0xca, 0x48, 0x8b, 0x0d, 0x6f, 0xf8, 0x54, 0x03];
/// `xor eax, eax; ret`, the rest `int3`.
const NOT_READY: [u8; 9] = [0x31, 0xc0, 0xc3, 0xcc, 0xcc, 0xcc, 0xcc, 0xcc, 0xcc];

/// The scene's manager: a pointer, 0 while there is none.
const MANAGER: usize = 0x852_7dc8;
/// The managers themselves lie in the image: how many are made (u32), the first, and from one to the next.
const MADE: usize = 0x840_a4f4;
const FIRST: usize = 0x840_a500;
const EACH: usize = 0x460;
/// In a manager: how many instances it has (u32) and can have, and how many descriptors the top structure has and can have.
const INSTANCES: usize = 0x9c;
const INSTANCES_MOST: usize = 0x104;
const DESCRIPTORS: usize = 0x24;
const DESCRIPTORS_MOST: usize = 0x20;
/// The first view's own limit of them, the one the sun's rays are in (`FUN_14554f7c0`).
const VIEW_MOST: u32 = 0x8000;
/// In a manager: the settings, and the render side's copy.
const MASTER: usize = 0x140;
const COPY: usize = 0x2b0;
/// The manager of the scene the sun's rays have for themselves (a pointer, 0 until they are on), and in its settings up to how many
/// metres trees bend in it (f32): each of those has a structure of its own there, updated in every frame.
const SUN_MANAGER: usize = 0x84d_5f40;
const SUN_BEND: usize = 0x48;
const SUN_BEND_TITLE: f32 = 128.0;

/// The types that are ours: the number, the word in the line, and the multiplier the weather and the place have for it (f32).
const OURS: [(usize, &str, usize); 5] = [
    (2, "object", 0xab4_8f2c),
    (3, "dummy", 0xab4_8f30),
    (9, "tree", 0xab4_8f38),
    (10, "list", 0xab4_8f34),
    (12, "batch", 0xab4_8f3c),
];

/// Nonzero in one of the two (u64): the title's ray tracing is off, and the fill does nothing.
const RESTING: [usize; 2] = [0xa21_0d60, 0xa21_0d70];
/// What the cull kept, which the fill walks: the pointer to the scene's phase, whose +0xc is its number (u32); which half
/// of the lists is this frame's (i32); the lists' pointers, by half and phase. A list's +0x24 is its length (i32).
const PHASE: usize = 0x852_7dd0;
const LIST_HALF: usize = 0xa21_0d10;
const LISTS: usize = 0x97e_0068;
const LISTS_HALF: usize = 0x548;
const LISTS_EACH: usize = 0x18;

/// The geometry records of the frame so far (u16), and how many there can be (`FUN_144ee01b0`).
const RECORDS: usize = 0x840_d918;
const RECORDS_MOST: u64 = 0x4000;
/// `call 0x140307760` in the title's function 0x140307190, once a frame: the next call sets the records to 0.
const DONE_CALL: usize = 0x30_7199;
const DONE_CALL_OLD: [u8; 5] = [0xe8, 0xc2, 0x05, 0, 0];
/// The records of the last frame that had some.
static LAST_RECORDS: AtomicU64 = AtomicU64::new(0);
/// The structures' memory in bytes (u64): what the frame's have, what there is, and what still waits to be given back.
const MEMORY: usize = 0x840_db10;
const MEMORY_MOST: usize = 0x842_07f0;
const MEMORY_LEAVING: usize = 0x842_0800;
/// Builds and updates of structures asked for in a frame so far (u32), and whether 1,024 of them are done in it (a byte: 1) or
/// 384; the vertices they ask room for (u32), and the most. What is over is not built in that frame.
const JOBS: usize = 0x840_d8ec;
const JOBS_MANY: usize = 0x842_07d8;
const VERTICES: usize = 0x840_d90c;
const VERTICES_MOST: usize = 0x842_07dc;
/// The most of each since the last line.
static MOST_JOBS: [AtomicU64; 2] = [const { AtomicU64::new(0) }; 2];
/// How many allocations of that memory failed in one build (u64), by the halves: the title sets a half to 0 as its build
/// begins, and counts a compaction that failed too, whose structure is still there. [`FINISHED`] (u32) says which half the last
/// finished build's is.
const FAILED: [usize; 2] = [0x840_db20, 0x840_db28];
const FINISHED: usize = 0x840_d8a4;

/// `call 0x1450ecfd0`, the fill, in the title's frame function 0x1402299b0: once a frame.
const FILL_CALL: usize = 0x22_9a38;
const FILL_CALL_OLD: [u8; 5] = [0xe8, 0x93, 0x35, 0xec, 0x04];
/// The title's code that has the places above, compared before anything is used.
const KNOWN: [(usize, &[u8]); 10] = [
    // cmp qword [the sun's manager], 0
    (0x328_3b55, &SUN_MANAGER_LOAD),
    // mov eax, [rcx+9ch]; cmp eax, [rcx+104h]
    (0x22_c3f0, &[0x8b, 0x81, 0x9c, 0, 0, 0, 0x3b, 0x81, 0x04, 0x01, 0, 0]),
    // lea rax, [rcx+140h]; ret
    (0x7b_5750, &[0x48, 0x8d, 0x81, 0x40, 0x01, 0, 0, 0xc3]),
    // lea rdx, [rcx+140h]; add rcx, 2b0h; mov r8d, 170h
    (0x325_f6c0, &[0x48, 0x8d, 0x91, 0x40, 0x01, 0, 0, 0x48, 0x81, 0xc1, 0xb0, 0x02, 0, 0, 0x41, 0xb8, 0x70, 0x01, 0, 0]),
    // mov rcx, [the manager]
    (0x50e_d0ac, &MANAGER_LOAD),
    // mov rax, [the phase]; movsxd rcx, [the half]; lea rdx, [the lists - 210h]; mov eax, [rax+0ch]; imul rcx, rcx, 548h;
    // add rdx, rcx; lea rax, [rax+rax*2]; mov r15, [rdx+rax*8+210h]
    (0x50e_d015, &LIST_LOAD),
    // mov rax, [one]; or rax, [the other]; setz al; ret
    (0x522_0e10, &RESTING_LOAD),
    // mov [the records], ax
    (0x30_71e7, &RECORDS_CLEAR),
    // mov eax, 4000h
    (0x4ee_01bd, &[0xb8, 0x00, 0x40, 0, 0]),
    // mov eax, 8000h
    (0x554_f7cd, &[0xb8, 0x00, 0x80, 0, 0]),
];
const SUN_MANAGER_LOAD: [u8; 8] = [0x48, 0x83, 0x3d, 0xe3, 0x23, 0x25, 0x05, 0x00];
const MANAGER_LOAD: [u8; 7] = [0x48, 0x8b, 0x0d, 0x15, 0xad, 0x43, 0x03];
const LIST_LOAD: [u8; 46] = [
    0x48, 0x8b, 0x05, 0xb4, 0xad, 0x43, 0x03, 0x48, 0x63, 0x0d, 0xed, 0x3c, 0x12, 0x05, 0x48, 0x8d, 0x15, 0x2e, 0x2e, 0x6f, 0x04,
    0x8b, 0x40, 0x0c, 0x48, 0x69, 0xc9, 0x48, 0x05, 0x00, 0x00, 0x48, 0x01, 0xca, 0x48, 0x8d, 0x04, 0x40, 0x4c, 0x8b, 0xbc, 0xc2,
    0x10, 0x02, 0x00, 0x00,
];
const RECORDS_CLEAR: [u8; 7] = [0x66, 0x89, 0x05, 0x2a, 0x67, 0x10, 0x08];
const RESTING_LOAD: [u8; 18] =
    [0x48, 0x8b, 0x05, 0x59, 0xff, 0xfe, 0x04, 0x48, 0x0b, 0x05, 0x42, 0xff, 0xfe, 0x04, 0x0f, 0x94, 0xc0, 0xc3];

/// Our angle in degrees, and what can be asked for.
const DEFAULT: f32 = 0.5;
/// Which of [`OURS`] take it, a bit each: objects, dummies and trees. The lists and batches keep the title's: far lists are what
/// costs. With all five at 0.5 the item that fills the scene took 23 to 29 ms downtown for the title's 16 to 20, and the frame
/// waited 6 ms longer; objects with dummies, trees alone, or lists with batches alone took it no more than 2 ms (c3fpsturn2).
const TYPES: u32 = 0b00111;
const LEAST: f32 = 0.1;
/// The title's own ceiling of the cull's limits.
const MOST: f32 = 8.0;

/// What a scene has in use of what it can hold.
type Room = [[u64; 2]; 4];
/// The words for them, and how full each may be before the angle goes up again. (The memory's rule is looser: it is counted when
/// one gets none.)
const LINES: [(&str, f32); 4] = [("instances", 0.85), ("descriptors", 0.85), ("records", 0.85), ("memory", 0.95)];

/// How full the fullest is, 1 at its line, and which it is.
fn load(room: &Room) -> (f32, usize) {
    let mut most = (0.0, 0);
    for (i, ([used, of], (_, line))) in room.iter().zip(LINES).enumerate() {
        let load = if *of == 0 { 0.0 } else { (*used as f64 / *of as f64) as f32 / line };
        if load > most.0 {
            most = (load, i);
        }
    }
    most
}

/// Fills until a change shows in the counts: the next frame's sync copies the settings, and the cull is ahead of the fill.
const SETTLE: u32 = 4;
/// Fills that are looked at for a step.
const WINDOW: u32 = 4;
/// What a step down may fill of a line at the most.
const GOAL: f32 = 0.9;
/// As good as full: 93 % of the instances.
const FULL: f32 = 1.1;
/// How many fills the title's angle stays after something was full.
const STAY: u32 = 150;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Step {
    Kept,
    Lowered,
    Raised,
    /// Back at the title's at once.
    Back,
}

/// Where the angle stands between the title's and the one asked for.
#[derive(Clone, Copy, PartialEq, Debug)]
struct Angle {
    at: f32,
    wait: u32,
    seen: u32,
    load: f32,
    /// Fills in a row below the title's angle, and how many the title's stays the next time something was full.
    low: u32,
    stay: u32,
}

impl Angle {
    /// Above every angle of the title's: the first step begins at the title's own.
    const NEW: Angle = Angle { at: f32::MAX, wait: 0, seen: 0, load: 0.0, low: 0, stay: STAY };

    fn moved(&mut self, to: f32, wait: u32) {
        *self = Angle { at: to, wait, seen: 0, load: 0.0, ..*self };
    }

    /// After a fill. `title`: the largest angle of the title's; `load`: the fullest of the scene's rooms, 0 for not known;
    /// `refused`: the title dropped something in this fill.
    ///
    /// What is in the scene under an angle grows at the most with the area in which it is seen, 1 / angle squared, and
    /// much of it is there at every angle. So a step to `at * sqrt(load / GOAL)` cannot pass [`GOAL`], and what it really brought
    /// is counted before the next.
    ///
    /// Where the way down soon ends at something full, again and again, the title's angle stays twice as long each time, so
    /// that things far off do not come and go.
    fn step(&mut self, asked: Option<f32>, title: f32, load: f32, refused: bool) -> Step {
        let Some(asked) = asked else {
            self.moved(title, 0);
            return Step::Kept;
        };
        let least = asked.min(title);
        let at = self.at.clamp(least, title);
        if at != self.at {
            self.moved(at, SETTLE);
        }
        self.low = if at < title { self.low.saturating_add(1) } else { 0 };
        if refused || load >= FULL {
            if at < title {
                self.stay = if self.low < STAY { (self.stay * 2).min(16 * STAY) } else { STAY };
                self.moved(title, self.stay);
                return Step::Back;
            }
            // (The counts are a few fills late.)
            self.moved(title, self.wait.max(STAY));
            return Step::Kept;
        }
        if self.wait > 0 {
            self.wait -= 1;
            return Step::Kept;
        }
        if load >= 1.0 && at < title {
            self.moved((at * (load / GOAL).sqrt()).min(title), SETTLE);
            return Step::Raised;
        }
        self.load = self.load.max(load);
        self.seen += 1;
        if self.seen < WINDOW {
            return Step::Kept;
        }
        let load = self.load;
        self.moved(at, 0);
        let next = (at * (load / GOAL).sqrt()).max(least);
        // A last bit of the way is not worth a step, but to where it was asked to go.
        if load <= 0.0 || next >= at || (next > at * 0.97 && next > least) {
            return Step::Kept;
        }
        self.moved(next, SETTLE);
        Step::Lowered
    }
}

/// One of the angles in the title's settings.
#[derive(Clone, Copy, PartialEq, Debug)]
struct Value {
    title: f32,
    /// What we have put there.
    ours: Option<f32>,
}

impl Value {
    const NEW: Value = Value { title: 0.0, ours: None };

    /// `found` is there now: ours, or else the title's own, which a new preset may have changed. Whether ours is gone.
    fn found(&mut self, found: f32) -> bool {
        let was = *self;
        if was.ours.is_none_or(|ours| ours.to_bits() != found.to_bits()) {
            *self = Value { title: found, ours: None };
        }
        was.ours.is_some() && self.ours.is_none()
    }

    /// What has to be written so that `angle` is in force, never above the title's own; `None` for `angle`: the title's own.
    fn put(&mut self, angle: Option<f32>) -> Option<f32> {
        let next = angle.filter(|angle| *angle < self.title);
        if next == self.ours {
            return None;
        }
        self.ours = next;
        Some(next.unwrap_or(self.title))
    }

    fn now(&self) -> f32 {
        self.ours.unwrap_or(self.title)
    }
}

/// What the fills of a line's window did.
#[derive(Clone, Copy)]
struct Window {
    fills: u32,
    /// Fills in which the render side's copy had an angle of ours.
    held: u32,
    writes: u32,
    lowered: u32,
    raised: u32,
    back: u32,
    /// Fills with a value in the settings that is no angle; nothing is written then.
    strange: u32,
    /// Fills with as many instances as there can be, and the most that a fill's list had over them.
    at_cap: u32,
    refused: u64,
    /// The last fill's instances and list, and the instances of all.
    instances: u64,
    listed: u64,
    sum: u64,
    /// The most of each.
    most: Room,
    /// Structures that got no memory.
    failed: u64,
}

impl Window {
    const NEW: Window = Window {
        fills: 0,
        held: 0,
        writes: 0,
        lowered: 0,
        raised: 0,
        back: 0,
        strange: 0,
        at_cap: 0,
        refused: 0,
        instances: 0,
        listed: 0,
        sum: 0,
        most: [[0; 2]; 4],
        failed: 0,
    };
}

#[derive(Clone, Copy)]
struct State {
    manager: usize,
    values: [Value; OURS.len()],
    angle: Angle,
    /// The last count of instances while every angle was the title's and had been for a while.
    at_title: u64,
    window: Window,
}

static STATE: Mutex<State> = Mutex::new(State {
    manager: 0,
    values: [Value::NEW; OURS.len()],
    angle: Angle::NEW,
    at_title: 0,
    window: Window::NEW,
});
/// The image's base, once the fill's call is ours.
static BASE: AtomicUsize = AtomicUsize::new(0);

fn state() -> MutexGuard<'static, State> {
    STATE.lock().unwrap_or_else(|e| e.into_inner())
}

fn read<T: Copy>(at: usize) -> T {
    // SAFETY: the title's plain data, aligned: in its mapped image (the size is checked in `known`), or behind a pointer
    // the title itself has just followed on this thread.
    unsafe { (at as *const T).read_volatile() }
}

/// What is asked for now: a trial's, or this run's.
fn asked() -> Option<f32> {
    match trial::value(trial::Name::RtAngle) {
        Some(degrees) => (degrees > 0.0).then(|| degrees.clamp(LEAST, MOST)),
        None => own(),
    }
}

/// `LARP_RT_ANGLE`: degrees, or `off` for the title's own.
fn own() -> Option<f32> {
    static OWN: OnceLock<Option<f32>> = OnceLock::new();
    *OWN.get_or_init(|| {
        let text = std::env::var("LARP_RT_ANGLE").ok();
        parse(text.as_deref()).unwrap_or_else(|| {
            tracing::warn!("LARP_RT_ANGLE={}: degrees or off; it is {DEFAULT}", text.unwrap_or_default());
            Some(DEFAULT)
        })
    })
}

/// `Some(None)`: the title's own; `None`: not its words.
fn parse(text: Option<&str>) -> Option<Option<f32>> {
    match text.map(str::trim) {
        None | Some("" | "on") => Some(Some(DEFAULT)),
        Some("off") => Some(None),
        Some(t) => {
            let degrees = t.parse::<f32>().ok().filter(|v| v.is_finite() && *v >= 0.0)?;
            Some((degrees > 0.0).then(|| degrees.clamp(LEAST, MOST)))
        }
    }
}

/// The scene's manager, if there is one and it is where they all are.
fn manager(base: usize) -> Option<usize> {
    let at: usize = read(base + MANAGER);
    let made = read::<u32>(base + MADE) as usize;
    one_of(at, base + FIRST, made.min(8)).then_some(at)
}

fn one_of(at: usize, first: usize, made: usize) -> bool {
    at >= first && (at - first).is_multiple_of(EACH) && (at - first) / EACH < made
}

/// How long the list is that the fill has just walked.
fn listed(base: usize) -> u64 {
    let phase: usize = read(base + PHASE);
    let half: i32 = read(base + LIST_HALF);
    if phase == 0 || !(0..4).contains(&half) {
        return 0;
    }
    let number = read::<u32>(phase + 0xc) as usize;
    if number * LISTS_EACH >= LISTS_HALF {
        return 0;
    }
    let list: usize = read(base + LISTS + half as usize * LISTS_HALF + number * LISTS_EACH);
    if list == 0 { 0 } else { read::<i32>(list + 0x24).max(0) as u64 }
}

fn room(base: usize, manager: usize) -> Room {
    let of = |used: usize, most: usize| [u64::from(read::<u32>(manager + used)), u64::from(read::<u32>(manager + most))];
    let [descriptors, most] = of(DESCRIPTORS, DESCRIPTORS_MOST);
    let most = if most == 0 { u64::from(VIEW_MOST) } else { most.min(u64::from(VIEW_MOST)) };
    let there = read::<u64>(base + MEMORY_MOST).saturating_sub(read(base + MEMORY_LEAVING));
    [
        of(INSTANCES, INSTANCES_MOST),
        [descriptors, most],
        [LAST_RECORDS.load(Relaxed), RECORDS_MOST],
        [read(base + MEMORY), there],
    ]
}

/// Before the title sets the frame's records back to 0.
fn counted(_rcx: usize, base: usize) {
    let records = u64::from(read::<u16>(base + RECORDS));
    if records > 0 {
        LAST_RECORDS.store(records, Relaxed);
    }
    for (most, at) in MOST_JOBS.iter().zip([JOBS, VERTICES]) {
        most.fetch_max(u64::from(read::<u32>(base + at)), Relaxed);
    }
}

/// After the title's fill of the scene, on its thread, once a frame.
fn filled(_rcx: usize, base: usize) {
    if RESTING.iter().any(|at| read::<u64>(base + at) != 0) {
        return;
    }
    sun_bend(base);
    let Some(manager) = manager(base) else { return };
    let failed = read::<u64>(base + FAILED[(read::<u32>(base + FINISHED) & 1) as usize]);
    state().filled(manager, room(base, manager), listed(base), failed, asked());
}

/// A trial's distance for the trees that bend in the sun's scene; without one the title's is put back.
fn sun_bend(base: usize) {
    /// What we wrote last (an f32's bits).
    static LAST: AtomicU32 = AtomicU32::new(SUN_BEND_TITLE.to_bits());
    let at: usize = read(base + SUN_MANAGER);
    let made = read::<u32>(base + MADE) as usize;
    if !one_of(at, base + FIRST, made.min(8)) {
        return;
    }
    let place = at + MASTER + SUN_BEND;
    let now: f32 = read(place);
    let asked = trial::value(trial::Name::SunBend).map_or(SUN_BEND_TITLE, |v| v.clamp(0.0, SUN_BEND_TITLE));
    if now == asked || (now != SUN_BEND_TITLE && now.to_bits() != LAST.load(Relaxed)) {
        return;
    }
    LAST.store(asked.to_bits(), Relaxed);
    // SAFETY: an aligned f32 of the settings of one of the title's managers, in its mapped image, which held the title's value or
    // ours a moment ago; the title's threads read it as a plain value.
    unsafe { (place as *mut f32).write_volatile(asked) };
}

impl State {
    fn filled(&mut self, manager: usize, room: Room, listed: u64, failed: u64, asked: Option<f32>) {
        if manager != self.manager {
            // Another scene, with the title's own angles.
            (self.manager, self.values, self.angle) = (manager, [Value::NEW; OURS.len()], Angle::NEW);
        }
        let window = &mut self.window;
        let found = OURS.map(|(number, ..)| read::<f32>(manager + MASTER + number * 4));
        if found.iter().any(|v| !(0.0..=90.0).contains(v)) {
            window.strange += 1;
            return;
        }
        let mut gone = false;
        for (value, found) in self.values.iter_mut().zip(found) {
            gone |= value.found(found);
        }
        if gone {
            // The title has put its own in again, for a new scene or a new preset: from there anew.
            self.angle = Angle::NEW;
        }
        let title = self.values.iter().fold(0.0, |most: f32, v| most.max(v.title));
        let copied = |(value, (number, ..)): (&Value, (usize, &str, usize))| {
            value.ours.is_some_and(|ours| read::<f32>(manager + COPY + number * 4).to_bits() == ours.to_bits())
        };
        window.held += u32::from(self.values.iter().zip(OURS).any(copied));

        let [instances, cap] = room[0];
        let full = cap != 0 && instances >= cap;
        window.fills += 1;
        window.instances = instances;
        window.listed = listed;
        window.sum += instances;
        window.failed += failed;
        for (most, now) in window.most.iter_mut().zip(room) {
            *most = [most[0].max(now[0]), now[1]];
        }
        if full {
            window.at_cap += 1;
            window.refused = window.refused.max(listed.saturating_sub(instances));
        }
        if self.angle.wait == 0 && self.values.iter().all(|v| v.ours.is_none()) {
            self.at_title = instances;
        }

        // An empty scene (a menu, a load) says nothing about the room there is.
        let load = if instances == 0 { 0.0 } else { load(&room).0 };
        match self.angle.step(asked, title, load, full || failed > 0) {
            Step::Kept => {}
            Step::Lowered => window.lowered += 1,
            Step::Raised => window.raised += 1,
            Step::Back => window.back += 1,
        }
        let angle = asked.map(|_| self.angle.at);
        let types = trial::value(trial::Name::RtTypes).map_or(TYPES, |v| v as u32);
        for (i, (value, (number, ..))) in self.values.iter_mut().zip(OURS).enumerate() {
            let Some(new) = value.put(angle.filter(|_| types >> i & 1 == 1)) else { continue };
            // SAFETY: an aligned f32 of the title's settings, in its mapped image, which held an angle a moment ago; the
            // title's threads read it as a plain value, and it is written only where a preset is put in.
            unsafe { ((manager + MASTER + number * 4) as *mut f32).write_volatile(new) };
            window.writes += 1;
        }
    }
}

/// Every 5 s of play.
fn line() {
    let base = BASE.load(Relaxed);
    if base == 0 {
        return;
    }
    let now = {
        let mut state = state();
        let now = *state;
        state.window = Window::NEW;
        now
    };
    if now.window.fills + now.window.strange == 0 {
        return;
    }
    let jobs_most = if read::<u8>(base + JOBS_MANY) == 1 { 1024 } else { 384 };
    let [jobs, vertices] = MOST_JOBS.each_ref().map(|most| most.swap(0, Relaxed));
    tracing::info!(
        "c3light rtscene: {} jobs={jobs}/{jobs_most} vertices={vertices}/{}",
        said(&now, asked(), |at| read(base + at)),
        read::<u32>(base + VERTICES_MOST)
    );
    let w = &now.window;
    if w.raised + w.back > 0 {
        let (load, which) = load(&w.most);
        tracing::info!(
            "c3light rtscene: the scene has little room left ({} at {:.0} % of its line): the angle went up {} times and back \
             to the title's at once {} times",
            LINES[which].0,
            load * 100.0,
            w.raised,
            w.back
        );
    }
}

/// The line's text. Of each type: the title's angle / ours / the multiplier / what the cull takes.
fn said(now: &State, asked: Option<f32>, value: impl Fn(usize) -> f32) -> String {
    let w = &now.window;
    let title = now.values.iter().fold(0.0, |most: f32, v| most.max(v.title));
    let changed = now.values.iter().any(|v| v.ours.is_some());
    let angle = now.values.iter().fold(MOST, |least: f32, v| least.min(v.now()));
    let [instances, descriptors, records, memory] = w.most;
    let (fullest, which) = load(&w.most);
    let mut text = format!(
        "angle={angle:.3} title={title:.3} asked={:.3} fills={} held={} writes={} instances={} mean={:.0} most={} of={} \
         at_title={} listed={} at_cap={} refused={} descriptors={}/{} records={}/{} memory_mb={:.0}/{:.0} no_structure={} \
         lowered={} raised={} back={} fullest={}:{fullest:.2} strange={}",
        asked.unwrap_or(0.0),
        w.fills,
        w.held,
        w.writes,
        w.instances,
        w.sum as f64 / f64::from(w.fills.max(1)),
        instances[0],
        instances[1],
        now.at_title,
        w.listed,
        w.at_cap,
        w.refused,
        descriptors[0],
        descriptors[1],
        records[0],
        records[1],
        memory[0] as f64 / 1e6,
        memory[1] as f64 / 1e6,
        w.failed,
        w.lowered,
        w.raised,
        w.back,
        LINES[which].0,
        w.strange,
    );
    for (v, (_, word, multiplier)) in now.values.iter().zip(OURS) {
        let times = value(multiplier);
        let _ = write!(text, " {word}={:.3}/{:.3}/{times:.2}/{:.3}", v.title, v.now(), (v.now() * times).clamp(0.0, MOST));
    }
    // Ours is in the settings: then the render side's copy had it too, but for the first fills after a change.
    let followed = !changed || w.held > 0 || w.writes > 0;
    // And a scene with something in it has records.
    let counted = w.most[0][0] <= w.most[0][1] && w.strange == 0 && (records[0] > 0 || instances[0] == 0);
    let _ = write!(text, " check={}", if followed && counted { "ok" } else { "off" });
    text
}

/// Whether the image at `base` is the retail build's, by the code that has every place used here.
fn known(base: usize) -> Result<(), String> {
    if crate::gametime::image_size(base) < 0xab4_8f3c + 4 {
        return Err("the image is smaller than the retail build's".to_owned());
    }
    for (at, bytes) in KNOWN {
        // SAFETY: inside the mapped image, by its size.
        let there = unsafe { std::slice::from_raw_parts((base + at) as *const u8, bytes.len()) };
        if there != bytes {
            return Err(format!("the bytes at title+{at:#x} are {there:02x?}, not {bytes:02x?}"));
        }
    }
    Ok(())
}

/// Before the title runs: with ray tracing, the angles of the static things in its scene; without it, `LARP_TITLE_NO_RT=1`.
pub fn install(base: usize) {
    if larp_gpu::nort::off() {
        not_ready(base);
    } else {
        farther(base);
    }
}

/// C3LIGHT: puts [`filled`] after the title's fill and starts the line. With `LARP_RT_ANGLE=off` too: it then counts and
/// writes nothing.
fn farther(base: usize) {
    if larp_gpu::console::current() == larp_gpu::console::Console::SeriesS {
        tracing::info!("the ray-tracing scene: small things leave it where the title says (a Series S's holds less)");
        return;
    }
    if let Err(why) = known(base) {
        tracing::warn!(%why, "the ray-tracing scene: small things leave it where the title has them leave");
        return;
    }
    // SAFETY: a call of the title's, its bytes compared first, to a function that returns to its caller; no title code runs yet.
    if let Err(e) = unsafe { larp_loader::call_after(base + DONE_CALL, &DONE_CALL_OLD, counted, base) } {
        tracing::warn!(error = %e, "the ray-tracing scene: the end of the title's frame is not as known; its angles stay");
        return;
    }
    // SAFETY: a call of the title's, its bytes compared first, to a function that returns to its caller; no title code runs yet.
    match unsafe { larp_loader::call_after(base + FILL_CALL, &FILL_CALL_OLD, filled, base) } {
        Ok(()) => {
            BASE.store(base, Relaxed);
            each_step(line);
            match own() {
                Some(angle) => tracing::info!(
                    "the ray-tracing scene: static things stay in it down to {angle} degrees (LARP_RT_ANGLE; off: the title's)"
                ),
                None => tracing::info!("the ray-tracing scene: small things leave it where the title says (LARP_RT_ANGLE=off)"),
            }
        }
        Err(e) => tracing::warn!(error = %e, "the ray-tracing scene: the title's fill is not as known; its angles stay"),
    }
}

/// C3NORT: patches the function to answer false when ray tracing is off and `LARP_TITLE_NO_RT=1`. Before
/// the title runs.
fn not_ready(base: usize) {
    if std::env::var_os("LARP_TITLE_NO_RT").is_none_or(|v| v != "1") {
        return;
    }
    // SAFETY: the title's code, not running yet; its bytes are compared first.
    match unsafe { larp_loader::patch(base + READY_FN, &HEAD, &NOT_READY) } {
        Ok(()) => tracing::info!(
            "ray tracing off: the title's ray-tracing scene answers not ready (0x144fd8550): \
             it takes its own passes without ray tracing where it has them"
        ),
        Err(e) => tracing::warn!(error = ?e, "ray tracing off: the title's scene check is not the retail build's; left as it is"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Where the `[rip+disp]` of an instruction points that lies at `at` and has its four bytes at `disp`, up to `end`.
    fn aim(at: usize, code: &[u8], disp: usize, end: usize) -> usize {
        let disp = i32::from_le_bytes(code[disp..disp + 4].try_into().unwrap());
        (at + end).checked_add_signed(disp as isize).unwrap()
    }

    #[test]
    fn the_title_s_code_names_the_places() {
        assert_eq!(aim(FILL_CALL, &FILL_CALL_OLD, 1, 5), 0x50e_cfd0, "the fill");
        assert_eq!(aim(0x50e_d0ac, &MANAGER_LOAD, 3, 7), MANAGER);
        assert_eq!(aim(0x328_3b55, &SUN_MANAGER_LOAD, 3, 8), SUN_MANAGER);
        assert_eq!(aim(0x50e_d015, &LIST_LOAD, 3, 7), PHASE);
        assert_eq!(aim(0x50e_d015, &LIST_LOAD, 10, 14), LIST_HALF);
        assert_eq!(aim(0x50e_d015, &LIST_LOAD, 17, 21) + 0x210, LISTS);
        assert_eq!(aim(0x30_71e7, &RECORDS_CLEAR, 3, 7), RECORDS);
        assert_eq!(aim(DONE_CALL, &DONE_CALL_OLD, 1, 5), 0x30_7760, "what comes before the records are set to 0");
        assert_eq!(aim(0x522_0e10, &RESTING_LOAD, 3, 7), RESTING[1]);
        assert_eq!(aim(0x522_0e10, &RESTING_LOAD, 10, 14), RESTING[0]);
        assert_eq!(LIST_LOAD[27..31], (LISTS_HALF as u32).to_le_bytes());
        assert_eq!(aim(READY_FN, &HEAD, 5, 9), MANAGER, "the check of C3NORT asks the same manager");
        assert!(OURS.iter().all(|t| t.0 != 1 && t.0 != 4 && t.0 < 15), "neither people nor vehicles");
    }

    #[test]
    fn the_words_of_the_switch() {
        assert_eq!(parse(None), Some(Some(0.5)));
        assert_eq!(parse(Some(" 0.75 ")), Some(Some(0.75)));
        assert_eq!([parse(Some("off")), parse(Some("0"))], [Some(None); 2]);
        assert_eq!(parse(Some("0.001")), Some(Some(LEAST)));
        assert_eq!([parse(Some("small")), parse(Some("-1")), parse(Some("nan"))], [None; 3]);
    }

    #[test]
    fn a_value_goes_back_to_the_title_s_own() {
        let mut v = Value::NEW;
        assert!(!v.found(1.5));
        assert_eq!((v.put(Some(0.5)), v.now()), (Some(0.5), 0.5));
        assert!(!v.found(0.5));
        assert_eq!(v.put(Some(0.5)), None, "it is there");
        assert_eq!(v, Value { title: 1.5, ours: Some(0.5) });
        assert!(v.found(1.0), "a new preset of the title's");
        assert_eq!(v, Value { title: 1.0, ours: None });
        assert_eq!(v.put(Some(0.5)), Some(0.5));
        assert_eq!(v.put(None), Some(1.0));
        assert_eq!((v.put(None), v.put(Some(1.0)), v.put(Some(3.0))), (None, None, None), "never above the title's");
    }

    #[test]
    fn a_manager_is_one_of_the_title_s() {
        assert!(one_of(0x1000, 0x1000, 1) && one_of(0x1000 + EACH, 0x1000, 2));
        assert!(!one_of(0, 0x1000, 2) && !one_of(0x1000 + EACH, 0x1000, 1) && !one_of(0x1008, 0x1000, 2));
    }

    #[test]
    fn the_fullest_counts() {
        let (at, which) = load(&[[4096, 8192], [32768 / 10, 32768], [0, 16384], [0, 0]]);
        assert!((at - 0.5 / 0.85).abs() < 1e-4 && which == 0);
        let (at, which) = load(&[[4096, 8192], [0, 32768], [16384, 16384], [95, 100]]);
        assert!((at - 1.0 / 0.85).abs() < 1e-4 && which == 2);
        assert_eq!(load(&[[0; 2]; 4]).0, 0.0);
    }

    /// A scene with `always` instances and `small` more at 1.5 degrees that grow with the area; what an angle brings
    /// is seen two fills later. Gives the most instances and the steps.
    struct Scene {
        angle: Angle,
        late: [f32; 2],
        most: u64,
        steps: Vec<Step>,
    }

    impl Scene {
        fn new() -> Scene {
            Scene { angle: Angle::NEW, late: [1.5; 2], most: 0, steps: Vec::new() }
        }

        fn run(&mut self, fills: usize, always: f32, small: f32, asked: Option<f32>) {
            for _ in 0..fills {
                let [at, next] = self.late;
                let instances = ((always + small * (1.5 / at).powi(2)) as u64).min(8192);
                self.most = self.most.max(instances);
                let step = self.angle.step(asked, 1.5, load(&[[instances, 8192], [0; 2], [0; 2], [0; 2]]).0, instances >= 8192);
                if step != Step::Kept {
                    self.steps.push(step);
                }
                self.late = [next, self.angle.at];
            }
        }
    }

    #[test]
    fn with_room_the_angle_asked_for_is_there_soon_and_stays() {
        let mut s = Scene::new();
        s.run(40, 1000.0, 300.0, Some(0.5));
        assert_eq!(s.angle.at, 0.5, "{:?}", s.steps);
        assert!(s.steps.len() <= 3 && s.steps.iter().all(|s| *s == Step::Lowered), "{:?}", s.steps);
        let steps = s.steps.len();
        s.run(1000, 1000.0, 300.0, Some(0.5));
        assert_eq!((s.angle.at, s.steps.len()), (0.5, steps));
        s.run(1, 1000.0, 300.0, None);
        assert_eq!(s.angle.at, 1.5, "off: the title's at once");
    }

    #[test]
    fn without_room_it_stops_on_the_way_and_nothing_is_ever_dropped() {
        for (always, small) in [(3000.0, 1500.0), (5000.0, 300.0), (0.0, 4000.0), (6500.0, 100.0), (6900.0, 50.0)] {
            let mut s = Scene::new();
            s.run(2000, always, small, Some(0.5));
            assert!(s.most as f32 <= 8192.0 * 0.85 + 1.0, "{always} {small}: {} instances", s.most);
            assert!((0.5..=1.5).contains(&s.angle.at));
            assert!(s.steps.iter().all(|s| *s == Step::Lowered), "{always} {small}: {:?}", s.steps);
            let steps = s.steps.len();
            s.run(2000, always, small, Some(0.5));
            assert_eq!(s.steps.len(), steps, "{always} {small}: it stands still");
        }
    }

    #[test]
    fn a_scene_that_fills_up_gives_the_angle_back() {
        let mut s = Scene::new();
        s.run(100, 1000.0, 300.0, Some(0.5));
        assert_eq!(s.angle.at, 0.5);
        s.steps.clear();
        s.run(100, 4400.0, 300.0, Some(0.5));
        assert_eq!(s.steps, [Step::Raised], "a little over the line: a little back");
        assert!(s.angle.at > 0.5 && s.angle.at < 0.6, "{}", s.angle.at);
        s.steps.clear();
        s.run(10, 6500.0, 300.0, Some(0.5));
        assert_eq!((s.steps.as_slice(), s.angle.at), (&[Step::Back][..], 1.5), "full: the title's at once");
        s.run(2000, 6500.0, 300.0, Some(0.5));
        assert_eq!((s.steps.len(), s.angle.at), (1, 1.5), "and not down again while there is no room");
        s.run(400, 1000.0, 300.0, Some(0.5));
        assert_eq!(s.angle.at, 0.5, "but when there is");
    }

    /// Memory that fails below 0.7 degrees alone, which no count says beforehand: it tries again, ever more seldom.
    #[test]
    fn what_fails_at_a_low_angle_is_tried_ever_more_seldom() {
        let mut angle = Angle::NEW;
        let mut late = [1.5f32; 2];
        let mut back = Vec::new();
        for fill in 0..12_000 {
            let [at, next] = late;
            if angle.step(Some(0.5), 1.5, 0.2, at < 0.7) == Step::Back {
                back.push(fill);
            }
            late = [next, angle.at];
        }
        let between: Vec<i32> = back.windows(2).map(|w| w[1] - w[0]).collect();
        assert!(back.len() <= 9, "{back:?}");
        assert!(between.windows(2).all(|w| w[1] >= w[0]) && between.last().is_some_and(|b| *b >= 16 * STAY as i32), "{between:?}");
    }

    #[test]
    fn an_empty_scene_moves_nothing() {
        let mut angle = Angle::NEW;
        for _ in 0..100 {
            assert_eq!(angle.step(Some(0.5), 1.5, 0.0, false), Step::Kept);
        }
        assert_eq!(angle.at, 1.5);
        for _ in 0..100 {
            angle.step(Some(0.5), 0.25, 0.1, false);
        }
        assert_eq!(angle.at, 0.25, "a title's own that is smaller stays");
    }

    /// A manager of our own memory, driven as the title's fill drives it.
    #[test]
    fn a_fill_writes_the_static_types_alone_and_puts_them_back() {
        let mut memory = vec![0u32; EACH / 4];
        let at = memory.as_mut_ptr();
        let value = |block: usize, number: usize| {
            // SAFETY: inside our own block.
            f32::from_bits(unsafe { at.add(block / 4 + number).read_volatile() })
        };
        let set = |block: usize, number: usize, v: f32| {
            // SAFETY: as above.
            unsafe { at.add(block / 4 + number).write_volatile(v.to_bits()) }
        };
        for number in 0..15 {
            set(MASTER, number, if (5..8).contains(&number) { 1.25 } else { 1.5 });
        }
        let mut state = State {
            manager: 0,
            values: [Value::NEW; OURS.len()],
            angle: Angle::NEW,
            at_title: 0,
            window: Window::NEW,
        };
        let room = |instances: u64| [[instances, 8192], [0, 32768], [900, 16384], [0, 0]];
        let failing = |state: &mut State, count: usize, instances: u64, failed: u64, asked: Option<f32>| {
            for _ in 0..count {
                for number in 0..15 {
                    set(COPY, number, value(MASTER, number));
                }
                state.filled(at as usize, room(instances), instances + 7, failed, asked);
            }
        };
        let fills = |state: &mut State, count: usize, instances: u64, asked: Option<f32>| failing(state, count, instances, 0, asked);
        fills(&mut state, 60, 500, Some(0.5));
        for number in 0..15 {
            let ours = OURS.iter().enumerate().any(|(i, t)| t.0 == number && TYPES >> i & 1 == 1);
            let title = if (5..8).contains(&number) { 1.25 } else { 1.5 };
            assert_eq!(value(MASTER, number), if ours { 0.5 } else { title }, "type {number}");
        }
        assert_eq!(state.at_title, 500);
        let w = state.window;
        assert_eq!((w.fills, w.writes, w.lowered, w.failed, w.strange), (60, TYPES.count_ones() * w.lowered, w.lowered, 0, 0));
        assert!(w.held > 0 && w.lowered > 0);
        let text = said(&state, Some(0.5), |_| 1.0);
        assert!(text.starts_with("angle=0.500 title=1.500 asked=0.500 fills=60 "), "{text}");
        assert!(text.contains(" instances=500 mean=500 most=500 of=8192 at_title=500 listed=507 at_cap=0 refused=0 "), "{text}");
        assert!(text.contains(" tree=1.500/0.500/1.00/0.500 ") && text.ends_with(" check=ok"), "{text}");
        assert!(text.contains(" list=1.500/1.500/1.00/1.500 "), "the lists keep the title's: {text}");
        set(MASTER, 2, 1.0);
        fills(&mut state, 1, 500, Some(0.5));
        assert_eq!((value(MASTER, 2), value(MASTER, 3)), (1.0, 1.5), "a new preset: from the title's own again");
        set(MASTER, 2, 1.5);
        fills(&mut state, 60, 500, Some(0.5));
        assert_eq!((value(MASTER, 2), value(MASTER, 3)), (0.5, 0.5));
        state.window = Window::NEW;
        fills(&mut state, 1, 8192, Some(0.5));
        assert_eq!((state.window.back, state.window.at_cap, state.window.refused), (1, 1, 7));
        // Three structures without memory in every frame: each frame counts, and the title's angle stays.
        fills(&mut state, 400, 500, Some(0.5));
        assert_eq!(value(MASTER, 3), 0.5);
        state.window = Window::NEW;
        failing(&mut state, 200, 500, 3, Some(0.5));
        assert_eq!((state.window.failed, state.window.back, value(MASTER, 3)), (600, 1, 1.5));
        fills(&mut state, 1, 500, None);
        assert!((0..15).all(|n| value(MASTER, n) == if (5..8).contains(&n) { 1.25 } else { 1.5 }));
        set(MASTER, 2, f32::NAN);
        fills(&mut state, 1, 500, Some(0.5));
        assert_eq!(state.window.strange, 1);
        assert_eq!(value(MASTER, 3), 1.5, "nothing is written beside a value that is none");
    }
}
