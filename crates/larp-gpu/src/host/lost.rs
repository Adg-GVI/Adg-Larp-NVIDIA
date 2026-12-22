//! CGBJ C3BV: a card that stands or is gone is said when it happens, in every build.
//!
//! Without this a release build waits for a standing card without a limit, takes a removed device's fences for
//! reached, and the calls that would find the removal stand in the kernel, so the log names neither
//! (`docs/topics/bv-ports.md` "A card that stands"):
//!
//! - [`watch`]: a thread that sleeps on a fence value no signal ever has. Direct3D sets every fence of a removed
//!   device to the highest value (`ID3D12Device::GetDeviceRemovedReason`), so it wakes at the removal alone.
//! - [`stands`]: what each host queue was sent and has done, for a wait that does not end. It is said before
//!   Windows resets the card (`TdrDelay`), while the fences still tell the truth. Pictures `shown` below `ready`: a
//!   Present stands, and the graphics queue with it, in front of the next picture's copy (`crate::picpace`). The two
//!   the same: the queue stands in a list, or behind the copy queue where that one is not done.
//! - [`gone`]: asked before what the fences call done is believed. A reset sets the fences before the device
//!   names its removal; flights the card never ran were landed then and told to the title as done.

use super::{Host, fail, flights_of, host, line, say_flights};
use std::sync::atomic::Ordering;
use windows::Win32::Foundation::HANDLE;
use windows::Win32::Graphics::Direct3D12::ID3D12Fence;
use windows::Win32::System::Threading::{CreateEventW, INFINITE, WaitForSingleObject};

/// How long a wait for the card may take before it is said: well before Windows resets the card (10 s here), and over
/// any flight of a run that works.
pub(super) const LONG_MS: u32 = 4_000;

/// After a removal, how long the thread that waited for the lost flight has to end the run itself: it knows what
/// was on the card ([`super::Host::relay_land`]).
const FIRST_MS: u64 = 2_000;

/// Starts the thread that waits for the device's removal.
pub(super) fn watch() {
    let started = std::thread::Builder::new().name("larp-card-lost".into()).spawn(|| {
        // Waits here until the host is made: it is started from its making.
        if let Some(host) = host() {
            wait(host);
        }
    });
    if let Err(e) = started {
        tracing::warn!(error = %e, "card watch: no thread; a removed device is found at the next wait alone");
    }
}

fn wait(host: &Host) {
    // SAFETY: an event of our own and the graphics queue's fence, both living as long as the process.
    let waited = unsafe {
        CreateEventW(None, false, false, None).and_then(|event| {
            host.fences[crate::queues::GRAPHICS].SetEventOnCompletion(u64::MAX, event)?;
            let _noted = crate::stall::doing(crate::stall::Doing::Idle, 0);
            WaitForSingleObject(event, INFINITE);
            Ok(())
        })
    };
    if let Err(e) = waited {
        tracing::warn!(error = %e, "card watch: not set; a removed device is found at the next wait alone");
        return;
    }
    // Said from the fences alone, before the driver is asked: a call into it may stand while the card is reset (four
    // threads did once).
    tracing::error!("card watch: every fence reads as a removed device's; {}", stands(host));
    // The fences are set before the reason, or after: a moment for the other.
    let mut reason = Ok(());
    for _ in 0..100 {
        // SAFETY: a plain query.
        reason = unsafe { host.device.GetDeviceRemovedReason() };
        if reason.is_err() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    match reason {
        Err(e) => tracing::error!("card watch: host GPU device removed: {e}"),
        Ok(()) => tracing::error!("card watch: the device names no reason for its removal"),
    }
    std::thread::sleep(std::time::Duration::from_millis(FIRST_MS));
    fail(format_args!("host GPU device removed (found by the card watch)"));
}

/// Whether the device is gone, asked before flights are landed on what their fences say. A removed device's fences
/// read as the highest value, which no signal of ours has; that is so before the device names the removal.
pub(super) fn gone(host: &Host) -> bool {
    // SAFETY: plain queries.
    unsafe {
        if host.fences.iter().any(|f| f.GetCompletedValue() == u64::MAX) {
            tracing::error!(
                "card: the fences read as a removed device's; what was in the air is not landed (the first flight named is \
                 the one the relay waited for); {}",
                stands(host)
            );
            return true;
        }
        host.device.GetDeviceRemovedReason().is_err()
    }
}

/// The flights the card has not finished, as the line holds them now, each
/// with its lists' pipelines and host queue, and (diagnostics) the first
/// one's noted commands: the card stands in that one or in the first of the
/// other queue's. Said when a wait does not end ([`wait_card`]).
fn unfinished_flights() {
    let line = line();
    let flights = flights_of(&line);
    if flights.is_empty() {
        tracing::warn!("unfinished: no flight in the line");
        return;
    }
    say_flights(&flights, "unfinished", 1, false);
}

/// The rest of a wait for the card that already took long, in 1 s slices;
/// a removed host device ends the run here. With vkd3d-proton's
/// fault report or breadcrumbs on (`VKD3D_CONFIG=fault`, `breadcrumbs`) a
/// removed device's fences stay where they were (its `command.c`,
/// `d3d12_device_removed_unblocks_fences`), so the wait would never end.
pub(super) fn wait_long(event: HANDLE, what: &str) {
    loop {
        // SAFETY: an event of ours.
        if unsafe { WaitForSingleObject(event, 1000) } != windows::Win32::Foundation::WAIT_TIMEOUT {
            return;
        }
        // SAFETY: a plain query.
        if let Some(host) = host()
            && unsafe { host.device.GetDeviceRemovedReason() }.is_err()
        {
            fail(format_args!("host GPU device removed while {what} waited for the card"));
        }
    }
}

/// Waits for `event`, which the card sets at a fence value. A wait of more
/// than [`LONG_MS`] is said, and again when it ends, with where each
/// queue stands; a removed device found after that ends the run
/// ([`wait_long`]).
pub(super) fn wait_card(event: HANDLE, what: &'static str) {
    let _noted = crate::stall::doing(crate::stall::Doing::CardWait, 0);
    let started = std::time::Instant::now();
    // SAFETY: an event of ours.
    if unsafe { WaitForSingleObject(event, LONG_MS) } != windows::Win32::Foundation::WAIT_TIMEOUT {
        return;
    }
    let stands = || host().map(stands).unwrap_or_default();
    tracing::warn!("card wait: {what} has waited {} s; {}", LONG_MS / 1000, stands());
    unfinished_flights();
    wait_long(event, what);
    tracing::warn!(what, ms = started.elapsed().as_millis() as u64, "card wait: ended after all; {}", stands());
}

/// Per host queue: the last value signalled behind what it was sent, and how far the card is; then the pictures
/// (`crate::picpace`): the graphics queue waits for the one before at each present's copy.
pub(super) fn stands(host: &Host) -> String {
    let at = |name: &str, sent: u64, fence: &ID3D12Fence| {
        // SAFETY: a plain query.
        let done = unsafe { fence.GetCompletedValue() };
        said(name, sent, done)
    };
    [
        at(
            "graphics",
            host.signalled[crate::queues::GRAPHICS].load(Ordering::Acquire),
            &host.fences[crate::queues::GRAPHICS],
        ),
        at(
            "compute",
            host.signalled[crate::queues::COMPUTE].load(Ordering::Acquire),
            &host.fences[crate::queues::COMPUTE],
        ),
        at("copy", host.copy_sent.load(Ordering::Acquire), &host.copy_fence),
        crate::picpace::stands(),
    ]
    .join(", ")
}

fn said(name: &str, sent: u64, done: u64) -> String {
    match done {
        u64::MAX => format!("{name}: sent {sent}, its fence that of a removed device"),
        _ if done >= sent => format!("{name}: sent {sent}, all done"),
        _ => format!("{name}: sent {sent}, done {done}: stands in or before {}", done + 1),
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_queue_that_stands_is_told_from_one_that_is_done_or_gone() {
        assert_eq!(super::said("graphics", 9, 9), "graphics: sent 9, all done");
        assert_eq!(super::said("graphics", 9, 6), "graphics: sent 9, done 6: stands in or before 7");
        assert_eq!(super::said("compute", 9, u64::MAX), "compute: sent 9, its fence that of a removed device");
    }

    /// A device taken away (`ID3D12Device5::RemoveDevice`, no hang) ends the run with the reason in its report, though
    /// nothing waits for the card.
    #[test]
    fn a_removed_device_is_found_with_nothing_waiting() {
        let out = std::process::Command::new(std::env::current_exe().expect("this program"))
            .args(["host::lost::tests::removed_child", "--exact", "--ignored", "--nocapture", "--test-threads", "1"])
            .output()
            .expect("run");
        let text = format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
        assert_eq!(out.status.code(), Some(77), "{text}");
        assert!(text.contains("reported: host GPU device removed (found by the card watch); device removed: "), "{text}");
        assert!(text.contains("gone before: false") && text.contains("gone after: true"), "{text}");
    }

    #[test]
    #[ignore = "a process of its own: a_removed_device_is_found_with_nothing_waiting"]
    fn removed_child() {
        use windows::Win32::Graphics::Direct3D12::ID3D12Device5;
        use windows::core::Interface;
        crate::on_failure(|text| {
            println!("reported: {text}");
            std::process::exit(77)
        });
        let host = super::host().expect("a card");
        println!("gone before: {}", super::gone(host));
        // The thread's wait is set, or is set after the removal: either ends it.
        // SAFETY: this process's own device, for this test alone.
        unsafe { host.device.cast::<ID3D12Device5>().expect("a device that can be removed").RemoveDevice() };
        println!("gone after: {}", super::gone(host));
        std::thread::sleep(std::time::Duration::from_secs(20));
        println!("not found in 20 s");
    }
}
