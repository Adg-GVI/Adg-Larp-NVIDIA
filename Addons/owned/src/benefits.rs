//! C3GTAP: whether GTA+'s benefits act in the story, by the title's own answers (docs/topics/ultimate.md "What the
//! membership gives"). Addresses are 1.0.2.1's.
//!
//! Two unlocks make them act, both or none: `unlock_gtaplus`, of the licence, and `unlock_gtaplus_rewards`, which the title
//! gives with its switch "GTA+ Boosts". They are asked once a frame on the title's thread and said when one changes.
//!
//! `LARP_GTA_PLUS_CHECK=1` has the title's whole price list priced at each such change, by the title's own function for it:
//! what an item costs in the list, and what its rules make of that now. Nothing is written and nothing is bought. It also says
//! of each rental the title asks about whether it costs its fee or the membership pays.

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicU8, AtomicUsize, Ordering};
use std::sync::{Mutex, PoisonError};
use std::time::Instant;

use larp_loader::chain;

const UNLOCK_GTAPLUS: u32 = 0x01ba_d7d5;
const UNLOCK_REWARDS: u32 = 0x4746_fc61;

/// `FUN_141500390(unlock) -> bool`: the story has it unlocked. Its table: [`UNLOCKS`], read before (+0x48: 0xc once loaded).
const UNLOCKED_RVA: usize = 0x150_0390;
const UNLOCKED_CODE: [u8; 24] = [
    0x56, 0x57, 0x48, 0x83, 0xec, 0x28, 0x48, 0x8b, 0x3d, 0xf3, 0x2b, 0x42, 0x09, 0x89, 0xce, 0x89, 0xf2, 0x44, 0x8a, 0x47, 0x48,
    0x48, 0x89, 0xf9,
];
const UNLOCKS: usize = 0xa92_2f90;
const LOADED_AT: usize = 0x48;
const LOADED: u8 = 0xc;

/// `FUN_141907150(who, price, item, kind, 0, times, 0, out) -> i64`: a price after its item's rules.
const PRICED_RVA: usize = 0x190_7150;
const PRICED_CODE: [u8; 16] = [0x41, 0x57, 0x41, 0x56, 0x41, 0x55, 0x41, 0x54, 0x56, 0x57, 0x55, 0x53, 0x48, 0x83, 0xec, 0x38];
/// `FUN_144fa9690(room, inventory, none, 0)` and `FUN_144fa9760(room)`: who asks for a price, made and let go.
const WHO_RVA: usize = 0x4fa_9690;
const WHO_CODE: [u8; 16] = [0x56, 0x57, 0x48, 0x83, 0xec, 0x28, 0x41, 0x8b, 0x00, 0xc5, 0xf8, 0x57, 0xc0, 0x48, 0x89, 0xce];
const WHO_ENDS_RVA: usize = 0x4fa_9760;
const WHO_ENDS_CODE: [u8; 8] = [0x56, 0x57, 0x53, 0x48, 0x83, 0xec, 0x30, 0x8b];
const NONE_AT: usize = 0x98f_70b0;
/// `FUN_141907400(0)`: the player's inventory.
const INVENTORY_RVA: usize = 0x190_7400;
const INVENTORY_CODE: [u8; 8] = [0x56, 0x48, 0x83, 0xec, 0x20, 0x48, 0x8b, 0x05];
/// `FUN_140b1ed80(catalog, item)`: the item's record; +0xc: what kind of thing it is.
const ITEM_RVA: usize = 0xb1_ed80;
const ITEM_CODE: [u8; 13] = [0x56, 0x57, 0x48, 0x83, 0xec, 0x28, 0x89, 0xd6, 0x48, 0x89, 0xcf, 0xe8, 0x80];
const CATALOG: usize = 0xabb_75a0;
const ITEM_IS: usize = 0xc;

/// The title's price list: its records at +0x30, how many at +0x38.
const PRICES: usize = 0xabb_9aa8;
const RECORDS: usize = 0x30;
const RECORDS_MANY: usize = 0x38;

/// An item of the price list, and what it costs: one [`Cost`] for each kind of dealing.
#[repr(C)]
struct Record {
    item: u32,
    _a: [u32; 5],
    costs: *const Cost,
    many: u16,
    _b: [u16; 3],
}

/// What one dealing costs: some of this and some of that.
#[repr(C)]
struct Cost {
    kind: u32,
    _a: [u32; 3],
    prices: *const Price,
    many: u16,
    _b: [u16; 11],
}

#[repr(C)]
struct Price {
    /// What is paid with.
    _of: u32,
    many: u32,
}

const _: () = assert!(size_of::<Record>() == 0x28 && size_of::<Cost>() == 0x30 && size_of::<Price>() == 8);

/// `FUN_140101200(vehicle, free) -> bool`: a rental that is to be paid for; `free`: it is one, and the membership pays. Hooked
/// for the check only. `push rsi; push rdi; push rbp; push rbx; sub rsp, 28h`.
const RENTAL_RVA: usize = 0x10_1200;
const RENTAL_ENTRY: [u8; 8] = [0x56, 0x57, 0x55, 0x53, 0x48, 0x83, 0xec, 0x28];
static RENTAL: AtomicUsize = AtomicUsize::new(0);

/// The title's answer, said for each rental, first and when it is another.
extern "system" fn rental(vehicle: u32, free: *mut u8) -> u64 {
    static SAID: Mutex<BTreeMap<u32, bool>> = Mutex::new(BTreeMap::new());
    // SAFETY: the function as it was, with its arguments; it writes 1 or nothing to the second.
    let original: extern "system" fn(u32, *mut u8) -> u64 = unsafe { std::mem::transmute(RENTAL.load(Ordering::Acquire)) };
    let mut paid = 0u8;
    let answer = original(vehicle, &mut paid);
    if paid != 0 && !free.is_null() {
        // SAFETY: the caller's own byte for it.
        unsafe { free.write(paid) };
    }
    let charged = answer as u8 != 0;
    if (charged || paid != 0) && SAID.lock().unwrap_or_else(PoisonError::into_inner).insert(vehicle, charged) != Some(charged) {
        tracing::info!("gta+ rentals: vehicle {vehicle:#x} {}", if charged { "costs its fee" } else { "is free by the membership" });
    }
    answer
}

/// The code called, for the check at the start and a test against the title's file.
pub(crate) const PLACES: [(usize, &[u8]); 7] = [
    (RENTAL_RVA, &RENTAL_ENTRY),
    (UNLOCKED_RVA, &UNLOCKED_CODE),
    (PRICED_RVA, &PRICED_CODE),
    (WHO_RVA, &WHO_CODE),
    (WHO_ENDS_RVA, &WHO_ENDS_CODE),
    (INVENTORY_RVA, &INVENTORY_CODE),
    (ITEM_RVA, &ITEM_CODE),
];

/// Where the title is, once its code was compared; 0: other code, nothing is asked.
static BASE: AtomicUsize = AtomicUsize::new(0);
static PRICES_TOO: AtomicU8 = AtomicU8::new(0);
/// The two unlocks as they were last said (bit 0, bit 1), and that they were (bit 2).
static LAST: AtomicU8 = AtomicU8::new(0);

/// Compares the code. Other code there leaves the membership's answers as they are: only nothing is said of the benefits.
///
/// # Safety
/// The title is mapped at `base` and none of its code runs yet.
pub(crate) unsafe fn found(base: usize, who: &'static str) {
    // SAFETY: the caller's promise.
    if let Some((rva, _)) = PLACES.iter().find(|(rva, code)| !unsafe { chain::fits(base + rva, code) }) {
        tracing::warn!("gta+: other code at title+{rva:#x}: what the benefits come to is not said");
        return;
    }
    if std::env::var("LARP_GTA_PLUS_CHECK").is_ok_and(|v| v.trim() == "1") {
        PRICES_TOO.store(1, Ordering::Relaxed);
        // SAFETY: the caller's promise; `rental` has the function's signature.
        if let Err(e) = unsafe { chain::attach(base + RENTAL_RVA, &RENTAL_ENTRY, &[], rental as *const () as usize, &RENTAL, who) } {
            tracing::warn!("gta+: rentals are not said: {e}");
        }
    }
    BASE.store(base, Ordering::Release);
}

fn word(on: bool) -> &'static str {
    if on { "on" } else { "off" }
}

/// The title's table of unlocks; 0: none yet.
///
/// # Safety
/// The title is at `base`.
pub(crate) unsafe fn unlocks(base: usize) -> usize {
    // SAFETY: the caller's promise.
    unsafe { ((base + UNLOCKS) as *const usize).read() }
}

/// Whether the unlocks are loaded: to be asked before [`has`], whose function takes the table as there.
///
/// # Safety
/// As [`unlocks`]'.
pub(crate) unsafe fn loaded(base: usize) -> bool {
    // SAFETY: the caller's promise; looked at before it is followed.
    unsafe {
        let unlocks = unlocks(base);
        unlocks != 0 && ((unlocks + LOADED_AT) as *const u8).read() & LOADED == LOADED
    }
}

/// Whether the story has `unlock`.
///
/// # Safety
/// The title is at `base` with [`PLACES`] compared, its unlocks [`loaded`].
pub(crate) unsafe fn has(base: usize, unlock: u32) -> bool {
    // SAFETY: the title's function, its code compared; it only reads.
    let unlocked: extern "system" fn(u32) -> u64 = unsafe { std::mem::transmute(base + UNLOCKED_RVA) };
    unlocked(unlock) as u8 != 0
}

/// Runs `what` with the title's "who asks" made for an inventory, and lets it go.
///
/// # Safety
/// On the title's thread, the title at `base` with [`PLACES`] compared; `inventory` is one of the title's.
pub(crate) unsafe fn asked_by<T>(base: usize, inventory: usize, what: impl FnOnce(&mut Room) -> T) -> T {
    // SAFETY: the caller's promise; the signatures are those the title's own callers use (FUN_141906b90, FUN_142ece1f0).
    let (who, ends) = unsafe {
        (
            std::mem::transmute::<usize, extern "system" fn(*mut Room, usize, *const u32, usize)>(base + WHO_RVA),
            std::mem::transmute::<usize, extern "system" fn(*mut Room)>(base + WHO_ENDS_RVA),
        )
    };
    let mut room = Room { _room: [0; 0x100] };
    who(&mut room, inventory, (base + NONE_AT) as *const u32, 0);
    let made = what(&mut room);
    ends(&mut room);
    made
}

/// Looks at the two unlocks: once a frame, on the title's thread.
pub(crate) fn look() {
    let base = BASE.load(Ordering::Acquire);
    // SAFETY: the code was compared.
    if base == 0 || !unsafe { loaded(base) } {
        return;
    }
    // SAFETY: the unlocks are loaded.
    let (membership, rewards) = unsafe { (has(base, UNLOCK_GTAPLUS), has(base, UNLOCK_REWARDS)) };
    let now = 4 | u8::from(membership) | u8::from(rewards) << 1;
    if LAST.load(Ordering::Relaxed) == now {
        return;
    }
    if PRICES_TOO.load(Ordering::Relaxed) != 0 {
        // SAFETY: the title's thread, the code compared.
        let Some(lines) = (unsafe { price_list(base) }) else { return };
        for line in lines {
            tracing::info!("gta+ prices, benefits {}: {line}", word(membership && rewards));
        }
    }
    LAST.store(now, Ordering::Relaxed);
    tracing::info!(unlock_gtaplus = membership, unlock_gtaplus_rewards = rewards, "gta+: the story's benefits are {}", word(membership && rewards));
}

/// What the rules made of a price.
fn rule(before: u32, after: i64) -> &'static str {
    let times = |by: f32| (before as f32 * by).floor() as i64;
    match after {
        _ if after == i64::from(before) => "as listed",
        0 => "x0",
        _ if after == times(0.9) => "x0.9",
        _ if after == times(1.1) => "x1.1",
        _ if after == times(0.8) => "x0.8",
        _ => "otherwise",
    }
}

/// How many prices a rule changed in one way, and the first of them.
#[derive(Default)]
struct Sum {
    many: u32,
    before: u64,
    after: i64,
    first: Option<(u32, u32, i64)>,
}

/// The whole list, priced; `None` while there is no player or no list yet.
///
/// # Safety
/// On the title's thread, the title at `base` with [`PLACES`] compared.
unsafe fn price_list(base: usize) -> Option<Vec<String>> {
    // SAFETY: the caller's promise: each has the signature its callers in the title use (FUN_141906b90, FUN_142ee6090).
    let (priced, inventory, item) = unsafe {
        (
            std::mem::transmute::<usize, extern "system" fn(*mut Room, *const Price, u32, u32, u32, i64, u32, *mut u8) -> i64>(base + PRICED_RVA),
            std::mem::transmute::<usize, extern "system" fn(u32) -> usize>(base + INVENTORY_RVA),
            std::mem::transmute::<usize, extern "system" fn(usize, u32) -> usize>(base + ITEM_RVA),
        )
    };
    // SAFETY: the title's own pointers, looked at before they are followed.
    let (records, catalog) = unsafe {
        let (prices, catalog) = (((base + PRICES) as *const usize).read(), ((base + CATALOG) as *const usize).read());
        if prices == 0 || catalog == 0 {
            return None;
        }
        let first = ((prices + RECORDS) as *const *const Record).read();
        let many = ((prices + RECORDS_MANY) as *const u16).read();
        if first.is_null() || many == 0 {
            return None;
        }
        (std::slice::from_raw_parts(first, many.into()), catalog)
    };
    let of = inventory(0);
    if of == 0 {
        return None;
    }
    let began = Instant::now();
    // By dealing, thing and rule.
    let mut sums: BTreeMap<(u32, u32, &str), Sum> = BTreeMap::new();
    let (mut prices, mut told) = (0u32, 0u32);
    for record in records {
        let thing = match item(catalog, record.item) {
            0 => 0,
            // SAFETY: the title's record of the item.
            at => unsafe { ((at + ITEM_IS) as *const u32).read() },
        };
        // SAFETY: the list's own arrays, with their own counts.
        for cost in unsafe { listed(record.costs, record.many) } {
            // SAFETY: as above.
            for price in unsafe { listed(cost.prices, cost.many) } {
                let mut out = 0u8;
                // SAFETY: the caller's promise.
                let after = unsafe { asked_by(base, of, |room| priced(room, price, record.item, cost.kind, 0, 1, 0, &mut out)) };
                prices += 1;
                let sum = sums.entry((cost.kind, thing, rule(price.many, after))).or_default();
                sum.many += 1;
                sum.before += u64::from(price.many);
                sum.after += after;
                sum.first.get_or_insert((record.item, price.many, after));
            }
        }
    }
    let mut lines = Vec::new();
    for ((kind, thing, rule), sum) in &sums {
        told += sum.many;
        let (item, before, after) = sum.first.unwrap_or_default();
        lines.push(format!(
            "dealing {kind:#010x} thing {thing:#010x} {rule}: {} prices, {} -> {}, such as {item:#010x} {before} -> {after}",
            sum.many, sum.before, sum.after
        ));
    }
    lines.push(format!("{} items, {prices} prices, {told} told, in {:.1} ms", records.len(), began.elapsed().as_secs_f64() * 1e3));
    Some(lines)
}

/// Room for the title's "who asks" (0x60 bytes there).
#[repr(C, align(64))]
pub(crate) struct Room {
    _room: [u8; 0x100],
}

/// # Safety
/// `many` of them stand at `first`, or none.
pub(crate) unsafe fn listed<'a, T>(first: *const T, many: u16) -> &'a [T] {
    if first.is_null() {
        return &[];
    }
    // SAFETY: the caller's promise.
    unsafe { std::slice::from_raw_parts(first, many.into()) }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The title takes a rule's product down to whole dollars.
    #[test]
    fn a_price_is_told_by_the_rule_that_made_it() {
        let told: Vec<&str> = [(1000, 900), (1005, 904), (1000, 1100), (1000, 800), (12, 0), (12, 12), (0, 0), (1000, 950)].map(|(b, a)| rule(b, a)).into();
        assert_eq!(told, ["x0.9", "x0.9", "x1.1", "x0.8", "x0", "as listed", "as listed", "otherwise"]);
    }

    /// Without the title nothing is asked.
    #[test]
    fn nothing_is_asked_before_the_code_was_compared() {
        assert_eq!(BASE.load(Ordering::Relaxed), 0);
        look();
        assert_eq!(LAST.load(Ordering::Relaxed), 0);
    }
}
