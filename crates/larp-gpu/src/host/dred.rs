//! C3HUNT. Configure DRED before D3D12CreateDevice and check availability
//! on the created device. See docs/topics/workflow.md,
//! "Debugging a removed device or a hang".
use std::sync::OnceLock;
use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::DXGI_ERROR_NOT_CURRENTLY_AVAILABLE;
use windows::core::{HRESULT, Interface};

pub(super) fn required() -> bool {
    static REQUIRED: OnceLock<bool> = OnceLock::new();
    *REQUIRED.get_or_init(|| std::env::var("LARP_DRED_REQUIRED").as_deref() == Ok("1"))
}

// Host initialization normally falls back to running without a GPU. A
// required capture cannot do that. Do not call host::fail here: the
// OnceLock is still initializing and this is not a device removal.
pub(super) fn refuse(reason: std::fmt::Arguments<'_>) -> ! {
    tracing::error!("C3HUNT DRED: startup refused (LARP_DRED_REQUIRED=1): {reason}");
    eprintln!("LARP_DRED_REQUIRED=1: {reason}");
    std::process::exit(1)
}

pub(super) fn settings() -> bool {
    if !super::dred_on() {
        return false;
    }
    let mut settings: Option<ID3D12DeviceRemovedExtendedDataSettings> = None;
    // SAFETY: the settings out parameter is ours. These methods return void.
    let got = unsafe { D3D12GetDebugInterface(&mut settings) };
    let forced = got.is_ok() && settings.is_some();
    if forced && let Some(s) = &settings {
        // SAFETY: a live settings interface before host device creation.
        unsafe {
            s.SetAutoBreadcrumbsEnablement(D3D12_DRED_ENABLEMENT_FORCED_ON);
            s.SetPageFaultEnablement(D3D12_DRED_ENABLEMENT_FORCED_ON);
        }
    }
    let hr = status(&got);
    tracing::info!(
        required = required(),
        forced,
        hr = format_args!("{:#010x}", hr.0 as u32),
        "C3HUNT DRED: settings before device"
    );
    if !forced {
        let error = got
            .err()
            .map_or_else(|| "null settings interface".to_owned(), |e| e.to_string());
        if required() {
            refuse(format_args!(
                "D3D12GetDebugInterface(DRED settings): {error}"
            ));
        }
        tracing::warn!(%error, "C3HUNT DRED: could not request auto-breadcrumbs and page faults");
    }
    forced
}

fn status<T>(result: &windows::core::Result<T>) -> HRESULT {
    result.as_ref().map_or_else(|e| e.code(), |_| HRESULT(0))
}

// Before a removal both methods should report NOT_CURRENTLY_AVAILABLE.
// UNSUPPORTED means the feature is disabled. Neither setter returns an
// HRESULT, so a settings interface alone does not establish readiness.
fn ready(forced: bool, data1: bool, crumbs: HRESULT, fault: HRESULT) -> bool {
    forced
        && data1
        && crumbs == DXGI_ERROR_NOT_CURRENTLY_AVAILABLE
        && fault == DXGI_ERROR_NOT_CURRENTLY_AVAILABLE
}

pub(super) fn probe(device: &ID3D12Device, forced: bool) {
    if !super::dred_on() {
        return;
    }
    let data = device.cast::<ID3D12DeviceRemovedExtendedData1>();
    let hr = status(&data);
    let (crumbs, fault) = match &data {
        // SAFETY: query this live device, without following any output pointers.
        Ok(d) => unsafe {
            (
                status(&d.GetAutoBreadcrumbsOutput()),
                status(&d.GetPageFaultAllocationOutput()),
            )
        },
        Err(_) => (hr, hr),
    };
    let ready = ready(forced, data.is_ok(), crumbs, fault);
    tracing::info!(
        required = required(),
        ready,
        data1 = data.is_ok(),
        hr = format_args!("{:#010x}", hr.0 as u32),
        breadcrumbs = format_args!("{:#010x}", crumbs.0 as u32),
        page_fault = format_args!("{:#010x}", fault.0 as u32),
        "C3HUNT DRED: device probe"
    );
    if !ready {
        let reason = format!(
            "DRED settings forced={forced}, Data1 HRESULT={:#010x}, breadcrumbs={:#010x}, page fault={:#010x} (live queries expect 0x887a0022)",
            hr.0 as u32, crumbs.0 as u32, fault.0 as u32
        );
        if required() {
            refuse(format_args!("{reason}"));
        }
        tracing::warn!("{reason}");
    }
}

// The runtime retains the last 65536 operations and keeps counting. A
// stopped command can already have been overwritten by later recording.
pub(super) const RING: usize = 65536;

pub(super) fn offset(count: usize, done: usize) -> Option<(usize, usize)> {
    let first = count.saturating_sub(RING);
    (first..count)
        .contains(&done)
        .then(|| (first, done - first))
}

/// For adapters without device-removed data (the software one): the last
/// commands each list of the failed submission noted (with
/// `LARP_D3D12_DRED`).
pub(super) fn last_notes(runs: &[&super::HostList]) -> String {
    let mut text = String::new();
    for (i, r) in runs.iter().enumerate() {
        let notes = r.notes.lock().unwrap_or_else(|e| e.into_inner());
        for (n, _) in notes.iter().rev().take(6).rev() {
            text.push_str(&format!("; list {i} of {}, of its {}: {n}", runs.len(), notes.len()));
        }
    }
    text
}

/// Where the faulting address `va` lies against a range `(start, bytes)` a
/// command reads.
pub(super) fn fault_in(va: u64, (start, bytes): (u64, u64)) -> String {
    let end = start + bytes;
    if va < start {
        format!(" (fault {:#x} below its source)", start - va)
    } else if va < end {
        format!(" (fault at source +{:#x})", va - start)
    } else {
        format!(" (fault {:#x} past its source's end)", va - end)
    }
}

/// The commands that may have been running where a list stopped at
/// command `done`: those between the barriers around it (work between
/// barriers overlaps on the GPU), by kind, and what the markers just
/// before them say (`HostList::note_op`, `HostList::note_program`: with
/// device-removed data on).
pub(super) fn in_flight(history: &[D3D12_AUTO_BREADCRUMB_OP], markers: &[(u32, String)], done: usize, first: usize) -> String {
    let barrier = |op: &D3D12_AUTO_BREADCRUMB_OP| {
        *op == D3D12_AUTO_BREADCRUMB_OP_RESOURCEBARRIER || *op == D3D12_AUTO_BREADCRUMB_OP_BARRIER
    };
    let from = history[..done].iter().rposition(barrier).map_or(0, |b| b + 1);
    let to = history[done..]
        .iter()
        .position(barrier)
        .map_or(history.len(), |b| (done + b).max(done + 1));
    let mut text = format!(", commands {}..{} between its barriers:", first + from, first + to);
    if let Some((at, note)) = markers.iter().rev().find(|(at, _)| *at as usize <= done) {
        text.push_str(&format!(" last marker at {}: {note}", first + *at as usize));
    }
    let mut shown = 0;
    // From just before the command the GPU had not finished: the first
    // twelve after the barrier named draws long done when a list of 79
    // mesh draws stopped at its 45th.
    for i in from.max(done.saturating_sub(4))..to {
        let op = history[i];
        if shown == 12 {
            break;
        }
        if op == D3D12_AUTO_BREADCRUMB_OP_SETMARKER {
            continue;
        }
        shown += 1;
        let marker = i
            .checked_sub(1)
            .filter(|&m| history[m] == D3D12_AUTO_BREADCRUMB_OP_SETMARKER)
            .and_then(|m| markers.iter().find(|(at, _)| *at as usize == m))
            .map_or("no marker", |(_, s)| s.as_str());
        text.push_str(&format!("; command {} (op {}): {marker}", first + i, op.0));
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::Graphics::Dxgi::DXGI_ERROR_UNSUPPORTED;

    #[test]
    fn both_live_queries_and_settings_are_required() {
        let ok = DXGI_ERROR_NOT_CURRENTLY_AVAILABLE;
        assert!(ready(true, true, ok, ok));
        assert!(!ready(false, true, ok, ok));
        assert!(!ready(true, false, ok, ok));
        assert!(!ready(true, true, DXGI_ERROR_UNSUPPORTED, ok));
        assert!(!ready(true, true, ok, DXGI_ERROR_UNSUPPORTED));
        assert!(!ready(true, true, HRESULT(0), ok));
    }

    #[test]
    fn overwritten_breadcrumbs_cannot_index_the_ring() {
        assert_eq!(offset(0, 0), None);
        assert_eq!(offset(1, 0), Some((0, 0)));
        assert_eq!(offset(RING, RING), None);
        assert_eq!(offset(RING + 1, 0), None);
        assert_eq!(offset(RING + 1, 1), Some((1, 0)));
        assert_eq!(offset(RING + 1, RING), Some((1, RING - 1)));
        assert_eq!(offset(RING * 4 + 5, RING * 3 + 4), None);
    }

    #[test]
    fn wrapped_progress_names_the_last_marker_and_enhanced_barrier_window() {
        let history = [
            D3D12_AUTO_BREADCRUMB_OP_BARRIER,
            D3D12_AUTO_BREADCRUMB_OP_SETMARKER,
            D3D12_AUTO_BREADCRUMB_OP_DISPATCH,
            D3D12_AUTO_BREADCRUMB_OP_DISPATCH,
            D3D12_AUTO_BREADCRUMB_OP_BARRIER,
            D3D12_AUTO_BREADCRUMB_OP_COPYBUFFERREGION,
        ];
        let notes = [(1, "compute".to_owned())];
        let report = super::super::in_flight(&history, &notes, 3, RING);
        assert!(report.contains("65537..65540"));
        assert!(report.contains("last marker at 65537: compute"));
        assert!(report.contains("command 65539"));
        assert!(!report.contains("command 65541"));
    }
}
