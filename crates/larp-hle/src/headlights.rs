//! C3LIGHT: the headlights of the player's own car cast their shadows from a sharp map.
//! `docs/topics/lamp-shadows.md` "The player's headlights".
//!
//! With `local_shadow_quality` at high a lamp's shadow map has 2048, 1024, 512 or 256 texels a side (the levels 3 to 0), and a
//! frame has two of the first, ten of the second and eight of the third for the lights that need one drawn. Nearly every
//! headlight's record has a flag ([`LOW`]) that keeps a light out of the two larger sizes, so a car's lights get 512: 14 cm
//! a texel at 30 m, seen as steps along every shadow they throw. For the player's own car the title takes the flag off
//! again (`FUN_14014a8e0`), but only while three bytes of its light settings are 1 ([`OPENS`]), and two of them are 1 only
//! with the traced shadows of the sun or of the lamps above low (`FUN_143281ce0`). By [`install`] they no longer count: a
//! stub in place of the first of the three jumps takes the flag off whenever our switch says so, and asks the title's
//! bytes when it does not.
//!
//! The place runs when a car's lights are made or made again, on the title's job threads, and not every frame. The frame's
//! list of lights, though, has its flags from the light itself, read each frame, so when the switch turns while a car
//! stands there [`frame`] turns the flag of the lights the stub has seen.
//!
//! Two gates lie ahead of the stub and are the title's still: the light is on the player's own car, and the car's lights cast
//! shadows at all, which asks a byte ([`CASTS_AT_ALL`], `local_shadow_quality` at high or traced lamp shadows) and a value
//! of the hour and the weather above 0.5 ([`HOUR`]). The line every 5 s has both.
//!
//! A lamp that moves has its map drawn anew in every frame, from the light as that frame lists it (`FUN_141518430`), so its shadow is
//! never a frame behind the car. What can turn from frame to frame is the map's size: it goes by the light's weight, above
//! 0.75 and 0.5 (`FUN_140117ab0`), with no margin between up and down, and by how many maps of a size are left. [`Watch`]
//! counts that in every frame.
//!
//! `LARP_HEADLIGHTS=off`: the title's rule. A trial's `headlights=0|1` wins over it (`larp_gpu::trial`).

use std::fmt::Write as _;
use std::mem::offset_of;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicUsize, Ordering::Relaxed};
use std::time::Duration;

use larp_controls::peek;
use larp_gpu::threadset::each_step;
use larp_gpu::trial::{self, Name};
use larp_loader::callhook;

/// The build whose places these are (its BLAKE3).
const BUILD: &str = "b99f876b74d4a77f03af5f878223b27bd647b5c35a79d5decd9f716504239e93";

/// In `FUN_14014a8e0`, for a headlight of the player's own car whose shadows are on: the light (`r13`) is given the flags
/// [`CASTS`] (`edi`), then the three bytes are asked, and [`LOW`] is taken off.
const PLACE: usize = 0x0014_B471;
const CODE: [u8; 77] = [
    0x81, 0xCF, 0xC0, 0x01, 0x00, 0x04, // or edi, 40001C0h
    0x41, 0x89, 0xBD, 0x98, 0x00, 0x00, 0x00, // mov [r13+98h], edi
    0x48, 0x8B, 0x05, 0x0B, 0x45, 0xA3, 0x0A, // mov rax, [the light settings]
    0x80, 0xB8, 0x8D, 0x01, 0x00, 0x00, 0x01, // cmp byte [rax+18Dh], 1
    0x0F, 0x85, 0xA2, 0xFC, 0xFF, 0xFF, // jne LEAVE; the stub's jump
    0x80, 0xB8, 0x90, 0x01, 0x00, 0x00, 0x01, // cmp byte [rax+190h], 1
    0x0F, 0x85, 0x95, 0xFC, 0xFF, 0xFF, // jne LEAVE
    0x80, 0xB8, 0xCF, 0x01, 0x00, 0x00, 0x01, // cmp byte [rax+1CFh], 1
    0x0F, 0x85, 0x88, 0xFC, 0xFF, 0xFF, // jne LEAVE
    0x81, 0xE7, 0xFF, 0xFF, 0xDF, 0xFF, // and edi, ~LOW
    0x41, 0x89, 0xBD, 0x98, 0x00, 0x00, 0x00, // mov [r13+98h], edi
    0xE9, 0x76, 0xFC, 0xFF, 0xFF, // jmp LEAVE
];
/// The first of the three jumps, and its length.
const JUMP: usize = 0x0014_B48C;
const JUMP_LEN: usize = 6;
/// Where the title goes on: at its second byte, where it takes the flag off, and past it all. The last two set `rax` and `rcx`
/// before they read them, so those two registers are the stub's.
const REST: usize = 0x0014_B492;
const CLEAR: usize = 0x0014_B4AC;
const LEAVE: usize = 0x0014_B134;

/// The title's pointer to its light settings, and in them the bytes asked ([`OPENS`]) and the one of the gate ahead.
const SETTINGS: usize = 0x0AB7_F990;
const OPENS: [usize; 3] = [0x18D, 0x190, 0x1CF];
const CASTS_AT_ALL: usize = 0x1D8;
/// The value of the hour and the weather that lets the player's headlights cast shadows: above 0.5 (`FUN_145ed7c70`).
const HOUR: usize = 0x0AB4_9130;
/// The player's car (`FUN_14014a8e0` compares the light's with it).
const CAR: usize = 0x0AB7_60C8;

/// The title's lights as they are made: a pointer to the pool, and in a light its flags and its number.
const POOL: usize = 0x09FD_66A8;
const LIGHT_FLAGS: usize = 0x98;
const LIGHT_NUMBER: usize = 0xA0;
/// The flags the place gives a light, and the one that keeps it to the small maps (`FUN_140117ab0`).
const CASTS: u32 = 0x0400_01C0;
const LOW: u32 = 0x0020_0000;

/// The frame's list of lights: its count, and of each the place, the outer angle in degrees (half the cone,
/// `FUN_144e50e20`), the reach, the flags, the entity it is on, its shadow's name, and the number of the light it was
/// made from (`FUN_140227b20`).
const DRAWN: usize = 0x0887_1F40;
const DRAWN_COUNT: usize = 0x088C_D810;
const DRAWN_SIZE: usize = 0x3D0;
const DRAWN_MOST: usize = 0x180;
const DRAWN_REACH: usize = 0x40;
const DRAWN_OUTER: usize = 0x5C;
const DRAWN_FLAGS: usize = 0x7C;
const DRAWN_ENTITY: usize = 0x288;
const DRAWN_NAME: usize = 0x340;
const DRAWN_NUMBER: usize = 0x3C8;
/// What the entity is on: a headlight's, its car.
const ENTITY_ON: usize = 0xE8;

/// The shadow maps drawn into in the last whole frame: `FUN_141518430` copies its list here at its end, in one go, with
/// the name 0 where there is none.
const MAPS: usize = 0x084C_1D00;
const MAP_SIZE: usize = 0x2F0;
const MAPS_MOST: usize = 20;
const MAP_WEIGHT: usize = 0x108;
const MAP_SIDES: usize = 0x118;
const MAP_NAME: usize = 0x238;
const MAP_LEVEL: usize = 0x254;
/// How many such maps of each level a frame has: four `u16`.
const LEVELS: usize = 0x084A_59F8;
const LARGEST: u8 = 3;
/// A light has to weigh more than this for the largest map (`FUN_140117ab0`; in first person any does).
const LARGE_FROM: f32 = 0.75;

/// How many of the lights that came to the place are kept (the stub has it as a mask of seven bits at most).
const SEEN: usize = 16;
const _: () = assert!(SEEN.is_power_of_two() && SEEN <= 128);

/// A light as it came to the place: its address, its flags (with [`LOW`] as its record has it), its number.
#[repr(C)]
struct Seen {
    light: AtomicU64,
    flags: AtomicU32,
    number: AtomicU32,
}

/// What the stub reads and writes.
#[repr(C)]
struct Shared {
    /// How many lights came to the place.
    passes: AtomicU32,
    /// Of these, those whose flag went by our switch.
    opened: AtomicU32,
    /// The switch: 0 the title's rule.
    ours: AtomicU32,
    seen: [Seen; SEEN],
}

impl Shared {
    const fn new() -> Shared {
        Shared {
            passes: AtomicU32::new(0),
            opened: AtomicU32::new(0),
            ours: AtomicU32::new(0),
            seen: [const { Seen { light: AtomicU64::new(0), flags: AtomicU32::new(0), number: AtomicU32::new(0) } }; SEEN],
        }
    }
}

static SHARED: Shared = Shared::new();
/// The image's base; 0: the stub is not in.
static BASE: AtomicUsize = AtomicUsize::new(0);
/// The switch without a trial.
static OWN: AtomicBool = AtomicBool::new(true);
/// Flags turned as the switch turned.
static TURNED: AtomicU32 = AtomicU32::new(0);
/// Frames left of [`SETTLES`] since the switch turned.
static SETTLING: AtomicU32 = AtomicU32::new(0);
/// The frames after a turn of the switch: in the first the lights' flags are turned (more than one, as a light may be
/// in the title's hands just then), at the end a line says what came of it.
const SETTLES: u32 = 30;
const TURNS: u32 = 6;

/// The code at [`JUMP`]: notes the light, then goes to `clear` if the switch is on, else asks the title's first byte and
/// goes on to `rest` or `leave`, as the title would. It uses `rax` and `rcx` alone and leaves the settings' address in
/// `rax` for `rest`. The switch is read once, so it may turn at any time.
fn stub(shared: usize, settings: usize, rest: usize, clear: usize, leave: usize) -> Vec<u8> {
    fn goes(c: &mut Vec<u8>, to: usize) {
        c.extend([0xFF, 0x25, 0, 0, 0, 0]); // jmp [rip]
        c.extend((to as u64).to_le_bytes());
    }
    let seen = |field: usize| (offset_of!(Shared, seen) + field) as u8;
    let mut c = vec![0x48, 0xB8];
    c.extend((shared as u64).to_le_bytes()); // mov rax, shared
    c.extend([0xB9, 1, 0, 0, 0]); // mov ecx, 1
    c.extend([0xF0, 0x0F, 0xC1, 0x48, offset_of!(Shared, passes) as u8]); // lock xadd [rax+passes], ecx
    c.extend([0x83, 0xE1, (SEEN - 1) as u8]); // and ecx, SEEN-1
    c.extend([0xC1, 0xE1, size_of::<Seen>().trailing_zeros() as u8]); // shl ecx, 4
    c.extend([0x48, 0x01, 0xC8]); // add rax, rcx
    c.extend([0x41, 0x8B, 0x8D]);
    c.extend((LIGHT_NUMBER as u32).to_le_bytes()); // mov ecx, [r13+A0h]
    c.extend([0x4C, 0x89, 0x68, seen(offset_of!(Seen, light))]); // mov [rax+..], r13
    c.extend([0x89, 0x78, seen(offset_of!(Seen, flags))]); // mov [rax+..], edi
    c.extend([0x89, 0x48, seen(offset_of!(Seen, number))]); // mov [rax+..], ecx
    c.push(0xA1);
    c.extend(((shared + offset_of!(Shared, ours)) as u64).to_le_bytes()); // mov eax, [ours]
    c.extend([0x85, 0xC0, 0x74, 28]); // test eax, eax; je past the jump below
    c.extend([0x48, 0xB8]);
    c.extend((shared as u64).to_le_bytes()); // mov rax, shared
    c.extend([0xF0, 0xFF, 0x40, offset_of!(Shared, opened) as u8]); // lock inc dword [rax+opened]
    goes(&mut c, clear);
    c.extend([0x48, 0xA1]);
    c.extend((settings as u64).to_le_bytes()); // mov rax, [settings]
    c.extend([0x80, 0xB8]);
    c.extend((OPENS[0] as u32).to_le_bytes());
    c.push(1); // cmp byte [rax+18Dh], 1
    c.extend([0x74, 14]); // je past the jump below
    goes(&mut c, leave);
    goes(&mut c, rest);
    c
}

/// `LARP_HEADLIGHTS`: whether ours; `None` for what it does not take.
fn parse(text: Option<&str>) -> Option<bool> {
    match text.map(|t| t.trim().to_ascii_lowercase()).as_deref() {
        None | Some("" | "on" | "1") => Some(true),
        Some("off" | "0") => Some(false),
        _ => None,
    }
}

/// Before the title runs: puts the stub in and starts the line. With the switch off it is in as well, so that the line has the
/// title's own maps.
///
/// # Safety
/// `base` is the mapped title image, and no title code runs yet.
pub unsafe fn install(blake3_hex: &str, base: usize) {
    if !blake3_hex.eq_ignore_ascii_case(BUILD) {
        tracing::warn!("the player's headlights: another build of the title; their shadows stay as they are");
        return;
    }
    // SAFETY: the caller's mapped image; the place lies inside its code.
    if unsafe { std::slice::from_raw_parts((base + PLACE) as *const u8, CODE.len()) } != CODE {
        tracing::warn!("the player's headlights: title+{PLACE:#x} is not the code known; their shadows stay as they are");
        return;
    }
    let text = std::env::var("LARP_HEADLIGHTS").ok();
    let own = parse(text.as_deref()).unwrap_or_else(|| {
        tracing::warn!("LARP_HEADLIGHTS={} is neither on nor off: on", text.unwrap_or_default());
        true
    });
    OWN.store(own, Relaxed);
    SHARED.ours.store(u32::from(own), Relaxed);
    let site = base + JUMP;
    let shared = std::ptr::from_ref(&SHARED) as usize;
    let code = stub(shared, base + SETTINGS, base + REST, base + CLEAR, base + LEAVE);
    let placed = callhook::place(site, &code).and_then(|at| {
        let jump = jump_to(callhook::rel32(site + 5, at)?);
        // SAFETY: a whole instruction of the title's, compared again, that no branch enters but at its start; the stub
        // does what it did; no title code runs yet.
        unsafe { callhook::patch_bytes(site, &CODE[JUMP - PLACE..][..JUMP_LEN], &jump) }
    });
    if let Err(e) = placed {
        tracing::warn!("the player's headlights: {e}; their shadows stay as they are");
        return;
    }
    BASE.store(base, Relaxed);
    each_step(line);
    if own {
        tracing::info!("the player's headlights may take the sharp shadow maps (LARP_HEADLIGHTS=off: the title's rule)");
    } else {
        tracing::info!("the player's headlights take shadow maps by the title's rule (LARP_HEADLIGHTS)");
    }
}

/// The jump over the title's own, with a no-op for its sixth byte.
fn jump_to(far: [u8; 4]) -> [u8; JUMP_LEN] {
    [0xE9, far[0], far[1], far[2], far[3], 0x90]
}

/// Every frame, on the title's thread of its settings: the switch as it is asked for now, and what turns with it.
pub(crate) fn frame() {
    let base = BASE.load(Relaxed);
    if base == 0 {
        return;
    }
    // (Two copies that are the same: the title's thread was not writing the list just then.)
    let copy = || peek::copy(base + MAPS, MAPS_MOST * MAP_SIZE);
    let list = copy().filter(|first| copy().as_ref() == Some(first));
    WATCH.lock().unwrap_or_else(|e| e.into_inner()).frame(list.map(|l| maps(&l)));
    let ours = trial::on(Name::Headlights, OWN.load(Relaxed));
    if SHARED.ours.swap(u32::from(ours), Relaxed) != u32::from(ours) {
        SETTLING.store(SETTLES, Relaxed);
    }
    let left = SETTLING.load(Relaxed);
    if left == 0 {
        return;
    }
    SETTLING.store(left - 1, Relaxed);
    if left > SETTLES - TURNS {
        TURNED.fetch_add(turn(base, ours), Relaxed);
    }
    if left == 1 {
        say(base, 1);
    }
}

/// A headlight of the player's car as it came to the place.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Light {
    at: usize,
    /// Its flags as its record has them, and [`CASTS`].
    recorded: u32,
    number: u32,
}

/// The lights that came to the place last, the newest first, each once.
fn recent(shared: &Shared) -> Vec<Light> {
    let passes = shared.passes.load(Relaxed) as usize;
    let mut lights: Vec<Light> = Vec::new();
    for back in 1..=passes.min(SEEN) {
        let seen = &shared.seen[(passes - back) % SEEN];
        let at = seen.light.load(Relaxed) as usize;
        if at != 0 && lights.iter().all(|l| l.at != at) {
            lights.push(Light { at, recorded: seen.flags.load(Relaxed), number: seen.number.load(Relaxed) });
        }
    }
    lights
}

fn u32_at(b: &[u8], at: usize) -> u32 {
    u32::from_le_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]])
}

fn u64_at(b: &[u8], at: usize) -> u64 {
    u64::from(u32_at(b, at)) | u64::from(u32_at(b, at + 4)) << 32
}

fn f32_at(b: &[u8], at: usize) -> f32 {
    f32::from_bits(u32_at(b, at))
}

/// The title's pool of lights: its first, their size and most; a word for each, and the bits of it set in one in use.
#[derive(Debug, PartialEq, Eq)]
struct Pool {
    first: usize,
    size: usize,
    most: usize,
    words: usize,
    used: u32,
}

impl Pool {
    const HEAD: usize = 0x38;

    fn parse(b: &[u8]) -> Option<Pool> {
        let pool = Pool {
            first: u64_at(b, 0) as usize,
            size: u32_at(b, 8) as usize,
            most: u32_at(b, 0xC) as usize,
            words: u64_at(b, 0x28) as usize,
            used: u32_at(b, 0x30),
        };
        let sound = peek::ptr(pool.first) && peek::ptr(pool.words) && pool.used != 0 && pool.size > LIGHT_NUMBER + 4;
        sound.then_some(pool)
    }

    fn read(base: usize) -> Option<Pool> {
        let at = peek::r64(base + POOL);
        Pool::parse(&Some(at).filter(|p| peek::ptr(*p)).and_then(|p| peek::copy(p, Pool::HEAD))?)
    }

    /// Which of the pool's places `at` is.
    fn place(&self, at: usize) -> Option<usize> {
        let far = at.checked_sub(self.first)?;
        let i = far / self.size;
        (far.is_multiple_of(self.size) && i < self.most).then_some(i)
    }

    /// The light's flags now, if it is still the light that came to the place.
    fn flags(&self, light: &Light) -> Option<u32> {
        let i = self.place(light.at)?;
        let used = peek::r32(self.words + 4 * i) & self.used == self.used;
        let flags = peek::r32(light.at + LIGHT_FLAGS);
        (used && peek::r32(light.at + LIGHT_NUMBER) == light.number && flags & CASTS == CASTS).then_some(flags)
    }
}

/// The three bytes the title asks; 0 before it has its light settings.
fn opens(base: usize) -> [u8; 3] {
    let settings = peek::r64(base + SETTINGS);
    if peek::ptr(settings) { OPENS.map(|o| peek::r8(settings + o)) } else { [0; 3] }
}

/// A light's flags as the rule in force makes them: `open`, without [`LOW`]; else with it as its record has it.
fn as_ruled(now: u32, recorded: u32, open: bool) -> u32 {
    if open { now & !LOW } else { (now & !LOW) | (recorded & LOW) }
}

/// Turns the flag of the lights seen to what the switch now says; how many it turned.
fn turn(base: usize, ours: bool) -> u32 {
    let Some(pool) = Pool::read(base) else { return 0 };
    let open = ours || opens(base) == [1; 3];
    let mut turned = 0;
    for light in recent(&SHARED) {
        let Some(now) = pool.flags(&light) else { continue };
        let then = as_ruled(now, light.recorded, open);
        if then == now {
            continue;
        }
        // SAFETY: the flags of a light in use in the title's pool, whose memory stays the pool's, four bytes that were just
        // read there; the title writes them with plain stores and reads them once a frame.
        let flags = unsafe { &*((light.at + LIGHT_FLAGS) as *const AtomicU32) };
        if then & LOW == 0 {
            flags.fetch_and(!LOW, Relaxed);
        } else {
            flags.fetch_or(LOW, Relaxed);
        }
        turned += 1;
    }
    turned
}

/// A light of the frame's list.
#[derive(Clone, Debug, PartialEq)]
struct Drawn {
    number: u32,
    name: u64,
    flags: u32,
    outer: f32,
    reach: f32,
    at: [f32; 3],
    entity: usize,
}

fn drawn(list: &[u8]) -> Vec<Drawn> {
    list.chunks_exact(DRAWN_SIZE)
        .map(|b| Drawn {
            number: u32_at(b, DRAWN_NUMBER),
            name: u64_at(b, DRAWN_NAME),
            flags: u32_at(b, DRAWN_FLAGS),
            outer: f32_at(b, DRAWN_OUTER),
            reach: f32_at(b, DRAWN_REACH),
            at: [0, 4, 8].map(|o| f32_at(b, o)),
            entity: u64_at(b, DRAWN_ENTITY) as usize,
        })
        .collect()
}

/// A shadow map drawn into in the last whole frame.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Map {
    name: u64,
    level: u8,
    sides: [u16; 2],
    weight: f32,
}

fn maps(list: &[u8]) -> Vec<Map> {
    list.chunks_exact(MAP_SIZE)
        .map(|b| {
            let sides = u32_at(b, MAP_SIDES);
            Map {
                name: u64_at(b, MAP_NAME),
                level: b[MAP_LEVEL],
                sides: [sides as u16, (sides >> 16) as u16],
                weight: f32_at(b, MAP_WEIGHT),
            }
        })
        .filter(|m| m.name != 0)
        .collect()
}

/// How the maps' sizes went from frame to frame since the last line.
#[derive(Debug, Default)]
struct Watch {
    /// Of each light the level of its map (the larger, of a light with two), and for how many frames it has had none.
    lights: Vec<(u64, u8, u32)>,
    /// The headlights of the last line, by name.
    heads: Vec<u64>,
    frames: u32,
    /// Frames in which the title was writing the list.
    torn: u32,
    /// Maps whose level was another one than in the frame before, and those of them that were a headlight's.
    turns: u32,
    head_turns: u32,
    /// Headlights that had no map for a few frames ([`BLINK`] at most) and then had one again.
    head_blinks: u32,
    /// The last turn: the levels before and after, and the light's weight.
    last: Option<(u8, u8, f32)>,
}

const BLINK: u32 = 30;
static WATCH: Mutex<Watch> =
    Mutex::new(Watch { lights: Vec::new(), heads: Vec::new(), frames: 0, torn: 0, turns: 0, head_turns: 0, head_blinks: 0, last: None });

impl Watch {
    /// A frame's maps; none where they could not be read whole.
    fn frame(&mut self, maps: Option<Vec<Map>>) {
        self.frames += 1;
        let Some(mut maps) = maps else {
            self.torn += 1;
            return;
        };
        maps.sort_by_key(|m| (m.name, std::cmp::Reverse(m.level)));
        maps.dedup_by_key(|m| m.name);
        for light in &mut self.lights {
            light.2 += 1;
        }
        for m in &maps {
            let Some(light) = self.lights.iter_mut().find(|l| l.0 == m.name) else {
                self.lights.push((m.name, m.level, 0));
                continue;
            };
            let head = self.heads.contains(&m.name);
            let (before, gone) = (light.1, light.2 - 1);
            (light.1, light.2) = (m.level, 0);
            if gone == 0 && before != m.level {
                self.turns += 1;
                self.head_turns += u32::from(head);
                self.last = Some((before, m.level, m.weight));
            }
            self.head_blinks += u32::from(gone != 0 && head);
        }
        self.lights.retain(|l| l.2 <= BLINK);
    }

    /// The counts since the last such call, in words; from here on `heads` are the headlights.
    fn words(&mut self, heads: Vec<u64>) -> String {
        let last = self.last.map_or_else(|| "-".to_owned(), |(from, to, weight)| format!("{from}>{to}@{weight:.2}"));
        let words = format!(
            "frames={} torn={} level_turns={} head_turns={} head_blinks={} last_turn={last}",
            self.frames, self.torn, self.turns, self.head_turns, self.head_blinks
        );
        *self = Watch { lights: std::mem::take(&mut self.lights), heads, ..Watch::default() };
        words
    }
}

/// A headlight of the player's car: its flags as recorded and now, as it is in the frame's list, whether it is on the car
/// that is the player's now, and its map.
#[derive(Clone, Debug, PartialEq)]
struct Head {
    recorded: u32,
    now: u32,
    drawn: Option<Drawn>,
    own: bool,
    map: Option<Map>,
}

/// What the title has at a moment.
#[derive(Clone, Debug, Default, PartialEq)]
struct Look {
    car: bool,
    opens: [u8; 3],
    casts: u8,
    hour: f32,
    heads: Vec<Head>,
    drawn: Vec<Drawn>,
    /// The count the title gives for them.
    listed: usize,
    maps: Vec<Map>,
    most: [u16; 4],
}

/// Reads it, by copies that cannot fault, while the title's threads may be at any of it.
fn look(base: usize) -> Look {
    let settings = peek::r64(base + SETTINGS);
    let car = peek::r64(base + CAR);
    let listed = peek::r32(base + DRAWN_COUNT) as usize;
    let drawn = drawn(&peek::copy(base + DRAWN, listed.min(DRAWN_MOST) * DRAWN_SIZE).unwrap_or_default());
    let maps = maps(&peek::copy(base + MAPS, MAPS_MOST * MAP_SIZE).unwrap_or_default());
    let pool = Pool::read(base);
    let heads = recent(&SHARED)
        .iter()
        .filter_map(|light| {
            let now = pool.as_ref()?.flags(light)?;
            let drawn = drawn.iter().find(|d| d.number == light.number).cloned();
            let on = |d: &Drawn| car != 0 && peek::ptr(d.entity) && peek::r64(d.entity + ENTITY_ON) == car;
            let own = drawn.as_ref().is_some_and(on);
            // (Of a light with two maps, the larger.)
            let map = drawn.as_ref().and_then(|d| maps.iter().filter(|m| m.name == d.name).max_by_key(|m| m.level).copied());
            Some(Head { recorded: light.recorded, now, drawn, own, map })
        })
        .collect();
    Look {
        car: car != 0,
        opens: opens(base),
        casts: if peek::ptr(settings) { peek::r8(settings + CASTS_AT_ALL) } else { 0 },
        hour: peek::rf32(base + HOUR),
        heads,
        drawn,
        listed,
        maps,
        most: [0, 2, 4, 6].map(|o| peek::r16(base + LEVELS + o)),
    }
}

impl Look {
    fn is_head(&self, name: u64) -> bool {
        self.heads.iter().any(|h| h.drawn.as_ref().is_some_and(|d| d.name == name))
    }

    fn of_level(&self, level: u8) -> impl Iterator<Item = &Map> {
        self.maps.iter().filter(move |m| m.level == level)
    }

    /// The lights that weigh enough for a map of the largest size and may have one, and have a smaller one, while the
    /// headlights hold one and none is left.
    fn without(&self) -> Vec<&Map> {
        let ours = self.of_level(LARGEST).any(|m| self.is_head(m.name));
        if !ours || self.of_level(LARGEST).count() < usize::from(self.most[usize::from(LARGEST)]) {
            return Vec::new();
        }
        self.maps
            .iter()
            .filter(|m| m.level < LARGEST && m.weight > LARGE_FROM && !self.is_head(m.name))
            .filter(|m| self.of_level(LARGEST).all(|l| l.name != m.name))
            .filter(|m| self.drawn.iter().any(|d| d.name == m.name && d.flags & LOW == 0))
            .collect()
    }

    /// Whether the parts agree: a list no longer than the title's, levels that exist, no more of the largest maps than
    /// there are, and no headlight with a map whose sides are 0.
    fn agrees(&self) -> bool {
        self.listed <= DRAWN_MOST
            && self.maps.iter().all(|m| m.level <= LARGEST)
            && self.of_level(LARGEST).count() <= usize::from(self.most[usize::from(LARGEST)])
            && self.heads.iter().filter_map(|h| h.map).all(|m| m.sides.iter().all(|&s| s > 0))
    }

    /// Whether every headlight is in the frame's list (which the title makes anew each frame, so a look can fall into that).
    fn whole(&self) -> bool {
        self.agrees() && self.heads.iter().all(|h| h.drawn.is_some())
    }

    /// A value of every headlight, `/` between them; `-` where there is none.
    fn each(&self, one: &dyn Fn(&Head) -> Option<String>) -> String {
        let all: Vec<String> = self.heads.iter().map(|h| one(h).unwrap_or_else(|| "-".to_owned())).collect();
        if all.is_empty() { "-".to_owned() } else { all.join("/") }
    }

    /// The line's words but the stub's counts.
    fn words(&self) -> String {
        let low = |flags: u32| u32::from(flags & LOW != 0).to_string();
        let of_drawn = |one: fn(&Drawn) -> String| self.each(&|h| h.drawn.as_ref().map(one));
        let of_map = |one: fn(&Map) -> String| self.each(&|h| h.map.as_ref().map(one));
        let heads_large = self.of_level(LARGEST).filter(|m| self.is_head(m.name)).count();
        let without = self.without();
        let mut words = format!(
            "gate_casts={} gate_hour={:.2} title_opens={}/{}/{} car={} lights={} on_the_car={} level={} map={} low_recorded={} \
             low_now={} low_drawn={} outer={} reach={} weight={} large={}/{} large_ours={heads_large} lost_large={} \
             maps={}/{}/{}/{} drawn={} check={}",
            self.casts,
            self.hour,
            self.opens[0],
            self.opens[1],
            self.opens[2],
            u32::from(self.car),
            self.heads.len(),
            self.each(&|h| h.drawn.as_ref().map(|_| u32::from(h.own).to_string())),
            of_map(|m| m.level.to_string()),
            of_map(|m| format!("{}x{}", m.sides[0], m.sides[1])),
            self.each(&|h| Some(low(h.recorded))),
            self.each(&|h| Some(low(h.now))),
            self.each(&|h| h.drawn.as_ref().map(|d| low(d.flags))),
            of_drawn(|d| format!("{:.1}", d.outer)),
            of_drawn(|d| format!("{:.1}", d.reach)),
            of_map(|m| format!("{:.2}", m.weight)),
            self.of_level(LARGEST).count(),
            self.most[usize::from(LARGEST)],
            without.len(),
            self.of_level(0).count(),
            self.of_level(1).count(),
            self.of_level(2).count(),
            self.of_level(3).count(),
            self.listed,
            if self.agrees() { "ok" } else { "off" },
        );
        let mut others = |what: &str, of: &[&Map]| {
            for m in of.iter().take(3) {
                let (at, kind) = self.drawn.iter().find(|d| d.name == m.name).map_or(([0.0; 3], "gone"), |d| {
                    (d.at, if d.flags & 8 != 0 { "a car's" } else { "a lamp" })
                });
                // (Into a string: it cannot fail.)
                let _ = write!(
                    words,
                    "; {what}: {kind} at {:.0},{:.0},{:.0} {}x{} weight {:.2}",
                    at[0], at[1], at[2], m.sides[0], m.sides[1], m.weight
                );
            }
        };
        others("also large", &self.of_level(LARGEST).filter(|m| !self.is_head(m.name)).collect::<Vec<_>>());
        others("lost it", &without);
        words
    }
}

/// Every 5 s.
fn line() {
    let base = BASE.load(Relaxed);
    if base != 0 {
        say(base, 4);
    }
}

/// The line; up to `tries` looks for one that has every headlight in the frame's list.
fn say(base: usize, tries: u32) {
    let mut seen = look(base);
    for _ in 1..tries {
        if seen.whole() {
            break;
        }
        std::thread::sleep(Duration::from_millis(2));
        seen = look(base);
    }
    let heads = seen.heads.iter().filter_map(|h| h.drawn.as_ref()).map(|d| d.name).collect();
    let watched = WATCH.lock().unwrap_or_else(|e| e.into_inner()).words(heads);
    tracing::info!(
        "c3light headlights: ours={} passes={} opened={} turned={} {watched} {}",
        SHARED.ours.load(Relaxed),
        SHARED.passes.load(Relaxed),
        SHARED.opened.load(Relaxed),
        TURNED.load(Relaxed),
        seen.words(),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The title's address a RIP-relative or jump operand at `CODE[at..at + 4]` names.
    fn aims(at: usize) -> usize {
        (PLACE + at + 4).wrapping_add_signed(u32_at(&CODE, at) as i32 as isize)
    }

    #[test]
    fn the_places_are_those_the_title_s_code_names() {
        assert_eq!(aims(0x10), SETTINGS);
        assert_eq!([0x1D, 0x2A, 0x37, 0x49].map(aims), [LEAVE; 4]);
        assert_eq!(CODE[JUMP - PLACE..][..2], [0x0F, 0x85]);
        assert_eq!(JUMP + JUMP_LEN, REST);
        for (at, byte) in [(0x14, OPENS[0]), (REST - PLACE, OPENS[1]), (0x2E, OPENS[2])] {
            assert_eq!((CODE[at..at + 2].to_vec(), u32_at(&CODE, at + 2) as usize, CODE[at + 6]), (vec![0x80, 0xB8], byte, 1));
        }
        assert_eq!((u32_at(&CODE, 2), u32_at(&CODE, CLEAR - PLACE + 2)), (CASTS, !LOW));
        assert_eq!(CODE[CLEAR - PLACE..][..2], [0x81, 0xE7]);
        assert_eq!(u32_at(&CODE, 9) as usize, LIGHT_FLAGS);
        assert_eq!(jump_to([1, 2, 3, 4]), [0xE9, 1, 2, 3, 4, 0x90]);
    }

    #[test]
    fn what_the_stub_writes_lies_where_it_writes() {
        assert_eq!((offset_of!(Shared, seen), size_of::<Seen>()), (0x10, 0x10));
        assert_eq!([offset_of!(Seen, light), offset_of!(Seen, flags), offset_of!(Seen, number)], [0, 8, 12]);
    }

    #[repr(align(16))]
    struct Room([u8; 0x200]);

    /// The stub run as the title would: which way it goes with the switch on and off and by the title's first byte, with
    /// the settings' address in `rax` where the title goes on to its second, and the lights it noted.
    #[test]
    fn the_stub_goes_the_way_the_switch_or_the_title_says() {
        let near = the_stub_goes_the_way_the_switch_or_the_title_says as *const () as usize;
        let place = |code: &[u8]| callhook::place(near, code).unwrap();
        // Both ways out give the caller's registers back: mov eax, n; pop rdi; pop r13; ret, or with rax as it is.
        let back = [0x5F, 0x41, 0x5D, 0xC3];
        let ends = |n: u8| place(&[&[0xB8, n, 0, 0, 0][..], &back[..]].concat());
        let (clear, leave, rest) = (ends(1), ends(2), place(&back));
        let shared = Box::new(Shared::new());
        let mut settings = Box::new(Room([0; 0x200]));
        let pointer = Box::new(std::ptr::from_ref(&*settings) as usize);
        let code = stub(
            std::ptr::from_ref(&*shared) as usize,
            std::ptr::from_ref(&*pointer) as usize,
            rest,
            clear,
            leave,
        );
        assert_eq!(code.len(), 134);
        // push r13; push rdi; mov r13, rcx; mov edi, edx; jmp the stub.
        let mut enter = vec![0x41, 0x55, 0x57, 0x49, 0x89, 0xCD, 0x89, 0xD7, 0xFF, 0x25, 0, 0, 0, 0];
        enter.extend((place(&code) as u64).to_le_bytes());
        // SAFETY: code of ours that takes its two arguments as this says, keeps the registers it must, and returns.
        let run: extern "system" fn(*const Room, u32) -> u64 = unsafe { std::mem::transmute(place(&enter)) };
        let mut light = Box::new(Room([0; 0x200]));
        light.0[LIGHT_NUMBER..LIGHT_NUMBER + 4].copy_from_slice(&0x1234_5678u32.to_le_bytes());

        assert_eq!(run(&*light, 0x0424_11C0), 2, "the title's rule, its byte 0");
        settings.0[OPENS[0]] = 1;
        assert_eq!(run(&*light, 0x0424_11C0), std::ptr::from_ref(&*settings) as u64, "on to its second byte");
        assert_eq!(shared.opened.load(Relaxed), 0);
        shared.ours.store(1, Relaxed);
        assert_eq!(run(&*light, 0x0424_11C0), 1, "ours");
        settings.0[OPENS[0]] = 0;
        assert_eq!(run(&*light, 0x0424_11C0), 1, "ours, whatever the title's byte");
        assert_eq!((shared.passes.load(Relaxed), shared.opened.load(Relaxed)), (4, 2));
        let at = std::ptr::from_ref(&*light) as usize;
        assert_eq!(recent(&shared), [Light { at, recorded: 0x0424_11C0, number: 0x1234_5678 }]);

        // More lights than are kept: the last of them, the newest first.
        let lights: Vec<Room> = (0..SEEN + 3).map(|_| Room([7; 0x200])).collect();
        for l in &lights {
            run(l, CASTS);
        }
        let ats: Vec<usize> = recent(&shared).iter().map(|l| l.at).collect();
        let last: Vec<usize> = lights[3..].iter().rev().map(|l| std::ptr::from_ref(l) as usize).collect();
        assert_eq!(ats, last);
        assert_eq!(recent(&shared)[0], Light { at: last[0], recorded: CASTS, number: 0x0707_0707 });
    }

    #[test]
    fn the_flag_goes_by_the_rule_in_force() {
        let (with, bare) = (0x0424_11C0, 0x0404_11C0);
        assert_eq!((as_ruled(with, with, true), as_ruled(bare, with, true)), (bare, bare));
        assert_eq!((as_ruled(bare, with, false), as_ruled(with, with, false)), (with, with));
        // One whose record has no such flag never gets it, and the rest of the flags stay as they are now.
        assert_eq!((as_ruled(bare, bare, false), as_ruled(bare | 2, with, false)), (bare, with | 2));
    }

    #[test]
    fn the_variable_is_on_or_off() {
        assert_eq!([None, Some(""), Some(" On "), Some("1")].map(parse), [Some(true); 4]);
        assert_eq!([Some("off"), Some("0"), Some("no")].map(parse), [Some(false), Some(false), None]);
    }

    #[test]
    fn a_place_of_the_pool_is_a_whole_one() {
        let mut head = vec![0u8; Pool::HEAD];
        head[..8].copy_from_slice(&0x2_0000_0000u64.to_le_bytes());
        head[8..12].copy_from_slice(&0x130u32.to_le_bytes());
        head[12..16].copy_from_slice(&100u32.to_le_bytes());
        head[0x28..0x30].copy_from_slice(&0x3_0000_0000u64.to_le_bytes());
        assert_eq!(Pool::parse(&head), None, "no bit for one in use");
        head[0x30..0x34].copy_from_slice(&0x8000_0000u32.to_le_bytes());
        let pool = Pool::parse(&head).unwrap();
        assert_eq!((pool.size, pool.most, pool.words, pool.used), (0x130, 100, 0x3_0000_0000, 0x8000_0000));
        assert_eq!(pool.place(0x2_0000_0000 + 0x130 * 99), Some(99));
        for at in [0x1_FFFF_FFF0, 0x2_0000_0010, 0x2_0000_0000 + 0x130 * 100] {
            assert_eq!(pool.place(at), None);
        }
        // A light of ours as one in the pool: only the same one, in use, and casting shadows, has flags.
        let words = Box::new([0x8000_0000u32, 0]);
        let mut lights = Box::new(Room([0; 0x200]));
        lights.0[LIGHT_FLAGS..LIGHT_FLAGS + 4].copy_from_slice(&0x0424_11C0u32.to_le_bytes());
        lights.0[LIGHT_NUMBER..LIGHT_NUMBER + 4].copy_from_slice(&9u32.to_le_bytes());
        let first = std::ptr::from_ref(&*lights) as usize;
        let mut pool = Pool { first, size: 0x130, most: 2, words: words.as_ptr() as usize, used: 0x8000_0000 };
        let light = |at: usize, number: u32| Light { at, recorded: 0, number };
        assert_eq!(pool.flags(&light(first, 9)), Some(0x0424_11C0));
        assert_eq!((pool.flags(&light(first, 8)), pool.flags(&light(first + 0x130, 9))), (None, None));
        pool.used = 0xC000_0000;
        assert_eq!(pool.flags(&light(first, 9)), None);
    }

    /// The bytes of a light of the frame's list, and of a map.
    fn a_light(number: u32, name: u64, flags: u32) -> Vec<u8> {
        let mut b = vec![0u8; DRAWN_SIZE];
        let mut put = |at: usize, v: &[u8]| b[at..at + v.len()].copy_from_slice(v);
        put(0, &1.0f32.to_le_bytes());
        put(4, &(-2.0f32).to_le_bytes());
        put(DRAWN_REACH, &40.0f32.to_le_bytes());
        put(DRAWN_OUTER, &50.0f32.to_le_bytes());
        put(DRAWN_FLAGS, &flags.to_le_bytes());
        put(DRAWN_ENTITY, &0x1_2345_6780u64.to_le_bytes());
        put(DRAWN_NAME, &name.to_le_bytes());
        put(DRAWN_NUMBER, &number.to_le_bytes());
        b
    }

    fn a_map(name: u64, level: u8, side: u16, weight: f32) -> Vec<u8> {
        let mut b = vec![0u8; MAP_SIZE];
        b[MAP_WEIGHT..MAP_WEIGHT + 4].copy_from_slice(&weight.to_le_bytes());
        b[MAP_SIDES..MAP_SIDES + 2].copy_from_slice(&side.to_le_bytes());
        b[MAP_SIDES + 2..MAP_SIDES + 4].copy_from_slice(&side.to_le_bytes());
        b[MAP_NAME..MAP_NAME + 8].copy_from_slice(&name.to_le_bytes());
        b[MAP_LEVEL] = level;
        b
    }

    fn a_look(low: u32, lists: [Vec<u8>; 2]) -> Look {
        let (drawn, maps) = (drawn(&lists[0]), maps(&lists[1]));
        let head = |number: u32| {
            let d = drawn.iter().find(|d| d.number == number).cloned();
            let map = d.as_ref().and_then(|d| maps.iter().find(|m| m.name == d.name).copied());
            Head { recorded: CASTS | LOW, now: CASTS | low, drawn: d, own: true, map }
        };
        let heads = vec![head(7), head(8)];
        let listed = drawn.len();
        Look { car: true, opens: [1, 0, 0], casts: 1, hour: 1.0, heads, drawn, listed, maps, most: [0, 8, 10, 2] }
    }

    #[test]
    fn a_lamp_that_lost_the_largest_map_is_told_from_one_that_never_had_it() {
        let lights = |low: u32| {
            let heads = [a_light(7, 70, CASTS | 8 | low), a_light(8, 80, CASTS | 8 | low)].concat();
            [heads, a_light(1, 10, 0xC0), a_light(2, 20, 0xC0 | LOW), a_light(3, 30, 0xC0)].concat()
        };
        // Ours: both headlights at 2048; the lamp 10 weighs enough and has 1024; 20 may not have it; 30 is far.
        let heads = [a_map(70, 3, 2048, 5.0), a_map(80, 3, 2048, 4.5)].concat();
        let lamps = [a_map(10, 2, 1024, 1.5), a_map(20, 1, 512, 1.4), a_map(30, 2, 1024, 0.5), vec![0; MAP_SIZE]].concat();
        let look = a_look(0, [lights(0), [heads, lamps].concat()]);
        assert_eq!(look.maps.len(), 5, "the name 0 is no map");
        assert_eq!(look.without().iter().map(|m| m.name).collect::<Vec<_>>(), [10]);
        assert!(look.agrees() && look.whole());
        let words = look.words();
        for part in [
            "gate_casts=1 gate_hour=1.00 title_opens=1/0/0 car=1 lights=2 on_the_car=1/1 level=3/3 map=2048x2048/2048x2048",
            "low_recorded=1/1 low_now=0/0 low_drawn=0/0 outer=50.0/50.0 reach=40.0/40.0 weight=5.00/4.50",
            "large=2/2 large_ours=2 lost_large=1 maps=0/1/2/2 drawn=5 check=ok; lost it: a lamp at 1,-2,0 1024x1024 weight 1.50",
        ] {
            assert!(words.contains(part), "{part} in {words}");
        }
        assert!(!words.contains("also large"), "{words}");

        // The title's rule: the headlights at 512, and the lamps have the largest; none lost it.
        let titles = [a_map(70, 1, 512, 0.8), a_map(80, 1, 512, 0.7), a_map(10, 3, 2048, 1.5), a_map(30, 3, 2048, 0.9)];
        let look = a_look(LOW, [lights(LOW), titles.concat()]);
        assert!(look.without().is_empty());
        let words = look.words();
        for part in [
            "level=1/1 map=512x512/512x512",
            "low_now=1/1 low_drawn=1/1",
            "large=2/2 large_ours=0 lost_large=0",
            "also large: a lamp at 1,-2,0 2048x2048 weight 1.50",
        ] {
            assert!(words.contains(part), "{part} in {words}");
        }
    }

    /// A map that turns its size between two frames counts once a turn, a headlight's twice over; one that was away and came back
    /// is no turn, and counts for a headlight alone.
    #[test]
    fn the_sizes_are_watched_from_frame_to_frame() {
        let map = |name: u64, level: u8, weight: f32| maps(&a_map(name, level, 256u16 << level, weight))[0];
        let mut watch = Watch::default();
        assert!(watch.words(vec![70]).starts_with("frames=0 torn=0 level_turns=0 "));
        watch.frame(Some(vec![map(70, 3, 0.76), map(10, 2, 0.6)]));
        watch.frame(Some(vec![map(10, 2, 0.6), map(70, 2, 0.74)]));
        watch.frame(None);
        watch.frame(Some(vec![map(70, 3, 0.76), map(10, 1, 0.49)]));
        assert_eq!((watch.turns, watch.head_turns, watch.head_blinks), (3, 2, 0));
        // Both away for two frames; then back, the headlight at another size.
        watch.frame(Some(Vec::new()));
        watch.frame(Some(vec![map(20, 0, 0.1)]));
        watch.frame(Some(vec![map(70, 1, 0.3), map(10, 1, 0.49), map(20, 0, 0.1)]));
        assert_eq!((watch.turns, watch.head_turns, watch.head_blinks), (3, 2, 1));
        // A light with two maps is taken by the larger, in whatever order they come.
        watch.frame(Some(vec![map(70, 0, 0.3), map(70, 1, 0.3), map(10, 1, 0.49)]));
        assert_eq!(watch.turns, 3);
        let words = watch.words(Vec::new());
        assert!(words.starts_with("frames=8 torn=1 level_turns=3 head_turns=2 head_blinks=1 last_turn="), "{words}");
        assert!(watch.words(Vec::new()).ends_with("head_blinks=0 last_turn=-"));
        // Forgotten once it has been away for longer than a blink.
        (0..=BLINK).for_each(|_| watch.frame(Some(Vec::new())));
        assert!(watch.lights.is_empty());
    }

    #[test]
    fn a_look_into_the_middle_of_a_frame_is_not_whole() {
        // One headlight is not in the list yet, and has no map to name.
        let look = a_look(0, [a_light(7, 70, CASTS), a_map(70, 3, 2048, 5.0)]);
        assert!(look.agrees() && !look.whole());
        assert!(look.words().contains("level=3/- map=2048x2048/- "), "{}", look.words());
        // More of the largest maps than there are, or a level that is none: the figures do not agree.
        let three = [a_map(1, 3, 2048, 1.0), a_map(2, 3, 2048, 1.0), a_map(3, 3, 2048, 1.0)].concat();
        let words = a_look(0, [Vec::new(), three]).words();
        assert!(words.contains("large=3/2 "), "{words}");
        assert!(words.contains("check=off; also large: gone at 0,0,0 2048x2048 weight 1.00"), "{words}");
        assert_eq!(words.matches("also large").count(), 3);
        assert!(!a_look(0, [Vec::new(), a_map(1, 9, 2048, 1.0)]).agrees());
        // No car's lights at all.
        let none = Look::default().words();
        assert!(none.contains("lights=0 on_the_car=- level=- map=- ") && none.ends_with("check=ok"), "{none}");
    }
}
