//! C3MENU3: the menu's drawing, on a thread of its own: the input's poll only leaves the [`View`] here.
//!
//! The thread sleeps while the menu is closed. While it is open it draws when the view, the pointer or the picture's
//! size changed, and once per presented picture, at most every [`FRAME`], while something in the scene moves. It also
//! does the menu's calls into add-ons ([`Job`]).

#[cfg(not(test))]
use std::sync::Arc;
use std::sync::{Condvar, Mutex, MutexGuard, PoisonError};
#[cfg(not(test))]
use std::time::{Duration, Instant};

use larp_gpu::overlay::ui;
use larp_ui::menu::{Hit, View};
#[cfg(not(test))]
use larp_ui::menu::{Drawn, Scene};

use super::Job;
use super::view::Place;

/// The least time between two pictures of the menu.
#[cfg(not(test))]
const FRAME: Duration = Duration::from_micros(8_333);
/// How often the next present is looked for while something moves.
#[cfg(not(test))]
const NEXT: Duration = Duration::from_millis(2);
/// How often the picture's size is looked at while nothing does.
#[cfg(not(test))]
const REST: Duration = Duration::from_millis(100);

struct Board {
    /// The menu as it stands; `None`: closed.
    view: Option<View>,
    place: Option<Place>,
    pointer: Option<[f32; 2]>,
    /// The view or the pointer changed since the last drawing.
    fresh: bool,
    /// Scrolled by the wheel since then, in rows; dragged to this share of the list.
    rows: f32,
    to: Option<f32>,
    jobs: Vec<Job>,
    /// Where the last drawing put what, and which page it was.
    hits: Vec<Hit>,
    hits_of: Option<Place>,
}

static BOARD: Mutex<Board> = Mutex::new(Board {
    view: None,
    place: None,
    pointer: None,
    fresh: false,
    rows: 0.0,
    to: None,
    jobs: Vec::new(),
    hits: Vec::new(),
    hits_of: None,
});
static WAKE: Condvar = Condvar::new();

fn board() -> MutexGuard<'static, Board> {
    BOARD.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Changes the board and wakes the thread, which starts at the first change.
fn change(f: impl FnOnce(&mut Board)) {
    f(&mut board());
    #[cfg(not(test))]
    {
        static START: std::sync::Once = std::sync::Once::new();
        START.call_once(|| {
            if let Err(e) = std::thread::Builder::new().name("larp: menu".into()).spawn(run) {
                tracing::error!("settings menu: its drawing thread did not start: {e}");
            }
        });
    }
    WAKE.notify_one();
}

/// The menu shows `view`, whose place is `place`, with the pointer at `pointer` (`None`: hidden).
pub(super) fn show(view: View, place: Place, pointer: Option<[f32; 2]>) {
    change(|b| {
        b.fresh |= b.pointer != pointer || b.view.as_ref() != Some(&view);
        b.view = Some(view);
        b.place = Some(place);
        b.pointer = pointer;
    });
}

/// The pointer moved.
pub(super) fn point(at: [f32; 2]) {
    change(|b| {
        b.fresh = true;
        b.pointer = Some(at);
    });
}

/// The menu is closed: its picture goes at the next present.
pub(super) fn hide() {
    change(|b| {
        b.view = None;
        b.hits.clear();
        (b.rows, b.to) = (0.0, None);
        ui::hide(ui::Layer::Menu);
    });
}

/// Scrolls the list by `rows`.
pub(super) fn scroll(rows: f32) {
    change(|b| {
        b.rows += rows;
        b.fresh = true;
    });
}

/// Shows the part of the list `share` of the way down it.
pub(super) fn scroll_to(share: f32) {
    change(|b| {
        (b.rows, b.to) = (0.0, Some(share));
        b.fresh = true;
    });
}

/// Something for the drawing thread to do. A slider dragged on, or a second question for the same, takes the place of
/// the last one still waiting.
pub(super) fn job(job: Job) {
    change(|b| {
        if b.jobs.last().is_some_and(|last| job.replaces(last)) {
            b.jobs.pop();
        }
        b.jobs.push(job);
    });
}

/// What the last drawing has at `at`, if it was of the page `place` names.
pub(super) fn hit(at: [f32; 2], place: Place) -> Option<Hit> {
    let b = board();
    if b.hits_of != Some(place) {
        return None;
    }
    b.hits.iter().rev().find(|h| h.rect.has(at)).copied()
}

#[cfg(not(test))]
fn run() {
    let mut scene = Scene::default();
    let mut size = None;
    let mut last: Option<Instant> = None;
    let (mut moving, mut presents) = (false, 0);
    loop {
        let jobs = {
            let mut b = board();
            loop {
                if !b.jobs.is_empty() {
                    break std::mem::take(&mut b.jobs);
                }
                if b.view.is_none() {
                    (scene, size, last, moving) = (Scene::default(), None, None, false);
                    b = WAKE.wait(b).unwrap_or_else(PoisonError::into_inner);
                    continue;
                }
                let picture = ui::picture();
                let due = b.fresh || picture != size || (moving && ui::presents() != presents);
                let wait = match last {
                    _ if picture.is_none() => REST,
                    _ if !due => if moving { NEXT } else { REST },
                    Some(at) => FRAME.saturating_sub(at.elapsed()),
                    None => Duration::ZERO,
                };
                if wait.is_zero() {
                    break Vec::new();
                }
                b = WAKE.wait_timeout(b, wait).unwrap_or_else(PoisonError::into_inner).0;
            }
        };
        if !jobs.is_empty() {
            super::work(jobs);
            continue;
        }
        let Some(picture) = ui::picture() else { continue };
        let (view, place, pointer, rows, to) = {
            let mut b = board();
            b.fresh = false;
            let Some(view) = b.view.clone() else { continue };
            (view, b.place, b.pointer, std::mem::take(&mut b.rows), b.to.take())
        };
        if let Some(share) = to {
            scene.scroll_to(share);
        }
        if rows != 0.0 {
            scene.scroll(rows);
        }
        let dt = last.map_or(0.0, |at| at.elapsed().as_secs_f32().min(0.1));
        last = Some(Instant::now());
        let Drawn { scene: made, hits, moving: moves } = scene.draw(&view, picture, dt, pointer);
        // Letters were missing from their page: the next drawing has them.
        moving = moves || made.short();
        size = Some(picture);
        let mut b = board();
        if b.view.is_some() {
            presents = ui::presents();
            (b.hits, b.hits_of) = (hits, place);
            ui::show(ui::Layer::Menu, Arc::new(made));
        }
    }
}

/// For the tests, which draw nothing: the view left here.
#[cfg(test)]
pub(super) fn left() -> Option<View> {
    board().view.clone()
}

/// For the tests: what stands where, as a drawing of the view left here would say.
#[cfg(test)]
pub(crate) fn put_hits(hits: Vec<Hit>) {
    let mut b = board();
    b.hits_of = b.place;
    b.hits = hits;
}

/// For the tests: how far the list was scrolled, and to where it was dragged, since the last call.
#[cfg(test)]
pub(crate) fn scrolls() -> (f32, Option<f32>) {
    let mut b = board();
    (std::mem::take(&mut b.rows), b.to.take())
}

#[cfg(test)]
pub(super) fn take_jobs() -> Vec<Job> {
    std::mem::take(&mut board().jobs)
}
