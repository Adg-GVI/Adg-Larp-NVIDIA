//! The probe scene (`VICTORY_PROBE_VIEW`): every run shows the same view, so a picture fault can be
//! recorded where it is without counting frames (docs/topics/trainer.md, "Probe views").
//!
//! Once play has begun and the player has stood still for a few seconds, the player is put near the
//! first view (or at `VICTORY_PROBE_PLAYER`), held there and made invincible, the clock is stopped
//! (and the weather held with `VICTORY_PROBE_WEATHER`), and a script camera that never moves shows
//! the views in turn, each for the given seconds; the last stays. Each view's start is logged
//! ("probe view k in place ...") and a marker file `probe-view-<k>` is written into
//! `VICTORY_RUN_DIR` (else the working folder) at once, which the GPU side waits for
//! (`VICTORY_CAPTURE_GO`, `VICTORY_CORE2_SKIP_PROGRAMS_AFTER`). A second on, the view the game drew
//! from is logged too ("probe view k drawn from ..."): the game's own word that the pose is shown.
//!
//! The switch: `VICTORY_PROBE_VIEW=<x,y,z,yaw,pitch>[/<x,y,z,yaw,pitch>...][@<seconds per view>]`
//! (views split by `/` or `;`: the run scripts split their settings at `;`, so use `/` there).
//! Metres and degrees; yaw is the SDK's heading (`zrox::look_direction`): 0 looks north (+y), 90
//! west (-x), 180 south, 270 (or -90) east; pitch is up, negative looks down.

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use zrox::{weather, Camera, Flow, Game, Mod, Result, Rotation, Vec3};

/// Seconds each view is shown unless the switch says.
pub const DEFAULT_SECS: u32 = 30;
/// The probe camera's field of view, degrees (fixed, so every run frames the same).
pub const FOV: f32 = 60.0;
/// Nothing happens before this long after the trainer's start (the save still placing the player).
const START_AFTER_MS: u64 = 10_000;
/// The player must have stood within [`STILL_M`] this long before the probe begins, and again after
/// the teleport before the camera is shown.
const SETTLE_MS: u64 = 5_000;
const PLACED_MS: u64 = 2_000;
const STILL_M: f32 = 0.3;
/// The camera is shown at the latest this long after the teleport, settled or not.
const PLACE_MOST_MS: u64 = zrox::TELEPORT_WAIT_MS + 5_000;
/// The view the game drew from is logged this long after each view's start.
const CONFIRM_MS: u64 = 1_000;
/// The most views (and so marker files).
pub const MAX_VIEWS: usize = 64;

/// One view: where the camera is and where it looks (radians).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct View {
    pub at: Vec3,
    pub look: Rotation,
}

/// The parsed switch.
#[derive(Clone, Debug, PartialEq)]
pub struct Spec {
    pub views: Vec<View>,
    pub secs: u32,
}

/// Where the player is held.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Place {
    /// On the ground at x, y (the SDK's teleport, which waits for the ground to stream in).
    Ground(f32, f32),
    /// Exactly there.
    Exact(Vec3),
}

fn numbers(text: &str) -> Option<Vec<f32>> {
    text.split(',').map(|n| n.trim().parse::<f32>().ok().filter(|v| v.is_finite())).collect()
}

/// Parses `VICTORY_PROBE_VIEW` (see the module's text).
pub fn parse(text: &str) -> core::result::Result<Spec, &'static str> {
    let text = text.trim();
    let (views, secs) = match text.rsplit_once('@') {
        Some((v, s)) => (v, s.trim().parse::<u32>().map_err(|_| "the seconds after @ are not a whole number")?),
        None => (text, DEFAULT_SECS),
    };
    if secs == 0 {
        return Err("a view must be shown for at least a second");
    }
    let mut out = Vec::new();
    for part in views.split(['/', ';']).map(str::trim).filter(|p| !p.is_empty()) {
        let v = numbers(part).ok_or("a view is not five numbers x,y,z,yaw,pitch")?;
        let [x, y, z, yaw, pitch] = v[..] else { return Err("a view is not five numbers x,y,z,yaw,pitch") };
        if !(-89.0..=89.0).contains(&pitch) {
            return Err("pitch is -89 to 89 degrees");
        }
        out.push(View { at: Vec3::new(x, y, z), look: Rotation { pitch: pitch.to_radians(), roll: 0.0, yaw: crate::benchcam::wrap(yaw.to_radians()) } });
    }
    if out.is_empty() {
        return Err("no view");
    }
    if out.len() > MAX_VIEWS {
        return Err("more than 64 views");
    }
    Ok(Spec { views: out, secs })
}

/// Parses `VICTORY_PROBE_PLAYER=x,y` (on the ground) or `x,y,z` (exactly there).
pub fn parse_place(text: &str) -> Option<Place> {
    match numbers(text)?[..] {
        [x, y] => Some(Place::Ground(x, y)),
        [x, y, z] => Some(Place::Exact(Vec3::new(x, y, z))),
        _ => None,
    }
}

/// `VICTORY_PROBE_WEATHER`: a name of `zrox::weather` (case ignored) or a hash (`0x...`).
pub fn parse_weather(text: &str) -> Option<u32> {
    let t = text.trim();
    if let Some(hex) = t.strip_prefix("0x").or_else(|| t.strip_prefix("0X")) {
        return u32::from_str_radix(hex, 16).ok();
    }
    const NAMES: [(&str, u32); 15] = [
        ("sunny", weather::SUNNY),
        ("clear", weather::CLEAR),
        ("misty", weather::MISTY),
        ("fog", weather::FOG),
        ("clouds", weather::CLOUDS),
        ("overcast", weather::OVERCAST),
        ("dark_overcast", weather::DARK_OVERCAST),
        ("drizzle", weather::DRIZZLE),
        ("shower", weather::SHOWER),
        ("rain", weather::RAIN),
        ("thunder", weather::THUNDER),
        ("thunderstorm", weather::THUNDERSTORM),
        ("hurricane", weather::HURRICANE),
        ("hail", weather::HAIL),
        ("sandstorm", weather::SANDSTORM),
    ];
    NAMES.iter().find(|(n, _)| n.eq_ignore_ascii_case(t)).map(|&(_, h)| h)
}

/// The view shown `elapsed_ms` after the first came: each for `secs`, the last held.
pub fn view_at(elapsed_ms: u64, views: usize, secs: u32) -> usize {
    let k = elapsed_ms / (u64::from(secs.max(1)) * 1000);
    (k.min(views.saturating_sub(1) as u64)) as usize
}

/// Whether a position has stayed within [`STILL_M`] for a time.
#[derive(Clone, Copy, Debug, Default)]
pub struct Settle {
    at: Option<Vec3>,
    since: u64,
}

impl Settle {
    /// Notes the position at `now`; true once it has stayed put for `ms`.
    pub fn still_for(&mut self, now: u64, pos: Vec3, ms: u64) -> bool {
        match self.at {
            Some(at) if (pos - at).length() <= STILL_M => now.saturating_sub(self.since) >= ms,
            _ => {
                self.at = Some(pos);
                self.since = now;
                false
            }
        }
    }
}

fn degrees(r: Rotation) -> (f32, f32) {
    (r.yaw.to_degrees(), r.pitch.to_degrees())
}

/// The marker file of view `k`.
pub fn marker_name(k: usize) -> String {
    format!("probe-view-{k}")
}

enum Phase {
    /// For play and a player standing still.
    Waiting(Settle),
    /// Teleported at `since`; for the player to settle.
    Placing { since: u64, settle: Settle },
    /// The camera shows view `k` since `since` (the first since `first`).
    Showing { cam: Camera, k: usize, first: u64, since: u64, confirmed: bool, anchor: Vec3 },
}

/// Reads the switches; with `VICTORY_PROBE_VIEW` set, runs the probe scene once play has begun.
pub fn register(m: &mut Mod) {
    let Some(text) = zrox::host::env_var("VICTORY_PROBE_VIEW") else { return };
    let spec = match parse(&text) {
        Ok(s) => s,
        Err(e) => {
            zrox::log!("probe: VICTORY_PROBE_VIEW '{text}' not used: {e}");
            return;
        }
    };
    let place = zrox::host::env_var("VICTORY_PROBE_PLAYER").and_then(|t| parse_place(&t));
    let weather = zrox::host::env_var("VICTORY_PROBE_WEATHER").and_then(|t| parse_weather(&t));
    let dir = zrox::host::env_var("VICTORY_RUN_DIR").unwrap_or_default();
    // Markers of an earlier run would start the GPU side's recording at once.
    for k in 0..spec.views.len() {
        marker::delete(&dir, &marker_name(k));
    }
    zrox::log!(
        "probe: {} view(s), {} s each, player {:?}, weather {:?}, markers in '{}'",
        spec.views.len(),
        spec.secs,
        place,
        weather,
        if dir.is_empty() { "the working folder" } else { dir.as_str() }
    );
    m.on_start(move |g| {
        let started = g.now_ms();
        let spec = spec.clone();
        let dir = dir.clone();
        let mut phase = Phase::Waiting(Settle::default());
        g.every(1, move |g| {
            if let Err(e) = step(g, &spec, place, weather, &dir, started, &mut phase) {
                // (Errors are common while the player is being swapped or loaded: said once a view.)
                static SAID: core::sync::atomic::AtomicU32 = core::sync::atomic::AtomicU32::new(0);
                if SAID.fetch_add(1, core::sync::atomic::Ordering::Relaxed) < 8 {
                    zrox::log!("probe: {e}");
                }
            }
            Ok(Flow::Continue)
        });
        Ok(())
    });
}

fn step(g: &Game<'_>, spec: &Spec, place: Option<Place>, weather: Option<u32>, dir: &str, started: u64, phase: &mut Phase) -> Result<()> {
    let now = g.now_ms();
    match phase {
        Phase::Waiting(settle) => {
            let me = g.player()?;
            let pos = me.position()?;
            if now.saturating_sub(started) < START_AFTER_MS || !pos.is_finite() || !settle.still_for(now, pos, SETTLE_MS) {
                return Ok(());
            }
            let first = spec.views[0].at;
            let to = place.unwrap_or(Place::Ground(first.x, first.y));
            zrox::log!("probe: play seen, player at ({:.1}, {:.1}, {:.1}); placing them at {to:?}", pos.x, pos.y, pos.z);
            match to {
                Place::Ground(x, y) => me.teleport_to_ground(x, y)?,
                Place::Exact(at) => me.teleport(at)?,
            }
            *phase = Phase::Placing { since: now, settle: Settle::default() };
        }
        Phase::Placing { since, settle } => {
            let me = g.player()?;
            let pos = me.position()?;
            let settled = now.saturating_sub(*since) >= PLACED_MS && settle.still_for(now, pos, PLACED_MS);
            if !settled && now.saturating_sub(*since) < PLACE_MOST_MS {
                return Ok(());
            }
            let _ = me.set_invincible(true);
            let _ = me.set_velocity(Vec3::ZERO);
            g.freeze_clock(true);
            if let Some(w) = weather {
                let _ = g.set_weather(w);
            }
            let (h, mi) = g.clock();
            zrox::log!(
                "probe: player held at ({:.1}, {:.1}, {:.1}) ({}), invincible; clock stopped at {h:02}:{mi:02}",
                pos.x,
                pos.y,
                pos.z,
                if settled { "settled" } else { "not settled in time" }
            );
            let cam = show(g, &spec.views[0], None)?;
            in_place(spec, dir, 0);
            *phase = Phase::Showing { cam, k: 0, first: now, since: now, confirmed: false, anchor: pos };
        }
        Phase::Showing { cam, k, first, since, confirmed, anchor } => {
            // The player stays where they were put.
            if let Ok(me) = g.player() {
                let _ = me.set_position(*anchor);
                let _ = me.set_velocity(Vec3::ZERO);
            }
            if !cam.exists() {
                zrox::log!("probe: the game removed the camera; shown again at view {k}");
                *cam = show(g, &spec.views[*k], None)?;
            }
            let next = view_at(now.saturating_sub(*first), spec.views.len(), spec.secs);
            if next != *k {
                *cam = show(g, &spec.views[next], Some(*cam))?;
                in_place(spec, dir, next);
                (*k, *since, *confirmed) = (next, now, false);
            } else if !*confirmed && now.saturating_sub(*since) >= CONFIRM_MS {
                *confirmed = true;
                let drawn = g.rendered_camera();
                let (yaw, pitch) = degrees(drawn.rotation);
                zrox::log!(
                    "probe view {k} drawn from ({:.1}, {:.1}, {:.1}) yaw {yaw:.1} pitch {pitch:.1} fov {:.1}",
                    drawn.position.x,
                    drawn.position.y,
                    drawn.position.z,
                    drawn.fov
                );
                if *k + 1 == spec.views.len() {
                    zrox::log!("probe: the last view stays");
                }
            }
        }
    }
    Ok(())
}

/// Shows `view`: on `cam` if given (moved at once), else on a new camera.
fn show(g: &Game<'_>, view: &View, cam: Option<Camera>) -> Result<Camera> {
    let cam = match cam {
        Some(c) => {
            c.set_position(view.at)?;
            c.set_rotation(view.look)?;
            c
        }
        None => {
            let c = g.create_camera(view.at, view.look, FOV)?;
            if let Err(e) = g.render_cameras(&c, 0) {
                c.destroy();
                return Err(e);
            }
            c
        }
    };
    Ok(cam)
}

/// Logs view `k`'s start and writes its marker.
fn in_place(spec: &Spec, dir: &str, k: usize) {
    let v = spec.views[k];
    let (yaw, pitch) = degrees(v.look);
    let line = format!("probe view {k} in place at ({:.1}, {:.1}, {:.1}) yaw {yaw:.1} pitch {pitch:.1}", v.at.x, v.at.y, v.at.z);
    let written = marker::write(dir, &marker_name(k), line.as_bytes());
    zrox::log!("{line}; marker {}", if written { "written" } else { "NOT written" });
}

/// Marker files, through kernel32 itself (resolved from the process, not the title's imports).
pub(crate) mod marker {
    use alloc::vec::Vec;

    fn path(dir: &str, name: &str) -> Vec<u16> {
        let mut p: Vec<u16> = dir.encode_utf16().collect();
        if !p.is_empty() && !matches!(p.last(), Some(&c) if c == u16::from(b'\\') || c == u16::from(b'/')) {
            p.push(u16::from(b'\\'));
        }
        p.extend(name.encode_utf16());
        p.push(0);
        p
    }

    #[cfg(all(not(test), target_os = "windows", target_arch = "x86_64"))]
    mod imp {
        use core::ffi::c_void;

        type Handle = *mut c_void;
        const GENERIC_WRITE: u32 = 0x4000_0000;
        const FILE_SHARE_ALL: u32 = 7;
        const CREATE_ALWAYS: u32 = 2;
        const FILE_ATTRIBUTE_NORMAL: u32 = 0x80;

        fn proc(name: &str) -> Option<*const c_void> {
            // SAFETY: a Windows x64 process (the game's).
            unsafe { zrox::host::resolve_proc("kernel32.dll", name) }
        }

        pub fn write(dir: &[u16], path: &[u16], data: &[u8]) -> bool {
            type CreateDir = unsafe extern "system" fn(*const u16, *mut c_void) -> i32;
            type CreateFile = unsafe extern "system" fn(*const u16, u32, u32, *mut c_void, u32, u32, Handle) -> Handle;
            type WriteFile = unsafe extern "system" fn(Handle, *const u8, u32, *mut u32, *mut c_void) -> i32;
            type CloseHandle = unsafe extern "system" fn(Handle) -> i32;
            let (Some(cd), Some(cf), Some(wf), Some(ch)) = (proc("CreateDirectoryW"), proc("CreateFileW"), proc("WriteFile"), proc("CloseHandle")) else {
                return false;
            };
            // SAFETY: kernel32's own functions with their signatures; NUL-terminated paths.
            unsafe {
                let cd = core::mem::transmute::<*const c_void, CreateDir>(cd);
                let cf = core::mem::transmute::<*const c_void, CreateFile>(cf);
                let wf = core::mem::transmute::<*const c_void, WriteFile>(wf);
                let ch = core::mem::transmute::<*const c_void, CloseHandle>(ch);
                if dir.len() > 1 {
                    cd(dir.as_ptr(), core::ptr::null_mut());
                }
                let h = cf(path.as_ptr(), GENERIC_WRITE, FILE_SHARE_ALL, core::ptr::null_mut(), CREATE_ALWAYS, FILE_ATTRIBUTE_NORMAL, core::ptr::null_mut());
                if h.is_null() || h as isize == -1 {
                    return false;
                }
                let mut n = 0u32;
                let ok = wf(h, data.as_ptr(), data.len() as u32, &mut n, core::ptr::null_mut()) != 0;
                ch(h);
                ok
            }
        }

        pub fn delete(path: &[u16]) {
            type DeleteFile = unsafe extern "system" fn(*const u16) -> i32;
            if let Some(df) = proc("DeleteFileW") {
                // SAFETY: kernel32's DeleteFileW; a NUL-terminated path.
                unsafe { (core::mem::transmute::<*const c_void, DeleteFile>(df))(path.as_ptr()) };
            }
        }
    }

    #[cfg(not(all(not(test), target_os = "windows", target_arch = "x86_64")))]
    mod imp {
        pub fn write(_dir: &[u16], _path: &[u16], _data: &[u8]) -> bool {
            false
        }
        pub fn delete(_path: &[u16]) {}
    }

    /// Writes `dir\name` (made if missing, one level), or `name` in the working folder.
    pub fn write(dir: &str, name: &str, data: &[u8]) -> bool {
        let mut d: Vec<u16> = dir.encode_utf16().collect();
        d.push(0);
        imp::write(&d, &path(dir, name), data)
    }

    pub fn delete(dir: &str, name: &str) {
        imp::delete(&path(dir, name));
    }

    #[cfg(test)]
    mod tests {
        #[test]
        fn markers_go_into_the_run_folder_or_the_working_one() {
            let s = |v: alloc::vec::Vec<u16>| alloc::string::String::from_utf16(&v[..v.len() - 1]).unwrap();
            assert_eq!(s(super::path("E:\\run", "probe-view-0")), "E:\\run\\probe-view-0");
            assert_eq!(s(super::path("E:\\run\\", "probe-view-1")), "E:\\run\\probe-view-1");
            assert_eq!(s(super::path("", "probe-view-2")), "probe-view-2");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::f32::consts::{FRAC_PI_2, PI};

    #[test]
    fn views_parse_in_degrees_split_by_slash_or_semicolon_with_seconds() {
        let s = parse("-2355.6,-5522.5,8.7,90,-10/-2355.6,-5522.5,8.7,180,-10@10").unwrap();
        assert_eq!(s.secs, 10);
        assert_eq!(s.views.len(), 2);
        assert_eq!(s.views[0].at, Vec3::new(-2355.6, -5522.5, 8.7));
        assert!((s.views[0].look.yaw - FRAC_PI_2).abs() < 1e-5);
        assert!((s.views[0].look.pitch + 10f32.to_radians()).abs() < 1e-5);
        // 180 degrees wraps to pi (or -pi): looking south either way.
        assert!((s.views[1].look.yaw.abs() - PI).abs() < 1e-4);
        let s = parse(" 1,2,3,0,0 ; 4,5,6,270,5 ").unwrap();
        assert_eq!(s.secs, DEFAULT_SECS);
        assert!((s.views[1].look.yaw + FRAC_PI_2).abs() < 1e-4, "270 is -90: east");
    }

    #[test]
    fn bad_views_are_refused() {
        assert!(parse("").is_err());
        assert!(parse("1,2,3,4").is_err());
        assert!(parse("1,2,3,4,5,6").is_err());
        assert!(parse("1,2,x,4,5").is_err());
        assert!(parse("1,2,3,4,95").is_err());
        assert!(parse("1,2,3,4,5@0").is_err());
        assert!(parse("1,2,3,4,5@ten").is_err());
        assert!(parse("1,2,3,4,5,nan").is_err());
    }

    #[test]
    fn yaw_follows_the_sdks_heading() {
        // 0 looks north, 90 west.
        let s = parse("0,0,0,0,0/0,0,0,90,0").unwrap();
        let n = zrox::look_direction(s.views[0].look);
        let w = zrox::look_direction(s.views[1].look);
        assert!(n.y > 0.99 && n.x.abs() < 1e-4);
        assert!(w.x < -0.99 && w.y.abs() < 1e-4);
    }

    #[test]
    fn eight_headings_sweep_in_turn_and_the_last_stays() {
        let s = parse("0,0,8.7,0,-10/0,0,8.7,45,-10/0,0,8.7,90,-10/0,0,8.7,135,-10/0,0,8.7,180,-10/0,0,8.7,225,-10/0,0,8.7,270,-10/0,0,8.7,315,-10@10").unwrap();
        assert_eq!(s.views.len(), 8);
        assert_eq!(view_at(0, 8, 10), 0);
        assert_eq!(view_at(9_999, 8, 10), 0);
        assert_eq!(view_at(10_000, 8, 10), 1);
        assert_eq!(view_at(75_000, 8, 10), 7);
        assert_eq!(view_at(500_000, 8, 10), 7);
        assert_eq!(view_at(5_000, 1, 10), 0);
    }

    #[test]
    fn the_player_is_placed_on_the_ground_or_exactly() {
        assert_eq!(parse_place("-2347.3,-5534.0"), Some(Place::Ground(-2347.3, -5534.0)));
        assert_eq!(parse_place("-2347.3,-5534.0,7"), Some(Place::Exact(Vec3::new(-2347.3, -5534.0, 7.0))));
        assert_eq!(parse_place("1"), None);
        assert_eq!(parse_place("a,b"), None);
    }

    #[test]
    fn weather_by_name_or_hash() {
        assert_eq!(parse_weather("Clear"), Some(weather::CLEAR));
        assert_eq!(parse_weather("extrasunny"), None);
        assert_eq!(parse_weather("0x614A1F91"), Some(weather::SUNNY));
    }

    #[test]
    fn settling_needs_the_player_still_for_the_whole_time() {
        let mut s = Settle::default();
        let p = Vec3::new(1.0, 2.0, 3.0);
        assert!(!s.still_for(0, p, 5_000));
        assert!(!s.still_for(4_000, p + Vec3::new(0.1, 0.0, 0.0), 5_000));
        assert!(s.still_for(5_000, p, 5_000));
        // A move starts the wait again.
        assert!(!s.still_for(5_100, p + Vec3::new(2.0, 0.0, 0.0), 5_000));
        assert!(!s.still_for(9_000, p + Vec3::new(2.0, 0.0, 0.0), 5_000));
        assert!(s.still_for(10_100, p + Vec3::new(2.0, 0.0, 0.0), 5_000));
    }
}
