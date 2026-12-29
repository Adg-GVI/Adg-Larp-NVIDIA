//! C3LMB: `LARP_PCS=<file>` (with `LARP_SIXTY` 1 or 2): where every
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
//!
//! C3CPU: the sampler stands over all other threads and so does a thread
//! it stops ([`Raised`]). Job threads count a second time by the job they run
//! (`job:<function>`), and `LARP_PCS_PASS=<n>` keeps the looks to that pass of
//! the bench, so that another one flies without them.
//!
//! C4MESH: with `LARP_PCS_STATES=1` the looks count in the bench's passes from the second on, those of each state of the cuts in a
//! file of its own (`<file>.1`, `.2` ..., the state's name in the first line): two forms of one thing, flown by turns, side by side.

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
pub(super) fn kind(companion: bool, role: Role, entry: usize, name: &str) -> String {
    match role {
        _ if companion => "comp".into(),
        Role::TitleOther => format!("title@{:#x}", 0x1_4000_0000usize + entry),
        Role::Render | Role::Recording | Role::Submit | Role::Update | Role::Jobs => role_name(role as usize).to_owned(),
        _ => tail::group_of(name),
    }
}

pub(super) fn kind_of(tid: u32, handle: HANDLE) -> String {
    let companion = COMPANION_TIDS.lock().unwrap_or_else(|e| e.into_inner()).contains(&tid);
    let (role, entry) = registered(tid).unwrap_or((Role::Unknown, 0));
    kind(companion, role, entry, &description(handle))
}

/// C3CPU: every thread now, a line each: `thread <tid> <kind> <priority> <name>`.
pub(super) fn threads() -> String {
    use std::fmt::Write;
    let mut text = String::new();
    for tid in snapshot() {
        // SAFETY: plain open of a thread of this process, asked and closed.
        unsafe {
            let handle = OpenThread(THREAD_QUERY_LIMITED_INFORMATION, 0, tid);
            if !handle.is_null() {
                let priority = windows_sys::Win32::System::Threading::GetThreadPriority(handle);
                let _ = writeln!(text, "thread {tid} {} {priority} {}", kind_of(tid, handle), description(handle));
                CloseHandle(handle);
            }
        }
    }
    text
}

/// `LARP_PCS_PASS`: whether the looks are asked for now, and whether they are over.
fn pass() -> (bool, bool) {
    static PASS: OnceLock<Option<u32>> = OnceLock::new();
    static SEEN: AtomicBool = AtomicBool::new(false);
    let Some(wanted) = *PASS.get_or_init(|| std::env::var("LARP_PCS_PASS").ok().and_then(|v| v.trim().parse().ok())) else {
        return (true, false);
    };
    let now = BENCH_PASS.load(Relaxed) == wanted;
    if now {
        SEEN.store(true, Relaxed);
    }
    (now, !now && SEEN.load(Relaxed))
}

/// What the looks under one state of the cuts found.
#[derive(Default)]
struct Found {
    /// The state, its cuts by name; empty without `LARP_PCS_STATES`.
    cuts: &'static str,
    places: HashMap<Place, u64>,
    taken: HashMap<u16, u64>,
    frames: u32,
    looks: u64,
    ran: u64,
}

/// Which of `found` the look now belongs to. With `LARP_PCS_STATES` the first is for looks that count for nothing.
fn state(found: &mut Vec<Found>) -> usize {
    static STATES: OnceLock<bool> = OnceLock::new();
    if found.is_empty() {
        found.push(Found::default());
    }
    if !*STATES.get_or_init(|| std::env::var("LARP_PCS_STATES").is_ok_and(|v| v.trim() == "1")) || BENCH_PASS.load(Relaxed) < 2 {
        return 0;
    }
    let cuts = cut_name(cuts_now());
    found.iter().skip(1).position(|f| f.cuts == cuts).map_or_else(
        || {
            found.push(Found { cuts, ..Found::default() });
            found.len() - 1
        },
        |n| n + 1,
    )
}

fn look(file: &str) {
    use windows_sys::Win32::System::Diagnostics::Debug::{CONTEXT, CONTEXT_CONTROL_AMD64, CONTEXT_INTEGER_AMD64, GetThreadContext};
    use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows_sys::Win32::System::Threading::{ResumeThread, SuspendThread};
    #[repr(C, align(16))]
    struct Aligned(CONTEXT);
    std::thread::sleep(FROM);
    while !pass().0 {
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    over_all();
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
    let mut jobs_run: HashMap<u32, u16> = HashMap::new();
    let mut found: Vec<Found> = Vec::new();
    let mut copy = vec![0u8; STACK_COPY];
    let mut made = tail::made();
    let mut looks = 0u64;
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
                let handle = unsafe { OpenThread(THREAD_SUSPEND_RESUME | THREAD_GET_CONTEXT | THREAD_QUERY_LIMITED_INFORMATION | THREAD_SET_LIMITED_INFORMATION, 0, tid) };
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
        let look = Instant::now();
        let now = tsc();
        let wall = now - last;
        last = now;
        let n = state(&mut found);
        let Found { places, taken, frames, looks: of_state, ran, .. } = &mut found[n];
        let presents = tail::made();
        *frames += presents.wrapping_sub(std::mem::replace(&mut made, presents));
        *of_state += 1;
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
            let over = Raised::new(t.handle as HANDLE);
            let job;
            let (context, copied) = unsafe {
                let mut context: Aligned = std::mem::zeroed();
                context.0.ContextFlags = CONTEXT_CONTROL_AMD64 | CONTEXT_INTEGER_AMD64;
                if SuspendThread(t.handle as HANDLE) == u32::MAX {
                    continue;
                }
                let good = GetThreadContext(t.handle as HANDLE, &mut context.0) != 0;
                // (While it stands: the job it is in now.)
                job = jobs::job_of(tid);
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
            if !runs && item.is_none() {
                continue;
            }
            *ran += u64::from(runs);
            let (module, rva) = modules.at(rip, own).map_or((u16::MAX, 0), |m| (m.index, (rip - m.begin) as u32));
            let stack = StackCopy { at: context.0.Rsp as usize, bytes: &copy[..copied] };
            let from = callers(&context.0, &stack, &mut modules, own);
            if runs {
                *places.entry((t.kind, module, rva, [from[0], from[1]])).or_default() += wall;
                if let Some(function) = job {
                    let kind = *jobs_run.entry(function).or_insert_with(|| {
                        kinds.push(format!("job:{function:#x}"));
                        (kinds.len() - 1) as u16
                    });
                    *places.entry((kind, module, rva, [from[0], from[1]])).or_default() += wall;
                }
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
        looked(1, look);
        let over = pass().1;
        if wrote.elapsed().as_secs() >= 10 || over {
            wrote = Instant::now();
            if let [all] = &found[..] {
                write(file, &kinds, all);
            }
            for (n, state) in found.iter().enumerate().skip(1) {
                write(&format!("{file}.{n}"), &kinds, state);
            }
        }
        if over {
            return;
        }
    }
}

/// `frames <n> hz <n> looks <n> running <threads a look> <the state's cuts>`, a line a kind (`= <kind> <cycles>`), then a line a place:
/// kind, module, place, callers, weight.
fn write(file: &str, kinds: &[String], found: &Found) {
    use std::fmt::Write;
    let Found { cuts, places, taken, frames, looks, ran } = found;
    let names = MODULE_NAMES.lock().unwrap_or_else(|e| e.into_inner()).clone();
    let mut text = format!(
        "frames {frames} hz {} looks {looks} running {:.2} {cuts}\n",
        HZ.load(Relaxed),
        *ran as f64 / (*looks).max(1) as f64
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
