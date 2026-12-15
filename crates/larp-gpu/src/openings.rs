//! CGBJ C3NORT: the openings of the title's rooms to the outside, for b48d48f8304e5bd3's missed rays
//! (`docs/topics/ray-tracing-off.md` "Indoors"). `larp-hle` finds them in the title's interior
//! instances ([`set`]); a bind of a replacement whose `.inputs` file has the line `openings` gets
//! them as they are then, relative to the camera, at `t244 space1` (`crate::shader_replace::SLOT_OPENINGS`,
//! the layout: `shaders/replace-nort/openings.hlsli`), and behind them the bind's number, the camera's
//! place and whether it has just jumped, for the rooms' cells (`shaders/replace-nort/roomcells.hlsli`).

use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::sync::{Mutex, MutexGuard, OnceLock};

use windows::Win32::Graphics::Direct3D12::ID3D12Resource;

/// The most openings handed over (openings.hlsli `NORT_OPENINGS`).
pub const MOST: usize = 32;
/// What a full list takes: its count on 16 bytes, then 48 bytes an opening.
const BYTES: usize = 16 + 48 * MOST;
/// Behind the list, for the rooms' cells (roomcells.hlsli `RC_TAIL_AT`): the bind's number, the frames still held
/// after a cut, those still held after a far cut, 1 where there is an origin; the origin in the world's metres, 0.
const TAIL: usize = 32;
/// The origin moving this far (m) from one bind to the next is a cut: at 30 binds a second 15 m/s, over any walk.
const JUMP: f32 = 0.5;
/// Binds whose light is not kept from a cut on: the last frame's picture is another view's.
const HOLD: u32 = 4;
/// The origin moving this far (m) from one bind to the next is a far cut: another place. A quick turn of the camera
/// about him (it orbits him a few metres off) moves it 0.5-3.5 m a bind and is not one: the last frame's places are
/// still this view's, as the motion vectors say. Only a far cut stops 34fb's seed (C3NORT ghost59; c3nort59play: 21
/// cuts in an indoor play with no scene cut, the seed held on each).
const FAR: f32 = 4.0;
/// The buffer's slots, one a bind in turn. b48d48f8304e5bd3 is bound about once a frame,
/// 06bb6e728c7c99bf (C3NORT round 78) about three times, b58eb3ca6ee46427 (icroom) and 3592426e3e9142d8 (r85,
/// iproom: the list alone, camera-relative) once or twice each,
/// so a slot is written again some ten frames later, long after the card has read it.
const SLOTS: u64 = 64;
/// The program whose binds number the tail (roomcells.hlsli `rc_frame`: the bind's number, whose
/// parity picks the cells' banks, and the holds after a cut, counted in its binds), about once a
/// frame. Another reader of the openings (06bb6e728c7c99bf since C3NORT round 78, three binds a
/// frame, which reads no tail; b58eb3ca6ee46427, icroom, which reads the origin) gets the list and a tail
/// with only the origin ([`origin_tail`]): its binds stepping the number would put every one of b48d's binds
/// on one bank and cut its holds short.
pub(crate) const NUMBERS_THE_TAIL: &str = "b48d48f8304e5bd3";
const STRIDE: usize = 2048;

/// An opening, a parallelogram in the world's metres.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Opening {
    pub corner: [f32; 3],
    /// The two edges from the corner: cross(edges[0], edges[1]) points out of the room.
    pub edges: [[f32; 3]; 2],
    /// The room's number as the title's shaders have it.
    pub room: u32,
    /// Its place in the counters' buffer (below [`MOST`]), and the tag that says whose the place is
    /// (never 0: what an empty buffer holds).
    pub place: u32,
    pub tag: u32,
}

static LIST: Mutex<Vec<Opening>> = Mutex::new(Vec::new());
/// The address of the title's view origin, 0 until [`origin_at`].
static ORIGIN: AtomicUsize = AtomicUsize::new(0);

fn list() -> MutexGuard<'static, Vec<Opening>> {
    LIST.lock().unwrap_or_else(|e| e.into_inner())
}

/// Where the title keeps its view origin: 16 bytes, on 16, inside its image (the caller checked):
/// x, y, z, then two 16-bit numbers of 32 m tiles.
pub fn origin_at(at: usize) {
    ORIGIN.store(at, Relaxed);
}

/// The openings from now on (the first [`MOST`] count).
pub fn set(new: Vec<Opening>) {
    *list() = new;
}

/// The title's view origin in the world's metres, once [`origin_at`] has said where it is.
pub fn origin() -> Option<[f32; 3]> {
    let at = ORIGIN.load(Relaxed);
    if at == 0 {
        return None;
    }
    // SAFETY: 16 aligned bytes inside the title's mapped image (`origin_at`), read only.
    Some(world(unsafe { (at as *const [u32; 4]).read_volatile() }))
}

/// The origin's words as the title's 0x144f2b0e0 takes them: the tiles times 32 m added to x and y.
fn world(w: [u32; 4]) -> [f32; 3] {
    let tiles = |v: u32| f32::from(v as u16 as i16) * 32.0;
    [f32::from_bits(w[0]) + tiles(w[3]), f32::from_bits(w[1]) + tiles(w[3] >> 16), f32::from_bits(w[2])]
}

/// What the binds before left for the next one's tail.
#[derive(Clone, Copy)]
struct Seen {
    n: u32,
    origin: Option<[f32; 3]>,
    hold: u32,
    jumps: u32,
    far: u32,
    fars: u32,
}

impl Seen {
    const NONE: Seen = Seen { n: 0, origin: None, hold: 0, jumps: 0, far: 0, fars: 0 };
}

/// The tail of a bind with the origin at `now`.
fn step(seen: &mut Seen, now: Option<[f32; 3]>) -> [u8; TAIL] {
    seen.n = seen.n.wrapping_add(1) & 0xff_ffff;
    let (cut, far) = match (seen.origin, now) {
        (Some(a), Some(b)) => {
            let d = (0..3).map(|k| (a[k] - b[k]).powi(2)).sum::<f32>();
            (d > JUMP * JUMP, d > FAR * FAR)
        }
        // The first origin: what was before it is not known.
        (None, Some(_)) => (true, true),
        _ => (false, false),
    };
    seen.jumps += u32::from(cut && seen.origin.is_some());
    seen.fars += u32::from(far && seen.origin.is_some());
    seen.hold = if cut { HOLD } else { seen.hold.saturating_sub(1) };
    seen.far = if far { HOLD } else { seen.far.saturating_sub(1) };
    seen.origin = now;
    let o = now.unwrap_or_default();
    let words = [seen.n, seen.hold, seen.far, u32::from(now.is_some()), o[0].to_bits(), o[1].to_bits(), o[2].to_bits(), 0];
    let mut out = [0u8; TAIL];
    for (to, w) in out.chunks_exact_mut(4).zip(words) {
        to.copy_from_slice(&w.to_le_bytes());
    }
    out
}

/// The buffer the card reads: mapped for the process's life.
struct Ring {
    gpu: u64,
    data: usize,
    _buffer: ID3D12Resource,
}

// SAFETY: a D3D12 object is free-threaded; the mapping lives as long and is written under WRITTEN.
unsafe impl Send for Ring {}
// SAFETY: as above.
unsafe impl Sync for Ring {}

static RING: OnceLock<Option<Ring>> = OnceLock::new();
/// How many binds there were, and what they left for the next one's tail.
static WRITTEN: Mutex<(u64, Seen)> = Mutex::new((0, Seen::NONE));

/// The camera's cuts since the start, as the tails had them.
pub(crate) fn jumps() -> u32 {
    WRITTEN.lock().unwrap_or_else(|e| e.into_inner()).1.jumps
}

/// Of those, the far ones ([`FAR`]), as the tails had them.
pub(crate) fn far_jumps() -> u32 {
    WRITTEN.lock().unwrap_or_else(|e| e.into_inner()).1.fars
}

/// The tail of a bind that does not number it: no number and no holds, only the origin where there is
/// one (word 3 and words 4-6, as [`step`] has them). C3NORT icroom: b58eb3ca6ee46427 places its
/// camera-relative probes in the world by it (`shaders/replace-nort/icroom.hlsli` `ICR_TAIL_AT`); 06bb6e728c7c99bf
/// reads no tail.
fn origin_tail(now: Option<[f32; 3]>) -> [u8; TAIL] {
    let o = now.unwrap_or_default();
    let words = [0, 0, 0, u32::from(now.is_some()), o[0].to_bits(), o[1].to_bits(), o[2].to_bits(), 0];
    let mut out = [0u8; TAIL];
    for (to, w) in out.chunks_exact_mut(4).zip(words) {
        to.copy_from_slice(&w.to_le_bytes());
    }
    out
}

/// The card's address of the openings as they are now, written for each bind (a slot a frame would
/// give the origin of the bind before where two fall on one value of the frame's counter, which
/// need not go up in step with this thread); `None` without a buffer. `numbered`: the bind is
/// [`NUMBERS_THE_TAIL`]'s, which steps the tail; any other's tail holds only the origin ([`origin_tail`])
/// and steps nothing.
pub(crate) fn address(numbered: bool) -> Option<u64> {
    let ring = RING
        .get_or_init(|| {
            let size = SLOTS * STRIDE as u64;
            let (buffer, data) = crate::host::host()?.upload_buffer(crate::hostmem::Pool::Bind, size)?;
            crate::host::name(&buffer, || "the rooms' openings (t244 space1)".into());
            // SAFETY: a live buffer.
            let gpu = unsafe { buffer.GetGPUVirtualAddress() };
            Some(Ring { gpu, data: data as usize, _buffer: buffer })
        })
        .as_ref()?;
    let mut written = WRITTEN.lock().unwrap_or_else(|e| e.into_inner());
    let slot = (written.0 % SLOTS) as usize * STRIDE;
    written.0 += 1;
    let now = origin();
    let bytes = now.map_or([0; BYTES], |o| pack(&list(), o));
    let tail = if numbered { step(&mut written.1, now) } else { origin_tail(now) };
    const { assert!(BYTES + TAIL <= STRIDE) };
    // SAFETY: the mapping holds SLOTS slots of STRIDE bytes, each at least BYTES + TAIL.
    unsafe {
        let to = (ring.data + slot) as *mut u8;
        std::ptr::copy_nonoverlapping(bytes.as_ptr(), to, BYTES);
        std::ptr::copy_nonoverlapping(tail.as_ptr(), to.add(BYTES), TAIL);
    }
    Some(ring.gpu + slot as u64)
}

/// The list as openings.hlsli reads it, relative to the origin `o`.
pub(crate) fn pack(list: &[Opening], o: [f32; 3]) -> [u8; BYTES] {
    let mut out = [0u8; BYTES];
    let n = list.len().min(MOST);
    out[..4].copy_from_slice(&(n as u32).to_le_bytes());
    for (k, p) in list[..n].iter().enumerate() {
        let corner = [p.corner[0] - o[0], p.corner[1] - o[1], p.corner[2] - o[2]];
        for (r, (v, w)) in [(corner, p.room), (p.edges[0], p.tag), (p.edges[1], p.place)].into_iter().enumerate() {
            let words = [v[0].to_bits(), v[1].to_bits(), v[2].to_bits(), w];
            for (i, word) in words.into_iter().enumerate() {
                let at = 16 + 48 * k + 16 * r + 4 * i;
                out[at..at + 4].copy_from_slice(&word.to_le_bytes());
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn openings_origin_adds_its_tiles() {
        let words = |x: i16, y: i16| [1.5f32.to_bits(), (-2.0f32).to_bits(), 30.25f32.to_bits(), u32::from(x as u16) | (u32::from(y as u16) << 16)];
        assert_eq!(world(words(0, 0)), [1.5, -2.0, 30.25]);
        assert_eq!(world(words(3, 100)), [97.5, 3198.0, 30.25]);
        // Tiles west and south of the world's middle.
        assert_eq!(world(words(-1, -200)), [-30.5, -6402.0, 30.25]);
    }

    #[test]
    fn openings_are_packed_as_the_shader_reads_them() {
        let opening = |k: u32| Opening {
            corner: [10.0 + k as f32, 20.0, 30.0],
            edges: [[2.0, 0.0, 0.0], [0.0, 0.0, 1.0]],
            room: 0x1a3 + k,
            place: 31 - k,
            tag: 5 + k,
        };
        let word = |b: &[u8], at: usize| u32::from_le_bytes(b[at..at + 4].try_into().expect("4 bytes"));
        let float = |b: &[u8], at: usize| f32::from_bits(word(b, at));
        let b = pack(&[opening(0), opening(1)], [9.0, 22.0, 30.0]);
        assert_eq!(word(&b, 0), 2);
        assert_eq!([float(&b, 16), float(&b, 20), float(&b, 24)], [1.0, -2.0, 0.0], "relative to the origin");
        assert_eq!([word(&b, 28), word(&b, 44), word(&b, 60)], [0x1a3, 5, 31], "room, tag, place");
        assert_eq!([float(&b, 32), float(&b, 56)], [2.0, 1.0], "the edges as they are");
        assert_eq!([word(&b, 76), word(&b, 92), word(&b, 108)], [0x1a4, 6, 30], "the second");
        assert!(b[112..].iter().all(|v| *v == 0));
        assert!(pack(&[], [1.0; 3]).iter().all(|v| *v == 0));
        // More than fit: the first 32.
        let many: Vec<Opening> = (0..33).map(|_| opening(0)).collect();
        let b = pack(&many, [0.0; 3]);
        assert_eq!((word(&b, 0), word(&b, 16 + 48 * 31 + 12)), (32, 0x1a3));
        const { assert!(BYTES <= STRIDE) };
    }

    #[test]
    fn openings_tail_holds_after_a_cut() {
        let word = |b: &[u8], k: usize| u32::from_le_bytes(b[4 * k..4 * k + 4].try_into().expect("4 bytes"));
        let mut s = Seen::NONE;
        let a = step(&mut s, None);
        assert_eq!((word(&a, 0), word(&a, 1), word(&a, 3)), (1, 0, 0), "no origin yet");
        let walk = |x: f32| Some([-5000.0 + x, 20.0, 1.5]);
        let holds: Vec<[u32; 2]> = (0..6)
            .map(|k| {
                let t = step(&mut s, walk(0.1 * k as f32));
                [word(&t, 1), word(&t, 2)]
            })
            .collect();
        assert_eq!(holds, [[4, 4], [3, 3], [2, 2], [1, 1], [0, 0], [0, 0]], "the first place is held as a far cut, a walk is not");
        assert_eq!(s.jumps, 0);
        // 3.5 m in one bind: a cut for the cells (word 1), not a far one (word 2): a quick turn of the camera about him.
        let b = step(&mut s, walk(4.0));
        assert_eq!((word(&b, 0), word(&b, 1), word(&b, 2), word(&b, 3), f32::from_bits(word(&b, 4))), (8, 4, 0, 1, -4996.0));
        assert_eq!((s.jumps, s.fars), (1, 0));
        let holds: Vec<u32> = (0..4).map(|_| word(&step(&mut s, walk(4.0)), 1)).collect();
        assert_eq!(holds, [3, 2, 1, 0]);
        // 6 m: a far cut, both held.
        let c = step(&mut s, walk(10.0));
        assert_eq!((word(&c, 1), word(&c, 2)), (4, 4));
        assert_eq!((s.jumps, s.fars), (2, 1));
        let holds: Vec<u32> = (0..4).map(|_| word(&step(&mut s, walk(10.0)), 2)).collect();
        assert_eq!(holds, [3, 2, 1, 0]);
        s.n = 0xff_ffff;
        assert_eq!(word(&step(&mut s, walk(4.0)), 0), 0, "24 bits");
        let set = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..").join("shaders").join("replace-nort");
        let include = std::fs::read_to_string(set.join("roomcells.hlsli")).expect("the include");
        assert!(include.contains(&format!("#define RC_TAIL_AT {BYTES}u ")));
        // C3NORT icroom: a tail that is not numbered holds the origin alone, where icroom.hlsli reads it.
        let o = origin_tail(walk(2.0));
        assert_eq!((0..4).map(|k| word(&o, k)).collect::<Vec<_>>(), [0, 0, 0, 1]);
        assert_eq!((4..7).map(|k| f32::from_bits(word(&o, k))).collect::<Vec<_>>(), [-4998.0, 20.0, 1.5]);
        assert!(origin_tail(None).iter().all(|b| *b == 0));
        let ic = std::fs::read_to_string(set.join("icroom.hlsli")).expect("icroom.hlsli");
        assert!(ic.contains(&format!("#define ICR_TAIL_AT {BYTES}u ")));
    }

    #[test]
    fn openings_most_is_the_shader_s() {
        let set = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..").join("shaders").join("replace-nort");
        let include = std::fs::read_to_string(set.join("openings.hlsli")).expect("the include");
        assert!(include.contains(&format!("#define NORT_OPENINGS {MOST}u")));
        assert!(include.contains(&format!("register(t{}, space1)", crate::shader_replace::SLOT_OPENINGS)));
    }
}
