//! C3TU: the faults of the title's scripts (1.0.2.1) that Rockstar's later updates name and that the scripts
//! themselves show, each with its change. `docs/topics/title-update.md`; how a change is made: [`crate::scriptfix`].
//!
//! The changes are ours, derived from the title's own code; Rockstar's are not known to us. Each counts what it does
//! ([`COUNTERS`]): one whose counter stays 0 has not acted.

use std::sync::atomic::{
    AtomicBool, AtomicU32, AtomicU64, AtomicUsize, Ordering::Acquire, Ordering::Relaxed, Ordering::Release,
};
use std::sync::{Mutex, MutexGuard, PoisonError};

use crate::scriptfix::{
    Call, Fix,
    Ins::{self, Op, Ours, Title, To, Word},
    Native, Site, op,
};

/// What the title's clock (`FUN_1415120b0`) stops for: a script's pause, and the rest of its conditions.
const SCRIPT_PAUSE: usize = 0x92e_0031;
const OTHER_STOPS: [(&str, usize); 4] =
    [("148004560", 0x800_4560), ("14abbe2e1", 0xabb_e2e1), ("147f028dc", 0x7f0_28dc), ("147f028ea", 0x7f0_28ea)];

/// The title's natives that ours call, by their handlers: fades the screen out (8 slots in) and in (a fade's name, its
/// milliseconds, 21), says whether it is in, whether a tag is set; switches an activity (its 16 bytes, on); stops the
/// clock (whether, 0).
const FADE_OUT: usize = 0x3cd_38f0;
const FADE_IN: usize = 0x3cd_6350;
const FADED_IN: usize = 0x3cd_48c0;
const TAG_SET: usize = 0x3cc_f7c0;
const SET_ACTIVITY: usize = 0x4a9_18b0;
const PAUSE_CLOCK: usize = 0x3cd_53c0;
/// Of conversations, by their names' hashes: whether a script has paused one, resumes it, whether it is there, whether one
/// of this script's plays (1); a ped's (2 slots) with a name. The player's ped (2 slots out); the game's time in ms.
const PAUSED: usize = 0x4bf_6970;
const RESUME: usize = 0x4bf_a870;
const EXISTS: usize = 0x4bf_6850;
const ANY_PLAYS: usize = 0x4bf_5520;
const HAS_CONVERSATION: usize = 0x4bc_be30;
const PLAYER: usize = 0x450_4480;
const GAME_TIMER: usize = 0x3e8_5810;
/// The native at `e2da123d34acc3ba` `185C6`, which the script's stop always reaches.
const PANIC_STOP: usize = 0x446_a360;
/// C3EHOOK: whether stunt jumps may start (1 in), whether trains run (1 in), a control's value (2 in, 1 out). What the first two
/// write: a byte of the object behind a pointer, 0 while they may not; a byte of the image, 1 while they do not run.
const LET_STUNT_JUMPS: usize = 0x3e8_2920;
const LET_TRAINS: usize = 0x4a9_0f80;
const CONTROL_VALUE: usize = 0x4bc_aa40;
const STUNT_JUMPS: (usize, usize) = (0x98f_84c0, 0x760);
const TRAINS_OFF: usize = 0x8fe_c900;
/// `FUN_144f61e80(&handle)`: the running script thread's handle, 0 for none.
const THREAD_FN: usize = 0x4f6_1e80;

static BASE: AtomicUsize = AtomicUsize::new(0);

/// What the fixes have done, in the order of the numbers below.
const COUNTERS: [&str; 25] = [
    "hub_clock", "hub_fade", "store_fade", "pool", "cartel_van", "phone_lock", "precinct_shops", "keys_shops",
    "antique_stalls", "pawn_shop", "gator_store", "gator_store_2", "panic_clerk", "quit_clerk",
    "party_bars", "tutorial_shop", "recruit_bar", "motel_store", "cookout_store", "high_cashier", "power_play",
    "stunt_jumps", "trains", "partner", "twin_stick",
];
const HUB_CLOCK: usize = 0;
const HUB_FADE: usize = 1;
const STORE_FADE: usize = 2;
const POOL: usize = 3;
const CARTEL_VAN: usize = 4;
const PHONE_LOCK: usize = 5;
const PRECINCT_SHOPS: usize = 6;
const KEYS_SHOPS: usize = 7;
const ANTIQUE_STALLS: usize = 8;
const PAWN_SHOP: usize = 9;
const GATOR_STORE: usize = 10;
const GATOR_STORE_2: usize = 11;
const PANIC_CLERK: usize = 12;
const QUIT_CLERK: usize = 13;
const PARTY_BARS: usize = 14;
const TUTORIAL_SHOP: usize = 15;
const RECRUIT_BAR: usize = 16;
const MOTEL_STORE: usize = 17;
const COOKOUT_STORE: usize = 18;
const HIGH_CASHIER: usize = 19;
const POWER_PLAY: usize = 20;
const STUNT_JUMPS_BACK: usize = 21;
const TRAINS_BACK: usize = 22;
const PARTNER_LATE: usize = 23;
const TWIN_STICK: usize = 24;

static DONE: [AtomicU32; COUNTERS.len()] = [const { AtomicU32::new(0) }; COUNTERS.len()];

fn done(counter: usize) {
    DONE[counter].fetch_add(1, Relaxed);
}

/// A field of a script's object: `at` as the interpreter adds it, header included.
///
/// # Safety
/// `object` is a live object of a class with a `T` there.
unsafe fn field<T: Copy>(object: usize, at: usize) -> T {
    // SAFETY: by contract.
    unsafe { ((object + at) as *const T).read_unaligned() }
}

/// Calls the title's native handler at `rva`.
///
/// # Safety
/// `rva` is that of a native's handler, `call` has the arguments and the room for results it expects, and the thread is
/// the script's.
unsafe fn title(rva: usize, call: *mut Call) {
    // SAFETY: by contract.
    let native: Native = unsafe { std::mem::transmute(BASE.load(Acquire) + rva) };
    native(call);
}

/// The same with arguments of ours and up to one result.
///
/// # Safety
/// As [`title`].
unsafe fn title_with<const N: usize>(rva: usize, mut args: [u64; N], results: u32) -> u64 {
    let mut result = 0;
    let mut call = Call { args: args.as_mut_ptr(), results: &mut result, argc: N as u32, retc: results };
    // SAFETY: by contract.
    unsafe { title(rva, &mut call) };
    result
}

/// Counts, for a change that needs no code of ours.
extern "system" fn mark<const COUNTER: usize>(_: *mut Call) {
    done(COUNTER);
}

/// The title's native, counted.
extern "system" fn counted<const RVA: usize, const COUNTER: usize>(call: *mut Call) {
    // SAFETY: the script's own call of that native, whose place this took.
    unsafe { title(RVA, call) };
    done(COUNTER);
}

/// A 0 for the script, counted: the state of a store that nothing holds, in the call that takes a claim back.
extern "system" fn nothing<const COUNTER: usize>(call: *mut Call) {
    // SAFETY: the interpreter's call: room for one result.
    unsafe { *(*call).results = 0 };
    done(COUNTER);
}

/// Half a day in minutes of the game, the time one other program of the title (`94454f7093653ce9`) closes stores for.
extern "system" fn half_a_day<const COUNTER: usize>(call: *mut Call) {
    // SAFETY: the interpreter's call: room for one result.
    unsafe { *(*call).results = 720 };
    done(COUNTER);
}

/// Whether a hub's partner scene (class `T6E5366B6`) still has what it stopped the clock for, as `storyhubs` `5EFA5`
/// itself asks before it stops it: the scene stands (state 4) and the partner has something that keeps them there.
///
/// # Safety
/// `scene` is that object, on its script's thread.
unsafe fn hub_wants_the_clock_stopped(scene: usize) -> bool {
    // SAFETY: the fields that `5EFA5` reads, of the classes it reads them of; a null is looked for where it looks.
    unsafe {
        let owner: usize = field(scene, 0x28);
        if field::<u32>(scene, 0xC) != 4 || owner == 0 {
            return false;
        }
        let hub: usize = field(owner, 0x18);
        if hub == 0 {
            return false;
        }
        let partner: usize = field(hub, 0xB0);
        if partner == 0 {
            return false;
        }
        let scene: usize = field(partner, 0xC0);
        field::<u32>(partner, 0x114) != 0 || (scene != 0 && field::<u32>(scene, 0xB4) != 0)
    }
}

/// Whether the hub of that scene holds the clock itself, for an activity in it (`10277A`: bit 22 of its flags). The
/// title's pause is one for all: giving it back for the scene would start the clock under the activity.
///
/// # Safety
/// As [`hub_wants_the_clock_stopped`].
unsafe fn hub_holds_the_clock_itself(scene: usize) -> bool {
    // SAFETY: by contract.
    unsafe {
        let owner: usize = field(scene, 0x28);
        let hub: usize = if owner == 0 { 0 } else { field(owner, 0x18) };
        hub != 0 && field::<u32>(hub, 0x7E8) & (1 << 22) != 0
    }
}

/// In place of `scene.f21 || scene.f20` at the head of `storyhubs` `5EFA5(scene, ..)`: gives the clock back first if the
/// scene stopped it (`f21`) and what it was stopped for is gone.
extern "system" fn hub_clock(call: *mut Call) {
    // SAFETY: the interpreter's call: one argument, the scene, and room for one result.
    unsafe {
        let call = &*call;
        let scene = *call.args as usize;
        let mut done = false;
        if scene != 0 {
            if field::<u8>(scene, 0x21) != 0 && !hub_wants_the_clock_stopped(scene) {
                if !hub_holds_the_clock_itself(scene) {
                    title_with(PAUSE_CLOCK, [0, 0], 0);
                    self::done(HUB_CLOCK);
                }
                ((scene + 0x21) as *mut u8).write(0);
            }
            done = field::<u8>(scene, 0x21) != 0 || field::<u8>(scene, 0x20) != 0;
        }
        *call.results = u64::from(done);
    }
}

/// The hubs, by their script threads, that have the screen faded out. Several at once: each polls while the tag is set,
/// and one that is not the partner's fades in again and clears the tag while the partner's still waits.
static FADED_BY: Mutex<Vec<u32>> = Mutex::new(Vec::new());
/// More than the title has hubs (20): threads that ended with a fade out are not taken off the list.
const FADED_MOST: usize = 64;
/// The hubs' fade, by its name in their code.
const HUBS_FADE: u64 = 0xE925_8C93;

fn faded_by() -> MutexGuard<'static, Vec<u32>> {
    FADED_BY.lock().unwrap_or_else(PoisonError::into_inner)
}

fn faded_out(by: &mut Vec<u32>, thread: u32) {
    if thread != 0 && !by.contains(&thread) {
        if by.len() == FADED_MOST {
            by.remove(0);
        }
        by.push(thread);
    }
}

/// Takes `thread` off the list: whether its fade was out.
fn faded_in(by: &mut Vec<u32>, thread: u32) -> bool {
    let at = by.iter().position(|t| *t == thread);
    at.map(|i| by.remove(i)).is_some()
}

fn thread() -> u32 {
    let mut handle = 0u32;
    // SAFETY: the title's function of this shape; it reads the running script's thread, and none is 0.
    unsafe {
        let running: extern "system" fn(*mut u32) = std::mem::transmute(BASE.load(Acquire) + THREAD_FN);
        running(&mut handle);
    }
    handle
}

/// A hub's fade out: the title's, and whose it is.
extern "system" fn hub_fades_out(call: *mut Call) {
    // SAFETY: the script's own call of that native.
    unsafe { title(FADE_OUT, call) };
    let hub = thread();
    faded_out(&mut faded_by(), hub);
}

/// A hub's fade in: the title's, and nothing is owed any more if the fade was this hub's.
extern "system" fn hub_fades_in(call: *mut Call) {
    // SAFETY: the script's own call of that native.
    unsafe { title(FADE_IN, call) };
    let hub = thread();
    faded_in(&mut faded_by(), hub);
}

/// A hub's question for the tag of its fade: the title's answer. Without the tag the hub makes none of its fades in, so
/// one that is still out then would stay out: it is ended here. The title keeps a fade out for each thread and name until
/// that thread ends it, and the screen comes back with the last one: ours cannot end another's.
extern "system" fn hub_asks_for_its_tag(call: *mut Call) {
    // SAFETY: the script's own call of that native, with room for its one result; the others as the hub calls them.
    unsafe {
        title(TAG_SET, call);
        let hub = thread();
        if *(*call).results == 0 && faded_in(&mut faded_by(), hub) {
            let black = title_with(FADED_IN, [], 1) == 0;
            title_with(FADE_IN, [HUBS_FADE, 500, 21], 0);
            if black {
                done(HUB_FADE);
            }
        }
    }
}

/// Whether a clothing store's session (`shared`, class of `99DD8B`) ends with the screen faded out by it: leaving (bit 5
/// of its flags), while the caller has seen that the leaving scene never reached its end (bit 0).
extern "system" fn store_left_black(call: *mut Call) {
    // SAFETY: the interpreter's call: the session's object, whose flags the script has just read, and one result.
    unsafe {
        let black = field::<u32>(*(*call).args as usize, 0x844) & (1 << 5) != 0;
        *(*call).results = u64::from(black);
        if black {
            done(STORE_FADE);
        }
    }
}

/// The scene at Skeeter's bar switches its pool game off; ours leaves it on, and puts it on again in a save in which an
/// earlier visit left it off.
extern "system" fn pool_stays(call: *mut Call) {
    // SAFETY: the script's own call of that native: the activity's 16 bytes and the switch.
    unsafe {
        let args = (*call).args;
        title_with(SET_ACTIVITY, [*args, *args.add(1), 1], 0);
    }
    done(POOL);
}

/// C3EHOOK: a mission that keeps stunt jumps from starting while the player sits in its car lets them again at its end; counted
/// where they were off.
extern "system" fn stunt_jumps_back(_: *mut Call) {
    // SAFETY: the title's own pointer, null until its object is made, and that object's byte; the native's one argument.
    unsafe {
        let jumps = ((BASE.load(Acquire) + STUNT_JUMPS.0) as *const usize).read_volatile();
        if jumps != 0 && field::<u8>(jumps, STUNT_JUMPS.1) == 0 {
            done(STUNT_JUMPS_BACK);
        }
        title_with(LET_STUNT_JUMPS, [1], 0);
    }
}

/// C3EHOOK: the end of a mission lets the trains run again; counted where they did not.
extern "system" fn trains_back(_: *mut Call) {
    // SAFETY: a byte of the title's image; the native's one argument.
    unsafe {
        if ((BASE.load(Acquire) + TRAINS_OFF) as *const u8).read_volatile() != 0 {
            done(TRAINS_BACK);
        }
        title_with(LET_TRAINS, [1], 0);
    }
}

/// C3EHOOK: a called partner's ride has not loaded after 40 tries (`gamemodes.story000` `3E8BD`): bit 9 says so, as the title's,
/// and the state goes on to 3, as one of the two callers has it do for that bit (`36C41D`). The other asked again for ever.
extern "system" fn partner_late(call: *mut Call) {
    // SAFETY: the interpreter's call: the partner's object, one result; the fields that the function and its callers write.
    unsafe {
        let partner = *(*call).args as usize;
        *((partner + 0x68) as *mut u32) |= 1 << 9;
        *((partner + 0x64) as *mut u32) = 3;
        *(*call).results = 0;
    }
    done(PARTNER_LATE);
}

/// C3EHOOK: the stick's other axis, read in every frame of the game: counted once.
extern "system" fn second_axis(call: *mut Call) {
    // SAFETY: the script's own call of that native, whose place this took.
    unsafe { title(CONTROL_VALUE, call) };
    DONE[TWIN_STICK].store(1, Relaxed);
}

/// Whether the van of Hidden Charges still has bags, asked where no tower is done and no bag held; the count can fall
/// below none, which the script takes for some.
extern "system" fn van_has_bags(call: *mut Call) {
    // SAFETY: the interpreter's call: one argument, one result.
    unsafe {
        let bags = *(*call).args as i32;
        *(*call).results = u64::from(bags > 0);
        if bags < 0 {
            done(CARTEL_VAN);
        }
    }
}

/// Headliners stops: whether in one of the five phases that hold every bar shut (its argument, the phase's hash).
extern "system" fn party_bars(call: *mut Call) {
    const HELD_IN: [u32; 5] = [0x5DCE_D83E, 0x2B3A_99C3, 0xC75C_1FE8, 0x5A09_E135, 0x245F_9F45];
    // SAFETY: the interpreter's call: one argument.
    if HELD_IN.contains(&unsafe { *(*call).args as u32 }) {
        done(PARTY_BARS);
    }
}

/// Just a Scratch stops: whether it holds the Mod Shop shut, which it does once it has failed (a reason in its object)
/// or with the player in another vehicle (3).
extern "system" fn tutorial_shop(call: *mut Call) {
    // SAFETY: the interpreter's call: one argument, the mission's object.
    let held = unsafe {
        let mission = *(*call).args as usize;
        field::<u32>(mission, 0x23C) != 0 || field::<u32>(mission, 0x308) == 3
    };
    if held {
        done(TUTORIAL_SHOP);
    }
}

/// Whether Afternoon Delight holds its clothing store open, over a retry too.
static MOTEL_HOLDS: AtomicBool = AtomicBool::new(false);
/// What it holds the store open for, by the hash in its code.
const MOTEL_REASON: u32 = 0x6670_D5D1;

extern "system" fn motel_holds(_: *mut Call) {
    MOTEL_HOLDS.store(true, Relaxed);
}

/// The reason that Afternoon Delight takes back as it stops: its own, or none (0, which nothing is held for) when the
/// runner starts it again from a checkpoint. The phase after the one that opens the store plays in it and does not open
/// it itself. The test is the title's (`worldevents` `23C3D`): bit 7 in the record of how the mission ended.
extern "system" fn motel_store_reason(call: *mut Call) {
    // SAFETY: the interpreter's call: one argument, the mission's object, and one result; the fields that `23C3D` reads.
    unsafe {
        let link: usize = field(*(*call).args as usize, 0x80);
        let end: usize = if link == 0 { 0 } else { field(link, 8) };
        let again = end != 0 && field::<u32>(end, 0x50) & (1 << 7) != 0;
        *(*call).results = if again { 0 } else { MOTEL_REASON.into() };
        if !again && MOTEL_HOLDS.swap(false, Relaxed) {
            done(MOTEL_STORE);
        }
    }
}

/// Raul's lines that break into a remark of his in Power Play (`airportheistarmouredtruck` `117E7`).
const BREAKING_IN: [u64; 5] = [0x91DA_3FE5, 0xBB2F_A9CE, 0x887F_D212, 0xEF50_06F3, 0x279C_6E42];
/// The conversation of the player's own for which the mission runner itself holds a remark back.
const PLAYERS_OWN: u64 = 0x6F33_0D45;
/// The remark seen paused with nothing left to wait for: its name above, the game's time (ms) then below. 0: none.
static FORGOTTEN: AtomicU64 = AtomicU64::new(0);
/// How long it stays so before it is taken for forgotten: the title resumes one in the same frame.
const FORGOTTEN_FOR: u32 = 2000;

/// What to keep of remark `id`, found paused at `now`, and whether it is to go on.
fn forgotten(was: u64, id: u32, now: u32) -> (u64, bool) {
    if (was >> 32) as u32 != id {
        (u64::from(id) << 32 | u64::from(now), false)
    } else if now.wrapping_sub(was as u32) >= FORGOTTEN_FOR {
        (0, true)
    } else {
        (was, false)
    }
}

/// Lets a remark of `ids` go on that the mission paused and forgot. `117E7` pauses the remark that plays when one of
/// [`BREAKING_IN`] comes and resumes it when that ends, but keeps only one: another remark that starts between, or the end
/// of most other conversations, and the paused one is lost. It never ends, so what waits for its end waits for good.
///
/// # Safety
/// On the mission's script thread.
unsafe fn remarks_go_on(ids: &[u32]) {
    // SAFETY: by contract; each native with the arguments and results it has in the script.
    unsafe {
        let Some(&id) = ids.iter().find(|&&id| title_with(PAUSED, [id.into()], 1) != 0) else {
            return FORGOTTEN.store(0, Relaxed);
        };
        let mut player = [0u64; 2];
        title(PLAYER, &mut Call { args: std::ptr::null_mut(), results: player.as_mut_ptr(), argc: 0, retc: 2 });
        let waits = title_with(ANY_PLAYS, [1], 1) != 0
            || title_with(HAS_CONVERSATION, [player[0], player[1], PLAYERS_OWN], 1) != 0
            || BREAKING_IN.iter().any(|&line| title_with(EXISTS, [line], 1) != 0);
        if waits {
            return FORGOTTEN.store(0, Relaxed);
        }
        let (keep, go_on) = forgotten(FORGOTTEN.load(Relaxed), id, title_with(GAME_TIMER, [], 1) as u32);
        FORGOTTEN.store(keep, Relaxed);
        if go_on {
            title_with(RESUME, [id.into()], 0);
            done(POWER_PLAY);
        }
    }
}

/// Power Play, state 8 of the photos (`BDDD7`): the title's own condition for going on, that rack, bag and board are all
/// photographed and their remarks over; while it does not hold, a forgotten remark goes on.
extern "system" fn photos_over(call: *mut Call) {
    // SAFETY: the interpreter's call: the phase's object, one result; the fields that the state reads.
    unsafe {
        let mission: usize = field(*(*call).args as usize, 8);
        let (photos, bits): (u64, u64) = (field(mission, 0x270), field(mission, 0x278));
        let has = |bit: u32| bits >> bit & 1 != 0;
        let over = photos >> 31 & 1 != 0 && has(6) && (has(7) || has(27) && has(28)) && has(5);
        if !over {
            remarks_go_on(&[0x344C_BA14, 0x02C9_570E, 0x1891_8286]);
        }
        *(*call).results = u64::from(over);
    }
}

/// Power Play, state 4 (`BDB29`): the title's own question, whether the whiteboard was looked at 15 s ago. The look counts
/// only after two remarks (bit 19); until then, a forgotten one of them goes on.
extern "system" fn board_due(call: *mut Call) {
    // SAFETY: as in [`photos_over`].
    unsafe {
        let phase = *(*call).args as usize;
        let (mission, since): (usize, u32) = (field(phase, 8), field(phase, 0x18));
        if field::<u64>(mission, 0x278) >> 19 & 1 == 0 {
            remarks_go_on(&[0x8C78_D0E2, 0xA065_91F0]);
        }
        let due = since != 0 && (title_with(GAME_TIMER, [], 1) as u32).wrapping_sub(since) as i32 > 15_000;
        *(*call).results = u64::from(due);
    }
}

/// The reason on the stack, as the title's own short form makes it, for the calls of the store services.
macro_rules! with_reason {
    ($reason:literal, $($then:expr),+) => {
        &[Word(op::PUSH32, $reason), NUMBER, PUT, $($then),+]
    };
}

/// Makes the number on the stack a structure that holds it, in two steps: how the title's scripts pass a name's hash.
const NUMBER: Ins = Op(op::NEW_STRUCT, &[1, 2]);
const PUT: Ins = Op(op::PUT_U32, &[0]);

/// A site that calls a native of 8 bytes: ours in its place.
const fn call_of(at: u32, sum: u64, new: &'static [Ins]) -> Site {
    Site { at, len: 8, sum, new }
}

const TAG_TEST: u64 = 0xF1CD_0052_525B_6BEA;
const TAG_TEST_OURS: &[Ins] = &[Ours(hub_asks_for_its_tag, 1, 1)];
const HUB_IN: u64 = 0xF723_FF17_B9B3_6CB6;
const HUB_IN_OURS: &[Ins] = &[Ours(hub_fades_in, 3, 0)];

const SECOND_AXIS: &[Ins] = &[Word(op::PUSH32, 0xD204_7988), Ours(second_axis, 2, 1)];

const STORYHUBS: (u32, &str, u32) = (0x074C_5C69, "storyhubs", 1_298_491);

/// Every change of a script. What each fault is, and what shows it: `docs/topics/title-update.md` "The scripts".
pub static FIXES: &[Fix] = &[
    // `5EFA5(scene, open)`: two minutes with the partner's scene and the partner kept there, and the clock stops. It runs
    // again when the hub leaves its open state (5), the partner's stage changes or the hub ends. The pause also happens in
    // state 2, before the hub opens (`3F0C3`), and a hub that closes from there (2, 4, 0) runs none of the three: the
    // partner goes (`104F3B`), the clock stands. The scene's next update now gives it back.
    Fix {
        what: "the time of day no longer stands after a hub closed",
        switch: "LARP_FIX_HUB_CLOCK",
        program: STORYHUBS.0,
        name: STORYHUBS.1,
        code_len: STORYHUBS.2,
        sites: &[Site {
            at: 0x5_EFAA,
            len: 11,
            sum: 0xB232_9B98_4C8E_26CB,
            new: &[Ours(hub_clock, 1, 1), Op(op::JMP8, &[1])],
        }],
    },
    // After an arcade or console game a hub fades the screen out to place the partner (`C24F2`) and fades it in at five
    // places, each only while one tag is set. The tag is one for all hubs: another hub's poll clears it.
    Fix {
        what: "the screen no longer stays black after an arcade or console game",
        switch: "LARP_FIX_HUB_FADE",
        program: STORYHUBS.0,
        name: STORYHUBS.1,
        code_len: STORYHUBS.2,
        sites: &[
            call_of(0x2_F101, TAG_TEST, TAG_TEST_OURS),
            call_of(0x2_F13A, HUB_IN, HUB_IN_OURS),
            call_of(0x3_18B7, TAG_TEST, TAG_TEST_OURS),
            call_of(0xC_24F2, 0xF068_035F_08AD_5320, &[Ours(hub_fades_out, 8, 0)]),
            call_of(0xC_26D3, HUB_IN, HUB_IN_OURS),
            call_of(0x10_478C, TAG_TEST, TAG_TEST_OURS),
            call_of(0x10_4818, HUB_IN, HUB_IN_OURS),
            call_of(0x10_4888, HUB_IN, HUB_IN_OURS),
            call_of(0x10_4F93, TAG_TEST, TAG_TEST_OURS),
            call_of(0x10_4FCC, HUB_IN, HUB_IN_OURS),
        ],
    },
    // Leaving a clothing store fades the screen out (`99DD8B`); `8A48C9` fades it in only if the leaving scene reached its
    // end. A session that ends before goes to that function's own plain fade in (`8A493A`).
    Fix {
        what: "the screen no longer stays black after a clothing store",
        switch: "LARP_FIX_STORE_FADE",
        program: 0x08D1_7348,
        name: "shared",
        code_len: 10_298_695,
        sites: &[Site {
            at: 0x8A_48E1,
            len: 40,
            sum: 0x9DEB_4A07_9C22_4022,
            new: &[
                Title(0x8A_48E1, 6),
                Op(op::PUSH1, &[]),
                Op(op::AND, &[]),
                To(op::JNZ8, 0x8A_4909),
                Op(op::LOC1, &[]),
                Ours(store_left_black, 1, 1),
                To(op::JNZ8, 0x8A_493A),
                To(op::JMP, 0x8A_4B81),
            ],
        }],
    },
    // The scene of 'Prepping the Explosives' at the bar switches the pool game off (`30A2`) and on again only if the
    // player walks in on that visit.
    Fix {
        what: "the pool game at Skeeter's bar no longer goes for good",
        switch: "LARP_FIX_POOL",
        program: 0xF8BD_9EFE,
        name: "bankheistprepacquireexplosivesintro",
        code_len: 14_675,
        sites: &[call_of(0x30A2, 0xAE7E_0BE8_3D2E_55F2, &[Ours(pool_stays, 3, 0)])],
    },
    // Hidden Charges, `49E13`: with no tower done and no bag held the van always gets one bag, by the script's own rule,
    // which it asks for at a count of exactly 0. One bag brought and two lost make -1.
    Fix {
        what: "the van of Hidden Charges has a bag again after bags were lost",
        switch: "LARP_FIX_CARTEL_VAN",
        program: 0xEB70_469C,
        name: "94454f7093653ce9",
        code_len: 361_634,
        sites: &[Site {
            at: 0x4_A0DE,
            len: 53,
            sum: 0x4BE5_8881_B6E4_141A,
            new: &[
                Title(0x4_A0E8, 8),
                Title(0x4_A0F5, 2),
                To(op::JNZ8, 0x4_A113),
                Title(0x4_A0FA, 11),
                To(op::JNZ8, 0x4_A113),
                Title(0x4_A0F0, 2),
                Ours(van_has_bags, 1, 1),
                To(op::JNZ8, 0x4_A113),
                Title(0x4_A108, 11),
            ],
        }],
    },
    // The talk about the family's savings locks the phone to one app and frees it only at its own end. `BF3C` runs at
    // every end, always with 0, so that its other branch is free for the release, for both phones.
    Fix {
        what: "the phone's apps come back when the talk about the savings ends early",
        switch: "LARP_FIX_PHONE_LOCK",
        program: 0x66ED_5774,
        name: "partnerconversationvignette",
        code_len: 414_940,
        sites: &[Site {
            at: 0xBF47,
            len: 194,
            sum: 0x8C58_5BEA_1E6A_2D42,
            new: &[
                Title(0xC3CC, 14),
                Op(op::ARG0, &[]),
                Op(op::FIELD_U64_W, &[0x20, 1]),
                Word(op::PUSH32, 0x072B_3FF4),
                Op(op::CALL_SLOT, &[2, 0xA2, 0x24, 1]),
                Title(0xC3E3, 6),
                Title(0xC3CC, 14),
                Op(op::ARG0, &[]),
                Op(op::FIELD_U64_W, &[0x20, 1]),
                Word(op::PUSH32, 0xD058_819F),
                Op(op::CALL_SLOT, &[2, 0xA2, 0x24, 1]),
                Title(0xC3E3, 6),
                Ours(mark::<PHONE_LOCK>, 0, 0),
            ],
        }],
    },
    // The mission closes the two kinds of shop (`49345`) and takes the reason back from another list (`3951A`).
    Fix {
        what: "Mod Shops and Pay 'n' Sprays open again after Protective Custody",
        switch: "LARP_FIX_PRECINCT_SHOPS",
        program: 0xEE31_86AF,
        name: "billionaireprecinctassault",
        code_len: 490_414,
        sites: &[Site {
            at: 0x3_9502,
            len: 30,
            sum: 0x10A6_DF29_305E_FEA5,
            new: with_reason!(0xEE31_86AF, Op(op::CALL_SLOT, &[2, 0x45, 0x5A, 6]), Ours(mark::<PRECINCT_SHOPS>, 0, 0)),
        }],
    },
    // Three shops are closed for one reason (a later phase holds one of them open for it); the end takes it back for one.
    Fix {
        what: "two Pay 'n' Sprays keep their hours again after Unwanted Attention",
        switch: "LARP_FIX_KEYS_SHOPS",
        program: 0x4D27_C0B1,
        name: "keysbosscarcollateral",
        code_len: 151_404,
        sites: &[Site {
            at: 0x2_2B58,
            len: 43,
            sum: 0x620B_D094_5A4C_1A6B,
            new: with_reason!(0x77AB_1A0B, Op(op::CALL_SLOT, &[2, 0xB8, 0x5C, 6]), Ours(mark::<KEYS_SHOPS>, 0, 0)),
        }],
    },
    // The end takes back a reason that no script ever gives; the stalls were closed for the script's own.
    Fix {
        what: "four stalls open again after Dubious Provenance",
        switch: "LARP_FIX_ANTIQUE_STALLS",
        program: 0x5EC5_1E5B,
        name: "antiquesearch",
        code_len: 211_666,
        sites: &[Site {
            at: 0x2_5A55,
            len: 29,
            sum: 0x09EC_A420_C6C5_9051,
            new: with_reason!(0x5EC5_1E5B, Op(op::CALL_SLOT, &[2, 0xBF, 0x59, 6]), Ours(mark::<ANTIQUE_STALLS>, 0, 0)),
        }],
    },
    // Closed for 0 minutes, which is for good. 720 is ours, after the title's other program that closes stores for a time.
    Fix {
        what: "the pawn shop opens again half a day after its robbery",
        switch: "LARP_FIX_PAWN_SHOP",
        program: 0x315F_9C5F,
        name: "freeroamrobbery",
        code_len: 37_292,
        sites: &[Site {
            at: 0xDC7,
            len: 29,
            sum: 0xFA1E_CEF5_1660_696A,
            new: with_reason!(
                0x315F_9C5F,
                Op(op::PUSH1, &[]),
                Ours(half_a_day::<PAWN_SHOP>, 0, 1),
                Op(op::PUSH0, &[])
            ),
        }],
    },
    Fix {
        what: "the store with the alligator opens again half a day later",
        switch: "LARP_FIX_GATOR_STORE",
        program: 0xEA77_6004,
        name: "conveniencestoregator",
        code_len: 202_289,
        sites: &[
            Site {
                at: 0x3C03,
                len: 33,
                sum: 0x4ACB_304D_CA91_96E6,
                new: with_reason!(
                    0xEA77_6004,
                    Op(op::PUSH0, &[]),
                    Ours(half_a_day::<GATOR_STORE>, 0, 1),
                    Op(op::PUSH0, &[])
                ),
            },
            Site {
                at: 0x2_219E,
                len: 32,
                sum: 0xD47A_4905_309E_BA47,
                new: with_reason!(
                    0xEA77_6004,
                    Op(op::PUSH0, &[]),
                    Ours(half_a_day::<GATOR_STORE_2>, 0, 1),
                    Op(op::PUSH0, &[])
                ),
            },
        ],
    },
    // The event keeps the store's clerk from serving (`13D00`) and never takes it back. Its stop asks for bit 9 or 10 of
    // one word of flags in two halves; asked for at once, there is room for the release.
    Fix {
        what: "the clerk serves again after the panic in a store",
        switch: "LARP_FIX_PANIC_CLERK",
        program: 0xCEAC_CD56,
        name: "e2da123d34acc3ba",
        code_len: 109_185,
        sites: &[
            Site {
                at: 0x1_8510,
                len: 95,
                sum: 0xE461_550D_0372_8352,
                new: &[
                    Title(0x1_8510, 13),
                    Word(op::PUSH32, 0x600),
                    Op(op::AND, &[]),
                    To(op::JZ8, 0x1_854C),
                    Title(0x1_8547, 18),
                    To(op::JNZ8, 0x1_854C),
                    Title(0x1_8560, 15),
                    Op(op::ARG0, &[]),
                    Op(op::FIELD_U64_W, &[0x40, 2]),
                    Op(op::ARG0, &[]),
                    Title(0x1_3CD0, 5),
                    Op(op::PUSH8, &[0]),
                    Word(op::PUSH32, 0xBE7D_D4D6),
                    NUMBER,
                    PUT,
                    Title(0x1_3D00, 6),
                ],
            },
            call_of(0x1_85C6, 0xAF54_7FA9_C9C4_6439, &[Ours(counted::<PANIC_STOP, PANIC_CLERK>, 2, 0)]),
        ],
    },
    // The same with the clerk who quits (`7F38`). The stop asks for the clerk's ped once for each of 15 settings; asked
    // for once and kept, there is room for the release.
    Fix {
        what: "the store sells again after its clerk quit",
        switch: "LARP_FIX_QUIT_CLERK",
        program: 0x8B65_5C1C,
        name: "cashierquits",
        code_len: 66_111,
        sites: &[Site {
            at: 0x1E7B,
            len: 422,
            sum: 0x3D20_683C_2B8C_D3F5,
            new: &[
                // The service, the store's clerk by the event's place as `7E92` finds it, 0, the reason.
                Title(0x7EC8, 6),
                To(op::JZ64, 0x1EEC),
                Title(0x7EC8, 11),
                Title(0x7ED6, 69),
                Op(op::PUSH0, &[]),
                Word(op::PUSH32, 0x8B65_5C1C),
                NUMBER,
                PUT,
                Title(0x7F38, 6),
                // `1EEC`: is the ped there; the ped; its settings.
                Title(0x1E7B, 24),
                To(op::JZ, 0x2021),
                Title(0x1E99, 14),
                Op(op::SET_LOCS, &[8, 2]),
                Op(op::LOCS, &[8, 2]),
                Title(0x1EA7, 16),
                Op(op::LOCS, &[8, 2]),
                Title(0x1EC5, 16),
                Op(op::LOCS, &[8, 2]),
                Title(0x1EE3, 16),
                Op(op::LOCS, &[8, 2]),
                Title(0x1F01, 13),
                Op(op::LOCS, &[8, 2]),
                Title(0x1F1C, 11),
                Op(op::LOCS, &[8, 2]),
                Title(0x1F35, 11),
                Op(op::LOCS, &[8, 2]),
                Title(0x1F4E, 11),
                Op(op::LOCS, &[8, 2]),
                Title(0x1F67, 11),
                Op(op::LOCS, &[8, 2]),
                Title(0x1F80, 11),
                Op(op::LOCS, &[8, 2]),
                Title(0x1F99, 11),
                Op(op::LOCS, &[8, 2]),
                Title(0x1FB2, 11),
                Op(op::LOCS, &[8, 2]),
                Title(0x1FCB, 11),
                Op(op::LOCS, &[8, 2]),
                Title(0x1FE4, 11),
                Op(op::LOCS, &[8, 2]),
                Title(0x1FFD, 11),
                Op(op::LOCS, &[8, 2]),
                Title(0x2016, 11),
                Ours(mark::<QUIT_CLERK>, 0, 0),
            ],
        }],
    },
    // Five phases close every bar for the mission's own reason (`6B4FA` and the like); the other phases take it back, the
    // stop does not. It clears six flags, and in the short form of their numbers there is room for the release.
    Fix {
        what: "the bars open again when Headliners ends early",
        switch: "LARP_FIX_PARTY_BARS",
        program: 0xDA8B_7054,
        name: "clublaunchparty",
        code_len: 627_085,
        sites: &[Site {
            at: 0x4_076E,
            len: 234,
            sum: 0x8CC4_1D9D_5E5D_12D1,
            new: &[
                Title(0x4_076E, 12),
                NUMBER,
                PUT,
                Title(0x4_078A, 23),
                NUMBER,
                PUT,
                Title(0x4_07B1, 23),
                NUMBER,
                PUT,
                Title(0x4_07D8, 23),
                NUMBER,
                PUT,
                Title(0x4_07FF, 23),
                NUMBER,
                PUT,
                Title(0x4_0826, 23),
                NUMBER,
                PUT,
                Title(0x4_084D, 11),
                Op(op::ARG0, &[]),
                Op(op::FIELD_U64_W, &[0x68, 2]),
                Word(op::PUSH32, 0xDA8B_7054),
                NUMBER,
                PUT,
                Op(op::CALL_SLOT, &[2, 0x81, 0x5A, 6]),
                // The phase, as the phases ask for it; the title's stop asks again behind this.
                Op(op::ARG0, &[]),
                Op(op::FIELD_U64_W, &[0xD0, 1]),
                Op(op::CALL_SLOT, &[1, 0x33, 0xB2, 0]),
                Ours(party_bars, 1, 0),
            ],
        }],
    },
    // The mission closes the Mod Shop as it fails (`C698`) and opens it then only as it starts again. It also shuts it while
    // the player drives another vehicle (`EF95`), where an end leaves it shut too.
    Fix {
        what: "the Mod Shop opens again after Just a Scratch failed",
        switch: "LARP_FIX_TUTORIAL_SHOP",
        program: 0xCD3C_3C04,
        name: "keysmodshoptutorial",
        code_len: 91_069,
        sites: &[Site {
            at: 0x1_0F42,
            len: 166,
            sum: 0x221C_1339_72EE_8080,
            new: &[
                Title(0x1_0F42, 16),
                To(op::JZ8, 0x1_0FC1),
                Title(0x1_0F58, 6),
                NUMBER,
                PUT,
                NUMBER,
                PUT,
                Title(0x1_0F7E, 9),
                NUMBER,
                PUT,
                NUMBER,
                PUT,
                Title(0x1_0FA7, 34),
                To(op::JZ8, 0x1_0FC1),
                Title(0x1_0FCC, 28),
                // `10FC1`: the release, whatever the two tests said.
                Op(op::ARG0, &[]),
                Op(op::FIELD_U64_W, &[0x48, 2]),
                Word(op::PUSH32, 0x4760_BCFC),
                NUMBER,
                PUT,
                Op(op::CALL_SLOT, &[2, 0x84, 0x5C, 6]),
                Op(op::ARG0, &[]),
                Ours(tutorial_shop, 1, 0),
            ],
        }],
    },
    // The bar is held open for a reason that nothing takes back; for the mission's own, its stop does (`23561`).
    Fix {
        what: "a bar keeps its hours again after Team Building",
        switch: "LARP_FIX_RECRUIT_BAR",
        program: 0x09C6_42EE,
        name: "airportheistrecruit",
        code_len: 193_774,
        sites: &[Site {
            at: 0x2_DF8D,
            len: 46,
            sum: 0x2D5D_FF4A_BD3D_9641,
            new: &[
                Word(op::PUSH32, 0xA2D0_9CEB),
                NUMBER,
                PUT,
                Op(op::PUSH4, &[]),
                Word(op::PUSH32, 0x09C6_42EE),
                NUMBER,
                PUT,
                Ours(mark::<RECRUIT_BAR>, 0, 0),
            ],
        }],
    },
    // The mission holds the store open from one phase on and never takes it back. The first site is its stop: the same
    // event made without a detour over locals leaves the room.
    Fix {
        what: "a clothing store keeps its hours again after Afternoon Delight",
        switch: "LARP_FIX_MOTEL_STORE",
        program: 0xCFBA_CD79,
        name: "motelstealcontracts",
        code_len: 541_192,
        sites: &[
            Site {
                at: 0x7_F187,
                len: 97,
                sum: 0x41F9_C837_9FC0_0BD5,
                new: &[
                    To(op::JNZ8, 0x7_F18F),
                    Op(op::PUSH0, &[]),
                    To(op::JMP8, 0x7_F1C1),
                    // `7F18F`: the event, its hash, the count if it is below 9, and the delegate in an object of its own.
                    Op(op::NEW_OBJECT, &[0x65, 1, 0, 0, 1]),
                    Word(op::PUSH32, 0x4806_1112),
                    Op(op::SET_FIELD_U32, &[0]),
                    Op(op::LOC6, &[]),
                    Op(op::PUSH9, &[]),
                    To(op::JGE_I32, 0x7_F1B0),
                    Op(op::DUP, &[]),
                    Op(op::LOC6, &[]),
                    Op(op::SET_FIELD_U32, &[4]),
                    // `7F1B0`
                    Op(op::DUP, &[]),
                    Op(op::NEW_OBJECT, &[0xB2, 0x58, 0, 0, 1]),
                    Op(op::LOC5, &[]),
                    Op(op::SET_FIELD_REF, &[0]),
                    Op(op::SET_FIELD_REF, &[8]),
                    // `7F1C1`: the title's call; the release.
                    Title(0x7_F1E2, 6),
                    Op(op::ARG0, &[]),
                    Op(op::FIELD_U64_W, &[0x10, 2]),
                    Op(op::ARG0, &[]),
                    Ours(motel_store_reason, 1, 1),
                    NUMBER,
                    PUT,
                    Op(op::CALL_SLOT, &[2, 0x59, 0x5A, 6]),
                ],
            },
            Site {
                at: 0x7_53E3,
                len: 46,
                sum: 0xB86A_3486_5DD6_DAB6,
                new: &[
                    Word(op::PUSH32, 0x77DC_764B),
                    NUMBER,
                    PUT,
                    Op(op::PUSH4, &[]),
                    Word(op::PUSH32, MOTEL_REASON),
                    NUMBER,
                    PUT,
                    Ours(motel_holds, 0, 0),
                ],
            },
        ],
    },
    // The cookout holds a liquor store open for its own reason and never takes it back. Its stop clears three flags of the
    // player; the release behind them, if there is the service, as at the start (`1167A`).
    Fix {
        what: "a liquor store keeps its hours again after Recalibration",
        switch: "LARP_FIX_COOKOUT_STORE",
        program: 0xB31C_D723,
        name: "hangoutpartnerkeyscookout",
        code_len: 240_062,
        sites: &[Site {
            at: 0x1_B7B6,
            len: 237,
            sum: 0x34BC_3A38_04DF_6C93,
            new: &[
                Title(0x1_B7B6, 14),
                NUMBER,
                PUT,
                Title(0x1_B7D4, 8),
                To(op::JZ8, 0x1_B7F3),
                Title(0x1_B7DF, 14),
                NUMBER,
                PUT,
                Title(0x1_B7FD, 8),
                // `1B7F3`
                Title(0x1_B805, 14),
                NUMBER,
                PUT,
                Title(0x1_B823, 8),
                To(op::JZ8, 0x1_B830),
                Title(0x1_B82E, 14),
                NUMBER,
                PUT,
                Title(0x1_B84C, 8),
                // `1B830`
                Title(0x1_B854, 14),
                NUMBER,
                PUT,
                Title(0x1_B872, 8),
                To(op::JZ8, 0x1_B86D),
                Title(0x1_B87D, 14),
                NUMBER,
                PUT,
                Title(0x1_B89B, 8),
                // `1B86D`
                Op(op::ARG0, &[]),
                Op(op::FIELD_U64_W, &[0x10, 2]),
                To(op::JZ64, 0x1_B89A),
                Op(op::ARG0, &[]),
                Op(op::FIELD_U64_W, &[0x10, 2]),
                Word(op::PUSH32, 0xB31C_D723),
                NUMBER,
                PUT,
                Op(op::CALL_SLOT, &[2, 0x9B, 0x59, 6]),
                Ours(mark::<COOKOUT_STORE>, 0, 0),
            ],
        }],
    },
    // The event holds its store open (`949D`) and no end takes that back. Two of its three ends give the clerk's place back
    // with one code in two copies: joined, there is room for the release, of this one store (`F3A1` with state 0). The
    // third, taken while the player can see the clerk, sends the clerk off and closes the store: that one stays.
    Fix {
        what: "a store keeps its hours again after the high clerk's event",
        switch: "LARP_FIX_HIGH_CASHIER",
        program: 0x1C4C_4E4D,
        name: "highcashier",
        code_len: 63_584,
        sites: &[
            Site {
                at: 0xF26B,
                len: 111,
                sum: 0x52A2_91C4_CEFB_225D,
                new: &[
                    To(op::JMP, 0xF413),
                    // `F271`, from the end of `F413`: its call; the clerk let go, if this was the end that does it (bit 21).
                    Title(0xF468, 6),
                    Title(0xF161, 22),
                    To(op::JNZ8, 0xF29E),
                    Title(0xF2C6, 14),
                    // `F29E`: the service, the event's store (`3955`), no state, the script's own reason.
                    Title(0xF2DA, 6),
                    Op(op::ARG0, &[]),
                    Title(0x947B, 5),
                    Ours(nothing::<HIGH_CASHIER>, 0, 1),
                    Title(0xF386, 27),
                    Title(0xF3A1, 6),
                    To(op::JMP, 0xF46E),
                ],
            },
            Site { at: 0xF468, len: 6, sum: 0xA185_7891_BA86_7326, new: &[To(op::JMP, 0xF271)] },
        ],
    },
    // The mission forgets a remark that it paused (`remarks_go_on`). Two states wait for remarks without a limit.
    Fix {
        what: "Power Play's photos and whiteboard no longer wait for a remark that was forgotten",
        switch: "LARP_FIX_POWER_PLAY",
        program: 0x99A9_4129,
        name: "airportheistarmouredtruck",
        code_len: 780_424,
        sites: &[
            Site {
                at: 0xB_DDD7,
                len: 114,
                sum: 0xC81C_D57A_4926_08F7,
                new: &[Op(op::ARG0, &[]), Ours(photos_over, 1, 1), To(op::JZ, 0xB_DE99)],
            },
            Site {
                at: 0xB_DB29,
                len: 32,
                sum: 0x8B7F_F277_1C6F_0B97,
                new: &[Op(op::ARG0, &[]), Ours(board_due, 1, 1)],
            },
        ],
    },
    // C3EHOOK, the next four: found by EngineHook 3.2 (`script-fix-rows.toml`, GPL-3.0-or-later), each read again here.
    //
    // `35782` lets stunt jumps start only while the player is not in the mission's car, at each step, and its phase's end
    // (`61165`) leaves it as the last step had it. The end sets one time twice, here the second time.
    Fix {
        what: "stunt jumps start again after a getaway that ended in its car",
        switch: "LARP_FIX_STUNT_JUMPS",
        program: 0x359B_4F78,
        name: "robbergetawaydriver",
        code_len: 406_401,
        sites: &[Site { at: 0x6_11F2, len: 16, sum: 0x39D6_D186_F29D_CD9E, new: &[Ours(stunt_jumps_back, 0, 0)] }],
    },
    // The phase's end (`5438C`) turns the trains off, where every other mission's turns them on.
    Fix {
        what: "trains run again after the mission of the hard party",
        switch: "LARP_FIX_TRAINS",
        program: 0xCF48_76EA,
        name: "moneypartyhard",
        code_len: 449_215,
        sites: &[Site { at: 0x5_46E9, len: 10, sum: 0x147C_1176_109F_B041, new: &[Ours(trains_back, 0, 0)] }],
    },
    // `3E8BD` gives up on the ride's two assets after 40 tries and answers 0 from then on. `36C2F6` looks for that and goes on
    // without them; `395463` does not, and the partner never comes.
    Fix {
        what: "a called partner comes although their ride did not load",
        switch: "LARP_FIX_PARTNER",
        program: 0x0E8E_47D1,
        name: "gamemodes.story000",
        code_len: 4_507_087,
        sites: &[Site {
            at: 0x3_E8F4,
            len: 17,
            sum: 0x1F44_C538_344F_F8C4,
            new: &[Op(op::ARG0, &[]), Ours(partner_late, 1, 1), Title(0x3_E903, 2)],
        }],
    },
    // The left stick's one axis for both directions, in two places: no straight up or down. The other axis as
    // `arcadegametwinstickshooter` `39557` and others read it beside the first.
    Fix {
        what: "the arcade's survivor aims up and down too",
        switch: "LARP_FIX_TWIN_STICK",
        program: 0xC8A2_CAC4,
        name: "arcadegamesurvivor",
        code_len: 691_246,
        sites: &[
            Site { at: 0x3_52D7, len: 14, sum: 0x98CA_1EE1_30F3_EA4D, new: SECOND_AXIS },
            Site { at: 0x5_2249, len: 14, sum: 0x98CA_1EE1_30F3_EA4D, new: SECOND_AXIS },
        ],
    },
];

/// How long the clock may stand for a script before a line says so.
const STOOD: u32 = 60;
/// The windows of 5 s that a script's pause has lasted.
static STANDS: AtomicU32 = AtomicU32::new(0);
static SAID: AtomicU32 = AtomicU32::new(0);

/// The counters that are not 0.
fn acted(counts: [u32; COUNTERS.len()]) -> String {
    let some = COUNTERS.iter().zip(counts).filter(|(_, n)| *n != 0);
    some.map(|(name, n)| format!("{name}={n}")).collect::<Vec<_>>().join(" ")
}

/// The counters when one has moved, and a clock that a script has held for five minutes, once each time.
fn line() {
    let base = BASE.load(Acquire);
    // SAFETY: bytes of the title's own clock, in its image.
    let byte = |rva: usize| unsafe { ((base + rva) as *const u8).read_volatile() };
    let counts = std::array::from_fn(|i| DONE[i].load(Relaxed));
    let all = counts.iter().fold(0, |a: u32, &n| a.wrapping_add(n));
    if SAID.swap(all, Relaxed) != all {
        tracing::info!("title update acted: {}", acted(counts));
    }
    let stands = if byte(SCRIPT_PAUSE) == 0 { 0 } else { STANDS.load(Relaxed) + 1 };
    STANDS.store(stands, Relaxed);
    if stands == STOOD {
        let others = OTHER_STOPS.map(|(name, rva)| format!("{name}={}", byte(rva))).join(" ");
        tracing::info!("title update clock: a script has held the time of day for {} s ({others})", STOOD * 5);
    }
}

/// Has the changes made (`LARP_TITLE_UPDATE=0`: none). Another build of the title: none.
///
/// # Safety
/// `base` is the title's mapped image of `size` bytes, none of whose code runs yet.
pub unsafe fn install(blake3_hex: &str, base: usize, size: usize) {
    if blake3_hex != crate::mouselook::BUILD {
        tracing::warn!("title update: another build of the title: its scripts and its weather stay as they are");
        return;
    }
    BASE.store(base, Release);
    // SAFETY: by contract; the build was compared.
    unsafe {
        crate::scriptfix::install(base, size, FIXES);
        crate::weatherfix::install(base);
    }
    larp_gpu::threadset::each_step(line);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The hub's objects as `5EFA5` reads them.
    struct Scene {
        scene: Box<[u8; 0x58]>,
        owner: Box<[u8; 0x20]>,
        hub: Box<[u8; 0x800]>,
        partner: Box<[u8; 0x118]>,
        shown: Box<[u8; 0xB8]>,
    }

    fn put(object: &mut [u8], at: usize, value: u64, size: usize) {
        object[at..at + size].copy_from_slice(&value.to_le_bytes()[..size]);
    }

    impl Scene {
        fn new() -> Self {
            let mut s = Scene {
                scene: Box::new([0; 0x58]),
                owner: Box::new([0; 0x20]),
                hub: Box::new([0; 0x800]),
                partner: Box::new([0; 0x118]),
                shown: Box::new([0; 0xB8]),
            };
            put(&mut *s.scene, 0xC, 4, 4);
            put(&mut *s.scene, 0x28, s.owner.as_ptr() as u64, 8);
            put(&mut *s.owner, 0x18, s.hub.as_ptr() as u64, 8);
            put(&mut *s.hub, 0xB0, s.partner.as_ptr() as u64, 8);
            put(&mut *s.partner, 0x114, 1, 4);
            s
        }

        fn wants(&self) -> bool {
            // SAFETY: the test's own objects, laid out as the script's.
            unsafe { hub_wants_the_clock_stopped(self.scene.as_ptr() as usize) }
        }
    }

    #[test]
    fn the_hubs_reason_to_stop_the_clock_is_the_scripts_own() {
        let mut s = Scene::new();
        assert!(s.wants());
        // The partner's own reasons off, and on through their scene.
        put(&mut *s.partner, 0x114, 0, 4);
        assert!(!s.wants());
        let shown = s.shown.as_ptr() as u64;
        put(&mut *s.partner, 0xC0, shown, 8);
        assert!(!s.wants());
        put(&mut *s.shown, 0xB4, 1, 4);
        assert!(s.wants());
        // The scene in another state; the partner gone, as a hub's end leaves it (`104F3B`).
        put(&mut *s.scene, 0xC, 3, 4);
        assert!(!s.wants());
        put(&mut *s.scene, 0xC, 4, 4);
        put(&mut *s.hub, 0xB0, 0, 8);
        assert!(!s.wants());
        // An activity's own hold of the clock, in the hub's flags; no hub, none.
        // SAFETY: the test's own objects, laid out as the script's.
        let itself = |s: &Scene| unsafe { hub_holds_the_clock_itself(s.scene.as_ptr() as usize) };
        put(&mut *s.hub, 0x7E8, !(1 << 22), 4);
        assert!(!itself(&s));
        put(&mut *s.hub, 0x7E8, 1 << 22, 4);
        assert!(itself(&s));
        put(&mut *s.owner, 0x18, 0, 8);
        assert!(!itself(&s) && !s.wants());
    }

    fn ask(native: Native, arg: u64) -> u64 {
        let (mut arg, mut result) = (arg, u64::MAX);
        native(&mut Call { args: &mut arg, results: &mut result, argc: 1, retc: 1 });
        result
    }

    /// The questions a script asks ours: the answers for each case, and that only the faulty one is counted.
    #[test]
    fn only_the_faulty_case_is_counted() {
        let count = |n: usize| DONE[n].load(Relaxed);
        // The van's bags; what stands above an int's 32 bits is not looked at.
        assert_eq!([3, 1, 0, 0x7_0000_0000].map(|n| ask(van_has_bags, n)), [1, 1, 0, 0]);
        assert_eq!(count(CARTEL_VAN), 0);
        assert_eq!((ask(van_has_bags, 0xFFFF_FFFF), ask(van_has_bags, u64::MAX), count(CARTEL_VAN)), (0, 0, 2));
        // A store's session: not leaving, and leaving with the screen faded out (`99DD8B` sets 0x32).
        let mut session = vec![0u8; 0x848];
        put(&mut session, 0x844, 0x10, 4);
        assert_eq!((ask(store_left_black, session.as_ptr() as u64), count(STORE_FADE)), (0, 0));
        put(&mut session, 0x844, 0x32, 4);
        assert_eq!((ask(store_left_black, session.as_ptr() as u64), count(STORE_FADE)), (1, 1));
        assert_eq!((ask(half_a_day::<PAWN_SHOP>, 0), count(PAWN_SHOP)), (720, 1));
        assert_eq!((ask(nothing::<HIGH_CASHIER>, 0), count(HIGH_CASHIER)), (0, 1));
        // Headliners' phases: one that has given the bars back, two that hold them.
        for (phase, times) in [(0x1234_5678, 0), (0x5DCE_D83E, 1), (0x7_245F_9F45, 2)] {
            ask(party_bars, phase);
            assert_eq!(count(PARTY_BARS), times);
        }
        // Just a Scratch: over, with the player in another vehicle, failed.
        let mut mission = vec![0u8; 0x310];
        for (at, value, times) in [(0x308, 2, 0), (0x308, 3, 1), (0x308, 0, 1), (0x23C, 4, 2)] {
            put(&mut mission, at, value, 4);
            ask(tutorial_shop, mission.as_ptr() as u64);
            assert_eq!(count(TUTORIAL_SHOP), times);
        }
        let mut counts = [0; COUNTERS.len()];
        assert_eq!(acted(counts), "");
        (counts[HUB_FADE], counts[QUIT_CLERK]) = (2, 1);
        assert_eq!(acted(counts), "hub_fade=2 quit_clerk=1");
    }

    /// C3EHOOK: a partner whose ride never loads goes on to the state that places them, by the title's own bit for it.
    #[test]
    fn a_partner_without_a_ride_goes_on() {
        let mut partner = [0u8; 0x100];
        put(&mut partner, 0x64, 2, 4);
        put(&mut partner, 0x68, 1 << 8 | 1 << 5, 4);
        let count = || DONE[PARTNER_LATE].load(Relaxed);
        assert_eq!((ask(partner_late, partner.as_mut_ptr() as u64), count()), (0, 1));
        // SAFETY: the test's own object.
        let now = |at| unsafe { field::<u32>(partner.as_ptr() as usize, at) };
        assert_eq!((now(0x64), now(0x68)), (3, 1 << 9 | 1 << 8 | 1 << 5));
    }

    /// Afternoon Delight's store: kept over a retry, given back at the last stop, counted only if it was held.
    #[test]
    fn a_retry_keeps_the_store_open() {
        let (mut mission, mut link, mut end) = ([0u8; 0x88], [0u8; 0x10], [0u8; 0x58]);
        let at = mission.as_ptr() as u64;
        let count = || DONE[MOTEL_STORE].load(Relaxed);
        assert_eq!((ask(motel_store_reason, at), count()), (MOTEL_REASON.into(), 0));
        motel_holds(std::ptr::null_mut());
        put(&mut mission, 0x80, link.as_ptr() as u64, 8);
        put(&mut link, 8, end.as_ptr() as u64, 8);
        put(&mut end, 0x50, 0x80, 4);
        assert_eq!((ask(motel_store_reason, at), count()), (0, 0));
        put(&mut end, 0x50, 0xFFFF_FF7F, 4);
        assert_eq!((ask(motel_store_reason, at), count()), (MOTEL_REASON.into(), 1));
        assert_eq!((ask(motel_store_reason, at), count()), (MOTEL_REASON.into(), 1));
    }

    /// Power Play's remarks: one goes on after two seconds of the game with nothing in its way, also over the clock's end;
    /// and the title's own conditions where they need none of its natives.
    #[test]
    fn a_forgotten_remark_goes_on_once() {
        let (kept, go) = forgotten(0, 7, 1000);
        assert_eq!((kept, go), (7 << 32 | 1000, false));
        assert_eq!(forgotten(kept, 7, 2999), (kept, false));
        assert_eq!(forgotten(kept, 7, 3000), (0, true));
        // Another remark starts the wait anew.
        assert_eq!(forgotten(kept, 8, 9000), (8 << 32 | 9000, false));
        assert_eq!(forgotten(forgotten(0, 7, u32::MAX - 999).0, 7, 1000), (0, true));
        let (mut phase, mut mission) = ([0u8; 0x20], [0u8; 0x280]);
        put(&mut phase, 8, mission.as_ptr() as u64, 8);
        put(&mut mission, 0x270, 1 << 31, 8);
        for bits in [1 << 5 | 1 << 6 | 1 << 7, 1 << 5 | 1 << 6 | 1 << 27 | 1 << 28u64] {
            put(&mut mission, 0x278, bits, 8);
            assert_eq!(ask(photos_over, phase.as_ptr() as u64), 1);
        }
        put(&mut mission, 0x278, 1 << 19, 8);
        assert_eq!(ask(board_due, phase.as_ptr() as u64), 0);
        assert_eq!(DONE[POWER_PLAY].load(Relaxed), 0);
    }

    /// Two hubs in one game's end: the first keeps its fade for the partner, the second fades out, in, and clears the tag.
    #[test]
    fn a_hubs_fade_outlasts_another_hubs() {
        let mut by = Vec::new();
        faded_out(&mut by, 7);
        faded_out(&mut by, 8);
        assert!(faded_in(&mut by, 8));
        // The first asks without a tag: its fade is still out, once; the second's is not, and no thread is none.
        assert!(!faded_in(&mut by, 8) && !faded_in(&mut by, 0));
        assert!(faded_in(&mut by, 7) && !faded_in(&mut by, 7));
        // Faded out twice is out once; a native outside a script's thread names none; the list ends somewhere.
        faded_out(&mut by, 7);
        faded_out(&mut by, 7);
        faded_out(&mut by, 0);
        assert_eq!(by, [7]);
        (100..200).for_each(|t| faded_out(&mut by, t));
        assert_eq!((by.len(), by.last()), (FADED_MOST, Some(&199)));
    }

    /// Every site has room for its code, sites do not overlap (two fixes of one program neither), no two fixes have one
    /// switch, and no operand is longer than the key we have of it.
    #[test]
    fn the_changes_fit_their_places() {
        let mut switches: Vec<&str> = FIXES.iter().map(|f| f.switch).collect();
        switches.sort_unstable();
        switches.dedup();
        assert_eq!(switches.len(), FIXES.len());
        let mut places = Vec::new();
        for fix in FIXES {
            for site in fix.sites {
                let new: usize = site.new.iter().map(|i| i.len()).sum();
                assert!(new <= site.len as usize && new + 1 != site.len as usize, "{} {:x}: {new}", fix.name, site.at);
                assert!(site.at + site.len <= fix.code_len);
                assert!(site.new.iter().all(|i| !matches!(i, Op(_, operands) if operands.len() > 8)));
                places.push((fix.program, site.at, site.at + site.len));
            }
        }
        places.sort_unstable();
        assert!(places.windows(2).all(|w| w[0].0 != w[1].0 || w[0].2 <= w[1].1));
    }

    /// Writes every fix into the title's own programs, `<hash>.code` in the folder `LARP_SCRIPTS`, and the changed ones as
    /// `<hash>.new` beside them, with our functions at the offsets that `ours.txt` lists.
    #[test]
    #[ignore = "needs the title's programs, extracted (docs/topics/title-update.md, Checks)"]
    fn the_titles_programs_take_the_changes() {
        let folder = std::path::PathBuf::from(std::env::var_os("LARP_SCRIPTS").expect("LARP_SCRIPTS"));
        let ours = std::cell::RefCell::new(Vec::<usize>::new());
        let offset = |f: Native| {
            let mut all = ours.borrow_mut();
            let i = all.iter().position(|g| *g == f as usize).unwrap_or_else(|| {
                all.push(f as usize);
                all.len() - 1
            });
            Some(0x0F00_0000 + i as u32 * 16)
        };
        let mut programs = std::collections::BTreeMap::new();
        for fix in FIXES {
            let code = programs.entry(fix.program).or_insert_with(|| {
                std::fs::read(folder.join(format!("{:08X}.code", fix.program))).expect("a program's code")
            });
            crate::scriptfix::apply(fix, code, &offset).unwrap_or_else(|e| panic!("{}: {e}", fix.what));
        }
        for (program, code) in &programs {
            std::fs::write(folder.join(format!("{program:08X}.new")), code).unwrap();
        }
        // In the order of their first use: the sites say which is which.
        let mut list = String::new();
        for site in FIXES.iter().flat_map(|f| f.sites) {
            for ins in site.new {
                if let Ours(f, argc, retc) = *ins {
                    list += &format!("{:08X} {argc} {retc} {:X}\n", offset(f).unwrap(), site.at);
                }
            }
        }
        std::fs::write(folder.join("ours.txt"), list).unwrap();
    }
}
