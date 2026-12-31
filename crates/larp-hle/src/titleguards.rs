//! C3EHOOK: faults of the title's own that end the game or stop it for good, each answered at its place
//! (docs/topics/title-update.md "Guards").
//!
//! The places are those EngineHook 3.2 names (`title_fixes`, GPL-3.0-or-later; it credits Darner, Kestrel Next, Polka, Shiraz,
//! Suspect, Visix and the Hustler project for finding them). Every one was read again in the title's code before it was written
//! here, and each is compared with the image before anything is changed.
//!
//! | Guard | The title's fault | Here |
//! |---|---|---|
//! | `mixer` | The sound mixer (title+0x5267720) takes its client's lock, finds nothing to mix and leaves with the lock held: every other thread that wants it waits for good | that way out goes through the one that gives the lock back |
//! | `events` | A pool of 40 events takes one with a mask of 32 bits (title+0x55d43a0): taking number 31 clears every bit above it for good, a later one the wrong bit, and with none free it takes number 64 | a mask of 64 |
//! | `pool` | A pool of 131,070 elements that is full stops the game (title+0xc32642) | nothing, as its four callers allow for |
//! | `frames` | A list none of whose frames is finished stops the game (title+0x2279daa) | goes on to the return that lies behind the stop |
//! | `types` | A file in none of its archive's three tables: the third search's nought is read (title+0x56edab) | type 255, the title's own for none |
//! | `buffers` | A buffer of the 16-bit ranges is read, freed and made again with nothing held between (title+0xbc0380): two threads free it twice | the ranges' own lock over all of it, and no link counts as a free one |
//! | `start` | Frame memory asked for before another thread has set its pools up stops the game (title+0x31e30); half set up, it is given from a pool at address 0 | it waits for them; the first pool, whose address the title writes a frame later, has it from then on |
//! | `halves` | A thing that breaks in two asks the half for a bone past its last (title+0x4da1090) | no bone |
//! | `parts` | A deadly hit on a thing being removed uses a part it could not get (title+0x2b831e0, title+0x3bb31a0) | the hit is left out |
//! | `passes` | A frame reset before a pass's effect or target exists reads through nought (title+0x577d3c0) | left out; the pass's own start does it |
//! | `requests` | A script's request whose event went meanwhile is read through nought (title+0x1ec8c3d) | looked at once more, where the title ends it |
//! | `points` | One distance for each point and camera into 256 on the stack, with no limit (title+0x3d43bd0) | the oldest points go first |
//! | `listeners` | One that leaves a list which another thread is taking down walks freed memory (title+0x507f850, title+0x54025c0) | it leaves at once |
//! | `tests` | A person's queue of shape tests goes on while any queue has some, and the count is lowered without `lock` (title+0x53feb56) | till its own is empty, with `lock` |
//! | `shadow` | A copied pointer to an effect is used after the effect was made anew (title+0x53748c) | the effect as it is now |
//! | `scripts` | A session's end collects the scripts' things once where all others repeat it until none is left (title+0x29dfb69) | as the others |
//!
//! `c3ehook guards:` in the log counts what each answered, where something new came: a warning, as each is a crash or a freeze of the
//! title's without this. `pool`, `tests` and the lock of `buffers` have no count. `LARP_GUARDS=0` leaves the title as it is,
//! `LARP_GUARDS=-mixer,-points` those named.

use std::sync::atomic::{AtomicU8, AtomicU64, AtomicUsize, Ordering::Acquire, Ordering::Relaxed, Ordering::Release};
use std::time::{Duration, Instant};

use larp_loader::DetourError;

/// The build whose places these are (its BLAKE3).
const BUILD: &str = "b99f876b74d4a77f03af5f878223b27bd647b5c35a79d5decd9f716504239e93";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(usize)]
enum Guard {
    Mixer,
    Events,
    Pool,
    Frames,
    Types,
    Buffers,
    Start,
    Halves,
    Parts,
    Passes,
    Requests,
    Points,
    Listeners,
    Tests,
    Shadow,
    Scripts,
}
use Guard::*;

const GUARDS: [(Guard, &str); 16] = [
    (Mixer, "mixer"),
    (Events, "events"),
    (Pool, "pool"),
    (Frames, "frames"),
    (Types, "types"),
    (Buffers, "buffers"),
    (Start, "start"),
    (Halves, "halves"),
    (Parts, "parts"),
    (Passes, "passes"),
    (Requests, "requests"),
    (Points, "points"),
    (Listeners, "listeners"),
    (Tests, "tests"),
    (Shadow, "shadow"),
    (Scripts, "scripts"),
];

static ACTED: [AtomicU64; GUARDS.len()] = [const { AtomicU64::new(0) }; GUARDS.len()];
static BASE: AtomicUsize = AtomicUsize::new(0);

fn acted(guard: Guard) {
    ACTED[guard as usize].fetch_add(1, Relaxed);
}

fn count_at(guard: Guard) -> usize {
    ACTED[guard as usize].as_ptr() as usize
}

/// What stands at each place: compared, all of a guard's together, before any of them is changed.
type Code = (usize, &'static [u8]);

/// `cmp dword [rdi+52Ch], 0` before the branch, the branch to the way out that keeps the lock, and the way out that gives it back:
/// `mov rcx, rdi; add rsp, 468h; ...; jmp <give>`.
const MIXER_TEST: Code = (0x526_7740, &[0x83, 0xBF, 0x2C, 0x05, 0, 0, 0]);
const MIXER: Code = (0x526_7747, &[0x0F, 0x84, 0xAE, 0x05, 0, 0]);
const MIXER_OUT: Code = (0x526_7C7F, &[0x48, 0x89, 0xF9, 0x48, 0x81, 0xC4, 0x68, 0x04, 0, 0]);

/// `mov edx, -2; rol edx, cl; movsxd rdx, edx`: rcx the event's number, rax the free ones.
const EVENTS: Code = (0x55D_43AC, &[0xBA, 0xFE, 0xFF, 0xFF, 0xFF, 0xD3, 0xC2, 0x48, 0x63, 0xD2]);

/// `xor edi, edi; jmp <return rdi>; int3; xor edi, edi`: the branch for a full pool goes to the stop.
const POOL: Code = (0xC3_263B, &[0x31, 0xFF, 0xE9, 0xA6, 0, 0, 0, 0xCC, 0x31, 0xFF]);
const POOL_NEW: [u8; 10] = [0x31, 0xFF, 0xE9, 0xA6, 0, 0, 0, 0xEB, 0xF7, 0xFF];

/// `int3; jmp <return>` and three bytes of nothing; the return itself.
const FRAMES: Code = (0x227_9DAA, &[0xCC, 0xEB, 0x94, 0xCC, 0xCC, 0xCC]);
const FRAMES_OUT: Code = (0x227_9D41, &[0xC5, 0xF8, 0x28, 0xB4, 0x24]);

/// The third search's one call, and the search.
const TYPES: Code = (0x56_EDA6, &[0xE8, 0x75, 0xE4, 0x35, 0x02]);
const TYPES_SEARCH: usize = 0x28C_D220;

/// The function; the lock its parts take, seen in one of them; and the test for a free link, `je` over the way out for the last one.
const BUFFERS: Code = (0xBC_0380, &[0x56, 0x57, 0x55, 0x53, 0x48, 0x83, 0xEC, 0x28, 0x41, 0x8B, 0x68, 0x04, 0x4C, 0x89, 0xC7]);
const BUFFERS_LOCK: Code = (0xBC_04D8, &[0x48, 0x8D, 0x0D, 0x91, 0x89, 0xAF, 0x06, 0xE8, 0x5C, 0x46, 0x44, 0xFF]);
const LINK: Code = (0xAD_52DB, &[0x66, 0x39, 0x0D, 0x4E, 0x9D, 0x5B, 0x08, 0x74, 0x0A]);
const LINK_NEW: [u8; 9] = [0x66, 0x39, 0x0D, 0x4E, 0x9D, 0x5B, 0x08, 0x76, 0x0A];
const RANGES: usize = 0x76B_8E70;
const TAKE: usize = 0x4B40;
const GIVE: usize = 0x4D9_DAB0;

/// Where a search for room in a frame pool (r12) begins to read of it: `lea rcx, [offsets]; lea rsi, [addresses]`; and behind it
/// `mov rax, rbx; div r8`.
const START: Code = (0x3_1EB2, &[0x48, 0x8D, 0x0D, 0xE7, 0xC3, 0x77, 0x07, 0x48, 0x8D, 0x35, 0x50, 0xC4, 0x77, 0x07]);
const START_ON: Code = (0x3_1EC0, &[0x48, 0x89, 0xD8, 0x49, 0xF7, 0xF0]);
/// The last write of the one function that sets the pools up (title+0xcc8170), `mov byte [here], 1`, and the branch behind it, which
/// asks the flags from before. That function writes the pools' words first and their addresses after them, but leaves out the first
/// pool's: only a frame's end writes that (title+0x26784da), always the same, as that pool has one buffer. It asks for no room itself.
const SET_UP_WRITE: Code = (0xCC_88F6, &[0xC6, 0x05, 0xC3, 0x58, 0xAE, 0x06, 0x01, 0x77, 0x1A]);
const SET_UP: usize = 0x77A_E1C0;
/// Where each pool's buffers begin, three to a pool; where the current one's room begins, and its address.
const STARTS: usize = 0x77A_E1D0;
const OFFSETS: usize = 0x77A_E2A0;
const ADDRESSES: usize = 0x77A_E310;

/// The question for the bone's name, and what it asks.
const HALVES: Code = (0x131_A8FA, &[0xE8, 0x91, 0x67, 0xA8, 0x03]);
const HALVES_BONE: usize = 0x4DA_1090;

/// The hit, and the work that deals one later. How the first gets the part: the maker's pointer, the request, the lookup.
const HIT: Code = (0x2B8_31E0, &[0x41, 0x57, 0x41, 0x56, 0x41, 0x54, 0x56, 0x57, 0x55, 0x53]);
const LATER: Code = (0x3BB_31A0, &[0x41, 0x57, 0x41, 0x56, 0x56, 0x57, 0x55, 0x53]);
const PART_ASKED: Code = (0x2B8_364F, &[0x48, 0x8B, 0x0D, 0xDA, 0x37, 0xFD, 0x07]);
const PART_MAKER: usize = 0xAB5_6E30;
const PART_REQUEST: usize = 0x52_A0C0;
const PART: usize = 0x504_9640;

/// The function a frame reset calls, and the reads of its effect and its target.
const PASSES: Code = (0x577_D3C0, &[0x41, 0x56, 0x56, 0x57, 0x55, 0x53]);
const PASSES_EFFECT_READ: Code = (0x577_D44D, &[0x48, 0x8B, 0x35, 0x94, 0x8B, 0xE9, 0x02]);
const PASSES_TARGET_READ: Code = (0x577_D590, &[0x48, 0x8B, 0x05, 0x79, 0xA0, 0x41, 0x02]);
const PASSES_EFFECT: usize = 0x861_5FE8;
const PASSES_TARGET: usize = 0x7B9_7610;

/// `mov rax, [rdi+10h]; mov r12, 0FFFFFFFF00000000h` before the read through rax; the loop's look at request r13.
const REQUESTS: Code = (0x1EC_8C2F, &[0x48, 0x8B, 0x47, 0x10, 0x49, 0xBC, 0, 0, 0, 0, 0xFF, 0xFF, 0xFF, 0xFF]);
const REQUESTS_AGAIN: Code = (0x1EC_8534, &[0x48, 0x8B, 0x05, 0x7D, 0xA8, 0x74, 0x05]);

/// The reader of a thing's points, and its read of how many cameras there are beside the first.
const POINTS: Code = (0x3D4_3BD0, &[0x41, 0x57, 0x41, 0x56, 0x41, 0x55, 0x41, 0x54, 0x56, 0x57, 0x55, 0x53]);
const POINTS_CAMERAS: Code = (0x3D4_4284, &[0x83, 0x3D, 0x19, 0x2D, 0xE1, 0x06, 0]);
const CAMERAS: usize = 0xAB5_6FA4;

/// `mov r8d, [rcx+<count>]; test r8d, r8d` behind the lock of the listeners' list; the end, which gives it back.
const FIRST_LIST: Code = (0x507_F889, &[0x44, 0x8B, 0x41, 0x24, 0x45, 0x85, 0xC0]);
const FIRST_END: Code = (0x507_F8FF, &[0xC5, 0xF8, 0x57, 0xC0, 0xC5, 0xF8, 0x11, 0x02]);
const SECOND_LIST: Code = (0x540_25F9, &[0x44, 0x8B, 0x41, 0x54, 0x45, 0x85, 0xC0]);
const SECOND_END: Code = (0x540_2673, &[0xC5, 0xF8, 0x57, 0xC0, 0xC5, 0xF8, 0x11, 0x02]);

/// Takes one test out of a person's queue: r12 the test, rbx its place, rsi the queue (its length at +4), r15 the queue's places.
const TESTS: Code = (
    0x53F_EB56,
    &[
        0x41, 0xC7, 0x44, 0x24, 0x20, 0, 0, 0, 0, // mov dword [r12+20h], 0
        0x48, 0x8D, 0x53, 0x08, 0x48, 0x89, 0xD9, // lea rdx, [rbx+8]; mov rcx, rbx
        0xFE, 0x0D, 0xCC, 0xBD, 0x23, 0x02, // dec byte [all]
        0x8B, 0x46, 0x04, 0x4D, 0x8D, 0x04, 0xC7, 0x49, 0x29, 0xD0, // mov eax, [rsi+4]; lea r8, [r15+rax*8]; sub r8, rdx
        0xE8, 0xF5, 0x19, 0xB4, 0x00, // call memmove
        0x8B, 0x46, 0x04, 0xFF, 0xC8, 0x89, 0x46, 0x04, 0xEB, 0xAF, // mov eax, [rsi+4]; dec eax; mov [rsi+4], eax; jmp <next>
    ],
);
const TESTS_NEW: [u8; 47] = [
    0x41, 0x83, 0x64, 0x24, 0x20, 0, // and dword [r12+20h], 0
    0x48, 0x8D, 0x53, 0x08, 0x48, 0x89, 0xD9, // lea rdx, [rbx+8]; mov rcx, rbx
    0xF0, 0xFE, 0x0D, 0xCE, 0xBD, 0x23, 0x02, // lock dec byte [all]
    0xFF, 0x4E, 0x04, 0x8B, 0x46, 0x04, // dec dword [rsi+4]; mov eax, [rsi+4]
    0x4D, 0x8D, 0x04, 0xC7, 0x49, 0x29, 0xD8, // lea r8, [r15+rax*8]; sub r8, rbx
    0xE8, 0xF4, 0x19, 0xB4, 0x00, // call memmove
    0x8B, 0x46, 0x04, 0x85, 0xC0, 0x75, 0xB1, 0x66, 0x90, // mov eax, [rsi+4]; test eax, eax; jnz <next>; nop
];

/// `mov rcx, [rsi+49E0h]`, the copy; where it was copied: `mov rax, [effect]`.
const SHADOW: Code = (0x53_748C, &[0x48, 0x8B, 0x8E, 0xE0, 0x49, 0, 0]);
const SHADOW_COPIED: Code = (0x7B_50D3, &[0x48, 0x8B, 0x05, 0x46, 0x79, 0xD2, 0x07]);
const SHADOW_NOW: usize = 0x84D_CA20;

/// The one collection as a session ends.
const SCRIPTS: Code = (0x29D_FB69, &[0xE8, 0xB2, 0x70, 0x66, 0x01]);
const SCRIPTS_COLLECT: usize = 0x404_6C20;

/// Every place of each guard, those that are only read too.
fn places(guard: Guard) -> &'static [Code] {
    match guard {
        Mixer => &[MIXER_TEST, MIXER, MIXER_OUT],
        Events => &[EVENTS],
        Pool => &[POOL],
        Frames => &[FRAMES, FRAMES_OUT],
        Types => &[TYPES],
        Buffers => &[BUFFERS, BUFFERS_LOCK, LINK],
        Start => &[START, START_ON, SET_UP_WRITE],
        Halves => &[HALVES],
        Parts => &[HIT, LATER, PART_ASKED],
        Passes => &[PASSES, PASSES_EFFECT_READ, PASSES_TARGET_READ],
        Requests => &[REQUESTS, REQUESTS_AGAIN],
        Points => &[POINTS, POINTS_CAMERAS],
        Listeners => &[FIRST_LIST, FIRST_END, SECOND_LIST, SECOND_END],
        Tests => &[TESTS],
        Shadow => &[SHADOW, SHADOW_COPIED],
        Scripts => &[SCRIPTS],
    }
}

/// The five bytes of a call.
fn five(code: Code) -> [u8; 5] {
    code.1[..5].try_into().expect("a call has five bytes")
}

/// Changes a guard's places in the image at `base`.
///
/// # Safety
/// The title's image of [`BUILD`] is mapped at `base`, [`places`] are as named, and no title code runs yet.
unsafe fn place(guard: Guard, base: usize) -> Result<(), DetourError> {
    let at = |code: Code| base + code.0;
    let count = count_at(guard);
    // SAFETY: by the contract. Each stub does what stood in its place, or goes on where its comment says, and changes no register
    // that is read there; each function has the signature of the one it stands in for.
    unsafe {
        match guard {
            Mixer => larp_loader::call_stub(at(MIXER), MIXER.1, &leave_if_equal(count, MIXER_OUT.0 - (MIXER.0 + 5))),
            Events => larp_loader::call_stub(at(EVENTS), EVENTS.1, &mask_of_64(count)),
            Pool => larp_loader::patch(at(POOL), POOL.1, &POOL_NEW),
            Frames => larp_loader::call_stub(at(FRAMES), FRAMES.1, &go_on(count, back(FRAMES, FRAMES_OUT.0))),
            Types => larp_loader::call_site(at(TYPES), &five(TYPES), type_of as *const () as usize),
            Buffers => {
                larp_loader::patch(at(LINK), LINK.1, &LINK_NEW)?;
                larp_loader::detour(at(BUFFERS), BUFFERS.1, &[], ensure as *const () as usize, &ENSURE)
            }
            Start => {
                let end = &SET_UP_WRITE.1[..7];
                larp_loader::call_stub(at(SET_UP_WRITE), end, &set_up_whole(base + STARTS))?;
                larp_loader::call_stub(at(START), START.1, &wait_for_pools(base + ADDRESSES, pools_are_there as *const () as usize))
            }
            Halves => larp_loader::call_site(at(HALVES), &five(HALVES), bone as *const () as usize),
            Parts => {
                larp_loader::detour(at(HIT), HIT.1, &[], hit as *const () as usize, &HIT_WAS)?;
                larp_loader::detour(at(LATER), LATER.1, &[], later as *const () as usize, &LATER_WAS)
            }
            Passes => larp_loader::detour(at(PASSES), PASSES.1, &[], states as *const () as usize, &STATES_WAS),
            Requests => larp_loader::call_stub(at(REQUESTS), REQUESTS.1, &look_again(count, back(REQUESTS, REQUESTS_AGAIN.0))),
            Points => larp_loader::detour(at(POINTS), POINTS.1, &[], update as *const () as usize, &UPDATE_WAS),
            Listeners => {
                for (list, end) in [(FIRST_LIST, FIRST_END), (SECOND_LIST, SECOND_END)] {
                    larp_loader::call_stub(at(list), list.1, &still_its_own(list.1[3], count, back(list, end.0)))?;
                }
                Ok(())
            }
            Tests => larp_loader::patch(at(TESTS), TESTS.1, &TESTS_NEW),
            Shadow => larp_loader::call_stub(at(SHADOW), SHADOW.1, &as_it_is_now(base + SHADOW_NOW, count)),
            Scripts => larp_loader::call_site(at(SCRIPTS), &five(SCRIPTS), collect as *const () as usize),
        }
    }
}

/// From behind the call that a stub is entered by, at `code`, to `to`.
fn back(code: Code, to: usize) -> usize {
    to.wrapping_sub(code.0 + 5)
}

/// Which guards `LARP_GUARDS` leaves out: all for `0`, else those named with a minus.
fn left_out(value: Option<&str>) -> Result<Vec<Guard>, String> {
    let text = value.unwrap_or_default().trim().to_ascii_lowercase();
    match text.as_str() {
        "" | "1" | "on" => return Ok(Vec::new()),
        "0" | "off" => return Ok(GUARDS.map(|(guard, _)| guard).to_vec()),
        _ => {}
    }
    text.split(',')
        .map(|word| {
            let named = word.trim().strip_prefix('-').and_then(|name| GUARDS.iter().find(|(_, known)| *known == name));
            named.map(|&(guard, _)| guard).ok_or_else(|| word.trim().to_owned())
        })
        .collect()
}

/// # Safety
/// `base` is the mapped title image, and no title code runs yet.
pub unsafe fn install(hash: &str, base: usize) {
    if !hash.eq_ignore_ascii_case(BUILD) {
        tracing::warn!("guards: another build of the title; its own faults stay");
        return;
    }
    let out = left_out(std::env::var("LARP_GUARDS").ok().as_deref()).unwrap_or_else(|word| {
        tracing::warn!("LARP_GUARDS: '{word}' is not 0 or the name of a guard with a minus; all are on");
        Vec::new()
    });
    BASE.store(base, Release);
    let mut placed = Vec::new();
    for (guard, name) in GUARDS {
        if out.contains(&guard) {
            continue;
        }
        // SAFETY: the image of this build is mapped at `base`; the bytes of each place are read.
        let other = places(guard).iter().find(|(at, code)| unsafe { std::slice::from_raw_parts((base + at) as *const u8, code.len()) } != *code);
        if let Some((at, _)) = other {
            tracing::warn!("guards: {name}: other code at title+{at:#x}; it stays the title's");
            continue;
        }
        // SAFETY: the places were compared just now; by this function's contract no title code runs yet.
        match unsafe { place(guard, base) } {
            Ok(()) => placed.push(name),
            Err(e) => tracing::warn!("guards: {name}: not placed: {e}"),
        }
    }
    tracing::info!("guards: {} of {} faults of the title's answered: {} (LARP_GUARDS)", placed.len(), GUARDS.len(), placed.join(" "));
    if !placed.is_empty() {
        larp_gpu::threadset::each_step(line);
    }
}

/// Every 5 s of play, where there is something new.
fn line() {
    static LAST: AtomicU64 = AtomicU64::new(0);
    let counts = ACTED.each_ref().map(|n| n.load(Relaxed));
    let all = counts.iter().sum();
    if LAST.swap(all, Relaxed) != all {
        let said: Vec<String> = GUARDS.iter().zip(counts).filter(|(_, n)| *n > 0).map(|((_, name), n)| format!("{name}={n}")).collect();
        tracing::warn!("c3ehook guards: answered {}, each a crash or a freeze of the title's without this", said.join(" "));
    }
}

// ---- What the stubs do ----------------------------------------------------------------------------------------------------------

/// `lock inc qword [count]`, with every register as it was. The flags change.
fn counted(code: &mut Vec<u8>, count: usize) {
    code.push(0x50); // push rax
    code.extend([0x48, 0xB8]); // mov rax, count
    code.extend((count as u64).to_le_bytes());
    code.extend([0xF0, 0x48, 0xFF, 0x00]); // lock inc qword [rax]
    code.push(0x58); // pop rax
}

/// `add qword [rsp], by; ret`: on, `by` bytes from where the call that came here returns to.
fn moved_on(code: &mut Vec<u8>, by: usize) {
    code.extend([0x48, 0x81, 0x04, 0x24]);
    code.extend(i32::try_from(by as isize).expect("within the title's image").to_le_bytes());
    code.push(0xC3);
}

/// In place of a `jz`: on as without it, or counted and to the other way out.
fn leave_if_equal(count: usize, by: usize) -> Vec<u8> {
    let mut code = vec![0x74, 0x01, 0xC3]; // jz +1; ret
    counted(&mut code, count);
    moved_on(&mut code, by);
    code
}

fn go_on(count: usize, by: usize) -> Vec<u8> {
    let mut code = Vec::new();
    counted(&mut code, count);
    moved_on(&mut code, by);
    code
}

/// rdx: all bits but number cl. Counted for the numbers that the title's mask gets wrong.
fn mask_of_64(count: usize) -> Vec<u8> {
    let mut code = vec![0x48, 0xC7, 0xC2, 0xFE, 0xFF, 0xFF, 0xFF, 0x48, 0xD3, 0xC2]; // mov rdx, -2; rol rdx, cl
    code.extend([0x83, 0xF9, 31, 0x73, 0x01, 0xC3]); // cmp ecx, 31; jae +1; ret
    counted(&mut code, count);
    code.push(0xC3);
    code
}

/// [`START`] as it was, but where the pools are not set up yet, once `waited` returned, which gives back what it got third: r8. The
/// title sets rax again behind it and has rdx at nought; nothing there reads another register that a call may change.
fn wait_for_pools(addresses: usize, waited: usize) -> Vec<u8> {
    let mut code = vec![0x48, 0xBE]; // mov rsi, addresses
    code.extend((addresses as u64).to_le_bytes());
    code.extend([0x80, 0xBE]); // cmp byte [rsi + (SET_UP - ADDRESSES)], 0
    code.extend((SET_UP as i32 - ADDRESSES as i32).to_le_bytes());
    code.extend([0, 0x75, 24]); // jne +24
    code.extend([0x48, 0x83, 0xEC, 0x28, 0x48, 0xB8]); // sub rsp, 28h; mov rax, waited
    code.extend((waited as u64).to_le_bytes());
    code.extend([0xFF, 0xD0, 0x48, 0x83, 0xC4, 0x28, 0x49, 0x90, 0x31, 0xD2]); // call rax; add rsp, 28h; xchg r8, rax; xor edx, edx
    code.extend([0x48, 0x8D, 0x4E, (OFFSETS as isize - ADDRESSES as isize) as u8, 0xC3]); // lea rcx, [rsi-70h]; ret
    code
}

/// The set-up's last write, with the first pool's address before it. (Moves alone: the flags stay, and nothing reads this rax.)
fn set_up_whole(starts: usize) -> Vec<u8> {
    let mut code = vec![0x48, 0xB8]; // mov rax, starts
    code.extend((starts as u64).to_le_bytes());
    code.extend([0xFF, 0x30, 0x8F, 0x80]); // push qword [rax]; pop qword [rax + (ADDRESSES - STARTS)]
    code.extend(((ADDRESSES - STARTS) as u32).to_le_bytes());
    code.extend([0xC6, 0x40, (SET_UP as isize - STARTS as isize) as u8, 1, 0xC3]); // mov byte [rax-10h], 1; ret
    code
}

/// The request's event (rdi+10h) into rax as it was, or, where it is gone, back to the loop's look at the same request.
fn look_again(count: usize, by: usize) -> Vec<u8> {
    let mut code = REQUESTS.1.to_vec();
    code.extend([0x48, 0x85, 0xC0, 0x74, 0x01, 0xC3]); // test rax, rax; jz +1; ret
    counted(&mut code, count);
    moved_on(&mut code, by);
    code
}

/// `mov r8d, [rcx+at]; test r8d, r8d` while the entry (rdx) still names the list (rcx); else on to the function's end.
fn still_its_own(at: u8, count: usize, by: usize) -> Vec<u8> {
    let mut code = vec![0x48, 0x39, 0x4A, 0x08, 0x75, 0x08]; // cmp [rdx+8], rcx; jne +8
    code.extend([0x44, 0x8B, 0x41, at, 0x45, 0x85, 0xC0, 0xC3]); // mov r8d, [rcx+at]; test r8d, r8d; ret
    counted(&mut code, count);
    moved_on(&mut code, by);
    code
}

/// rcx: what stands at `now`, counted where the copy (rsi+49E0h) is another. (rax is read by nothing after it.)
fn as_it_is_now(now: usize, count: usize) -> Vec<u8> {
    let mut code = vec![0x48, 0xB8]; // mov rax, now
    code.extend((now as u64).to_le_bytes());
    code.extend([0x48, 0x8B, 0x08]); // mov rcx, [rax]
    code.extend([0x48, 0x3B, 0x8E, 0xE0, 0x49, 0, 0, 0x75, 0x01, 0xC3]); // cmp rcx, [rsi+49E0h]; jne +1; ret
    counted(&mut code, count);
    code.push(0xC3);
    code
}

// ---- What stands in for the title's functions ------------------------------------------------------------------------------------

/// The value of type `T` at `at`.
///
/// # Safety
/// `at` is mapped and holds one.
unsafe fn read<T: Copy>(at: usize) -> T {
    // SAFETY: by the contract.
    unsafe { (at as *const T).read_unaligned() }
}

/// The function at `title+at`.
fn title(at: usize) -> usize {
    BASE.load(Acquire) + at
}

/// The title's third search for a file of an archive.
extern "system" fn type_of(archive: usize, file: u32) -> *const u8 {
    // SAFETY: the function that the call named, with its own arguments.
    let search: extern "system" fn(usize, u32) -> *const u8 = unsafe { std::mem::transmute(title(TYPES_SEARCH)) };
    or_none(search(archive, file))
}

/// `found`, or a record whose type (+0xE) is 255.
fn or_none(found: *const u8) -> *const u8 {
    static NONE: [u8; 16] = [0xFF; 16];
    if !found.is_null() {
        return found;
    }
    acted(Types);
    NONE.as_ptr()
}

static ENSURE: AtomicUsize = AtomicUsize::new(0);

/// In place of title+0xBC0380. The lock is the ranges' own, which one thread may hold more than once; its parts take no other.
extern "system" fn ensure(this: usize, size: u32, slot: usize) -> usize {
    // SAFETY: the title's pair for its locks, the ranges' lock, and the function as it was with its own arguments.
    unsafe {
        let take: extern "system" fn(usize) = std::mem::transmute(title(TAKE));
        let give: extern "system" fn(usize) = std::mem::transmute(title(GIVE));
        let was: extern "system" fn(usize, u32, usize) -> usize = std::mem::transmute(ENSURE.load(Acquire));
        take(title(RANGES));
        let answer = was(this, size, slot);
        give(title(RANGES));
        answer
    }
}

/// How long an allocation waits for the pools at most: they are set up in the first second of a start.
const SET_UP_WAIT: Duration = Duration::from_secs(30);

/// Whether `set_up` is, `most` later at the latest.
fn is_set_up(set_up: &AtomicU8, most: Duration) -> bool {
    let began = Instant::now();
    while set_up.load(Acquire) == 0 {
        if began.elapsed() >= most {
            return false;
        }
        std::thread::sleep(Duration::from_millis(1));
    }
    true
}

/// Gives `keep` back once the frame pools are set up, for a search that came before.
extern "system" fn pools_are_there(_: usize, _: usize, keep: usize) -> usize {
    // SAFETY: the title's byte, which its set-up alone writes.
    if is_set_up(unsafe { &*(title(SET_UP) as *const AtomicU8) }, SET_UP_WAIT) {
        acted(Start);
    } else {
        tracing::error!("guards: the title's frame pools are not set up after {SET_UP_WAIT:?}: it finds no room and stops itself");
    }
    keep
}

/// In a skeleton: how many pieces, and their addresses; in a piece: how many bones.
const PIECES: usize = 0x14;
const FIRST_PIECE: usize = 0x18;
const BONES: usize = 0x6C;

/// A bone without a name (+0x1C).
static NO_BONE: [u8; 80] = [0; 80];

/// In place of the question for bone `number` of the half.
extern "system" fn bone(skeleton: usize, number: i32, whole: *mut u32) -> *const u8 {
    // SAFETY: the skeleton that the title asks, and its own variable, which its function clears first.
    unsafe {
        if !has_bone(skeleton, number) {
            acted(Halves);
            whole.write(0);
            return NO_BONE.as_ptr();
        }
        let was: extern "system" fn(usize, i32, *mut u32) -> *const u8 = std::mem::transmute(title(HALVES_BONE));
        was(skeleton, number, whole)
    }
}

/// # Safety
/// `skeleton` is nought or a skeleton of the title's.
unsafe fn has_bone(skeleton: usize, number: i32) -> bool {
    let Ok(mut left) = u32::try_from(number) else { return false };
    if skeleton == 0 {
        return false;
    }
    // SAFETY: by the contract: as many pieces as it says it has.
    unsafe {
        for piece in 0..usize::try_from(read::<i32>(skeleton + PIECES)).unwrap_or(0) {
            let bones = u32::from(read::<u16>(read::<usize>(skeleton + FIRST_PIECE + 8 * piece) + BONES));
            if left < bones {
                return true;
            }
            left -= bones;
        }
    }
    false
}

static HIT_WAS: AtomicUsize = AtomicUsize::new(0);
static LATER_WAS: AtomicUsize = AtomicUsize::new(0);
/// In a thing: its number and its kind; the part that remembers the last hit.
const NUMBER: usize = 0x9C;
const KIND: usize = 0xC0;
const LAST_HIT: u32 = 21;

/// In place of title+0x2B831E0.
extern "system" fn hit(thing: usize, flag: u8, how: usize) {
    // SAFETY: the thing the title is about to hit, and its function with its own arguments.
    unsafe {
        if has_part(thing) {
            let was: extern "system" fn(usize, u8, usize) = std::mem::transmute(HIT_WAS.load(Acquire));
            was(thing, flag, how);
        }
    }
}

/// In place of title+0x3BB31A0: what was kept for later begins with the thing.
extern "system" fn later(kept: usize) {
    // SAFETY: as in `hit`.
    unsafe {
        if has_part(read(kept)) {
            let was: extern "system" fn(usize) = std::mem::transmute(LATER_WAS.load(Acquire));
            was(kept);
        }
    }
}

/// Whether the thing has the part, asked for as the title does where it is missing.
///
/// # Safety
/// `thing` is one of the title's, on the thread that is about to use it.
unsafe fn has_part(thing: usize) -> bool {
    type Request = extern "system" fn(usize, usize, u32, u32, u8, u8, u8, u8, u32);
    // SAFETY: by the contract; the title's two functions, called as it calls them there.
    unsafe {
        let part: extern "system" fn(u32) -> usize = std::mem::transmute(title(PART));
        if part(read(thing + NUMBER)) != 0 {
            return true;
        }
        let request: Request = std::mem::transmute(title(PART_REQUEST));
        request(read(title(PART_MAKER)), thing, u32::from(read::<u16>(thing + KIND)), LAST_HIT, 1, 1, 1, 1, 5);
        let there = part(read(thing + NUMBER)) != 0;
        if !there {
            acted(Parts);
        }
        there
    }
}

static STATES_WAS: AtomicUsize = AtomicUsize::new(0);

/// In place of title+0x577D3C0.
extern "system" fn states() {
    // SAFETY: two pointers of the title's image, and its function, which takes nothing.
    unsafe {
        if read::<usize>(title(PASSES_EFFECT)) == 0 || read::<usize>(title(PASSES_TARGET)) == 0 {
            return acted(Passes);
        }
        let was: extern "system" fn() = std::mem::transmute(STATES_WAS.load(Acquire));
        was();
    }
}

static UPDATE_WAS: AtomicUsize = AtomicUsize::new(0);
/// The reader's room, in distances. In a thing: how many points, and where; a point: a position and a scale.
const ROOM: u32 = 256;
const POINT_COUNT: usize = 0x4CC;
const POINT_LIST: usize = 0x4D0;
const POINT: usize = 32;

/// In place of title+0x3D43BD0.
extern "system" fn update(thing: usize) -> u64 {
    // SAFETY: a number of the title's image; the thing whose points the title is about to read and empty, on the same thread.
    unsafe {
        if cut(thing, most_points(read(title(CAMERAS)))) {
            acted(Points);
        }
        let was: extern "system" fn(usize) -> u64 = std::mem::transmute(UPDATE_WAS.load(Acquire));
        was(thing)
    }
}

/// The points that fit beside the thing itself: one distance each for every camera, two at least.
fn most_points(cameras: u32) -> u32 {
    (ROOM / cameras.saturating_add(1).max(2)).saturating_sub(1)
}

/// Lets the oldest points past `most` go.
///
/// # Safety
/// `thing` has its count of points at its list, and nobody else uses them now.
unsafe fn cut(thing: usize, most: u32) -> bool {
    // SAFETY: by the contract; the points kept lie in the list.
    unsafe {
        let count: u32 = read(thing + POINT_COUNT);
        if count <= most {
            return false;
        }
        let list: usize = read(thing + POINT_LIST);
        std::ptr::copy((list + (count - most) as usize * POINT) as *const u8, list as *mut u8, most as usize * POINT);
        ((thing + POINT_COUNT) as *mut u32).write_unaligned(most);
    }
    true
}

/// Things that make new ones at their end must not hold the session's end up.
const COLLECTIONS: u32 = 64;

/// In place of the one collection; the title does not look at the answer there.
extern "system" fn collect() -> u8 {
    // SAFETY: the function that the call named; it takes nothing.
    let once: extern "system" fn() -> u8 = unsafe { std::mem::transmute(title(SCRIPTS_COLLECT)) };
    if some_left(until_none(|| once() != 0)) {
        acted(Scripts);
    }
    0
}

/// Whether the title's one collection would have left things there, by how often [`until_none`] ran: the last time finds nothing.
fn some_left(ran: u32) -> bool {
    ran > 2
}

/// Runs `collect` until it had nothing to do; how many times it ran.
fn until_none(mut collect: impl FnMut() -> bool) -> u32 {
    let mut ran = 1;
    while collect() && ran < COLLECTIONS {
        ran += 1;
    }
    ran
}

#[cfg(test)]
mod tests;
