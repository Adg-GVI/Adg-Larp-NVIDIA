//! C3SIXTY (ours, not the author's): the title's frame throttle,
//! timed for the "sixty" line (`larp_hle::sixty`), and with
//! `LARP_SIXTY_FLIGHTS=2` given the token of the frame before, so that it
//! waits for the frame two before (a fix candidate, off).
//! `docs/topics/core3-sixty.md` "The frame model".
//!
//! `FUN_142474740(token)` (the title's code, `docs/topics/title.md` "The
//! frame throttle"): at each present the render thread keeps the frame's
//! token in a ring of two and waits (`FUN_144fb0a50`) for every older one,
//! that is the frame before's fence; then it counts the frame and runs its
//! ring of deferred releases.

use std::sync::atomic::{AtomicUsize, Ordering};

/// The throttle's offset in the build `larp_game::hooks` knows, and its
/// first bytes: `push rsi; push rdi; push rbp; push rbx; sub rsp, 28h`.
const THROTTLE_RVA: usize = 0x247_4740;
const THROTTLE_ENTRY: [u8; 8] = [0x56, 0x57, 0x55, 0x53, 0x48, 0x83, 0xEC, 0x28];

/// The throttle as it was.
static THROTTLE: AtomicUsize = AtomicUsize::new(0);

/// In place of `FUN_142474740(token)`: the function, timed.
extern "system" fn throttling(token: u64) {
    // SAFETY: the function as it was; it takes the token alone.
    let original: extern "system" fn(u64) = unsafe { std::mem::transmute(THROTTLE.load(Ordering::Acquire)) };
    let token = larp_hle::sixty::throttle_token(token);
    let since = std::time::Instant::now();
    original(token);
    larp_hle::sixty::throttled(since.elapsed().as_micros() as u64);
}

/// A recording thread's work item, `FUN_1443c4370(item, context, async)`
/// (called by the recording threads' loop `FUN_1443c4140` between taking an
/// item from the shared ring and setting its event): its offset and first
/// bytes, `push r15; push r14; push r13`.
const ITEM_RVA: usize = 0x43c_4370;
const ITEM_ENTRY: [u8; 6] = [0x41, 0x57, 0x41, 0x56, 0x41, 0x55];

/// The work item as it was.
static ITEM: AtomicUsize = AtomicUsize::new(0);

/// In place of `FUN_1443c4370`: the item, timed (`larp_hle::sixty::rec_item`).
extern "system" fn recording_item(item: usize, context: usize, compute: usize, d: usize) -> u64 {
    // SAFETY: the function as it was, with the registers it was called with.
    let original: extern "system" fn(usize, usize, usize, usize) -> u64 = unsafe { std::mem::transmute(ITEM.load(Ordering::Acquire)) };
    // C3SIXTY round 5: the item names its draw list (`sixty::item_key`).
    larp_hle::sixty::rec_item(item, || original(item, context, compute, d))
}

/// C3CPU: where the title's job workers run a job, in their loop `FUN_14221c1f0`: `mov rcx, rbx; call [rbx]`, five
/// bytes that no branch enters but at the first. The only call of any job (`docs/topics/core3-sixty-line.md` "Jobs").
const JOB_RVA: usize = 0x221_c297;
const JOB_CALL: [u8; 5] = [0x48, 0x89, 0xD9, 0xFF, 0x13];

/// In place of that call: the job, timed (`larp_hle::sixty::jobs::job`); `al` says whether it is done.
extern "system" fn running(job: *const usize) -> u8 {
    // SAFETY: the job the loop took: its first word is its function, which takes the job alone.
    unsafe {
        let run: extern "system" fn(*const usize) -> u8 = std::mem::transmute(job.read());
        larp_hle::sixty::jobs::job(job as usize, || run(job))
    }
}

/// `FUN_144da41a0(queues, job)`: a job goes into the queue of its priority: its offset and first bytes,
/// `movzx eax, byte [rdx+0xc]; imul rax, rax, 0x6008`.
const PUT_RVA: usize = 0x4da_41a0;
const PUT_ENTRY: [u8; 11] = [0x0F, 0xB6, 0x42, 0x0C, 0x48, 0x69, 0xC0, 0x08, 0x60, 0x00, 0x00];
static PUT: AtomicUsize = AtomicUsize::new(0);

/// In place of `FUN_144da41a0`: the job noted for the jobs' events, then the function.
extern "system" fn putting(queues: usize, job: usize) {
    // SAFETY: the function as it was, with what it was called with.
    let original: extern "system" fn(usize, usize) = unsafe { std::mem::transmute(PUT.load(Ordering::Acquire)) };
    larp_hle::sixty::jobs::put(job);
    original(queues, job);
}

fn install_jobs(base: usize) {
    // `mov rcx, rbx; mov rax, running; jmp rax`: `running` returns to the loop.
    let mut stub = vec![0x48, 0x89, 0xD9, 0x48, 0xB8];
    stub.extend((running as *const () as u64).to_le_bytes());
    stub.extend([0xFF, 0xE0]);
    // SAFETY: the bytes are checked by the patch; no title code runs yet; the stub does what the five bytes did.
    match unsafe { larp_loader::call_stub(base + JOB_RVA, &JOB_CALL, &stub) } {
        Ok(()) => tracing::info!("sixty: the title's jobs are timed at title+{JOB_RVA:#x}"),
        Err(e) => tracing::warn!("sixty: the jobs' call at title+{JOB_RVA:#x} not hooked: {e}"),
    }
    if larp_hle::sixty::jobs::asked() {
        // SAFETY: as above.
        match unsafe { larp_loader::detour(base + PUT_RVA, &PUT_ENTRY, &[], putting as *const () as usize, &PUT) } {
            Ok(()) => tracing::info!("sixty: the jobs' queueing at title+{PUT_RVA:#x} is noted"),
            Err(e) => tracing::warn!("sixty: the jobs' queueing at title+{PUT_RVA:#x} not hooked: {e}"),
        }
    }
}

/// With `LARP_SIXTY` set, for the build the hooks table knows (its hash):
/// the image's place for the census, and the throttle's and the recording
/// item's detours. Call before the title runs.
pub fn install(blake3_hex: &str, base: usize) {
    // C3SIXTY round 6: the recording cuts are on by default, with or
    // without `LARP_SIXTY`; `LARP_SIXTY_CUTS` changes them. Said once.
    larp_hle::sixty::cuts_init();
    // C3SIXTY round 11: the job workers' cut, with or without `LARP_SIXTY`.
    larp_hle::sixty::jobs_install(base);
    if larp_hle::sixty::on() == 0 {
        // C3BEAT: the cut `long` (on by default) marks items by their
        // time, with or without `LARP_SIXTY`: the item's detour alone (it
        // times nothing else without `LARP_SIXTY`).
        if larp_game::hooks::hooks(blake3_hex).is_some() {
            // SAFETY: the bytes are checked by the detour; no title code runs yet.
            match unsafe { larp_loader::detour(base + ITEM_RVA, &ITEM_ENTRY, &[], recording_item as *const () as usize, &ITEM) } {
                Ok(()) => tracing::info!("sixty: the recording items at title+{ITEM_RVA:#x} are hooked for the cut `long`"),
                Err(e) => tracing::warn!("sixty: the recording item at title+{ITEM_RVA:#x} not hooked (no cut `long`): {e}"),
            }
        }
        return;
    }
    larp_hle::sixty::install(base);
    if larp_game::hooks::hooks(blake3_hex).is_none() {
        tracing::warn!("sixty: not the build whose throttle is known; the line has no throttle time");
        return;
    }
    // SAFETY: the bytes are checked by the detour; no title code runs yet.
    match unsafe { larp_loader::detour(base + THROTTLE_RVA, &THROTTLE_ENTRY, &[], throttling as *const () as usize, &THROTTLE) } {
        Ok(()) => tracing::info!(
            flights = larp_hle::sixty::flights(),
            "sixty: the frame throttle at title+{THROTTLE_RVA:#x} is timed"
        ),
        Err(e) => tracing::warn!("sixty: the frame throttle at title+{THROTTLE_RVA:#x} not hooked: {e}"),
    }
    // SAFETY: as above.
    match unsafe { larp_loader::detour(base + ITEM_RVA, &ITEM_ENTRY, &[], recording_item as *const () as usize, &ITEM) } {
        Ok(()) => tracing::info!("sixty: the recording threads' work items at title+{ITEM_RVA:#x} are timed"),
        Err(e) => tracing::warn!("sixty: the recording item at title+{ITEM_RVA:#x} not hooked: {e}"),
    }
    install_jobs(base); // C3CPU
}
