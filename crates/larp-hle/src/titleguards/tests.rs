use super::*;

#[link(name = "kernel32")]
unsafe extern "system" {
    fn VirtualAlloc(at: *const u8, len: usize, kind: u32, protect: u32) -> *mut u8;
    fn VirtualFree(at: *mut u8, len: usize, kind: u32) -> i32;
}

/// The title's file, laid out as it lies in memory.
struct Title(Vec<u8>);

impl Title {
    fn open() -> Self {
        let exe = larp_testkit::title().expect("the title's executable: LARP_GAME_DIR names its folder");
        let pe = std::fs::read(exe).unwrap();
        assert_eq!(blake3::hash(&pe).to_hex().as_str(), BUILD);
        Self(pe)
    }

    /// The bytes at `title+at`.
    fn at(&self, at: usize, len: usize) -> &[u8] {
        let pe = &self.0;
        let u32_at = |at: usize| u32::from_le_bytes(pe[at..at + 4].try_into().unwrap()) as usize;
        let u16_at = |at: usize| u16::from_le_bytes(pe[at..at + 2].try_into().unwrap()) as usize;
        let head = u32_at(0x3c);
        let sections = (0..u16_at(head + 6)).map(|i| head + 24 + u16_at(head + 20) + 40 * i);
        let from = sections
            .map(|s| (u32_at(s + 12), u32_at(s + 16), u32_at(s + 20)))
            .find(|&(rva, bytes, _)| (rva..rva + bytes).contains(&at))
            .map(|(rva, _, file)| at - rva + file)
            .expect("inside a section");
        &pe[from..from + len]
    }
}

/// A page that runs, with `code` at each offset.
struct Page(*mut u8);

impl Page {
    const LEN: usize = 0x3000;

    fn new(code: &[(usize, &[u8])]) -> Self {
        // SAFETY: memory of our own, written inside its bytes.
        unsafe {
            let page = VirtualAlloc(std::ptr::null(), Self::LEN, 0x3000, 0x40);
            assert!(!page.is_null());
            for (at, bytes) in code {
                assert!(at + bytes.len() <= Self::LEN);
                std::ptr::copy_nonoverlapping(bytes.as_ptr(), page.add(*at), bytes.len());
            }
            Self(page)
        }
    }

    fn at(&self, at: usize) -> usize {
        self.0 as usize + at
    }
}

impl Drop for Page {
    fn drop(&mut self) {
        // SAFETY: the memory made in `new`.
        unsafe { VirtualFree(self.0, 0, 0x8000) };
    }
}

/// `call <to>` at `at`, and nothing over the rest of `len` bytes, as `larp_loader::call_stub` writes it.
fn call(at: usize, to: usize, len: usize) -> Vec<u8> {
    let mut code = vec![0x90; len];
    code[0] = 0xE8;
    code[1..5].copy_from_slice(&((to as i64 - (at + 5) as i64) as i32).to_le_bytes());
    code
}

const STUB: usize = 0x2000;

/// Where a direct call or jump, or an operand beside rip, at `at` with its 32 bits at `field` and `len` bytes long leads.
fn leads(at: usize, code: &[u8], field: usize, len: usize) -> usize {
    (at + len).wrapping_add_signed(i32::from_le_bytes(code[field..field + 4].try_into().unwrap()) as isize)
}

#[test]
fn every_place_holds_the_code_named() {
    let title = Title::open();
    for (guard, name) in GUARDS {
        for &(at, code) in places(guard) {
            assert_eq!(title.at(at, code.len()), code, "{name} at title+{at:#x}");
        }
    }
}

#[test]
fn no_two_places_changed_lie_over_each_other() {
    let mut all: Vec<(usize, usize)> = GUARDS.iter().flat_map(|(guard, _)| places(*guard)).map(|(at, code)| (*at, at + code.len())).collect();
    all.sort_unstable();
    assert!(all.windows(2).all(|two| two[0].1 <= two[1].0));
}

#[test]
fn the_places_lead_where_the_notes_say() {
    for (code, field, len, to) in [
        (TYPES, 1, 5, TYPES_SEARCH),
        (HALVES, 1, 5, HALVES_BONE),
        (SCRIPTS, 1, 5, SCRIPTS_COLLECT),
        (BUFFERS_LOCK, 3, 7, RANGES),
        (START, 3, 7, OFFSETS),
        (PART_ASKED, 3, 7, PART_MAKER),
        (PASSES_EFFECT_READ, 3, 7, PASSES_EFFECT),
        (PASSES_TARGET_READ, 3, 7, PASSES_TARGET),
        (SHADOW_COPIED, 3, 7, SHADOW_NOW),
        (POINTS_CAMERAS, 2, 7, CAMERAS),
    ] {
        assert_eq!(leads(code.0, code.1, field, len), to, "title+{:#x}", code.0);
    }
    assert_eq!(leads(BUFFERS_LOCK.0 + 7, &BUFFERS_LOCK.1[7..], 1, 5), TAKE);
    assert_eq!(leads(START.0 + 7, &START.1[7..], 3, 7), ADDRESSES);
    assert_eq!(leads(SET_UP_WRITE.0, SET_UP_WRITE.1, 2, 7), SET_UP);
    let title = Title::open();
    // The first pool's address as a frame's end writes it, from where its buffers begin; and that it has one buffer.
    assert_eq!(leads(0x267_84B9, title.at(0x267_84B9, 7), 3, 7), STARTS);
    assert_eq!(leads(0x267_84DA, title.at(0x267_84DA, 7), 3, 7), ADDRESSES);
    assert_eq!(title.at(0x616_1460, 4), 1u32.to_le_bytes());
    assert_eq!(leads(0xBC_050A, title.at(0xBC_050A, 5), 1, 5), GIVE);
    assert_eq!(leads(0x2B8_3679, title.at(0x2B8_3679, 5), 1, 5), PART_REQUEST);
    assert_eq!(leads(0x2B8_3688, title.at(0x2B8_3688, 5), 1, 5), PART);
    // The branches whose ends are changed: the mixer's to the way out that keeps the lock, the frames' over the stop.
    assert_eq!(leads(MIXER.0, MIXER.1, 2, 6), 0x526_7CFB);
    assert_eq!((FRAMES.0 + 3).wrapping_add_signed(isize::from(FRAMES.1[2] as i8)), FRAMES_OUT.0);
    // The full pool's stop goes back to the answer "nothing", two bytes before the end of the ten.
    assert_eq!((POOL.0 + 9).wrapping_add_signed(isize::from(POOL_NEW[8] as i8)), POOL.0);
}

#[test]
fn each_stub_has_room() {
    // `larp_loader` `SLOT`.
    for code in [
        leave_if_equal(0, 1),
        mask_of_64(0),
        go_on(0, 1),
        wait_for_pools(0, 0),
        set_up_whole(0),
        look_again(0, 1),
        still_its_own(0x24, 0, 1),
        as_it_is_now(0, 0),
    ] {
        assert!(code.len() <= 48, "{}", code.len());
    }
}

#[test]
fn guards_are_left_out_by_name() {
    assert_eq!(left_out(None), Ok(vec![]));
    assert_eq!(left_out(Some(" on ")), Ok(vec![]));
    assert_eq!(left_out(Some("0")).unwrap().len(), GUARDS.len());
    assert_eq!(left_out(Some("-Mixer, -points")), Ok(vec![Mixer, Points]));
    assert_eq!(left_out(Some("-mixer,points")), Err("points".into()));
    for (i, (guard, _)) in GUARDS.iter().enumerate() {
        assert_eq!(*guard as usize, i);
    }
}

#[test]
fn the_mixer_gives_the_lock_back_with_nothing_to_mix() {
    static COUNT: AtomicU64 = AtomicU64::new(0);
    let site = 0x10;
    let page = Page::new(&[
        (0, &[0x85, 0xC9]), // test ecx, ecx
        (2, &[0xEB, (site - 4) as u8]),
        (site, &call(site, STUB, MIXER.1.len())),
        (site + 6, &[0xB8, 1, 0, 0, 0, 0xC3]), // mov eax, 1; ret: something to mix
        (0x40, &[0xB8, 2, 0, 0, 0, 0xC3]),     // mov eax, 2; ret: the way out that gives it back
        (STUB, &leave_if_equal(COUNT.as_ptr() as usize, 0x40 - (site + 5))),
    ]);
    // SAFETY: a whole function in memory of our own.
    let mix: extern "system" fn(u32) -> u32 = unsafe { std::mem::transmute(page.at(0)) };
    assert_eq!((mix(5), COUNT.load(Relaxed)), (1, 0));
    assert_eq!((mix(0), COUNT.load(Relaxed)), (2, 1));
}

/// The title's function to take an event, whole, with its mask or ours, over 40 free ones: what it hands out.
fn events_taken(count: &'static AtomicU64, ours: bool) -> Vec<u64> {
    let title = Title::open();
    let mut code = title.at(0x55D_43A0, 0x30).to_vec();
    let (free, events) = (0x1000, 0x1100);
    let put = |code: &mut Vec<u8>, at: usize, len: usize, field: usize, to: usize| {
        code[at + field..at + field + 4].copy_from_slice(&((to as i64 - (at + len) as i64) as i32).to_le_bytes());
    };
    // mov rax, [free]; lock cmpxchg [free], rdx; lea rax, [events]
    put(&mut code, 0, 7, 3, free);
    put(&mut code, 0x19, 9, 5, free);
    put(&mut code, 0x24, 7, 3, events);
    let mask = EVENTS.0 - 0x55D_43A0;
    let stub = mask_of_64(count.as_ptr() as usize);
    let there = call(mask, STUB, EVENTS.1.len());
    let mut parts: Vec<(usize, &[u8])> = vec![(0, &code), (STUB, &stub)];
    let all = ((1u64 << 40) - 1).to_le_bytes();
    parts.push((free, &all));
    if ours {
        parts.push((mask, &there));
    }
    let page = Page::new(&parts);
    // SAFETY: the title's function with its two addresses in our page, or with our mask in it.
    let take: extern "system" fn() -> u64 = unsafe { std::mem::transmute(page.at(0)) };
    (0..40).map(|_| (take() - page.at(events) as u64) / 8).collect()
}

#[test]
fn forty_events_are_forty() {
    static COUNT: AtomicU64 = AtomicU64::new(0);
    let title = events_taken(&COUNT, false);
    // The title's fault: the event after number 31 is none at all.
    assert_eq!(title[..32], (0..32).collect::<Vec<u64>>()[..]);
    assert_eq!((title[32], COUNT.load(Relaxed)), (64, 0));
    assert_eq!(events_taken(&COUNT, true), (0..40).collect::<Vec<u64>>());
    assert_eq!(COUNT.load(Relaxed), 9);
}

#[test]
fn a_list_without_a_finished_frame_goes_on() {
    static COUNT: AtomicU64 = AtomicU64::new(0);
    let site = 0x80;
    let page = Page::new(&[
        (0, &[0x89, 0xC8, 0xEB, (site - 4) as u8]), // mov eax, ecx; jmp <the stop>
        (0x40, &[0xC3]),                             // the return
        (site, &call(site, STUB, FRAMES.1.len())),
        (STUB, &go_on(COUNT.as_ptr() as usize, 0x40usize.wrapping_sub(site + 5))),
    ]);
    // SAFETY: a whole function in memory of our own.
    let list: extern "system" fn(u32) -> u32 = unsafe { std::mem::transmute(page.at(0)) };
    assert_eq!((list(7), COUNT.load(Relaxed)), (7, 1));
}

#[test]
fn a_file_without_a_type_has_the_type_of_none() {
    let record = [9u8; 16];
    // SAFETY: both records have sixteen bytes.
    unsafe {
        assert_eq!(*or_none(record.as_ptr()).add(0xE), 9);
        assert_eq!(*or_none(std::ptr::null()).add(0xE), 255);
    }
}

#[test]
fn an_allocation_waits_for_its_pools() {
    static IS: AtomicU8 = AtomicU8::new(0);
    assert!(!is_set_up(&IS, Duration::from_millis(5)));
    let set_up = std::thread::spawn(|| {
        std::thread::sleep(Duration::from_millis(30));
        IS.store(1, Release);
    });
    assert!(is_set_up(&IS, Duration::from_secs(20)));
    set_up.join().unwrap();
    assert!(is_set_up(&IS, Duration::ZERO));
}

/// As much of the title's image as its function for frame memory (title+0x31e30) and the end of the pools' set-up use, each byte as far
/// from the others as there; what is not of the file is nought.
struct Image(*mut u8);

// SAFETY: memory that any thread may use; the tests order what they write there.
unsafe impl Sync for Image {}

impl Image {
    const LEN: usize = 0x77B_0000;
    /// `cmp dword [here], 5; mov [there], ax`, then [`SET_UP_WRITE`].
    const ASKED: usize = 0xCC_88E8;

    fn new(title: &Title) -> Self {
        // SAFETY: memory of our own, written inside the pages that are there.
        unsafe {
            let image = VirtualAlloc(std::ptr::null(), Self::LEN, 0x2000, 0x40);
            assert!(!image.is_null());
            // The function, the three that it calls, and its table of steps; the number of its thread's data, and the pools.
            for (at, len) in [(0x3_1E30, 0x2B0), (0x1F_4510, 0x10), (0x55B_0C00, 0x10), (0x55B_0890, 0x30), (0x620_85C0, 0x40)] {
                assert!(!VirtualAlloc(image.add(at), len, 0x1000, 0x40).is_null());
                std::ptr::copy_nonoverlapping(title.at(at, len).as_ptr(), image.add(at), len);
            }
            // The set-up's end from the question whose answer its branch takes, and that answer given back in place of the branch.
            assert!(!VirtualAlloc(image.add(Self::ASKED), 0x20, 0x1000, 0x40).is_null());
            std::ptr::copy_nonoverlapping(title.at(Self::ASKED, 21).as_ptr(), image.add(Self::ASKED), 21);
            std::ptr::copy_nonoverlapping([0x0Fu8, 0x97, 0xC0, 0xC3].as_ptr(), image.add(Self::ASKED + 21), 4); // seta al; ret
            for at in [0x6E0_8B2C, OFFSETS] {
                assert!(!VirtualAlloc(image.add(at), 4, 0x1000, 0x04).is_null());
            }
            // Its lock's set-up is over.
            image.add(0x77A_E4C8).cast::<i32>().write(i32::MIN);
            Self(image)
        }
    }

    fn set<T>(&self, at: usize, to: T) {
        // SAFETY: called for the pools' page alone, which is there.
        unsafe { self.0.add(at).cast::<T>().write_volatile(to) }
    }
}

impl Drop for Image {
    fn drop(&mut self) {
        // SAFETY: the memory made in `new`.
        unsafe { VirtualFree(self.0, 0, 0x8000) };
    }
}

/// The title's own function, asked before its pools are set up or while they are, gives what it gives with them set up: from either end,
/// of the first pool, whose address the set-up leaves out, and of another, whose room begins 0x40 bytes behind its buffer.
#[test]
fn a_search_for_room_waits_till_the_pools_are_set_up() {
    const WORDS: usize = 0x77A_E340;
    const BUFFER: u64 = 0x7000_0000_0000;
    let image = Image::new(&Title::open());
    let base = image.0 as usize;
    BASE.store(base, Release);
    // SAFETY: the functions' code as it is in the title, which nothing runs yet.
    unsafe { place(Start, base) }.unwrap();
    // SAFETY: the search, with its five arguments: bytes, the end, the steps' number, the alignment, the pool; and the set-up's end.
    let (ask, end) = unsafe {
        let ask: extern "system" fn(usize, u32, u32, usize, u32) -> u64 = std::mem::transmute(base + 0x3_1E30);
        let end: extern "system" fn() -> u8 = std::mem::transmute(base + Image::ASKED);
        (ask, end)
    };
    for (pool, top, given, word) in [
        (2, 1, 0x7000_0000_FD00, 0xFCC0u64 << 32),
        (2, 0, 0x7000_0000_0100, 0x1_0000 << 32 | 0x3C0),
        (0, 1, 0x7000_0000_FD00, 0xFD00 << 32),
        (0, 0, 0x7000_0000_0000, 0x1_0000 << 32 | 0x300),
    ] {
        let behind = if pool == 0 { 0 } else { 0x40 };
        // Asked before each of the set-up's three writes, in the title's order, and after them.
        for asked_at in 0..4 {
            image.set(SET_UP, 0u8);
            image.set(WORDS + 8 * pool, 0u64);
            image.set(ADDRESSES + 8 * pool, 0u64);
            image.set(STARTS + 24 * pool, BUFFER);
            let waited = ACTED[Start as usize].load(Relaxed);
            std::thread::scope(|s| {
                let mut asked = None;
                for step in 0..4 {
                    if step == asked_at {
                        asked = Some(s.spawn(move || ask(0x300, top, 0, 0x100, pool as u32)));
                        std::thread::sleep(Duration::from_millis(20));
                    }
                    match step {
                        0 => image.set(WORDS + 8 * pool, 0x1_0000u64 << 32),
                        1 if pool != 0 => image.set(ADDRESSES + 8 * pool, BUFFER + behind),
                        2 => assert_eq!(end(), 0),
                        _ => {}
                    }
                }
                assert_eq!(asked.unwrap().join().unwrap(), given, "pool {pool}, top {top}, asked at {asked_at}");
            });
            // SAFETY: the pool's word.
            assert_eq!(unsafe { ((base + WORDS + 8 * pool) as *const u64).read() }, word, "pool {pool}, top {top}, asked at {asked_at}");
            if asked_at == 3 {
                assert_eq!(ACTED[Start as usize].load(Relaxed), waited, "it did not wait");
            }
        }
    }
    // The branch behind the last write still asks what was asked before it.
    image.set(0x77A_E19C, 6u32);
    assert_eq!(end(), 1);
}

#[test]
fn a_bone_past_the_last_is_none() {
    // Two pieces with 3 and 2 bones.
    let mut pieces = [[0u8; 0x70]; 2];
    pieces[0][BONES] = 3;
    pieces[1][BONES] = 2;
    let mut skeleton = [0u8; 0x28];
    skeleton[PIECES] = 2;
    for (i, piece) in pieces.iter().enumerate() {
        skeleton[FIRST_PIECE + 8 * i..][..8].copy_from_slice(&(piece.as_ptr() as u64).to_le_bytes());
    }
    let at = skeleton.as_ptr() as usize;
    // SAFETY: a skeleton with two pieces, laid out as the title's.
    let there: Vec<i32> = (-2..8).filter(|&n| unsafe { has_bone(at, n) }).collect();
    assert_eq!(there, [0, 1, 2, 3, 4]);
    // SAFETY: nought is no skeleton.
    assert!(!unsafe { has_bone(0, 0) });
}

#[test]
fn a_request_whose_event_went_is_looked_at_again() {
    static COUNT: AtomicU64 = AtomicU64::new(0);
    let site = 0x20;
    #[rustfmt::skip]
    let page = Page::new(&[
        (0, &[0x57, 0x41, 0x54, 0x48, 0x89, 0xCF, 0xEB, (site - 8) as u8]), // push rdi, r12; mov rdi, rcx; jmp
        (site, &call(site, STUB, REQUESTS.1.len())),
        (site + REQUESTS.1.len(), &[0x4C, 0x01, 0xE0, 0x41, 0x5C, 0x5F, 0xC3]), // add rax, r12; pop r12, rdi; ret
        (0x60, &[0xB8, 1, 0, 0, 0, 0x41, 0x5C, 0x5F, 0xC3]), // mov eax, 1: the loop's look
        (STUB, &look_again(COUNT.as_ptr() as usize, 0x60 - (site + 5))),
    ]);
    // SAFETY: a whole function in memory of our own.
    let look: extern "system" fn(*const u64) -> u64 = unsafe { std::mem::transmute(page.at(0)) };
    assert_eq!(look([0, 0, 0x55].as_ptr()), 0xFFFF_FFFF_0000_0055);
    assert_eq!(COUNT.load(Relaxed), 0);
    assert_eq!((look([0u64; 3].as_ptr()), COUNT.load(Relaxed)), (1, 1));
}

#[test]
fn the_newest_points_that_fit_stay() {
    // 256 distances: one for each camera of the thing itself and of every point.
    assert_eq!([0, 1, 2, 6].map(most_points), [127, 127, 84, 35]);
    for cameras in 0..7 {
        assert!((most_points(cameras) + 1) * (cameras + 1).max(2) <= ROOM);
    }
    let mut points: Vec<[u32; 8]> = (0..200).map(|n| [n; 8]).collect();
    let mut thing = vec![0u8; 0x4D8];
    thing[POINT_COUNT..][..4].copy_from_slice(&200u32.to_le_bytes());
    thing[POINT_LIST..][..8].copy_from_slice(&(points.as_mut_ptr() as u64).to_le_bytes());
    let at = thing.as_mut_ptr() as usize;
    // SAFETY: a thing with a list of 200 points of 32 bytes.
    unsafe {
        assert!(!cut(at, 200));
        assert!(cut(at, 127));
        assert_eq!(read::<u32>(at + POINT_COUNT), 127);
    }
    assert!(points[..127].iter().enumerate().all(|(i, p)| *p == [i as u32 + 73; 8]));
}

#[test]
fn who_is_out_of_the_list_leaves_at_once() {
    static COUNT: AtomicU64 = AtomicU64::new(0);
    for (list, field) in [(FIRST_LIST, 0x24usize), (SECOND_LIST, 0x54)] {
        assert_eq!(usize::from(list.1[3]), field);
        let before = COUNT.load(Relaxed);
        let page = Page::new(&[
            (0, &call(0, STUB, 7)),
            (7, &[0x74, 0x04, 0x44, 0x89, 0xC0, 0xC3]),       // jz <none>; mov eax, r8d; ret
            (13, &[0xB8, 0xFF, 0, 0, 0, 0xC3]),               // none: mov eax, 255; ret
            (0x40, &[0xB8, 0, 1, 0, 0, 0xC3]),                // the end: mov eax, 256; ret
            (STUB, &still_its_own(list.1[3], COUNT.as_ptr() as usize, 0x40 - 5)),
        ]);
        // SAFETY: a whole function in memory of our own.
        let leave: extern "system" fn(*const u32, *const u64) -> u32 = unsafe { std::mem::transmute(page.at(0)) };
        let mut registry = [0u32; 0x20];
        let entry = [0, registry.as_ptr() as u64];
        assert_eq!(leave(registry.as_ptr(), entry.as_ptr()), 255);
        registry[field / 4] = 12;
        assert_eq!(leave(registry.as_ptr(), entry.as_ptr()), 12);
        assert_eq!(COUNT.load(Relaxed), before);
        assert_eq!(leave(registry.as_ptr(), [0, 0].as_ptr()), 256);
        assert_eq!(COUNT.load(Relaxed), before + 1);
    }
}

/// Runs the code that takes one test out of a queue, with its two addresses in our page: whether it goes on, the tests in all, and
/// the queue behind it.
fn test_taken(code: &[u8; 47], all_field: usize, queue: &[u64], out: usize) -> (bool, u8, Vec<u64>) {
    extern "system" fn moved(to: *mut u8, from: *const u8, len: usize) {
        // SAFETY: the queue's own places.
        unsafe { std::ptr::copy(from, to, len) }
    }
    let (site, all) = (0x100, 0x1000);
    let next = site - 0x22;
    let mut code = code.to_vec();
    let aim = |code: &mut Vec<u8>, field: usize, end: usize, to: usize| {
        code[field..field + 4].copy_from_slice(&((to as i64 - (site + end) as i64) as i32).to_le_bytes());
    };

    aim(&mut code, all_field, all_field + 4, all);
    let call_at = code.iter().rposition(|&b| b == 0xE8).unwrap();
    aim(&mut code, call_at + 1, call_at + 5, 0x1800);
    let mut mover = vec![0x48, 0xB8];
    mover.extend((moved as *const () as u64).to_le_bytes());
    mover.extend([0xFF, 0xE0]);
    #[rustfmt::skip]
    let before: &[u8] = &[
        0x53, 0x56, 0x41, 0x54, 0x41, 0x57, 0x48, 0x83, 0xEC, 0x28, // push rbx, rsi, r12, r15; sub rsp, 28h
        0x48, 0x89, 0xCE, 0x49, 0x89, 0xD4, 0x4C, 0x89, 0xC3, 0x4D, 0x89, 0xCF, // mov rsi, rcx; r12, rdx; rbx, r8; r15, r9
        0xE9, 0xE5, 0, 0, 0, // jmp <site>
    ];
    let leaves = |answer: u8| [0xB8, answer, 0, 0, 0, 0x48, 0x83, 0xC4, 0x28, 0x41, 0x5F, 0x41, 0x5C, 0x5E, 0x5B, 0xC3];
    let page = Page::new(&[
        (0, before),
        (next, &leaves(1)),
        (site, &code),
        (site + 47, &leaves(0)),
        (0x1800, &mover),
        (all, &[9]),
    ]);
    // The queue: its length at +4, its places from +8 on.
    let mut memory = vec![(queue.len() as u64) << 32];
    memory.extend(queue);
    let mut test = [0xFFu8; 0x28];
    // SAFETY: the code between a prologue and two ends of its own, over the queue and the test above.
    unsafe {
        let run: extern "system" fn(*mut u64, *mut u8, *mut u64, *mut u64) -> u32 = std::mem::transmute(page.at(0));
        let places = memory.as_mut_ptr().add(1);
        let on = run(memory.as_mut_ptr(), test.as_mut_ptr(), places.add(out), places) != 0;
        assert_eq!(test[0x20..0x24], [0; 4]);
        let left = (memory[0] >> 32) as usize;
        (on, *(page.at(all) as *const u8), memory[1..1 + left].to_vec())
    }
}

#[test]
fn a_queue_of_tests_ends_with_its_own() {
    // Both decrement what is counted in all, and take the same place out.
    for out in 0..4 {
        let queue = [10, 11, 12, 13];
        let title = test_taken(TESTS.1.try_into().unwrap(), 18, &queue, out);
        let ours = test_taken(&TESTS_NEW, 16, &queue, out);
        assert_eq!(title, ours);
        assert_eq!((title.0, title.1, title.2.len(), title.2.contains(&queue[out])), (true, 8, 3, false));
    }
    // With its last test gone the title goes on, over a queue of none; ours ends.
    assert_eq!(test_taken(TESTS.1.try_into().unwrap(), 18, &[10], 0), (true, 8, vec![]));
    assert_eq!(test_taken(&TESTS_NEW, 16, &[10], 0), (false, 8, vec![]));
    // And in the title's own place both speak of the same count and the same function.
    assert_eq!(leads(TESTS.0 + 16, &TESTS.1[16..], 2, 6), leads(TESTS.0 + 13, &TESTS_NEW[13..], 3, 7));
    assert_eq!(leads(TESTS.0 + 32, &TESTS.1[32..], 1, 5), leads(TESTS.0 + 33, &TESTS_NEW[33..], 1, 5));
}

#[test]
fn the_shadow_takes_the_effect_as_it_is_now() {
    static COUNT: AtomicU64 = AtomicU64::new(0);
    static NOW: AtomicU64 = AtomicU64::new(0);
    let page = Page::new(&[
        (0, &[0x56, 0x48, 0x89, 0xCE]), // push rsi; mov rsi, rcx
        (4, &call(4, STUB, SHADOW.1.len())),
        (11, &[0x48, 0x89, 0xC8, 0x5E, 0xC3]), // mov rax, rcx; pop rsi; ret
        (STUB, &as_it_is_now(NOW.as_ptr() as usize, COUNT.as_ptr() as usize)),
    ]);
    // SAFETY: a whole function in memory of our own.
    let effect: extern "system" fn(*const u8) -> u64 = unsafe { std::mem::transmute(page.at(0)) };
    let mut thing = vec![0u8; 0x49E8];
    thing[0x49E0] = 5;
    NOW.store(5, Relaxed);
    assert_eq!((effect(thing.as_ptr()), COUNT.load(Relaxed)), (5, 0));
    NOW.store(6, Relaxed);
    assert_eq!((effect(thing.as_ptr()), COUNT.load(Relaxed)), (6, 1));
}

#[test]
fn the_scripts_things_are_collected_until_none_is_left() {
    let mut left = 3;
    let ran = until_none(|| {
        left -= 1;
        left > 0
    });
    assert_eq!((ran, left), (3, 0));
    assert_eq!(until_none(|| true), COLLECTIONS);
    // The title's one collection was enough where the second finds nothing.
    for (answers, left) in [(&[false][..], false), (&[true, false], false), (&[true, true, false], true)] {
        let mut answers = answers.iter();
        assert_eq!(some_left(until_none(|| *answers.next().unwrap())), left);
    }
}
