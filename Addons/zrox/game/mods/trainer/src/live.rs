//! C3LIVE: the game driven from outside while it runs (docs/topics/live.md "Commands"): commands from the page the host
//! shares (`Addons/live/src/page.rs`, taken in here as it is), each followed to its end and answered, and the game's state
//! written back at every step, some 30 times a second. Nothing of it is there unless `LARP_LIVE_PAGE` names a page.
//!
//! Angles are degrees as in `VICTORY_PROBE_VIEW`: 0 looks north (+y), 90 west (-x); pitch is up.

use alloc::boxed::Box;
use alloc::collections::VecDeque;
use alloc::format;
use alloc::rc::Rc;
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;
use core::cell::{Cell, RefCell};
use core::fmt::Write;

use zrox::camera::{CameraView, Ease};
use zrox::libm::{cosf, sinf};
use zrox::query::Hits;
use zrox::{Camera, DrivingStyle, Entity, Error, Flow, Gait, Game, Model, Result, Rotation, Seat, Vec3, Vehicle};

use crate::TrainerMenu;

#[path = "../../../../../live/src/page.rs"]
mod page;
use page::{Field, Page, ASK_MOST, VARIABLE, WORDS};

/// What a command that takes time does at each step: its answer, once there is one.
type Poll = Box<dyn FnMut(&Game<'_>) -> Result<Option<String>>>;

/// A command begun: over at once, or to be followed.
enum Begun {
    Done(String),
    Wait(Poll),
}

/// The longest a command may take.
const MOST_MS: u64 = 60_000;
/// A landing counts once he has stood this long; the watch over it goes on for [`WATCH_MS`].
const LANDED_MS: u64 = 250;
const WATCH_MS: u64 = 10_000;
/// Moved this far between two steps, he was taken there by the game, not by his feet or a car.
const JUMP_M: f32 = 20.0;
/// The world loads around the camera once it is this far from the player.
const FAR_M: f32 = 150.0;

const WORDS_OF_IT: &str = "\
tp x y [z] [heading]: there, with the car if in one; no z: on the ground
put x y z [heading]: exactly there at once, no waiting for the ground
heading h
car [name|0xhash]: a new car, the player in it (no name: like the nearest)
cars [words]: the models by name
enter [walk | lit [name]] | parts [radius] | leave | repair | flip | boost speed | delcar | engine on|off
lights on|off|auto: the title's own command for a car's lights; says what then burns
drive x y [z] speed [stop within] | cruise speed | walk|run|sprint x y [z] | stop
cam x y z yaw pitch [fov] [ms] | cam look x y z tx ty tz [fov] [ms] | cam on dx dy dz [fov] | cam off
time hh:mm | freeze on|off | weather name|0xhash|off | slow scale|off | traffic density|off
rain drops [heavy] | rain off: rain here whatever the weather, 0 to 1 | wet level|off: how wet the ground is
clear [radius] | god on|off | never on|off | wanted n | heal | weapon name [ammo]
near [radius] | ray x y z x y z | ground x y [z] | me | skip | focus x y z | wait ms
native 0xhash [0xhash|12|1.5|x,y,z|me|car ...]: a command of the title's scripts, its answer as bits, a number, a fraction
anything else: a step of the menu (testhook.rs): rows, select, toggle, clock ...";

/// The commands of one asking, one after the other.
struct Job {
    number: u32,
    lines: VecDeque<String>,
    said: String,
    now: Option<(Poll, u64)>,
}

/// Where the player was put, watched for a while: the game draws him back now and then after a landing (`probe.rs`
/// `ToGround`).
#[derive(Clone, Copy)]
struct Watch {
    place: Place,
    last: Vec3,
    until: u64,
    again: u32,
}

#[derive(Clone, Copy)]
struct Place {
    x: f32,
    y: f32,
    /// The exact height and the heading (radians); no height: on the ground.
    z: Option<f32>,
    heading: Option<f32>,
}

struct Live {
    page: &'static Page,
    trainer: Rc<RefCell<TrainerMenu>>,
    seen: u32,
    job: Option<Job>,
    steps: u32,
    began: u64,
    cam: Option<Camera>,
    /// C3HUNT: cameras that led before a jump, and the step from which they may go: the new one leads by then.
    left: Vec<(Camera, u32)>,
    /// Where our camera is, for the world to load there; and when that was last asked for.
    cam_at: Option<Vec3>,
    focus_at: u64,
    watch: Rc<Cell<Option<Watch>>>,
    /// The people, the cars and the mission's flag: looked at twice a second.
    crowd: [u32; 3],
    /// C3HUNT: the lightning of the step before, and how many have struck.
    lightning: (u32, u32),
}

/// Follows the page, if there is one.
pub(crate) fn start(g: &Game<'_>, trainer: Rc<RefCell<TrainerMenu>>) {
    let Some(address) = zrox::host::env_var(VARIABLE) else { return };
    let address = usize::from_str_radix(address.trim().trim_start_matches("0x"), 16).unwrap_or(0);
    // SAFETY: the host sets the variable to a page of its own, never freed; the page says itself that it is one.
    let Some(page) = (unsafe { Page::at(address) }) else {
        zrox::log!("live: {VARIABLE} names no page");
        return;
    };
    zrox::log!("live: commands are taken, the state is written");
    // (A command asked for before now is still to be done: its asker waits.)
    let seen = page.taken();
    let mut live = Live { page, trainer, seen, job: None, steps: 0, began: g.now_ms(), cam: None, left: Vec::new(), cam_at: None, focus_at: 0, watch: Rc::new(Cell::new(None)), crowd: [0; 3], lightning: (0, 0) };
    g.want_frequent_steps(10_000);
    g.every(1, move |g| {
        g.want_frequent_steps(10_000);
        live.step(g);
        Ok(Flow::Continue)
    });
}

/// C3HUNT: from `was` to `is` no camera moves in one step: over 5 m, or turned by over 30 degrees. (A loop that steers ours
/// moves it by less: 60 m/s are 2.4 m a frame at 25 a second, half a turn a second is 7 degrees.)
fn jumps(was: &CameraView, is: &CameraView) -> bool {
    let looks = |r: Rotation| Vec3::new(-sinf(r.yaw) * cosf(r.pitch), cosf(r.yaw) * cosf(r.pitch), sinf(r.pitch));
    let (a, b) = (looks(was.rotation), looks(is.rotation));
    was.position.distance(is.position) > 5.0 || a.x * b.x + a.y * b.y + a.z * b.z < cosf(30f32.to_radians())
}

/// The numbers `words` begin with.
/// C3HUNT: the lightning now and how many have struck, from those of the step before: one more where one begins or another
/// kind takes its place. (One that is over between two steps is not seen.)
fn struck((was, strikes): (u32, u32), now: u32) -> (u32, u32) {
    (now, strikes + u32::from(now != 0 && now != was))
}

fn numbers(words: &[&str]) -> Vec<f32> {
    words.iter().map_while(|w| w.trim_matches(',').parse::<f32>().ok().filter(|v| v.is_finite())).collect()
}

fn wrong(what: &'static str) -> Error {
    Error::InvalidArgument(what)
}

/// C3LIGHT: what of a car's lights burns: its low and high beam are part states of the title's.
fn lights(car: &Vehicle<'_>) -> String {
    let on = |part: u32| car.part_state(part).unwrap_or(false);
    let beam = if on(HIGH_BEAM) { "high" } else if on(LOW_BEAM) { "low" } else { "off" };
    format!("headlights {beam}, {} part states", car.parts().map_or(0, |p| p.len()))
}

const HIGH_BEAM: u32 = 0xE3A0_BAC9;
const LOW_BEAM: u32 = 0xC6A2_C4F2;

/// C3LIGHT: the nearest car with a low beam among its part states and nobody at its wheel, of the models `words` name (none:
/// any). The title gives its own cars their part states; one made by [`new_car`] has none, so its lights never burn.
fn lit_car<'g>(g: &'g Game<'_>, words: &str) -> Result<Vehicle<'g>> {
    let models = g.find_vehicle_models(words);
    for car in g.nearby_vehicles(150.0)? {
        let model = car.model()?;
        let fits = words.is_empty() || models.iter().any(|m| m.model == model);
        if fits && car.is_seat_free(Seat::Driver).unwrap_or(false) && car.parts().is_ok_and(|p| p.iter().any(|p| p.hash == LOW_BEAM)) {
            return Ok(car);
        }
    }
    Err(Error::NotFound)
}

fn on_off(words: &[&str]) -> Result<bool> {
    match words {
        ["on"] => Ok(true),
        ["off"] => Ok(false),
        _ => Err(wrong("on or off")),
    }
}

fn hash(text: &str) -> Option<u64> {
    u64::from_str_radix(text.strip_prefix("0x")?, 16).ok()
}

fn place(v: Vec3) -> String {
    format!("{:.2} {:.2} {:.2}", v.x, v.y, v.z)
}

/// A model's name as the game shows it.
fn name(g: &Game<'_>, model: Model) -> String {
    g.vehicle_models().iter().find(|m| m.model == model).map_or_else(|| format!("{:#018x}", model.hash()), |m| m.label())
}

fn flat(a: Vec3, x: f32, y: f32) -> f32 {
    Vec3::new(a.x - x, a.y - y, 0.0).length()
}

/// The top of the map at x, y, once its collision is loaded; from just over `z` where that is given.
fn loaded_ground(g: &Game<'_>, x: f32, y: f32, z: Option<f32>) -> Option<f32> {
    let (from, to) = z.map_or((1500.0, -200.0), |z| (z + 2.0, z - 40.0));
    g.raycast(Vec3::new(x, y, from), Vec3::new(x, y, to), Hits::MAP, None).ok()?.map(|hit| hit.position.z)
}

/// Sends the player to a place on foot: held above it until its ground has loaded, then down (the SDK's teleports), with
/// the title's own warp, without which he is drawn back.
fn land(g: &Game<'_>, to: &Place) -> Result<()> {
    let me = g.player()?;
    let _ = crate::more::new_move();
    let _ = me.clear_tasks();
    match to.z {
        Some(z) => me.teleport_exact(Vec3::new(to.x, to.y, z), to.heading.unwrap_or(me.heading()?))?,
        None => me.teleport_to_ground(to.x, to.y)?,
    }
    let above = me.position()?;
    crate::natives::warp_entity(g, &me.entity(), above);
    Ok(())
}

fn on_foot(g: &Game<'_>, to: Place, watch: Rc<Cell<Option<Watch>>>) -> Result<Poll> {
    watch.set(None);
    land(g, &to)?;
    let (began, mut tries, mut down) = (g.now_ms(), 1u32, None::<(u64, Vec3)>);
    Ok(Box::new(move |g| {
        let (me, now) = (g.player()?, g.now_ms());
        if me.teleport_pending() {
            down = None;
            return Ok(None);
        }
        let pos = me.position()?;
        // (The landing rule may take ground up to 30 m from the point.)
        let off = flat(pos, to.x, to.y) > 40.0 || to.z.is_some_and(|z| (pos.z - z).abs() > 5.0);
        if me.teleport_missed() || off {
            if tries >= 4 {
                return Err(Error::Failed("four landings there, none was kept"));
            }
            tries += 1;
            down = None;
            land(g, &to)?;
            return Ok(None);
        }
        let (since, at) = *down.get_or_insert((now, pos));
        if (pos - at).length() > 0.5 {
            down = Some((now, pos));
            return Ok(None);
        }
        if now.saturating_sub(since) < LANDED_MS {
            return Ok(None);
        }
        if let Some(h) = to.heading {
            let _ = me.set_heading(h);
        }
        watch.set(Some(Watch { place: to, last: pos, until: now + WATCH_MS, again: 0 }));
        Ok(Some(format!("at {} after {} ms, landing {tries}", place(pos), now - began)))
    }))
}

/// Sends the car with the player in it: it stays where it is until the ground there has loaded.
fn by_car(g: &Game<'_>, to: Place, watch: Rc<Cell<Option<Watch>>>) -> Result<Poll> {
    watch.set(None);
    let _ = crate::more::new_move();
    let (began, mut asked, mut there) = (g.now_ms(), 0u64, None::<u64>);
    Ok(Box::new(move |g| {
        let (me, now) = (g.player()?, g.now_ms());
        let car = me.vehicle()?.ok_or(Error::Refused("he is not in the car any more"))?;
        if let Some(since) = there {
            if now.saturating_sub(since) < LANDED_MS {
                return Ok(None);
            }
            let _ = g.set_streaming_focus(None, 0);
            return Ok(Some(format!("at {} with the car after {} ms", place(car.position()?), now - began)));
        }
        let z = to.z.unwrap_or_else(|| g.ground_height(Vec3::new(to.x, to.y, 1500.0)).unwrap_or(50.0));
        if now >= asked + 2_000 || asked == 0 {
            asked = now;
            g.set_streaming_focus(Some(Vec3::new(to.x, to.y, z)), 5_000)?;
        }
        g.request_collision_at(Vec3::new(to.x, to.y, z))?;
        let Some(ground) = loaded_ground(g, to.x, to.y, to.z) else { return Ok(None) };
        car.set_position(Vec3::new(to.x, to.y, to.z.unwrap_or(ground).max(ground) + 0.8))?;
        let _ = car.set_velocity(Vec3::ZERO);
        if let Some(h) = to.heading {
            let _ = car.set_heading(h);
        }
        there = Some(now);
        Ok(None)
    }))
}

/// A new car with the player at its wheel; the one he sits in goes.
fn new_car(g: &Game<'_>, model: Model) -> Result<Poll> {
    let began = g.now_ms();
    let old = match g.player()?.vehicle()? {
        Some(car) => {
            g.player()?.leave_vehicle_warp(&car)?;
            Some(car.handle()?)
        }
        None => None,
    };
    let (mut old, mut new, mut since) = (old, None, 0u64);
    Ok(Box::new(move |g| {
        let (me, now) = (g.player()?, g.now_ms());
        let Some(handle) = new else {
            if let Some(h) = old {
                if me.vehicle()?.is_some() {
                    return Ok(None);
                }
                old = None;
                if let Ok(car) = g.entity_from_handle(h) {
                    let _ = car.delete();
                }
            }
            let at = crate::vehfix::spawn_point(g, model, me.ahead(5.0)?);
            return match g.spawn_vehicle(model, at, me.heading()?) {
                Ok(car) => {
                    (new, since) = (Some(car.handle()?), now);
                    Ok(None)
                }
                Err(Error::ModelStreaming) => Ok(None),
                Err(e) => Err(e),
            };
        };
        let car = g.entity_from_handle(handle).ok().and_then(|e| e.as_vehicle()).ok_or(Error::EntityGone)?;
        if me.vehicle()?.is_some() {
            let _ = car.set_engine_on(true, true, false);
            return Ok(Some(format!("in {} at {} after {} ms", name(g, model), place(car.position()?), now - began)));
        }
        // (Two steps for the game to finish the car: seated in it before, he falls out.)
        if now.saturating_sub(since) >= 100 && car.is_seat_free(Seat::Driver)? {
            let _ = me.enter(&car);
        } else if now.saturating_sub(since) > 10_000 {
            return Err(Error::Failed("no driver's seat came free"));
        }
        Ok(None)
    }))
}

fn near(g: &Game<'_>, radius: f32) -> Result<String> {
    let at = g.player()?.position()?;
    let models = g.vehicle_models();
    let mut all: Vec<(f32, String)> = Vec::new();
    let mut add = |kind: &str, e: &Entity<'_>, name: String| -> Result<()> {
        let (pos, speed) = (e.position()?, e.speed().unwrap_or(0.0));
        all.push((pos.distance(at), format!("{kind} {} speed {speed:.1} {name}", place(pos))));
        Ok(())
    };
    for car in g.nearby_vehicles(radius)? {
        let model = car.model()?;
        let _ = add("car", &car.entity(), models.iter().find(|m| m.model == model).map_or_else(String::new, |m| m.label()));
    }
    for ped in g.nearby_peds(radius)? {
        let _ = add("ped", &ped.entity(), format!("{:#018x}", ped.model()?.hash()));
    }
    all.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut said = format!("{} within {radius:.0} m", all.len());
    for (d, line) in all.iter().take(60) {
        let _ = write!(said, "\n{d:.1} m {line}");
    }
    Ok(said)
}

/// What a line hits, the player and his car left out by where it starts.
fn ray(g: &Game<'_>, from: Vec3, to: Vec3) -> Result<String> {
    let me = g.player()?.entity();
    let Some(hit) = g.raycast(from, to, Hits::EVERYTHING, Some(&me))? else { return Ok("nothing".into()) };
    let what = hit.entity.map_or_else(
        || String::from("map"),
        |e| match e.as_vehicle() {
            Some(car) => format!("car {}", car.model().map_or_else(|_| String::new(), |m| name(g, m))),
            None => format!("{:?} {:#018x}", e.kind(), e.model().map_or(0, |m| m.hash())),
        },
    );
    Ok(format!("{:.2} m at {} normal {} {what}", hit.position.distance(from), place(hit.position), place(hit.normal)))
}

fn mine<'g>(g: &'g Game<'_>) -> Result<Vehicle<'g>> {
    let car = g.player()?.vehicle()?.ok_or(Error::Refused("he is in no car"))?.handle()?;
    g.entity_from_handle(car)?.as_vehicle().ok_or(Error::EntityGone)
}

impl Live {
    fn step(&mut self, g: &Game<'_>) {
        self.steps = self.steps.wrapping_add(1);
        self.watch_landing(g);
        self.keep_loaded(g);
        self.commands(g);
        // (Gone in the step of the jump itself, the old camera took the picture back to the game's own: c3hunt3.)
        self.left.retain(|&(cam, from)| {
            let stays = self.steps.wrapping_sub(from) > u32::MAX / 2;
            if !stays {
                cam.destroy();
            }
            stays
        });
        self.write(g);
    }

    fn watch_landing(&mut self, g: &Game<'_>) {
        let Some(mut watch) = self.watch.get() else { return };
        let Ok(me) = g.player() else { return };
        if me.teleport_pending() {
            return;
        }
        let Ok(pos) = me.position() else { return };
        if g.now_ms() >= watch.until || watch.again >= 5 || !matches!(me.vehicle(), Ok(None)) {
            self.watch.set(None);
            return;
        }
        let jumped = pos.distance(watch.last) > JUMP_M;
        if jumped && flat(pos, watch.place.x, watch.place.y) > 40.0 {
            watch.again += 1;
            zrox::log!("live: the game took him {:.0} m from where he was put: put there again ({})", pos.distance(watch.last), watch.again);
            let _ = land(g, &watch.place);
            watch.last = Vec3::new(watch.place.x, watch.place.y, pos.z);
        } else {
            watch.last = pos;
        }
        self.watch.set(Some(watch));
    }

    /// Has the world load around our camera while it is far from the player.
    fn keep_loaded(&mut self, g: &Game<'_>) {
        let Some(at) = self.cam_at else { return };
        // (Held off while he is taken somewhere; he is there.)
        if self.job.is_none() && self.focus_at > g.now_ms() {
            self.focus_at = 0;
        }
        if g.now_ms() < self.focus_at + 3_000 {
            return;
        }
        if g.player().and_then(|me| me.position()).is_ok_and(|p| p.distance(at) > FAR_M) {
            self.focus_at = g.now_ms();
            let _ = g.set_streaming_focus(Some(at), 5_000);
        }
    }

    fn commands(&mut self, g: &Game<'_>) {
        if self.page.asked() != self.seen {
            let mut bytes = vec![0u8; ASK_MOST];
            let (asked, n) = self.page.take(&mut bytes);
            self.seen = asked;
            let text = String::from_utf8_lossy(&bytes[..n]);
            let lines = text.split(['\n', ';']).map(|l| String::from(l.trim())).filter(|l| !l.is_empty()).collect();
            self.job = Some(Job { number: asked, lines, said: String::new(), now: None });
        }
        // As many as are over at once; one that takes time ends the step.
        let Some(mut job) = self.job.take() else { return };
        loop {
            let answer = match job.now.take() {
                Some((mut poll, since)) => match poll(g) {
                    Ok(None) if g.now_ms().saturating_sub(since) < MOST_MS => {
                        job.now = Some((poll, since));
                        self.job = Some(job);
                        return;
                    }
                    Ok(None) => Err(Error::Failed("not over in 60 s")),
                    Ok(Some(said)) => Ok(said),
                    Err(e) => Err(e),
                },
                None => {
                    let Some(line) = job.lines.pop_front() else {
                        self.page.answer(job.number, &job.said);
                        return;
                    };
                    match self.begin(g, &line) {
                        Ok(Begun::Done(said)) => Ok(said),
                        Ok(Begun::Wait(poll)) => {
                            job.now = Some((poll, g.now_ms()));
                            continue;
                        }
                        Err(e) => Err(e),
                    }
                }
            };
            let first = if job.said.is_empty() { "" } else { "\n" };
            match answer {
                Ok(said) => {
                    let _ = write!(job.said, "{first}{said}");
                }
                // What follows one that failed is not done.
                Err(e) => {
                    let _ = write!(job.said, "{first}error: {e}");
                    self.page.answer(job.number, &job.said);
                    return;
                }
            }
        }
    }

    fn begin(&mut self, g: &Game<'_>, line: &str) -> Result<Begun> {
        let words: Vec<&str> = line.split_whitespace().collect();
        let Some((&first, rest)) = words.split_first() else { return Ok(Begun::Done(String::new())) };
        let n = numbers(rest);
        let done = |said: String| Ok(Begun::Done(said));
        let ok = || Ok(Begun::Done(String::from("ok")));
        match first {
            "help" => done(String::from(WORDS_OF_IT)),
            "tp" => {
                let (x, y, z, heading) = match n[..] {
                    [x, y] => (x, y, None, None),
                    [x, y, z] => (x, y, Some(z), None),
                    [x, y, z, h] => (x, y, Some(z), Some(h.to_radians())),
                    _ => return Err(wrong("tp x y [z] [heading]")),
                };
                let to = Place { x, y, z, heading };
                let watch = self.watch.clone();
                // Until he is there the world loads round the place and not round a camera left elsewhere.
                if self.cam_at.is_some() {
                    self.focus_at = g.now_ms() + MOST_MS;
                    let _ = g.set_streaming_focus(None, 0);
                }
                Ok(Begun::Wait(if g.player()?.vehicle()?.is_some() { by_car(g, to, watch)? } else { on_foot(g, to, watch)? }))
            }
            "put" => {
                let (&[x, y, z] | &[x, y, z, _]) = &n[..] else { return Err(wrong("put x y z [heading]")) };
                let (me, to) = (g.player()?, Vec3::new(x, y, z));
                self.watch.set(None);
                let heading = n.get(3).map(|h| h.to_radians());
                match me.vehicle()? {
                    Some(car) => {
                        car.set_position(to)?;
                        let _ = car.set_velocity(Vec3::ZERO);
                        heading.map_or(Ok(()), |h| car.set_heading(h))?;
                    }
                    None => {
                        let _ = me.clear_tasks();
                        me.teleport(to)?;
                        crate::natives::warp_entity(g, &me.entity(), to);
                        heading.map_or(Ok(()), |h| me.set_heading(h))?;
                    }
                }
                ok()
            }
            "heading" => {
                let &[h] = &n[..] else { return Err(wrong("heading h")) };
                let me = g.player()?;
                match me.vehicle()? {
                    Some(car) => car.set_heading(h.to_radians())?,
                    None => me.set_heading(h.to_radians())?,
                }
                ok()
            }
            "car" => {
                let model = match rest {
                    [] => crate::nearest_vehicle_model(g)?,
                    [one] if hash(one).is_some() => Model::from_hash(hash(one).unwrap_or(0)),
                    words => g.find_vehicle_models(&words.join(" ")).first().ok_or(Error::NotFound)?.model,
                };
                Ok(Begun::Wait(new_car(g, model)?))
            }
            "cars" => {
                let found = g.find_vehicle_models(&rest.join(" "));
                let mut said = format!("{} models", found.len());
                for m in found.iter().take(400) {
                    let _ = write!(said, "\n{:#018x} {}", m.model.hash(), m.label());
                }
                done(said)
            }
            "enter" => {
                let car = match rest {
                    ["lit", words @ ..] => lit_car(g, &words.join(" "))?,
                    _ => g.nearest_vehicle(50.0)?,
                };
                let me = g.player()?;
                if rest == ["walk"] {
                    me.enter_vehicle(&car, Seat::Driver, Gait::Run, None)?;
                    return Ok(Begun::Wait(Box::new(|g| Ok(g.player()?.vehicle()?.map(|_| String::from("in"))))));
                }
                me.enter(&car)?;
                let _ = car.set_engine_on(true, true, false);
                done(format!("in {}", name(g, car.model()?)))
            }
            // C3LIGHT: every car near him with what of its lights burns.
            "parts" => {
                let at = g.player()?.position()?;
                let cars = g.nearby_vehicles(n.first().copied().unwrap_or(60.0))?;
                let mut said = format!("{} cars", cars.len());
                for car in cars.iter().take(40) {
                    let (far, free) = (car.position()?.distance(at), car.is_seat_free(Seat::Driver).unwrap_or(false));
                    let lamps = car.parts().map_or(0, |p| p.iter().filter(|p| p.hash == LOW_BEAM || p.hash == HIGH_BEAM).count());
                    let _ = write!(said, "\n{far:.1} m free {} beams {lamps} {} {}", u8::from(free), lights(car), name(g, car.model()?));
                }
                done(said)
            }
            "leave" => {
                g.player()?.leave_vehicle(&mine(g)?)?;
                Ok(Begun::Wait(Box::new(|g| Ok(g.player()?.vehicle()?.is_none().then(|| String::from("out"))))))
            }
            "repair" => mine(g)?.repair().and_then(|()| ok()),
            "flip" => mine(g)?.flip_upright().and_then(|()| ok()),
            "boost" => mine(g)?.boost(*n.first().ok_or(wrong("boost speed"))?).and_then(|()| ok()),
            "engine" => mine(g)?.set_engine_on(on_off(rest)?, true, true).and_then(|()| ok()),
            // C3LIGHT: the title's command `(vehicle, i32 setting, i32, i32)`, as its scripts give it: 0 by the hour, 1 off, 2 on.
            "lights" => {
                let car = mine(g)?;
                let setting = match rest {
                    ["auto"] => 0,
                    _ => 1 + i32::from(on_off(rest)?),
                };
                let mut a = zrox::commands::Args::new();
                a.handle(car.handle()?).i32(setting).i32(0).i32(0);
                // SAFETY: (Handle, i32, i32, i32), as the title's handler of it reads them.
                if unsafe { g.call_by_hash(0x4F5D_183C_846C_FE99, &a, 0) }.is_none() {
                    return Err(wrong("this version of the title has no such command"));
                }
                let since = g.now_ms();
                Ok(Begun::Wait(Box::new(move |g| {
                    if g.now_ms() < since + 300 {
                        return Ok(None);
                    }
                    let car = mine(g)?;
                    let none = car.parts().is_ok_and(|p| p.is_empty());
                    let why = if none { ": it has none, as every car `car` makes; `enter lit` takes one of the title's" } else { "" };
                    Ok(Some(format!("{}{why}", lights(&car))))
                })))
            }
            "delcar" => {
                let car = mine(g)?;
                let handle = car.handle()?;
                g.player()?.leave_vehicle_warp(&car)?;
                Ok(Begun::Wait(Box::new(move |g| {
                    if g.player()?.vehicle()?.is_some() {
                        return Ok(None);
                    }
                    g.entity_from_handle(handle)?.delete()?;
                    Ok(Some(String::from("gone")))
                })))
            }
            "drive" => {
                let (x, y, z, speed, within) = match n[..] {
                    [x, y, speed] => (x, y, None, speed, 8.0),
                    [x, y, z, speed] => (x, y, Some(z), speed, 8.0),
                    [x, y, z, speed, within] => (x, y, Some(z), speed, within),
                    _ => return Err(wrong("drive x y [z] speed [stop within]")),
                };
                let z = z.or_else(|| g.ground_height(Vec3::new(x, y, 1500.0))).unwrap_or(0.0);
                g.player()?.drive_to(&mine(g)?, Vec3::new(x, y, z), speed, DrivingStyle::NORMAL, within)?;
                ok()
            }
            "cruise" => {
                g.player()?.cruise(&mine(g)?, *n.first().ok_or(wrong("cruise speed"))?, DrivingStyle::NORMAL)?;
                ok()
            }
            "walk" | "run" | "sprint" => {
                let (&[x, y] | &[x, y, _]) = &n[..] else { return Err(wrong("walk x y [z]")) };
                let z = n.get(2).copied().or_else(|| g.ground_height(Vec3::new(x, y, 1500.0))).unwrap_or(0.0);
                let gait = match first {
                    "walk" => Gait::Walk,
                    "run" => Gait::Run,
                    _ => Gait::Sprint,
                };
                g.player()?.go_to(Vec3::new(x, y, z), gait)?;
                ok()
            }
            "stop" => {
                g.player()?.clear_tasks()?;
                if let Ok(car) = mine(g) {
                    let _ = car.set_velocity(Vec3::ZERO);
                }
                ok()
            }
            "cam" => self.camera(g, rest),
            "time" => {
                let text = rest.first().ok_or(wrong("time hh:mm"))?;
                let (h, m) = text.split_once(':').unwrap_or((text, "0"));
                let (Ok(h), Ok(m)) = (h.parse(), m.parse()) else { return Err(wrong("time hh:mm")) };
                g.set_clock(h, m)?;
                ok()
            }
            "freeze" => {
                g.freeze_clock(on_off(rest)?);
                ok()
            }
            "weather" => {
                match rest {
                    ["off"] => g.clear_weather(),
                    [name] => g.set_weather(crate::probe::parse_weather(name).ok_or(wrong("no such weather"))?)?,
                    _ => return Err(wrong("weather name|0xhash|off")),
                }
                ok()
            }
            // C3HUNT: the rain itself, and the ground's wetness, apart from the weather.
            "rain" => {
                let rain = match (rest, n.as_slice()) {
                    (&["off"], _) => None,
                    (_, &[drops]) => Some((drops, drops)),
                    (_, &[drops, heavy]) => Some((drops, heavy)),
                    _ => return Err(wrong("rain drops [heavy]|off")),
                };
                g.hold_rain(rain)?;
                ok()
            }
            "wet" => {
                g.set_rain_level(if rest == ["off"] { None } else { Some(*n.first().ok_or(wrong("wet level|off"))?) })?;
                ok()
            }
            "slow" => {
                g.set_slow_motion(if rest == ["off"] { None } else { Some(*n.first().ok_or(wrong("slow scale|off"))?) })?;
                ok()
            }
            "traffic" => {
                let density = if rest == ["off"] { None } else { Some(*n.first().ok_or(wrong("traffic density|off"))?) };
                g.set_traffic_density(density)?;
                g.set_parked_vehicle_density(density)?;
                ok()
            }
            "clear" => {
                let (cars, people) = g.clear_area(n.first().copied().unwrap_or(100.0))?;
                done(format!("{cars} cars, {people} people"))
            }
            "god" => g.player()?.set_invincible(on_off(rest)?).and_then(|()| ok()),
            "never" => g.player()?.never_wanted(on_off(rest)?).and_then(|()| ok()),
            "wanted" => {
                let level = *n.first().ok_or(wrong("wanted n"))? as u32;
                let me = g.player()?;
                if level == 0 { me.clear_wanted_level()? } else { me.set_wanted_level(level)? }
                ok()
            }
            "heal" => g.player()?.heal().and_then(|()| ok()),
            "weapon" => {
                let (ammo, name) = match rest.split_last() {
                    Some((last, name)) if !name.is_empty() && last.parse::<u32>().is_ok() => (last.parse().unwrap_or(0), name.join(" ")),
                    _ => (500, rest.join(" ")),
                };
                let (all, name) = (g.weapons(), name.to_lowercase());
                if name.is_empty() {
                    return done(all.iter().map(|w| w.label()).collect::<Vec<_>>().join("\n"));
                }
                let found = all.iter().find(|w| w.label().to_lowercase().contains(&name)).ok_or(Error::NotFound)?;
                g.player()?.give_weapon(found.weapon, ammo)?;
                done(found.label())
            }
            "near" => done(near(g, n.first().copied().unwrap_or(50.0))?),
            "ray" => {
                let &[a, b, c, d, e, f] = &n[..] else { return Err(wrong("ray x y z x y z")) };
                done(ray(g, Vec3::new(a, b, c), Vec3::new(d, e, f))?)
            }
            "ground" => {
                let (&[x, y] | &[x, y, _]) = &n[..] else { return Err(wrong("ground x y [z]")) };
                let loaded = loaded_ground(g, x, y, n.get(2).copied());
                let known = g.ground_height(Vec3::new(x, y, n.get(2).copied().unwrap_or(1500.0)));
                done(format!("{} {}", if loaded.is_some() { "loaded" } else { "map" }, loaded.or(known).map_or_else(|| String::from("unknown"), |z| format!("{z:.2}"))))
            }
            "me" => {
                let me = g.player()?;
                let car = me.vehicle()?.map(|car| car.model()).transpose()?.map_or_else(|| String::from("on foot"), |m| format!("in {}", name(g, m)));
                let money = me.money().map_or_else(|e| format!("money: {e}"), |m| format!("cash {} bank {}", m.cash, m.bank));
                done(format!("{:#018x} at {} {car}, {money}", me.model()?.hash(), place(me.position()?)))
            }
            "skip" => done(String::from(if g.skip_cutscene()? { "skipped" } else { "nothing to skip" })),
            "focus" => {
                let &[x, y, z] = &n[..] else { return Err(wrong("focus x y z")) };
                g.set_streaming_focus(Some(Vec3::new(x, y, z)), 5_000)?;
                ok()
            }
            "native" => {
                let id = rest.first().and_then(|w| hash(w)).ok_or(wrong("native 0xhash [values]"))?;
                let mut args = zrox::commands::Args::new();
                for word in &rest[1..] {
                    match *word {
                        "me" => args.handle(g.player()?.entity().handle()?),
                        "car" => args.handle(mine(g)?.handle()?),
                        w if w.contains(',') => match numbers(&w.split(',').collect::<Vec<_>>())[..] {
                            [x, y, z] => args.vec3(Vec3::new(x, y, z)),
                            _ => return Err(wrong("a place is x,y,z in one word")),
                        },
                        w if w.contains('.') => args.f32(w.parse().map_err(|_| wrong("a value is 0xhash, 12, 1.5, x,y,z, me or car"))?),
                        w => match hash(w) {
                            Some(v) => args.u64(v),
                            None => args.i32(w.parse().map_err(|_| wrong("a value is 0xhash, 12, 1.5, x,y,z, me or car"))?),
                        },
                    };
                }
                // SAFETY: the title's own command, found by its hash; that the values are what it takes is up to who asks
                // (docs/topics/live.md "Commands").
                let said = unsafe { g.call_by_hash(id, &args, 2) }.ok_or(Error::NotFound)?;
                done(format!("{:#x} {:#x} | {} | {}", said.0[0], said.0[1], said.i32(), said.f32()))
            }
            "wait" => {
                let until = g.now_ms() + *n.first().ok_or(wrong("wait ms"))? as u64;
                Ok(Begun::Wait(Box::new(move |g| Ok((g.now_ms() >= until).then(|| String::from("ok"))))))
            }
            _ if crate::testhook::parse(line).is_some() => {
                crate::testhook::run(g, &self.trainer, line);
                done(String::from("given to the menu (its answer is in the log)"))
            }
            _ => Err(wrong("no such command: help lists them")),
        }
    }

    fn camera(&mut self, g: &Game<'_>, words: &[&str]) -> Result<Begun> {
        const FOV: f32 = 60.0;
        let ok = || Ok(Begun::Done(String::from("ok")));
        let turned = |yaw: f32, pitch: f32| Rotation { pitch: pitch.clamp(-89.0, 89.0).to_radians(), roll: 0.0, yaw: crate::benchcam::wrap(yaw.to_radians()) };
        let (view, ms) = match words {
            ["off"] => {
                g.stop_rendering_cameras(0)?;
                if let Some(cam) = self.cam.take() {
                    cam.destroy();
                }
                if self.cam_at.take().is_some() {
                    let _ = g.set_streaming_focus(None, 0);
                }
                return ok();
            }
            ["on", rest @ ..] => {
                let n = numbers(rest);
                let (&[x, y, z] | &[x, y, z, _]) = &n[..] else { return Err(wrong("cam on dx dy dz [fov]")) };
                let me = g.player()?;
                let on = me.vehicle()?.map_or_else(|| me.entity(), |car| car.entity());
                let fov = n.get(3).copied().unwrap_or(FOV);
                let cam = self.own(g, CameraView { position: on.position()? + Vec3::new(x, y, z), rotation: turned(0.0, 0.0), fov })?;
                cam.set_fov(fov)?;
                cam.attach_to(&on, Vec3::new(x, y, z))?;
                cam.point_at(&on, Vec3::ZERO)?;
                self.cam_at = None;
                g.render_cameras(&cam, 0)?;
                return ok();
            }
            ["look", rest @ ..] => {
                let n = numbers(rest);
                let [x, y, z, tx, ty, tz, ref more @ ..] = n[..] else { return Err(wrong("cam look x y z tx ty tz [fov] [ms]")) };
                let (from, to) = (Vec3::new(x, y, z), Vec3::new(tx, ty, tz));
                (CameraView { position: from, rotation: zrox::look_rotation(from, to), fov: more.first().copied().unwrap_or(FOV) }, more.get(1).copied())
            }
            rest => {
                let n = numbers(rest);
                let [x, y, z, yaw, pitch, ref more @ ..] = n[..] else { return Err(wrong("cam x y z yaw pitch [fov] [ms]")) };
                (CameraView { position: Vec3::new(x, y, z), rotation: turned(yaw, pitch), fov: more.first().copied().unwrap_or(FOV) }, more.get(1).copied())
            }
        };
        // C3HUNT: a glide of no time is none (`g.cam(..., ms=0)` says so): it jumped, and as a glide it had no cut.
        let ms = ms.filter(|ms| *ms >= 1.0);
        // C3HUNT: a far jump is a cut. The title marks one only where another camera leads (`larp-hle` `camcuts.rs`); one camera
        // put elsewhere keeps the last view's memory of light, which stood as dark tiles on a wall for some 7 s. So another one.
        let left = self.cam.filter(|cam| cam.exists() && ms.is_none() && cam.view().is_ok_and(|was| jumps(&was, &view)));
        if left.is_some() {
            self.cam = None;
        }
        let new = self.cam.is_none_or(|cam| !cam.exists());
        let cam = self.own(g, view)?;
        // (Free of what it may have been riding on.)
        let _ = cam.detach();
        let _ = cam.stop_pointing();
        g.move_camera(&cam, view, if new { 0 } else { ms.unwrap_or(0.0) as u32 }, Ease::Linear)?;
        if !g.cameras_rendering() || !cam.is_rendering() && ms.is_none() {
            g.render_cameras(&cam, 0)?;
        }
        if let Some(left) = left {
            self.left.push((left, self.steps.wrapping_add(8)));
        }
        if self.cam_at.replace(view.position).is_none_or(|before| before.distance(view.position) > 100.0) {
            self.focus_at = 0;
        }
        ok()
    }

    /// Our camera, made at `view` if there is none.
    fn own(&mut self, g: &Game<'_>, view: CameraView) -> Result<Camera> {
        if let Some(cam) = self.cam.filter(|cam| cam.exists()) {
            return Ok(cam);
        }
        let cam = g.create_camera(view.position, view.rotation, view.fov)?;
        self.cam = Some(cam);
        Ok(cam)
    }

    fn write(&mut self, g: &Game<'_>) {
        if self.steps % 15 == 1 {
            self.crowd = [g.peds().len() as u32, g.vehicles().len() as u32, u32::from(crate::chaos::mission_flag(g) == Some(true))];
        }
        let rain = g.rain_state();
        self.lightning = struck(self.lightning, rain.lightning);
        let mut w = [0u32; WORDS];
        let mut set = |f: Field, v: u32| w[f as usize] = v;
        set(Field::Step, self.steps);
        set(Field::Ms, g.now_ms().saturating_sub(self.began) as u32);
        let bits = |v: f32| v.to_bits();
        if let Ok(me) = g.player() {
            let car = me.vehicle().ok().flatten();
            let of: Entity<'_> = car.as_ref().map_or_else(|| me.entity(), |c| c.entity());
            let (pos, v) = (of.position().unwrap_or(Vec3::ZERO), of.velocity().unwrap_or(Vec3::ZERO));
            for (f, value) in [(Field::X, pos.x), (Field::Y, pos.y), (Field::Z, pos.z), (Field::Vx, v.x), (Field::Vy, v.y), (Field::Vz, v.z), (Field::Speed, v.length())] {
                set(f, bits(value));
            }
            set(Field::Heading, bits(of.heading().unwrap_or(0.0).to_degrees()));
            set(Field::Health, bits(me.health().map_or(0.0, |h| h as f32)));
            set(Field::Alive, me.is_alive().into());
            if let Some(car) = &car {
                set(Field::InCar, 1);
                set(Field::Car, car.model().map_or(0, |m| m.hash() as u32));
                set(Field::CarHealth, bits(car.health().map_or(0.0, |(h, _)| h)));
                set(Field::CarUp, bits(car.basis().map_or(1.0, |b| b[2].z)));
            }
            set(Field::Wanted, me.wanted_level().unwrap_or(0));
            set(Field::Interior, me.interior().unwrap_or(0) as u32);
            set(Field::Teleporting, me.teleport_pending().into());
        }
        let cam = g.rendered_camera();
        for (f, value) in [
            (Field::CamX, cam.position.x),
            (Field::CamY, cam.position.y),
            (Field::CamZ, cam.position.z),
            (Field::CamYaw, cam.rotation.yaw.to_degrees()),
            (Field::CamPitch, cam.rotation.pitch.to_degrees()),
            (Field::CamRoll, cam.rotation.roll.to_degrees()),
            (Field::CamFov, cam.fov),
            (Field::Slow, g.slow_motion().unwrap_or(1.0)),
        ] {
            set(f, bits(value));
        }
        set(Field::OwnCam, g.cameras_rendering().into());
        let (h, m, s) = g.clock_time();
        set(Field::Clock, h * 3600 + m * 60 + s);
        set(Field::Frozen, g.is_clock_frozen().into());
        let weather = g.weather_state();
        set(Field::WeatherFrom, weather.from);
        set(Field::WeatherTo, weather.to);
        set(Field::WeatherBlend, bits(weather.blend));
        set(Field::Cutscene, g.cutscene_active().into());
        set(Field::Menu, g.menu_is_open().into());
        set(Field::Peds, self.crowd[0]);
        set(Field::Cars, self.crowd[1]);
        set(Field::Mission, self.crowd[2]);
        for (f, value) in [(Field::Rain, rain.drops), (Field::RainHeavy, rain.heavy), (Field::Wet, rain.wet), (Field::Soaked, rain.soaked)] {
            set(f, bits(value));
        }
        set(Field::Lightning, self.lightning.0);
        set(Field::Strikes, self.lightning.1);
        self.page.write_state(&w);
    }
}

#[cfg(test)]
mod tests {
    use alloc::vec::Vec;

    use super::struck;

    /// C3HUNT: one strike seen in several steps counts once, one of another kind right after it is another.
    #[test]
    fn a_strike_counts_once() {
        let seen = [0, 0, 2, 2, 2, 0, 1, 3, 3, 0].into_iter().scan((0, 0), |s, now| {
            *s = struck(*s, now);
            Some(s.1)
        });
        assert_eq!(seen.collect::<Vec<_>>(), [0, 0, 1, 1, 1, 1, 2, 3, 3, 3]);
    }
}
