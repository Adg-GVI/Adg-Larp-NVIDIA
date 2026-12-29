//! C4STEPS. SPDX-License-Identifier: GPL-3.0-or-later
//! How many workers the title's second job pool has (docs/topics/core3-cpu.md "Two halves").
//!
//! The title makes its four job pools from records in its read-only data, whatever the processor: 8, 5, 1 and 1 workers
//! (`FUN_14221edc0`; `FUN_141ad0d60` makes the room and the threads by the record's count). On a processor of 32 threads those
//! 13 of the first two pools are all that work on the frame's jobs.
//!
//! `LARP_JOB_WORKERS=<5 to 8>` gives the second pool so many. Not more: tables of the title by a worker's number
//! (`FUN_14502fd60`) have 8 places, and the first pool has 8 workers already. Off until a run on such a processor has measured
//! it; on one of 16 threads all are busy with the 13.

use std::ops::RangeInclusive;

/// The build whose offsets these are (BLAKE3 of the original executable).
const BUILD: &str = "b99f876b74d4a77f03af5f878223b27bd647b5c35a79d5decd9f716504239e93";

/// The second pool's record: its highest queue, its workers, their priority.
const RECORD: usize = 0x618_8d40;
const TITLES: [u32; 3] = [6, 5, 2];
const ROOM: RangeInclusive<u32> = 5..=8;

fn bytes(record: [u32; 3]) -> Vec<u8> {
    record.iter().flat_map(|w| w.to_le_bytes()).collect()
}

/// The workers `LARP_JOB_WORKERS` asks for; an error for text that is no count the title has room for.
fn wanted(asked: &str) -> Result<u32, ()> {
    asked.trim().parse().ok().filter(|n| ROOM.contains(n)).ok_or(())
}

/// Puts it in place. Call before the title runs, for the build of the hash given, mapped at `base`.
pub fn install(blake3_hex: &str, base: usize) {
    let Some(asked) = std::env::var("LARP_JOB_WORKERS").ok().filter(|t| !t.trim().is_empty()) else { return };
    let Ok(workers) = wanted(&asked) else {
        tracing::warn!("title patch: LARP_JOB_WORKERS={asked} is not 5 to 8: the second job pool has the title's 5 workers");
        return;
    };
    if blake3_hex != BUILD {
        tracing::warn!("title patch: another build of the title: the second job pool has the title's 5 workers");
        return;
    }
    // SAFETY: the record of this exact image (its hash), mapped at `base`; the title's own bytes are compared, and no title
    // code runs yet.
    match unsafe { larp_loader::callhook::patch_bytes(base + RECORD, &bytes(TITLES), &bytes([TITLES[0], workers, TITLES[2]])) } {
        Ok(()) => tracing::info!("title patch: the second job pool has {workers} workers, 5 in the title (title+{RECORD:#x})"),
        Err(e) => tracing::warn!("title patch: the second job pool has the title's 5 workers: {e}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn c4steps_workers_only_as_many_as_the_title_has_room_for() {
        assert_eq!((wanted("8"), wanted(" 5 ")), (Ok(8), Ok(5)));
        for no in ["4", "9", "8,8", "", "all"] {
            assert_eq!(wanted(no), Err(()));
        }
    }

    #[test]
    fn c4steps_workers_the_record_changes_in_its_count_alone() {
        let mut record = bytes(TITLES);
        assert_eq!(record, [6, 0, 0, 0, 5, 0, 0, 0, 2, 0, 0, 0]);
        // SAFETY: this test's own memory, which no code runs.
        unsafe { larp_loader::callhook::patch_bytes(record.as_mut_ptr() as usize, &bytes(TITLES), &bytes([6, 8, 2])) }.unwrap();
        assert_eq!(record, [6, 0, 0, 0, 8, 0, 0, 0, 2, 0, 0, 0]);
    }
}
