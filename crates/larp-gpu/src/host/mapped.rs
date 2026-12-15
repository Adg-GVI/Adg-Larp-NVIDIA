//! CGBJ C3DROPIT, cut `place` (`crate::sixty::CUT_PLACE`): a heap in the
//! card's memory that the CPU maps, with a buffer over it, for the fed
//! graphics heap (`crate::heapfeed::place`). After `uav_buffer_in_mapped_heap`
//! of DropItLikeItsHot (by Nipeno, its pull request #289; GPL-3.0-or-later).
//! docs/topics/dropit-ports.md "First: the ones to port", 3.
//!
//! Beside it the same in the card's memory alone ([`Host::uav_buffer_in_heap`],
//! moved here out of `host.rs`, which stands at the size the policy check
//! allows).

use std::sync::atomic::Ordering;

use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::Common::DXGI_SAMPLE_DESC;

use super::{Host, MADE, note_buffer};
use crate::hostmem::Pool;

/// Whether the host has heaps in the card's memory that the CPU maps.
pub(crate) fn supported(device: &ID3D12Device) -> bool {
    let mut options = D3D12_FEATURE_DATA_D3D12_OPTIONS16::default();
    // SAFETY: a plain query into a struct of its size.
    let asked = unsafe {
        device.CheckFeatureSupport(D3D12_FEATURE_D3D12_OPTIONS16, (&raw mut options).cast(), size_of_val(&options) as u32)
    };
    asked.is_ok() && options.GPUUploadHeapSupported.as_bool()
}

/// Such a heap of `bytes`, for buffers.
pub(crate) fn heap(device: &ID3D12Device, bytes: u64) -> windows::core::Result<ID3D12Heap> {
    let desc = D3D12_HEAP_DESC {
        SizeInBytes: bytes,
        Properties: D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_GPU_UPLOAD, ..Default::default() },
        Alignment: 0,
        Flags: D3D12_HEAP_FLAG_ALLOW_ONLY_BUFFERS,
    };
    let mut heap: Option<ID3D12Heap> = None;
    // SAFETY: plain creation.
    unsafe { device.CreateHeap(&desc, &mut heap) }?;
    heap.ok_or_else(windows::core::Error::empty)
}

/// Where the CPU maps `buffer`, of such a heap: write-combined, over the
/// bus, to be written and never read. Mapped until the buffer goes.
pub(crate) fn map(buffer: &ID3D12Resource) -> windows::core::Result<*mut u8> {
    let mut data = std::ptr::null_mut();
    // SAFETY: a plain mapping; nothing is read through it (an empty range).
    unsafe { buffer.Map(0, Some(&D3D12_RANGE { Begin: 0, End: 0 }), Some(&mut data)) }?;
    Ok(data.cast())
}

impl Host {
    /// [`Host::uav_buffer_in_heap`] in such a heap, with where the CPU maps
    /// the buffer. `None` if the host has no such heaps or no room in one:
    /// the caller has its way without them.
    #[track_caller]
    pub(crate) fn uav_buffer_in_mapped_heap(&self, pool: Pool, size: u64, front: u64) -> Option<(ID3D12Resource, ID3D12Heap, *mut u8)> {
        if !supported(&self.device) {
            tracing::info!(target: "larp_gpu::dropit", "c3dropit place: no heaps in the card's memory that the CPU maps here");
            return None;
        }
        let made = heap(&self.device, front + size.max(1)).and_then(|heap| {
            let buffer = self.uav_buffer_from(&heap, front, size).ok_or_else(windows::core::Error::empty)?;
            let at = map(&buffer)?;
            Ok((buffer, heap, at))
        });
        match made {
            Ok((buffer, heap, at)) => {
                crate::made::at("card buffer", size);
                MADE[4].fetch_add(1, Ordering::Relaxed);
                MADE[5].fetch_add(size, Ordering::Relaxed);
                crate::hostmem::heap(pool, &heap);
                note_buffer("unordered access, over a mapped heap of its own", &buffer, size);
                Some((buffer, heap, at))
            }
            Err(e) => {
                tracing::info!(target: "larp_gpu::dropit", "c3dropit place: no heap of {size} bytes in the card's memory that the CPU maps ({e})");
                None
            }
        }
    }

    /// A buffer as [`Host::uav_buffer`]'s of `size` bytes (a multiple of
    /// 64 KiB) placed over the whole of a heap of its own in the card's
    /// memory, with the heap: the buffer's bytes are the heap's, so a
    /// further buffer placed in the heap shows the same bytes from another
    /// first byte ([`Host::uav_buffer_from`]). Zeroed, as a committed buffer
    /// is: the heap is new and made zeroed. The heap is counted in `pool`
    /// (`crate::hostmem`).
    ///
    /// CGBJ C3ERRORS: with `front` bytes of the heap (a multiple of 64 KiB)
    /// before the buffer, room for buffers placed to begin before it
    /// (`crate::shadow` `front_lines`; 0: the whole heap, as larp had it).
    #[track_caller]
    pub(crate) fn uav_buffer_in_heap(
        &self,
        pool: Pool,
        size: u64,
        front: u64,
    ) -> Option<(ID3D12Resource, ID3D12Heap)> {
        crate::made::at("card buffer", size);
        MADE[4].fetch_add(1, Ordering::Relaxed);
        MADE[5].fetch_add(size, Ordering::Relaxed);
        let desc = D3D12_HEAP_DESC {
            SizeInBytes: (front + size).max(1),
            Properties: D3D12_HEAP_PROPERTIES {
                Type: D3D12_HEAP_TYPE_DEFAULT,
                ..Default::default()
            },
            Alignment: 0,
            Flags: D3D12_HEAP_FLAG_ALLOW_ONLY_BUFFERS,
        };
        let mut heap: Option<ID3D12Heap> = None;
        // SAFETY: plain creation.
        let made = unsafe { self.device.CreateHeap(&desc, &mut heap) };
        let heap = match made.ok().and(heap) {
            Some(heap) => heap,
            None => {
                tracing::warn!(size, "host buffers: no heap in the card's memory for an unordered-access buffer");
                return None;
            }
        };
        crate::hostmem::heap(pool, &heap);
        let buffer = self.uav_buffer_from(&heap, front, size)?;
        note_buffer("unordered access, over a heap of its own", &buffer, size);
        Some((buffer, heap))
    }

    /// A buffer as [`Host::uav_buffer`]'s of `size` bytes placed at byte
    /// `from` (a multiple of 64 KiB) of `heap`, a heap of
    /// [`Host::uav_buffer_in_heap`]'s: it takes no memory of its own and
    /// shows the heap's bytes from `from` on.
    pub(crate) fn uav_buffer_from(&self, heap: &ID3D12Heap, from: u64, size: u64) -> Option<ID3D12Resource> {
        let desc = D3D12_RESOURCE_DESC {
            Dimension: D3D12_RESOURCE_DIMENSION_BUFFER,
            Width: size.max(1),
            Height: 1,
            DepthOrArraySize: 1,
            MipLevels: 1,
            SampleDesc: DXGI_SAMPLE_DESC {
                Count: 1,
                Quality: 0,
            },
            Layout: D3D12_TEXTURE_LAYOUT_ROW_MAJOR,
            Flags: D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS,
            ..Default::default()
        };
        let mut buffer: Option<ID3D12Resource> = None;
        // SAFETY: plain creation in a live heap.
        let made =
            unsafe { self.device.CreatePlacedResource(heap, from, &desc, D3D12_RESOURCE_STATE_COMMON, None, &mut buffer) };
        match made {
            Ok(()) => buffer,
            Err(e) => {
                tracing::warn!(error = %e, from, size, "host buffers: no unordered-access buffer placed in its heap");
                None
            }
        }
    }
}
