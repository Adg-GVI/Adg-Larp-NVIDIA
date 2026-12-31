//! Where every thread is: `LARP_STACKS=<seconds>[,<seconds>...]` prints
//! each thread's unwound stack as `module+rva` that many seconds after
//! [`dump_stacks_on_schedule`], to find what a title waits on.

use std::ffi::c_void;
use std::time::{Duration, Instant};

use windows_sys::Wdk::System::Threading::{
    NtQueryInformationThread, ThreadBasicInformation, ThreadQuerySetWin32StartAddress,
};
use windows_sys::Win32::Foundation::{CloseHandle, HANDLE, INVALID_HANDLE_VALUE, LocalFree};
use windows_sys::Win32::System::Diagnostics::Debug::{
    CONTEXT, CONTEXT_FULL_AMD64, GetThreadContext,
};
use windows_sys::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, TH32CS_SNAPTHREAD, THREADENTRY32, Thread32First, Thread32Next,
};
use windows_sys::Win32::System::Threading::{
    GetCurrentProcessId, GetCurrentThread, GetCurrentThreadId, GetThreadDescription,
    GetThreadPriority, OpenThread, ResumeThread, SetThreadPriority, SuspendThread,
    THREAD_GET_CONTEXT, THREAD_PRIORITY_TIME_CRITICAL, THREAD_QUERY_INFORMATION,
    THREAD_SET_LIMITED_INFORMATION, THREAD_SUSPEND_RESUME,
};

use crate::crash::{MAX_FRAMES, locate, unwind_into};

/// Reads `LARP_STACKS` and, if set, starts a thread that prints every
/// thread's stack at each listed time (seconds from now).
pub fn dump_stacks_on_schedule() {
    let Ok(list) = std::env::var("LARP_STACKS") else {
        return;
    };
    let mut times: Vec<f64> = list
        .split(',')
        .filter_map(|t| t.trim().parse().ok())
        .collect();
    times.sort_by(f64::total_cmp);
    let start = Instant::now();
    std::thread::spawn(move || {
        for t in times {
            let at = Duration::from_secs_f64(t.max(0.0));
            std::thread::sleep(at.saturating_sub(start.elapsed()));
            dump_stacks();
        }
    });
}

/// `THREAD_BASIC_INFORMATION` (ntddk).
#[repr(C)]
struct BasicInfo {
    exit_status: i32,
    teb: *const usize,
    client_id: [usize; 2],
    affinity: usize,
    priority: i32,
    base_priority: i32,
}

/// `GetThreadContext` wants a 16-byte aligned context.
#[repr(C, align(16))]
struct Aligned(CONTEXT);

/// Prints every other thread's stack to stderr ([`stack_lines`]).
pub fn dump_stacks() {
    let (lines, longest) = stack_lines(true);
    eprintln!("larp: stacks of {} threads, the longest stood {longest:.1?} for it", lines.len());
    for line in lines {
        eprintln!("  {line}");
    }
}

/// C3ERRORS (docs/topics/core3-additions.md "Errors"): every other
/// thread of the process, one line each: its id, name, start, priority and
/// unwound stack as `module+rva`, innermost first; and (C3HUNT) the longest
/// any one of them stood for it. Each thread is suspended only while its
/// context is read and unwound into a buffer allocated beforehand (it may hold
/// the heap lock).
///
/// C3HUNT: `raise`: while a thread stands, it and this one stand over all
/// others ([`Raised`]); its line has its own priority, read before.
pub fn stack_lines(raise: bool) -> (Vec<String>, Duration) {
    let mut lines = Vec::new();
    let mut longest = Duration::ZERO;
    // SAFETY: plain queries and a snapshot of this process's threads.
    let (me, process, snapshot) = unsafe {
        (
            GetCurrentThreadId(),
            GetCurrentProcessId(),
            CreateToolhelp32Snapshot(TH32CS_SNAPTHREAD, 0),
        )
    };
    if snapshot == INVALID_HANDLE_VALUE {
        return (lines, longest);
    }
    let mut ids = Vec::new();
    // SAFETY: zeroed is a valid THREADENTRY32; its size is set before use.
    let mut entry: THREADENTRY32 = unsafe { std::mem::zeroed() };
    entry.dwSize = size_of::<THREADENTRY32>() as u32;
    // SAFETY: `snapshot` is open; `entry` is sized.
    let mut more = unsafe { Thread32First(snapshot, &mut entry) } != 0;
    while more {
        if entry.th32OwnerProcessID == process && entry.th32ThreadID != me {
            ids.push(entry.th32ThreadID);
        }
        // SAFETY: as above.
        more = unsafe { Thread32Next(snapshot, &mut entry) } != 0;
    }
    // SAFETY: we opened it.
    unsafe { CloseHandle(snapshot) };
    for id in ids {
        // SAFETY: opens a thread of our own process.
        let thread = unsafe {
            OpenThread(
                THREAD_SUSPEND_RESUME
                    | THREAD_GET_CONTEXT
                    | THREAD_QUERY_INFORMATION
                    | THREAD_SET_LIMITED_INFORMATION,
                0,
                id,
            )
        };
        if thread.is_null() {
            continue;
        }
        let (frames, (priority, base), stood) = frames_of(thread, raise);
        longest = longest.max(stood);
        let stack: Vec<String> = frames.into_iter().map(|pc| locate(pc as usize)).collect();
        lines.push(format!(
            "thread {id} \"{}\" start {} priority {priority} (base {base}): {}",
            name_of(thread),
            locate(start_of(thread)),
            if stack.is_empty() { "no stack read".into() } else { stack.join(" < ") }
        ));
        // SAFETY: we opened it.
        unsafe { CloseHandle(thread) };
    }
    (lines, longest)
}

/// C3HUNT: the stack of one thread of the process, as [`stack_lines`] reads each; `None`: it is gone, or gave none.
pub fn stack_of(id: u32) -> Option<String> {
    let rights = THREAD_SUSPEND_RESUME | THREAD_GET_CONTEXT | THREAD_QUERY_INFORMATION | THREAD_SET_LIMITED_INFORMATION;
    // SAFETY: opens a thread of our own process.
    let thread = unsafe { OpenThread(rights, 0, id) };
    if thread.is_null() {
        return None;
    }
    let (frames, _, _) = frames_of(thread, true);
    // SAFETY: we opened it.
    unsafe { CloseHandle(thread) };
    let stack: Vec<String> = frames.into_iter().map(|pc| locate(pc as usize)).collect();
    (!stack.is_empty()).then(|| stack.join(" < "))
}

/// C3HUNT (docs/topics/core3-sixty-line.md "Long frames"): a thread stands over all
/// others until this is dropped, then has its own priority again unless someone
/// has set another meanwhile.
///
/// Both ends of a look need it. The thread that takes the stacks: put off its
/// processor by the title's workers between the stop and the going on, it leaves
/// the stopped thread standing for as long as it waits, be that the sound's or
/// one that holds a lock the sound needs. The one stopped: `GetThreadContext`
/// runs in it (a kernel call queued to it), so it too must get a processor
/// (`larp-gpu` `sixty.rs`, whose samplers do the same). Leaving out the sound's
/// own threads would not help where another holds what they need, and their
/// stacks are asked for in a stall like any other.
struct Raised {
    thread: HANDLE,
    own: Option<i32>,
}

impl Raised {
    fn new(thread: HANDLE) -> Raised {
        // SAFETY: a thread's handle with query and set rights, or this thread.
        let own = unsafe {
            let own = GetThreadPriority(thread);
            // (There already, or not to be asked, says 0x7FFFFFFF: left as it is.)
            (own < THREAD_PRIORITY_TIME_CRITICAL
                && SetThreadPriority(thread, THREAD_PRIORITY_TIME_CRITICAL) != 0)
                .then_some(own)
        };
        Raised { thread, own }
    }
}

impl Drop for Raised {
    fn drop(&mut self) {
        let Some(own) = self.own else { return };
        // SAFETY: as above.
        unsafe {
            if GetThreadPriority(self.thread) == THREAD_PRIORITY_TIME_CRITICAL {
                SetThreadPriority(self.thread, own);
            }
        }
    }
}

/// The thread's frames; its scheduling priority of the moment (0-31, with what
/// Windows adds for a while) and its own as set, from the process's (0: normal, -1:
/// below, 16: time-critical); and how long it stood for them.
fn frames_of(thread: HANDLE, raise: bool) -> (Vec<u64>, (i32, i32), Duration) {
    let mut frames = Vec::with_capacity(MAX_FRAMES);
    let mut info: BasicInfo = BasicInfo {
        exit_status: 0,
        teb: std::ptr::null(),
        client_id: [0; 2],
        affinity: 0,
        priority: 0,
        base_priority: 0,
    };
    // SAFETY: writes `info`, whose layout and size are the system's.
    let status = unsafe {
        NtQueryInformationThread(
            thread,
            ThreadBasicInformation,
            (&raw mut info).cast(),
            size_of::<BasicInfo>() as u32,
            std::ptr::null_mut(),
        )
    };
    if status != 0 || info.teb.is_null() {
        return (frames, (0, 0), Duration::ZERO);
    }
    // SAFETY: the TEB of a live thread of this process: its NT_TIB holds
    // the stack base at +8 and the stack limit at +0x10.
    let (high, low) = unsafe { (info.teb.add(1).read(), info.teb.add(2).read()) };
    // SAFETY: zeroed is a valid CONTEXT.
    let mut context = Aligned(unsafe { std::mem::zeroed() });
    context.0.ContextFlags = CONTEXT_FULL_AMD64;
    let priorities = (info.priority, info.base_priority);
    // C3HUNT: given back once the thread goes again, its own first.
    // SAFETY: this thread's own handle.
    let raised = raise.then(|| (Raised::new(thread), Raised::new(unsafe { GetCurrentThread() })));
    let began = Instant::now();
    // SAFETY: suspends, reads and resumes a thread that is not this one;
    // nothing between suspend and resume allocates or takes a lock the
    // thread could hold besides the unwinder's own.
    unsafe {
        if SuspendThread(thread) == u32::MAX {
            return (frames, priorities, Duration::ZERO);
        }
        if GetThreadContext(thread, &mut context.0) != 0 {
            unwind_into(context.0, low, high, &mut frames);
        }
        ResumeThread(thread);
    }
    let stood = began.elapsed();
    drop(raised);
    (frames, priorities, stood)
}

fn start_of(thread: HANDLE) -> usize {
    let mut start = 0usize;
    // SAFETY: writes one pointer-sized start address.
    unsafe {
        NtQueryInformationThread(
            thread,
            ThreadQuerySetWin32StartAddress,
            (&raw mut start).cast(),
            size_of::<usize>() as u32,
            std::ptr::null_mut(),
        )
    };
    start
}

fn name_of(thread: HANDLE) -> String {
    let mut name = std::ptr::null_mut();
    // SAFETY: the system allocates the string; we free it with LocalFree.
    unsafe {
        if GetThreadDescription(thread, &mut name) < 0 || name.is_null() {
            return String::new();
        }
        let len = (0..).take_while(|&i| *name.add(i) != 0).count();
        let text = String::from_utf16_lossy(std::slice::from_raw_parts(name, len));
        LocalFree(name.cast::<c_void>());
        text
    }
}

#[cfg(test)]
mod tests {
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::System::Threading::{CreateEventW, INFINITE, SetEvent, WaitForSingleObject};

    /// Blocks on `event` in a frame of its own, the test's stalled thread.
    #[inline(never)]
    fn stalled_here(event: usize) {
        // SAFETY: an event the test made and closes after this thread ends.
        unsafe { WaitForSingleObject(event as *mut core::ffi::c_void, INFINITE) };
        std::hint::black_box(event);
    }

    /// `module+0xrva` into its parts.
    fn parts(frame: &str) -> Option<(&str, usize)> {
        let (module, rva) = frame.trim().rsplit_once("+0x")?;
        Some((module, usize::from_str_radix(rva, 16).ok()?))
    }

    /// C3ERRORS: a thread of the test's own, blocked in a function of
    /// its own, is in the lines with its name, and its stack unwinds
    /// through the system's wait into that function and the test's module.
    #[test]
    fn a_stalled_thread_names_its_stack() {
        // SAFETY: a manual-reset event, not signalled.
        let event = unsafe { CreateEventW(std::ptr::null(), 1, 0, std::ptr::null()) } as usize;
        assert_ne!(event, 0);
        let thread = std::thread::Builder::new()
            .name("larp-stacks-test-stalled".into())
            .spawn(move || stalled_here(event))
            .unwrap();
        std::thread::sleep(std::time::Duration::from_millis(300));
        let (lines, longest) = super::stack_lines(true);
        assert!(longest > std::time::Duration::ZERO, "how long the threads stood is measured");
        // SAFETY: the event above; the thread ends, then the event goes.
        unsafe { SetEvent(event as *mut core::ffi::c_void) };
        thread.join().unwrap();
        // SAFETY: as above.
        unsafe { CloseHandle(event as *mut core::ffi::c_void) };

        let line = lines.iter().find(|l| l.contains("\"larp-stacks-test-stalled\"")).expect("the stalled thread's line");
        // An incremental link's thunk (`jmp rel32`) is followed to the code.
        let mut at = stalled_here as *const () as usize;
        // SAFETY: the function's first bytes, code of this test.
        unsafe {
            if *(at as *const u8) == 0xE9 {
                let rel = (at as *const u8).add(1).cast::<i32>().read_unaligned() as isize;
                at = (at + 5).wrapping_add_signed(rel);
            }
        }
        let located = crate::crash::locate(at);
        let (module, entry) = parts(&located).expect("the function's module");
        let (_, stack) = line.split_once("): ").expect("a stack");
        let frames: Vec<&str> = stack.split(" < ").collect();
        assert!(frames.len() >= 3, "{line}");
        assert!(
            frames.iter().filter_map(|f| parts(f)).any(|(m, rva)| m == module && rva > entry && rva < entry + 0x200),
            "no frame in stalled_here ({module}+{entry:#x}): {line}"
        );
        assert!(frames[0].starts_with("ntdll.dll+"), "{line}");
    }

    /// C3HUNT: with twice as many threads at work as the PC has processors, no
    /// thread stands long for its stack (printed beside it: how long one does
    /// when who takes it has to wait for a processor in between); and each has
    /// its own priority again after, which is the one its line says.
    #[test]
    fn a_thread_stands_briefly_on_a_busy_pc_and_has_its_priority_again() {
        use std::sync::Arc;
        use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
        use windows_sys::Win32::System::Threading::{
            GetCurrentThread, GetThreadPriority, SetThreadPriority, THREAD_PRIORITY_BELOW_NORMAL,
        };
        let go_on = Arc::new(AtomicBool::new(true));
        let at_work = 2 * std::thread::available_parallelism().unwrap().get();
        let busy: Vec<_> = (0..at_work)
            .map(|_| {
                let go_on = go_on.clone();
                std::thread::spawn(move || {
                    while go_on.load(Relaxed) {
                        std::hint::spin_loop();
                    }
                })
            })
            .collect();
        let low = {
            let go_on = go_on.clone();
            let look = move || {
                // SAFETY: this thread's own priority.
                unsafe { SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_BELOW_NORMAL) };
                while go_on.load(Relaxed) {
                    std::thread::sleep(std::time::Duration::from_millis(5));
                }
                // SAFETY: as above.
                unsafe { GetThreadPriority(GetCurrentThread()) }
            };
            std::thread::Builder::new().name("larp-stacks-test-low".into()).spawn(look).unwrap()
        };
        std::thread::sleep(std::time::Duration::from_millis(300));
        // SAFETY: this thread's own priority.
        let mine = unsafe { GetThreadPriority(GetCurrentThread()) };
        let took = |raise: bool| {
            let began = std::time::Instant::now();
            let (lines, longest) = super::stack_lines(raise);
            (lines, longest, began.elapsed())
        };
        let (_, plain, plain_all) = took(false);
        let (lines, raised, raised_all) = took(true);
        // SAFETY: as above.
        let mine_after = unsafe { GetThreadPriority(GetCurrentThread()) };
        go_on.store(false, Relaxed);
        busy.into_iter().for_each(|t| t.join().unwrap());
        println!(
            "    larp_loader::stacks: {} threads, {at_work} at work: the longest stood {plain:.2?} (all in {plain_all:.0?}) as \
             they are, {raised:.2?} (all in {raised_all:.0?}) raised",
            lines.len()
        );
        assert_eq!(low.join().unwrap(), THREAD_PRIORITY_BELOW_NORMAL, "its own again");
        assert_eq!(mine_after, mine, "this thread's too");
        let named = |l: &&String| l.contains("\"larp-stacks-test-low\"");
        let line = lines.iter().find(named).expect("its line");
        assert!(line.contains("(base -1)"), "its own, not the one it stood with: {line}");
        assert!(raised < std::time::Duration::from_millis(5), "{raised:?}; as they are {plain:?}");
    }
}
