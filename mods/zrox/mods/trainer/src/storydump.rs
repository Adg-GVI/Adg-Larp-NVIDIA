//! The story-state dump (`VICTORY_STORY_DUMP=<folder>`): every running script's statics, written
//! twice in play (30 s and 60 s after the trainer's start), so two runs from two saves can be
//! compared offline for the values the saves differ in (docs/topics/trainer.md "Story-state dump").
//!
//! File `storydump-<k>.bin` in the folder: `SDMP`, u32 version 1, u64 the player's model key,
//! u32 count, then per script: u32 name hash, u32 program hash, u32 thread id, u32 length, the
//! statics' bytes (a word the script freed between reads is written as 0).

use alloc::format;
use alloc::vec::Vec;

use zrox::{Flow, Game, Mod};

use crate::probe::marker;

/// The dumps' times after the trainer's start.
const AT_MS: [u64; 2] = [30_000, 60_000];

/// One dump of every running script's statics, in the file's layout.
pub fn dump(g: &Game<'_>) -> (Vec<u8>, usize) {
    let model = g.player().and_then(|p| p.model()).map_or(0, |m| m.hash());
    let scripts = g.scripts();
    let mut out = Vec::new();
    out.extend_from_slice(b"SDMP");
    out.extend_from_slice(&1u32.to_le_bytes());
    out.extend_from_slice(&model.to_le_bytes());
    let count_at = out.len();
    out.extend_from_slice(&0u32.to_le_bytes());
    let mut n = 0u32;
    for s in &scripts {
        let Some(len) = s.statics_len() else { continue };
        let len = len & !3;
        out.extend_from_slice(&s.name_hash().to_le_bytes());
        out.extend_from_slice(&s.program_hash().unwrap_or(0).to_le_bytes());
        out.extend_from_slice(&s.id().to_le_bytes());
        out.extend_from_slice(&(len as u32).to_le_bytes());
        for off in (0..len).step_by(4) {
            out.extend_from_slice(&s.read_u32(off).unwrap_or(0).to_le_bytes());
        }
        n += 1;
    }
    out[count_at..count_at + 4].copy_from_slice(&n.to_le_bytes());
    (out, n as usize)
}

pub fn register(m: &mut Mod) {
    m.on_start(|g| {
        let Some(dir) = zrox::host::env_var("VICTORY_STORY_DUMP").filter(|d| !d.trim().is_empty()) else { return Ok(()) };
        let started = g.now_ms();
        let mut k = 0usize;
        zrox::log!("storydump: armed, dumps at {:?} ms", AT_MS);
        g.every(500, move |g| {
            if k >= AT_MS.len() {
                return Ok(Flow::Stop);
            }
            if g.now_ms().saturating_sub(started) < AT_MS[k] {
                return Ok(Flow::Continue);
            }
            let (bytes, n) = dump(g);
            let name = format!("storydump-{k}.bin");
            let ok = marker::write(dir.trim(), &name, &bytes);
            let model = g.player().and_then(|p| p.model()).map_or(0, |m| m.hash());
            zrox::log!("storydump: {name} {} scripts, {} bytes, written {ok}, player model {model:#018x}", n, bytes.len());
            k += 1;
            Ok(Flow::Continue)
        });
        Ok(())
    });
}
