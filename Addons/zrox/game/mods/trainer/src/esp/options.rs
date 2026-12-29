//! The ESP page's switches and settings, and how they are kept in the player's store (one entry,
//! `esp.options`, so a newer or older trainer reads what it knows and ignores the rest).

use alloc::string::String;
use core::fmt::Write;

/// Ranges the "Range" row steps through, metres.
pub const RANGES: [u32; 4] = [25, 50, 100, 200];
/// Caps the "Max markers" row steps through.
pub const CAPS: [u32; 4] = [16, 32, 64, 128];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Options {
    pub npc: bool,
    pub vehicle: bool,
    pub prop: bool,
    pub pickup: bool,
    pub police: bool,
    pub xray: bool,
    /// Index into [`RANGES`].
    pub range: usize,
    pub names: bool,
    pub distance: bool,
    pub health: bool,
    pub lines: bool,
    /// Corners only instead of the whole box.
    pub corners: bool,
    /// Index into [`CAPS`].
    pub cap: usize,
}

impl Default for Options {
    /// Everything off, 100 m, names and distance shown, 64 markers.
    fn default() -> Self {
        Options {
            npc: false,
            vehicle: false,
            prop: false,
            pickup: false,
            police: false,
            xray: false,
            range: 2,
            names: true,
            distance: true,
            health: false,
            lines: false,
            corners: false,
            cap: 2,
        }
    }
}

impl Options {
    /// Whether anything is to be drawn.
    pub fn any(&self) -> bool {
        self.npc || self.vehicle || self.prop || self.pickup || self.police || self.xray
    }

    /// The typed ESP range (Camera & screen values) when above 0, else the Range row's.
    pub fn range_m(&self) -> f32 {
        let typed = crate::numbers::get(crate::numbers::Num::EspRange);
        if typed > 0.0 {
            return typed;
        }
        RANGES[self.range.min(RANGES.len() - 1)] as f32
    }

    /// The typed marker count when above 0, else the Max markers row's.
    pub fn max_markers(&self) -> usize {
        match crate::numbers::count(crate::numbers::Num::EspMarkers) {
            0 => CAPS[self.cap.min(CAPS.len() - 1)] as usize,
            n => n,
        }
    }

    pub fn next_range(&mut self) {
        self.range = (self.range + 1) % RANGES.len();
    }

    pub fn next_cap(&mut self) {
        self.cap = (self.cap + 1) % CAPS.len();
    }

    /// What the store keeps: `key=value` pairs, `;` between.
    pub fn encode(&self) -> String {
        let mut s = String::new();
        let b = |v: bool| if v { 1 } else { 0 };
        let _ = write!(
            s,
            "npc={};veh={};prop={};pick={};police={};xray={};range={};names={};dist={};health={};lines={};corners={};cap={}",
            b(self.npc),
            b(self.vehicle),
            b(self.prop),
            b(self.pickup),
            b(self.police),
            b(self.xray),
            RANGES[self.range.min(3)],
            b(self.names),
            b(self.distance),
            b(self.health),
            b(self.lines),
            b(self.corners),
            CAPS[self.cap.min(3)]
        );
        s
    }

    /// Reads [`Options::encode`]'s text; what is missing or not understood keeps its default.
    pub fn decode(text: &str) -> Options {
        let mut o = Options::default();
        for pair in text.split(';') {
            let Some((k, v)) = pair.split_once('=') else { continue };
            let (k, v) = (k.trim(), v.trim());
            let on = v == "1";
            match k {
                "npc" => o.npc = on,
                "veh" => o.vehicle = on,
                "prop" => o.prop = on,
                "pick" => o.pickup = on,
                "police" => o.police = on,
                "xray" => o.xray = on,
                "names" => o.names = on,
                "dist" => o.distance = on,
                "health" => o.health = on,
                "lines" => o.lines = on,
                "corners" => o.corners = on,
                "range" => {
                    if let Some(i) = v.parse::<u32>().ok().and_then(|m| RANGES.iter().position(|r| *r == m)) {
                        o.range = i;
                    }
                }
                "cap" => {
                    if let Some(i) = v.parse::<u32>().ok().and_then(|m| CAPS.iter().position(|r| *r == m)) {
                        o.cap = i;
                    }
                }
                _ => {}
            }
        }
        o
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn off_by_default_with_64_markers_and_100_m() {
        let o = Options::default();
        assert!(!o.any());
        assert_eq!((o.range_m(), o.max_markers()), (100.0, 64));
    }

    #[test]
    fn stored_and_read_back() {
        let mut o = Options::default();
        o.npc = true;
        o.xray = true;
        o.corners = true;
        o.next_range();
        o.next_cap();
        o.next_cap();
        let text = o.encode();
        assert_eq!(Options::decode(&text), o);
        assert_eq!((o.range_m(), o.max_markers()), (200.0, 16));
        o.next_range();
        assert_eq!(o.range_m(), 25.0);
    }

    #[test]
    fn unknown_or_broken_text_keeps_defaults() {
        assert_eq!(Options::decode(""), Options::default());
        assert_eq!(Options::decode("garbage;range=33;cap=x;future=1"), Options::default());
        let o = Options::decode("veh=1;range=50");
        assert!(o.vehicle && !o.npc && o.range_m() == 50.0);
    }
}
