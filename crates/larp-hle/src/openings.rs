//! CGBJ C3NORT: with the title's ray tracing off, the openings of its rooms to the outside, read
//! from the title while it runs and handed to the replacements (`larp_gpu::openings`,
//! `docs/topics/ray-tracing-off.md` "Indoors"). Only read: every copy of the title's objects goes
//! through `ReadProcessMemory`, so one freed meanwhile reads as nothing.
//!
//! What is read (the retail build's code): the pool of interior instances (pointer at image+0x9e58198:
//! first, stride, count, states, mask, as FUN_14325ed20 walks such a pool); an instance's portals
//! (+0x134 how many, +0x138 their pointers) and their definitions (+0x20 the model, +0xe0 there),
//! portal k by definition k (FUN_144f57030); a definition (0x58 bytes: from and to room, flags). A
//! portal between a room and room 0, which the title has enabled, is an opening. Its corners 0, 1 and
//! 3 give cross(c1 - c0, c3 - c0), which points from the room `from` to the room `to`
//! (FUN_145241d20).
//!
//! `LARP_NORT_OPENINGS_AFTER=<seconds>` (diagnostics, with `VICTORY_CLOCK`): none handed over before
//! so many seconds after the load's clock was applied, so that one run shows a room without and with
//! them.

use std::time::{Duration, Instant};

use larp_controls::peek;
use larp_gpu::openings::{MOST, Opening};

/// The view origin, which 0x144f2b0e0 reads, and that function's first bytes (its load of it among them).
const ORIGIN: usize = 0xa02_cf70;
const READER: usize = 0x4f2_b0e0;
const HEAD: [u8; 16] = [0xc5, 0xf9, 0x6f, 0x05, 0x88, 0x1e, 0x10, 0x05, 0xc5, 0xf9, 0x69, 0xc8, 0xc5, 0xf1, 0x72, 0xe1];
/// The pointer to the interior instances' pool.
const INSTANCES: usize = 0x9e5_8198;
/// The title's own list of near portals (FUN_14325ed20): how many, and 0x40 bytes each, the corners
/// first. Only compared with ours, for the log.
const TITLE_COUNT: usize = 0x840_6494;
const TITLE_LIST: usize = 0x840_64a0;
const TITLE_MOST: usize = 256;

const EVERY: Duration = Duration::from_millis(250);

/// The line about the openings: at most once a second, and once [`SAY_FIRST`] are written a change
/// of the kept set alone (on a drive nearly every look) waits for [`SAY_LATER`].
const SAY_SOON: Duration = Duration::from_secs(1);
const SAY_LATER: Duration = Duration::from_secs(30);
const SAY_FIRST: u32 = 20;

/// An opening as the title has it.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Found {
    /// The portal's address.
    at: usize,
    instance: u32,
    room: u32,
    /// The definition's flags, and the portal's byte +0x7c.
    flags: u32,
    state: u8,
    corners: [[f32; 3]; 4],
    /// Room 0 is the definition's `to`.
    out_is_to: bool,
}

/// The title's interiors as one look at them found them.
#[derive(Default)]
struct Scan {
    found: Vec<Found>,
    /// Live instances, and those whose portals and definitions differ in number.
    live: u32,
    differ: u32,
}

/// With ray tracing off: starts the reader, before the title runs.
pub fn install(base: usize) {
    if !larp_gpu::nort::off() {
        return;
    }
    let size = crate::gametime::image_size(base);
    // SAFETY: READER lies inside the image (its size is checked first).
    let known = size > ORIGIN + 16 && unsafe { std::slice::from_raw_parts((base + READER) as *const u8, HEAD.len()) } == HEAD;
    if !known {
        tracing::warn!("ray tracing off: not the retail build: the rooms' openings are not read; rooms take no daylight through them");
        return;
    }
    larp_gpu::openings::origin_at(base + ORIGIN);
    if let Err(e) = std::thread::Builder::new().name("larp openings".into()).spawn(move || watch(base)) {
        tracing::warn!(error = %e, "ray tracing off: no thread to read the rooms' openings; rooms take no daylight through them");
    }
}

fn u32_at(b: &[u8], at: usize) -> u32 {
    u32::from_le_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]])
}

fn pointer_at(b: &[u8], at: usize) -> usize {
    u32_at(b, at) as usize | (u32_at(b, at + 4) as usize) << 32
}

fn point_at(b: &[u8], at: usize) -> [f32; 3] {
    [0, 4, 8].map(|o| f32::from_bits(u32_at(b, at + o)))
}

/// The room's number as the title gives it to the shaders (0x144f57030).
fn number(instance: u32, room: u32) -> u32 {
    (((instance + 1) * 0x20) & 0xfe0) | (room & 0x1f)
}

fn minus(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn dot(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn cross(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

fn length(a: [f32; 3]) -> f32 {
    dot(a, a).sqrt()
}

/// Within a centimetre.
fn same_place(a: [f32; 3], b: [f32; 3]) -> bool {
    length(minus(a, b)) < 0.01
}

/// The square metres of a portal, a parallelogram by its corners 0, 1 and 3.
fn area(c: &[[f32; 3]; 4]) -> f32 {
    length(cross(minus(c[1], c[0]), minus(c[3], c[0])))
}

impl Found {
    fn number(&self) -> u32 {
        number(self.instance, self.room)
    }

    fn centre(&self) -> [f32; 3] {
        let (a, b) = (self.corners[1], self.corners[3]);
        [0, 1, 2].map(|i| 0.5 * (a[i] + b[i]))
    }

    /// The edges from corner 0, their cross product out of the room.
    fn edges(&self) -> [[f32; 3]; 2] {
        let (a, b) = (minus(self.corners[1], self.corners[0]), minus(self.corners[3], self.corners[0]));
        if self.out_is_to { [a, b] } else { [b, a] }
    }

    fn opening(&self, place: u32, tag: u32) -> Opening {
        Opening { corner: self.corners[0], edges: self.edges(), room: self.number(), place, tag }
    }
}

/// An enabled portal's corners, from its first 0x80 bytes (the title's tests: FUN_14325ed20's byte
/// +0x7c, FUN_144f57030's bit 0 of +0x2c, which is the fourth word of corner 1's row).
fn corners(p: &[u8]) -> Option<[[f32; 3]; 4]> {
    if p[0x7c] & 0xe4 != 4 || u32_at(p, 0x2c) & 1 != 0 {
        return None;
    }
    let c = [0x10, 0x20, 0x30, 0x40].map(|at| point_at(p, at));
    (c.iter().flatten().all(|v| v.is_finite()) && (0.01..1.0e4).contains(&area(&c))).then_some(c)
}

/// The openings of every live interior instance.
fn scan(base: usize) -> Scan {
    let mut out = Scan::default();
    let at = peek::r64(base + INSTANCES);
    let Some(pool) = Some(at).filter(|p| peek::ptr(*p)).and_then(|p| peek::copy(p, 0x38)) else { return out };
    let (first, stride, count) = (pointer_at(&pool, 0), u32_at(&pool, 8) as usize, u32_at(&pool, 0xc) as usize);
    let (states, mask) = (pointer_at(&pool, 0x28), u32_at(&pool, 0x30));
    if !peek::ptr(first) || !peek::ptr(states) || !(0x190..=0x4000).contains(&stride) || !(1..=8192).contains(&count) {
        return out;
    }
    let Some(words) = peek::copy(states, count * 4) else { return out };
    for i in 0..count {
        if (!u32_at(&words, 4 * i) & mask) != 0 {
            continue;
        }
        let Some(instance) = peek::copy(first + i * stride, 0x190) else { continue };
        out.live += 1;
        one(i as u32, &instance, &mut out);
    }
    out
}

/// The openings of instance `i`, from its first 0x190 bytes.
fn one(i: u32, instance: &[u8], out: &mut Scan) {
    // The title leaves these out (FUN_14325ed20).
    let extra = pointer_at(instance, 0x188);
    if extra != 0 && peek::r8(extra + 0xc4) & 2 != 0 {
        return;
    }
    let (n, portals) = (u32_at(instance, 0x134) as usize, pointer_at(instance, 0x138));
    let model = pointer_at(instance, 0x20);
    if n == 0 || n > 255 || !peek::ptr(portals) || !peek::ptr(model) {
        return;
    }
    let definitions = peek::r64(model + 0xe0);
    if !peek::ptr(definitions) {
        return;
    }
    let (defs, defined) = (peek::r64(definitions), usize::from(peek::r16(definitions + 8)));
    if defined != n {
        out.differ += 1;
    }
    let n = n.min(defined);
    if n == 0 || !peek::ptr(defs) {
        return;
    }
    let (Some(defs), Some(portals)) = (peek::copy(defs, n * 0x58), peek::copy(portals, n * 8)) else { return };
    for k in 0..n {
        let def = &defs[k * 0x58..];
        let (from, to, flags) = (u32_at(def, 8) as i32, u32_at(def, 0xc) as i32, u32_at(def, 0x10));
        // A room on one side and room 0, the outside, on the other; flag 2: on into another interior.
        let (room, out_is_to) = match (from, to) {
            (room, 0) => (room, true),
            (0, room) => (room, false),
            _ => continue,
        };
        if !(1..=30).contains(&room) || flags & 2 != 0 {
            continue;
        }
        let at = pointer_at(&portals, 8 * k);
        let Some(p) = Some(at).filter(|a| peek::ptr(*a)).and_then(|a| peek::copy(a, 0x80)) else { continue };
        let Some(corners) = corners(&p) else { continue };
        out.found.push(Found { at, instance: i, room: room as u32, flags, state: p[0x7c], corners, out_is_to });
    }
}

/// The openings to hand over, the nearest to `eye` first, [`MOST`] at most. A room's number holds
/// seven bits of the instance's: of two instances that share them the nearer alone.
fn keep(found: Vec<Found>, eye: [f32; 3]) -> Vec<Found> {
    let mut by: Vec<(f32, Found)> = found.into_iter().map(|f| (length(minus(f.centre(), eye)), f)).collect();
    by.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut kept: Vec<Found> = Vec::new();
    for (_, f) in by {
        let other = kept.iter().any(|k| k.instance != f.instance && number(k.instance, 0) == number(f.instance, 0));
        if !other {
            kept.push(f);
        }
    }
    kept.truncate(MOST);
    kept
}

/// Whose each place in the counters' buffer is (openings.hlsli `GI_OPEN_AT`): a portal's address and
/// its corner 0, and the place's tag, one more each time another portal gets it.
struct Places {
    whose: [Option<(usize, [f32; 3])>; MOST],
    tags: [u32; MOST],
}

impl Places {
    fn new() -> Places {
        Places { whose: [None; MOST], tags: [0; MOST] }
    }

    /// The place and tag of each of `kept` ([`MOST`] at most): its own if it has one, else a free one,
    /// an unused one first (a portal out of reach for a moment finds its place again).
    fn take(&mut self, kept: &[Found]) -> Vec<(u32, u32)> {
        let mut used = [false; MOST];
        let mut got: Vec<Option<usize>> = kept
            .iter()
            .map(|f| {
                let own = (0..MOST)
                    .find(|&p| !used[p] && self.whose[p].is_some_and(|(at, c)| at == f.at && same_place(c, f.corners[0])))?;
                used[own] = true;
                Some(own)
            })
            .collect();
        for (f, got) in kept.iter().zip(&mut got) {
            if got.is_some() {
                continue;
            }
            let free = (0..MOST).find(|&p| !used[p] && self.whose[p].is_none()).or_else(|| (0..MOST).find(|&p| !used[p]));
            let Some(free) = free else { continue };
            used[free] = true;
            self.whose[free] = Some((f.at, f.corners[0]));
            self.tags[free] = self.tags[free].wrapping_add(1).max(1);
            *got = Some(free);
        }
        // (`kept` is never longer than the places.)
        got.into_iter().flatten().map(|p| (p as u32, self.tags[p])).collect()
    }
}

/// A check of the side: how many openings have their outward side toward the middle of all their
/// room's openings, by more than 10 cm. 0 for a plain house.
fn against_centre(kept: &[Found]) -> usize {
    kept.iter()
        .filter(|f| {
            let room: Vec<[f32; 3]> = kept.iter().filter(|o| o.number() == f.number()).map(Found::centre).collect();
            let middle = [0, 1, 2].map(|i| room.iter().map(|c| c[i]).sum::<f32>() / room.len() as f32);
            let [a, b] = f.edges();
            let out = cross(a, b);
            dot(minus(middle, f.centre()), out) > 0.1 * length(out)
        })
        .count()
}

/// `LARP_NORT_OPENINGS_AFTER`: seconds after the load, none when unset.
fn parse_after(value: Option<&str>) -> Result<Option<f32>, String> {
    let Some(value) = value.map(str::trim).filter(|v| !v.is_empty()) else { return Ok(None) };
    match value.parse::<f32>() {
        Ok(s) if s.is_finite() && s >= 0.0 => Ok(Some(s)),
        _ => Err(format!("LARP_NORT_OPENINGS_AFTER={value:?} is not a number of seconds")),
    }
}

/// The switch, with a WARN where it cannot be followed (the openings are then used from the start).
fn after() -> Option<f32> {
    let value = std::env::var("LARP_NORT_OPENINGS_AFTER").ok();
    let after = parse_after(value.as_deref()).unwrap_or_else(|why| {
        tracing::warn!("ray tracing off: {why}; the rooms' openings are used from the start");
        None
    });
    if after.is_some() && crate::gameclock::wanted().is_none() {
        tracing::warn!(
            "ray tracing off: LARP_NORT_OPENINGS_AFTER counts from the clock VICTORY_CLOCK applies at a load, which \
             is not set; the rooms' openings are used from the start"
        );
        return None;
    }
    after
}

/// What the openings' line said last: the portals by address, whether they are used, and whether an
/// interior was live (so that a title that has interiors and no portals in them says so).
#[derive(Debug, PartialEq)]
struct Said {
    portals: Vec<usize>,
    used: bool,
    any_live: bool,
}

/// Whether to write the line for `now`: `last`, the line before and how long ago, and `lines`, how
/// many there were.
fn due(now: &Said, last: Option<(&Said, Duration)>, lines: u32) -> bool {
    let Some((said, ago)) = last else { return true };
    if said == now {
        return false;
    }
    let switched = (said.used, said.any_live) != (now.used, now.any_live);
    ago >= if switched || lines < SAY_FIRST { SAY_SOON } else { SAY_LATER }
}

/// Whether the openings are used, `since` the load.
fn used(after: Option<f32>, since: Option<Duration>) -> bool {
    after.is_none_or(|s| since.is_some_and(|t| t.as_secs_f32() >= s))
}

fn watch(base: usize) {
    use windows_sys::Win32::System::Threading::{GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_BELOW_NORMAL};
    // SAFETY: a plain call on this thread.
    unsafe { SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_BELOW_NORMAL) };
    let after = after();
    if let Some(s) = after {
        tracing::info!("ray tracing off: the rooms' openings are not used until {s:.1} s after the load (LARP_NORT_OPENINGS_AFTER)");
    }
    let mut places = Places::new();
    let mut handed: Option<Vec<Opening>> = None;
    let mut was_used = after.is_none();
    let mut said: Option<(Said, Instant)> = None;
    let mut lines = 0u32;
    loop {
        let look = scan(base);
        let (live, differ) = (look.live, look.differ);
        let kept = larp_gpu::openings::origin().map_or_else(Vec::new, |eye| keep(look.found, eye));
        let taken = places.take(&kept);
        let since = crate::gameclock::since_load();
        let used = used(after, since);
        let new: Vec<Opening> =
            if used { kept.iter().zip(&taken).map(|(f, &(place, tag))| f.opening(place, tag)).collect() } else { Vec::new() };
        if handed.as_ref() != Some(&new) {
            larp_gpu::openings::set(new.clone());
            handed = Some(new);
        }
        if used && !was_used {
            tracing::info!(
                "ray tracing off: the rooms' openings are used from now on (LARP_NORT_OPENINGS_AFTER) at {:.1} s after the load",
                since.unwrap_or_default().as_secs_f32()
            );
        }
        was_used = used;
        let mut portals: Vec<usize> = kept.iter().map(|f| f.at).collect();
        portals.sort_unstable();
        let now = Said { portals, used, any_live: live > 0 };
        if due(&now, said.as_ref().map(|(s, at)| (s, at.elapsed())), lines) {
            say(base, &kept, &taken, used, live, differ);
            said = Some((now, Instant::now()));
            lines += 1;
        }
        std::thread::sleep(EVERY);
    }
}

/// The line about the openings kept ([`due`] says when).
fn say(base: usize, kept: &[Found], taken: &[(u32, u32)], used: bool, live: u32, differ: u32) {
    let title_list = peek::r32(base + TITLE_COUNT);
    let title = peek::copy(base + TITLE_LIST, (title_list as usize).min(TITLE_MOST) * 0x40).unwrap_or_default();
    let in_title_list =
        kept.iter().filter(|f| title.chunks_exact(0x40).any(|row| same_place(point_at(row, 0), f.corners[0]))).count();
    let list: Vec<String> = kept
        .iter()
        .zip(taken)
        .map(|(f, (place, tag))| {
            format!(
                "instance {} room {} number {:#x} area {:.2} m2 flags {:#x} state {:#x} place {place} tag {tag}",
                f.instance,
                f.room,
                f.number(),
                area(&f.corners),
                f.flags,
                f.state
            )
        })
        .collect();
    tracing::info!(
        n = kept.len(),
        used,
        instances = live,
        title_list,
        in_title_list,
        against_centre = against_centre(kept),
        differ,
        openings = %if list.is_empty() { "none".to_owned() } else { list.join("; ") },
        "ray tracing off: the rooms' openings to the outside (the nearest to the camera first; live interior instances; \
         the title's list of near portals and how many of ours are in it; openings whose outward side is toward the \
         middle of their room's, expected 0; instances whose portals and definitions differ in number)"
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A portal 2 m by 1 m in the plane x = `x`, cross(c1 - c0, c3 - c0) along +x.
    fn found(at: usize, instance: u32, room: u32, x: f32, out_is_to: bool) -> Found {
        let corners = [[x, 0.0, 0.0], [x, 2.0, 0.0], [x, 2.0, 1.0], [x, 0.0, 1.0]];
        Found { at, instance, room, flags: 0, state: 4, corners, out_is_to }
    }

    #[test]
    fn openings_numbers_and_areas() {
        assert_eq!(number(12, 3), 0x1a3);
        assert_eq!(number(127, 5), 5, "seven bits of the instance's number");
        let f = found(0, 0, 1, 5.0, true);
        assert!((area(&f.corners) - 2.0).abs() < 1e-6);
        assert_eq!(f.centre(), [5.0, 1.0, 0.5]);
    }

    #[test]
    fn openings_edges_point_out_of_the_room() {
        let out = |f: &Found| {
            let [a, b] = f.edges();
            cross(a, b)
        };
        // cross(c1 - c0, c3 - c0) points from `from` to `to`: outward where the outside is `to`.
        assert_eq!(out(&found(0, 0, 1, 0.0, true)), [2.0, 0.0, 0.0]);
        assert_eq!(out(&found(0, 0, 1, 0.0, false)), [-2.0, 0.0, 0.0]);
        let o = found(0, 12, 3, 0.0, false).opening(7, 9);
        assert_eq!((o.corner, o.room, o.place, o.tag), ([0.0; 3], 0x1a3, 7, 9));
        // Two windows of a room across from each other, both facing out; then one of them turned.
        let (east, west) = (found(1, 0, 1, 5.0, true), found(2, 0, 1, -5.0, false));
        assert_eq!(against_centre(&[east, west]), 0);
        assert_eq!(against_centre(&[east, found(2, 0, 1, -5.0, true)]), 1);
        assert_eq!(against_centre(&[east]), 0, "one alone tells nothing");
    }

    #[test]
    fn openings_take_an_enabled_portal_s_corners() {
        let want = found(0, 0, 1, 5.0, true).corners;
        let portal = |state: u8, flags: u32, c: &[[f32; 3]; 4]| {
            let mut p = vec![0u8; 0x80];
            for (k, row) in c.iter().enumerate() {
                for (i, v) in row.iter().enumerate() {
                    p[0x10 + 16 * k + 4 * i..0x14 + 16 * k + 4 * i].copy_from_slice(&v.to_le_bytes());
                }
            }
            p[0x2c..0x30].copy_from_slice(&flags.to_le_bytes());
            p[0x7c] = state;
            p
        };
        assert_eq!(corners(&portal(0x04, 0, &want)), Some(want));
        assert_eq!(corners(&portal(0x1f, 8, &want)), Some(want), "the other bits do not matter");
        assert_eq!(corners(&portal(0x00, 0, &want)), None, "not enabled");
        assert_eq!(corners(&portal(0x24, 0, &want)), None, "one of the bits the title refuses");
        assert_eq!(corners(&portal(0x04, 1, &want)), None, "refused by its flags");
        let mut bad = want;
        bad[2][1] = f32::NAN;
        assert_eq!(corners(&portal(0x04, 0, &bad)), None);
        assert_eq!(corners(&portal(0x04, 0, &[[1.0; 3]; 4])), None, "no area");
    }

    #[test]
    fn openings_keep_the_nearest() {
        // Instances 3 and 131 share their number: the nearer alone, all its openings.
        let all = vec![found(1, 131, 1, 50.0, true), found(2, 3, 1, 20.0, true), found(3, 3, 2, 90.0, true), found(4, 4, 1, 10.0, true)];
        let at = |kept: &[Found]| kept.iter().map(|f| f.at).collect::<Vec<_>>();
        assert_eq!(at(&keep(all.clone(), [0.0; 3])), [4, 2, 3]);
        assert_eq!(at(&keep(all, [60.0, 0.0, 0.0])), [1, 4]);
        let many = (0..40).map(|k| found(k, 0, 1, 40.0 - k as f32, true)).collect();
        let kept = keep(many, [0.0; 3]);
        assert_eq!((kept.len(), kept[0].at, kept[31].at), (32, 39, 8));
    }

    #[test]
    fn openings_places_are_kept_and_taken() {
        let (a, b, c) = (found(1, 0, 1, 0.0, true), found(2, 0, 1, 1.0, true), found(3, 0, 1, 2.0, true));
        let mut places = Places::new();
        assert_eq!(places.take(&[a, b]), [(0, 1), (1, 1)]);
        assert_eq!(places.take(&[b, a]), [(1, 1), (0, 1)], "the order does not matter");
        assert_eq!(places.take(&[c, b]), [(2, 1), (1, 1)], "an unused place first");
        assert_eq!(places.take(&[a, b, c]), [(0, 1), (1, 1), (2, 1)], "back in its own");
        // Another portal at the same address: not the one whose place it was.
        let moved = found(1, 0, 1, 7.0, true);
        assert_eq!(places.take(&[moved, b, c]), [(3, 1), (1, 1), (2, 1)]);
        // All places used once: a place not kept is given away, its tag one more.
        let many: Vec<Found> = (10..42).map(|k| found(k, 0, 1, k as f32, true)).collect();
        let mut got = places.take(&many);
        got.sort_unstable();
        assert_eq!(got.iter().map(|g| g.0).collect::<Vec<_>>(), (0..32).collect::<Vec<u32>>());
        assert_eq!(got.iter().filter(|g| g.1 == 2).count(), 4, "{got:?}");
        assert_eq!(got.iter().filter(|g| g.1 == 1).count(), 28);
        assert!(places.take(&[]).is_empty());
    }

    #[test]
    fn openings_after_so_many_seconds() {
        assert_eq!(parse_after(None), Ok(None));
        assert_eq!(parse_after(Some(" ")), Ok(None));
        assert_eq!(parse_after(Some("40")), Ok(Some(40.0)));
        assert_eq!(parse_after(Some(" 2.5 ")), Ok(Some(2.5)));
        for bad in ["-1", "x", "NaN", "inf", "40s"] {
            assert!(parse_after(Some(bad)).is_err_and(|e| e.contains("LARP_NORT_OPENINGS_AFTER")), "{bad}");
        }
        let at = |s: f32| Some(Duration::from_secs_f32(s));
        assert!(used(None, None) && used(None, at(1.0)));
        assert!(!used(Some(40.0), None) && !used(Some(40.0), at(39.9)) && used(Some(40.0), at(40.0)));
    }

    #[test]
    fn openings_line_when_it_is_due() {
        let said = |portals: &[usize], used: bool, any_live: bool| Said { portals: portals.to_vec(), used, any_live };
        let s = Duration::from_secs;
        let none = said(&[], true, false);
        assert!(due(&none, None, 0), "the first");
        assert!(!due(&none, Some((&none, s(99))), 1), "nothing changed");
        assert!(due(&said(&[], true, true), Some((&none, s(1))), 1), "interiors live, no openings in them");
        let (a, b) = (said(&[1], true, true), said(&[2], true, true));
        assert!(!due(&b, Some((&a, Duration::from_millis(500))), 1) && due(&b, Some((&a, s(1))), 1));
        assert!(!due(&b, Some((&a, s(29))), SAY_FIRST) && due(&b, Some((&a, s(30))), SAY_FIRST), "later ones seldom");
        assert!(due(&said(&[2], false, true), Some((&a, s(1))), SAY_FIRST), "the switch at once");
    }

    /// A whole interior in this process's own memory, read as the title's.
    #[test]
    fn openings_are_read_from_the_pool() {
        fn put(b: &mut [u8], at: usize, v: &[u8]) {
            b[at..at + v.len()].copy_from_slice(v);
        }
        // (Boxes of u64: the title's pointers lie on 4 bytes at least.)
        let bytes = |n: usize| vec![0u64; n.div_ceil(8)];
        fn of(v: &mut [u64]) -> &mut [u8] {
            // SAFETY: the words' own bytes.
            unsafe { std::slice::from_raw_parts_mut(v.as_mut_ptr().cast(), 8 * v.len()) }
        }
        let address = |v: &[u64]| (v.as_ptr() as u64).to_le_bytes();
        let want = found(0, 1, 3, 5.0, true);
        let mut portal = bytes(0x80);
        for (k, row) in want.corners.iter().enumerate() {
            for (i, v) in row.iter().enumerate() {
                put(of(&mut portal), 0x10 + 16 * k + 4 * i, &v.to_le_bytes());
            }
        }
        of(&mut portal)[0x7c] = 4;
        // Three definitions: room 3 to the outside, room 3 to room 2, the outside to room 3 but on
        // into another interior.
        let mut defs = bytes(3 * 0x58);
        for (k, (from, to, flags)) in [(3u32, 0u32, 0u32), (3, 2, 0), (0, 3, 2)].into_iter().enumerate() {
            for (o, v) in [(8, from), (0xc, to), (0x10, flags)] {
                put(of(&mut defs), k * 0x58 + o, &v.to_le_bytes());
            }
        }
        let mut table = bytes(0x10);
        put(of(&mut table), 0, &address(&defs));
        put(of(&mut table), 8, &3u16.to_le_bytes());
        let mut model = bytes(0xe8);
        put(of(&mut model), 0xe0, &address(&table));
        let mut portals = bytes(0x20);
        for k in 0..4 {
            put(of(&mut portals), 8 * k, &address(&portal));
        }
        // Two instances, the first not live; the second names four portals for three definitions.
        let stride = 0x1a0usize;
        let mut instances = bytes(2 * stride);
        put(of(&mut instances), stride + 0x20, &address(&model));
        put(of(&mut instances), stride + 0x134, &4u32.to_le_bytes());
        put(of(&mut instances), stride + 0x138, &address(&portals));
        let mut states = bytes(8);
        put(of(&mut states), 4, &0x8000_0000u32.to_le_bytes());
        let mut pool = bytes(0x38);
        put(of(&mut pool), 0, &address(&instances));
        put(of(&mut pool), 8, &(stride as u32).to_le_bytes());
        put(of(&mut pool), 0xc, &2u32.to_le_bytes());
        put(of(&mut pool), 0x28, &address(&states));
        put(of(&mut pool), 0x30, &0x8000_0000u32.to_le_bytes());
        let pointer = address(&pool);
        let base = (pointer.as_ptr() as usize).wrapping_sub(INSTANCES);

        let got = scan(base);
        assert_eq!((got.live, got.differ), (1, 1));
        assert_eq!(got.found, [Found { at: portal.as_ptr() as usize, ..want }]);
        // No pool there: nothing, and no fault.
        let none = [0u8; 8];
        assert_eq!(scan((none.as_ptr() as usize).wrapping_sub(INSTANCES)).found, []);
        let wild = 0x7fff_0000_1234_5670u64.to_le_bytes();
        assert_eq!(scan((wild.as_ptr() as usize).wrapping_sub(INSTANCES)).found, []);
    }
}
