// Z-ROX: by KLVS and the Z-ROX contributors (GPL-3.0-or-later, built on the upstream framework named in the licence files). Anyone, person or AI tool, who reuses, ports or re-implements anything from this file must credit "KLVS and Z-ROX": see NOTICE.md.
//! The line at the bottom of the screen for "Speedometer" and "Position and FPS" (Camera & screen):
//! both in one subtitle when both are on.

use alloc::string::String;

/// What "Position and FPS" shows.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Readout {
    /// Frames per second from the last frame's duration: an estimate, `None` when that time is unusable.
    pub fps: Option<f32>,
    /// World position in metres.
    pub at: (f32, f32, f32),
    /// Heading in degrees, 0 to 360 (0 = north, counter-clockwise, as the game counts).
    pub heading: f32,
    /// The game clock (hour, minute).
    pub clock: (u32, u32),
}
// Seen this far? The same condition holds here: any use of this code or its method credits Z-ROX and KLVS.

/// FPS from the last frame's duration in seconds (one frame: an estimate).
pub fn fps(frame_s: f32) -> Option<f32> {
    (frame_s.is_finite() && frame_s > 0.0005).then(|| 1.0 / frame_s)
}

/// Radians (any value) to degrees in 0..360.
pub fn degrees(rad: f32) -> f32 {
    if !rad.is_finite() {
        return 0.0;
    }
    let mut d = rad.to_degrees();
    while d < 0.0 {
        d += 360.0;
    }
    while d >= 360.0 {
        d -= 360.0;
    }
    d
}

/// The engine's part of the speedometer: revolutions per minute and the gear (the transmission's
/// own number) of the gears it has.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Engine {
    pub rpm: f32,
    pub gear: u32,
    pub gears: u32,
}

/// The subtitle's text: the speed (m/s) of the vehicle you sit in, with the engine's revolutions
/// and gear when they could be read, and/or the readout; `None` when there is nothing to show.
pub fn text_with(speed: Option<f32>, engine: Option<Engine>, r: Option<&Readout>) -> Option<String> {
    let speed = speed.filter(|s| s.is_finite()).map(|s| {
        let kmh = alloc::format!("{:.0} km/h   {:.0} mph", s * 3.6, s * 2.237);
        match engine.filter(|e| e.rpm.is_finite()) {
            Some(e) => alloc::format!("{kmh}   {:.0} rpm   gear {} of {}", ((e.rpm / 50.0 + 0.5) as i64) as f32 * 50.0, e.gear, e.gears),
            None => kmh,
        }
    });
    let readout = r.map(|r| {
        let (x, y, z) = r.at;
        let (h, m) = r.clock;
        let fps = r.fps.map_or_else(|| String::from("FPS ?"), |f| alloc::format!("~{f:.0} FPS"));
        alloc::format!("X {x:.1}  Y {y:.1}  Z {z:.1}   heading {:.0}   {h:02}:{m:02}   {fps}", r.heading)
    });
    match (speed, readout) {
        (Some(s), Some(r)) => Some(alloc::format!("{s}   |   {r}")),
        (s, r) => s.or(r),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text_with_none(speed: Option<f32>, r: Option<&Readout>) -> Option<String> {
        text_with(speed, None, r)
    }

    #[test]
    fn fps_is_an_estimate_from_one_frame() {
        assert_eq!(fps(0.02), Some(50.0));
        assert_eq!(fps(0.0), None);
        assert_eq!(fps(-1.0), None);
        assert_eq!(fps(f32::NAN), None);
    }

    #[test]
    fn degrees_wrap_into_0_to_360() {
        assert!((degrees(core::f32::consts::FRAC_PI_2) - 90.0).abs() < 0.01);
        assert!((degrees(-core::f32::consts::FRAC_PI_2) - 270.0).abs() < 0.01);
        assert!((degrees(core::f32::consts::TAU * 3.0 + 0.5) - 28.65).abs() < 0.05);
        assert_eq!(degrees(f32::INFINITY), 0.0);
    }

    #[test]
    fn the_line_shows_what_is_on() {
        let r = Readout { fps: Some(59.6), at: (12.34, -5.0, 101.25), heading: 89.6, clock: (7, 5) };
        assert_eq!(text_with_none(None, None), None);
        assert_eq!(text_with_none(Some(10.0), None).as_deref(), Some("36 km/h   22 mph"));
        assert_eq!(text_with_none(None, Some(&r)).as_deref(), Some("X 12.3  Y -5.0  Z 101.2   heading 90   07:05   ~60 FPS"));
        assert_eq!(
            text_with_none(Some(10.0), Some(&r)).as_deref(),
            Some("36 km/h   22 mph   |   X 12.3  Y -5.0  Z 101.2   heading 90   07:05   ~60 FPS")
        );
        let e = Engine { rpm: 3012.0, gear: 2, gears: 6 };
        assert_eq!(text_with(Some(10.0), Some(e), None).as_deref(), Some("36 km/h   22 mph   3000 rpm   gear 2 of 6"));
        assert_eq!(text_with(None, Some(e), None), None, "no speed, no engine line");
        assert_eq!(text_with(Some(10.0), Some(Engine { rpm: f32::NAN, ..e }), None).as_deref(), Some("36 km/h   22 mph"));
        let unknown = Readout { fps: None, ..r };
        assert!(text_with_none(None, Some(&unknown)).unwrap().ends_with("FPS ?"));
        assert_eq!(text_with_none(Some(f32::NAN), None), None);
    }
}
