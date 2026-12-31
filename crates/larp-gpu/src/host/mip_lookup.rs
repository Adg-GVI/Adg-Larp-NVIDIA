//! C3HUNT: index a large mip drain by the identity the linear search uses.
//! See docs/topics/core3-sixty-line.md "The tail line".
use std::collections::HashMap;
use std::sync::Arc;

// C3HUNT: the route's large texture bursts in 115 spend less time in
// lookup with this bound. Keep small lists linear and bound the allocation.
const MIN_OPS: usize = 512;
const MAX_OPS: usize = 16_384;

#[cfg(any(feature = "monitors", test))]
fn selected(text: &str, pass: u32) -> bool {
    let field = match text.strip_prefix("passes:") {
        None => text,
        Some(s) => pass.checked_sub(1).and_then(|i| s.split(',').nth(i as usize)).unwrap_or(""),
    };
    field.trim() == "1"
}

#[cfg(feature = "monitors")]
fn enabled() -> bool {
    static MODE: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    let mode = MODE.get_or_init(|| std::env::var("LARP_MIP_BATCH").unwrap_or_default());
    mode.is_empty() || selected(mode, crate::sixty::bench_pass_now())
}

#[cfg(not(feature = "monitors"))]
const fn enabled() -> bool {
    true
}

/// One per submission. Seen owns the textures until the drain ends, so
/// their addresses cannot be reused while any key is consulted.
pub(super) struct Index(Option<HashMap<usize, usize>>);

impl Index {
    #[inline]
    pub(super) fn new(ops: usize) -> Self {
        if !(MIN_OPS..=MAX_OPS).contains(&ops) || !enabled() {
            return Self(None);
        }
        Self::allocate(ops)
    }

    fn allocate(ops: usize) -> Self {
        // A copy looks up two textures. An upload or a show looks up one.
        let mut keys = HashMap::new();
        if keys.try_reserve(ops * 2).is_err() {
            return Self(None);
        }
        Self(Some(keys))
    }

    #[cfg(any(feature = "monitors", test))]
    pub(super) fn active(&self) -> bool {
        self.0.is_some()
    }

    #[cfg(any(feature = "monitors", test))]
    pub(super) fn verified<T, S>(&self, seen: &[S], owner: impl Fn(&S) -> &Arc<T>) -> bool {
        self.0.as_ref().is_none_or(|keys| {
            keys.len() == seen.len()
                && seen.iter().enumerate().all(|(i, s)| keys.get(&(Arc::as_ptr(owner(s)) as usize)) == Some(&i))
        })
    }

    #[inline]
    pub(super) fn find<T, S>(
        &mut self, seen: &[S], hosted: &Arc<T>, owner: impl Fn(&S) -> &Arc<T>,
    ) -> Option<usize> {
        let linear = || seen.iter().position(|s| Arc::ptr_eq(owner(s), hosted));
        let Some(keys) = self.0.as_ref() else { return linear() };
        if keys.len() == seen.len() {
            let &i = keys.get(&(Arc::as_ptr(hosted) as usize))?;
            if seen.get(i).is_some_and(|s| Arc::ptr_eq(owner(s), hosted)) {
                return Some(i);
            }
        }
        self.0 = None;
        linear()
    }

    /// Only after a successful creation and append to Seen. Failures are retried.
    #[inline]
    pub(super) fn added<T>(&mut self, hosted: &Arc<T>, position: usize) {
        if let Some(keys) = &mut self.0
            && (position != keys.len() || keys.insert(Arc::as_ptr(hosted) as usize, position).is_some())
        {
            self.0 = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pass_selection_and_limits() {
        let s = "passes:0,1,1,0";
        assert_eq!([0, 1, 2, 3, 4, 5].map(|p| selected(s, p)), [false, false, true, true, false, false]);
        assert!(selected("1", 0));
        assert!(!selected("2", 1));
        assert!(!Index::new(MIN_OPS - 1).active());
        assert!(!Index::new(MAX_OPS + 1).active());
        #[cfg(not(feature = "monitors"))]
        for n in [MIN_OPS, MAX_OPS] {
            assert!(Index::new(n).active());
        }
    }

    #[test]
    fn retry_identity_order_and_states_equal_the_linear_search() {
        // Equal contents, distinct allocations, repeated references and
        // failed initial resolutions. Stand in for a seen texture's state
        // with the last access number, so each transition has a predecessor.
        let pool: Vec<_> = (0..1601).map(|_| Arc::new(1u8)).collect();
        for ops in [MIN_OPS, 3206, MAX_OPS] {
            let mut keys = Index::allocate(ops);
            let mut seen: Vec<(Arc<u8>, usize)> = Vec::new();
            let mut previous = vec![None; pool.len()];
            for step in 1..=ops * 2 {
                let id = (step * 1511) % pool.len();
                let hosted = pool[id].clone();
                let got = keys.find(&seen, &hosted, |s| &s.0);
                assert_eq!(got, seen.iter().position(|s| Arc::ptr_eq(&s.0, &hosted)));
                assert_eq!(got.map(|i| seen[i].1), previous[id]);
                if let Some(i) = got {
                    seen[i].1 = step;
                } else {
                    if step % 7 == 0 { continue; }
                    seen.push((hosted.clone(), step));
                    keys.added(&hosted, seen.len() - 1);
                }
                previous[id] = Some(step);
            }
            assert!(keys.active());
            assert!(keys.verified(&seen, |s| &s.0));
            assert_eq!(keys.0.unwrap().len(), seen.len());
        }
    }

    #[test]
    fn disagreement_returns_the_original_answer_and_disables_the_index() {
        let seen = [Arc::new(1), Arc::new(1)];
        for bad in [0, usize::MAX] {
            let mut keys = Index::allocate(MIN_OPS);
            keys.added(&seen[0], 0);
            keys.added(&seen[1], 1);
            keys.0.as_mut().unwrap().insert(Arc::as_ptr(&seen[1]) as usize, bad);
            assert!(!keys.verified(&seen, |s| s));
            assert_eq!(keys.find(&seen, &seen[1], |s| s), Some(1));
            assert!(!keys.active());
        }
        let mut short = Index::allocate(MIN_OPS);
        assert_eq!(short.find(&seen, &seen[0], |s| s), Some(0));
        assert!(!short.active());
    }
}
