//! C3MENU3: the menu's picture on its own layer (`larp_gpu::overlay::ui`), and the mouse on it (docs/topics/ui.md
//! "The first-person menu"). [`show`] runs where the gauges are asked for, before a present: what stands on the menu is
//! compared with what was drawn last, and only something new, or something still moving, is drawn again.

use std::sync::Arc;
use std::sync::atomic::AtomicI32;

use larp_gpu::overlay::ui;
use larp_ui::menu::side::{self, Aim, Hit, Hot, View};
use larp_ui::menu::{Device, Hot as On, Scene};
use larp_ui::{Draw, Rect};

use super::rows::{self, Live};
use super::*;
use crate::platform_input;

/// Rows the list goes at a notch of the wheel, and a notch in the message's units.
const NOTCH_ROWS: f32 = 2.0;
const NOTCH: f32 = 120.0;
/// How long after the last change the settings are written.
const SAVE_AFTER: Duration = Duration::from_millis(400);

/// The mouse button is held on this.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Drag {
    /// A row's slider, between these two places across.
    Track { tab: Tab, row: usize, x0: f32, x1: f32 },
    /// The scroll bar, between these two down.
    Bar { y0: f32, y1: f32 },
}

/// The mouse once a picture.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct Mouse {
    /// In the picture; `None` while the game's window is not in front.
    pub(super) at: Option<[f32; 2]>,
    pub(super) down: bool,
    /// Notches turned since the last one, down the list positive.
    pub(super) wheel: f32,
}

/// What a click asks for that is done with the state let go.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Asked {
    Nothing,
    Close,
    Aim,
}

#[derive(Clone, Debug, PartialEq)]
enum Shown {
    Menu(View),
    Aim(Aim),
}

/// What the menu took while it was open, for the log.
#[derive(Clone, Copy, Default)]
struct Cost {
    pictures: u32,
    drawn: u32,
    spent: Duration,
    longest: Duration,
}

impl Cost {
    /// One picture more; `took` with a new drawing.
    fn count(&mut self, took: Option<Duration>) {
        self.pictures += 1;
        if let Some(took) = took {
            self.drawn += 1;
            self.spent += took;
            self.longest = self.longest.max(took);
        }
    }

    fn told(&self) -> String {
        let ms = |d: Duration| d.as_secs_f64() * 1000.0;
        let each = ms(self.spent) / f64::from(self.drawn.max(1));
        format!(
            "overlay: the menu was drawn {} times in {} pictures, {each:.2} ms each (the longest {:.2})",
            self.drawn,
            self.pictures,
            ms(self.longest)
        )
    }
}

/// The last drawing and what it was of.
#[derive(Default)]
pub(super) struct Screen {
    scene: Scene,
    shown: Option<Shown>,
    size: [u32; 2],
    at: Option<Instant>,
    moving: bool,
    /// Scrolled since.
    scrolled: bool,
    pub(super) hits: Vec<Hit>,
    panel: Rect,
    /// The hit under the pointer in it.
    lit: Option<usize>,
    mouse: Option<[f32; 2]>,
    /// The mouse has the menu; not once keys or the pad moved the cursor.
    pointing: bool,
    /// Where the cursor was then.
    cursor: Option<(Tab, usize)>,
    cost: Cost,
}

static SCREEN: Mutex<Option<Screen>> = Mutex::new(None);
static WHEEL: AtomicI32 = AtomicI32::new(0);

fn state() -> std::sync::MutexGuard<'static, MenuState> {
    STATE.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The wheel was turned over the menu, in the message's units.
pub(crate) fn turned(by: i16) {
    WHEEL.fetch_add(i32::from(by), Relaxed);
}

fn device() -> Device {
    match (larp_controls::pad_in_use(), larp_controls::ds4()) {
        (false, _) => Device::Keyboard,
        (true, false) => Device::Xbox,
        (true, true) => Device::PlayStation,
    }
}

/// Before a present of `size`: what is due while the menu is open, and its layer. `hidden`: not to be seen now.
pub(crate) fn show(size: [u32; 2], hidden: bool) {
    let mut screen = SCREEN.lock().unwrap_or_else(PoisonError::into_inner);
    let open = !hidden && !size.contains(&0) && is_open() && stays();
    if open {
        let now = Instant::now();
        let mouse = platform_input::pointer_state(size[0] as f32, size[1] as f32);
        let mouse = Mouse {
            at: mouse.map(|m| [m.0, m.1]),
            down: mouse.is_some_and(|m| m.2),
            wheel: -(WHEEL.swap(0, Relaxed) as f32) / NOTCH,
        };
        let screen = screen.get_or_insert_default();
        let scene = screen.step(size, device(), mouse, now);
        screen.cost.count(scene.is_some().then(|| now.elapsed()));
        if let Some(scene) = scene {
            ui::show(ui::Layer::FirstPerson, Arc::new(scene));
        }
    }
    // (A click on its cross closes it in the step.)
    if !(open && is_open())
        && let Some(was) = screen.take()
    {
        ui::hide(ui::Layer::FirstPerson);
        WHEEL.store(0, Relaxed);
        crate::log(&was.cost.told());
    }
}

/// Closes the menu over the pause menu, the map and the shops (not over the idle camera); a mirror is aimed no longer
/// without its vehicle; the settings are written a moment after the last change. Whether it is still open.
fn stays() -> bool {
    if crate::shop::open() || !crate::drivecam::unpaused() {
        close_if_open();
        return false;
    }
    platform_input::keep_overlay_blocked();
    if is_aiming_mirror() && crate::mirrors::live_status().is_none() {
        let dirty = {
            let mut st = state();
            st.aim_mirror = None;
            AIMING_MIRROR.store(false, Relaxed);
            std::mem::take(&mut st.aim_dirty)
        };
        if dirty {
            crate::mirrors::save_now();
        }
        platform_input::set_aim_mode(false);
    }
    let due = {
        let mut st = state();
        let due = st.dirty && st.last_edit.is_some_and(|t| t.elapsed() >= SAVE_AFTER);
        if due {
            (st.dirty, st.last_edit) = (false, None);
        }
        due
    };
    if due {
        config::save_now();
    }
    true
}

/// Where `v` is between `from` and `to`, 0 to 1.
fn share(v: f32, from: f32, to: f32) -> f32 {
    if to > from { ((v - from) / (to - from)).clamp(0.0, 1.0) } else { 0.0 }
}

impl Screen {
    /// One picture later: the mouse, and a drawing if there is something new to see.
    fn step(&mut self, size: [u32; 2], device: Device, mouse: Mouse, now: Instant) -> Option<Draw> {
        let target = state().aim_mirror.filter(|_| is_aiming_mirror());
        if let Some((target, live)) = target.zip(crate::mirrors::live_status()) {
            self.mouse = mouse.at;
            state().mouse_down = mouse.down;
            return self.aim(rows::aim(target, live.adjust, device), size);
        }
        let asked = self.mouse(&mut state(), mouse, now);
        match asked {
            Asked::Nothing => {}
            Asked::Close => {
                close_if_open();
                return None;
            }
            // The next picture has it.
            Asked::Aim => {
                platform_input::set_aim_mode(true);
                return None;
            }
        }
        let (cfg, dc, live) = (config::snapshot(), drivecam::config_snapshot(), Live::now());
        let view = {
            let mut st = state();
            st.clamp_cursor();
            rows::view(&st, &cfg, &dc, &live, device)
        };
        self.menu(view, size, now)
    }

    /// The mouse: what is under it is picked when it moves there, and done with a click.
    pub(super) fn mouse(&mut self, st: &mut MenuState, mouse: Mouse, now: Instant) -> Asked {
        let clicked = mouse.down && !st.mouse_down;
        st.mouse_down = mouse.down;
        if !mouse.down {
            st.drag = None;
        }
        let cursor = (st.tab, st.selected);
        if self.cursor.replace(cursor).is_some_and(|was| was != cursor) {
            self.pointing = false;
        }
        let was = std::mem::replace(&mut self.mouse, mouse.at);
        let Some(at) = mouse.at else { return Asked::Nothing };
        // Seen first, or back in the window: not a move.
        let moved = was.is_some_and(|p| p != at);
        self.pointing |= moved || clicked || mouse.wheel != 0.0;
        if mouse.wheel != 0.0 && self.panel.has(at) {
            self.scene.scroll(mouse.wheel * NOTCH_ROWS);
            self.scrolled = true;
        }
        if !(moved || clicked) {
            return Asked::Nothing;
        }
        // What the last drawing has there, if it was of this tab.
        let of_now = matches!(&self.shown, Some(Shown::Menu(v)) if v.tab == st.tab as usize);
        let hit = self.hits.iter().rev().find(|h| of_now && h.rect.has(at)).copied();
        // A key or a button is waited for: no click becomes it, only the cross does something.
        if st.binding.is_some() {
            if clicked && hit.is_some_and(|h| h.what == Hot::Close) {
                st.binding = None;
                return Asked::Close;
            }
            return Asked::Nothing;
        }
        if let Some(drag) = st.drag {
            self.dragged(st, drag, at, now);
            return Asked::Nothing;
        }
        let asked = match hit.map(|h| h.what) {
            Some(Hot::Menu(On::Row(i) | On::Less(i) | On::More(i) | On::Track { row: i, .. })) if i < st.row_count() => {
                st.selected = i;
                if clicked {
                    st.picked();
                    self.click(st, hit.map(|h| h.what), at, now)
                } else {
                    Asked::Nothing
                }
            }
            what if clicked => self.click(st, what, at, now),
            _ => Asked::Nothing,
        };
        self.cursor = Some((st.tab, st.selected));
        asked
    }

    /// The left button came down on `what`; a row under it is the picked one by now.
    fn click(&mut self, st: &mut MenuState, what: Option<Hot>, at: [f32; 2], now: Instant) -> Asked {
        let zone = st.tab == Tab::Colors && matches!(color_row_kind(st, st.selected), ColorRow::Zone(_));
        let (dir, confirm) = match what {
            Some(Hot::Close) => return Asked::Close,
            Some(Hot::Color(i)) => {
                pick_color(st, i, now);
                return Asked::Nothing;
            }
            Some(Hot::Menu(On::Tab(i))) if i < TABS.len() => {
                st.turn_to(TABS[i]);
                return Asked::Nothing;
            }
            Some(Hot::Menu(On::Bar { y0, y1 })) => {
                self.drag(st, Drag::Bar { y0, y1 }, at, now);
                return Asked::Nothing;
            }
            Some(Hot::Menu(On::Track { row, x0, x1 })) => {
                self.drag(st, Drag::Track { tab: st.tab, row, x0, x1 }, at, now);
                return Asked::Nothing;
            }
            // Beside a slider's track the click only picks the row.
            Some(Hot::Menu(On::Row(i)))
                if self.hits.iter().any(|h| matches!(h.what, Hot::Menu(On::Track { row, .. }) if row == i)) =>
            {
                return Asked::Nothing;
            }
            // The arrows go through the presets; the rest of a zone's row opens its shades.
            Some(Hot::Menu(On::Less(_))) => (-1, !zone),
            Some(Hot::Menu(On::More(_))) => (1, !zone),
            Some(Hot::Menu(On::Row(_))) => (i32::from(!zone), true),
            _ => return Asked::Nothing,
        };
        adjust_selected(st, dir, confirm, now);
        // No key is held from this press.
        if st.binding.is_some() {
            st.bind_wait_release = false;
        }
        if st.aim_mirror.is_some() {
            st.aim_wait_release = false;
            return Asked::Aim;
        }
        Asked::Nothing
    }

    fn drag(&mut self, st: &mut MenuState, drag: Drag, at: [f32; 2], now: Instant) {
        st.drag = Some(drag);
        self.dragged(st, drag, at, now);
    }

    fn dragged(&mut self, st: &mut MenuState, drag: Drag, at: [f32; 2], now: Instant) {
        match drag {
            Drag::Track { tab, row, x0, x1 } if tab == st.tab => _ = set_slider_frac(st, row, share(at[0], x0, x1), now),
            Drag::Track { .. } => st.drag = None,
            Drag::Bar { y0, y1 } => {
                self.scene.scroll_to(share(at[1], y0, y1));
                self.scrolled = true;
            }
        }
    }

    /// The menu's drawing, if it is not the one that shows.
    pub(super) fn menu(&mut self, view: View, size: [u32; 2], now: Instant) -> Option<Draw> {
        let pointer = self.mouse.filter(|_| self.pointing);
        let under = |hits: &[Hit]| pointer.and_then(|p| hits.iter().rposition(|h| h.rect.has(p)));
        let same = self.size == size && matches!(&self.shown, Some(Shown::Menu(v)) if *v == view);
        if same && !self.moving && !self.scrolled && under(&self.hits) == self.lit {
            return None;
        }
        let dt = self.at.map_or(0.0, |at| now.saturating_duration_since(at).as_secs_f32().min(0.1));
        let drawn: side::Drawn = self.scene.side(&view, size, dt, pointer);
        // (With letters missing from their page the next drawing has them.)
        self.moving = drawn.moving || drawn.scene.short();
        self.lit = under(&drawn.hits);
        (self.hits, self.panel, self.at) = (drawn.hits, drawn.panel, Some(now));
        (self.shown, self.size, self.scrolled) = (Some(Shown::Menu(view)), size, false);
        Some(drawn.scene)
    }

    /// The panel's drawing while a mirror is aimed, if it is not the one that shows. The menu comes in anew after it.
    fn aim(&mut self, aim: Aim, size: [u32; 2]) -> Option<Draw> {
        if self.size == size && matches!(&self.shown, Some(Shown::Aim(a)) if *a == aim) {
            return None;
        }
        let made = side::aim(&aim, size);
        let shown = (!made.short()).then_some(Shown::Aim(aim));
        *self = Screen { mouse: self.mouse, cost: self.cost, shown, size, ..Screen::default() };
        Some(made)
    }
}

/// A colour of the palette becomes the zone's the palette is for.
fn pick_color(st: &mut MenuState, i: usize, now: Instant) {
    let Some(preset) = COLOR_PRESETS.get(i) else { return };
    let zone = palette_zone(st);
    config::update_live(|c| zone.set(&mut c.dial_colors, preset.rgb), false);
    st.dirty = true;
    st.last_edit = Some(now);
}
