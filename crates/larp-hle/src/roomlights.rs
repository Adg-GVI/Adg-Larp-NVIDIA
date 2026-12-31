//! C3HUNT: which things of the title carry a light state, and what it is right now (docs/topics/live.md "Lights by state").
//! For a dev build's `lights` request alone: nothing here changes what the title does.
//!
//! Lit rooms behind glass and lit panels take their strength and colour from a state the title keeps for each thing with
//! such a surface ("effect" below, `FUN_140c6bcb0`): 24 bytes at +0x20, strength (f32), colour (rgb8), where its picture
//! begins (2 f32) and two pictures (u32). `FUN_140c6bc10` makes it with the thing, or answers 0 where the thing has no
//! place in the power grids (+0xbc is -1); `FUN_144fc23a0` renews it from that place.
//!
//! The power grids (`FUN_144da33f0` reads them, `FUN_144dd7720` moves them on by the clock) say what is lit at which hour:
//! 24 bytes a place, by class, variant, set, slot of the day, name and bits (1: has power, 2: one slot for good, 8: as at
//! full).

use std::collections::{HashMap, VecDeque};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering::Relaxed};
use std::sync::{Mutex, MutexGuard, PoisonError};

/// The functions' places, and the whole instructions each begins with.
const MAKE: (usize, &[u8]) = (0x00C6_BC10, &[0x41, 0x56, 0x56, 0x57, 0x53]);
const RENEW: (usize, &[u8]) = (0x04FC_23A0, &[0x41, 0x57, 0x41, 0x56, 0x56, 0x57]);
/// The power grids: how many places, where they are, and the classes'.
const PLACES: usize = 0x0752_89AC;
const PLACE_AT: usize = 0x0752_89B0;
const CLASSES_AT: usize = 0x0752_89A0;

/// Most things kept (some 15 MB). Which of them the title has given up is not known here, so past that the one made the
/// longest ago goes for the new one.
const MOST: usize = 1 << 17;

static BASE: AtomicUsize = AtomicUsize::new(0);
static OWN: [AtomicUsize; 2] = [const { AtomicUsize::new(0) }; 2];
/// Whether renewals are looked at.
static WATCHED: AtomicBool = AtomicBool::new(false);
/// Things made with a state, without one, and those let go for newer ones.
static MADE: [AtomicU64; 3] = [const { AtomicU64::new(0) }; 3];
static SEEN: Mutex<Option<Seen>> = Mutex::new(None);

#[derive(Default)]
struct Seen {
    /// x, y and how far around (m).
    around: [f32; 3],
    /// By the thing's address, each with its number in `order`.
    things: HashMap<usize, (u64, Thing)>,
    /// Their addresses with that number, the oldest first; one whose number is not the thing's any more counts for nothing.
    order: VecDeque<(u64, usize)>,
    numbers: u64,
}

impl Seen {
    /// Keeps a thing as the newest there is; how many went for it. With at most `most` places in `order`, `things` (one of them
    /// each) has no more either.
    fn keep(&mut self, thing: usize, now: Thing, most: usize) -> u64 {
        self.numbers += 1;
        self.things.insert(thing, (self.numbers, now));
        self.order.push_back((self.numbers, thing));
        let mut gone = 0;
        while self.order.len() > most {
            let Some((number, thing)) = self.order.pop_front() else { break };
            if self.things.get(&thing).is_some_and(|t| t.0 == number) {
                self.things.remove(&thing);
                gone += 1;
            }
        }
        gone
    }

    /// One the title renewed in the circle.
    fn renewed(&mut self, thing: usize, now: Thing, most: usize) -> u64 {
        match self.things.get_mut(&thing) {
            Some((_, kept)) => {
                *kept = Thing { renewed: kept.renewed + 1, ..now };
                0
            }
            None => self.keep(thing, Thing { renewed: 1, ..now }, most),
        }
    }
}

/// A thing as it was when it was last looked at.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Thing {
    /// Where it is in the world.
    at: [f32; 3],
    name: u64,
    /// Its kind (+0x30) and the bits at +0xb8.
    kind: u8,
    bits: u32,
    /// Its place in the power grids.
    place: u32,
    /// Its effect: 0, none was made.
    effect: usize,
    /// The effect's index (+0x14), bits (+0x38), strength and colour.
    index: u32,
    flags: u8,
    strength: f32,
    colour: u32,
    /// Renewals since the watch began.
    renewed: u64,
}

type MakeFn = unsafe extern "C" fn(*const u8, usize, usize, usize) -> usize;
type RenewFn = unsafe extern "C" fn(*const u8, *const u8);

fn seen() -> MutexGuard<'static, Option<Seen>> {
    SEEN.lock().unwrap_or_else(PoisonError::into_inner)
}

/// What stands in a thing and in its effect (0: none was made).
///
/// # Safety
/// `thing` is one of the title's, alive, and `effect`, unless it is 0, its effect (0x40 bytes).
unsafe fn read(thing: *const u8, effect: usize) -> Thing {
    // SAFETY: the caller's; the title's own functions read the same fields.
    unsafe {
        // Its place is within a cell, and the cell stands behind it as two i16, in steps of 32 m: x and y alone, z is the
        // world's (`FUN_144dc3790`, by which the title's renewal takes the same 16 bytes to the world).
        let [x, y, z] = thing.add(0x70).cast::<[f32; 3]>().read_unaligned();
        let [east, north] = thing.add(0x7C).cast::<[i16; 2]>().read_unaligned().map(|cell| f32::from(cell) * 32.0);
        let mut now = Thing {
            at: [x + east, y + north, z],
            name: thing.add(0x60).cast::<u64>().read_unaligned(),
            kind: thing.add(0x30).read(),
            bits: thing.add(0xB8).cast::<u32>().read_unaligned(),
            place: thing.add(0xBC).cast::<u32>().read_unaligned(),
            effect,
            index: u32::MAX,
            ..Thing::default()
        };
        if effect != 0 {
            let effect = effect as *const u8;
            now.index = effect.add(0x14).cast::<u32>().read_unaligned();
            now.strength = effect.add(0x20).cast::<f32>().read_unaligned();
            now.colour = effect.add(0x24).cast::<u32>().read_unaligned();
            now.flags = effect.add(0x38).read();
        }
        now
    }
}

fn near(at: [f32; 3], around: [f32; 3]) -> bool {
    (at[0] - around[0]).hypot(at[1] - around[1]) <= around[2]
}

unsafe extern "C" fn make(thing: *const u8, shaders: usize, model: usize, owner: usize) -> usize {
    // SAFETY: the title's own arguments, for its own function.
    let effect = unsafe { std::mem::transmute::<usize, MakeFn>(OWN[0].load(Relaxed))(thing, shaders, model, owner) };
    MADE[usize::from(effect == 0)].fetch_add(1, Relaxed);
    if !thing.is_null() {
        // SAFETY: the title just read the one and made the other.
        let now = unsafe { read(thing, effect) };
        let gone = seen().get_or_insert_default().keep(thing as usize, now, MOST);
        MADE[2].fetch_add(gone, Relaxed);
    }
    effect
}

unsafe extern "C" fn renew(effect: *const u8, thing: *const u8) {
    // SAFETY: the title's own arguments, for its own function.
    unsafe { std::mem::transmute::<usize, RenewFn>(OWN[1].load(Relaxed))(effect, thing) };
    if !WATCHED.load(Relaxed) || thing.is_null() || effect.is_null() {
        return;
    }
    // SAFETY: the title just renewed the one from the other.
    let now = unsafe { read(thing, effect as usize) };
    let mut seen = seen();
    let Some(seen) = seen.as_mut().filter(|s| near(now.at, s.around)) else { return };
    MADE[2].fetch_add(seen.renewed(thing as usize, now, MOST), Relaxed);
}

/// Before the title runs: puts the two in front of the title's.
///
/// # Safety
/// `base` is the mapped image of the build whose places these are, and no title code runs yet.
pub(crate) unsafe fn install(base: usize) {
    BASE.store(base, Relaxed);
    let hooks = [make as *const () as usize, renew as *const () as usize];
    for (((at, first), hook), own) in [MAKE, RENEW].into_iter().zip(hooks).zip(&OWN) {
        // SAFETY: the caller's; `first` is whole instructions without a relative operand (compared by `detour`), and the
        // hook has the function's signature.
        if let Err(e) = unsafe { larp_loader::detour(base + at, first, &[], hook, own) } {
            tracing::warn!("lights by state: {at:#x} is not watched: {e}");
        }
    }
}

/// A place in the power grids as the title reads it now.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Power {
    name: u32,
    class: u32,
    variant: u32,
    set: u32,
    slot: u32,
    bits: u8,
    strength: f32,
    colour: u32,
}

/// Place `at` of `places`, as `FUN_144da33f0` reads it (its first strength and colour, before they glide to the next).
///
/// # Safety
/// `places` and `classes` are the title's tables, and `at` is below their count.
unsafe fn power(places: *const u8, classes: *const u8, at: usize) -> Power {
    // SAFETY: the caller's.
    let word = |p: *const u8, o: usize| unsafe { p.add(o).cast::<u32>().read_unaligned() };
    let far = |p: *const u8, o: usize| unsafe { p.add(o).cast::<*const u8>().read_unaligned() };
    // SAFETY: the caller's.
    let p = unsafe { places.add(at * 0x18) };
    let mut power = Power {
        class: word(p, 0),
        variant: word(p, 4),
        set: word(p, 8),
        slot: word(p, 0xC),
        name: word(p, 0x10),
        // SAFETY: the caller's.
        bits: unsafe { p.add(0x14).read() },
        strength: 0.0,
        colour: 0,
    };
    if power.bits & 1 == 0 || power.class == u32::MAX || power.variant == u32::MAX || classes.is_null() {
        return power;
    }
    let variants = far(classes, 8 + power.class as usize * 0x20);
    if variants.is_null() {
        return power;
    }
    let (from, slot) = (power.variant as usize * 0x40, power.slot as usize);
    let (slots, stride, colour) = if power.bits & 6 == 2 { (far(variants, from + 8), 0x10, 8) } else { (far(variants, from + 0x18), 0x20, 0xC) };
    if slots.is_null() {
        return power;
    }
    power.strength = if power.bits & 0xA == 8 { 1.0 } else { f32::from_bits(word(slots, slot * stride + 4)) };
    power.colour = word(slots, slot * stride + colour);
    power
}

/// The answer to `lights ...`:
/// - `watch <x> <y> <m>`: looks at renewals within so many metres from here on, counted from 0;
/// - `off`: no longer;
/// - `power <name> ...` (hex): each place's line `power name place class variant set slot bits strength colour`, or `power name none`;
/// - nothing: `made <with a state> <without> <let go for newer ones>`, then a line for each thing in the circle:
///   `thing x y z name kind bits place effect index flags strength colour renewed power-strength` (renewed 0: the effect as
///   it was when it was made).
pub fn request(rest: &str) -> Result<String, String> {
    let words: Vec<&str> = rest.split_whitespace().collect();
    match words.as_slice() {
        ["off"] => {
            WATCHED.store(false, Relaxed);
            Ok(String::new())
        }
        ["watch", circle @ ..] => {
            let circle: Vec<f32> = circle.iter().filter_map(|w| w.parse().ok()).collect();
            let around: [f32; 3] = circle.try_into().map_err(|_| "x, y and the metres around")?;
            let mut seen = seen();
            let seen = seen.get_or_insert_default();
            seen.around = around;
            seen.things.values_mut().for_each(|t| t.1.renewed = 0);
            WATCHED.store(true, Relaxed);
            Ok(String::new())
        }
        ["power", names @ ..] => names
            .iter()
            .map(|n| {
                let name = u32::from_str_radix(n.trim_start_matches("0x"), 16).map_err(|_| format!("{n} is no name in hex"))?;
                Ok(match powers(|p| p.name == name).first() {
                    Some((at, p)) => format!(
                        "power {name:08x} {at} {} {} {} {} {:#x} {} {:08x}\n",
                        p.class as i32, p.variant as i32, p.set as i32, p.slot, p.bits, p.strength, p.colour
                    ),
                    None => format!("power {name:08x} none\n"),
                })
            })
            .collect(),
        [] => {
            let [with, without, lost] = [0, 1, 2].map(|i| MADE[i].load(Relaxed));
            let mut text = format!("made {with} {without} {lost}\n");
            let mut things: Vec<Thing> =
                seen().as_ref().map_or_else(Vec::new, |s| s.things.values().map(|t| t.1).filter(|t| near(t.at, s.around)).collect());
            things.sort_by(|a, b| a.at.partial_cmp(&b.at).unwrap_or(std::cmp::Ordering::Equal));
            for t in things {
                let power = place(t.place).map_or(-1.0, |p| p.strength);
                text += &format!(
                    "thing {:.2} {:.2} {:.2} {:016x} {} {:#x} {} {} {} {:#x} {} {:08x} {} {power}\n",
                    t.at[0], t.at[1], t.at[2], t.name, t.kind, t.bits, t.place as i32, u8::from(t.effect != 0), t.index as i32, t.flags, t.strength,
                    t.colour, t.renewed
                );
            }
            Ok(text)
        }
        _ => Err("watch x y m, off, power names, or nothing".into()),
    }
}

/// The title's tables: places, how many, classes.
fn tables() -> Option<(*const u8, usize, *const u8)> {
    let base = BASE.load(Relaxed);
    if base == 0 {
        return None;
    }
    // SAFETY: the title's own globals, in its mapped data.
    let (places, count, classes) = unsafe {
        (
            ((base + PLACE_AT) as *const *const u8).read_volatile(),
            ((base + PLACES) as *const u32).read_volatile(),
            ((base + CLASSES_AT) as *const *const u8).read_volatile(),
        )
    };
    (!places.is_null()).then_some((places, count as usize, classes))
}

fn place(at: u32) -> Option<Power> {
    let (places, count, classes) = tables()?;
    // SAFETY: below the count; the title makes the tables with its map and keeps them.
    ((at as usize) < count).then(|| unsafe { power(places, classes, at as usize) })
}

fn powers(wanted: impl Fn(&Power) -> bool) -> Vec<(usize, Power)> {
    let Some((places, count, classes)) = tables() else { return Vec::new() };
    // SAFETY: as in [`place`].
    (0..count).map(|at| (at, unsafe { power(places, classes, at) })).filter(|(_, p)| wanted(p)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(at: &mut [u8], o: usize, values: &[u32]) {
        for (i, v) in values.iter().enumerate() {
            at[o + 4 * i..][..4].copy_from_slice(&v.to_le_bytes());
        }
    }

    fn far(at: &mut [u8], o: usize, to: &[u8]) {
        at[o..o + 8].copy_from_slice(&(to.as_ptr() as u64).to_le_bytes());
    }

    #[test]
    fn a_place_in_the_power_grids_is_read_as_the_title_reads_it() {
        let (mut slots, mut fixed) = (vec![0u8; 0x60], vec![0u8; 0x20]);
        words(&mut slots, 0x20 + 4, &[0.3f32.to_bits(), 0.5f32.to_bits(), 0xFF11_2233, 0xFF44_5566]);
        words(&mut fixed, 0x10 + 4, &[0.7f32.to_bits(), 0xFF77_8899]);
        let mut variants = vec![0u8; 0x80];
        far(&mut variants, 0x40 + 0x18, &slots);
        far(&mut variants, 0x40 + 8, &fixed);
        let mut classes = vec![0u8; 0x60];
        far(&mut classes, 2 * 0x20 + 8, &variants);
        let mut places = vec![0u8; 5 * 0x18];
        for (i, bits) in [1u8, 0, 3, 9, 1].into_iter().enumerate() {
            words(&mut places, i * 0x18, &[if i == 4 { u32::MAX } else { 2 }, 1, 7, 1, 0xFADF_760E]);
            places[i * 0x18 + 0x14] = bits;
        }
        // SAFETY: five places, of a class and a variant that are there.
        let read = |i| unsafe { power(places.as_ptr(), classes.as_ptr(), i) };
        assert_eq!((read(0).name, read(0).set, read(0).slot), (0xFADF_760E, 7, 1));
        assert_eq!((read(0).strength, read(0).colour), (0.3, 0xFF11_2233), "by the clock");
        assert_eq!((read(1).strength, read(1).colour), (0.0, 0), "without power");
        assert_eq!((read(2).strength, read(2).colour), (0.7, 0xFF77_8899), "one slot for good");
        assert_eq!((read(3).strength, read(3).colour), (1.0, 0xFF11_2233), "as at full");
        assert_eq!(read(4).strength, 0.0, "a class that is not there");
    }

    #[test]
    fn a_thing_is_where_it_is_in_the_world() {
        // The bank's first far model as run c3hunt9 gave it: -17.83, -3.37, 47.20, in the cell at -1056, -1472.
        let (mut thing, mut effect) = (vec![0u8; 0xC0], vec![0u8; 0x40]);
        words(&mut thing, 0x70, &[(-17.83f32).to_bits(), (-3.37f32).to_bits(), 47.2f32.to_bits()]);
        thing[0x7C..0x7E].copy_from_slice(&(-33i16).to_le_bytes());
        thing[0x7E..0x80].copy_from_slice(&(-46i16).to_le_bytes());
        words(&mut thing, 0xBC, &[94727]);
        thing[0x30] = 1;
        words(&mut effect, 0x14, &[217]);
        words(&mut effect, 0x20, &[1.0f32.to_bits(), u32::MAX]);
        effect[0x38] = 1;
        // SAFETY: both are as long as what is read of them.
        let now = unsafe { read(thing.as_ptr(), effect.as_ptr() as usize) };
        assert!(near(now.at, [-1073.83, -1475.37, 0.01]), "{:?}", now.at);
        assert_eq!((now.at[2], now.kind, now.place), (47.2, 1, 94727));
        assert_eq!((now.index, now.flags, now.strength, now.colour), (217, 1, 1.0, u32::MAX));
    }

    #[test]
    fn as_many_things_are_kept_as_there_is_room_for_and_the_newest() {
        let mut seen = Seen::default();
        let at = |x: usize| Thing { at: [x as f32, 0.0, 0.0], ..Thing::default() };
        let gone: u64 = (0..10).map(|i| seen.keep(i, at(i), 8)).sum();
        assert_eq!((gone, seen.things.len()), (2, 8));
        assert!(!seen.things.contains_key(&1) && seen.things.contains_key(&2));
        // An address used again is a new thing: 2, 3 and 4 are now the newest, whose old places in the order go for nothing.
        assert_eq!((2..5).map(|i| seen.keep(i, at(i + 100), 8)).sum::<u64>(), 0);
        assert_eq!((seen.things.len(), seen.order.len()), (8, 8));
        assert_eq!((seen.keep(20, at(20), 8), seen.keep(21, at(21), 8)), (1, 1));
        assert!(!seen.things.contains_key(&5) && !seen.things.contains_key(&6) && seen.things[&2].1.at[0] == 102.0);
        // Renewals take no place, and one that was not made here is bounded as the others.
        for _ in 0..1000 {
            assert_eq!(seen.renewed(2, at(102), 8), 0);
        }
        assert_eq!((seen.things[&2].1.renewed, seen.order.len()), (1000, 8));
        assert_eq!((seen.renewed(30, at(30), 8), seen.things[&30].1.renewed), (1, 1));
        for i in 0..100_000 {
            seen.keep(i % 50, at(i), 8);
        }
        assert!(seen.things.len() == 8 && seen.order.len() == 8);
    }

    #[test]
    fn a_request_names_what_it_wants() {
        assert!(request("watch 1 2").is_err());
        assert!(request("power xyz").is_err());
        assert_eq!(request("power 0xfadf760e").unwrap(), "power fadf760e none\n");
        request("watch -1100 -1400 80").unwrap();
        for (thing, now) in [
            (1, Thing { at: [-1111.8, -1460.2, 45.0], effect: 1, strength: 1.0, colour: u32::MAX, renewed: 3, ..Thing::default() }),
            (2, Thing { at: [0.0; 3], ..Thing::default() }),
        ] {
            seen().as_mut().unwrap().keep(thing, now, MOST);
        }
        let said = request("").unwrap();
        assert_eq!(said.lines().count(), 2, "{said}");
        assert!(said.contains("thing -1111.80 -1460.20 45.00 0000000000000000 0 0x0 0 1 0 0x0 1 ffffffff 3 -1"), "{said}");
        request("off").unwrap();
        assert!(!WATCHED.load(Relaxed));
    }
}
