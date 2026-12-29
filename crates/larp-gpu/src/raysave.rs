//! C3NIGHT: in captured frames (`LARP_CAPTURE`), what the rays of the title's screen probes brought, whole: right after
//! each program of [`PROGRAMS`] the buffers its tables name go to `frame-<n>-rays-<pass>-<name>.bin` beside the frame's
//! pictures, `pass` counting that program's dispatches in captured frames. `CS_ScreenProbes_Inject`'s are the rays:
//! ray `r` of probe `p` is word `p * 128 + r` of each.

use std::sync::atomic::{AtomicU32, Ordering::Relaxed};

use windows::Win32::Graphics::Direct3D12::*;

use crate::descriptor::View;
use crate::host::HostList;

/// What is saved of a program's: its name, and where the program's tables name it (root slot, dwords).
type Parts = &'static [(&'static str, (usize, u64))];

struct Program {
    hash: &'static str,
    parts: Parts,
    passes: AtomicU32,
}

const fn program(hash: &'static str, parts: Parts) -> Program {
    Program { hash, parts, passes: AtomicU32::new(0) }
}

static PROGRAMS: [Program; 3] = [
    // CS_ScreenProbes_Inject
    program(
        "6bb493a39685ddcc",
        &[
            ("direction", (0, 56)),
            ("light", (1, 32)),
            ("distance", (1, 40)),
            ("hit", (1, 24)),
            ("pixel", (1, 48)),
            ("place", (1, 72)),
            ("near", (1, 8)),
            ("far", (1, 56)),
            ("list", (1, 16)),
            ("material", (0, 152)),
            ("frame", (0, 224)),
            ("view", (0, 248)),
            ("pass", (1, 0)),
        ],
    ),
    // CS_ScreenProbes_RadianceSpatialFilter: its constants, the probes' ages before and after, how still each is.
    program(
        "8cb27ccf2d50c606",
        &[
            ("filter", (1, 128)),
            ("filter-age", (1, 8)),
            ("filter-still", (1, 16)),
            ("filter-place", (1, 32)),
            ("filter-aged", (1, 96)),
            ("filter-stilled", (1, 80)),
        ],
    ),
    // A program of the windows with rooms behind: the constants of the pass whose hits it lights (0x10: the rays' spread).
    program("e82463dae16a79ee", &[("cone", (1, 200))]),
];
/// The most of one buffer.
const MOST: u64 = 64 << 20;

struct Part {
    name: &'static str,
    at: u64,
    len: u64,
}

/// Written once the card is done with the list that fills it.
struct Saving {
    buffer: ID3D12Resource,
    parts: Vec<Part>,
    frame: u64,
    pass: u32,
}
// SAFETY: D3D12 objects are free-threaded.
unsafe impl Send for Saving {}

impl Drop for Saving {
    fn drop(&mut self) {
        let Some(folder) = crate::capture::folder() else { return };
        let mut data = std::ptr::null_mut();
        // SAFETY: a readback buffer of ours the card has filled; the parts lie inside it.
        unsafe {
            if self.buffer.Map(0, None, Some(&mut data)).is_err() {
                tracing::warn!("rays saved: the readback buffer could not be mapped");
                return;
            }
            for p in &self.parts {
                let bytes = std::slice::from_raw_parts(data.cast::<u8>().add(p.at as usize), p.len as usize);
                let path = folder.join(format!("frame-{}-rays-{}-{}.bin", self.frame, self.pass, p.name));
                if let Err(e) = std::fs::write(&path, bytes) {
                    tracing::warn!("rays saved: {}: {e}", p.name);
                }
            }
            self.buffer.Unmap(0, None);
        }
    }
}

/// After a dispatch of the program `hash`, in a captured frame: copies what it used. `view`: what its tables name at a
/// place. Whether something was recorded.
pub(crate) fn after(list: &HostList, hash: &str, view: &dyn Fn((usize, u64)) -> Option<View>) -> bool {
    let Some(program) = PROGRAMS.iter().find(|p| p.hash == hash) else { return false };
    let Some(host) = crate::host::host() else { return false };
    let mut from = Vec::new();
    let mut missing = Vec::new();
    let mut size = 0;
    for &(name, place) in program.parts {
        let copy = view(place).and_then(|v| {
            let (address, len) = match &v {
                View::Constant(address, size) => (*address, u64::from(*size)),
                _ => crate::descriptor::host::buffer_range(&v)?,
            };
            let s = crate::shadow::find(address, len)?;
            // SAFETY: a live buffer.
            let base = unsafe { s.buffer.GetGPUVirtualAddress() };
            let len = len.min(s.left(address)).min(MOST) & !3;
            (len != 0).then(|| (s.buffer.clone(), s.gpu(address) - base, len))
        });
        match copy {
            Some((buffer, offset, len)) => {
                from.push((buffer, offset, Part { name, at: size, len }));
                size += len.next_multiple_of(256);
            }
            None => missing.push(name),
        }
    }
    let frame = crate::queue::presented() + 1;
    let pass = program.passes.fetch_add(1, Relaxed);
    let Some(buffer) = host.read_back_buffer(crate::hostmem::Pool::Diagnostics, size.max(256)) else {
        tracing::warn!("rays saved: no readback buffer");
        return false;
    };
    crate::barriers::wait(list, crate::barriers::Wait::CopyBefore);
    for (source, offset, part) in &from {
        list.keep(source);
        // SAFETY: an open list; live buffers held by it, the ranges inside them (cut above).
        unsafe { list.list.CopyBufferRegion(&buffer, part.at, source, *offset, part.len) };
    }
    crate::barriers::wait(list, crate::barriers::Wait::CopyAfter);
    tracing::info!(frame, pass, bytes = size, program = hash, ?missing, "rays saved: a pass of the bounced light in a captured frame (C3NIGHT)");
    list.hold(Box::new(Saving { buffer, parts: from.into_iter().map(|f| f.2).collect(), frame, pass }));
    true
}
