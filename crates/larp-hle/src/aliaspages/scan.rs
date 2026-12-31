//! C3HUNT: FUN_142473e20 compares each page number as a full qword at
//! 0x14247425d. Each left row is reused for every later resource.

pub(super) struct Index(Pages);

enum Pages {
    Empty,
    Run { first: u64, span: u64 },
    Bits { first: u64, words: Vec<u64> },
    Sparse(Vec<u64>),
}

impl Index {
    pub(super) fn new(left: &[u64]) -> Self {
        let Some((&first, rest)) = left.split_first() else { return Self(Pages::Empty) };
        let (mut lo, mut hi) = (first, first);
        // The title normally assigns successive free pages. Extending an
        // interval by one in either direction keeps it full, even with
        // duplicate entries. A gap requires an exact membership index.
        let mut full = true;
        for &page in rest {
            if page < lo {
                full &= lo - page == 1;
                lo = page;
            } else if page > hi {
                full &= page - hi == 1;
                hi = page;
            }
        }
        let span = hi - lo;
        if full {
            return Self(Pages::Run { first: lo, span });
        }
        // Up to 8 KiB regardless of the starting page. For scattered
        // pages storage is bounded by the row (size in bytes >> 16,
        // at most 65,535 entries), never by the largest page number.
        if span <= u64::from(u16::MAX) {
            let mut words = vec![0u64; (span as usize >> 6) + 1];
            for &page in left {
                let bit = (page - lo) as usize;
                words[bit >> 6] |= 1u64 << (bit & 63);
            }
            Self(Pages::Bits { first: lo, words })
        } else {
            let mut sorted = left.to_vec();
            sorted.sort_unstable();
            sorted.dedup();
            Self(Pages::Sparse(sorted))
        }
    }

    pub(super) fn intersects(&self, right: &[u64]) -> bool {
        match &self.0 {
            Pages::Empty => false,
            Pages::Run { first, span } => right.iter().any(|&page| page.wrapping_sub(*first) <= *span),
            Pages::Bits { first, words } => right.iter().any(|&page| {
                let bit = page.wrapping_sub(*first);
                let word = bit >> 6;
                // Check the whole offset before narrowing it on 32-bit hosts.
                page >= *first && word < words.len() as u64 && words[word as usize] & (1u64 << (bit & 63)) != 0
            }),
            Pages::Sparse(sorted) => right.iter().any(|page| sorted.binary_search(page).is_ok()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_the_title_scan_in_both_orders() {
        let high = 1u64 << 32;
        let rows: &[&[u64]] = &[
            &[],
            &[0],
            &[u64::MAX],
            &[high],
            &[7, 6, 8, 8, 7, 5],
            &[high + 7, high + 8, high + 9],
            &[0, 63, 64, 128, 128, 65535],
            &[high + 2, high + 63, high + 64, high + 128],
            &[u64::MAX - 63, u64::MAX],
            &[0, u64::MAX, high + 2, 0],
            &[1, 62, 65, 127, 129, 65534, 65536],
            &[9, 10, 11, 6],
        ];
        for &left in rows {
            let index = Index::new(left);
            for &right in rows {
                let expected = left.iter().any(|page| right.contains(page));
                assert_eq!(index.intersects(right), expected, "{left:?} vs {right:?}");
            }
        }
    }

    #[test]
    fn longest_rows_match_only_at_the_last_page() {
        let n = usize::from(u16::MAX);
        let mut right = vec![0; n];
        for stride in [1u64, 2, 1 << 32] {
            let left: Vec<_> = (0..n).map(|i| u64::MAX - i as u64 * stride).collect();
            let index = Index::new(&left);
            right[n - 1] = left[n - 1] - 1;
            assert!(!index.intersects(&right));
            right[n - 1] = left[n - 1];
            assert!(index.intersects(&right));
        }
    }
}
