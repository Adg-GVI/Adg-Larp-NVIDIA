//! CGBJ C3BV: two settings of the title's own code after bandaid
//! (github.com/dasidk/bandaid, GPL-3.0-or-later; `docs/topics/bv-ports.md`),
//! placed before the title runs, on the one build whose bytes they are.
//!
//! **The per-frame ring** ([`frame_ring`]; bandaid's `LARP_FRAME_RING_PAGES`,
//! `apps/larp/src/hooks.rs`). The title takes each frame's constants and
//! tables from a fixed count of pages. A recording thread that needs one
//! while none has come back from the card sleeps a millisecond and looks
//! again (`FUN_1400049b0`, back at title+0x4b06): the longest wait inside the
//! recording items, 0.7-3.6 ms a frame over the eight threads (c3lmb8-31). The
//! device maker (`FUN_142478440`) reads the page size right after its first
//! call, and the pool (`FUN_145c5ff00`), the budget all items share and the
//! ranks' own (`FUN_1407d1550`) all follow from the two settings, so both are
//! raised as that call returns. (The old core's switch wrote the count before
//! the title ran; the title's settings wrote their own over it.)
//!
//! **The mix buffers' zero** ([`audio_zero`]; bandaid's
//! `recomp_zero_buffer_1024_nt`, `crates/larp-recomp/src/alloc.rs`).
//! `FUN_144d9f6c0` zeroes 1 KiB with 32 stores past the caches, and the mixer
//! then adds into that same buffer, each line fetched from memory again. The
//! same stores through the caches: one byte of each differs, and both kinds
//! ask for 32 byte alignment.

/// The build these offsets are of (blake3 of the title's executable).
const BUILD: &str = "b99f876b74d4a77f03af5f878223b27bd647b5c35a79d5decd9f716504239e93";

/// The device maker's first call (`call FUN_145caba60`), which its first read
/// of the page size follows.
const BEFORE_READ: usize = 0x247_8465;
const BEFORE_READ_CALL: [u8; 5] = [0xE8, 0xF6, 0x35, 0x83, 0x03];
/// The title's settings (dwords; 0 its defaults): a page's bytes, the count.
const PAGE_BYTES: usize = 0xA94_3910;
const PAGES: usize = 0xA94_3914;
/// The defaults `FUN_145c5ff00` has for 0.
const DEFAULT_PAGE: u32 = 0x4_0000;
const DEFAULT_PAGES: u32 = 32;
/// The count asked for: 48 MiB of the title's 128 KiB pages, for its 216. The
/// ring is written round, so more would push more out of the last cache.
const PAGES_ASKED: u32 = 384;
/// The most: an item's pages are counted in a byte, and the first in line may
/// hold the shared fifth and its rank's part, 206 of 512.
const PAGES_MOST: u32 = 600;

/// CGBJ C3V9 (vodka 0.9, `apps/larp/src/batch_contexts.rs`, #4882, GPL-3.0-or-later): the pool of contexts the title
/// builds its frame's batches of jobs in. Its count comes from a table of pool sizes: the call and the function it names
/// (`FUN_1450cef40`: the table, its buckets, the pool, the count without an entry), whose answer goes to
/// `FUN_1416cbe00` with 0x9660 bytes each. The title has 3; who finds none left crashes (`FUN_1408f65b0` has no answer to
/// an empty pool), which their users met with long frames.
const BATCHES: usize = 0x5ad_a160;
const BATCHES_CALL: [u8; 5] = [0xE8, 0xDB, 0x4D, 0x5F, 0xFF];
const POOL_SIZE: usize = 0x50c_ef40;
/// An index into the pool is 17 bits with all but the lowest set for none; far below that.
const BATCHES_MOST: u32 = 4096;

fn batches(count: u32) -> u32 {
    count.saturating_mul(4).min(BATCHES_MOST).max(count)
}

static LOOKUP: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

extern "system" fn batch_count(table: usize, buckets: u32, pool: u32, default: u32) -> u32 {
    // SAFETY: the function the call named, stored before the call was redirected; its arguments and answer.
    let lookup: extern "system" fn(usize, u32, u32, u32) -> u32 =
        unsafe { std::mem::transmute(LOOKUP.load(std::sync::atomic::Ordering::Acquire)) };
    let was = lookup(table, buckets, pool, default);
    let now = batches(was);
    tracing::info!("c3v9 batches: the title's frame has {was} contexts for its batches of jobs, now {now} (LARP_FRAME_BATCHES=0: its own)");
    now
}

/// Four times the title's contexts for a frame's batches (`LARP_FRAME_BATCHES=0`: its own). Call before the title runs.
pub fn frame_batches(blake3_hex: &str, base: usize) {
    if blake3_hex != BUILD || std::env::var("LARP_FRAME_BATCHES").is_ok_and(|v| v.trim() == "0") {
        return;
    }
    LOOKUP.store(base + POOL_SIZE, std::sync::atomic::Ordering::Release);
    // SAFETY: the call's bytes are compared; the hook has its signature and lives as long as the process; no title code
    // runs yet.
    if let Err(e) = unsafe { larp_loader::call_site(base + BATCHES, &BATCHES_CALL, batch_count as *const () as usize) } {
        tracing::warn!("title patch: the frame's batches at title+{BATCHES:#x} not raised: {e}; they stay the title's");
    }
}

/// The function that zeroes a mix buffer.
const ZERO: usize = 0x4d9_f6c0;

/// `LARP_FRAME_RING_PAGES`: the count, `0` the title's own; None: not read.
fn pages_asked(text: Option<&str>) -> Option<u32> {
    match text.map(str::trim) {
        None | Some("") => Some(PAGES_ASKED),
        Some("0" | "off") => Some(0),
        Some(n) => n.parse().ok().filter(|n| (DEFAULT_PAGES..=PAGES_MOST).contains(n)),
    }
}

/// The two settings as they are to be, from what the title has: neither ever
/// lowered, and the size its own.
fn ring_settings(size: u32, pages: u32, asked: u32) -> (u32, u32) {
    let or = |v: u32, default: u32| if v == 0 { default } else { v };
    (or(size, DEFAULT_PAGE), or(pages, DEFAULT_PAGES).max(asked))
}

/// The per-frame ring's pages raised to [`PAGES_ASKED`] (`LARP_FRAME_RING_PAGES`).
/// Call before the title runs.
pub fn frame_ring(blake3_hex: &str, base: usize) {
    let text = std::env::var("LARP_FRAME_RING_PAGES").ok();
    let Some(asked) = pages_asked(text.as_deref()) else {
        tracing::warn!(
            "title patch: LARP_FRAME_RING_PAGES={} is not 0 or from {DEFAULT_PAGES} to {PAGES_MOST}: the ring stays the title's",
            text.unwrap_or_default()
        );
        return;
    };
    if blake3_hex != BUILD {
        tracing::warn!("title patch: another build of the title: its per-frame ring stays as it is");
        return;
    }
    // SAFETY: the offsets are of this exact image (its hash), mapped at `base`; the call's bytes are compared, the
    // function it names returns to its caller, and no title code runs yet.
    let placed = unsafe {
        larp_loader::call_after(
            base + BEFORE_READ,
            &BEFORE_READ_CALL,
            if asked == 0 { ring_as_it_is } else { ring_raised },
            base,
        )
    };
    if let Err(e) = placed {
        tracing::warn!("title patch: the per-frame ring at title+{BEFORE_READ:#x} not placed: {e}; it stays the title's");
        return;
    }
    ASKED.store(asked, std::sync::atomic::Ordering::Release);
}

static ASKED: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

fn ring_as_it_is(_: usize, base: usize) {
    ring(base, 0);
}

fn ring_raised(_: usize, base: usize) {
    ring(base, ASKED.load(std::sync::atomic::Ordering::Acquire));
}

/// In the title's device maker, before its first read of the settings.
fn ring(base: usize, asked: u32) {
    let (size_at, pages_at) = ((base + PAGE_BYTES) as *mut u32, (base + PAGES) as *mut u32);
    // SAFETY: the title's settings, dwords of its mapped image's data; its device maker runs once, on one thread,
    // and reads them after this.
    let (size, pages) = unsafe { (size_at.read(), pages_at.read()) };
    let (size_now, pages_now) = ring_settings(size, pages, asked);
    if asked > 0 && pages_now > pages {
        // SAFETY: as above.
        unsafe { pages_at.write(pages_now) };
    }
    let mib = |size: u32, pages: u32| (u64::from(size) * u64::from(pages)) >> 20;
    let (_, was) = ring_settings(size, pages, 0);
    tracing::info!(
        "c3bv ring: the title's per-frame ring has {was} pages of {} KiB ({} MiB), now {pages_now} ({} MiB; LARP_FRAME_RING_PAGES)",
        size_now >> 10,
        mib(size_now, was),
        mib(size_now, pages_now),
    );
}

/// The 32 stores of [`ZERO`] with the opcode `op` after `vxorps xmm0, xmm0, xmm0`:
/// `vmovntps [rcx+n], ymm0` is `C5 FC 2B`, `vmovaps [rcx+n], ymm0` `C5 FC 29`.
fn zero_code(op: u8) -> Vec<u8> {
    let mut code = vec![0xC5, 0xF8, 0x57, 0xC0];
    for n in 0..32u32 {
        let at = n * 0x20;
        code.extend([0xC5, 0xFC, op]);
        match at {
            0 => code.push(0x01),
            1..=0x7F => code.extend([0x41, at as u8]),
            _ => {
                code.push(0x81);
                code.extend(at.to_le_bytes());
            }
        }
    }
    code
}

/// The mix buffers zeroed through the caches (`LARP_MIX_ZERO=0`: as the title
/// has it). Call before the title runs.
pub fn audio_zero(blake3_hex: &str, base: usize) {
    if std::env::var("LARP_MIX_ZERO").is_ok_and(|v| v.trim() == "0") {
        tracing::info!("title patch: the mix buffers' zero is the title's (LARP_MIX_ZERO=0)");
        return;
    }
    if blake3_hex != BUILD {
        return;
    }
    // SAFETY: the bytes of this exact image are compared; each store gives way to one of the same length that writes the
    // same bytes and asks for the same alignment; no title code runs yet.
    match unsafe { larp_loader::patch(base + ZERO, &zero_code(0x2B), &zero_code(0x29)) } {
        Ok(()) => tracing::info!("title patch: the sound mix's buffers are zeroed through the caches (title+{ZERO:#x})"),
        Err(e) => tracing::warn!("title patch: the mix buffers' zero at title+{ZERO:#x} not patched: {e}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The function's stores as the title has them (its first and last ones, and its length up to `sfence`).
    #[test]
    fn the_stores_are_the_titles_and_one_byte_of_each_differs() {
        let (old, new) = (zero_code(0x2B), zero_code(0x29));
        assert_eq!(old.len(), 0x4d9_f7b7 - ZERO);
        assert_eq!(old[..13], [0xC5, 0xF8, 0x57, 0xC0, 0xC5, 0xFC, 0x2B, 0x01, 0xC5, 0xFC, 0x2B, 0x41, 0x20]);
        assert_eq!(old[23..31], [0xC5, 0xFC, 0x2B, 0x81, 0x80, 0, 0, 0]);
        assert_eq!(old[old.len() - 8..], [0xC5, 0xFC, 0x2B, 0x81, 0xE0, 0x03, 0, 0]);
        let differ: Vec<(u8, u8)> = old.iter().zip(&new).filter(|(a, b)| a != b).map(|(&a, &b)| (a, b)).collect();
        assert_eq!(differ, [(0x2B, 0x29); 32]);
    }

    /// Both forms run on a buffer: the same 1 KiB zeroed, nothing past it.
    #[test]
    fn the_stores_through_the_caches_zero_the_same_bytes() {
        use windows_sys::Win32::System::Memory::{
            MEM_COMMIT, MEM_RELEASE, MEM_RESERVE, PAGE_EXECUTE_READWRITE, VirtualAlloc, VirtualFree,
        };
        if !std::arch::is_x86_feature_detected!("avx") {
            return;
        }
        #[repr(align(32))]
        struct Buffer([u8; 0x500]);
        for op in [0x2Bu8, 0x29] {
            let mut code = zero_code(op);
            code.extend([0x0F, 0xAE, 0xF8, 0xC5, 0xF8, 0x77, 0xC3]); // sfence; vzeroupper; ret
            let mut buffer = Box::new(Buffer([0xAB; 0x500]));
            // SAFETY: a page of ours with whole instructions that write 1 KiB at rcx and return.
            unsafe {
                let page = VirtualAlloc(std::ptr::null(), code.len(), MEM_COMMIT | MEM_RESERVE, PAGE_EXECUTE_READWRITE);
                assert!(!page.is_null());
                std::ptr::copy_nonoverlapping(code.as_ptr(), page.cast(), code.len());
                let zero: extern "system" fn(*mut u8) = std::mem::transmute(page);
                zero(buffer.0.as_mut_ptr());
                VirtualFree(page, 0, MEM_RELEASE);
            }
            assert!(buffer.0[..0x400].iter().all(|&b| b == 0) && buffer.0[0x400..].iter().all(|&b| b == 0xAB), "{op:#x}");
        }
    }

    #[test]
    fn c3v9_the_batches_are_raised_and_never_lowered() {
        // The call names the lookup.
        let far = i32::from_le_bytes([BATCHES_CALL[1], BATCHES_CALL[2], BATCHES_CALL[3], BATCHES_CALL[4]]);
        assert_eq!((BATCHES + 5).wrapping_add_signed(far as isize), POOL_SIZE);
        for (was, now) in [(0, 0), (3, 12), (1024, 4096), (2000, 4096), (5000, 5000), (u32::MAX, u32::MAX)] {
            assert_eq!(batches(was), now);
        }
        extern "system" fn lookup(table: usize, buckets: u32, pool: u32, default: u32) -> u32 {
            if (table, buckets, pool, default) == (0x1_2345_6789, 16, 73, 1) { 3 } else { 0 }
        }
        LOOKUP.store(lookup as *const () as usize, std::sync::atomic::Ordering::Release);
        assert_eq!((batch_count(0x1_2345_6789, 16, 73, 1), batch_count(1, 16, 73, 1)), (12, 0));
    }

    #[test]
    fn the_ring_is_raised_and_never_lowered() {
        // The title's own settings on this build, and its defaults for 0.
        assert_eq!(ring_settings(0x2_0000, 216, PAGES_ASKED), (0x2_0000, 384));
        assert_eq!(ring_settings(0, 0, 0), (0x4_0000, 32));
        assert_eq!(ring_settings(0, 512, PAGES_ASKED), (0x4_0000, 512));
        assert_eq!(pages_asked(None), Some(384));
        assert_eq!((pages_asked(Some("0")), pages_asked(Some("512")), pages_asked(Some(" 216 "))), (Some(0), Some(512), Some(216)));
        assert_eq!((pages_asked(Some("2048")), pages_asked(Some("many"))), (None, None));
    }
}
