//! CGBJ C3BV: a global on cache lines of its own.
//!
//! The recording threads and the title's job workers ask some globals at every
//! bind, draw and announcement (the cuts on now, the fed heap's range) that
//! change once a second or never. The linker lays globals side by side, so each
//! shared its line with counters that all threads write, and every write took
//! the line from the readers: 2.65 ms of threads' time a frame at the loads of
//! the cuts alone, 7 at the globals below (run c3bv3, its places; docs/topics/
//! bv-ports.md "Globals apart").

/// `T` alone on its lines: 128 bytes, since the processors fetch lines in
/// pairs. Used as the `T` it holds.
#[repr(align(128))]
pub(crate) struct Apart<T>(pub T);

impl<T> std::ops::Deref for Apart<T> {
    type Target = T;
    #[inline(always)]
    fn deref(&self) -> &T {
        &self.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU8, AtomicU64, Ordering::Relaxed};

    #[test]
    fn two_beside_each_other_share_no_line() {
        static TWO: [Apart<AtomicU8>; 2] = [const { Apart(AtomicU8::new(0)) }; 2];
        static ONE: Apart<AtomicU64> = Apart(AtomicU64::new(3));
        assert_eq!(std::ptr::from_ref(&TWO[1]) as usize - std::ptr::from_ref(&TWO[0]) as usize, 128);
        assert_eq!(std::ptr::from_ref(&ONE) as usize % 128, 0);
        assert_eq!(ONE.fetch_add(1, Relaxed) + u64::from(TWO[0].load(Relaxed)), 3);
    }
}
