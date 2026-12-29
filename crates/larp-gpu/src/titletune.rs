//! C3GAMECPU (ours, not the author's): the title's own numbers set for a run, or in turn by
//! the benchmark's passes, so that one build and one run compare them
//! (docs/topics/title-cpu.md "Trying the title's numbers").
//!
//! `LARP_TITLE_TUNE=<states>` or `passes:<states>`: states divided by `|`, each a list
//! `<offset>=<value>` divided by `,`, an offset from the title's image base in hex, a value
//! `f<float>`, `d<u32>` (`0x..` too), `b<u8>` or `x<hex bytes>` (code: 1 to 8 bytes within one
//! aligned 8). Without `passes:` the first state holds from the first present; with it pass `n` has
//! state `(n - 1) % states`. An address no state in force names has the title's own value again,
//! as read before the first write. An empty state is the title's own.
//!
//! While it is set, a line `title tune: anim ..` every 5 s says how the title's scheduler of
//! character updates ([`Anim`]) stands: the check that a number written is one it works by.

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicU8, AtomicU32, AtomicU64, AtomicUsize, Ordering::Relaxed};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

/// The title's image base, once it is mapped ([`start`]).
static BASE: AtomicUsize = AtomicUsize::new(0);

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Value {
    Word(u32),
    Byte(u8),
    /// Code: the bytes and how many.
    Code([u8; 8], usize),
}

type State = BTreeMap<usize, Value>;

#[derive(Clone, PartialEq, Debug)]
struct Plan {
    by_pass: bool,
    states: Vec<State>,
}

fn number(s: &str) -> Option<u32> {
    s.strip_prefix("0x").map_or_else(|| s.parse().ok(), |h| u32::from_str_radix(h, 16).ok())
}

fn value(at: usize, s: &str) -> Option<Value> {
    let rest = s.get(1..)?;
    match s.as_bytes()[0] {
        b'f' => rest.parse::<f32>().ok().filter(|f| f.is_finite() && at % 4 == 0).map(|f| Value::Word(f.to_bits())),
        b'd' => number(rest).filter(|_| at % 4 == 0).map(Value::Word),
        b'b' => number(rest).and_then(|n| u8::try_from(n).ok()).map(Value::Byte),
        b'x' => {
            let n = rest.len() / 2;
            if !rest.is_ascii() || rest.len() % 2 != 0 || n == 0 || at % 8 + n > 8 {
                return None;
            }
            let mut bytes = [0; 8];
            for (i, b) in bytes[..n].iter_mut().enumerate() {
                *b = u8::from_str_radix(&rest[i * 2..i * 2 + 2], 16).ok()?;
            }
            Some(Value::Code(bytes, n))
        }
        _ => None,
    }
}

fn plan(text: &str) -> Result<Plan, String> {
    let text = text.trim();
    let (by_pass, list) = text.strip_prefix("passes:").map_or((false, text), |l| (true, l));
    let mut states = Vec::new();
    for one in list.split('|') {
        let mut state = State::new();
        for part in one.split(',').map(str::trim).filter(|p| !p.is_empty()) {
            let set = part.split_once('=').and_then(|(at, v)| {
                let at = usize::from_str_radix(at.trim().trim_start_matches("0x"), 16).ok()?;
                Some((at, value(at, v.trim())?))
            });
            let Some((at, v)) = set else { return Err(format!("`{part}` is not <hex offset>=f..|d..|b..|x..")) };
            state.insert(at, v);
        }
        states.push(state);
    }
    Ok(Plan { by_pass, states })
}

fn asked() -> Option<&'static Plan> {
    static PLAN: OnceLock<Option<Plan>> = OnceLock::new();
    PLAN.get_or_init(|| {
        let text = std::env::var("LARP_TITLE_TUNE").ok().filter(|t| !t.trim().is_empty())?;
        match plan(&text) {
            Ok(p) => {
                tracing::info!(states = p.states.len(), by_pass = p.by_pass, "title tune: LARP_TITLE_TUNE={text}");
                Some(p)
            }
            Err(e) => {
                tracing::error!("title tune: LARP_TITLE_TUNE: {e}; nothing is set");
                None
            }
        }
    })
    .as_ref()
}

/// Reads what `like` would write over.
///
/// # Safety
/// `a` is mapped for as many bytes, aligned as [`value`] checks.
unsafe fn read(a: usize, like: Value) -> Value {
    // SAFETY: the contract.
    unsafe {
        match like {
            Value::Word(_) => Value::Word((*(a as *const AtomicU32)).load(Relaxed)),
            Value::Byte(_) => Value::Byte((*(a as *const AtomicU8)).load(Relaxed)),
            Value::Code(_, n) => {
                let mut bytes = [0; 8];
                std::ptr::copy_nonoverlapping(a as *const u8, bytes.as_mut_ptr(), n);
                Value::Code(bytes, n)
            }
        }
    }
}

/// Writes `v` whole: another thread reads the old or the new.
///
/// # Safety
/// As [`read`], and the page is writable but for code, which this opens for the write.
unsafe fn write(a: usize, v: Value) -> bool {
    // SAFETY: the contract; code is written as one aligned 8-byte store.
    unsafe {
        match v {
            Value::Word(w) => (*(a as *const AtomicU32)).store(w, Relaxed),
            Value::Byte(b) => (*(a as *const AtomicU8)).store(b, Relaxed),
            Value::Code(bytes, n) => {
                use windows_sys::Win32::System::Diagnostics::Debug::FlushInstructionCache;
                use windows_sys::Win32::System::Memory::{PAGE_EXECUTE_READWRITE, VirtualProtect};
                use windows_sys::Win32::System::Threading::GetCurrentProcess;
                let word = a & !7;
                let mut old = 0;
                if VirtualProtect(word as *const _, 8, PAGE_EXECUTE_READWRITE, &mut old) == 0 {
                    return false;
                }
                let cell = &*(word as *const AtomicU64);
                let mut all = cell.load(Relaxed).to_le_bytes();
                all[a - word..a - word + n].copy_from_slice(&bytes[..n]);
                cell.store(u64::from_le_bytes(all), Relaxed);
                VirtualProtect(word as *const _, 8, old, &mut old);
                FlushInstructionCache(GetCurrentProcess(), word as *const _, 8);
            }
        }
    }
    true
}

/// What is in force, and what the title had at every address written.
#[derive(Default)]
struct Held {
    state: Option<usize>,
    own: State,
}

static HELD: Mutex<Held> = Mutex::new(Held { state: None, own: State::new() });

/// The state in force from now.
fn turn_to(p: &Plan, state: usize) {
    let base = BASE.load(Relaxed);
    let mut held = HELD.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    if base == 0 || held.state == Some(state) {
        return;
    }
    let mut said = String::new();
    for (&at, &v) in p.states.iter().flatten() {
        // SAFETY: an address of the title's image, by the one who set the variable; aligned (`value`).
        held.own.entry(at).or_insert_with(|| unsafe { read(base + at, v) });
    }
    for (&at, &own) in &held.own {
        let v = p.states[state].get(&at).copied().unwrap_or(own);
        // SAFETY: as above.
        let (was, wrote) = unsafe { (read(base + at, v), write(base + at, v)) };
        said += &format!(" {at:#x}:{}>{}{}", shown(was), shown(v), if wrote { "" } else { " REFUSED" });
    }
    held.state = Some(state);
    tracing::info!("title tune: state {state}{said}");
}

fn shown(v: Value) -> String {
    match v {
        Value::Word(w) if (1e-6..1e9).contains(&f32::from_bits(w).abs()) => format!("{}", f32::from_bits(w)),
        Value::Word(w) => format!("{w}"),
        Value::Byte(b) => format!("{b}"),
        Value::Code(b, n) => b[..n].iter().map(|b| format!("{b:02x}")).collect(),
    }
}

/// The title's image is mapped at `base` (`apps/larp` `run.rs`).
pub fn start(base: usize) {
    BASE.store(base, Relaxed);
}

/// A segment of bench pass `pass` (from 1) begins.
pub(crate) fn bench_pass(pass: u32) {
    if let Some(p) = asked().filter(|p| p.by_pass) {
        turn_to(p, pass.saturating_sub(1) as usize % p.states.len());
    }
}

/// The title presents.
pub(crate) fn present() {
    let Some(p) = asked() else { return };
    if !p.by_pass {
        turn_to(p, 0);
    }
    static NEXT: Mutex<Option<Instant>> = Mutex::new(None);
    let now = Instant::now();
    let mut next = NEXT.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    if next.is_some_and(|n| now < n) {
        return;
    }
    *next = Some(now + Duration::from_secs(5));
    drop(next);
    let (base, state) = (BASE.load(Relaxed), HELD.lock().unwrap_or_else(std::sync::PoisonError::into_inner).state);
    if base != 0 {
        // SAFETY: the scheduler is a global of the title's image, made before its first frame.
        let a = unsafe { Anim::read(base + ANIM) };
        tracing::info!(state = state.map_or(-1, |s| s as i64), "title tune: anim {}", a.words());
    }
}

/// The title's scheduler of character updates (0x147bde6b8; its step 0x145007760).
const ANIM: usize = 0x7bd_e6b8;

/// How it stands: the processor time a frame it measured (smoothed, ms) and may use, the quality it
/// asks (0.4 to 1), the frame rate it counts with, and by level from where on (m) characters are
/// updated each how many frames.
#[derive(Debug, Default, PartialEq)]
struct Anim {
    cost: f32,
    budget: f32,
    quality: f32,
    rate: f32,
    levels: Vec<(f32, u8)>,
}

impl Anim {
    /// # Safety
    /// `a` is the scheduler (0x15c bytes read).
    unsafe fn read(a: usize) -> Anim {
        // SAFETY: the contract; single words the title's own thread may be writing.
        let f = |o: usize| f32::from_bits(unsafe { (*((a + o) as *const AtomicU32)).load(Relaxed) });
        // SAFETY: as above.
        let b = |o: usize| unsafe { (*((a + o) as *const AtomicU8)).load(Relaxed) };
        let n = (f(0xf4).to_bits() as usize).min(4);
        Anim {
            cost: f(0xfc),
            budget: f(0x1c) * f(0x20),
            quality: f(0xe8),
            rate: f(0x158),
            levels: (0..n).map(|i| (f(0x110 + i * 4) * f(0x130 + i * 4), b(0x140 + i))).collect(),
        }
    }

    fn words(&self) -> String {
        let levels: Vec<_> = self.levels.iter().map(|(m, n)| format!("{m:.0}m/{n}")).collect();
        format!(
            "cost_ms={:.2} budget_ms={:.2} quality={:.2} rate={:.4} levels={}",
            self.cost,
            self.budget,
            self.quality,
            self.rate,
            levels.join(",")
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn states_are_read_and_a_wrong_one_is_refused() {
        let p = plan("passes:|7bde6d4=f14.25, 0x7bde750=d0x10|10=b3,1003=x9090").unwrap();
        assert!(p.by_pass && p.states.len() == 3 && p.states[0].is_empty());
        assert_eq!(p.states[1][&0x7bd_e6d4], Value::Word(14.25f32.to_bits()));
        assert_eq!(p.states[1][&0x7bd_e750], Value::Word(16));
        assert_eq!(p.states[2][&0x10], Value::Byte(3));
        assert_eq!(p.states[2][&0x1003], Value::Code([0x90, 0x90, 0, 0, 0, 0, 0, 0], 2));
        assert!(!plan("10=b3").unwrap().by_pass);
        // Not aligned, over an aligned 8 bytes, no kind, too large, no value.
        for bad in ["3=f1", "1007=x9090", "10=3", "10=b256", "10", "10=x9", "zz=b1", "10=fnan"] {
            assert!(plan(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn a_state_is_written_and_the_next_gives_the_titles_own_back() {
        let mut memory = [0u64; 4];
        memory[0] = u64::from(28.5f32.to_bits());
        memory[1] = 7;
        let base = memory.as_mut_ptr() as usize;
        BASE.store(base, Relaxed);
        let p = plan("passes:|0=f14|8=b9").unwrap();
        // SAFETY: our own memory.
        let now = || unsafe { (read(base, Value::Word(0)), read(base + 8, Value::Byte(0))) };
        let own = (Value::Word(28.5f32.to_bits()), Value::Byte(7));
        turn_to(&p, 0);
        assert_eq!(now(), own);
        turn_to(&p, 1);
        assert_eq!(now(), (Value::Word(14f32.to_bits()), own.1));
        turn_to(&p, 2);
        assert_eq!(now(), (own.0, Value::Byte(9)));
        turn_to(&p, 0);
        assert_eq!(now(), own);
        BASE.store(0, Relaxed);
    }

    #[test]
    fn the_scheduler_is_read_where_the_title_has_it() {
        let mut s = [0u32; 0x160 / 4];
        for (o, v) in [(0x1c, 28.5f32), (0x20, 1.), (0xe8, 0.8), (0xfc, 30.), (0x158, 0.036), (0x114, 65.), (0x130, 1.), (0x134, 2.)] {
            s[o / 4] = v.to_bits();
        }
        s[0xf4 / 4] = 2;
        s[0x140 / 4] = 0x0201;
        // SAFETY: our own memory.
        let a = unsafe { Anim::read(s.as_ptr() as usize) };
        assert_eq!(a.levels, [(0., 1), (130., 2)]);
        assert_eq!(a.words(), "cost_ms=30.00 budget_ms=28.50 quality=0.80 rate=0.0360 levels=0m/1,130m/2");
    }
}
