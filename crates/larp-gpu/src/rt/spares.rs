// CGBJ C3BV. SPDX-License-Identifier: GPL-3.0-or-later
//! The buffers of a build call that one list uses once: the decoded inputs, the
//! host's instance descriptions and the layer's scratch (cut `rtpool`,
//! `crate::sixty::CUT_RTPOOL`; docs/topics/bv-ports.md "Ray-tracing builds").
//! After bandaid's `PooledUav` (`LARP_RT_TRANSIENT_POOL`), GPL-3.0-or-later.
//!
//! Each was placed for the call and destroyed behind the list. Now the list
//! holds it as lent, and what the list held goes back here as it is reset: after
//! the card has run it, the moment the buffer was destroyed before. The next call
//! that asks for its class takes it.
//!
//! What is in it does not count: a new piece of a heap holds what lay there
//! before, and every one of these is written before it is read. Its state does
//! not either: a buffer is in the common state at the start of every execution
//! and goes to unordered access by its first use, whatever it was made in.

use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};

use windows::Win32::Graphics::Direct3D12::{D3D12_RESOURCE_STATE_UNORDERED_ACCESS, ID3D12Resource};

use crate::host::HostList;

/// Classes are powers of two from the smallest piece of a heap to 32 MiB; what
/// is larger is made for its call, as before.
const LEAST: u64 = 64 << 10;
const MOST: u64 = 32 << 20;
/// The bytes kept idle at most.
const KEPT: u64 = 64 << 20;

fn class(size: u64) -> Option<u64> {
    (size <= MOST).then(|| size.max(LEAST).next_power_of_two())
}

/// Idle buffers with their classes, and their bytes.
struct Spares {
    idle: Vec<(u64, ID3D12Resource)>,
    bytes: u64,
}

static SPARES: Mutex<Spares> = Mutex::new(Spares { idle: Vec::new(), bytes: 0 });

fn spares() -> std::sync::MutexGuard<'static, Spares> {
    SPARES.lock().unwrap_or_else(|e| e.into_inner())
}

/// Buffers asked for since the last line: taken again, made for the pool, made
/// for their call alone.
static COUNTS: [AtomicU64; 3] = [const { AtomicU64::new(0) }; 3];

/// A buffer the list that holds this uses; idle again when it is dropped.
struct Lent(u64, Option<ID3D12Resource>);

impl Drop for Lent {
    fn drop(&mut self) {
        let Some(buffer) = self.1.take() else { return };
        let mut s = spares();
        if s.bytes + self.0 <= KEPT {
            s.bytes += self.0;
            s.idle.push((self.0, buffer));
            return;
        }
        drop(s);
        // (Destroyed with the lock let go.)
        drop(buffer);
    }
}

/// A buffer of at least `size` bytes that shaders may write, for `list` alone
/// until it is reset; `what` as `super::buffer` has it.
#[track_caller]
pub(super) fn buffer(list: &HostList, size: u64, what: &'static str) -> Option<ID3D12Resource> {
    let class = if crate::sixty::cut(crate::sixty::CUT_RTPOOL) { class(size) } else { None };
    let Some(class) = class else {
        COUNTS[2].fetch_add(1, Relaxed);
        return super::buffer(size, D3D12_RESOURCE_STATE_UNORDERED_ACCESS, what);
    };
    let idle = {
        let mut s = spares();
        let at = s.idle.iter().position(|b| b.0 == class);
        at.map(|at| {
            s.bytes -= class;
            s.idle.swap_remove(at).1
        })
    };
    COUNTS[usize::from(idle.is_none())].fetch_add(1, Relaxed);
    let buffer = match idle {
        Some(buffer) => buffer,
        None => super::buffer(class, D3D12_RESOURCE_STATE_UNORDERED_ACCESS, what)?,
    };
    list.hold(Box::new(Lent(class, Some(buffer.clone()))));
    Some(buffer)
}

/// The part of the line `c3bv rtread:` about these, a frame.
pub(super) fn said(frames: f64) -> String {
    let [again, made, own] = COUNTS.each_ref().map(|c| c.swap(0, Relaxed) as f64 / frames);
    let kept = spares().bytes as f64 / 1e6;
    let on = u8::from(crate::sixty::cut(crate::sixty::CUT_RTPOOL));
    format!("buffers: rtpool={on} buf_again={again:.2} buf_made={made:.2} buf_own={own:.2} buf_kept_mb={kept:.1}")
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::core::Interface;

    #[test]
    fn classes_hold_their_sizes() {
        assert_eq!(class(1), Some(LEAST));
        assert_eq!(class(LEAST), Some(LEAST));
        assert_eq!(class(LEAST + 1), Some(2 * LEAST));
        assert_eq!(class(MOST), Some(MOST));
        assert_eq!(class(MOST + 1), None);
    }

    /// What a list held comes back when it lets go, is given to the next ask of
    /// its class alone, and never more is kept than the bound.
    #[test]
    fn a_buffer_is_used_again_after_its_list_only() {
        let make = |size: u64| super::super::buffer(size, D3D12_RESOURCE_STATE_UNORDERED_ACCESS, "a test's").expect("a buffer");
        let take = |class: u64| {
            let mut s = spares();
            let at = s.idle.iter().position(|b| b.0 == class)?;
            s.bytes -= class;
            Some(s.idle.swap_remove(at).1)
        };
        // (A class no build of another test asks for.)
        const CLASS: u64 = MOST;
        let first = make(CLASS);
        let lent = Lent(CLASS, Some(first.clone()));
        assert!(take(CLASS).is_none(), "given while its list holds it");
        drop(lent);
        let again = take(CLASS).expect("idle once the list let go");
        assert_eq!(again.as_raw(), first.as_raw());
        for _ in 0..4 {
            drop(Lent(CLASS, Some(again.clone())));
        }
        assert!(spares().bytes <= KEPT);
        while take(CLASS).is_some() {}
    }
}
