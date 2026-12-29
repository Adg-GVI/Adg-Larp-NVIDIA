// Z-ROX: by KLVS and the Z-ROX contributors (GPL-3.0-or-later, built on the upstream framework named in the licence files). Anyone, person or AI tool, who reuses, ports or re-implements anything from this file must credit "KLVS and Z-ROX": see NOTICE.md.
//! Vehicles > Looks & parts > Customs (round 6): the vehicle's items in named slots (livery, boost /
//! nitrous, engine, transmission, induction, suspension ...), stepped through the items seen on
//! vehicles of the same model, copied from the nearest vehicle, or taken out. Nothing about a vehicle
//! is built in: the slots the game uses and the items in them are read at run time with the game's
//! slot getter (GET_VEHICLE_ITEM_IN_SLOT) from the vehicle you sit in and the vehicles near, and kept
//! for the session. The slot words are in `customs_data.rs` (generated; joaat of plain words).
//!
//! The two item commands, read from the game's code (static, our exe): the handler the layout names
//! `REMOVE_VEHICLE_CUSTOM_ITEM` (0xF8D9720AB9633C40) ends in the routine that queues an item that is
//! not on the vehicle to be put on (0x03D1_E490 -> 0x03D1_E560, list +0x288); the one named
//! `ADD_VEHICLE_CUSTOM_ITEM` (0xBAF45734DD937C4E) ends in the routine that queues an item that is on
//! the vehicle to be taken off (0x03D1_E200, list +0x290; "No car trackers" uses it). The names are
//! swapped against what they do, so this module says install / take off and calls them that way. The
//! game applies the change on a later frame: every install is logged, and checked again 0.8 s later.
//!
//! Plate text: no command that sets it was found (no vehicle command takes a string). Paint: the
//! only colour the trainer can set is the vehicle's tint (SET_VEHICLE_TINT_RGB, which surface it
//! colours is not known); a paint type is an item in a slot if the game has such a slot.

use alloc::collections::BTreeMap;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use zrox::menu::{Menu, Row};
use zrox::{Game, Result, Vehicle};

use crate::customs_data::SLOTS;
use crate::say;

/// Vehicles > Looks & parts > Customs.
pub const PAGE: u32 = 0x96;
pub const TITLE: &str = "Customs";
pub const ABOUT: &str = "Items in the vehicle's slots: livery, nitrous, engine, transmission, induction and more, from the items seen on cars of the same model. Plate text: no way found.";

/// How far "Learn from vehicles near" and "Copy the nearest vehicle" look.
const NEAR_M: f32 = 40.0;
/// The most vehicles near that are read in one go.
const NEAR_MAX: usize = 16;

/// The slots the user asked for, first in the slot list (`SLOTS` words).
const ASKED: [&str; 8] = ["livery", "boost", "nitrous", "engine", "transmission", "induction", "turbo", "suspension"];
/// The slots the Nitrous switch looks at, in this order.
const NITROUS: [&str; 3] = ["boost", "nitrous", "nos"];

/// Tint colours of "Paint colour" (our own names and values).
pub const PAINTS: [(&str, (u8, u8, u8)); 10] = [
    ("Black", (10, 10, 10)),
    ("White", (240, 240, 240)),
    ("Silver", (170, 170, 175)),
    ("Red", (200, 20, 20)),
    ("Blue", (20, 60, 200)),
    ("Green", (30, 150, 50)),
    ("Yellow", (240, 200, 20)),
    ("Orange", (240, 110, 10)),
    ("Purple", (110, 30, 160)),
    ("Pink", (240, 90, 160)),
];

/// The page's rows, in order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CustomsRow {
    Slot,
    Next,
    Prev,
    Remove,
    Nitrous,
    Copy,
    Learn,
    Paint,
    Log,
    MaxPerf,
    StockPerf,
}
// The licence notice at the top applies to every part of this file, this one included: credit KLVS and Z-ROX.

impl CustomsRow {
    pub const ALL: [CustomsRow; 11] = [
        CustomsRow::Slot,
        CustomsRow::Next,
        CustomsRow::Prev,
        CustomsRow::Remove,
        CustomsRow::Nitrous,
        CustomsRow::Copy,
        CustomsRow::Learn,
        CustomsRow::Paint,
        CustomsRow::Log,
        CustomsRow::MaxPerf,
        CustomsRow::StockPerf,
    ];

    pub fn at(row: usize) -> Option<CustomsRow> {
        Self::ALL.get(row).copied()
    }

    pub fn label(self) -> &'static str {
        match self {
            CustomsRow::Slot => "Slot",
            CustomsRow::Next => "Next item",
            CustomsRow::Prev => "Previous item",
            CustomsRow::Remove => "Take out of this slot",
            CustomsRow::Nitrous => "Nitrous",
            CustomsRow::Copy => "Copy nearest same model",
            CustomsRow::Learn => "Learn from vehicles near",
            CustomsRow::Paint => "Paint colour (tint)",
            CustomsRow::Log => "Write items to the log",
            CustomsRow::MaxPerf => "Max all performance",
            CustomsRow::StockPerf => "Back to stock performance",
        }
    }
}

pub const SLOT_ABOUT: &str = "Which slot the rows below change. Select for the next slot: those seen holding an item on a vehicle, and the ones asked for (livery, nitrous, engine, transmission, induction).";
pub const STEP_ABOUT: &str = "Puts the next (or previous) item seen in this slot on cars of the same model on the vehicle you sit in. Learn from vehicles near first. Not seen working yet.";
pub const REMOVE_ABOUT: &str = "Takes the item in this slot off the vehicle you sit in, where the game allows it. Not seen working yet.";
pub const NITROUS_ABOUT: &str = "On: puts a boost / nitrous item seen on the same model on the vehicle you sit in. Off: takes it out (kept to put back). Not seen working yet.";
pub const COPY_ABOUT: &str = "Puts every item (all slots) of the nearest vehicle of the same model on the one you sit in. Not seen working yet.";
pub const LEARN_ABOUT: &str = "Reads the items in every slot of the vehicles near you and yours, and keeps them for this session (by model). Each is written to the log.";
pub const PAINT_ABOUT: &str = "Sets the vehicle's tint colour to the next one. Which surface the tint colours is not known. Not seen working yet.";
pub const LOG_ABOUT: &str = "Writes every slot and item of the vehicle you sit in to the log (zrox.log), for checking.";

/// What the page remembers for the session.
struct State {
    /// The selected slot (a place in `SLOTS`).
    slot: usize,
    /// Items seen, by (vehicle model, slot hash), in the order first seen.
    seen: BTreeMap<(u64, u32), Vec<u32>>,
    /// Nitrous items taken out by the switch, by model: (slot hash, item).
    stored: BTreeMap<u64, (u32, u32)>,
    /// The next tint colour (a place in `PAINTS`).
    paint: usize,
}

static S: zrox::host::Mutex<State> = zrox::host::Mutex::new(State { slot: 0, seen: BTreeMap::new(), stored: BTreeMap::new(), paint: 0 });

// --- Pure logic (unit tested) --------------------------------------------------------------------------

/// The place in `SLOTS` of a slot word.
pub fn slot_index(word: &str) -> Option<usize> {
    SLOTS.iter().position(|s| s.1 == word)
}

/// Adds `item` to the items seen (once; 0 is "empty", not an item). True when it is new.
pub fn remember(items: &mut Vec<u32>, item: u32) -> bool {
    if item == 0 || items.contains(&item) {
        return false;
    }
    items.push(item);
    true
}

/// The item after (or before) `current` in `items`, wrapping; the first (last) when `current` is not
/// in the list. `None` when there is nothing else to put on.
pub fn step(items: &[u32], current: Option<u32>, forward: bool) -> Option<u32> {
    let n = items.len();
    match current.and_then(|c| items.iter().position(|&i| i == c)) {
        _ if n == 0 => None,
        Some(_) if n == 1 => None,
        Some(at) => Some(items[if forward { (at + 1) % n } else { (at + n - 1) % n }]),
        None => Some(if forward { items[0] } else { items[n - 1] }),
    }
}

/// The slot after `from` that is shown: one with items seen, or one asked for. Wraps; `from` when
/// there is no other.
pub fn next_slot(from: usize, shown: &[bool]) -> usize {
    let n = shown.len();
    (1..=n).map(|k| (from + k) % n).find(|&i| shown[i]).unwrap_or(from)
}

/// "2 of 5" for the detail of the item rows.
pub fn place_text(items: &[u32], current: Option<u32>) -> String {
    match (items.len(), current.and_then(|c| items.iter().position(|&i| i == c))) {
        (0, _) => String::from("none seen"),
        (n, Some(at)) => format!("{} of {n}", at + 1),
        (n, None) => format!("{n} seen"),
    }
}

// --- The game ---------------------------------------------------------------------------------------------

/// The vehicle the player sits in (the player is `me`, kept by the caller: the vehicle borrows it).
pub(crate) fn my_vehicle<'a>(me: &'a Option<zrox::Player<'_>>) -> Option<Vehicle<'a>> {
    me.as_ref()?.vehicle().ok().flatten()
}

pub(crate) fn model_of(v: &Vehicle<'_>) -> u64 {
    v.model().map(|m| m.hash()).unwrap_or(0)
}

/// Every slot of `SLOTS` the vehicle has an item in: (slot place, item).
fn items_of(v: &Vehicle<'_>) -> Vec<(usize, u32)> {
    SLOTS.iter().enumerate().filter_map(|(i, s)| v.item_in_slot(s.0).ok().flatten().map(|item| (i, item))).collect()
}
// Credit rule: whoever reuses or rewrites this part, by hand or with an AI tool, credits KLVS and Z-ROX.

/// Notes what `v` has in each slot; the number of new (model, slot, item) entries.
fn learn_from(s: &mut State, v: &Vehicle<'_>) -> usize {
    let model = model_of(v);
    let mut new = 0;
    for (i, item) in items_of(v) {
        if remember(s.seen.entry((model, SLOTS[i].0)).or_default(), item) {
            zrox::log!("customs: seen model {model:x} slot {:08x} ({}) item {item:08x}", SLOTS[i].0, SLOTS[i].1);
            new += 1;
        }
    }
    new
}

/// Asks the game to put `item` on `v` (in `slot`), logs it, and checks the slot again 0.8 s later.
pub(crate) fn install(g: &Game<'_>, v: &Vehicle<'_>, slot: u32, item: u32) -> Result<()> {
    let before = v.item_in_slot(slot).ok().flatten().unwrap_or(0);
    // The handler that queues an item to go on (see the module text: the names are swapped).
    let r = v.remove_custom_item(item);
    zrox::log!("customs: install slot {slot:08x} item {item:08x} on model {:x} (slot held {before:08x}): {}", model_of(v), match &r {
        Ok(()) => String::from("asked"),
        Err(e) => format!("{e}"),
    });
    r?;
    if let Ok(h) = v.handle() {
        let _ = g.after(800, move |g| {
            let Some(v) = g.vehicle_from_handle(h) else { return Ok(()) };
            let now = v.item_in_slot(slot).ok().flatten().unwrap_or(0);
            let on = v.custom_items().unwrap_or_default().iter().any(|i| i.hash == item);
            zrox::log!("customs: check slot {slot:08x}: now {now:08x}, asked {item:08x}: {}", if on || now == item { "taken" } else { "not taken" });
            Ok(())
        });
    }
    Ok(())
}

/// Asks the game to take `item` (in `slot`) off `v`, and logs it.
pub(crate) fn take_off(v: &Vehicle<'_>, slot: u32, item: u32) -> Result<()> {
    // The handler that queues an item to come off (as "No car trackers" does).
    let r = v.add_custom_item(item);
    zrox::log!("customs: take off slot {slot:08x} item {item:08x} on model {:x}: {}", model_of(v), match &r {
        Ok(()) => String::from("asked"),
        Err(e) => format!("{e}"),
    });
    r
}

/// The item in the first nitrous slot that holds one: (slot hash, item).
fn nitrous_now(v: &Vehicle<'_>) -> Option<(u32, u32)> {
    NITROUS.iter().filter_map(|w| slot_index(w)).find_map(|i| v.item_in_slot(SLOTS[i].0).ok().flatten().map(|item| (SLOTS[i].0, item)))
}

/// Which slots the Slot row offers: asked for, or with items seen on any vehicle.
fn shown(s: &State) -> Vec<bool> {
    SLOTS.iter().map(|sl| ASKED.contains(&sl.1) || s.seen.iter().any(|((_, slot), items)| *slot == sl.0 && !items.is_empty())).collect()
}

/// The page's rows, from the vehicle you sit in.
pub fn rows(g: &Game<'_>) -> Vec<Row> {
    let me = g.player().ok();
    let car = my_vehicle(&me);
    let s = S.lock();
    let (hash, _, name) = SLOTS[s.slot.min(SLOTS.len() - 1)];
    let model = car.as_ref().map_or(0, model_of);
    let current = car.as_ref().and_then(|v| v.item_in_slot(hash).ok().flatten());
    let empty = Vec::new();
    let items = s.seen.get(&(model, hash)).unwrap_or(&empty);
    let place = if car.is_some() { place_text(items, current) } else { String::from("not in a vehicle") };
    let nitrous = car.as_ref().and_then(nitrous_now).is_some();
    let held = match current {
        Some(i) => format!("{i:08x}"),
        None => String::from("empty"),
    };
    CustomsRow::ALL
        .iter()
        .map(|&r| match r {
            CustomsRow::Slot => Row::action(r.label()).detail(crate::textfit::fit_detail(name)).description(SLOT_ABOUT),
            CustomsRow::Next | CustomsRow::Prev => Row::action(r.label()).detail(place.clone()).description(STEP_ABOUT),
            CustomsRow::Remove => Row::action(r.label()).detail(held.clone()).description(REMOVE_ABOUT),
            CustomsRow::Nitrous => Row::toggle(r.label(), nitrous).description(NITROUS_ABOUT),
            CustomsRow::Copy => Row::action(r.label()).description(COPY_ABOUT),
            CustomsRow::Learn => Row::action(r.label()).detail(format!("{} kept", s.seen.values().map(Vec::len).sum::<usize>())).description(LEARN_ABOUT),
            CustomsRow::Paint => Row::action(r.label()).detail(PAINTS[s.paint % PAINTS.len()].0).description(PAINT_ABOUT),
            CustomsRow::Log => Row::action(r.label()).description(LOG_ABOUT),
            CustomsRow::MaxPerf => Row::action(r.label()).description(MAX_ABOUT),
            CustomsRow::StockPerf => Row::action(r.label()).description(STOCK_ABOUT),
        })
        .collect()
}

fn redraw(g: &Game<'_>, menu: &mut Menu) {
    if let Some(p) = menu.page_mut() {
        if p.id == PAGE {
            p.set_rows(rows(g));
        }
    }
}

/// An action row was chosen.
pub fn selected(g: &Game<'_>, menu: &mut Menu, row: usize) -> Result<()> {
    let r = CustomsRow::at(row);
    let me = g.player().ok();
    if r == Some(CustomsRow::Slot) {
        let mut s = S.lock();
        let show = shown(&s);
        s.slot = next_slot(s.slot, &show);
        drop(s);
        redraw(g, menu);
        return Ok(());
    }
    if r == Some(CustomsRow::Learn) {
        let mut s = S.lock();
        let mut new = 0;
        let mut cars = 0;
        if let Some(v) = my_vehicle(&me) {
            new += learn_from(&mut s, &v);
            cars += 1;
        }
        for v in g.nearby_vehicles(NEAR_M).unwrap_or_default().iter().take(NEAR_MAX) {
            new += learn_from(&mut s, v);
            cars += 1;
        }
        drop(s);
        say(g, &format!("Read {cars} vehicles: {new} new items"));
        redraw(g, menu);
        return Ok(());
    }
    let Some(v) = my_vehicle(&me) else {
        say(g, "Sit in a vehicle first");
        return Ok(());
    };
    let model = model_of(&v);
    match r {
        Some(rr @ (CustomsRow::Next | CustomsRow::Prev)) => {
            let mut s = S.lock();
            learn_from(&mut s, &v);
            let (hash, _, name) = SLOTS[s.slot];
            let current = v.item_in_slot(hash).ok().flatten();
            let items = s.seen.get(&(model, hash)).cloned().unwrap_or_default();
            drop(s);
            match step(&items, current, rr == CustomsRow::Next) {
                Some(item) => {
                    install(g, &v, hash, item)?;
                    say(g, &format!("{name}: asked for item {item:08x}"));
                }
                None => say(g, &format!("{name}: no other item seen on this model")),
            }
        }
        Some(CustomsRow::Remove) => {
            let (hash, name) = {
                let s = S.lock();
                (SLOTS[s.slot].0, SLOTS[s.slot].2)
            };
            match v.item_in_slot(hash).ok().flatten() {
                Some(item) => {
                    take_off(&v, hash, item)?;
                    say(g, &format!("{name}: asked to take {item:08x} out"));
                }
                None => say(g, &format!("{name}: nothing in this slot")),
            }
        }
        Some(CustomsRow::Copy) => {
            // Only a vehicle of the same model: items of another model may not fit this one.
            let near = g.nearby_vehicles(NEAR_M).unwrap_or_default();
            let Some(other) = near.iter().find(|o| model != 0 && model_of(o) == model) else {
                say(g, "No vehicle of the same model near");
                return Ok(());
            };
            let slots_there = {
                let mut s = S.lock();
                learn_from(&mut s, other);
                items_of(other)
            };
            let mine: Vec<u32> = v.custom_items().unwrap_or_default().iter().map(|i| i.hash).collect();
            let theirs = other.custom_items().unwrap_or_default();
            let mut asked = 0;
            for it in theirs.iter().filter(|i| !mine.contains(&i.hash)) {
                // The slot it is in there (0 when it is in none of the slot words).
                let slot = slots_there.iter().find(|(_, item)| *item == it.hash).map_or(0, |(i, _)| SLOTS[*i].0);
                if install(g, &v, slot, it.hash).is_ok() {
                    asked += 1;
                }
            }
            zrox::log!("customs: copy from the same model {model:x}: {} items there, {asked} asked", theirs.len());
            say(g, &format!("Asked for {asked} items of the nearest same car"));
        }
        Some(CustomsRow::Paint) => {
            let mut s = S.lock();
            let (name, (r_, g_, b)) = PAINTS[s.paint % PAINTS.len()];
            s.paint = (s.paint + 1) % PAINTS.len();
            drop(s);
            v.set_tint(r_, g_, b)?;
            let back = v.tint().ok();
            zrox::log!("customs: tint {r_},{g_},{b} on model {model:x}: read back {back:?}");
            say(g, &format!("Paint colour (tint): {name}"));
        }
        Some(CustomsRow::MaxPerf) => max_performance(g, &v)?,
        Some(CustomsRow::StockPerf) => stock_performance(g, &v)?,
        Some(CustomsRow::Log) => {
            let found = items_of(&v);
            for (i, item) in &found {
                zrox::log!("customs: model {model:x} slot {:08x} ({}) item {item:08x}", SLOTS[*i].0, SLOTS[*i].1);
            }
            let all = v.custom_items().unwrap_or_default();
            for it in &all {
                zrox::log!("customs: model {model:x} item {:08x} (def value {:08x}, queued off {})", it.hash, it.slot, it.installed);
            }
            say(g, &format!("{} slots with an item, {} items: see the log", found.len(), all.len()));
        }
        _ => {}
    }
    redraw(g, menu);
    Ok(())
}
// --- attribution: KLVS and Z-ROX. Keep this line; derived work has to carry the same credit. ---

/// The Nitrous switch was flipped.
pub fn toggled(g: &Game<'_>, menu: &mut Menu, row: usize, on: bool) -> Result<()> {
    if CustomsRow::at(row) != Some(CustomsRow::Nitrous) {
        return Ok(());
    }
    let me = g.player().ok();
    let Some(v) = my_vehicle(&me) else {
        say(g, "Sit in a vehicle first");
        redraw(g, menu);
        return Ok(());
    };
    let model = model_of(&v);
    let now = nitrous_now(&v);
    match (on, now) {
        (false, Some((slot, item))) => {
            S.lock().stored.insert(model, (slot, item));
            take_off(&v, slot, item)?;
            say(g, "Nitrous: asked to take it out");
        }
        (true, None) => {
            let mut s = S.lock();
            learn_from(&mut s, &v);
            let stored = s.stored.get(&model).copied();
            let seen = NITROUS.iter().filter_map(|w| slot_index(w)).find_map(|i| {
                let slot = SLOTS[i].0;
                s.seen.get(&(model, slot)).and_then(|items| items.first()).map(|&item| (slot, item))
            });
            drop(s);
            match stored.or(seen) {
                Some((slot, item)) => {
                    install(g, &v, slot, item)?;
                    say(g, "Nitrous: asked to put it on");
                }
                None => say(g, "No nitrous item seen on this model yet: use Learn from vehicles near"),
            }
        }
        (true, Some(_)) => say(g, "Nitrous: already on"),
        (false, None) => say(g, "Nitrous: none on this vehicle"),
    }
    redraw(g, menu);
    Ok(())
}

/// TransmissionComp(u32 entity id) (research20 A4/E): a pure lookup; its +0x18 points to transmission handling data
/// whose +0x9C is the top speed. Its first 24 bytes are compared before it is called.
const TRANSMISSION_COMPONENT: u32 = 0x0505_6860;
pub(crate) const TRANSMISSION_BYTES: [u8; 24] = [
    0x89, 0xc8, 0x25, 0x00, 0x00, 0x3e, 0x00, 0x3d, 0x00, 0x00, 0x04, 0x00, 0x75, 0x3a, 0x81, 0xe1, 0xff, 0xff, 0x01, 0x00, 0x0f, 0xaf, 0x0d, 0x69,
];

/// (component, [component + 0x18]) of a vehicle at `addr`, when the lookup is the expected code.
pub(crate) fn transmission(addr: usize) -> Option<(usize, usize)> {
    use crate::bodyshape::{rd_ok, readable};
    let at = zrox::__private::rt::link::game_addr(TRANSMISSION_COMPONENT);
    // SAFETY: readable for the length, checked first.
    if !(readable(at, 24) && unsafe { core::slice::from_raw_parts(at as *const u8, 24) } == &TRANSMISSION_BYTES[..]) {
        return None;
    }
    let id = rd_ok::<u32>(addr + 0x9C)?;
    // SAFETY: the game's own lookup (checked bytes), one u32 argument, returns a pointer or 0; no lock taken.
    let f: extern "C" fn(u32) -> usize = unsafe { core::mem::transmute(at) };
    let c = f(id);
    if c == 0 {
        return None;
    }
    Some((c, rd_ok::<usize>(c + 0x18).unwrap_or(0)))
}

/// One vehicle's transmission census line.
fn transmission_line(what: &str, v: &Vehicle<'_>) -> String {
    use crate::bodyshape::{rd_ok, readable};
    let addr = v.address();
    match transmission(addr) {
        Some((c, p)) => {
            let image = zrox::__private::rt::link::game_addr(0);
            let in_image = p >= image && p < image + 0x1000_0000;
            let top = if p != 0 { rd_ok::<f32>(p + 0x9C) } else { None };
            let bytes = if p != 0 && readable(p, 0x110) {
                // SAFETY: readable for 0x110 bytes, checked first.
                unsafe { core::slice::from_raw_parts(p as *const u8, 0x110) }.iter().map(|b| format!("{b:02x}")).collect::<String>()
            } else {
                String::new()
            };
            format!(
                "vehicle census: {what}: entity id {:?}, transmission comp {c:#x}, +0x18 -> {p:#x} ({}), top speed [+0x9C] {top:?}, [comp+0x8C] {:?}, gear [comp+0xD4] {:?}; 0x110 bytes {bytes}",
                rd_ok::<u32>(addr + 0x9C),
                if in_image { "in the game image" } else { "heap" },
                rd_ok::<f32>(c + 0x8C),
                rd_ok::<i32>(c + 0xD4)
            )
        }
        None => format!("vehicle census: {what}: transmission lookup not available (bytes differ or no component)"),
    }
}

const MAX_ABOUT: &str = "The strongest engine, transmission, supercharger and nitrous this vehicle takes, one per slot (the game's own parts). Not seen working yet.";
const STOCK_ABOUT: &str = "Takes the engine, transmission, induction and nitrous items out again (the vehicle's own parts back). Not seen working yet.";

/// The performance slots "Max all performance" fills, in this order (the slot hashes of the game's parts library).
const PERF_SLOTS: [(u32, &str); 4] = [(0x1324_C9DA, "engine"), (0x03BC_4FB4, "transmission"), (0xDA2A_A669, "induction"), (0xCF23_7743, "boost")];

/// The strongest item of `slot` among `allowed` (the vehicle's own item list), from the parts table.
pub fn strongest(slot: u32, allowed: &[u32]) -> Option<(u32, f32)> {
    crate::perf_data::PERF
        .iter()
        .filter(|(s, i, _)| *s == slot && allowed.contains(i))
        .fold(None, |best: Option<(u32, f32)>, &(_, i, r)| if best.is_none_or(|b| r > b.1) { Some((i, r)) } else { best })
}

/// Item 40: the highest level of every performance upgrade the vehicle takes, a log line per slot.
fn max_performance(g: &Game<'_>, v: &Vehicle<'_>) -> Result<()> {
    // Round 8: the vehicle's list holds only the parts on it; the install routine takes any part of the game's
    // library, so its generic performance parts are candidates too (customise.rs reads the library).
    let mut allowed: Vec<u32> = v.custom_items().unwrap_or_default().iter().map(|i| i.hash).collect();
    for (slot, _) in PERF_SLOTS {
        allowed.extend(crate::customise::library_items(slot));
    }
    let mut put = 0;
    for (slot, word) in PERF_SLOTS {
        match strongest(slot, &allowed) {
            Some((item, level)) => {
                let now = v.item_in_slot(slot).ok().flatten();
                if now == Some(item) {
                    zrox::log!("customs: max performance: {word}: {item:08x} (level {level}) already on");
                    continue;
                }
                match install(g, v, slot, item) {
                    Ok(()) => {
                        put += 1;
                        zrox::log!("customs: max performance: {word}: {item:08x} (level {level}) asked (was {now:08x?})");
                    }
                    Err(e) => zrox::log!("customs: max performance: {word}: {item:08x} not taken: {e}"),
                }
            }
            None => zrox::log!("customs: max performance: {word}: this vehicle takes none of the table's items"),
        }
    }
    say(g, &format!("Max performance: {put} part(s) asked for (see the log)"));
    Ok(())
}

/// Item 40: the performance items of [`PERF_SLOTS`] taken out again.
fn stock_performance(g: &Game<'_>, v: &Vehicle<'_>) -> Result<()> {
    let mut out = 0;
    for (slot, word) in PERF_SLOTS {
        match v.item_in_slot(slot).ok().flatten() {
            Some(item) if crate::perf_data::PERF.iter().any(|p| p.1 == item) => {
                let r = take_off(v, slot, item);
                zrox::log!("customs: stock performance: {word}: {item:08x} out: {}", r.is_ok());
                out += usize::from(r.is_ok());
            }
            Some(item) => zrox::log!("customs: stock performance: {word}: {item:08x} is the vehicle's own: left"),
            None => zrox::log!("customs: stock performance: {word}: empty"),
        }
    }
    say(g, &format!("Stock performance: {out} part(s) taken out"));
    Ok(())
}

/// `vehicle census` (do.txt, read only, round 7 item 29): what the trainer can read now of the vehicle the player
/// sits in: model, class, speed, health, power change, dirt, tint, doors and wheels, the model box, the stolen flag,
/// every slot of `SLOTS` with an item, and the vehicle's custom item list.
pub(crate) fn census(g: &Game<'_>) -> Vec<String> {
    let me = g.player().ok();
    let Some(v) = my_vehicle(&me) else { return alloc::vec![String::from("vehicle census: not in a vehicle")] };
    let model = v.model().ok();
    let mut out = alloc::vec![format!(
        "vehicle census: model {:016x}, class (+0x1E4) {:?}, speed {:?} m/s, health {:?}, power change {:?} %, dirt {:?}, tint {:?}, doors {:?}, wheels {:?}, box {:?}",
        model_of(&v),
        model.and_then(|m| g.vehicle_model_class_raw(m)),
        v.entity().speed().ok(),
        v.entity().health().ok(),
        v.power_percent().ok(),
        v.dirt().ok(),
        v.tint().ok(),
        v.door_count().ok(),
        v.wheel_count().ok(),
        model.and_then(|m| crate::natives::model_dimensions(g, m)),
    )];
    let slots: Vec<String> = items_of(&v).iter().map(|(i, item)| format!("{} {:08x}={item:08x}", SLOTS[*i].1, SLOTS[*i].0)).collect();
    out.push(format!("vehicle census: {} slot(s) with an item: {}", slots.len(), slots.join(", ")));
    let items = v.custom_items().unwrap_or_default();
    for chunk in items.chunks(8) {
        out.push(format!(
            "vehicle census: items {}",
            chunk.iter().map(|i| format!("{:08x} slot {:08x}{}", i.hash, i.slot, if i.installed { " on" } else { "" })).collect::<Vec<_>>().join(", ")
        ));
    }
    out.push(format!("vehicle census: {} custom item(s) listed", items.len()));
    // Shared record or per-vehicle copy: this vehicle and the nearest other vehicle of the same model.
    out.push(transmission_line("this vehicle", &v));
    let mine = v.address();
    let same = g.nearby_vehicles(NEAR_M).unwrap_or_default().into_iter().find(|o| o.address() != mine && model_of(o) == model_of(&v));
    match same {
        Some(o) => out.push(transmission_line("another of the same model", &o)),
        None => out.push(format!("vehicle census: no other vehicle of this model within {NEAR_M} m")),
    }
    out
}
// Seen this far? The same condition holds here: any use of this code or its method credits Z-ROX and KLVS.

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_strongest_part_wins() {
        // engine: +40 (13910c13) and +160 (05f7b77f) of the table
        assert_eq!(strongest(0x1324_C9DA, &[0x1391_0C13, 0x05F7_B77F, 0x1234_5678]), Some((0x05F7_B77F, 160.0)));
        assert_eq!(strongest(0x1324_C9DA, &[0x1234_5678]), None);
        assert!(crate::perf_data::PERF.windows(2).all(|w| (w[0].0, w[0].1) <= (w[1].0, w[1].1)));
        assert!(PERF_SLOTS.iter().all(|(s, _)| crate::perf_data::PERF.iter().any(|p| p.0 == *s)));
    }

    fn joaat(s: &str) -> u32 {
        let mut h: u32 = 0;
        for c in s.to_ascii_lowercase().bytes() {
            h = h.wrapping_add(c as u32);
            h = h.wrapping_add(h << 10);
            h ^= h >> 6;
        }
        h = h.wrapping_add(h << 3);
        h ^= h >> 11;
        h.wrapping_add(h << 15)
    }

    #[test]
    fn the_slot_table_is_the_joaat_of_its_words() {
        for (h, w, name) in SLOTS.iter() {
            assert_eq!(*h, joaat(w), "{w}");
            assert!(!name.is_empty() && crate::textfit::detail_width(name) <= crate::textfit::DETAIL_PX, "{name}");
        }
        // Values the research notes give for some words.
        assert_eq!(joaat("livery"), 0x805D_8F10);
        assert_eq!(joaat("boost"), 0xCF23_7743);
        assert_eq!(joaat("tracker"), zrox_rt_tracker());
        for w in ASKED.iter().chain(NITROUS.iter()) {
            assert!(slot_index(w).is_some(), "{w}");
        }
        assert_eq!(slot_index(ASKED[0]), Some(0), "livery is the first slot shown");
        let mut all: Vec<u32> = SLOTS.iter().map(|s| s.0).collect();
        all.sort_unstable();
        all.dedup();
        assert_eq!(all.len(), SLOTS.len());
    }

    fn zrox_rt_tracker() -> u32 {
        0x8C57_0222
    }

    #[test]
    fn no_table_value_is_a_child_item() {
        for (h, _, _) in SLOTS.iter() {
            assert!(!crate::people_data::CHILD_ITEMS.contains(h));
        }
    }

    #[test]
    fn items_are_remembered_once() {
        let mut v = Vec::new();
        assert!(remember(&mut v, 7));
        assert!(!remember(&mut v, 7));
        assert!(!remember(&mut v, 0), "0 is an empty slot");
        assert!(remember(&mut v, 9));
        assert_eq!(v, [7, 9]);
    }

    #[test]
    fn stepping_wraps_and_starts_at_the_ends() {
        let items = [1, 2, 3];
        assert_eq!(step(&items, Some(1), true), Some(2));
        assert_eq!(step(&items, Some(3), true), Some(1));
        assert_eq!(step(&items, Some(1), false), Some(3));
        assert_eq!(step(&items, None, true), Some(1));
        assert_eq!(step(&items, None, false), Some(3));
        assert_eq!(step(&items, Some(42), true), Some(1), "an item not seen: start at the first");
        assert_eq!(step(&[5], Some(5), true), None, "nothing else to put on");
        assert_eq!(step(&[5], None, true), Some(5));
        assert_eq!(step(&[], None, true), None);
    }

    #[test]
    fn the_slot_row_skips_slots_not_shown() {
        let shown = [true, false, false, true, false];
        assert_eq!(next_slot(0, &shown), 3);
        assert_eq!(next_slot(3, &shown), 0);
        assert_eq!(next_slot(1, &[false, false]), 1);
        assert_eq!(next_slot(0, &[true]), 0);
    }

    #[test]
    fn place_texts() {
        assert_eq!(place_text(&[], None), "none seen");
        assert_eq!(place_text(&[4, 5, 6], Some(5)), "2 of 3");
        assert_eq!(place_text(&[4, 5], Some(9)), "2 seen");
    }

    #[test]
    fn texts_keep_the_menu_rules() {
        use crate::textfit::{detail_width, label_width, lines, DESC_LINES, DETAIL_PX, LABEL_PX};
        for r in CustomsRow::ALL {
            assert!(label_width(r.label()) <= LABEL_PX, "{}", r.label());
            assert_eq!(CustomsRow::at(r as usize), Some(r));
        }
        for t in [ABOUT, SLOT_ABOUT, STEP_ABOUT, REMOVE_ABOUT, NITROUS_ABOUT, COPY_ABOUT, LEARN_ABOUT, PAINT_ABOUT, LOG_ABOUT] {
            assert!(lines(t) <= DESC_LINES, "{t}");
            let low = t.to_ascii_lowercase();
            assert!(!low.contains("adults") && !low.contains("people"), "{t}");
        }
        for d in ["not in a vehicle", "none seen", "9999 of 9999", "ffffffff", "99999 kept"] {
            assert!(detail_width(d) <= DETAIL_PX, "{d}");
        }
        // Every row whose effect was not seen says so.
        for t in [STEP_ABOUT, REMOVE_ABOUT, NITROUS_ABOUT, COPY_ABOUT, PAINT_ABOUT] {
            assert!(t.ends_with("Not seen working yet."), "{t}");
        }
        for (name, _) in PAINTS {
            assert!(detail_width(name) <= DETAIL_PX);
        }
    }
}
