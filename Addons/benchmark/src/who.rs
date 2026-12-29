//! `VICTORY_BENCH_WHO=1`: names who stands in the clean world (docs/topics/benchmark-world.md "Real and
//! clean"; [`Who`]): each person and vehicle the sweep does not take, with what the game's test says of
//! them, what rays from the camera hit, and the lengths of the game's lists of those still to be made.

use crate::addresses::LISTS;
use crate::camera;
use crate::env_on;
use crate::game::{Entity, Game, Hits, Kind, at, rd};
use crate::math::{Vec3, forward};

/// The lists' lengths, `vehicles waiting 3, people waiting 0, ...`.
pub fn lists() -> String {
    LISTS
        .iter()
        .map(|&(name, rva, len_at)| {
            // SAFETY: the list's global and, when there is one, the list.
            let len = unsafe {
                let list = rd::<usize>(at(rva));
                (list != 0).then(|| rd::<u32>(list + len_at))
            };
            format!("{name} {}", len.map_or_else(|| "?".into(), |n| n.to_string()))
        })
        .collect::<Vec<_>>()
        .join(", ")
}

/// How often [`Who::step`] looks, ms.
const EVERY_MS: u64 = 1_000;
/// Lines a segment at most (the counts are complete).
const LINES: u32 = 60;
/// How far the rays go, m.
const RAY_M: f32 = 90.0;

/// Who stands there though the world is clean (`VICTORY_BENCH_WHO=1`).
#[derive(Default)]
pub struct Who {
    next: u64,
    said: u32,
    /// Named in this segment.
    named: Vec<(usize, u32)>,
    /// Vehicles by kind of population at the fullest look of the segment, and all of them.
    vehicles: [u32; 16],
    most: u32,
    rays: u32,
    hits: u32,
}

impl Who {
    pub fn new_segment(&mut self) {
        *self = Who { next: self.next, ..Who::default() };
    }

    fn name(&mut self, seq: u32, how: &str, e: &Entity, from: Vec3) {
        if self.named.contains(&e.key()) {
            return;
        }
        self.named.push(e.key());
        if self.said >= LINES {
            return;
        }
        self.said += 1;
        let p = e.position().unwrap_or(Vec3::ZERO);
        crate::say!(
            "bench: who {seq} {how} {:?} model={:#018x} population={} ambient={} strict_test={} at ({:.1}, {:.1}, {:.1}) {:.0} m from the camera",
            e.kind(),
            e.model().unwrap_or(0),
            e.population().map_or_else(|_| "?".into(), |k| k.to_string()),
            e.is_ambient(),
            e.kept_for().replace(' ', "-"),
            p.x,
            p.y,
            p.z,
            (p - from).length()
        );
    }

    pub fn step(&mut self, g: &Game, now: u64, seq: u32) {
        if now < self.next || !env_on("VICTORY_BENCH_WHO") {
            return;
        }
        self.next = now + EVERY_MS;
        let cam = camera::drawn();
        let me = g.player().ok().map(|p| p.entity());
        let mut kinds = [0u32; 16];
        for v in g.all(Kind::Vehicle) {
            if let Ok(k) = v.population() {
                kinds[k as usize] += 1;
            }
            self.name(seq, "there", &v, cam.position);
        }
        let all = kinds.iter().sum::<u32>();
        if all > self.most {
            self.most = all;
            self.vehicles = kinds;
        }
        for p in g.all(Kind::Ped).into_iter().filter(|p| Some(*p) != me) {
            self.name(seq, "there", &p, cam.position);
        }
        // A fan ahead: 60 degrees wide, level and a little down.
        for down in [0.0f32, 0.07] {
            for i in -12i8..=12 {
                let f = forward(cam.rotation.yaw + f32::from(i) * 0.0436);
                self.rays += 1;
                if let Ok(Some(hit)) = g.raycast(cam.position, cam.position + Vec3::new(f.x, f.y, -down) * RAY_M, Hits::EVERYTHING) {
                    self.hits += 1;
                    if let Some(v) = hit.entity.filter(|e| e.kind() == Kind::Vehicle) {
                        self.name(seq, "ray", &v, cam.position);
                    }
                }
            }
        }
    }

    /// The segment's line (`None` when not asked for).
    pub fn line(&self, seq: u32) -> Option<String> {
        if !env_on("VICTORY_BENCH_WHO") {
            return None;
        }
        let by: Vec<String> = self.vehicles.iter().enumerate().filter(|(_, n)| **n != 0).map(|(k, n)| format!("{k}:{n}")).collect();
        Some(format!(
            "bench: who {seq} vehicles_all={} by_population=[{}] named={} rays={}/{} lists: {}",
            self.most,
            by.join(" "),
            self.named.len(),
            self.hits,
            self.rays,
            lists()
        ))
    }
}
