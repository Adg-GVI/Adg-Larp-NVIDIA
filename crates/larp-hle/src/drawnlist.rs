//! C3CH3: the title's list of all that a frame draws, longer and with an end. `docs/topics/chapter3-play.md`.
//!
//! The visibility scan writes one record of 0x20 bytes for each entity it finds into one static list
//! (title+0x940bff0), whose workers each add up to 320 at a time (`FUN_144f2aad0`). It has room for 47,500. The title
//! notes that number beside the list's address (`FUN_14080d250`) and never reads it: the adding is a bare `lock xadd` on
//! the list's end. That end is kept right behind the last record, so the 47,501st writes an entity's address over it,
//! and from there on records go into that entity and what follows it in the heap. Run c3ch3run3 ended so (object distance
//! 4): the walk back from the end (`FUN_140d31110`) at 0x25ca00000, a pointer of the sound mixer's overwritten.
//!
//! Now 64,000. The list, the table of its pieces before it and that table's counter are one object (the code reaches the
//! list from the table's address too), so the three move together to a block of ours with room behind them
//! (`larp_loader::move_data`, which finds the instructions itself). No more than that: a record keeps a number of 16 bits
//! that is given out once a record (`flags >> 1 & 0xffff`). What reads the list counts its records and grows its own
//! arrays. The adding is ours: it takes what still fits, leaves the rest out of that frame, and counts both.
//!
//! The table of pieces (5,500) has no end either, and no reader in this build: past it a piece is counted only.

use std::sync::atomic::{AtomicU32, AtomicU64, AtomicUsize, Ordering::Relaxed};

/// The build these offsets are of (blake3 of the title's executable).
const BUILD: &str = "b99f876b74d4a77f03af5f878223b27bd647b5c35a79d5decd9f716504239e93";

/// The table of pieces (16 bytes each), its counter behind it, and the list, up to the list's end pointer.
const TABLE: usize = 0x93f_6820;
const PIECES: u32 = 5_500;
const LIST: usize = 0x1_57d0;
const RECORD: usize = 0x20;
const TITLE_RECORDS: u32 = 47_500;
/// The instructions of this build that address them.
const SITES: u32 = 46;
/// The records there is room for now.
const RECORDS: u32 = 64_000;
/// Records left free by the workers for the main thread's own adding (`FUN_1425e6310`, a few entities, when no scan runs).
const SPARE: u32 = 256;

/// The one call of the adding (`FUN_144f2aa50` of `FUN_144f2aad0(scan, batch)`).
const ADD: usize = 0x4f2_aa90;
const ADD_CALL: [u8; 5] = [0xE8, 0x3B, 0x00, 0x00, 0x00];
#[cfg(test)]
const ADD_FN: usize = 0x4f2_aad0;
/// In the scan's parameters: the addresses of the list, of its end, of the table and of the table's counter.
const AT_LIST: usize = 0x2_8570;
const AT_END: usize = 0x2_8578;
const AT_TABLE: usize = 0x2_8588;
const AT_PIECE: usize = 0x2_8590;
/// In a batch: the records in it, and the first.
const BATCH_COUNT: usize = 4;
const BATCH_RECORDS: usize = 0x10;

/// The list's room.
static ROOM: AtomicU32 = AtomicU32::new(TITLE_RECORDS);
/// The longest list, the most pieces, the records added past the title's own room and those left out, since the last line.
static LONGEST: AtomicU32 = AtomicU32::new(0);
static MOST_PIECES: AtomicU32 = AtomicU32::new(0);
static PAST: AtomicU64 = AtomicU64::new(0);
static LEFT_OUT: AtomicU64 = AtomicU64::new(0);
/// Since the start.
static LONGEST_ALL: AtomicU32 = AtomicU32::new(0);
static PAST_ALL: AtomicU64 = AtomicU64::new(0);
static LEFT_OUT_ALL: AtomicU64 = AtomicU64::new(0);

/// Takes room for up to `asked` records at the `end` of the list at `list`, which may hold `most`: how many there were,
/// and how many of these fit.
fn reserve(end: &AtomicUsize, list: usize, most: u32, asked: u32) -> (u32, u32) {
    let mut was = end.load(Relaxed);
    loop {
        let before = u32::try_from(was.wrapping_sub(list) / RECORD).unwrap_or(u32::MAX);
        let fit = asked.min(most.saturating_sub(before));
        if fit == 0 {
            return (before, 0);
        }
        match end.compare_exchange_weak(was, was + fit as usize * RECORD, Relaxed, Relaxed) {
            Ok(_) => return (before, fit),
            Err(now) => was = now,
        }
    }
}

/// C3GAMECPU: what the records are for (`LARP_DRAWN_KINDS=1`, a test's count; docs/topics/title-cpu.md "What the
/// drawn list is for"). A record's word at +0x10 is a byte and above it a bit for each view that sees the entity; the
/// title keeps which bits are the picture's (one mask), the shadows' (two) and the ray-tracing scene's.
const PICTURE: usize = 0x98e_6410;
const SHADOWS: [usize; 2] = [0x98e_6418, 0x98e_6420];
const RAYS: usize = 0x98e_6428;
/// The entity's kind: four bits of the record's last word (`FUN_144f2ab60`).
const KIND: u32 = 33;
/// The title's image, once the count is asked for.
static COUNTED_AT: AtomicUsize = AtomicUsize::new(0);
/// Records by what sees them (bit 0 the picture, 1 a shadow, 2 the ray-tracing scene; none of them: another view), by kind.
static SEEN: [[AtomicU64; 16]; 8] = [const { [const { AtomicU64::new(0) }; 16] }; 8];
/// The title's views (`FUN_142607b90`): a pointer to an array of them and its length (u16 behind it); a view's type is
/// the word at +8, its bit's number the byte at +0xc.
const VIEWS: usize = 0x983_c0e0;
/// Records by the bits of the views that see them: all, and those no other view sees; those no view sees.
static OF_BIT: [[AtomicU64; 56]; 2] = [const { [const { AtomicU64::new(0) }; 56] }; 2];
static UNSEEN: AtomicU64 = AtomicU64::new(0);

/// By bit the records it is set in, and those it alone is set in; the records with none.
fn bits(records: &[[u64; 4]]) -> ([[u32; 56]; 2], u32) {
    let (mut n, mut none) = ([[0; 56]; 2], 0);
    for r in records {
        let mut views = r[2] >> 8;
        none += u32::from(views == 0);
        if views.is_power_of_two() {
            n[1][views.trailing_zeros() as usize] += 1;
        }
        while views != 0 {
            n[0][views.trailing_zeros() as usize] += 1;
            views &= views - 1;
        }
    }
    (n, none)
}

/// The type of the view of each bit the title has given out; the last where several share one.
fn view_types(base: usize) -> [Option<u32>; 64] {
    let mut types = [None; 64];
    // SAFETY: the title's array of its views, made before the first frame and kept until it ends.
    unsafe {
        let views = ((base + VIEWS) as *const usize).read_volatile();
        if views != 0 {
            let (array, n) = ((views as *const usize).read(), ((views + 8) as *const u16).read());
            for i in 0..usize::from(n) {
                let view = ((array + i * 8) as *const usize).read();
                if view != 0 {
                    types[usize::from(((view + 0xc) as *const u8).read() & 63)] = Some(((view + 8) as *const u32).read());
                }
            }
        }
    }
    types
}

/// Lists begun: a batch that found the list empty.
static LISTS: AtomicU64 = AtomicU64::new(0);

/// The batch's records by what sees them and by kind.
fn kinds(records: &[[u64; 4]], picture: u64, shadows: u64, rays: u64) -> [[u32; 16]; 8] {
    let mut n = [[0; 16]; 8];
    for r in records {
        let views = r[2] >> 8;
        let seen = usize::from(views & picture != 0) | usize::from(views & shadows != 0) << 1 | usize::from(views & rays != 0) << 2;
        n[seen][(r[3] >> KIND & 0xf) as usize] += 1;
    }
    n
}

fn count_kinds(base: usize, records: &[[u64; 4]], first: bool) {
    // SAFETY: four words of the title's data, written when its views are made.
    let [picture, a, b, rays] = [PICTURE, SHADOWS[0], SHADOWS[1], RAYS].map(|at| unsafe { ((base + at) as *const u64).read_volatile() });
    for (row, sums) in kinds(records, picture, a | b, rays).iter().zip(&SEEN) {
        for (n, sum) in row.iter().zip(sums).filter(|(n, _)| **n > 0) {
            sum.fetch_add(u64::from(*n), Relaxed);
        }
    }
    let (n, none) = bits(records);
    for (sum, n) in OF_BIT.iter().flatten().zip(n.iter().flatten()).filter(|(_, n)| **n > 0) {
        sum.fetch_add(u64::from(*n), Relaxed);
    }
    UNSEEN.fetch_add(u64::from(none), Relaxed);
    LISTS.fetch_add(u64::from(first), Relaxed);
}

fn kinds_line() {
    let lists = LISTS.swap(0, Relaxed).max(1);
    let n: Vec<Vec<u64>> = SEEN.iter().map(|row| row.iter().map(|n| n.swap(0, Relaxed) / lists).collect()).collect();
    let words = ["other", "picture", "shadow", "picture+shadow", "rays", "picture+rays", "shadow+rays", "all"];
    let by: Vec<String> = (words.iter().zip(&n))
        .filter(|(_, row)| row.iter().sum::<u64>() > 0)
        .map(|(word, row)| {
            let mut kinds: Vec<(usize, u64)> = row.iter().copied().enumerate().filter(|k| k.1 > 0).collect();
            kinds.sort_by_key(|k| std::cmp::Reverse(k.1));
            let kinds: Vec<String> = kinds.iter().take(6).map(|(k, n)| format!("{k}:{n}")).collect();
            format!("{word}={} ({})", row.iter().sum::<u64>(), kinds.join(" "))
        })
        .collect();
    tracing::info!(target: "larp_hle::dropit", "c3gamecpu drawn for: lists={lists} a list: {}", by.join(", "));
    let types = view_types(COUNTED_AT.load(Relaxed));
    let mut views: Vec<(u64, u64, usize)> =
        (0..56).map(|bit| (OF_BIT[1][bit].swap(0, Relaxed) / lists, OF_BIT[0][bit].swap(0, Relaxed) / lists, bit)).collect();
    views.retain(|v| v.1 > 0);
    views.sort_unstable_by(|a, b| b.cmp(a));
    let views: Vec<String> = views
        .iter()
        .map(|(alone, all, bit)| format!("{}@{bit}={all}/{alone}", types[*bit].map_or("?".to_owned(), |t| format!("{t:#x}"))))
        .collect();
    tracing::info!(
        target: "larp_hle::dropit",
        "c3gamecpu drawn views: none={} type@bit=records/for_it_alone a list: {}",
        UNSEEN.swap(0, Relaxed) / lists,
        views.join(" ")
    );
}

/// In place of the title's adding: the batch's records at the list's end, as many as fit, and the piece in the table.
extern "system" fn add(scan: *const usize, batch: *const u8) {
    // SAFETY: the scan's parameters and the worker's batch, as the title's own function reads them.
    let (asked, list, end, table, piece) = unsafe {
        let scan = *scan;
        let at = |field: usize| *((scan + field) as *const usize);
        (
            *batch.add(BATCH_COUNT).cast::<u32>(),
            at(AT_LIST),
            &*(at(AT_END) as *const AtomicUsize),
            at(AT_TABLE) as *mut [usize; 2],
            &*(at(AT_PIECE) as *const AtomicU32),
        )
    };
    if asked == 0 {
        return;
    }
    let (before, fit) = reserve(end, list, ROOM.load(Relaxed) - SPARE, asked);
    let after = before.saturating_add(fit);
    if after > LONGEST.load(Relaxed) {
        LONGEST.fetch_max(after, Relaxed);
    }
    if after > TITLE_RECORDS {
        PAST.fetch_add(u64::from(fit.min(after - TITLE_RECORDS)), Relaxed);
    }
    if fit < asked {
        LEFT_OUT.fetch_add(u64::from(asked - fit), Relaxed);
    }
    if fit == 0 {
        return;
    }
    let to = list + before as usize * RECORD;
    // SAFETY: `fit` records of the batch into the room just taken for them, which nothing else writes.
    unsafe { std::ptr::copy_nonoverlapping(batch.add(BATCH_RECORDS), to as *mut u8, fit as usize * RECORD) };
    let base = COUNTED_AT.load(Relaxed);
    if base != 0 {
        // SAFETY: the records just written, this thread's alone; `RECORD` bytes each.
        count_kinds(base, unsafe { std::slice::from_raw_parts(to as *const [u64; 4], fit as usize) }, before == 0);
    }
    let n = piece.fetch_add(1, Relaxed);
    if n < PIECES {
        // SAFETY: an entry of the table, this thread's alone.
        unsafe { table.add(n as usize).write([to, fit as usize]) };
    }
    if n >= MOST_PIECES.load(Relaxed) {
        MOST_PIECES.fetch_max(n + 1, Relaxed);
    }
}

fn line() {
    let [longest, pieces] = [&LONGEST, &MOST_PIECES].map(|n| n.swap(0, Relaxed));
    let [past, left_out] = [&PAST, &LEFT_OUT].map(|n| n.swap(0, Relaxed));
    let peak = LONGEST_ALL.fetch_max(longest, Relaxed).max(longest);
    let past_all = PAST_ALL.fetch_add(past, Relaxed) + past;
    let left_out_all = LEFT_OUT_ALL.fetch_add(left_out, Relaxed) + left_out;
    let room = ROOM.load(Relaxed);
    // (Records lie past the title's room only if the list was that long, and one is left out only when it was full.)
    let check = (past_all > 0) == (peak > TITLE_RECORDS) && (left_out_all == 0 || peak + SPARE >= room) && peak <= room;
    tracing::info!(
        target: "larp_hle::dropit",
        "c3ch3 drawn: longest={longest} peak={peak} of={room} past_title={past} past_title_all={past_all} \
         left_out={left_out} left_out_all={left_out_all} pieces={pieces} of_pieces={PIECES} check={}",
        if check { "ok" } else { "parts" },
    );
    if left_out > 0 {
        tracing::warn!("c3ch3 drawn: {left_out} records of visible entities left out in 5 s: the list of {room} was full");
    }
}

/// The three as one range to move, with the list's new room.
fn moved() -> larp_loader::Moved {
    let bytes = |records: u32| (LIST + records as usize * RECORD) as u32;
    larp_loader::Moved { rva: TABLE as u32, len: bytes(TITLE_RECORDS), room: bytes(RECORDS), sites: SITES, extra: &[], fields: &[] }
}

/// Moves the list and places its adding (`LARP_DRAWN_LIST=0`: the list stays where and as long as the title has it, and
/// still has an end). Call before any other hook is placed (a detour's copy of an instruction would not follow the move)
/// and before the title runs.
pub fn install(blake3_hex: &str, base: usize) {
    if blake3_hex != BUILD {
        tracing::warn!("title patch: another build of the title: its list of what is drawn stays as it is");
        return;
    }
    // SAFETY: the call's bytes are compared; the hook has the signature of the function the call named and lives as long as
    // the process; no title code runs yet.
    if let Err(e) = unsafe { larp_loader::call_site(base + ADD, &ADD_CALL, add as *const () as usize) } {
        tracing::warn!("title patch: the adding to the drawn list at title+{ADD:#x} not placed: {e}; the list stays the title's");
        return;
    }
    if std::env::var("LARP_DRAWN_LIST").is_ok_and(|v| v.trim() == "0") {
        tracing::info!("title patch: the list of what is drawn has the title's {TITLE_RECORDS} records, and an end (LARP_DRAWN_LIST=0)");
    } else {
        // SAFETY: the range is for this exact image (its hash), mapped at `base`; no title code has run and no hook that
        // copied an instruction is placed.
        match unsafe { larp_loader::move_data(base, &[moved()]) } {
            Ok(_) => {
                ROOM.store(RECORDS, Relaxed);
                tracing::info!(
                    "title patch: the list of what is drawn has {RECORDS} records, the title's {TITLE_RECORDS} \
                     (title+{TABLE:#x} moved, {SITES} instructions aimed at it; LARP_DRAWN_LIST=0: its own)"
                );
            }
            Err(e) => tracing::warn!("title patch: the list of what is drawn not moved: {e}; it keeps {TITLE_RECORDS} records"),
        }
    }
    larp_gpu::threadset::each_step(line);
    if std::env::var("LARP_DRAWN_KINDS").is_ok_and(|v| v.trim() == "1") {
        COUNTED_AT.store(base, Relaxed);
        larp_gpu::threadset::each_step(kinds_line);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows_sys::Win32::System::Memory::{
        MEM_COMMIT, MEM_RELEASE, MEM_RESERVE, PAGE_EXECUTE_READWRITE, VirtualAlloc, VirtualFree,
    };

    /// The scan's parameters as `FUN_14080d250` fills them, for a list of ours.
    fn parameters(list: usize, end: usize, table: usize, piece: usize) -> Vec<usize> {
        let mut p = vec![0usize; AT_PIECE / 8 + 1];
        for (at, value) in [(AT_LIST, list), (AT_END, end), (AT_TABLE, table), (AT_PIECE, piece)] {
            p[at / 8] = value;
        }
        p
    }

    /// Eight threads add three times what fits: every record that got in is there once and whole, the end stands at the
    /// last of them, and what lies behind the list (in the title: the end itself) is as it was.
    #[test]
    fn a_full_list_ends_where_its_room_ends() {
        const GUARD: u64 = 0x5AFE_5AFE_5AFE_5AFE;
        const BATCH: u32 = 320;
        let most = TITLE_RECORDS - SPARE;
        let mut list = vec![[0u64; 4]; TITLE_RECORDS as usize + 400];
        list[most as usize..].fill([GUARD; 4]);
        let mut table = vec![[0usize; 2]; PIECES as usize];
        let first = list.as_mut_ptr() as usize;
        let end = AtomicUsize::new(first);
        let piece = AtomicU32::new(0);
        let p = parameters(first, &raw const end as usize, table.as_mut_ptr() as usize, &raw const piece as usize);
        let scan = p.as_ptr() as usize;
        ROOM.store(TITLE_RECORDS, Relaxed);
        let batches = most / BATCH * 3 / 8;
        std::thread::scope(|s| {
            for thread in 0..8u64 {
                s.spawn(move || {
                    for b in 0..u64::from(batches) {
                        // The batch's header (its room, its count), then its records.
                        let mut batch = vec![0u64; 2 + 4 * BATCH as usize];
                        batch[0] = u64::from(BATCH) << 32 | 0x140;
                        for r in 0..u64::from(BATCH) {
                            let id = (thread * u64::from(batches) + b) * u64::from(BATCH) + r + 1;
                            batch[2 + 4 * r as usize..][..4].fill(id);
                        }
                        add(&raw const scan, batch.as_ptr().cast());
                    }
                });
            }
        });
        assert_eq!(end.load(Relaxed), first + most as usize * RECORD);
        assert!(list[most as usize..].iter().all(|r| *r == [GUARD; 4]));
        let mut ids: Vec<u64> = list[..most as usize].iter().map(|r| if r[1..] == [r[0]; 3] { r[0] } else { 0 }).collect();
        ids.sort_unstable();
        ids.dedup();
        assert!(ids[0] > 0 && ids.len() == most as usize, "{} of {most}, first {}", ids.len(), ids[0]);
        assert_eq!(LONGEST.load(Relaxed), most);
        assert_eq!(LEFT_OUT.load(Relaxed), u64::from(8 * batches * BATCH - most));
        assert_eq!(PAST.load(Relaxed), 0);
        // The pieces name every record once.
        let pieces = piece.load(Relaxed) as usize;
        assert_eq!(table[..pieces].iter().map(|t| t[1]).sum::<usize>(), most as usize);
        assert!(table[..pieces].iter().all(|t| (first..end.load(Relaxed)).contains(&t[0])));
    }

    /// A record counts once, by all that sees it and by its kind.
    #[test]
    fn the_records_are_counted_by_what_sees_them() {
        let record = |views: u64, kind: u64| [0, 0, views << 8 | 0xff, kind << KIND | 1 << 40];
        let n = kinds(&[record(0b0001, 3), record(0b1000, 3), record(0b1000, 3), record(0b1111, 12), record(0b10000, 4)], 1, 0b110, 0b1000);
        assert_eq!((n[1][3], n[4][3], n[7][12], n[0][4]), (1, 2, 1, 1));
        assert_eq!(n.iter().flatten().sum::<u32>(), 5);
        // By the views' own bits: in all, and alone.
        let (n, none) = bits(&[record(0b0001, 3), record(0b0101, 3), record(1 << 55, 3), record(0, 3)]);
        assert_eq!((n[0][0], n[1][0], n[0][2], n[1][2], n[1][55], none), (2, 1, 1, 0, 1, 1));
    }

    /// Our numbers against each other, and the title's bounds on the room.
    #[test]
    fn the_room_is_within_the_titles_other_limits() {
        assert_eq!((ADD + 5).wrapping_add_signed(i32::from_le_bytes([ADD_CALL[1], ADD_CALL[2], ADD_CALL[3], ADD_CALL[4]]) as isize), ADD_FN);
        let m = moved();
        // The end pointer lies right behind the range, and stays where it is.
        assert_eq!((m.rva + m.len, m.room > m.len), (0x957_f170, true));
        assert_eq!(LIST, PIECES as usize * 16 + 0x10);
        assert!(RECORDS < 0xffff);
    }

    /// The move on the title's own image: every instruction is found, and what each kind of them now forms is the block.
    #[test]
    fn the_titles_code_follows_the_list() {
        let pe = std::fs::read(larp_testkit::title().expect("the title's executable: LARP_GAME_DIR names its folder")).unwrap();
        assert_eq!(blake3::hash(&pe).to_hex().as_str(), BUILD);
        let u32_at = |at: usize| u32::from_le_bytes(pe[at..at + 4].try_into().unwrap()) as usize;
        let u16_at = |at: usize| u16::from_le_bytes(pe[at..at + 2].try_into().unwrap()) as usize;
        let head = u32_at(0x3c);
        let size = u32_at(head + 24 + 56);
        // At the address it is linked for, so that its absolute pointers read as in a run.
        // SAFETY: memory of ours, freed at the end; the file's sections fit the image it says it is.
        unsafe {
            let image = VirtualAlloc(0x1_4000_0000 as *const _, size, MEM_RESERVE | MEM_COMMIT, PAGE_EXECUTE_READWRITE);
            assert!(!image.is_null(), "the title's own address is free in a test");
            let base = image as usize;
            std::ptr::copy_nonoverlapping(pe.as_ptr(), base as *mut u8, u32_at(head + 24 + 60));
            for s in (0..u16_at(head + 6)).map(|i| head + 24 + u16_at(head + 20) + 40 * i) {
                let (to, bytes, from) = (u32_at(s + 12), u32_at(s + 16), u32_at(s + 20));
                std::ptr::copy_nonoverlapping(pe[from..from + bytes].as_ptr(), (base + to) as *mut u8, bytes);
            }
            assert_eq!(*((base + ADD) as *const [u8; 5]), ADD_CALL);

            let homes = larp_loader::move_data(base, &[moved()]).unwrap_or_else(|e| panic!("{e}"));
            let table = homes[0];
            // What a RIP-relative operand whose field is at `field`, the instruction's last bytes, forms.
            let forms = |field: usize| {
                (base + field + 4).wrapping_add_signed(((base + field) as *const i32).read_unaligned() as isize)
            };
            // `lea rcx, [table]` (`FUN_143d771b0`), `lea rcx, [list]` (`FUN_143d75820`), the scan's parameters
            // (`FUN_14080d250`: the list, the counter, the table), and the end pointer, which stays.
            assert_eq!(forms(0x3d7_71cb + 3), table);
            assert_eq!(forms(0x3d7_5839 + 3), table + LIST);
            assert_eq!([forms(0x080_d5d1 + 3), forms(0x080_d60d + 3), forms(0x080_d614 + 3)], [table + LIST, table + LIST - 0x10, table]);
            assert_eq!(forms(0x3d7_582b + 3), base + 0x957_f170);
            // The room is there to the last record.
            ((table + LIST + (RECORDS as usize - 1) * RECORD) as *mut [u64; 4]).write([1; 4]);
            VirtualFree(image, 0, MEM_RELEASE);
        }
    }
}
