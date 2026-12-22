//! CGBJ C3LMB: `LARP_PCS=<file>` (with `LARP_SIXTY` 1 or 2): where every
//! thread of the process stands while it runs, instruction by instruction.
//! `docs/topics/core3-sixty-line.md` "Places"; `probes/pcs.py` reads it.
//!
//! The sampler of `LARP_SIXTY=2` gives a thread's cycles since the look
//! before to the function it stands in now: right for the threads that run
//! through, wrong for one that ran and waits again (run c3lmb10: 135 ms a
//! frame of the title's job threads "in" `NtWaitForAlertByThreadId`). Here a
//! thread counts only if it ran since the look before ([`RAN`]) and stands
//! outside a system call, and a place's weight says only its share of its
//! kind of thread: a thread that waits for a processor stands at a place too
//! (run c3lmb13 gave the driver's background compiler 233 ms a frame that
//! had 40). What a kind took is the sum of its threads' cycles, a line of
//! its own (`= <kind> <cycles>`), by which the reader scales the shares.
//! Each place has the two title or layer frames that called it.

use super::*;

/// From here on: a run's loading is not its play.
const FROM: std::time::Duration = std::time::Duration::from_secs(90);
/// Between looks.
const EVERY: std::time::Duration = std::time::Duration::from_millis(3);
/// Cycles since the look before from which a thread is stopped and read: more than a stop costs it.
const RAN: u64 = 60_000;

/// Kind of thread, module, place in it, its callers ([`callers`]).
type Place = (u16, u16, u32, [u64; 2]);

struct Thread {
    handle: usize,
    kind: u16,
    cycles: u64,
    top: usize,
}

pub(super) fn begin() {
    let Some(file) = std::env::var("LARP_PCS").ok().filter(|v| !v.is_empty()) else { return };
    let _ = std::thread::Builder::new().name("larp-sixty-places".into()).spawn(move || look(&file));
}

/// The kind of a thread: its role, a title thread's function, or its name without the number.
fn kind_of(tid: u32, handle: HANDLE) -> String {
    if COMPANION_TIDS.lock().unwrap_or_else(|e| e.into_inner()).contains(&tid) {
        return "comp".into();
    }
    match registered(tid) {
        Some((Role::TitleOther, entry)) => format!("title@{:#x}", 0x1_4000_0000usize + entry),
        Some((role, _)) if role != Role::Unknown => role_name(role as usize).to_owned(),
        _ => tail::group_of(&description(handle)),
    }
}

fn look(file: &str) {
    use windows_sys::Win32::System::Diagnostics::Debug::{CONTEXT, CONTEXT_CONTROL_AMD64, CONTEXT_INTEGER_AMD64, GetThreadContext};
    use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows_sys::Win32::System::Threading::{ResumeThread, SuspendThread};
    #[repr(C, align(16))]
    struct Aligned(CONTEXT);
    std::thread::sleep(FROM);
    // SAFETY: the process's own module; a plain query.
    let (own, me) = unsafe { (GetModuleHandleW(std::ptr::null()) as usize, GetCurrentThreadId()) };
    let mut modules = Modules(Vec::new());
    let title = TITLE[0].load(Relaxed);
    if title != 0 {
        modules.insert(title, 0, "title".to_owned());
    }
    let mut threads: HashMap<u32, Thread> = HashMap::new();
    let mut kinds: Vec<String> = Vec::new();
    // The kinds of the draw lists being recorded: a sample in one counts there too, waits among them.
    let mut lists: HashMap<(u64, u64, u64), u16> = HashMap::new();
    let mut waits: HashMap<u32, u16> = HashMap::new();
    let mut places: HashMap<Place, u64> = HashMap::new();
    let mut taken: HashMap<u16, u64> = HashMap::new();
    let mut copy = vec![0u8; STACK_COPY];
    let began = tail::made();
    let (mut looks, mut ran) = (0u64, 0u64);
    let mut last = tsc();
    let mut wrote = Instant::now();
    loop {
        if looks.is_multiple_of(300) {
            let ids = snapshot();
            threads.retain(|tid, t| {
                let there = ids.contains(tid);
                if !there {
                    // SAFETY: our own handle.
                    unsafe { CloseHandle(t.handle as HANDLE) };
                }
                there
            });
            for tid in ids {
                if tid == me || threads.contains_key(&tid) {
                    continue;
                }
                // SAFETY: plain open of a thread of this process.
                let handle = unsafe { OpenThread(THREAD_SUSPEND_RESUME | THREAD_GET_CONTEXT | THREAD_QUERY_LIMITED_INFORMATION, 0, tid) };
                if handle.is_null() {
                    continue;
                }
                let name = kind_of(tid, handle);
                let kind = kinds.iter().position(|k| *k == name).unwrap_or_else(|| {
                    kinds.push(name);
                    kinds.len() - 1
                });
                threads.insert(tid, Thread { handle: handle as usize, kind: kind as u16, cycles: cycles_of(handle as usize), top: 0 });
            }
        }
        std::thread::sleep(EVERY);
        looks += 1;
        let now = tsc();
        let wall = now - last;
        last = now;
        for (&tid, t) in &mut threads {
            let c = cycles_of(t.handle);
            let grew = c.wrapping_sub(std::mem::replace(&mut t.cycles, c));
            *taken.entry(t.kind).or_default() += grew;
            let item = item_of(tid);
            if grew < RAN && item.is_none() {
                continue;
            }
            // SAFETY: a thread of this process, stopped only for the read of its registers and the copy of its stack
            // from its stack pointer up (committed memory, to the top of its region): no allocation and no lock meanwhile.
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
            let rip = context.0.Rip as usize;
            let runs = grew >= RAN && !after_syscall(rip);
            if !runs && item.is_none() {
                continue;
            }
            ran += u64::from(runs);
            let (module, rva) = modules.at(rip, own).map_or((u16::MAX, 0), |m| (m.index, (rip - m.begin) as u32));
            let stack = StackCopy { at: context.0.Rsp as usize, bytes: &copy[..copied] };
            let from = callers(&context.0, &stack, &mut modules, own);
            if runs {
                *places.entry((t.kind, module, rva, [from[0], from[1]])).or_default() += wall;
                // And what the update thread waits for: the job threads' places while it waits at one.
                let at = items::UPDATE_AT.load(Relaxed);
                if at != 0 && kinds[usize::from(t.kind)] == "jobs" {
                    let kind = *waits.entry(at).or_insert_with(|| {
                        kinds.push(format!("upd:{at:#x}"));
                        (kinds.len() - 1) as u16
                    });
                    *places.entry((kind, module, rva, [from[0], from[1]])).or_default() += wall;
                }
            }
            if let Some(ItemKey(f, a, b)) = item {
                let kind = *lists.entry((f as u64, a as u64, b as u64)).or_insert_with(|| {
                    kinds.push(format!("rec:{f:#x}/{a}/{b}"));
                    (kinds.len() - 1) as u16
                });
                *places.entry((kind, module, rva, [from[0], from[1]])).or_default() += wall;
            }
        }
        if wrote.elapsed().as_secs() >= 10 {
            wrote = Instant::now();
            write(file, &kinds, &places, &taken, tail::made().wrapping_sub(began), looks, ran);
        }
    }
}

/// `frames <n> hz <n> looks <n> running <threads a look>`, a line a kind (`= <kind> <cycles>`), then a line a place:
/// kind, module, place, callers, weight.
fn write(file: &str, kinds: &[String], places: &HashMap<Place, u64>, taken: &HashMap<u16, u64>, frames: u32, looks: u64, ran: u64) {
    use std::fmt::Write;
    let names = MODULE_NAMES.lock().unwrap_or_else(|e| e.into_inner()).clone();
    let mut text = format!(
        "frames {frames} hz {} looks {looks} running {:.2}\n",
        HZ.load(Relaxed),
        ran as f64 / looks.max(1) as f64
    );
    for (&kind, cycles) in taken {
        let _ = writeln!(text, "= {} {cycles}", kinds.get(usize::from(kind)).map_or("?", String::as_str));
    }
    let from = |f: u64| match f >> 32 {
        1 => format!("title+{:x}", f as u32),
        2 => format!("larp+{:x}", f as u32),
        _ => "-".to_owned(),
    };
    for (&(kind, module, rva, by), cycles) in places {
        let name = names.get(usize::from(module)).map_or("?", String::as_str).replace(' ', "_");
        let kind = kinds.get(usize::from(kind)).map_or("?", String::as_str);
        let _ = writeln!(text, "{kind} {name} {rva:x} {} {} {cycles}", from(by[0]), from(by[1]));
    }
    if let Err(e) = std::fs::write(file, text) {
        tracing::warn!(file, "sixty: the places were not written: {e}");
    }
}
