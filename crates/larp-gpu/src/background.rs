//! CGBJ C3LMB: `LARP_D3D_BACKGROUND=0`: the D3D12 runtime's and the driver's background work (shaders compiled again from
//! what was seen of them) off from the device's start, before the first pipeline is made, so that no work waits.
//! larp-more-better does so by default. `docs/topics/lmb-ports.md` "The driver's background work".

use windows::Win32::Graphics::Direct3D12::*;
use windows::core::Interface;

pub(crate) fn at_start(device: &ID3D12Device) {
    if !std::env::var("LARP_D3D_BACKGROUND").is_ok_and(|v| v.trim() == "0") {
        return;
    }
    let off = device.cast::<ID3D12Device6>().and_then(|d| {
        let mode = D3D12_BACKGROUND_PROCESSING_MODE_DISABLE_BACKGROUND_WORK;
        // SAFETY: a plain call on our device; the event and the answer are optional.
        unsafe { d.SetBackgroundProcessingMode(mode, D3D12_MEASUREMENTS_ACTION_KEEP_ALL, None, None) }
    });
    match off {
        Ok(()) => tracing::info!("host device: the driver's background shader work is off (LARP_D3D_BACKGROUND=0)"),
        Err(e) => tracing::warn!("host device: the driver's background shader work stays on: {e}"),
    }
}

/// CGBJ C3BV: the same as the cut `still` says now (after bandaid, GPL-3.0-or-later, which has it off from its
/// device's start). Windows allows it only in its developer mode; elsewhere the work stays as it is.
pub(crate) fn as_asked() {
    use std::sync::Mutex;
    /// Off by us, and whether Windows refused.
    static NOW: Mutex<(bool, bool)> = Mutex::new((false, false));
    let mut now = NOW.lock().unwrap_or_else(|e| e.into_inner());
    let off = crate::sixty::cut(crate::sixty::CUT_STILL);
    if off == now.0 || now.1 {
        return;
    }
    // (Before the device: asked again at the next line.)
    let Some(host) = crate::host::host() else { return };
    let mode =
        if off { D3D12_BACKGROUND_PROCESSING_MODE_DISABLE_BACKGROUND_WORK } else { D3D12_BACKGROUND_PROCESSING_MODE_ALLOWED };
    let began = std::time::Instant::now();
    let set = host.device.cast::<ID3D12Device6>().and_then(|d| {
        // SAFETY: a plain call on our device; the event and the answer are optional.
        unsafe { d.SetBackgroundProcessingMode(mode, D3D12_MEASUREMENTS_ACTION_KEEP_ALL, None, None) }
    });
    match set {
        Ok(()) => {
            now.0 = off;
            tracing::info!(
                target: "larp_gpu::dropit",
                "c3bv still: cut={} the driver's background compiling {} (call_us={})",
                u8::from(off),
                if off { "off" } else { "allowed" },
                began.elapsed().as_micros()
            );
        }
        Err(e) => {
            now.1 = true;
            tracing::info!("the driver's background compiling stays on: Windows allows it only in developer mode ({e})");
        }
    }
}
