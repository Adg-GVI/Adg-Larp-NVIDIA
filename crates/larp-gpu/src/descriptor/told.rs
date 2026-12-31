//! C3HUNT: what was told of, numbered in the order it was told: the changes of host copies
//! (`super::stage`) and the table entries whose views releases ended (`super::ended_in`), for the
//! heap pass, which asks for what came since its last look (docs/topics/dropit-ports.md "Passes over
//! every slot").
//!
//! The last so many are kept. One that asks for more than are there is told so and has to look at
//! everything, which takes the heap pass a quarter of a second with the submission waiting: the
//! lengths are for what a jump and a change of upscaler tell between two passes. A number is the one
//! before plus 1, so none is stored: a number says where its entry is.

use std::collections::VecDeque;

/// The last `most` of what was told, and the number of the newest (1 the first).
pub(super) struct Told<T> {
    log: VecDeque<T>,
    last: u64,
    most: usize,
}

impl<T: Copy> Told<T> {
    pub(super) const fn new(most: usize) -> Self {
        Told { log: VecDeque::new(), last: 0, most }
    }

    /// `what` is told: its number.
    pub(super) fn tell(&mut self, what: T) -> u64 {
        if self.log.len() == self.most {
            self.log.pop_front();
        }
        self.log.push_back(what);
        self.last += 1;
        self.last
    }

    /// Where those with numbers in `(after, upto]` lie; `None` if they are more than `most`, or no
    /// longer all here.
    fn places(&self, after: u64, upto: u64, most: usize) -> Option<std::ops::Range<usize>> {
        let asked = usize::try_from(upto.saturating_sub(after)).ok().filter(|&n| n <= most)?;
        let from = self.log.len().checked_sub(usize::try_from(self.last.saturating_sub(after)).ok()?)?;
        Some(from..from + asked)
    }

    /// What was told with numbers in `(after, upto]`, in order (`upto` at most the last one's); `None`
    /// if that is more than `most`, or no longer all here.
    pub(super) fn since(&self, after: u64, upto: u64, most: usize) -> Option<Vec<T>> {
        Some(self.log.range(self.places(after, upto, most)?).copied().collect())
    }

    /// Whether `is` holds for one told after `after`; true too if more than `most` came since, or if
    /// they are no longer all here.
    pub(super) fn any_since(&self, after: u64, most: usize, is: impl FnMut(&T) -> bool) -> bool {
        self.places(after, self.last, most).is_none_or(|at| self.log.range(at).any(is))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 200 logs of random lengths against a plain list of all that was told: every ask gives what
    /// the list holds of it, or says that it does not have it all, exactly when it has not.
    #[test]
    fn told_answers_as_a_plain_list_does() {
        let mut seed = 0x9e37_79b9_7f4a_7c15u64;
        let mut next = move |n: u64| {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed % n
        };
        let (mut all, mut none) = (0, 0);
        for _ in 0..200 {
            let most = next(40) as usize + 1;
            let (mut told, mut list) = (Told::new(most), Vec::new());
            for _ in 0..next(200) {
                let what = next(1 << 20);
                list.push(what);
                assert_eq!(told.tell(what), list.len() as u64);
                assert!(told.log.len() <= most);
                let last = list.len() as u64;
                let after = next(last + 1);
                let upto = after + next(last - after + 1);
                // (An asker with less patience than the log is long: as if the log were that short.)
                let patience = if next(2) == 0 { usize::MAX } else { next(60) as usize };
                let there = |upto: u64| (last - after) as usize <= most && (upto - after) as usize <= patience;
                let want = there(upto).then(|| list[after as usize..upto as usize].to_vec());
                assert_eq!(told.since(after, upto, patience), want, "({after}, {upto}] of {last}, {most} kept, {patience} at most");
                let odd = |w: &u64| w % 7 == 0;
                assert_eq!(told.any_since(after, patience, odd), !there(last) || list[after as usize..].iter().any(odd));
                *if there(upto) { &mut all } else { &mut none } += 1;
            }
        }
        assert!(all > 2000 && none > 2000, "{all} {none}");
    }
}
