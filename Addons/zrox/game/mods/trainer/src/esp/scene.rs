//! One frame of the ESP, pure: the targets (as the game side read them this frame) and the view in,
//! the draw list out. Also the X-ray's fallback bone choice (parent links; the ids are in `bones.rs`).

use alloc::string::String;
use alloc::vec::Vec;

use zrox::Vec3;

use super::draw::{box_corners, box_rect, marker_rect, DrawList, Pt, Rect, View};
use super::options::Options;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Npc,
    Police,
    Vehicle,
    /// A vehicle whose name says police.
    PoliceVehicle,
    Prop,
    Pickup,
}

impl Kind {
    pub fn colour(self) -> u32 {
        match self {
            Kind::Npc => 0x2FD46B,
            Kind::Police | Kind::PoliceVehicle => 0x3C8CFF,
            Kind::Vehicle => 0xFFD23C,
            Kind::Prop => 0xC07CFF,
            Kind::Pickup => 0x3CE6E6,
        }
    }

    /// The box in the entity's own frame (right, forward, up; metres from its origin) when its model's
    /// size isn't known: a standing NPC (origin about the hips), a car. Props and pickups get a
    /// distance-scaled square instead (`None`).
    pub fn default_bounds(self) -> Option<(Vec3, Vec3)> {
        match self {
            Kind::Npc | Kind::Police => Some((Vec3::new(-0.35, -0.3, -1.0), Vec3::new(0.35, 0.3, 0.85))),
            Kind::Vehicle | Kind::PoliceVehicle => Some((Vec3::new(-1.0, -2.3, -0.6), Vec3::new(1.0, 2.3, 1.0))),
            Kind::Prop | Kind::Pickup => None,
        }
    }

    /// The marker's size in metres for kinds drawn with a square.
    pub fn marker_m(self) -> f32 {
        match self {
            Kind::Pickup => 0.5,
            _ => 0.8,
        }
    }
}

/// A dead NPC's colour, an armed one's.
pub const DEAD: u32 = 0x8C8C8C;
pub const ARMED: u32 = 0xFF8C28;
pub const BONES: u32 = 0xFFFFFF;

/// One thing to mark, as read this frame.
#[derive(Clone, Debug, PartialEq)]
pub struct Target {
    pub kind: Kind,
    pub pos: Vec3,
    /// Right, forward, up (`None`: an upright box facing north).
    pub basis: Option<[Vec3; 3]>,
    pub name: String,
    pub distance: f32,
    /// 0..1.
    pub health: Option<f32>,
    pub dead: bool,
    pub armed: bool,
    /// X-ray: bone segments in world space.
    pub bones: Vec<(Vec3, Vec3)>,
}

/// Labels drawn at most (the nearest targets): text is the costly part of the draw list.
pub const MAX_LABELS: usize = 32;
/// Pixels per grid unit of the label font (letters 12 px high).
pub const TEXT_UNIT: f32 = 2.0;

/// The screen rectangle of a target: its bones when it has them, else its box, else a square.
pub fn target_rect(view: &View, t: &Target) -> Option<Rect> {
    if t.bones.len() >= 4 {
        let mut pts: Vec<Pt> = Vec::new();
        for (a, b) in &t.bones {
            pts.extend(view.project(*a));
            pts.extend(view.project(*b));
        }
        if pts.len() >= 4 {
            return Rect::around(&pts).map(|r| r.grow(6.0));
        }
    }
    if let Some((min, max)) = t.kind.default_bounds() {
        let basis = t.basis.unwrap_or([Vec3::new(1.0, 0.0, 0.0), Vec3::new(0.0, 1.0, 0.0), Vec3::UP]);
        return box_rect(view, &box_corners(t.pos, basis, min, max));
    }
    marker_rect(view, t.pos, t.kind.marker_m(), 8.0, 80.0)
}

/// The frame's drawing. `targets` nearest first, already capped.
pub fn render(view: &View, o: &Options, targets: &[Target]) -> DrawList {
    let mut d = DrawList::new();
    let (w, h) = (view.w, view.h);
    for (i, t) in targets.iter().enumerate() {
        let colour = if t.dead {
            DEAD
        } else if t.armed && t.kind == Kind::Npc {
            ARMED
        } else {
            t.kind.colour()
        };
        if o.xray && matches!(t.kind, Kind::Npc | Kind::Police) {
            for (a, b) in &t.bones {
                if let Some((p, q)) = view.segment(*a, *b) {
                    d.line(BONES, 90, 2, &[p, q]);
                }
            }
        }
        // X-ray alone (NPC ESP off) draws only the bones of NPCs.
        let boxed = match t.kind {
            Kind::Npc => o.npc,
            Kind::Police => o.police || o.npc,
            Kind::Vehicle => o.vehicle,
            Kind::PoliceVehicle => o.vehicle || o.police,
            Kind::Prop => o.prop,
            Kind::Pickup => o.pickup,
        };
        if !boxed {
            continue;
        }
        let Some(full) = target_rect(view, t) else { continue };
        let Some(r) = full.clip(w, h) else { continue };
        if o.corners {
            d.corner_box(colour, 100, 2, r);
        } else {
            d.full_box(colour, 100, 2, r);
        }
        if o.health {
            if let Some(f) = t.health {
                d.health_bar(r, f);
            }
        }
        if o.lines {
            if let Some((p, q)) = super::draw::clip_segment(Pt::new(w * 0.5, h), Pt::new((r.x0 + r.x1) * 0.5, r.y1), w, h) {
                d.line(colour, 60, 1, &[p, q]);
            }
        }
        if i < MAX_LABELS && (o.names || o.distance) {
            let text = super::draw::label(if o.names { &t.name } else { "" }, o.distance.then_some(t.distance));
            let top = (r.y0 - super::font::height(TEXT_UNIT) - 6.0).max(2.0);
            d.text_centred(colour, &text, (r.x0 + r.x1) * 0.5, top, TEXT_UNIT);
        }
    }
    d
}

// --- X-ray bones ---------------------------------------------------------------------------------

/// When the bone ids aren't found (`bones.rs`): the `max` longest bone-to-parent links of at least `min_len` metres
/// (`parents[i]` = parent index, `usize::MAX` none; `pos` = object-space positions). Face and finger
/// bones are short, so what is left is mostly limbs and spine.
pub fn parent_segments(parents: &[usize], pos: &[Option<Vec3>], min_len: f32, max: usize) -> Vec<(usize, usize)> {
    let mut links: Vec<(f32, (usize, usize))> = Vec::new();
    for (i, &p) in parents.iter().enumerate() {
        if p >= pos.len() || p == i {
            continue;
        }
        if let (Some(a), Some(b)) = (pos[i], pos[p]) {
            let l = a.distance(b);
            if l.is_finite() && l >= min_len && l < 1.5 {
                links.push((l, (p, i)));
            }
        }
    }
    links.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(core::cmp::Ordering::Equal));
    links.truncate(max);
    links.into_iter().map(|(_, s)| s).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use zrox::Rotation;

    fn view() -> View {
        View::new(Vec3::ZERO, Rotation::default(), 60.0, 1920.0, 1080.0).unwrap()
    }

    fn target(kind: Kind, y: f32) -> Target {
        Target { kind, pos: Vec3::new(0.0, y, 0.0), basis: None, name: "NPC".into(), distance: y, health: Some(0.5), dead: false, armed: false, bones: Vec::new() }
    }

    #[test]
    fn nothing_on_draws_nothing() {
        let d = render(&view(), &Options::default(), &[target(Kind::Npc, 10.0)]);
        assert!(d.is_empty());
    }

    #[test]
    fn an_npc_gets_a_box_and_a_label() {
        let o = Options { npc: true, ..Options::default() };
        let d = render(&view(), &o, &[target(Kind::Npc, 10.0), target(Kind::Npc, -10.0)]);
        // The one behind the camera draws nothing; the one ahead: box, label band, letters.
        let lines: Vec<&str> = d.spec().lines().collect();
        assert!(lines[0].starts_with("3134571,100,2,"), "{}", lines[0]);
        assert!(lines[1].starts_with("0,55,0,"));
        assert!(lines.len() > 6);
        let o2 = Options { npc: true, names: false, distance: false, corners: true, ..Options::default() };
        assert_eq!(render(&view(), &o2, &[target(Kind::Npc, 10.0)]).len(), 4);
        let o3 = Options { health: true, lines: true, ..o2 };
        assert_eq!(render(&view(), &o3, &[target(Kind::Npc, 10.0)]).len(), 4 + 2 + 1);
    }

    #[test]
    fn kinds_follow_their_switches_and_colours() {
        let o = Options { vehicle: true, names: false, distance: false, ..Options::default() };
        let ts = [target(Kind::Npc, 10.0), target(Kind::Vehicle, 20.0), target(Kind::Prop, 5.0)];
        let d = render(&view(), &o, &ts);
        assert_eq!(d.len(), 1);
        assert!(d.spec().starts_with(&alloc::format!("{},", Kind::Vehicle.colour())));
        // Police ESP shows police NPCs even with NPC ESP off, in their own colour.
        let o = Options { police: true, names: false, distance: false, ..Options::default() };
        let d = render(&view(), &o, &[target(Kind::Police, 10.0), target(Kind::Npc, 10.0)]);
        assert_eq!(d.len(), 1);
        assert!(d.spec().starts_with(&alloc::format!("{},", Kind::Police.colour())));
        let dead = Target { dead: true, ..target(Kind::Npc, 10.0) };
        let d = render(&view(), &Options { npc: true, names: false, distance: false, ..Options::default() }, &[dead]);
        assert!(d.spec().starts_with(&alloc::format!("{DEAD},")));
    }

    #[test]
    fn xray_alone_draws_bones_only() {
        let mut t = target(Kind::Npc, 5.0);
        t.bones = alloc::vec![
            (Vec3::new(0.0, 5.0, 0.7), Vec3::new(0.0, 5.0, 0.0)),
            (Vec3::new(0.0, 5.0, 0.0), Vec3::new(0.2, 5.0, -0.9)),
            (Vec3::new(0.0, 5.0, 0.0), Vec3::new(-0.2, 5.0, -0.9)),
            (Vec3::new(0.0, 5.0, 0.5), Vec3::new(0.5, 5.0, 0.2)),
        ];
        let o = Options { xray: true, ..Options::default() };
        let d = render(&view(), &o, &[t.clone()]);
        assert_eq!(d.len(), 4);
        assert!(d.spec().lines().all(|l| l.starts_with("16777215,90,2,")));
        // With NPC ESP too, the box is around the bones.
        let r = target_rect(&view(), &t).unwrap();
        let head = view().project(Vec3::new(0.0, 5.0, 0.7)).unwrap();
        assert!((r.y0 - (head.y - 6.0)).abs() < 0.5);
    }

    #[test]
    fn props_get_a_square_and_offscreen_ones_nothing() {
        let o = Options { prop: true, pickup: true, names: false, distance: false, ..Options::default() };
        let d = render(&view(), &o, &[target(Kind::Prop, 10.0), target(Kind::Pickup, 10.0)]);
        assert_eq!(d.len(), 2);
        let mut off = target(Kind::Prop, 10.0);
        off.pos = Vec3::new(500.0, 10.0, 0.0);
        assert!(render(&view(), &o, &[off]).is_empty());
    }

    #[test]
    fn bones_by_parent_links() {
        let parents = [usize::MAX, 0, 1, 2, 2];
        let pos = [Some(Vec3::ZERO), Some(Vec3::new(0.0, 0.0, 0.5)), Some(Vec3::new(0.0, 0.0, 0.52)), Some(Vec3::new(0.0, 0.0, 1.0)), None];
        assert_eq!(parent_segments(&parents, &pos, 0.08, 10), alloc::vec![(0, 1), (2, 3)]);
        assert_eq!(parent_segments(&parents, &pos, 0.08, 1), alloc::vec![(0, 1)]);
    }
}
