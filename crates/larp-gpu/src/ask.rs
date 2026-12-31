//! C3LIVE: what a dev build is asked through the live line while the game runs (docs/topics/live.md "The dev build"): a
//! program left out or with other code, the card's time by program, where the threads stand, the memory, a frame's targets.
//! Built with the `monitors` feature alone, so that no release or play build has any of it.

use std::fmt::Write;
use std::path::{Path, PathBuf};

use crate::pipeline::host::HostPipeline;

pub use crate::cardzones::{card_times, take_card_times};
pub use crate::sixty::ask::{sample, threads};

/// A program's hash as the layer writes it: 16 hex digits.
fn hash(word: &str) -> Result<String, String> {
    let word = word.trim().to_ascii_lowercase();
    if word.len() == 16 && word.bytes().all(|b| b.is_ascii_hexdigit()) { Ok(word) } else { Err(format!("{word}: a program is named by 16 hex digits")) }
}

/// Leaves these programs' draws and dispatches out from here on (none: all run again), and how many calls the ones before
/// had taken.
pub fn leave_out(programs: &str) -> Result<u64, String> {
    let hashes = programs.split([',', ' ']).filter(|w| !w.is_empty()).map(hash).collect::<Result<Vec<_>, _>>()?;
    Ok(HostPipeline::live_leave_out(hashes))
}

/// Compiled code from `file` in the place of a program's; no file: its own again.
pub fn put_in_place(stage: &str, program: &str, file: Option<&Path>) -> Result<(), String> {
    let dxil = file.map(|f| std::fs::read(f).map_err(|e| format!("{}: {e}", f.display()))).transpose()?;
    if dxil.as_ref().is_some_and(|d| !d.starts_with(b"DXBC")) {
        return Err("the file is no compiled shader".into());
    }
    HostPipeline::live_put(&hash(program)?, stage, dxil)
}

/// How often a pipeline with other code was set, and how many could not be made.
pub fn put_counts() -> (u64, usize) {
    HostPipeline::live_put_counts()
}

/// C3HUNT: for each program with other code: how often a pipeline with it was set since the last change, how many were refused,
/// how many are being made now, and how often it was bound in a variant, which keeps its own code.
pub fn put_each() -> Vec<(String, [u64; 4])> {
    HostPipeline::live_put_each()
}

/// Program `hash`'s code into `folder`: `<hash>.<stage>.dxil` as the card runs it, `.cdxil` as the title gave it. Its stage.
pub fn save_code(hash: &str, folder: &Path) -> Result<&'static str, String> {
    HostPipeline::live_save(hash, folder)
}

/// Each program met: `stage hash replaced buffers address images threads` (what it can write to), a line each.
pub fn programs() -> String {
    HostPipeline::live_known()
}

/// The next frame whole into `folder`: every operation in `frame-<n>-ops.txt` and each target it writes as a picture. The
/// present it will be of; it is all there once a later one is made.
pub fn dump(folder: PathBuf) -> Result<u64, String> {
    std::fs::create_dir_all(&folder).map_err(|e| format!("{}: {e}", folder.display()))?;
    crate::capture::folder_now(folder);
    Ok(crate::capture::key())
}

/// C3HUNT: the card's committed texture objects by creation and current holder.
pub fn textures() -> Result<String, String> {
    crate::poolheld::textures::snapshot()
}

/// The process's, the PC's and the card's memory, `name bytes` a line; the layer's pools by place.
pub fn memory() -> String {
    let ((there, private), (free, left)) = (crate::hostmem::process_memory(), crate::hostmem::system_memory());
    let mut out = format!("process.working_set {there}\nprocess.committed {private}\npc.free {free}\npc.left_to_commit {left}\n");
    if let Some(f) = crate::cardmem::figures() {
        let _ = write!(out, "card.used {}\ncard.budget {}\ncard.system_budget {}\n", f.used, f.budget, f.system);
    }
    let account = crate::hostmem::now();
    for (place, name) in [(crate::hostmem::Place::Card, "card"), (crate::hostmem::Place::Pc, "pc")] {
        let _ = writeln!(out, "layer.{name} {}", account.total(place));
        for (pool, bytes) in account.largest(place) {
            let _ = writeln!(out, "layer.{name}.{} {bytes}", pool.name().replace([' ', ','], "_"));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_program_is_named_by_its_hash_and_nothing_else() {
        assert_eq!(hash(" 34992F2B65a789a5 ").as_deref(), Ok("34992f2b65a789a5"));
        assert!(hash("34992f2b").is_err() && hash("").is_err() && leave_out("34992f2b65a789a5,x").is_err());
        assert_eq!(leave_out("34992f2b65a789a5, 34992f2b65a789a6"), Ok(0));
        assert!(!HostPipeline::out_now(std::ptr::null_mut()), "no pipeline is none of them");
        assert_eq!(leave_out(""), Ok(0));
        assert!(put_in_place("compute", "34992f2b65a789a5", None).is_ok());
        assert!(put_in_place("compute", "34992f2b65a789a5", Some(Path::new("nothing.dxil"))).is_err());
    }

    /// This test's own thread, busy in a function of its own, is found at work there, and one that sleeps where it waits.
    #[test]
    fn a_busy_thread_is_seen_at_work_and_a_waiting_one_where_it_waits() {
        use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
        static OVER: AtomicBool = AtomicBool::new(false);
        let busy = std::thread::Builder::new().name("live test busy".into()).spawn(|| {
            let mut n = 1u64;
            while !OVER.load(Relaxed) {
                n = std::hint::black_box(n.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1));
            }
            n
        });
        let idle = std::thread::Builder::new().name("live test idle".into()).spawn(|| {
            while !OVER.load(Relaxed) {
                std::thread::sleep(std::time::Duration::from_millis(20));
            }
        });
        let kinds: Vec<String> = threads().lines().filter(|l| l.ends_with("live test idle")).filter_map(|l| l.split(' ').nth(2).map(str::to_owned)).collect();
        assert_eq!(kinds.len(), 1, "{}", threads());
        let text = sample(400, 1_000, &kinds);
        OVER.store(true, Relaxed);
        busy.unwrap().join().unwrap();
        idle.unwrap().join().unwrap();
        let head: Vec<&str> = text.lines().next().unwrap().split(' ').collect();
        assert_eq!((head[0], head[2], head[4], head[8]), ("frames", "hz", "looks", "live"));
        assert!(head[5].parse::<u64>().unwrap() > 50, "{text}");
        let at = |kind: &str| text.lines().filter(|l| l.starts_with(kind)).map(|l| l.rsplit(' ').next().unwrap().parse::<u64>().unwrap()).sum::<u64>();
        let hz: f64 = head[3].parse().unwrap();
        // Of 0.4 s: nearly all of it at work, nearly all of it waiting.
        assert!(at("live_test_busy ") as f64 / hz > 0.2, "{text}");
        assert!(at(&format!("wait:{} ", kinds[0])) as f64 / hz > 0.2, "{text}");
        let memory = memory();
        assert!(memory.lines().all(|l| l.split(' ').count() == 2 && l.split(' ').nth(1).unwrap().parse::<u64>().is_ok()), "{memory}");
    }
}
