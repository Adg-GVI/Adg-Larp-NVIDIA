//! C3MENU3: detours that several of ours share (docs/topics/addons.md "Hooks").
//!
//! [`crate::detour`] puts one hook on a function: a second one finds the first one's jump and is refused. The add-ons
//! know nothing of each other, so they [`attach`] here instead: the first hook on a function is a detour, and each
//! later one is put in front of it and gets the one before as what it calls on ("original"). The last attached runs
//! first; every one of them calls on, or decides not to, and the function itself is the last in the row.
//!
//! An add-on that could not be put in whole takes its hooks out again ([`undo`]), before any title code runs.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Mutex, MutexGuard};

use crate::callhook;
use crate::detour::{DetourError, detour};

struct Row {
    target: usize,
    displaced: Vec<u8>,
    /// What stood there before the first hook: the displaced bytes, or a jump linked into the file.
    was: Vec<u8>,
    /// Where the relay's jump reads the first hook's address.
    first: usize,
    /// Who hooked it and with what, in the order they did.
    hooks: Vec<(&'static str, usize)>,
}

impl Row {
    fn names(&self) -> Vec<&'static str> {
        self.hooks.iter().map(|h| h.0).collect()
    }
}

static ROWS: Mutex<Vec<Row>> = Mutex::new(Vec::new());

fn rows() -> MutexGuard<'static, Vec<Row>> {
    ROWS.lock().unwrap_or_else(|e| e.into_inner())
}

/// Puts `hook` of `who` in front of the function at `target`, and into `original` what it is to call to go on. The
/// other arguments and the errors are [`detour`]'s; every hook of a function names the same `displaced` bytes.
///
/// # Safety
/// As [`detour`]: the title is mapped and none of its code runs yet, `hook` has the function's signature.
pub unsafe fn attach(
    target: usize,
    displaced: &[u8],
    rip_relative: &[usize],
    hook: usize,
    original: &AtomicUsize,
    who: &'static str,
) -> Result<(), DetourError> {
    let mut rows = rows();
    if let Some(row) = rows.iter_mut().find(|r| r.target == target) {
        if row.displaced != displaced {
            return Err(DetourError::OtherCode(target));
        }
        // SAFETY: the relay's own eight bytes, in our page, which no code runs yet.
        unsafe {
            original.store((row.first as *const usize).read_unaligned(), Ordering::Release);
            callhook::write_code(row.first, &(hook as u64).to_le_bytes()).map_err(|_| DetourError::Protect(row.first))?;
        }
        tracing::info!("hooks: {who} in front of {} at {target:#x}", row.names().join(", "));
        row.hooks.push((who, hook));
        return Ok(());
    }
    // SAFETY: the caller's promise.
    unsafe { detour(target, displaced, rip_relative, hook, original)? };
    // SAFETY: the jump just written: E9 and how far the relay is from its end; the relay is `jmp [rip+0]` and the address.
    let first = unsafe { jump_at(target) }.ok_or(DetourError::OtherCode(target))? + 6;
    rows.push(Row { target, displaced: displaced.to_vec(), was: displaced.to_vec(), first, hooks: vec![(who, hook)] });
    Ok(())
}

/// [`attach`] for a function that may start with a jump already, written into the title's file before it was mapped
/// (a mod linked in: `Addons/zrox`): where one stands, `original` is what it goes to, and `displaced` is taken as the
/// code the file had there, for the hooks that come after.
///
/// # Safety
/// As [`attach`]; a jump that stands there goes to code of the function's signature.
pub unsafe fn attach_linked(
    target: usize,
    displaced: &[u8],
    rip_relative: &[usize],
    hook: usize,
    original: &AtomicUsize,
    who: &'static str,
) -> Result<(), DetourError> {
    let mut rows = rows();
    // SAFETY: a function of the mapped title, by contract.
    let linked = if rows.iter().any(|r| r.target == target) { None } else { unsafe { jump_at(target) } };
    let Some(before) = linked else {
        drop(rows);
        // SAFETY: the caller's promise.
        return unsafe { attach(target, displaced, rip_relative, hook, original, who) };
    };
    let mut relay = vec![0xFF, 0x25, 0, 0, 0, 0]; // jmp [rip+0]
    relay.extend((hook as u64).to_le_bytes());
    let relay = callhook::place(target, &relay).map_err(|_| DetourError::NoRoom(target))?;
    let mut jump = vec![0xE9];
    jump.extend(callhook::rel32(target + 5, relay).map_err(|_| DetourError::Reach(relay))?);
    // SAFETY: the five bytes of the jump that stands there; no title code runs yet.
    let was = unsafe { std::slice::from_raw_parts(target as *const u8, 5) }.to_vec();
    original.store(before, Ordering::Release);
    // SAFETY: as above.
    unsafe { callhook::write_code(target, &jump) }.map_err(|_| DetourError::Protect(target))?;
    rows.push(Row { target, displaced: displaced.to_vec(), was, first: relay + 6, hooks: vec![(who, hook)] });
    Ok(())
}

/// Where the five-byte jump at `at` goes, if one stands there.
///
/// # Safety
/// Five bytes at `at` are mapped.
unsafe fn jump_at(at: usize) -> Option<usize> {
    // SAFETY: by contract.
    let [0xE9, far @ ..] = (unsafe { (at as *const [u8; 5]).read_unaligned() }) else { return None };
    Some((at + 5).wrapping_add_signed(i32::from_le_bytes(far) as isize))
}

/// Whether [`attach`] would find the code it is written for at `target`: for an add-on that asks for all its functions
/// before it hooks the first.
///
/// # Safety
/// `displaced.len()` bytes at `target` are mapped.
pub unsafe fn fits(target: usize, displaced: &[u8]) -> bool {
    if let Some(row) = rows().iter().find(|r| r.target == target) {
        return row.displaced == displaced;
    }
    // SAFETY: by contract.
    unsafe { std::slice::from_raw_parts(target as *const u8, displaced.len()) == displaced }
}

/// Takes the hooks of `who` out again, as far as nobody hooked the same function after it; how many.
///
/// # Safety
/// As [`attach`]: none of the title's code runs yet.
pub unsafe fn undo(who: &str) -> usize {
    let mut rows = rows();
    let mut out = 0;
    for row in rows.iter_mut() {
        while row.hooks.last().is_some_and(|h| h.0 == who) {
            let before = row.hooks.len().checked_sub(2).map(|i| row.hooks[i].1);
            // SAFETY: the relay's own eight bytes, or the function's start as it was; no code runs either yet.
            let done = unsafe {
                match before {
                    Some(hook) => callhook::write_code(row.first, &(hook as u64).to_le_bytes()),
                    None => callhook::write_code(row.target, &row.was),
                }
            };
            if done.is_err() {
                break;
            }
            row.hooks.pop();
            out += 1;
        }
    }
    rows.retain(|r| !r.hooks.is_empty());
    out
}

/// The functions hooked here and by whom, for the log: (address, names in the order they came).
pub fn attached() -> Vec<(usize, Vec<&'static str>)> {
    rows().iter().map(|r| (r.target, r.names())).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    type F = extern "system" fn(u32) -> u32;
    static A_ON: AtomicUsize = AtomicUsize::new(0);
    static B_ON: AtomicUsize = AtomicUsize::new(0);
    static C_ON: AtomicUsize = AtomicUsize::new(0);

    fn on(next: &AtomicUsize, v: u32) -> u32 {
        // SAFETY: what `attach` stored: a function of this signature.
        let f: F = unsafe { std::mem::transmute(next.load(Ordering::Acquire)) };
        f(v)
    }
    extern "system" fn a(v: u32) -> u32 {
        on(&A_ON, v) * 10
    }
    extern "system" fn b(v: u32) -> u32 {
        if v == 0 { 77 } else { on(&B_ON, v) + 5 }
    }
    extern "system" fn c(v: u32) -> u32 {
        on(&C_ON, v) + 100
    }
    extern "system" fn linked(v: u32) -> u32 {
        v + 1000
    }

    /// `mov eax, ecx; add eax, 1; ret`, on a page of ours.
    const CODE: [u8; 6] = [0x8B, 0xC1, 0x83, 0xC0, 0x01, 0xC3];
    fn function() -> usize {
        callhook::place(a as *const () as usize, &CODE).expect("a function")
    }

    /// Two hooks on one function: the later one runs first and goes on into the earlier one and the function.
    #[test]
    fn a_second_hook_stands_in_front_of_the_first() {
        let at = function();
        // SAFETY: our own code, which nothing runs meanwhile, and hooks of its signature.
        unsafe {
            let f: F = std::mem::transmute(at);
            assert_eq!(f(4), 5);
            attach(at, &CODE[..5], &[], a as *const () as usize, &A_ON, "a").expect("the first");
            assert_eq!(f(4), 50);
            attach(at, &CODE[..5], &[], b as *const () as usize, &B_ON, "b").expect("the second");
            assert_eq!(f(4), 55);
            assert_eq!(f(0), 77);
            let other = attach(at, &[0x90; 5], &[], b as *const () as usize, &AtomicUsize::new(0), "c");
            assert!(matches!(other, Err(DetourError::OtherCode(_))));
        }
        assert_eq!(attached().iter().find(|r| r.0 == at).map(|r| r.1.clone()), Some(vec!["a", "b"]));
    }

    /// A jump that the file had there is called on to, and a hook after it joins the row.
    #[test]
    fn a_jump_linked_into_the_file_is_the_last_in_the_row() {
        static ONE: AtomicUsize = AtomicUsize::new(0);
        static TWO: AtomicUsize = AtomicUsize::new(0);
        extern "system" fn one(v: u32) -> u32 {
            on(&ONE, v) * 2
        }
        extern "system" fn two(v: u32) -> u32 {
            on(&TWO, v) + 3
        }
        let at = function();
        let mut relay = vec![0xFF, 0x25, 0, 0, 0, 0];
        relay.extend((linked as *const () as u64).to_le_bytes());
        // SAFETY: our own code, which nothing runs meanwhile, and hooks of its signature.
        unsafe {
            let relay = callhook::place(at, &relay).unwrap();
            let mut jump = vec![0xE9];
            jump.extend(callhook::rel32(at + 5, relay).unwrap());
            callhook::write_code(at, &jump).unwrap();
            let f: F = std::mem::transmute(at);
            assert_eq!(f(4), 1004);
            assert!(!fits(at, &CODE[..5]), "a jump stands there");
            attach_linked(at, &CODE[..5], &[], one as *const () as usize, &ONE, "one").expect("over the jump");
            assert_eq!(f(4), 2008);
            assert!(fits(at, &CODE[..5]));
            attach_linked(at, &CODE[..5], &[], two as *const () as usize, &TWO, "two").expect("in front of it");
            assert_eq!(f(4), 2011);
            assert_eq!((undo("two"), undo("one")), (1, 1));
            assert_eq!(f(4), 1004);
        }
    }

    /// What one hooked is taken out again and the rest stays.
    #[test]
    fn hooks_are_taken_out_again() {
        static FIRST: AtomicUsize = AtomicUsize::new(0);
        extern "system" fn first(v: u32) -> u32 {
            on(&FIRST, v) * 10
        }
        let (at, alone) = (function(), function());
        // SAFETY: as above.
        unsafe {
            let (f, g): (F, F) = (std::mem::transmute(at), std::mem::transmute(alone));
            attach(at, &CODE[..5], &[], first as *const () as usize, &FIRST, "stays").unwrap();
            attach(at, &CODE[..5], &[], c as *const () as usize, &C_ON, "goes").unwrap();
            assert_eq!(f(4), 150);
            static ALONE: AtomicUsize = AtomicUsize::new(0);
            extern "system" fn other(v: u32) -> u32 {
                on(&ALONE, v) + 100
            }
            attach(alone, &CODE[..5], &[], other as *const () as usize, &ALONE, "goes").unwrap();
            assert_eq!(g(4), 105);
            assert_eq!(undo("goes"), 2);
            assert_eq!((f(4), g(4)), (50, 5));
            assert_eq!(std::slice::from_raw_parts(alone as *const u8, 6), CODE);
            assert_eq!(undo("goes"), 0);
        }
        assert_eq!(attached().iter().find(|r| r.0 == at).map(|r| r.1.clone()), Some(vec!["stays"]));
        assert!(!attached().iter().any(|r| r.0 == alone));
    }
}
