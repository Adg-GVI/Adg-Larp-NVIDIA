//! The title's alias pool as it places it and gives it back at a frame
//! reset (`FUN_142473850`, `FUN_142473690`): one reservation, a 64 KiB page
//! a call, `VirtualFree` of the whole.

use super::*;
use crate::modules::memapi;

/// The title's arguments for the pool's reservation (`larp_gpu::regions` `POOL`).
fn reserve(pages: usize) -> usize {
    XMemVirtualAlloc(std::ptr::null_mut(), pages * PAGE, 0x2040_2000, 0x23, 0x2404) as usize
}

fn physical_pages(n: usize) -> Vec<usize> {
    let (mut count, mut pages) = (n, vec![0; n]);
    assert_eq!(XMemAllocatePhysicalPages(0, &mut count, pages.as_mut_ptr()), 1);
    pages
}

/// The host's record of the memory at `at`: its state, its allocation's base and the bytes alike from there.
fn at_host(at: usize) -> (u32, usize, usize) {
    // SAFETY: plain data, then a query of our own address space into it.
    let mut info: MEMORY_BASIC_INFORMATION = unsafe { std::mem::zeroed() };
    let n = unsafe { VirtualQueryEx(GetCurrentProcess(), at as *const c_void, &mut info, size_of::<MEMORY_BASIC_INFORMATION>()) };
    assert_ne!(n, 0);
    (info.State, info.AllocationBase as usize, info.RegionSize)
}

fn views_in(base: usize, len: usize) -> usize {
    physical().views.range(base..base + len).count()
}

/// Windows refuses the title's own call while views lie in the range, which is why it cannot be passed on; ours takes
/// them away, and the next pool lies elsewhere.
#[test]
fn a_pool_given_back_leaves_no_view_of_its_pages() {
    const N: usize = 96;
    let pages = physical_pages(N);
    let place = || {
        let base = reserve(N + 8);
        assert_ne!(base, 0);
        // (Out of order in part, and one page at two addresses, as aliased targets are.)
        for (k, &page) in pages.iter().enumerate().rev().take(40).chain(pages.iter().enumerate().take(N - 40)) {
            assert_eq!(XMemMapPhysicalPages((base + k * PAGE) as *mut c_void, 1, &page) as usize, base + k * PAGE);
        }
        assert_eq!(XMemMapPhysicalPages((base + N * PAGE) as *mut c_void, 1, &pages[3]) as usize, base + N * PAGE);
        base
    };
    let len = (N + 8) * PAGE;
    let first = place();
    // SAFETY: a page mapped just now, shown at both addresses.
    unsafe {
        ((first + 3 * PAGE) as *mut u32).write_volatile(0x1234_5678);
        assert_eq!(((first + N * PAGE) as *const u32).read_volatile(), 0x1234_5678);
    }
    assert!(views_in(first, len) > 0);
    // SAFETY: the call as the title makes it, on a range of this test's.
    assert_eq!(unsafe { VirtualFree(first as *mut c_void, 0, MEM_RELEASE) }, 0, "the host releases a range with views in it");

    assert_eq!(memapi::VirtualFree(first as *mut c_void, 0, MEM_RELEASE), 1);
    assert_eq!(views_in(first, len), 0);
    assert!(!physical().reservations.contains_key(&first));
    assert_eq!(at_host(first), (MEM_RESERVE, first, len), "one empty range");

    // The next has the pages, with what was written in them, at addresses of its own.
    let second = place();
    assert!(second + len <= first || first + len <= second);
    // SAFETY: a page mapped just now.
    assert_eq!(unsafe { ((second + 3 * PAGE) as *const u32).read_volatile() }, 0x1234_5678);
    let mut shown = Vec::new();
    assert!((0..1000).any(|_| {
        std::thread::sleep(std::time::Duration::from_millis(1));
        shown.clear();
        mapped_pages(first.min(second), first.max(second) + len, &mut shown)
    }));
    let within = |base: usize| shown.iter().filter(|&&(at, _)| at >= base && at < base + len).count();
    assert_eq!((within(first), within(second)), (0, N + 1));
    assert_eq!(memapi::VirtualFree(second as *mut c_void, 0, MEM_RELEASE), 1);
    // Without room the ranges kept go, and are free for the host.
    assert!(release_kept(&mut physical()));
    assert!(physical().kept.is_empty());
    assert_eq!(XMemFreePhysicalPages(N, pages.as_ptr()), 1);
}

/// All other calls are the host's: a part, a decommit, memory that takes no physical pages.
#[test]
fn other_memory_is_given_back_by_the_host() {
    use windows_sys::Win32::System::Memory::MEM_DECOMMIT;
    let at = XMemVirtualAlloc(std::ptr::null_mut(), 4 * PAGE, MEM_RESERVE | MEM_COMMIT, 0x23, PAGE_READWRITE);
    assert!(!at.is_null());
    assert_eq!(memapi::VirtualFree(at, PAGE, MEM_DECOMMIT), 1);
    assert_eq!(at_host(at as usize).0, MEM_RESERVE);
    assert_eq!(memapi::VirtualFree(at, 0, MEM_RELEASE), 1);
    assert_eq!(memapi::VirtualFree(at, 0, MEM_RELEASE), 0, "it is gone");
}

/// One test at a time makes a pool: what an allocation is told by is its number of pages.
static POOL: Mutex<()> = Mutex::new(());

/// Pages of a section as the alias pool's is made: reserved, a page committed as it is touched.
fn pool_pages(n: usize) -> Vec<usize> {
    alias_pool_pages(n);
    let pages = physical_pages(n);
    alias_pool_pages(0);
    assert!(physical().pages[&pages[0]].section.4);
    pages
}

/// Whether a view of a section lies at `at`.
fn viewed(at: usize) -> bool {
    use windows_sys::Win32::System::Memory::MEM_MAPPED;
    // SAFETY: as in `at_host`.
    let mut info: MEMORY_BASIC_INFORMATION = unsafe { std::mem::zeroed() };
    let n = unsafe { VirtualQueryEx(GetCurrentProcess(), at as *const c_void, &mut info, size_of::<MEMORY_BASIC_INFORMATION>()) };
    n != 0 && info.Type == MEM_MAPPED
}

fn shown_in(from: usize, to: usize) -> Vec<(usize, usize)> {
    let mut shown = Vec::new();
    while !mapped_pages(from, to, &mut shown) {
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
    shown.into_iter().map(|(at, [_, index])| (at, index)).collect()
}

/// The pool mapped and unmapped at random, in runs and page by page, against a plain table of what was asked: each page
/// asked for is there, with its own bytes, when the call returns; what is told of the mapping is what was asked for and no
/// more; and once the last view is cut nothing else is mapped.
#[test]
fn a_page_of_the_pool_is_there_when_the_call_returns_and_only_what_was_asked_is_told() {
    const N: usize = 701;
    const ROOM: usize = 1100;
    let _one = POOL.lock().unwrap_or_else(|e| e.into_inner());
    let pages = pool_pages(N);
    let base = reserve(ROOM);
    assert_ne!(base, 0);
    let at = |k: usize| base + k * PAGE;
    // SAFETY: a page mapped just now, or one the table says is.
    let read = |k: usize| unsafe { (at(k) as *const usize).read_volatile() };
    // Page after page, each written at once with its own number.
    let mut asked: BTreeMap<usize, usize> = BTreeMap::new();
    for (k, page) in pages.iter().enumerate() {
        assert_eq!(XMemMapPhysicalPages(at(k) as *mut c_void, 1, page) as usize, at(k));
        // SAFETY: mapped just now; the pool's handler commits it.
        unsafe { (at(k) as *mut usize).write_volatile(k) };
        asked.insert(k, k);
    }
    assert!(views_in(base, ROOM * PAGE) <= N.div_ceil(64) + 1, "a run is few views");
    let mut seed = 0x9e37_79b9_7f4a_7c15u64;
    let mut any = |n: usize| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed % n as u64) as usize
    };
    for round in 0..600 {
        let (k, p) = (any(ROOM), any(N));
        let most = if any(3) == 0 { 6 } else { 150 };
        let len = (1 + any(most)).min(ROOM - k).min(N - p);
        match any(8) {
            // Taken away.
            0 | 1 => {
                assert_eq!(XMemMapPhysicalPages(at(k) as *mut c_void, len, std::ptr::null()) as usize, at(k));
                (k..k + len).for_each(|k| _ = asked.remove(&k));
            }
            // Several in a call.
            2 => {
                assert_eq!(XMemMapPhysicalPages(at(k) as *mut c_void, len, &pages[p]) as usize, at(k));
                (0..len).for_each(|i| {
                    asked.insert(k + i, p + i);
                    assert_eq!(read(k + i), p + i);
                });
            }
            // Falling addresses.
            3 => {
                for i in (0..len.min(20)).rev() {
                    assert_eq!(XMemMapPhysicalPages(at(k + i) as *mut c_void, 1, &pages[p + i]) as usize, at(k + i));
                    asked.insert(k + i, p + i);
                    assert_eq!(read(k + i), p + i);
                }
            }
            // Page after page as the title does, now and then another page than the next.
            _ => {
                for i in 0..len {
                    let p = if any(40) == 0 { any(N) } else { p + i };
                    assert_eq!(XMemMapPhysicalPages(at(k + i) as *mut c_void, 1, &pages[p]) as usize, at(k + i));
                    asked.insert(k + i, p);
                    assert_eq!(read(k + i), p);
                }
            }
        }
        let told: Vec<(usize, usize)> = asked.iter().map(|(&k, &p)| (at(k), p)).collect();
        assert_eq!(shown_in(base, at(ROOM)), told, "round {round}");
        if round % 20 == 0 {
            asked.iter().for_each(|(&k, &p)| assert_eq!(read(k), p, "round {round}, page {k}"));
        }
    }
    settle(&mut physical());
    for k in 0..ROOM {
        assert_eq!(viewed(at(k)), asked.contains_key(&k), "page {k}");
    }
    asked.iter().for_each(|(&k, &p)| assert_eq!(read(k), p, "page {k}"));
    // (The range is left to the process: the other test looks at the ranges given back.)
    XMemMapPhysicalPages(base as *mut c_void, ROOM, std::ptr::null());
    assert_eq!(views_in(base, ROOM * PAGE), 0);
}

/// A pool of the game's size placed as `FUN_142473e20` does it, resource after resource at rising addresses, each page
/// the next free one: how long, and in how many views (`-- --nocapture`).
#[test]
fn a_pool_of_the_games_size_is_placed() {
    const ADDRESSES: usize = 48_432;
    const N: usize = 20_000;
    let _one = POOL.lock().unwrap_or_else(|e| e.into_inner());
    let pages = pool_pages(N);
    let base = reserve(ADDRESSES);
    assert_ne!(base, 0);
    // (Each page has its place already, as at every reset after the first pool.)
    pages.iter().enumerate().for_each(|(k, &page)| assert_eq!(physical().slice(page, Some(k)).map(|s| s.index), Some(k)));
    let mut asked = Vec::with_capacity(ADDRESSES);
    let (mut next, mut size) = (0, 7);
    let started = std::time::Instant::now();
    while asked.len() < ADDRESSES {
        size = (size * 73 + 41) % 241;
        for _ in 0..size.min(ADDRESSES - asked.len()) {
            let at = base + asked.len() * PAGE;
            assert_eq!(XMemMapPhysicalPages(at as *mut c_void, 1, &pages[next]) as usize, at);
            asked.push((at, next));
            next = (next + 1) % N;
        }
        // The next resource goes somewhere else in the pool's pages.
        next = (next + size * 31) % N;
    }
    let took = started.elapsed();
    let views = views_in(base, ADDRESSES * PAGE);
    assert_eq!(shown_in(base, base + ADDRESSES * PAGE), asked);
    eprintln!("a pool of {ADDRESSES} pages placed in {:.0} ms, {views} views", took.as_secs_f64() * 1e3);
    assert!(views < ADDRESSES / 20);
    XMemMapPhysicalPages(base as *mut c_void, ADDRESSES, std::ptr::null());
}
