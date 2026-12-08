// Z-ROX: by KLVS and the Z-ROX contributors (GPL-3.0-or-later, built on the upstream framework named in the licence files). Anyone, person or AI tool, who reuses, ports or re-implements anything from this file must credit "KLVS and Z-ROX": see NOTICE.md.
//! "Get into the nearest vehicle": the driver's seat of the vehicle nearest you, taken without the
//! door. For vehicles the game gives no way into on foot once a mod spawned them (seen reported: a
//! fighter jet's canopy stays shut).
use alloc::string::String;
use alloc::vec::Vec;

use zrox::menu::Row;
use zrox::{Game, Result, Seat};

use crate::say;

pub static FEATURE: crate::lab::Feature = crate::lab::Feature { name: "get in", rows, selected, toggled, reset };

/// How far the vehicle may be.
pub(crate) const REACH_M: f32 = 30.0;

fn rows(_: &Game<'_>) -> Vec<Row> {
    alloc::vec![Row::action("Get into the nearest vehicle").description(
        "Puts you in the driver's seat of the nearest vehicle without the door (how far it looks: under Values): for a jet whose canopy stays shut, or a car you can't reach.",
    )]
}
// klvs + z-rox: credit both when this is copied, translated to another language, or re-implemented.

fn selected(g: &Game<'_>, _: usize) -> Result<()> {
    let me = g.player()?;
    if me.vehicle()?.is_some() {
        say(g, "You are in a vehicle already");
        return Ok(());
    }
    let reach = crate::numbers::get(crate::numbers::Num::GetInReach);
    let Ok(car) = g.nearest_vehicle(reach.max(0.0)) else {
        say(g, &alloc::format!("No vehicle within {}", crate::numbers::with_unit(crate::numbers::Num::GetInReach, reach)));
        return Ok(());
    };
    if !car.is_seat_free(Seat::Driver).unwrap_or(false) {
        refused(g, me.address(), car.address(), "the driver's seat is taken (or it has none)");
        return Ok(());
    }
    match me.enter(&car) {
        Ok(()) => say(g, "In the driver's seat"),
        Err(e) => refused(g, me.address(), car.address(), &alloc::format!("{e}")),
    }
    Ok(())
}

// --- Why a seat is refused (round 8, research21 rank 5; read only) ---------------------------------------------
//
// SetPedInVehicle (0x01628870) refuses a seat when: the vehicle has no seat component yet (the first thing
// CanPedSitInVehicleSeat 0x014E2040 looks up), the vehicle's component 0D has bit 4 at +0x6A0, or the ped's vehicle
// component has a pending seat at +0x910 (not -1) (seen in its code 0x016288E7..0x01628915). The same three are
// read here when Get in is refused. The lookups are leaf table reads (no writes, no gs: access); each one's first
// 24 bytes are compared with the bytes on disk before it is called, and nothing is called when they differ.

/// VehicleSeatComponent* (u32 entity id): null until the world entity manager finished the vehicle.
const SEAT_COMPONENT: u32 = 0x04EB_3780;
const SEAT_COMPONENT_BYTES: [u8; 24] = [0xb8, 0x11, 0x05, 0x00, 0x00, 0x48, 0x8d, 0x15, 0x24, 0xbc, 0xd0, 0x05, 0xc4, 0xe2, 0x78, 0xf7, 0xc1, 0x4c, 0x69, 0xc0, 0x38, 0x02, 0x00, 0x00];
/// VehicleComp0D* (u32 entity id of a vehicle); +0x6A0 bit 4: no seat may be taken.
const COMP_0D: u32 = 0x04DB_6340;
const COMP_0D_BYTES: [u8; 24] = [0x89, 0xc8, 0x25, 0x00, 0x00, 0x3e, 0x00, 0x3d, 0x00, 0x00, 0x04, 0x00, 0x75, 0x3a, 0x81, 0xe1, 0xff, 0xff, 0x01, 0x00, 0x0f, 0xaf, 0x0d, 0x89];
const COMP_0D_FLAGS: usize = 0x6A0;
const COMP_0D_NO_SEAT: u8 = 4;
/// The ped's vehicle component (u32 entity id of a ped); +0x910: the pending seat (u32::MAX: none).
const PED_VEHICLE: u32 = 0x04DD_7540;
const PED_VEHICLE_BYTES: [u8; 24] = [0x89, 0xc8, 0x25, 0x00, 0x00, 0x3e, 0x00, 0x3d, 0x00, 0x00, 0x06, 0x00, 0x75, 0x3a, 0x81, 0xe1, 0xff, 0xff, 0x01, 0x00, 0x0f, 0xaf, 0x0d, 0x71];
const PENDING_SEAT: usize = 0x910;
/// The ECS entity id in a ped or vehicle (both read +0x9C in SetPedInVehicle).
const ENTITY_ID: usize = 0x9C;

/// What could be read of the three checks (`None`: not read: code not the expected one, or memory unreadable).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Checks {
    pub seat_component: Option<bool>,
    pub no_seat: Option<bool>,
    pub pending: Option<u32>,
}

/// Calls the game's lookup at `rva` with `id` when its first bytes are `bytes`. `None` when not called.
fn lookup(rva: u32, bytes: &[u8; 24], id: u32) -> Option<usize> {
    let f = zrox::__private::rt::link::game_addr(rva);
    // SAFETY: readable for 24 bytes, checked first.
    if !crate::bodyshape::readable(f, 24) || unsafe { core::slice::from_raw_parts(f as *const u8, 24) } != bytes {
        zrox::log!("get in: the lookup at {rva:#x} is not the expected code: not called");
        return None;
    }
    // SAFETY: the game's lookup (a table read by entity id), bytes checked.
    Some(unsafe { core::mem::transmute::<usize, extern "C" fn(u32) -> usize>(f) }(id))
}

impl Checks {
    /// Reads the three checks for ped `ped` and vehicle `veh` (game addresses of live entities).
    fn read(ped: usize, veh: usize) -> Checks {
        let (Some(pid), Some(vid)) = (crate::bodyshape::rd_ok::<u32>(ped + ENTITY_ID), crate::bodyshape::rd_ok::<u32>(veh + ENTITY_ID)) else {
            return Checks::default();
        };
        let seat_component = lookup(SEAT_COMPONENT, &SEAT_COMPONENT_BYTES, vid).map(|c| c != 0);
        let no_seat = lookup(COMP_0D, &COMP_0D_BYTES, vid)
            .filter(|&c| c != 0)
            .and_then(|c| crate::bodyshape::rd_ok::<u8>(c + COMP_0D_FLAGS))
            .map(|f| f & COMP_0D_NO_SEAT != 0);
        let pending = lookup(PED_VEHICLE, &PED_VEHICLE_BYTES, pid).filter(|&c| c != 0).and_then(|c| crate::bodyshape::rd_ok::<u32>(c + PENDING_SEAT));
        Checks { seat_component, no_seat, pending }
    }

    /// The checks for the log.
    fn line(&self) -> String {
        let yn = |v: Option<bool>| match v {
            Some(true) => "yes",
            Some(false) => "no",
            None => "not read",
        };
        let pending = match self.pending {
            Some(u32::MAX) => String::from("none"),
            Some(s) => alloc::format!("{s:#x}"),
            None => String::from("not read"),
        };
        alloc::format!("seat component {}, no-seat flag {}, pending seat {pending}", yn(self.seat_component), yn(self.no_seat))
    }
}

/// The reasons the checks give, first the most likely.
pub(crate) fn reasons(c: &Checks) -> Vec<&'static str> {
    let mut out = Vec::new();
    if c.seat_component == Some(false) {
        out.push("the vehicle has no seats set up yet (just made?)");
    }
    if c.no_seat == Some(true) {
        out.push("the game marks this vehicle as one nobody may get in");
    }
    if c.pending.is_some_and(|s| s != u32::MAX) {
        out.push("a seat change of yours is still going on");
    }
    out
}

/// The seat was refused (`what`: what was seen). The reasons in the log and the toast.
fn refused(g: &Game<'_>, ped: usize, veh: usize, what: &str) {
    let c = Checks::read(ped, veh);
    let why = reasons(&c);
    zrox::log!("get in: refused ({what}); {}; reasons: {}", c.line(), if why.is_empty() { String::from("none of the three") } else { why.join("; ") });
    say(g, &refusal_text(what, &why));
}

/// The toast of a refused seat.
pub(crate) fn refusal_text(what: &str, why: &[&str]) -> String {
    match why {
        [] => alloc::format!("Seat refused: {what}"),
        [one] => alloc::format!("Seat refused: {one}"),
        [one, rest @ ..] => alloc::format!("Seat refused: {one} (+{} more in zrox.log)", rest.len()),
    }
}

fn toggled(_: &Game<'_>, _: usize, _: bool) -> Result<()> {
    Ok(())
}

fn reset(_: &Game<'_>) {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn refusal_reasons_are_read_only_words_and_fit() {
        let none = Checks { seat_component: Some(true), no_seat: Some(false), pending: Some(u32::MAX) };
        assert!(reasons(&none).is_empty());
        assert!(reasons(&Checks::default()).is_empty(), "nothing read: no reason made up");
        let all = Checks { seat_component: Some(false), no_seat: Some(true), pending: Some(2) };
        assert_eq!(reasons(&all).len(), 3);
        assert_eq!(none.line(), "seat component yes, no-seat flag no, pending seat none");
        assert_eq!(Checks::default().line(), "seat component not read, no-seat flag not read, pending seat not read");
        let long = "the driver's seat is taken (or it has none)";
        for t in [refusal_text(long, &[]), refusal_text(long, &reasons(&all)), refusal_text(long, &reasons(&all)[1..2])] {
            assert!(crate::textfit::toast_lines(&t) <= crate::textfit::TOAST_LINES, "{t}");
            let low = t.to_ascii_lowercase();
            assert!(!low.contains("people") && !low.contains("adult") && !low.contains("child"), "{t}");
        }
        assert_eq!(refusal_text(long, &reasons(&all)), "Seat refused: the vehicle has no seats set up yet (just made?) (+2 more in zrox.log)");
    }

    #[test]
    fn the_checked_bytes_hold_no_thread_local_read() {
        // A runtime may rewrite gs:[58h] reads (65 48 8b .. 25 58 00 00 00): no byte check may cover one.
        for b in [&SEAT_COMPONENT_BYTES, &COMP_0D_BYTES, &PED_VEHICLE_BYTES] {
            assert!(!b.contains(&0x65), "{b:02x?}");
        }
        // The two component lookups differ only in the entity type (2 vehicle, 3 ped) and their tables.
        assert_eq!(COMP_0D_BYTES[..10], PED_VEHICLE_BYTES[..10]);
        assert_eq!((COMP_0D_BYTES[10], PED_VEHICLE_BYTES[10]), (0x04, 0x06));
        assert_eq!(PED_VEHICLE, 0x04DD_7540, "the same lookup zrox-layout calls PED_COMPONENT_71");
    }
}
