//! C3RAW (docs/topics/ray-reconstruction.md "Raw reflections"): the title's side of raw
//! reflections (`larp_gpu::rrraw`): what its render code is told so that it traces what Ray
//! Reconstruction wants and denoises nothing itself. Asked anew each frame, so that the title has
//! its own filters back in the frame after Ray Reconstruction no longer answers.
//!
//! In the retail build (image addresses):
//!
//! - its frame function 0x14022aee0 decides whether the reflections' history is there: it is not
//!   where the call at 0x14022aef9 says so or the byte at 0x146b4e038 is set. The title then runs
//!   the resolve of a first frame, which takes no history. [`before`] runs ahead of that call,
//!   asks the layer ([`larp_gpu::rrraw::title_frame`]) and sets the byte in each frame with raw
//!   reflections and in the one after the last;
//! - the byte at 0x146b4df58 (one store, 0x1415eb674) has its reflections brought to the
//!   render's size from half of it, the dword at 0x146b4e030 (one store, 0x141eed73e) is the
//!   number of its spatial filter: both are 0 with raw reflections, and the title's own value is
//!   kept beside them. C3LIGHT: where rough ground shows the title's own resolve (`titles_filters`) the second and the history
//!   stay the title's;
//! - that byte is a setting of its own (1 in the image): the choice of the resolves' programs
//!   (0x1404d6570) reads it and never the textures' size. So it stays 0 as long as the textures
//!   have the render's size, in the frames without raw reflections too, or the title fills in
//!   from every other pixel of a picture that has them all (c3raw5: stripes and coloured dots on
//!   the floor, the glass and the tiles). The title then runs its resolve for whole pictures;
//! - the compare at 0x143592869 says whether a surface's rays try the screen first
//!   (`CS_RayPrePass_Opaque_SSR`): not with raw reflections;
//! - the rows of its quality table at 0x146b4d780, d880 and d980 hold three dwords, by which the
//!   sides of its reflections' three textures are halved (1, 1, 1; `ultra`'s row, da80, has 0,
//!   0, 0). They are read where its targets are made, so [`size`] writes them ahead of that. C3NIGHT: `ultra`'s row
//!   halves them too: whole ones cost rays, leave Ray Reconstruction without its hit
//!   distance where the title filters them, and it would read them as half ones (the byte above).
//!
//! C3LIGHT: **back at half the size its lists of tiles are two again** ([`lists`]). For each layer (opaque, glass, water) the title
//! sorts the screen's tiles into two lists: 0x14876e680 for its resolve, 0x14876e640 for the pass that brings that to the render's
//! size (each with a view, 0x14876e6a0 and 0x14876e660). Where the textures are whole there is no second pass, and at 0x141eece61
//! it makes the second list *the same buffer* as the first. A console never goes back. Here it does, at a frame reset, where
//! the title makes each buffer again in the object it had: both lists stay in one, each overwrites the other, and the tiles
//! that fall out keep what was in the memory: panes that blaze green, balconies without a reflection, until the game ends (c3light18
//! and 19; three buffers fewer in the pool). So ahead of a reset to half the second lists get back what they were before, or
//! nothing, for which the title makes new ones as at a start. `LARP_RR_LISTS=0` leaves them, a trial's `lists` wins over it.
//!
//! C3LIGHT: **its jitter is asked of us** ([`own_jitter`]) while Ray Reconstruction has an order of ours (`larp_gpu::jitter`): the title's
//! upscaler has a byte, 1 as it is made, that has it work out a series of its own in place of asking FidelityFX (0x1428ef574).
//!
//! Every site is compared byte for byte before the first is changed.
//!
//! Found by Beer for larp-more-better's raw reflections (GPL-3.0-or-later, `rrtitle.rs`), and
//! read again in the title's code here; the stubs are ours.

use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU32, AtomicU64, AtomicUsize, Ordering::Relaxed};
use std::sync::{Mutex, OnceLock};

use larp_gpu::trial;
use larp_loader::callhook::{Regs, redirect_call};

/// `call 0x14202e660` in the frame function, and what it calls.
const FRAME_CALL: usize = 0x22_AEF9;
const FRAME_CALL_BYTES: [u8; 5] = [0xe8, 0x62, 0x37, 0xe0, 0x01];
const FRAME_CALLS: usize = 0x202_E660;
/// The byte that says the reflections' history is gone.
const CUT: usize = 0x6B4_E038;
/// Whether the reflections are brought up from less than the render's size, and `seta [rip+..]`
/// into it.
const UPSCALE: usize = 0x6B4_DF58;
const UPSCALE_STORE: usize = 0x15E_B674;
const UPSCALE_STORE_BYTES: [u8; 7] = [0x0f, 0x97, 0x05, 0xdd, 0x28, 0x56, 0x05];
/// The number of the spatial filter, and `mov [rip+..], ecx` into it.
const SPATIAL: usize = 0x6B4_E030;
const SPATIAL_STORE: usize = 0x1EE_D73E;
const SPATIAL_STORE_BYTES: [u8; 6] = [0x89, 0x0d, 0xec, 0x08, 0xc6, 0x04];
/// `vmovss xmm0, [0x14ab4b8bc]; vucomiss xmm0, [0x145fc6ed8]; setnc al`: the screen first.
const SCREEN: usize = 0x359_2869;
const SCREEN_BYTES: [u8; 19] = [
    0xc5, 0xfa, 0x10, 0x05, 0x4b, 0x90, 0x5b, 0x07, 0xc5, 0xf8, 0x2e, 0x05, 0x5f, 0x46, 0xa3, 0x02, 0x0f, 0x93, 0xc0,
];
const SCREEN_VALUE: usize = 0xAB4_B8BC;
const SCREEN_LEAST: usize = 0x5FC_6ED8;
/// The quality table's rows of the reflections' size, `ultra`'s last.
const ROWS: [usize; 4] = [0x6B4_D780, 0x6B4_D880, 0x6B4_D980, 0x6B4_DA80];
const HALF: [u32; 3] = [1; 3];
const WHOLE: [u32; 3] = [0; 3];
/// C3LIGHT: where the title has the second list of tiles be the first (module comment):
/// `mov rax, [r13+first]; mov [r13+second], rax`, and the same for their views.
const ONE_LIST: usize = 0x1EE_CE61;
const ONE_LIST_BYTES: [u8; 58] = [
    0x48, 0x8d, 0x05, 0x18, 0x18, 0x88, 0x06, 0x48, 0x8d, 0x0d, 0xd1, 0x17, 0x88, 0x06, 0x48, 0x8d, 0x35, 0xea, 0x17, 0x88, 0x06, 0x48,
    0xbb, 0x00, 0x00, 0x00, 0x00, 0xff, 0xff, 0xff, 0xff, 0x49, 0x8b, 0x44, 0x05, 0x00, 0x49, 0x89, 0x44, 0x0d, 0x00, 0x48, 0x8d, 0x05,
    0x0f, 0x18, 0x88, 0x06, 0x49, 0x8b, 0x44, 0x05, 0x00, 0x49, 0x89, 0x44, 0x35, 0x00,
];
/// The layers' first and second lists: the buffers, and their views.
const FIRST: [usize; 2] = [0x876_E680, 0x876_E6A0];
const SECOND: [usize; 2] = [0x876_E640, 0x876_E660];

/// C3LIGHT: `cmp byte [rcx+0x149], 1` where the title takes its jitter: at 1 its own series, else what FidelityFX answers.
const JITTER: usize = 0x28E_F574;
const JITTER_BYTES: [u8; 7] = [0x80, 0xb9, 0x49, 0x01, 0x00, 0x00, 0x01];
const OWN_JITTER_AT: usize = 0x149;
/// Where the title keeps the upscaler it runs, and its FidelityFX one.
const UPSCALER: usize = 0x7B9_8478;
const FIDELITY: usize = 0x7B9_8E08;

/// What the stubs read and write, by the offsets in [`Shared`].
#[repr(C)]
struct Shared {
    /// The frame is one with raw reflections.
    raw: AtomicU8,
    /// The title's own values.
    upscale: AtomicU8,
    /// Nothing is brought up from half: the frame is raw, or `whole` says so.
    flat: AtomicU8,
    /// The reflections' textures have the render's size ([`size`]).
    whole: AtomicU8,
    spatial: AtomicU32,
    /// C3LIGHT: the frame is raw and none of the title's filters is kept (`larp_gpu::rrraw` `titles_filters`): no blur.
    bare: AtomicU8,
}
const BARE_AT: u8 = std::mem::offset_of!(Shared, bare) as u8;
const RAW_AT: u8 = std::mem::offset_of!(Shared, raw) as u8;
const FLAT_AT: u8 = std::mem::offset_of!(Shared, flat) as u8;
const UPSCALE_AT: u8 = std::mem::offset_of!(Shared, upscale) as u8;
const SPATIAL_AT: u8 = std::mem::offset_of!(Shared, spatial) as u8;
static SHARED: Shared = Shared {
    raw: AtomicU8::new(0),
    upscale: AtomicU8::new(0),
    flat: AtomicU8::new(0),
    whole: AtomicU8::new(0),
    spatial: AtomicU32::new(0),
    bare: AtomicU8::new(0),
};
/// The image's base, once every site is in place.
static BASE: AtomicUsize = AtomicUsize::new(0);

/// `mov rax, imm64` / `mov rcx, imm64`.
fn load(register: u8, value: usize) -> Vec<u8> {
    let mut code = vec![0x48, 0xb8 | register];
    code.extend((value as u64).to_le_bytes());
    code
}
const RAX: u8 = 0;
const RCX: u8 = 1;

/// In place of [`UPSCALE_STORE_BYTES`]: the title loads `ecx` next on every path, and its flags
/// are its next compare's.
fn upscale_stub(shared: usize, upscale: usize) -> Vec<u8> {
    let mut code = vec![0x0f, 0x97, 0xc1]; // seta cl
    code.push(0x50); // push rax
    code.extend(load(RAX, shared));
    code.extend([0x88, 0x48, UPSCALE_AT]); // mov [rax+upscale], cl
    code.extend([0x80, 0x78, FLAT_AT, 0x00]); // cmp byte [rax+flat], 0
    code.extend([0x74, 0x02, 0x31, 0xc9]); // je +2; xor ecx, ecx
    code.extend(load(RAX, upscale));
    code.extend([0x88, 0x08]); // mov [rax], cl
    code.extend([0x58, 0xc3]); // pop rax; ret
    code
}

/// In place of [`SPATIAL_STORE_BYTES`]: every register and the flags stay, a jump by them is next.
fn spatial_stub(shared: usize, spatial: usize) -> Vec<u8> {
    let mut code = vec![0x9c, 0x50, 0x51]; // pushfq; push rax; push rcx
    code.extend(load(RAX, shared));
    code.extend([0x89, 0x48, SPATIAL_AT]); // mov [rax+spatial], ecx
    code.extend([0x80, 0x78, BARE_AT, 0x00]); // cmp byte [rax+bare], 0
    code.extend([0x74, 0x02, 0x31, 0xc9]); // je +2; xor ecx, ecx
    code.extend(load(RAX, spatial));
    code.extend([0x89, 0x08]); // mov [rax], ecx
    code.extend([0x59, 0x58, 0x9d, 0xc3]); // pop rcx; pop rax; popfq; ret
    code
}

/// In place of [`SCREEN_BYTES`]: `xmm0` and `al` as they were made there, `al` 0 with raw
/// reflections; the title clears `ecx`, widens `al` and compares anew next.
fn screen_stub(shared: usize, base: usize, value: usize, least: usize) -> Vec<u8> {
    let mut code = load(RCX, base);
    code.extend([0xc5, 0xfa, 0x10, 0x81]); // vmovss xmm0, [rcx+value]
    code.extend((value as u32).to_le_bytes());
    code.extend([0xc5, 0xf8, 0x2e, 0x81]); // vucomiss xmm0, [rcx+least]
    code.extend((least as u32).to_le_bytes());
    code.extend([0x0f, 0x93, 0xc0]); // setnc al
    code.extend(load(RCX, shared));
    code.extend([0x80, 0x79, RAW_AT, 0x00]); // cmp byte [rcx+raw], 0
    code.extend([0x74, 0x02, 0x31, 0xc0, 0xc3]); // je +2; xor eax, eax; ret
    code
}

/// Ahead of the title's own ask for its reflections' history, once a frame.
unsafe extern "C" fn before(_: *mut Regs) {
    let base = BASE.load(Relaxed);
    if base == 0 {
        return;
    }
    own_jitter(base);
    let raw = larp_gpu::rrraw::title_frame();
    let Some(told) = SHARED.told(raw, larp_gpu::rrraw::titles_filters()) else { return };
    // SAFETY: globals of the title's in its mapped image, which it writes and reads as plain
    // values on this thread and its workers.
    unsafe {
        let cut = told.cut;
        // C3HUNT: cut on entering a different live combination, then isolate history from blur.
        #[cfg(feature = "monitors")]
        let cut = if raw {
            static LAST: AtomicU8 = AtomicU8::new(0xff);
            let parts = larp_gpu::rrraw::raw_parts();
            let now = parts.unwrap_or(0xff);
            LAST.swap(now, Relaxed) != now || parts.map_or(cut, |bits| bits & 4 == 0)
        } else {
            cut
        };
        if cut {
            ((base + CUT) as *mut u8).write_volatile(1);
        }
        ((base + UPSCALE) as *mut u8).write_volatile(told.upscale);
        ((base + SPATIAL) as *mut u32).write_volatile(told.spatial);
    }
}

/// C3LIGHT: whether the title works out its jitter by itself (module comment), told once a frame.
fn own_jitter(base: usize) {
    // SAFETY: globals of the title's in its mapped image; the byte is one the title sets as it makes the upscaler and then only reads.
    unsafe {
        if ((base + UPSCALER) as *const usize).read_volatile() == base + FIDELITY {
            ((base + FIDELITY + OWN_JITTER_AT) as *mut u8).write_volatile(u8::from(!larp_gpu::jitter::ours()));
        }
    }
}

/// What a frame of the title's is told.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Told {
    /// Its reflections' history is gone.
    cut: bool,
    upscale: u8,
    spatial: u32,
}

impl Shared {
    /// What the frame that begins is told, raw or not; nothing where the title has all of its own
    /// and had it in the frame before. C3LIGHT: a raw one that `keeps` the title's filters has its history but where the kind of
    /// frame changes, and its blur.
    fn told(&self, raw: bool, keeps: bool) -> Option<Told> {
        let flat = raw || self.whole.load(Relaxed) != 0;
        let bare = raw && !keeps;
        let was_raw = self.raw.swap(u8::from(raw), Relaxed) != 0;
        let was_bare = self.bare.swap(u8::from(bare), Relaxed) != 0;
        let was_flat = self.flat.swap(u8::from(flat), Relaxed) != 0;
        (flat || was_flat).then(|| Told {
            cut: bare || was_bare || raw != was_raw,
            upscale: if flat { 0 } else { self.upscale.load(Relaxed) },
            spatial: if bare { 0 } else { self.spatial.load(Relaxed) },
        })
    }
}

/// The reflections' size from the title's next making of its targets on: the render's own (`true`)
/// or half of it, at every level of the light.
fn size(whole: bool) {
    let base = BASE.load(Relaxed);
    if base == 0 {
        return;
    }
    SHARED.whole.store(u8::from(whole), Relaxed);
    lists(base, whole); // C3LIGHT
    let (from, to) = if whole { (HALF, WHOLE) } else { (WHOLE, HALF) };
    for row in ROWS {
        let at = (base + row) as *mut [u32; 3];
        // SAFETY: the title's table in its mapped, writable image, read where its targets are
        // made: after this, on the thread that calls it.
        unsafe {
            if at.read_volatile() == from {
                at.write_volatile(to);
            }
        }
    }
}

/// C3LIGHT: a list of tiles, its buffer and its view; the lists of the three layers.
type List = [usize; 2];
type Lists = [List; 3];

/// The second lists the title had before its textures were whole. It lets go of them without ending them: they stay in its pool.
static KEPT: Mutex<Lists> = Mutex::new([[0; 2]; 3]);
/// Second lists made two again since the start: with what the title had, and with nothing.
static PARTED: [AtomicU64; 2] = [const { AtomicU64::new(0) }; 2];
/// The textures were whole in this run.
static EVER_WHOLE: AtomicBool = AtomicBool::new(false);

fn lists_apart() -> bool {
    static OWN: OnceLock<bool> = OnceLock::new();
    let own = *OWN.get_or_init(|| !std::env::var("LARP_RR_LISTS").is_ok_and(|v| matches!(v.trim(), "0" | "off")));
    trial::on(trial::Name::Lists, own)
}

/// How many second lists are the first one's buffer.
fn as_one(first: &Lists, second: &Lists) -> usize {
    first.iter().zip(second).filter(|(first, second)| second[0] != 0 && second[0] == first[0]).count()
}

/// Ahead of the title's next making of its targets, `whole` or half: the `second` lists of their own are `kept` before they are
/// whole, and those that are the `first` one's are what was kept, or none, before they are half. How many of each.
fn part(whole: bool, first: &Lists, second: &mut Lists, kept: &mut Lists) -> [u64; 2] {
    let mut parted = [0; 2];
    for ((first, second), kept) in first.iter().zip(second).zip(kept) {
        let one = second[0] != 0 && second[0] == first[0];
        if whole && !one && second[0] != 0 {
            *kept = *second;
        } else if !whole && one {
            *second = std::mem::take(kept);
            parted[usize::from(second[0] == 0)] += 1;
        }
    }
    parted
}

fn lists_at(base: usize, at: [usize; 2]) -> [[*mut usize; 2]; 3] {
    std::array::from_fn(|layer| at.map(|rva| (base + rva + layer * size_of::<usize>()) as *mut usize))
}

fn lists_now(base: usize, at: [usize; 2]) -> Lists {
    // SAFETY: the title's globals in its mapped image, pointers it writes whole.
    lists_at(base, at).map(|list| list.map(|p| unsafe { p.read_volatile() }))
}

/// The second lists of tiles, ahead of the title's making of its targets (module comment).
fn lists(base: usize, whole: bool) {
    if whole {
        EVER_WHOLE.store(true, Relaxed);
    }
    if !lists_apart() {
        return;
    }
    let mut second = lists_now(base, SECOND);
    let was = second;
    let parted = part(whole, &lists_now(base, FIRST), &mut second, &mut KEPT.lock().unwrap_or_else(|e| e.into_inner()));
    if second == was {
        return;
    }
    for (at, list) in lists_at(base, SECOND).into_iter().zip(second) {
        for (at, value) in at.into_iter().zip(list) {
            // SAFETY: as in `lists_now`; on the thread that runs the title's frame reset, before its callback that makes these buffers
            // again. It takes none for a start's, and one of its own as it was.
            unsafe { at.write_volatile(value) };
        }
    }
    for (all, now) in PARTED.iter().zip(parted) {
        all.fetch_add(now, Relaxed);
    }
    tracing::info!(
        "raw reflections: the title's lists of tiles are two a layer again: {} it had before, {} it makes anew",
        parted[0],
        parted[1]
    );
}

/// The counts of [`lists`], every 5 s once the textures were whole: `one` is right at 3 while they are, at 0 after.
fn lists_line() {
    let base = BASE.load(Relaxed);
    if base == 0 || !EVER_WHOLE.load(Relaxed) {
        return;
    }
    let (first, second) = (lists_now(base, FIRST), lists_now(base, SECOND));
    let whole = SHARED.whole.load(Relaxed) != 0;
    let (one, right) = (as_one(&first, &second), if whole { 3 } else { 0 });
    let made = first.iter().chain(&second).all(|list| list[0] != 0);
    tracing::info!(
        "rr lists: on={} whole={} one={one} had={} anew={} check={}",
        u8::from(lists_apart()),
        u8::from(whole),
        PARTED[0].load(Relaxed),
        PARTED[1].load(Relaxed),
        if !made {
            "being made"
        } else if one == right {
            "ok"
        } else {
            "BAD"
        }
    );
}

/// Whether the image at `base` has the retail build's bytes at every site.
fn known(base: usize) -> Result<(), String> {
    let rows = HALF.map(u32::to_le_bytes).concat();
    let best = WHOLE.map(u32::to_le_bytes).concat();
    let sites: [(usize, &[u8]); 10] = [
        (FRAME_CALL, &FRAME_CALL_BYTES),
        (UPSCALE_STORE, &UPSCALE_STORE_BYTES),
        (SPATIAL_STORE, &SPATIAL_STORE_BYTES),
        (SCREEN, &SCREEN_BYTES),
        (ONE_LIST, &ONE_LIST_BYTES),
        (JITTER, &JITTER_BYTES),
        (ROWS[0], &rows),
        (ROWS[1], &rows),
        (ROWS[2], &rows),
        (ROWS[3], &best),
    ];
    let size = crate::gametime::image_size(base);
    if size < SCREEN_VALUE + 4 {
        return Err("the image is not the retail build's".to_owned());
    }
    for (at, bytes) in sites {
        // SAFETY: inside the mapped image, by its size.
        let there = unsafe { std::slice::from_raw_parts((base + at) as *const u8, bytes.len()) };
        if there != bytes {
            return Err(format!("the bytes at title+{at:#x} are {there:02x?}, not {bytes:02x?}"));
        }
    }
    Ok(())
}

/// C3NIGHT: whether the title makes its reflections whole at `ultra` of its own: only where its side is not placed.
pub(crate) fn whole_at_best() -> bool {
    BASE.load(Relaxed) == 0
}

/// Places the title's side in the image at `base`, before the title runs. `LARP_RR_RAW_TITLE=off`
/// leaves its code alone, and with it raw reflections out of the run.
pub fn install(base: usize) {
    if std::env::var("LARP_RR_RAW_TITLE").is_ok_and(|v| matches!(v.trim(), "0" | "off")) {
        return larp_gpu::rrraw::arm(Err("LARP_RR_RAW_TITLE=off".to_owned()));
    }
    let placed = known(base).and_then(|()| place(base));
    if placed.is_ok() {
        // SAFETY: the title's globals, as in `before`; it does not run yet.
        unsafe {
            SHARED.upscale.store(((base + UPSCALE) as *const u8).read_volatile(), Relaxed);
            SHARED.spatial.store(((base + SPATIAL) as *const u32).read_volatile(), Relaxed);
        }
        BASE.store(base, Relaxed);
        size(false);
        larp_gpu::threadset::each_step(lists_line); // C3LIGHT
        tracing::info!(
            "raw reflections: the title's side is placed (its frame's call at title+{FRAME_CALL:#x}, the stores at \
             +{UPSCALE_STORE:#x} and +{SPATIAL_STORE:#x}, the compare at +{SCREEN:#x})"
        );
    }
    larp_gpu::rrraw::arm(placed.map(|()| size as fn(bool)));
}

fn place(base: usize) -> Result<(), String> {
    let shared = std::ptr::from_ref(&SHARED) as usize;
    let stubs: [(usize, &[u8], Vec<u8>); 3] = [
        (UPSCALE_STORE, &UPSCALE_STORE_BYTES, upscale_stub(shared, base + UPSCALE)),
        (SPATIAL_STORE, &SPATIAL_STORE_BYTES, spatial_stub(shared, base + SPATIAL)),
        (SCREEN, &SCREEN_BYTES, screen_stub(shared, base, SCREEN_VALUE, SCREEN_LEAST)),
    ];
    for (at, old, stub) in &stubs {
        // SAFETY: the title's code, not running yet, compared by `known`: whole instructions no
        // branch enters but at their first, and each stub leaves what the code after them needs.
        unsafe { larp_loader::call_stub(base + at, old, stub) }.map_err(|e| format!("title+{at:#x}: {e}"))?;
    }
    // (Last: while it is not there nothing sets `raw`, and the stubs do as the title's code did.)
    // SAFETY: as above; the callback takes no register of the title's.
    unsafe { redirect_call(base + FRAME_CALL, base + FRAME_CALLS, before) }.map_err(|e| format!("title+{FRAME_CALL:#x}: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::arch::naked_asm;

    /// The code in memory a test can run.
    fn run_from(code: &[u8]) -> usize {
        use windows_sys::Win32::System::Memory::{MEM_COMMIT, MEM_RESERVE, PAGE_EXECUTE_READWRITE, VirtualAlloc};
        // SAFETY: a page of the test's own, kept until it ends.
        unsafe {
            let at = VirtualAlloc(std::ptr::null(), 4096, MEM_COMMIT | MEM_RESERVE, PAGE_EXECUTE_READWRITE).cast::<u8>();
            assert!(!at.is_null());
            std::ptr::copy_nonoverlapping(code.as_ptr(), at, code.len());
            at as usize
        }
    }

    /// Calls `stub` with `ecx` and the flags of `a` compared with `b`: `rax` after it, `rcx` after
    /// it, and whether `a` was above `b` by the flags after it.
    #[unsafe(naked)]
    unsafe extern "sysv64" fn call(_stub: usize, _ecx: u64, _a: u64, _b: u64, _out: *mut [u64; 3]) {
        naked_asm!(
            "push rbx",
            "mov rbx, r8",
            "mov r9, rcx",
            "mov rcx, rsi",
            "mov eax, 0x1234",
            "cmp rdx, r9",
            "call rdi",
            "mov [rbx], rax",
            "mov [rbx + 8], rcx",
            "seta al",
            "movzx eax, al",
            "mov [rbx + 16], rax",
            "pop rbx",
            "ret",
        )
    }

    fn shared(raw: u8) -> Box<Shared> {
        Box::new(Shared {
            raw: AtomicU8::new(raw),
            upscale: AtomicU8::new(7),
            flat: AtomicU8::new(raw),
            whole: AtomicU8::new(0),
            spatial: AtomicU32::new(7),
            bare: AtomicU8::new(raw),
        })
    }

    #[test]
    fn nothing_is_brought_up_from_half_while_the_textures_are_whole() {
        let s = shared(0);
        let own = Told { cut: false, upscale: 7, spatial: 7 };
        let raw = Told { cut: true, upscale: 0, spatial: 0 };
        assert_eq!(s.told(false, false), None, "the title has all of its own");
        assert_eq!([s.told(true, false), s.told(true, false)], [Some(raw); 2]);
        assert_eq!(s.told(false, false), Some(Told { cut: true, ..own }), "the frame after the last raw one");
        assert_eq!(s.told(false, false), None);
        s.whole.store(1, Relaxed);
        let plain = Told { upscale: 0, ..own };
        assert_eq!([s.told(false, false), s.told(false, false)], [Some(plain); 2], "its filters, on whole pictures");
        assert_eq!(s.flat.load(Relaxed), 1, "and its own store of the byte gives 0 (the stub)");
        assert_eq!(s.told(true, false), Some(raw));
        assert_eq!(s.told(false, false), Some(Told { cut: true, ..plain }));
        s.whole.store(0, Relaxed);
        assert_eq!([s.told(false, false), s.told(false, false)], [Some(own), None], "back at half");
    }

    /// C3LIGHT: with the title's filters kept the history goes only where the kind of frame changes.
    #[test]
    fn a_raw_frame_that_keeps_the_titles_filters_has_their_history() {
        let s = shared(0);
        let kept = Told { cut: false, upscale: 0, spatial: 7 };
        let cut = Told { cut: true, ..kept };
        let bare = Told { cut: true, upscale: 0, spatial: 0 };
        assert_eq!([s.told(true, true), s.told(true, true), s.told(true, true)], [Some(cut), Some(kept), Some(kept)]);
        assert_eq!((s.raw.load(Relaxed), s.bare.load(Relaxed)), (1, 0), "the screen is still not tried, the blur runs");
        assert_eq!([s.told(true, false), s.told(true, false)], [Some(bare); 2], "switched off");
        assert_eq!([s.told(true, true), s.told(true, true)], [Some(cut), Some(kept)], "and on again");
        assert_eq!(s.told(false, true), Some(Told { cut: true, upscale: 7, spatial: 7 }));
        assert_eq!(s.told(false, true), None);
    }

    /// C3LIGHT: the title's own making of its targets, as at 0x141eecdd8: whole, the second list is the first; half, it makes each
    /// again in the object it is given, or a new one.
    fn title_makes(whole: bool, first: &mut Lists, second: &mut Lists, next: &mut usize) {
        let own: &mut [List] = if whole { &mut [] } else { &mut second[..] };
        for list in first.iter_mut().chain(own).filter(|list| list[0] == 0) {
            *next += 1;
            *list = [*next, *next + 1000];
        }
        if whole {
            *second = *first;
        }
    }

    #[test]
    fn each_layer_has_two_lists_whenever_the_textures_are_half() {
        // (By the size at the start and at each reset after it.)
        for sizes in [&[false, false, true, true, false, false, true, false][..], &[true, false, true, true, false], &[true, true, false]] {
            let (mut first, mut second, mut kept) = (Lists::default(), Lists::default(), Lists::default());
            let mut next = 0;
            let mut parted = [0; 2];
            for &whole in sizes {
                let now = part(whole, &first, &mut second, &mut kept);
                parted = [parted[0] + now[0], parted[1] + now[1]];
                title_makes(whole, &mut first, &mut second, &mut next);
                assert_eq!(as_one(&first, &second), if whole { 3 } else { 0 }, "{sizes:?}");
            }
            assert_eq!(parted[1], if sizes[0] { 3 } else { 0 }, "new ones only where there were none before: {sizes:?}");
            assert_eq!(next, 6, "nothing more is made with each change: {sizes:?}");
        }
    }

    #[test]
    fn without_the_change_the_lists_stay_one() {
        let (mut first, mut second, mut next) = (Lists::default(), Lists::default(), 0);
        for (whole, one) in [(false, 0), (true, 3), (false, 3), (false, 3)] {
            title_makes(whole, &mut first, &mut second, &mut next);
            assert_eq!(as_one(&first, &second), one, "the fault: nothing of the title's heals it");
        }
    }

    /// The place's instructions name the lists' own addresses.
    #[test]
    fn the_place_where_the_lists_become_one_is_of_these_lists() {
        for (at, list) in [(0, FIRST[0]), (7, SECOND[0]), (14, SECOND[1]), (41, FIRST[1])] {
            let rel = i32::from_le_bytes(ONE_LIST_BYTES[at + 3..at + 7].try_into().unwrap());
            assert_eq!((ONE_LIST + at + 7).wrapping_add_signed(rel as isize), list, "{at}");
        }
    }

    #[test]
    fn the_jitters_place_reads_the_byte_that_is_written() {
        assert_eq!(u32::from_le_bytes(JITTER_BYTES[2..6].try_into().unwrap()) as usize, OWN_JITTER_AT);
    }

    #[test]
    fn the_stubs_store_the_titles_values_or_none() {
        for raw in [0u8, 1] {
            let s = shared(raw);
            let at = std::ptr::from_ref(&*s) as usize;
            for (a, b) in [(2u64, 1u64), (1, 2)] {
                let above = u64::from(a > b);
                let mut byte = 9u8;
                let stub = upscale_stub(at, std::ptr::from_mut(&mut byte) as usize);
                assert!(stub.len() <= 48);
                let mut out = [0u64; 3];
                // SAFETY: the stub's own contract.
                unsafe { call(run_from(&stub), 0xffff_ffff, a, b, &mut out) };
                // SAFETY: written by the stub.
                let byte = unsafe { std::ptr::from_ref(&byte).read_volatile() };
                assert_eq!((byte, s.upscale.load(Relaxed)), (if raw != 0 { 0 } else { above as u8 }, above as u8));
                assert_eq!(out[0], 0x1234, "rax stays");

                let mut word = 9u32;
                let stub = spatial_stub(at, std::ptr::from_mut(&mut word) as usize);
                assert!(stub.len() <= 48);
                // SAFETY: as above.
                unsafe { call(run_from(&stub), 0x5_0000_0003, a, b, &mut out) };
                // SAFETY: as above.
                let word = unsafe { std::ptr::from_ref(&word).read_volatile() };
                assert_eq!((word, s.spatial.load(Relaxed)), (if raw != 0 { 0 } else { 3 }, 3));
                assert_eq!(out, [0x1234, 0x5_0000_0003, above], "the registers and the flags stay");
            }
        }
    }

    #[test]
    fn the_screen_is_tried_as_the_title_says_but_not_with_raw_reflections() {
        for raw in [0u8, 1] {
            for (value, least) in [(2.0f32, 1.0f32), (1.0, 1.0), (0.5, 1.0)] {
                let s = shared(raw);
                let image = [value, least];
                let stub = screen_stub(std::ptr::from_ref(&*s) as usize, image.as_ptr() as usize, 0, 4);
                assert!(stub.len() <= 48);
                let mut out = [0u64; 3];
                // SAFETY: the stub's own contract.
                unsafe { call(run_from(&stub), 0, 0, 0, &mut out) };
                assert_eq!(out[0] as u8, u8::from(raw == 0 && value >= least), "{raw} {value} {least}");
            }
        }
    }
}
