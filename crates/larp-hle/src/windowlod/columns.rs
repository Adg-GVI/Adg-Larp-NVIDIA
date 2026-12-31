//! C3HUNT: the title packs one private copy of the input headers. Its own outputs stay live.
use super::resident::bytes;

pub(crate) type Pack = unsafe extern "C" fn(usize, usize, usize, *mut i32);
pub(crate) const BATCH: usize = 320;

#[repr(C, align(32))]
pub(crate) struct Aligned<T>(pub(crate) T);

pub(crate) fn rebase(header: &mut [u8; 0xe0], start: usize, local: usize) -> Option<()> {
    for j in 0..18 {
        let at = 0x50 + 8 * j;
        let ptr = usize::from_le_bytes(header[at..at + 8].try_into().ok()?);
        let addr = if j == 17 {
            local
        } else if ptr == 0 {
            0
        } else {
            ptr.checked_add(start * if j < 2 { 8 } else { 4 })?
        };
        header[at..at + 8].copy_from_slice(&addr.to_le_bytes());
    }
    Some(())
}

/// SAFETY: a live column job with batch-local radii; no pointer escapes the original call.
pub(crate) unsafe fn issue(
    original: Pack,
    job: usize,
    result: usize,
    source: usize,
    count: *mut i32,
    start: usize,
    radii: &Aligned<[f32; BATCH]>,
    since: Option<std::time::Instant>,
) -> Option<u64> {
    let job_copy = bytes::<0x1f0>(job)?;
    let source_copy = bytes::<0xe0>(source)?;
    let mut local_job = Aligned(job_copy);
    let mut local_source = Aligned(source_copy);
    // FUN_144f45f20 takes precisely these 18 columns. Rebase once to this batch, so
    // its second application with private start=0 is an identity. The real caller
    // still receives its batch-relative indices with its original job untouched.
    local_job.0[0x1ec..].fill(0);
    rebase(&mut local_source.0, start, radii.0.as_ptr() as usize)?;
    let elapsed = since.map_or(0, |time| time.elapsed().as_micros() as u64);
    // SAFETY: on the column path the title consumes only the private headers and
    // borrowed input columns synchronously. All output columns and count are its own.
    unsafe {
        original(
            local_job.0.as_ptr() as usize,
            result,
            local_source.0.as_ptr() as usize,
            count,
        )
    };
    Some(elapsed)
}

#[cfg(test)]
mod tests {
    use super::*;

    unsafe extern "C" fn inspect(job: usize, result: usize, source: usize, count: *mut i32) {
        // SAFETY: this test supplies headers, private local radii, count and result storage.
        unsafe {
            let word = |offset: usize| ((source + offset) as *const usize).read_unaligned();
            let start = ((job + 0x1ec) as *const u32).read_unaligned();
            let first = (word(0xd8) as *const f32).read();
            *(result as *mut [usize; 5]) = [
                job,
                source,
                start as usize,
                word(0x50),
                first.to_bits() as usize,
            ];
            *count = 1;
        }
    }

    #[test]
    fn lodwatch_auto_pack_changes_only_private_headers_and_radius() {
        let mut job = [0u8; 0x1f0];
        let mut source = [0u8; 0xe0];
        let original = [0.25f32; 2 * BATCH];
        let owners = [0usize; 2 * BATCH];
        let mut private = Aligned([0f32; BATCH]);
        private.0[0] = 0.5;
        job[0x1ec..].copy_from_slice(&(BATCH as u32).to_le_bytes());
        source[0x50..0x58].copy_from_slice(&(owners.as_ptr() as usize).to_le_bytes());
        source[0xd8..].copy_from_slice(&(original.as_ptr() as usize).to_le_bytes());
        let copy = (job, source);
        let mut result = [0usize; 5];
        let mut count = 2;
        // SAFETY: all headers and arrays initialized above, private pointers consumed synchronously.
        let ran = unsafe {
            issue(
                inspect,
                job.as_ptr() as usize,
                result.as_mut_ptr() as usize,
                source.as_ptr() as usize,
                &mut count,
                BATCH,
                &private,
                None,
            )
        };
        assert_eq!(ran, Some(0));
        assert_ne!(result[0], job.as_ptr() as usize);
        assert_ne!(result[1], source.as_ptr() as usize);
        assert_eq!(
            &result[2..],
            &[
                0,
                owners[BATCH..].as_ptr() as usize,
                0.5f32.to_bits() as usize
            ]
        );
        assert_eq!(count, 1);
        assert_eq!((job, source), copy);
        assert_eq!(original, [0.25; 2 * BATCH]);
    }
}
