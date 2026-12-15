//! The title's `Sleep`, passed to the host with the call's place in the
//! title noted for the frame's waits (`larp_gpu::framewaits`): its
//! polls sleep where its render thread ends a frame and where one of its
//! pools has run out, and only the place tells those apart.
#![allow(non_snake_case)]

use crate::{HleModule, hle_export, runtime};

/// `Sleep(ms)`: the return address is the place, and it is on the stack
/// only here, before any frame of ours.
#[unsafe(naked)]
extern "system" fn Sleep(_ms: u32) {
    core::arch::naked_asm!("mov rdx, [rsp]", "jmp {from}", from = sym sleep_from)
}

/// `Sleep(ms)` called from `caller`.
extern "system" fn sleep_from(ms: u32, caller: usize) {
    // An offset past the image's end is a caller above the title, and
    // reads as one.
    let place = runtime::main_image().and_then(|base| caller.checked_sub(base)).unwrap_or(0);
    // SAFETY: plain wait.
    larp_gpu::framewaits::title_sleep(place, ms, || unsafe { windows_sys::Win32::System::Threading::Sleep(ms) });
    float_mode();
}

// CGBJ C3SIXTY: the title's blocking waits, timed by thread role and place
// for the "sixty" line (`larp_gpu::sixty::title_wait`); served only while
// `LARP_SIXTY` is set or the run asks for the cut `denorm` or `order`, and
// then passed on to the host's unchanged.

type Handle = windows_sys::Win32::Foundation::HANDLE;

/// CGBJ C3DROPIT: a title thread that has waited takes the denormal mode the
/// cut `denorm` says now (`larp_gpu::threadset`).
#[inline]
fn float_mode() {
    larp_gpu::threadset::float_mode(larp_gpu::threadset::DAZ);
}

extern "system" fn WaitForSingleObject(handle: Handle, ms: u32) -> u32 {
    // CGBJ C3ERRORS: noted for a stall's report.
    let _noted = larp_gpu::title_waiting(handle as usize, ms);
    // SAFETY: the title's own wait, passed on.
    let result = larp_gpu::sixty::title_wait(|| unsafe { windows_sys::Win32::System::Threading::WaitForSingleObject(handle, ms) });
    float_mode();
    result
}

extern "system" fn WaitForSingleObjectEx(handle: Handle, ms: u32, alertable: i32) -> u32 {
    // CGBJ C3ERRORS: noted for a stall's report.
    let _noted = larp_gpu::title_waiting(handle as usize, ms);
    // SAFETY: the title's own wait, passed on.
    let result = larp_gpu::sixty::title_wait(|| unsafe {
        windows_sys::Win32::System::Threading::WaitForSingleObjectEx(handle, ms, alertable)
    });
    float_mode();
    result
}

extern "system" fn WaitForMultipleObjects(count: u32, handles: *const Handle, all: i32, ms: u32) -> u32 {
    // CGBJ C3ERRORS: noted for a stall's report, by its first handle.
    // SAFETY: the title's array of count handles.
    let first = if count > 0 && !handles.is_null() { (unsafe { handles.read() }) as usize } else { 0 };
    let _noted = larp_gpu::title_waiting(first, ms);
    // SAFETY: the title's own wait, passed on.
    let result = larp_gpu::sixty::title_wait(|| unsafe {
        windows_sys::Win32::System::Threading::WaitForMultipleObjects(count, handles, all, ms)
    });
    float_mode();
    result
}

pub(crate) fn module() -> HleModule {
    let mut exports = vec![hle_export!(Sleep)];
    // CGBJ C3SIXTY; C3DROPIT: and where the cut `denorm` switches a title
    // thread, and `order` sees a recording item's body wait.
    let cuts = larp_gpu::sixty::CUT_DENORM | larp_gpu::sixty::CUT_ORDER;
    if larp_gpu::sixty::on() > 0 || larp_gpu::sixty::cut_asked(cuts) {
        exports.extend([hle_export!(WaitForSingleObject), hle_export!(WaitForSingleObjectEx), hle_export!(WaitForMultipleObjects)]);
    }
    HleModule { name: "waits", dlls: &["kernel32.dll", "kernelbase.dll", "api-ms-win-core-synch-*"], exports }
}
