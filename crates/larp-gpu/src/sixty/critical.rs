//! CGBJ C3BV: what the thread of an item the frame waits for does in it
//! (`LARP_SIXTY=2`): lighting's and the ray-tracing instances'
//! (`crate::weigh`), one of which is the longest of nearly every frame. The
//! recording threads' own figures (`split_rec`, `hot_rec`) are over all
//! items, 180 ms a frame, where these two are 45.
//! `docs/topics/bv-ports.md`.

use std::collections::HashMap;
use std::sync::Mutex;

use super::{CLASSES, PARKED, function_name};

const ITEMS: usize = 2;
const NAMES: [&str; ITEMS] = ["lighting", "instances"];
/// [`super::SPLIT`]'s classes.
const CLASS_NAMES: [&str; CLASSES] = ["title", "larp", "system", "d3d12", "nvidia", "compiler", "streamline", "other", "parked"];
const SHOWN: usize = 14;

/// Cycles by (item, class, module, function).
static AT: Mutex<Option<HashMap<(u8, u8, u16, u32), u64>>> = Mutex::new(None);

/// A look at the recording thread `tid`: `cycles` more, spent in `key`.
pub(super) fn sampled(tid: u32, class: usize, key: Option<(u16, u32)>, cycles: u64) {
    let Some(item) = super::item_of(tid).and_then(|k| crate::weigh::critical(super::long_key(k))) else { return };
    let (module, function) = key.filter(|_| class != PARKED).unwrap_or((u16::MAX, 0));
    *AT.lock()
        .unwrap_or_else(|e| e.into_inner())
        .get_or_insert_with(HashMap::new)
        .entry((item as u8, class as u8, module, function))
        .or_default() += cycles;
}

/// Every 5 s, ms a frame; `ms_of`: cycles as that.
pub(super) fn line(names: &[String], ms_of: impl Fn(u64) -> f64) {
    let at = AT.lock().unwrap_or_else(|e| e.into_inner()).take().unwrap_or_default();
    if at.is_empty() {
        return;
    }
    for (i, name) in NAMES.iter().enumerate() {
        let mut classes = [0u64; CLASSES];
        let mut mine: Vec<((u16, u32), u64)> = Vec::new();
        for (&(item, class, module, function), &cycles) in &at {
            if usize::from(item) == i {
                classes[usize::from(class)] += cycles;
                if usize::from(class) != PARKED {
                    mine.push(((module, function), cycles));
                }
            }
        }
        mine.sort_unstable_by_key(|m| std::cmp::Reverse(m.1));
        let split: Vec<String> =
            classes.iter().zip(CLASS_NAMES).filter(|(c, _)| **c > 0).map(|(&c, n)| format!("{n}={:.1}", ms_of(c))).collect();
        let hot: Vec<String> = mine
            .iter()
            .take(SHOWN)
            .map(|&((module, function), c)| format!("{}:{:.2}", function_name(names, module, function), ms_of(c)))
            .collect();
        tracing::info!(
            "sixty critical: {name} all={:.1} {} hot={}",
            ms_of(classes.iter().sum()),
            split.join(" "),
            if hot.is_empty() { "-".to_owned() } else { hot.join(",") },
        );
    }
}
