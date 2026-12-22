//! The game as the benchmark uses it: its people and vehicles, the player, the clock, date and weather,
//! the streaming and line probes. Direct calls of its functions and script commands in the known build
//! (`addresses.rs`), made only inside the benchmark's step (`lib.rs`: on a thread of the game's, one at a
//! time).
//!
//! What each call does, and in what order, is ported from Z-ROX (`zrox-rt` `engine.rs`, `zrox`
//! `game.rs`, `entity.rs`, `query.rs`, `world.rs`; GPL-3.0-or-later, by KLVS and the Z-ROX
//! contributors): whoever reuses this credits "KLVS and Z-ROX".

use std::cell::RefCell;
use std::fmt;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::time::Instant;

use crate::addresses::{self as ad, command as cmd, entity as en, ped as pd, pool as po};
use crate::command::{Answer, Args, Handle, call};
use crate::math::{Vec3, wrap_angle};

/// What the game would not do, in words.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Error(pub &'static str);

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.0)
    }
}

pub type Result<T> = std::result::Result<T, Error>;

const GONE: Error = Error("it is no longer in the game");

/// Where the game's image is mapped.
static BASE: AtomicUsize = AtomicUsize::new(0);

pub(crate) fn set_base(base: usize) {
    BASE.store(base, Relaxed);
}

/// The address of `rva` in the game's image.
pub(crate) fn at(rva: u32) -> usize {
    BASE.load(Relaxed) + rva as usize
}

/// The game's function at `rva`, typed.
macro_rules! game_fn {
    ($rva:expr, fn($($a:ty),*) $(-> $r:ty)?) => {{
        // SAFETY: a function of the known build with this signature (`addresses.rs`).
        #[allow(unused_unsafe)]
        let f = unsafe { std::mem::transmute::<usize, extern "system" fn($($a),*) $(-> $r)?>($crate::game::at($rva)) };
        f
    }};
}
pub(crate) use game_fn;

/// Reads game memory.
///
/// # Safety
/// `a` is readable for a `T`.
pub(crate) unsafe fn rd<T: Copy>(a: usize) -> T {
    // SAFETY: by contract.
    unsafe { (a as *const T).read_unaligned() }
}

/// Writes game memory.
///
/// # Safety
/// `a` is writable for a `T`.
pub(crate) unsafe fn wr<T: Copy>(a: usize, v: T) {
    // SAFETY: by contract.
    unsafe { (a as *mut T).write_unaligned(v) };
}

/// A pointer that can be an object's.
pub(crate) fn plausible(p: usize) -> bool {
    (0x1_0000..0x7FFF_FFFF_0000).contains(&p) && p & 7 == 0
}

/// Four floats as the game passes vectors by reference.
#[repr(C, align(16))]
struct V4([f32; 4]);

impl V4 {
    const ZERO: V4 = V4([0.0; 4]);

    fn new(v: Vec3) -> V4 {
        V4([v.x, v.y, v.z, 0.0])
    }

    fn vec3(&self) -> Vec3 {
        Vec3::new(self.0[0], self.0[1], self.0[2])
    }
}

/// People or vehicles.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Ped,
    Vehicle,
}

/// A pool of the game's: its slots and which are live.
pub struct Pool {
    storage: usize,
    stride: usize,
    capacity: usize,
    flags: usize,
    live_mask: u32,
}

/// No pool of the game's has more slots.
const MAX_SLOTS: usize = 1 << 17;

impl Pool {
    /// The pool of `kind`, once the game has made it.
    fn of(kind: Kind) -> Option<Pool> {
        Pool::at(match kind {
            Kind::Ped => ad::PED_POOL,
            Kind::Vehicle => ad::VEHICLE_POOL,
        })
    }

    /// The pool the global at `global` points to, once the game has made it.
    pub fn at(global: u32) -> Option<Pool> {
        // SAFETY: the pool's global, and the live pool it points to.
        unsafe {
            let p = rd::<usize>(at(global));
            if !plausible(p) {
                return None;
            }
            let pool = Pool {
                storage: rd(p + po::STORAGE),
                stride: rd::<u32>(p + po::STRIDE) as usize,
                capacity: (rd::<u32>(p + po::CAPACITY) as usize).min(MAX_SLOTS),
                flags: rd(p + po::FLAGS),
                live_mask: rd(p + po::LIVE_MASK),
            };
            (plausible(pool.storage) && pool.stride != 0 && pool.flags != 0).then_some(pool)
        }
    }

    /// Slot `i`'s generation, if it is live.
    fn live(&self, i: usize) -> Option<u32> {
        // SAFETY: the pool's flags, one a slot.
        let f = unsafe { rd::<u32>(self.flags + 4 * i) };
        (self.live_mask & !f == 0).then_some(f & po::GENERATION_MASK)
    }

    /// The live objects.
    pub fn objects(&self) -> impl Iterator<Item = usize> + '_ {
        (0..self.capacity).filter(|&i| self.live(i).is_some()).map(|i| self.storage + self.stride * i)
    }

    /// The slot and generation of a live object (the same number: still the same one).
    pub fn slot_of(&self, ptr: usize) -> Option<u32> {
        let off = ptr.checked_sub(self.storage)?;
        let i = off / self.stride;
        if !off.is_multiple_of(self.stride) || i >= self.capacity {
            return None;
        }
        self.live(i).map(|g| i as u32 | g)
    }
}

/// A person or a vehicle.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Entity {
    ptr: usize,
    slot: u32,
    kind: Kind,
}

/// The flags for the game's test whether a person may be removed, all but the third: that one lets
/// a mission's people go. The game removes people with this much skipped itself (0x141b38613 and
/// 0x140077cc8 skip the first two, 0x1439a9582 all six). With none skipped it kept up to 26
/// passers-by on downtown's route (run c3benchclear1: population 3 and 4, no script's).
const LENIENT: [bool; 6] = [true, true, false, true, true, true];

impl Entity {
    /// The live entity at `ptr`, if it is one of `kind`.
    fn at(kind: Kind, ptr: usize) -> Option<Entity> {
        Pool::of(kind)?.slot_of(ptr).map(|slot| Entity { ptr, slot, kind })
    }

    /// The entity behind a script handle, if it is a person or a vehicle.
    fn from_handle(h: Handle) -> Option<Entity> {
        if h[0] == 0 {
            return None;
        }
        let ptr = game_fn!(ad::SCRIPT_HANDLE_TO_ENTITY, fn(*const Handle) -> usize)(&h);
        [Kind::Ped, Kind::Vehicle].into_iter().find_map(|k| Entity::at(k, ptr))
    }

    fn live(&self) -> Result<usize> {
        match Entity::at(self.kind, self.ptr) {
            Some(e) if e.slot == self.slot => Ok(self.ptr),
            _ => Err(GONE),
        }
    }

    /// Its place in its pool: the address, and the slot with its generation.
    pub fn key(&self) -> (usize, u32) {
        (self.ptr, self.slot)
    }

    pub fn kind(&self) -> Kind {
        self.kind
    }

    fn id(&self) -> Result<u32> {
        // SAFETY: a live entity.
        Ok(unsafe { rd(self.live()? + en::ID) })
    }

    pub fn position(&self) -> Result<Vec3> {
        let b = self.live()? + en::POSITION;
        // SAFETY: a live entity: three floats and two cells.
        unsafe {
            let cell = |off: usize| f32::from(rd::<i16>(b + off)) * en::CELL_M;
            Ok(Vec3::new(rd::<f32>(b) + cell(12), rd::<f32>(b + 4) + cell(14), rd(b + 8)))
        }
    }

    /// Its axes in the world: right, forward, up.
    pub fn basis(&self) -> Result<[Vec3; 3]> {
        let e = self.live()?;
        // SAFETY: a live entity's matrix rows.
        let row = |off: usize| unsafe { Vec3::new(rd(e + off), rd(e + off + 4), rd(e + off + 8)) };
        Ok([row(en::RIGHT), row(en::FORWARD), row(en::UP)])
    }

    /// Its model's hash (0: none).
    pub fn model(&self) -> Result<u64> {
        let e = self.live()?;
        // SAFETY: a live entity and its archetype.
        unsafe {
            let archetype = rd::<usize>(e + en::ARCHETYPE);
            Ok(if archetype == 0 { 0 } else { rd(archetype + en::MODEL_HASH) })
        }
    }

    fn physics(&self) -> Result<usize> {
        match game_fn!(ad::PHYSICS_COMPONENT, fn(u32) -> usize)(self.id()?) {
            0 => Err(Error("it has no physics")),
            p => Ok(p),
        }
    }

    /// Its velocity, m/s.
    pub fn velocity(&self) -> Result<Vec3> {
        let mut v = V4::ZERO;
        game_fn!(ad::PHYSICS_GET_VELOCITY, fn(usize, *mut V4))(self.physics()?, &mut v);
        Ok(v.vec3())
    }

    /// Stops it.
    pub fn stop(&self) -> Result<()> {
        game_fn!(ad::PHYSICS_SET_VELOCITY, fn(usize, *const V4))(self.physics()?, &V4::ZERO);
        Ok(())
    }

    /// Puts it at `to` at once (a vehicle with whoever is in it).
    pub fn set_position(&self, to: Vec3) -> Result<()> {
        let e = self.live()?;
        // SAFETY: the entity's own setter, one of the two known, called as the game does: update the
        // world, the physics, and no transition.
        unsafe {
            let setter = rd::<usize>(rd::<usize>(e) + en::VT_SET_POSITION);
            if setter != at(ad::ENTITY_SET_POSITION) && setter != at(ad::VEHICLE_SET_POSITION) {
                return Err(Error("no known way to move it"));
            }
            let f: extern "system" fn(usize, *const V4, u8, u8, u8) = std::mem::transmute(setter);
            f(e, &V4::new(to), 1, 1, 1);
        }
        Ok(())
    }

    /// Turns a person to `heading`.
    fn set_heading(&self, heading: f32) -> Result<()> {
        let e = self.live()?;
        // SAFETY: a ped's own heading setter.
        unsafe {
            let f: extern "system" fn(usize, f32) = std::mem::transmute(rd::<usize>(rd::<usize>(e) + en::VT_SET_HEADING));
            f(e, wrap_angle(heading));
        }
        Ok(())
    }

    /// The game's kind of population it belongs to (1-5 the ambient ones).
    pub fn population(&self) -> Result<u32> {
        let e = self.live()?;
        // SAFETY: a live entity.
        Ok(unsafe { rd::<u32>(e + en::POPULATION) } >> 18 & 0xF)
    }

    fn script_owned(&self) -> Result<bool> {
        Ok(game_fn!(ad::ENTITY_SCRIPT_OWNER, fn(usize) -> usize)(self.live()?) != 0)
    }

    /// Whether it is the world's own: ambient traffic or a passer-by, not a mission's.
    pub fn is_ambient(&self) -> bool {
        self.population().is_ok_and(|p| (1..=5).contains(&p)) && self.script_owned() == Ok(false)
    }

    /// Asks the game to remove it (it goes a moment later): a vehicle no mission owns and nobody but
    /// passers-by sit in, or a passer-by the game would remove itself. Whether it was asked.
    pub fn delete(&self) -> bool {
        let Ok(e) = self.live() else { return false };
        match self.kind {
            Kind::Vehicle => {
                let Ok(id) = self.id() else { return false };
                if self.script_owned() != Ok(false) || game_fn!(ad::VEHICLE_NONRANDOM_OCCUPANT, fn(u32) -> u8)(id) != 0 {
                    return false;
                }
                game_fn!(ad::VEHICLE_DELETE, fn(usize, u32))(e, 0);
                true
            }
            Kind::Ped => {
                if e == player_ped() || !self.is_ambient() || !Self::may_go(e, LENIENT) {
                    return false;
                }
                game_fn!(ad::PED_DELETE, fn(usize, u8))(e, 0);
                true
            }
        }
    }

    /// The game's own test whether person `e` may be removed (0x1404c8910), with its `skip` flags:
    /// which of its reasons to keep them do not count.
    fn may_go(e: usize, skip: [bool; 6]) -> bool {
        let [a, b, c, d, f, h] = skip.map(u8::from);
        game_fn!(ad::PED_CAN_BE_DELETED, fn(usize, u8, u8, u8, u8, u8, u8) -> u8)(e, a, b, c, d, f, h) != 0
    }

    /// For a log line: what the game's strict test says of this person: `may go`, the one reason it
    /// keeps them for (the flag that lets them go), `several`, or `kept` (even the lenient test).
    pub fn kept_for(&self) -> &'static str {
        let Ok(e) = self.live() else { return "gone" };
        if self.kind != Kind::Ped {
            return "-";
        }
        if Self::may_go(e, [false; 6]) {
            return "may go";
        }
        for (i, why) in [(0, "flag-0"), (3, "flag-3"), (4, "flag-4"), (5, "flag-5")] {
            let mut skip = [false; 6];
            skip[i] = true;
            if Self::may_go(e, skip) {
                return why;
            }
        }
        if Self::may_go(e, LENIENT) { "several" } else { "kept" }
    }

    /// The game's script handle of it (made if it had none, as the game's commands do).
    fn handle(&self) -> Result<Handle> {
        let mut h: Handle = [0; 2];
        game_fn!(ad::ENTITY_TO_SCRIPT_HANDLE, fn(usize, *mut Handle, i32))(self.live()?, &mut h, 2);
        if h[0] == 0 { Err(Error("it has no script handle")) } else { Ok(h) }
    }
}

/// The player's ped, or 0 while there is none (the menus, a load).
pub fn player_ped() -> usize {
    // SAFETY: a global of the game's.
    unsafe { rd(at(ad::LOCAL_PLAYER_PED)) }
}

const NO_DAMAGE: [f32; pd::DAMAGE_KINDS] = [0.0; pd::DAMAGE_KINDS];
const FULL_DAMAGE: [f32; pd::DAMAGE_KINDS] = [1.0; pd::DAMAGE_KINDS];
/// The flags of every kind of damage that can be refused (0 to 6).
const PROOFS: u32 = 0x7F;
/// The script task of standing still.
const STAND_STILL: u32 = 180;

/// The player.
#[derive(Clone, Copy, Debug)]
pub struct Player(Entity);

impl Player {
    pub fn entity(&self) -> Entity {
        self.0
    }

    pub fn position(&self) -> Result<Vec3> {
        self.0.position()
    }

    /// The vehicle they are in.
    pub fn vehicle(&self) -> Result<Option<Entity>> {
        let id = self.0.id()?;
        let c = game_fn!(ad::PED_INFO_COMPONENT, fn(u32) -> usize)(id);
        if c != 0 {
            // SAFETY: the ped's component and the info it points to.
            let in_one = unsafe {
                let info = rd::<usize>(c + pd::INFO);
                (info != 0 && rd::<u8>(info + pd::INFO_FLAGS) & pd::INFO_IN_VEHICLE != 0).then(|| rd::<u32>(info + pd::INFO_VEHICLE_ID))
            };
            if let Some(v) = in_one.map(|id| game_fn!(ad::VEHICLE_FROM_ID, fn(u32) -> usize)(id)).filter(|&v| v != 0) {
                return Ok(Entity::at(Kind::Vehicle, v));
            }
        }
        let c = game_fn!(ad::PED_VEHICLE_COMPONENT, fn(u32) -> usize)(id);
        // SAFETY: the ped's component, present or null.
        let v = unsafe { if c != 0 && rd::<u32>(c + pd::VEHICLE_FLAGS) & pd::VEHICLE_IN != 0 { rd::<usize>(c + pd::VEHICLE) & !0xF } else { 0 } };
        Ok(Entity::at(Kind::Vehicle, v))
    }

    /// The interior they are in (the game's id; 0 outside).
    pub fn interior(&self) -> Result<i32> {
        let args = Args::new().handle(self.0.handle()?);
        // SAFETY: (handle) -> i32.
        Ok(unsafe { call(cmd::GET_INTERIOR_FROM_ENTITY, args, 1) }.i32())
    }

    /// Every task they have dropped at once.
    pub fn clear_tasks(&self) -> Result<()> {
        // (The slot after the first bool is unused in the command's own layout.)
        let args = Args::new().handle(self.0.handle()?).bool(false).u64(0).bool(true).bool(true).bool(false);
        // SAFETY: (handle, bool, -, bool, bool, bool).
        unsafe { call(cmd::CLEAR_PED_TASKS_EX, args, 0) };
        Ok(())
    }

    /// Stands still until told otherwise.
    pub fn stand_still(&self) -> Result<()> {
        let args = Args::new().handle(self.0.handle()?).i32(-1);
        // SAFETY: (handle, i32 ms).
        unsafe { call(cmd::TASK_STAND_STILL, args, 0) };
        Ok(())
    }

    /// Whether they are on [`Self::stand_still`]'s task (waiting, at it or paused).
    pub fn stands_still(&self) -> Result<bool> {
        let args = Args::new().handle(self.0.handle()?).u32(STAND_STILL);
        // SAFETY: (handle, i32) -> i32.
        let status = unsafe { call(cmd::GET_SCRIPT_TASK_STATUS, args, 1) }.i32();
        Ok((0..=2).contains(&status))
    }

    /// How much of each kind of damage reaches them (`None`: nothing set, all of it).
    fn damage(&self) -> Result<Option<[f32; pd::DAMAGE_KINDS]>> {
        let c = game_fn!(ad::PED_DAMAGE_COMPONENT, fn(u32) -> usize)(self.0.id()?);
        if c == 0 {
            return Ok(None);
        }
        // SAFETY: the ped's component and its block, present or null.
        unsafe {
            let block = rd::<usize>(c + pd::MULTIPLIERS);
            Ok((block != 0).then(|| std::array::from_fn(|k| rd(block + pd::MULTIPLIERS_FIRST + pd::MULTIPLIERS_STRIDE * k))))
        }
    }

    fn set_damage(&self, to: &[f32; pd::DAMAGE_KINDS]) -> Result<()> {
        let e = self.0.live()?;
        for (k, &v) in to.iter().enumerate() {
            game_fn!(ad::PED_SET_DAMAGE_MULTIPLIER, fn(usize, i32, f32))(e, k as i32, v);
        }
        Ok(())
    }

    /// The kinds of damage they are proof against, a bit each.
    fn proofs(&self) -> Result<u32> {
        let c = game_fn!(ad::DAMAGE_PROOF_COMPONENT, fn(u32) -> usize)(self.0.id()?);
        // SAFETY: the entity's component, when it has one.
        Ok(if plausible(c) { unsafe { rd::<u32>(c + pd::PROOF_FLAGS) & PROOFS } } else { 0 })
    }

    fn set_proofs(&self, flags: u32, on: bool) -> Result<()> {
        let e = self.0.live()?;
        for flag in (0..=6).filter(|f| flags & 1 << f != 0) {
            game_fn!(ad::ENTITY_SET_DAMAGE_PROOF_FLAG, fn(usize, u32, u8))(e, flag, u8::from(on));
        }
        Ok(())
    }

    fn wanted(&self) -> Result<usize> {
        match game_fn!(ad::WANTED_COMPONENT, fn(u32) -> usize)(self.0.id()?) {
            0 => Err(Error("the player has no wanted level")),
            c => Ok(c),
        }
    }

    /// Whether the police take no notice of them.
    fn ignored(&self) -> Result<bool> {
        let flags = self.wanted()? + pd::WANTED_FLAGS;
        // SAFETY: the player's component.
        Ok(unsafe { rd::<u32>(flags) } & pd::WANTED_IGNORE_CRIMES != 0)
    }

    fn set_ignored(&self, on: bool) -> Result<()> {
        let flags = self.wanted()? + pd::WANTED_FLAGS;
        // SAFETY: the player's component.
        unsafe {
            let f = rd::<u32>(flags);
            wr(flags, if on { f | pd::WANTED_IGNORE_CRIMES } else { f & !pd::WANTED_IGNORE_CRIMES });
        }
        Ok(())
    }
}

/// The player as they were before [`Game::protect_player`].
#[derive(Clone, Copy, Debug)]
struct Protected {
    player: (usize, u32),
    damage: [f32; pd::DAMAGE_KINDS],
    proofs: u32,
    ignored: bool,
    max_wanted: i32,
}

/// The player on their way to a fixed landing: held high above it until its ground has loaded.
#[derive(Clone, Copy, Debug)]
struct Landing {
    player: Entity,
    to: Vec3,
    heading: f32,
    high: f32,
    since: u64,
    /// When the ground under it was first found.
    ground: Option<u64>,
}

/// The longest wait for the ground ...
const LANDING_MOST_MS: u64 = 15_000;
/// ... and, once it is there, for the ground around it: [`AROUND`] of the points [`RINGS_M`] out in
/// eight directions.
const AROUND_MOST_MS: u64 = 4_000;
const AROUND: usize = 20;
const RINGS_M: [f32; 3] = [8.0, 16.0, 30.0];

const FOCUS_SIZE: usize = 0x30;

/// What the world streams around, as the game keeps it.
fn focus_state() -> [u8; FOCUS_SIZE] {
    // SAFETY: the game's focus, plain data.
    unsafe { rd(at(ad::FOCUS_STATE)) }
}

/// Where the world streams around instead of the player, and what was there before.
#[derive(Clone, Copy, Debug)]
struct Focus {
    until: u64,
    ours: [u8; FOCUS_SIZE],
    before: [u8; FOCUS_SIZE],
}

impl Focus {
    /// Gives it back, unless the game has changed it since.
    fn give_back(self) {
        if focus_state() == self.ours {
            // SAFETY: the game's focus, plain data it reads each frame.
            unsafe { wr(at(ad::FOCUS_STATE), self.before) };
        }
    }
}

/// How often what is held is looked at again.
const HOLD_EVERY_MS: u64 = 1_000;

/// What the benchmark holds in the game from step to step.
#[derive(Default)]
struct Holds {
    landing: Option<Landing>,
    focus: Option<Focus>,
    protected: Option<Protected>,
    clock_stopped: bool,
    weather: Option<u32>,
    checked: u64,
}

/// The game, at one step of the benchmark's.
pub struct Game {
    started: Instant,
    now: u64,
    holds: RefCell<Holds>,
}

/// What a line probe hits: kinds of the game's collision.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Hits(u32);

impl Hits {
    /// The ground, buildings, static scenery.
    pub const MAP: Hits = Hits(1);
    pub const VEHICLES: Hits = Hits(2);
    pub const EVERYTHING: Hits = Hits(u32::MAX);
}

/// Where a line probe hit, and the person or vehicle it hit.
#[derive(Clone, Copy, Debug)]
pub struct Hit {
    pub position: Vec3,
    pub entity: Option<Entity>,
}

/// The game's date: the day, the month (1-12) and the year.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Date {
    pub day: u32,
    pub month: u32,
    pub year: u32,
}

/// A command without arguments.
pub(crate) fn ask(rva: u32, slots: u32) -> Answer {
    // SAFETY: a command that takes none.
    unsafe { call(rva, Args::new(), slots) }
}

impl Game {
    pub(crate) fn new() -> Game {
        Game { started: Instant::now(), now: 0, holds: RefCell::default() }
    }

    /// A new step: the time, then what is held (the landing, the focus, the player, the clock and the
    /// weather) seen to.
    pub(crate) fn step(&mut self) {
        self.now = self.started.elapsed().as_millis() as u64;
        let now = self.now;
        self.finish_landing();
        let mut h = self.holds.borrow_mut();
        if let Some(f) = h.focus.take_if(|f| now >= f.until) {
            f.give_back();
        }
        if now.saturating_sub(h.checked) < HOLD_EVERY_MS {
            return;
        }
        h.checked = now;
        if h.clock_stopped && !self.clock_stopped() {
            write_clock_stopped(true);
        }
        if let Some(w) = h.weather {
            // SAFETY: a global of the game's.
            let held = unsafe { rd::<i32>(at(ad::WEATHER_PERSIST)) };
            // (By index: the game may hold a type that stands in for the one asked for.)
            if weather_index(w).is_some_and(|i| i as i32 != held) {
                let _ = put_weather(w);
            }
        }
        if let Some(p) = h.protected.as_mut() {
            let _ = self.keep_protected(p);
        }
    }

    /// Milliseconds since the benchmark was placed in the game.
    pub fn now_ms(&self) -> u64 {
        self.now
    }

    /// Microseconds since then, read now.
    pub fn now_us(&self) -> u64 {
        self.started.elapsed().as_micros() as u64
    }

    /// The game's own clock of play, ms (what its cameras' glides run by).
    pub fn game_timer(&self) -> u32 {
        ask(cmd::GET_GAME_TIMER, 1).u32()
    }

    pub fn player(&self) -> Result<Player> {
        Entity::at(Kind::Ped, player_ped()).map(Player).ok_or(Error("the player is not in the game yet"))
    }

    /// Everyone, or every vehicle there is.
    pub fn all(&self, kind: Kind) -> Vec<Entity> {
        let Some(pool) = Pool::of(kind) else { return Vec::new() };
        (0..pool.capacity)
            .filter_map(|i| pool.live(i).map(|g| Entity { ptr: pool.storage + pool.stride * i, slot: i as u32 | g, kind }))
            .collect()
    }

    /// Asks the game to remove the passers-by and the traffic there are, but the player's vehicle: 30
    /// vehicles and 10 people at most a call (a person's removal does some of its work at once).
    pub fn clear_everyone(&self) {
        let mine = self.player().ok().and_then(|p| p.vehicle().ok().flatten());
        self.all(Kind::Vehicle).iter().filter(|v| Some(**v) != mine && v.is_ambient() && v.delete()).take(30).for_each(drop);
        self.all(Kind::Ped).iter().filter(|p| p.delete()).take(10).for_each(drop);
    }

    /// What a straight line first hits of `hits` (`None`: nothing, or the collision there is not
    /// loaded).
    pub fn raycast(&self, from: Vec3, to: Vec3, hits: Hits) -> Result<Option<Hit>> {
        if !from.is_finite() || !to.is_finite() {
            return Err(Error("a probe's ends are numbers"));
        }
        let args = Args::new().vec3(from).vec3(to).u32(hits.0).handle([0; 2]).u32(0);
        // SAFETY: (vector, vector, i32, handle, i32) -> i32.
        let test = unsafe { call(cmd::START_SHAPE_TEST_LOS_PROBE_SYNC, args, 1) }.i32();
        if test == 0 {
            return Err(Error("the game has no free probe"));
        }
        let (mut hit, mut end, mut normal, mut entity) = (0u32, V4::ZERO, V4::ZERO, [0u64; 2]);
        let args = Args::new().i32(test).out(&mut hit).out(&mut end).out(&mut normal).out(&mut entity).bool(false);
        // SAFETY: (i32, bool*, vector*, vector*, handle*, bool) -> i32, the vectors 16-aligned.
        match unsafe { call(cmd::GET_SHAPE_TEST_RESULT, args, 1) }.i32() {
            2 => Ok((hit != 0).then(|| Hit { position: end.vec3(), entity: Entity::from_handle(entity) })),
            _ => Err(Error("the probe gave no result")),
        }
    }

    /// The top of the world at a point, roofs included, from the game's height map.
    pub fn map_height(&self, x: f32, y: f32) -> Option<f32> {
        let h = game_fn!(ad::HEIGHTMAP_HEIGHT, fn(f32, f32) -> f32)(x, y);
        (h != 0.0 && h.is_finite()).then_some(h)
    }

    /// Makes the world stream around `to` (a place and its speed, m/s) for `ms`, or around what it did before.
    pub fn set_focus(&self, to: Option<(Vec3, Vec3)>, ms: u64) {
        let mut h = self.holds.borrow_mut();
        let last = h.focus.take();
        let Some((to, speed)) = to else {
            if let Some(f) = last {
                f.give_back();
            }
            return;
        };
        let before = last.map_or_else(focus_state, |f| f.before);
        game_fn!(ad::FOCUS_SET_POS, fn(*const V4, *const V4))(&V4::new(to), &V4::new(speed));
        h.focus = Some(Focus { until: self.now + ms, ours: focus_state(), before });
    }

    // -- the fixed landing ------------------------------------------------------------------------

    /// Sends the player (on foot) to exactly `to` (the ped's root, about 1 m over the ground), facing
    /// `heading`: held high above it until its ground has loaded, so they never fall through.
    pub fn land(&self, to: Vec3, heading: f32) -> Result<()> {
        let me = self.player()?;
        if me.vehicle()?.is_some() {
            return Err(Error("the player sits in a vehicle"));
        }
        let high = self.map_height(to.x, to.y).map_or(1000.0, |h| h + 10.0);
        me.0.set_position(Vec3::new(to.x, to.y, high))?;
        self.holds.borrow_mut().landing = Some(Landing { player: me.0, to, heading, high, since: self.now, ground: None });
        Ok(())
    }

    /// Whether the player is still on the way there.
    pub fn landing(&self) -> bool {
        self.holds.borrow().landing.is_some()
    }

    fn finish_landing(&self) {
        let Some(mut l) = self.holds.borrow_mut().landing.take() else { return };
        if l.player.live().is_err() {
            return;
        }
        let hold = Vec3::new(l.to.x, l.to.y, l.high);
        game_fn!(ad::COLLISION_REQUEST_AT, fn(*const V4))(&V4::new(hold));
        match ground_below(hold + Vec3::UP * 50.0) {
            Some(z) => {
                let first = *l.ground.get_or_insert(self.now);
                let around = (0..8)
                    .flat_map(|d| RINGS_M.map(|r| (d as f32 * std::f32::consts::FRAC_PI_4, r)))
                    .filter(|&(a, r)| {
                        let (x, y) = (l.to.x + a.cos() * r, l.to.y + a.sin() * r);
                        let from = self.map_height(x, y).map_or(l.high, |h| h + 10.0).max(l.high) + 50.0;
                        ground_below(Vec3::new(x, y, from)).is_some()
                    })
                    .count();
                if around < AROUND && self.now.saturating_sub(first) < AROUND_MOST_MS {
                    let _ = l.player.set_position(hold);
                    self.holds.borrow_mut().landing = Some(l);
                    return;
                }
                let _ = l.player.set_position(l.to);
                let _ = l.player.set_heading(l.heading);
                crate::say!(
                    "bench: landed at ({:.1}, {:.1}, {:.1}) heading {:.2}, {:+.1} m off standing on the ground found under it ({around} of 24 points around it found)",
                    l.to.x,
                    l.to.y,
                    l.to.z,
                    l.heading,
                    l.to.z - 1.0 - z
                );
            }
            None if self.now.saturating_sub(l.since) > LANDING_MOST_MS => {
                crate::say!("bench: note the ground did not load in time: the player stays at height {:.1}", l.high);
            }
            None => {
                // (Falling, they would drop through ground not loaded yet.)
                let _ = l.player.set_position(hold);
                self.holds.borrow_mut().landing = Some(l);
            }
        }
    }

    // -- the player kept out of harm ------------------------------------------------------------------

    /// Nothing hurts the player and nobody wants them, until [`Game::release_player`].
    pub fn protect_player(&self) -> Result<()> {
        if self.holds.borrow().protected.is_some() {
            return Ok(());
        }
        let me = self.player()?;
        let e = me.0.live()?;
        // SAFETY: a global of the game's.
        let max_wanted = unsafe { rd::<i32>(at(ad::WANTED_MAX_LEVEL)) }.clamp(0, 6);
        let before = Protected {
            player: me.0.key(),
            damage: me.damage()?.unwrap_or(FULL_DAMAGE),
            proofs: me.proofs()?,
            ignored: me.ignored().unwrap_or(false),
            max_wanted,
        };
        self.holds.borrow_mut().protected = Some(before);
        me.set_damage(&NO_DAMAGE)?;
        me.set_proofs(PROOFS, true)?;
        // (The clear alone leaves the police's search and their tasks.)
        game_fn!(ad::WANTED_CLEAR_FOR_PLAYER, fn(usize))(e);
        game_fn!(ad::WANTED_SET_LEVEL, fn(usize, i32, u8, u8, u8))(e, 0, 1, 1, 1);
        game_fn!(ad::WANTED_SET_MAX_LEVEL, fn(i32))(0);
        let _ = me.set_ignored(true);
        Ok(())
    }

    /// Again what the game has undone since (on a new ped of the player's: all of it).
    fn keep_protected(&self, p: &mut Protected) -> Result<()> {
        let me = self.player()?;
        if me.0.key() != p.player {
            p.player = me.0.key();
            p.damage = me.damage()?.unwrap_or(FULL_DAMAGE);
            p.proofs = me.proofs()?;
            p.ignored = me.ignored().unwrap_or(false);
            let _ = me.set_ignored(true);
        }
        if me.damage()? != Some(NO_DAMAGE) {
            me.set_damage(&NO_DAMAGE)?;
        }
        if me.proofs()? != PROOFS {
            me.set_proofs(PROOFS, true)?;
        }
        Ok(())
    }

    /// The player as they were before.
    pub fn release_player(&self) {
        let Some(p) = self.holds.borrow_mut().protected.take() else { return };
        game_fn!(ad::WANTED_SET_MAX_LEVEL, fn(i32))(p.max_wanted);
        let Ok(me) = self.player() else { return };
        if me.0.key() != p.player {
            return;
        }
        let _ = me.set_damage(&p.damage);
        let _ = me.set_proofs(PROOFS & !p.proofs, false);
        let _ = me.set_ignored(p.ignored);
    }

    // -- the clock, the date, the weather, the traffic --------------------------------------------------

    /// The game's hour and minute.
    pub fn clock(&self) -> (u32, u32) {
        let c = at(ad::GAME_CLOCK);
        // SAFETY: the game's clock.
        unsafe { (rd(c + 0x10), rd(c + 0x14)) }
    }

    pub fn set_clock(&self, hour: u32, minute: u32) {
        game_fn!(ad::CLOCK_SET_TIME, fn(i32, i32, i32))(hour as i32, minute as i32, 0);
    }

    pub fn clock_stopped(&self) -> bool {
        // SAFETY: the clock's own switch.
        unsafe { rd::<u8>(at(ad::CLOCK_PAUSED)) & 1 != 0 }
    }

    /// Stops the clock and holds it so, or lets it run.
    pub fn stop_clock(&self, stop: bool) {
        write_clock_stopped(stop);
        self.holds.borrow_mut().clock_stopped = stop;
    }

    /// The clock as it was before: stopped or running, and no longer held.
    pub fn leave_clock(&self, stopped: bool) {
        write_clock_stopped(stopped);
        self.holds.borrow_mut().clock_stopped = false;
    }

    pub fn date(&self) -> Date {
        Date {
            day: ask(cmd::GET_CLOCK_DAY_OF_MONTH, 1).u32(),
            month: ask(cmd::GET_CLOCK_MONTH, 1).u32() + 1,
            year: ask(cmd::GET_CLOCK_YEAR, 1).u32(),
        }
    }

    pub fn set_date(&self, d: Date) {
        let args = Args::new().u32(d.day).u32(d.month.saturating_sub(1)).u32(d.year);
        // SAFETY: (i32 day, i32 month from 0, i32 year).
        unsafe { call(cmd::SET_CLOCK_DATE, args, 0) };
    }

    /// Changes the weather to `hash` now and holds it.
    pub fn set_weather(&self, hash: u32) -> Result<()> {
        put_weather(hash)?;
        self.holds.borrow_mut().weather = Some(hash);
        Ok(())
    }

    /// Lets the weather change by itself again.
    pub fn free_weather(&self) {
        self.holds.borrow_mut().weather = None;
        game_fn!(ad::WEATHER_CLEAR_PERSIST, fn())();
    }

    /// The game at its normal speed (a slow motion left on would stretch the flight).
    pub fn normal_speed(&self) {
        // SAFETY: the game's own "its time is taken" flag.
        if unsafe { rd::<u8>(at(ad::TIME_WARP_BLOCKED)) } == 0 {
            game_fn!(ad::TIME_SCALE_SET, fn(f32))(1.0);
        }
    }

    /// Caps the moving traffic (0 none, 1 the game's own), or gives the game its own back.
    pub fn set_traffic(&self, density: Option<f32>) {
        set_density(density, cmd::SET_RANDOM_VEHICLE_DENSITY, cmd::RESET_RANDOM_VEHICLE_DENSITY);
    }

    /// The same for parked vehicles.
    pub fn set_parked(&self, density: Option<f32>) {
        set_density(density, cmd::SET_PARKED_VEHICLE_DENSITY, cmd::RESET_PARKED_VEHICLE_DENSITY);
    }
}

fn set_density(density: Option<f32>, set: u32, reset: u32) {
    match density {
        Some(d) => {
            // SAFETY: (f32).
            unsafe { call(set, Args::new().f32(d), 0) };
        }
        None => {
            ask(reset, 0);
        }
    }
}

fn write_clock_stopped(stopped: bool) {
    // SAFETY: the clock's own switch, which the game reads each frame.
    unsafe { wr(at(ad::CLOCK_PAUSED), u8::from(stopped)) };
}

/// The first ground straight below a point, if its collision is loaded.
fn ground_below(from: Vec3) -> Option<f32> {
    let (mut z, mut normal) = (0.0f32, V4::ZERO);
    let found = game_fn!(ad::GROUND_Z, fn(*const V4, *mut f32, *mut V4) -> u8)(&V4::new(from), &mut z, &mut normal);
    (found != 0 && z.is_finite()).then_some(z)
}

/// The game's number of weather `hash`: by its own lookup, else the place in its list of types.
fn weather_index(hash: u32) -> Option<u32> {
    // SAFETY: the game's list of types, 56 bytes each, the hash first.
    let types: Vec<u32> = unsafe {
        let list = rd::<usize>(at(ad::WEATHER_TYPES));
        let count = if list == 0 { 0 } else { rd::<u32>(at(ad::WEATHER_COUNT)).min(512) };
        (0..count as usize).map(|i| rd(list + 56 * i)).collect()
    };
    let index = game_fn!(ad::WEATHER_INDEX, fn(u32) -> i32)(hash);
    u32::try_from(index)
        .ok()
        .filter(|&i| (i as usize) < types.len())
        .or_else(|| types.iter().position(|&t| t == hash).map(|i| i as u32))
}

fn put_weather(hash: u32) -> Result<()> {
    let index = weather_index(hash).ok_or(Error("the game has no such weather"))?;
    game_fn!(ad::WEATHER_RESET_FORCED, fn(u8))(1);
    game_fn!(ad::WEATHER_SET_NOW_PERSIST, fn(u32, u8))(index, 0);
    Ok(())
}

/// A weather by name (case ignored) or hash (`0x...`).
pub fn parse_weather(text: &str) -> Option<u32> {
    let t = text.trim();
    if let Some(hex) = t.strip_prefix("0x").or_else(|| t.strip_prefix("0X")) {
        return u32::from_str_radix(hex, 16).ok();
    }
    const NAMES: [(&str, u32); 15] = [
        ("sunny", 0x614A_1F91),
        ("clear", 0x36A8_3D84),
        ("misty", 0x5974_E8E5),
        ("fog", 0xD61B_DE01),
        ("clouds", 0x30FD_AF5C),
        ("overcast", 0xBB89_8D2D),
        ("dark_overcast", 0x19D4_F1D9),
        ("drizzle", 0x995C_7F44),
        ("shower", 0xE726_79D5),
        ("rain", 0x54A6_9840),
        ("thunder", 0xB677_829F),
        ("thunderstorm", 0x7C1C_4A13),
        ("hurricane", 0x320D_0951),
        ("hail", 0x75A9_E268),
        ("sandstorm", 0xB17F_6111),
    ];
    NAMES.iter().find(|(n, _)| n.eq_ignore_ascii_case(t)).map(|&(_, h)| h)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A pool as the game lays it out: three slots, the middle one live.
    #[test]
    fn a_pools_live_objects_are_found_and_told_apart_from_later_ones() {
        let storage = [0u64; 3 * 4];
        let flags = [0u32, 0x8000_0000 | 0x0002_0000 | 5, 0];
        let pool = Pool {
            storage: storage.as_ptr() as usize,
            stride: 32,
            capacity: 3,
            flags: flags.as_ptr() as usize,
            live_mask: 0x8000_0000,
        };
        assert_eq!(pool.live(0), None);
        assert_eq!(pool.live(1), Some(0x0002_0000));
        let second = pool.storage + 32;
        assert_eq!(pool.slot_of(second), Some(0x0002_0001));
        assert_eq!(pool.slot_of(second + 8), None);
        assert_eq!(pool.slot_of(pool.storage), None);
        assert_eq!(pool.slot_of(pool.storage + 96), None);
        assert_eq!(pool.slot_of(8), None);
    }

    #[test]
    fn weathers_have_names_or_hashes() {
        assert_eq!(parse_weather(" Clear "), Some(0x36A8_3D84));
        assert_eq!(parse_weather("0x54A69840"), Some(0x54A6_9840));
        assert_eq!(parse_weather("nonsense"), None);
    }
}
