//! C3HUNT. See docs/topics/hle.md, "Render target aliases".
//! The title examines later resources in slot order and appends one reference
//! per matching slot. Leave construction, earlier references and publication
//! to the title. Replace only the Cartesian product of page numbers.

mod scan;
use scan::Index;

const BUILD: &str = "b99f876b74d4a77f03af5f878223b27bd647b5c35a79d5decd9f716504239e93";
const START: usize = 0x247_4220;
const END: usize = 0x247_42b5;
const OLD: [u8; 34] = [
    0x49, 0x89, 0xf1, 0x4f, 0x8d, 0x14, 0x49, 0x47, 0x8b, 0x5c, 0xd7, 0x08,
    0x41, 0x81, 0xfb, 0x00, 0x00, 0x01, 0x00, 0x72, 0x74, 0x4f, 0x8d, 0x14,
    0xd7, 0x41, 0xc1, 0xeb, 0x10, 0x31, 0xdb, 0x45, 0x31, 0xff,
];

fn replacement() -> Vec<u8> {
    // At this instruction RSP is aligned and points at the output. Supply our
    // own Win64 home space just like the adjacent call at title+0x24742c7.
    let mut code = vec![
        0x48, 0x8d, 0x4e, 0xff, // lea rcx,[rsi-1] (current), edx already holds prior
        0x49, 0x89, 0xe8,       // mov r8,rbp (title frame)
        0x4d, 0x89, 0xe9,       // mov r9,r13 (count)
        0x48, 0x83, 0xec, 0x20, // sub rsp,32
        0x48, 0xb8,             // mov rax,append
    ];
    code.extend_from_slice(&(append as *const () as usize).to_le_bytes());
    code.extend_from_slice(&[
        0xff, 0xd0,             // call rax
        0x48, 0x83, 0xc4, 0x20, // add rsp,32
        0x89, 0xc2,             // mov edx,eax
        0xeb, (END - START - OLD.len()) as u8, // jmp to publication
    ]);
    code
}

/// # Safety
/// The title is mapped at base and has not started yet.
pub unsafe fn install(hash: &str, base: usize) {
    if !hash.eq_ignore_ascii_case(BUILD) {
        return;
    }
    let mode = std::env::var("LARP_ALIAS_PAGES").unwrap_or_else(|_| "fast".into());
    if mode != "fast" && !(cfg!(feature = "monitors") && mode == "check") {
        return;
    }
    #[cfg(feature = "monitors")]
    if mode == "check" {
        observe::enable_check();
    }
    // SAFETY: Known image, before execution. Only the displaced loop branches
    // to the interior. All live nonvolatiles survive, output count in EDX.
    match unsafe { larp_loader::patch(base + START, &OLD, &replacement()) } {
        Ok(()) => tracing::info!("C3HUNT render target page index installed ({mode})"),
        Err(e) => tracing::warn!("render target page index unavailable: {e}"),
    }
}

// RBP points to four successive pointers. Each 24-byte record contains the
// address of a resource handle at +0, byte size at +8. The title allocates
// floor(size / 65536) u64 entries per list and one output slot per record.
#[repr(C)]
struct Frame {
    slots: *const u8,
    current: *const u8,
    lists: *const *const u64,
    output: *mut u64,
}

impl Frame {
    unsafe fn pages(&self, slot: usize) -> &[u64] {
        // SAFETY: caller ensures slot is in bounds. Empty allocations can be null.
        unsafe {
            let count = self.slots.add(24 * slot + 8).cast::<u32>().read_unaligned() >> 16;
            if count == 0 {
                return &[];
            }
            std::slice::from_raw_parts(*self.lists.add(slot), count as usize)
        }
    }
}

// SAFETY: called only for valid rows of the title's table. Earlier slots
// occupy at most current entries. Lists are immutable until publication ends.
unsafe extern "system" fn append(current: usize, prior: u32, frame: *const Frame, count: usize) -> u32 {
    // SAFETY: see above. The new references cannot exceed count-current-1.
    unsafe {
        let f = &*frame;
        let left = f.pages(current);
        #[cfg(feature = "monitors")]
        let start = std::time::Instant::now();
        let index = Index::new(left);
        let mut next = prior as usize;
        for slot in current + 1..count {
            if index.intersects(f.pages(slot)) {
                let handle = f.slots.add(24 * slot).cast::<*const u64>().read_unaligned();
                f.output.add(next).write(*handle);
                next += 1;
            }
        }
        #[cfg(feature = "monitors")]
        {
            next = observe::verify(f, current, prior as usize, count, next, start);
        }
        next as u32
    }
}

#[cfg(feature = "monitors")]
mod observe {
    use super::Frame;
    use std::{cell::Cell, sync::atomic::{AtomicBool, Ordering::Relaxed}, time::Instant};

    static CHECK: AtomicBool = AtomicBool::new(false);
    pub(super) fn enable_check() {
        CHECK.store(true, Relaxed);
    }

    #[derive(Default, Copy, Clone)]
    struct Totals {
        rows: usize,
        pairs: usize,
        hits: usize,
        misses: usize,
        checked: usize,
        bad: usize,
        fast_ns: u64,
        reference_ns: u64,
    }
    thread_local! { static T: Cell<Totals> = Cell::default(); }

    pub(super) unsafe fn verify(f: &Frame, current: usize, prior: usize, count: usize, next: usize, start: Instant) -> usize {
        let took = start.elapsed().as_nanos() as u64;
        let mut t = T.get();
        t.fast_ns += took;
        t.rows += 1;
        t.pairs += count - current - 1;
        t.hits += next - prior;
        t.misses += count - current - 1 - (next - prior);
        let mut end = next;
        if CHECK.load(Relaxed) {
            let before = Instant::now();
            let mut reference = Vec::new();
            // SAFETY: same arguments as append. Replay the title's nested u64
            // search and check its entire ordered suffix. On mismatch use it.
            unsafe {
                let left = f.pages(current);
                for slot in current + 1..count {
                    let right = f.pages(slot);
                    if left.iter().any(|a| right.iter().any(|b| a == b)) {
                        reference.push(**f.slots.add(24 * slot).cast::<*const u64>());
                    }
                }
                let dst = f.output.add(prior);
                if std::slice::from_raw_parts(dst, next - prior) != reference {
                    t.bad += 1;
                    dst.copy_from_nonoverlapping(reference.as_ptr(), reference.len());
                    end = prior + reference.len();
                }
            }
            t.checked += 1;
            t.reference_ns += before.elapsed().as_nanos() as u64;
        }
        T.set(t);
        end
    }

    pub(super) fn report() {
        let t = T.take();
        if t.rows == 0 {
            return;
        }
        if t.pairs != t.hits + t.misses || t.bad != 0 || (t.checked != 0 && t.checked != t.rows) {
            tracing::error!(rows=t.rows, checked=t.checked, bad=t.bad, "render target page comparison mismatch");
        } else {
            tracing::info!(rows=t.rows, checked=t.checked, pairs=t.pairs, hits=t.hits, misses=t.misses,
                fast_us=t.fast_ns/1000, reference_us=t.reference_ns/1000, "C3HUNT alias pages: check=ok");
        }
    }
}

#[cfg(feature = "monitors")]
pub(crate) fn report() {
    observe::report();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn row_keeps_prefix_order_and_repeated_handles() {
        let handles = [4u64, 10, 23, 96, 23, 4];
        let mut slots = [[0usize; 3]; 6];
        for (i, h) in handles.iter().enumerate() {
            slots[i] = [h as *const u64 as usize, 0x1ffff, 0];
        }
        slots[3][1] = 65535;
        let pages = [7u64, 5, 5, 5, 5, 5 + (1 << 32)];
        let lists = std::array::from_fn::<_, 6, _>(|i| &pages[i] as *const u64);
        let mut out = [999u64; 6];
        let frame = Frame { slots: slots.as_ptr().cast(), current: slots[1].as_ptr().cast(),
            lists: lists.as_ptr(), output: out.as_mut_ptr() };
        // SAFETY: six initialized slots and a page for each nonempty one.
        assert_eq!(unsafe { append(1, 1, &frame, 6) }, 3);
        assert_eq!(out, [999, 23, 23, 999, 999, 999]);
        let code = replacement();
        assert_eq!(code.len(), OLD.len());
        assert_eq!(START + code.len() + usize::from(code[code.len() - 1]), END);
    }
}
