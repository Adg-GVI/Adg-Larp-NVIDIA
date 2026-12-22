//! CGBJ C3LMB: what comes in frame by frame along a flight (`LARP_STEPS=<csv>`).
//!
//! The world is seen to sharpen in steps of so many metres while the camera
//! moves. A line a frame says where the title's camera is, where the title
//! streams around (its focus, FUN_144f8c5c0) and with what speed
//! (FUN_140548a60), and how many textures and modules came in since the last
//! one. `probes/steps.py` reads it: how far the focus lies from the camera,
//! in how many frames it stood still, and what comes in by the metre.
//! `docs/topics/lmb-ports.md` "Steps along the way".

use std::io::Write;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::sync::{Mutex, OnceLock};
use std::time::Instant;

/// The title's focus: 0 the player, 1 an entity, 2 a place; the place and its speed, four floats each.
const FOCUS: usize = 0xAB5_6F20;
const FOCUS_AT: usize = FOCUS + 0x10;
const FOCUS_SPEED: usize = FOCUS + 0x20;
/// The camera the title draws from (the last row of its matrix, FUN_144f2b0e0): three floats, then two i16 of [`CELL`]
/// metres for x and y.
const CAMERA_AT: usize = 0xA02_CF70;
const CELL: f32 = 32.0;

/// Textures new, raised, let go; modules loaded. Since the start.
static CAME: [AtomicU64; 4] = [const { AtomicU64::new(0) }; 4];
pub(crate) const NEW: usize = 0;
pub(crate) const RAISED: usize = 1;
pub(crate) const GONE: usize = 2;
pub(crate) const MADE: usize = 3;

pub(crate) fn add(which: usize, n: u64) {
    CAME[which].fetch_add(n, Relaxed);
}

struct Out {
    to: std::io::BufWriter<std::fs::File>,
    from: Instant,
    frame: u64,
    came: [u64; 4],
}

fn out() -> Option<&'static Mutex<Out>> {
    static OUT: OnceLock<Option<Mutex<Out>>> = OnceLock::new();
    OUT.get_or_init(|| {
        let path = std::env::var("LARP_STEPS").ok().filter(|p| !p.is_empty())?;
        let file = std::fs::File::create(&path).inspect_err(|e| tracing::error!("LARP_STEPS: {path}: {e}")).ok()?;
        let mut to = std::io::BufWriter::new(file);
        let _ = writeln!(to, "utc_ms,ms,frame,focus,fx,fy,fz,vx,vy,vz,x,y,z,new,raised,gone,made");
        Some(Mutex::new(Out { to, from: Instant::now(), frame: 0, came: [0; 4] }))
    })
    .as_ref()
}

/// A place as the title packs it: metres in its cell, and the cell.
fn place(at: [f32; 3], cell: [i16; 2]) -> [f32; 3] {
    [at[0] + f32::from(cell[0]) * CELL, at[1] + f32::from(cell[1]) * CELL, at[2]]
}

/// Once a frame, on the title's thread of its settings; `base`: its image.
pub(crate) fn frame(base: usize) {
    let Some(out) = out() else { return };
    // SAFETY: plain data of the title's image, read as its own functions do.
    let (focus, at, speed, camera) = unsafe {
        let three = |a: usize| (a as *const [f32; 3]).read_volatile();
        let camera = place(three(base + CAMERA_AT), ((base + CAMERA_AT + 12) as *const [i16; 2]).read_volatile());
        (((base + FOCUS) as *const u32).read_volatile(), three(base + FOCUS_AT), three(base + FOCUS_SPEED), camera)
    };
    let came: [u64; 4] = std::array::from_fn(|i| CAME[i].load(Relaxed));
    let mut o = out.lock().unwrap_or_else(|e| e.into_inner());
    let d: [u64; 4] = std::array::from_fn(|i| came[i] - o.came[i]);
    o.came = came;
    o.frame += 1;
    let (ms, frame) = (o.from.elapsed().as_millis(), o.frame);
    let utc = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis());
    let v3 = |v: [f32; 3]| format!("{:.2},{:.2},{:.2}", v[0], v[1], v[2]);
    let _ = writeln!(o.to, "{utc},{ms},{frame},{focus},{},{},{},{},{},{},{}", v3(at), v3(speed), v3(camera), d[0], d[1], d[2], d[3]);
    if frame % 32 == 0 {
        let _ = o.to.flush();
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn lmb_a_place_is_its_cell_and_the_metres_in_it() {
        assert_eq!(super::place([4.5, -3.0, 7.0], [-34, 5]), [-1083.5, 157.0, 7.0]);
    }
}
