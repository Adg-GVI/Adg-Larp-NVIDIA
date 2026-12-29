//! C3LIVE: where the threads stand, asked for while the game runs (docs/topics/live.md "Where the time and the memory go"): the looks of
//! `super::places` for as long as the asker wants them, in the same form (`probes/pcs.py` reads both), and with them what
//! the threads that wait stand at. A dev build's alone.

use super::*;

/// Cycles since the look before from which a thread is stopped and read, as `super::places`.
const RAN: u64 = 60_000;

struct Thread {
    handle: usize,
    kind: u16,
    cycles: u64,
    top: usize,
}

impl Drop for Thread {
    fn drop(&mut self) {
        // SAFETY: our own handle.
        unsafe { CloseHandle(self.handle as HANDLE) };
    }
}

/// The modules met so far, kept from one asking to the next: their names' places stay.
static MET: Mutex<Option<Modules>> = Mutex::new(None);

/// Looks for `ms`, one each `every_us`: `frames <n> hz <n> looks <n> running <threads a look>`, `= <kind> <cycles>` for each
/// kind of thread, then the places: kind, module, place, two callers, weight. A thread of the kinds in `waits` that waits is
/// read too: its kind is `wait:<kind>` there, its weight the time it stood.
pub fn sample(ms: u64, every_us: u64, waits: &[String]) -> String {
    use std::fmt::Write;
    use windows_sys::Win32::System::Diagnostics::Debug::{CONTEXT, CONTEXT_CONTROL_AMD64, CONTEXT_INTEGER_AMD64, GetThreadContext};
    use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows_sys::Win32::System::Threading::{GetThreadPriority, ResumeThread, SetThreadPriority, SuspendThread};
    #[repr(C, align(16))]
    struct Aligned(CONTEXT);
    let mut met = MET.lock().unwrap_or_else(|e| e.into_inner());
    let modules = met.get_or_insert_with(|| Modules(Vec::new()));
    // SAFETY: the process's own module, plain queries of this thread.
    let (own, me, priority) = unsafe { (GetModuleHandleW(std::ptr::null()) as usize, GetCurrentThreadId(), GetThreadPriority(GetCurrentThread())) };
    let title = TITLE[0].load(Relaxed);
    if title != 0 && modules.cached(title).is_none() {
        modules.insert(title, 0, "title".to_owned());
    }
    over_all();
    let mut threads: HashMap<u32, Thread> = HashMap::new();
    let mut kinds: Vec<String> = Vec::new();
    let mut waiting: HashMap<u16, u16> = HashMap::new();
    let mut places: HashMap<(u16, u16, u32, [u64; 2]), u64> = HashMap::new();
    let mut taken: HashMap<u16, u64> = HashMap::new();
    let mut copy = vec![0u8; STACK_COPY];
    let (first, began, clock) = (crate::queue::presented(), Instant::now(), tsc());
    let (mut last, mut looks, mut ran) = (clock, 0u64, 0u64);
    while began.elapsed().as_millis() < u128::from(ms) {
        if looks.is_multiple_of(500) {
            let ids = snapshot();
            threads.retain(|tid, _| ids.contains(tid));
            for tid in ids.into_iter().filter(|tid| *tid != me) {
                if threads.contains_key(&tid) {
                    continue;
                }
                // SAFETY: plain open of a thread of this process.
                let handle = unsafe { OpenThread(THREAD_SUSPEND_RESUME | THREAD_GET_CONTEXT | THREAD_QUERY_LIMITED_INFORMATION | THREAD_SET_LIMITED_INFORMATION, 0, tid) };
                if handle.is_null() {
                    continue;
                }
                let name = places::kind_of(tid, handle);
                let kind = kinds.iter().position(|k| *k == name).unwrap_or_else(|| {
                    kinds.push(name);
                    kinds.len() - 1
                });
                threads.insert(tid, Thread { handle: handle as usize, kind: kind as u16, cycles: cycles_of(handle as usize), top: 0 });
            }
        }
        std::thread::sleep(std::time::Duration::from_micros(every_us));
        looks += 1;
        let now = tsc();
        let wall = now - std::mem::replace(&mut last, now);
        for t in threads.values_mut() {
            let c = cycles_of(t.handle);
            let grew = c.wrapping_sub(std::mem::replace(&mut t.cycles, c));
            *taken.entry(t.kind).or_default() += grew;
            let watched = waits.contains(&kinds[usize::from(t.kind)]);
            if grew < RAN && !watched {
                continue;
            }
            // SAFETY: a thread of this process, stopped only for the read of its registers and the copy of its stack from its
            // stack pointer up (committed memory, to the top of its region): no allocation and no lock meanwhile.
            let over = Raised::new(t.handle as HANDLE);
            let (context, copied) = unsafe {
                let mut context: Aligned = std::mem::zeroed();
                context.0.ContextFlags = CONTEXT_CONTROL_AMD64 | CONTEXT_INTEGER_AMD64;
                if SuspendThread(t.handle as HANDLE) == u32::MAX {
                    continue;
                }
                let good = GetThreadContext(t.handle as HANDLE, &mut context.0) != 0;
                let mut copied = 0;
                if good {
                    let rsp = context.0.Rsp as usize;
                    if t.top == 0 || rsp >= t.top {
                        t.top = stack_top(rsp);
                    }
                    copied = t.top.saturating_sub(rsp).min(STACK_COPY);
                    std::ptr::copy_nonoverlapping(rsp as *const u8, copy.as_mut_ptr(), copied);
                }
                ResumeThread(t.handle as HANDLE);
                if !good {
                    continue;
                }
                (context, copied)
            };
            drop(over);
            let rip = context.0.Rip as usize;
            let runs = grew >= RAN && !after_syscall(rip);
            if !runs && !watched {
                continue;
            }
            ran += u64::from(runs);
            let (module, rva) = modules.at(rip, own).map_or((u16::MAX, 0), |m| (m.index, (rip - m.begin) as u32));
            let stack = StackCopy { at: context.0.Rsp as usize, bytes: &copy[..copied] };
            let from = callers(&context.0, &stack, modules, own);
            let kind = if runs {
                t.kind
            } else {
                *waiting.entry(t.kind).or_insert_with(|| {
                    kinds.push(format!("wait:{}", kinds[usize::from(t.kind)]));
                    (kinds.len() - 1) as u16
                })
            };
            *places.entry((kind, module, rva, [from[0], from[1]])).or_default() += wall;
        }
    }
    // SAFETY: this thread's own priority, given back.
    unsafe { SetThreadPriority(GetCurrentThread(), priority) };
    let hz = (tsc() - clock) as f64 / began.elapsed().as_secs_f64();
    let names = MODULE_NAMES.lock().unwrap_or_else(|e| e.into_inner()).clone();
    let mut text = format!(
        "frames {} hz {hz:.0} looks {looks} running {:.2} live\n",
        crate::queue::presented().saturating_sub(first),
        ran as f64 / looks.max(1) as f64
    );
    for (&kind, cycles) in &taken {
        let _ = writeln!(text, "= {} {cycles}", kinds[usize::from(kind)]);
    }
    let from = |f: u64| match f >> 32 {
        1 => format!("title+{:x}", f as u32),
        2 => format!("larp+{:x}", f as u32),
        _ => "-".to_owned(),
    };
    for ((kind, module, rva, by), cycles) in &places {
        let name = names.get(usize::from(*module)).map_or("?", String::as_str).replace(' ', "_");
        let _ = writeln!(text, "{} {name} {rva:x} {} {} {cycles}", kinds[usize::from(*kind)], from(by[0]), from(by[1]));
    }
    text
}

/// Every thread now, a line each: `thread <tid> <kind> <priority> <name>`.
pub fn threads() -> String {
    places::threads()
}
