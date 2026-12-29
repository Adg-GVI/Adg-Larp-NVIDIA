//! Teleport > Benchmark spots: the places the benchmark flies through, as rows of the menu
//! ([`rows`], [`selected`]; docs/topics/trainer.md, "Free camera and teleports"). The places are the
//! benchmark's own list (`Addons/benchmark/src/spots.rs`, taken in here as it is); the benchmark itself is
//! not part of the menu.
//!
//! "Save this spot" keeps a place found with the free camera.

use alloc::string::String;
use alloc::vec::Vec;

use zrox::menu::Row;
use zrox::{Game, Result, Vec3};

use crate::say;

// (Its flight heights and where each place comes from are the benchmark's: not read here.)
#[allow(dead_code)]
#[path = "../../../../../benchmark/src/spots.rs"]
mod list;
pub use list::{Spot, SPOTS};

/// A spot's landing point.
fn at(s: &Spot) -> Vec3 {
    Vec3::new(s.x, s.y, s.z)
}

/// Teleport > Benchmark spots.
pub const PAGE: u32 = 0xED;
pub const TITLE: &str = "Benchmark spots";
pub const ABOUT: &str = "Go to one of the places the benchmark flies through: the same point, facing the same way, every time.";

/// The page's rows: every spot of the benchmark, in its order (a new spot in [`SPOTS`] gets its row).
pub fn rows() -> Vec<Row> {
    SPOTS
        .iter()
        .map(|s| {
            Row::action(s.name).detail(s.kind).description(alloc::format!(
                "Takes you to the benchmark's {} spot, at {}. Sitting in a vehicle, the vehicle comes along.",
                s.slug,
                place(at(s))
            ))
        })
        .collect()
}

/// A row was chosen. On foot: the benchmark's own landing (`Player::teleport_exact`: held high until
/// the ground has loaded). It refuses a player in a vehicle: the vehicle is then moved as Saved
/// places moves it.
pub fn selected(g: &Game<'_>, row: usize) -> Result<()> {
    let Some(s) = SPOTS.get(row) else { return Ok(()) };
    let me = g.player()?;
    if me.vehicle()?.is_some() {
        let _ = g.request_collision_at(at(s));
        crate::more::go(g, at(s), s.heading)?;
    } else {
        // The hold of an older move must not pull the player back from here.
        let _ = crate::more::new_move();
        crate::joymaps::note_departure(g);
        // A scenario (leaning on a rail) would pull the player back: dropped first.
        let _ = me.clear_tasks();
        me.teleport_exact(at(s), s.heading)?;
    }
    say(g, &alloc::format!("Teleporting to {}", s.name));
    Ok(())
}

/// How many places "Save this spot" keeps; the oldest is replaced after that.
pub const SAVED_MAX: usize = 10;

fn key(n: usize) -> String {
    alloc::format!("spot.{n}")
}

/// The saved places, by slot number.
pub fn saved(g: &Game<'_>) -> Vec<(usize, Vec3)> {
    let store = g.store();
    (0..SAVED_MAX).filter_map(|n| store.get_vec3(&key(n)).map(|v| (n, v))).collect()
}

/// Saves `at` in the next slot (round the slots); returns the slot.
pub fn save(g: &Game<'_>, at: Vec3) -> zrox::Result<usize> {
    let store = g.store();
    let n = next_slot(store.get_i64("spot.next"));
    store.set_vec3(&key(n), at)?;
    store.set("spot.next", (n + 1) % SAVED_MAX)?;
    Ok(n)
}

/// The slot the next save goes to, from the stored counter.
pub fn next_slot(stored: Option<i64>) -> usize {
    stored.and_then(|n| usize::try_from(n).ok()).filter(|&n| n < SAVED_MAX).unwrap_or(0)
}

/// `x, y, z` rounded to metres, for rows and messages.
pub fn place(v: Vec3) -> String {
    alloc::format!("{:.0}, {:.0}, {:.0}", v.x, v.y, v.z)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_menu_page_lists_every_spot_and_its_texts_fit() {
        use crate::textfit::{detail_width, label_width, lines, DESC_LINES, LABEL_PX, ROW_PX};
        let rows = rows();
        assert_eq!(rows.iter().map(|r| r.label.as_str()).collect::<Vec<_>>(), SPOTS.iter().map(|s| s.name).collect::<Vec<_>>());
        for (r, s) in rows.iter().zip(&SPOTS) {
            assert_eq!(r.detail, s.kind);
            assert!(r.description.contains(s.slug), "{}", r.description);
            assert!(label_width(&r.label) <= LABEL_PX && label_width(&r.label) + detail_width(&r.detail) <= ROW_PX, "{}", r.label);
            assert!(lines(&r.description) <= DESC_LINES, "{}", r.description);
        }
    }

    #[test]
    fn saves_go_round_the_slots() {
        assert_eq!(next_slot(None), 0);
        assert_eq!(next_slot(Some(3)), 3);
        assert_eq!(next_slot(Some(SAVED_MAX as i64)), 0);
        assert_eq!(next_slot(Some(-1)), 0);
        assert_eq!(place(Vec3::new(1.4, -2.6, 30.0)), "1, -3, 30");
    }
}
